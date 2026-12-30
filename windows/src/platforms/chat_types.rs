use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

use eframe::egui::Color32;

use super::PlatformKind;
use super::chzzk::models::EmojiItem;

pub const MAX_CHAT_MESSAGES: usize = 450;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatConnectionState {
    Connecting,
    Connected,
    Reconnecting(String),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatMessageKind {
    Normal,
    Donation { amount: u64 },
    Subscription,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatSegment {
    Text(String),
    Emoji { id: String, url: String },
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: u64,
    pub kind: ChatMessageKind,
    pub nickname: String,
    pub nickname_color: Color32,
    pub user_role: Option<String>,
    pub badges: Vec<String>,
    pub segments: Vec<ChatSegment>,
    pub raw_text: String,
    pub timestamp: String,
}

pub fn current_kst_hhmm() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .wrapping_add(9 * 3600);
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    format!("{h:02}:{m:02}")
}

pub enum ChatEvent {
    Status(ChatConnectionState),
    History(Vec<ChatMessage>),
    Message(ChatMessage),
    PinnedNotice(Option<String>),
    SendError(String),
}

pub enum ChatCommand {
    SendText {
        text: String,
        emojis: HashMap<String, String>,
    },
    Shutdown,
}

pub struct ChatSession {
    #[allow(dead_code)]
    pub platform: PlatformKind,
    pub channel_id: String,
    pub state: ChatConnectionState,
    pub messages: VecDeque<ChatMessage>,
    pub pinned_notice: Option<String>,
    pub notice_dismissed: bool,
    pub send_error: Option<String>,
    pub emoji_packs: Vec<EmojiItem>,
    known_emojis: HashMap<String, String>,
    tx: Sender<ChatCommand>,
    rx: Receiver<ChatEvent>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl ChatSession {
    pub fn from_parts(
        platform: PlatformKind,
        channel_id: String,
        tx: Sender<ChatCommand>,
        rx: Receiver<ChatEvent>,
        stop_flag: Arc<AtomicBool>,
        worker: JoinHandle<()>,
    ) -> Self {
        Self {
            platform,
            channel_id,
            state: ChatConnectionState::Connecting,
            messages: VecDeque::with_capacity(MAX_CHAT_MESSAGES),
            pinned_notice: None,
            notice_dismissed: false,
            send_error: None,
            emoji_packs: Vec::new(),
            known_emojis: HashMap::new(),
            tx,
            rx,
            stop_flag,
            worker: Some(worker),
        }
    }

    pub fn set_emoji_packs(&mut self, packs: Vec<EmojiItem>) {
        for item in &packs {
            self.known_emojis
                .insert(item.emoji_id.clone(), item.image_url.clone());
        }
        self.emoji_packs = packs;
        // Backfill already-buffered history messages whose `extras.emojis` omitted channel emojis.
        for msg in &mut self.messages {
            let has_unresolved = msg
                .segments
                .iter()
                .any(|s| matches!(s, ChatSegment::Text(t) if t.contains("{:")));
            if has_unresolved {
                msg.segments = parse_chat_segments(&msg.raw_text, &self.known_emojis);
            }
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(evt) = self.rx.try_recv() {
            changed = true;
            match evt {
                ChatEvent::Status(st) => self.state = st,
                ChatEvent::History(list) => {
                    for msg in list {
                        self.push_message(msg);
                    }
                }
                ChatEvent::Message(msg) => self.push_message(msg),
                ChatEvent::PinnedNotice(notice) => {
                    if notice != self.pinned_notice {
                        self.pinned_notice = notice;
                        self.notice_dismissed = false;
                    }
                }
                ChatEvent::SendError(err) => {
                    self.send_error = Some(err);
                }
            }
        }
        changed
    }

    fn push_message(&mut self, mut msg: ChatMessage) {
        let mut combined = HashMap::new();
        for seg in &msg.segments {
            if let ChatSegment::Emoji { id, url } = seg {
                self.known_emojis
                    .entry(id.clone())
                    .or_insert_with(|| url.clone());
                combined.insert(id.clone(), url.clone());
            }
        }
        let has_unresolved = msg
            .segments
            .iter()
            .any(|s| matches!(s, ChatSegment::Text(t) if t.contains("{:")));
        if has_unresolved && !self.known_emojis.is_empty() {
            for (k, v) in &self.known_emojis {
                combined.entry(k.clone()).or_insert_with(|| v.clone());
            }
            msg.segments = parse_chat_segments(&msg.raw_text, &combined);
        }
        if self.messages.len() >= MAX_CHAT_MESSAGES {
            self.messages.pop_front();
        }
        self.messages.push_back(msg);
    }

    pub fn send_text(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        self.send_error = None;
        let mut used_emojis = HashMap::new();
        for seg in parse_chat_segments(trimmed, &self.known_emojis) {
            if let ChatSegment::Emoji { id, url } = seg {
                used_emojis.insert(id, url);
            }
        }
        let _ = self.tx.send(ChatCommand::SendText {
            text: trimmed.to_string(),
            emojis: used_emojis,
        });
    }
}

impl Drop for ChatSession {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        let _ = self.tx.send(ChatCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Split chat text into plain text spans and `{:emoji_id:}` inline emoji segments.
pub fn parse_chat_segments(text: &str, emojis: &HashMap<String, String>) -> Vec<ChatSegment> {
    let mut segments = Vec::new();
    let mut plain_start = 0usize;
    let mut cursor = 0usize;

    while let Some(rel_start) = text[cursor..].find("{:") {
        let start = cursor + rel_start;
        let after_prefix = start + 2;
        if let Some(rel_end) = text[after_prefix..].find(":}") {
            let end = after_prefix + rel_end;
            let emoji_id = &text[after_prefix..end];
            if !emoji_id.is_empty()
                && !emoji_id.contains(char::is_whitespace)
                && let Some(url) = emojis.get(emoji_id)
                && !url.is_empty()
            {
                if start > plain_start {
                    segments.push(ChatSegment::Text(text[plain_start..start].to_string()));
                }
                segments.push(ChatSegment::Emoji {
                    id: emoji_id.to_string(),
                    url: url.clone(),
                });
                plain_start = end + 2;
                cursor = plain_start;
                continue;
            }
        }
        cursor = after_prefix;
    }

    if plain_start < text.len() {
        segments.push(ChatSegment::Text(text[plain_start..].to_string()));
    }
    segments
}

pub fn default_nickname_color(nick: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(112, 224, 192),
        Color32::from_rgb(138, 180, 248),
        Color32::from_rgb(246, 173, 123),
        Color32::from_rgb(214, 158, 255),
        Color32::from_rgb(252, 165, 165),
        Color32::from_rgb(163, 230, 145),
        Color32::from_rgb(250, 204, 128),
        Color32::from_rgb(125, 211, 252),
    ];
    let hash = nick
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[hash % PALETTE.len()]
}
