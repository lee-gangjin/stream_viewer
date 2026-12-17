use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32};
use native_tls::TlsConnector;
use serde_json::{Value, json};
use tungstenite::Message;
use tungstenite::client::IntoClientRequest;

use super::api::{CHZZK_USER_AGENT, ChzzkClient};
use super::models::EmojiItem;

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
}

pub enum ChatEvent {
    Status(ChatConnectionState),
    History(Vec<ChatMessage>),
    Message(ChatMessage),
    PinnedNotice(Option<String>),
    SendError(String),
}

enum ChatCommand {
    SendText {
        text: String,
        emojis: HashMap<String, String>,
    },
    Shutdown,
}

pub struct ChatSession {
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
    pub fn connect(
        channel_id: String,
        chat_channel_id: String,
        user_id_hash: Option<String>,
        client: Arc<ChzzkClient>,
        ctx: egui::Context,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let ch_id = channel_id.clone();
        let chat_cid = chat_channel_id.clone();
        let stop_clone = Arc::clone(&stop_flag);

        let worker = thread::spawn(move || {
            run_chat_worker(
                ch_id,
                chat_cid,
                user_id_hash,
                client,
                ctx,
                cmd_rx,
                evt_tx,
                stop_clone,
            );
        });

        Self {
            channel_id,
            state: ChatConnectionState::Connecting,
            messages: VecDeque::with_capacity(MAX_CHAT_MESSAGES),
            pinned_notice: None,
            notice_dismissed: false,
            send_error: None,
            emoji_packs: Vec::new(),
            known_emojis: HashMap::new(),
            tx: cmd_tx,
            rx: evt_rx,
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

    fn push_message(&mut self, msg: ChatMessage) {
        for seg in &msg.segments {
            if let ChatSegment::Emoji { id, url } = seg {
                self.known_emojis
                    .entry(id.clone())
                    .or_insert_with(|| url.clone());
            }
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

#[allow(clippy::too_many_arguments)]
fn run_chat_worker(
    channel_id: String,
    chat_channel_id: String,
    user_id_hash: Option<String>,
    client: Arc<ChzzkClient>,
    ctx: egui::Context,
    cmd_rx: Receiver<ChatCommand>,
    evt_tx: Sender<ChatEvent>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut attempt: u32 = 0;
    let mut next_msg_id: u64 = 1;
    let base_server: usize = chat_channel_id
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_add(b as usize))
        % 5;

    while !stop_flag.load(Ordering::Acquire) {
        let status = if attempt == 0 {
            ChatConnectionState::Connecting
        } else {
            ChatConnectionState::Reconnecting(format!("채팅 서버 재연결 중 (시도 {attempt})..."))
        };
        let _ = evt_tx.send(ChatEvent::Status(status));
        ctx.request_repaint();

        let token_res = client.fetch_chat_access_token(&chat_channel_id);
        let token = match token_res {
            Ok(t) => t,
            Err(e) => {
                let _ = evt_tx.send(ChatEvent::Status(ChatConnectionState::Error(format!(
                    "채팅 토큰 조회 실패: {e:#}"
                ))));
                ctx.request_repaint();
                if wait_or_shutdown(&cmd_rx, &stop_flag, backoff_duration(attempt)) {
                    break;
                }
                attempt = attempt.saturating_add(1);
                continue;
            }
        };

        let server_num = ((base_server + attempt as usize) % 5) + 1;
        let host = format!("kr-ss{server_num}.chat.naver.com");
        let ws_url = format!("wss://{host}/chat");

        let connect_res = connect_and_loop(
            &ws_url,
            &host,
            &channel_id,
            &chat_channel_id,
            user_id_hash.as_deref(),
            &token.access_token,
            token.extra_token.as_deref(),
            client.cookie_header_cloned().as_deref(),
            &ctx,
            &cmd_rx,
            &evt_tx,
            &stop_flag,
            &mut next_msg_id,
        );

        if stop_flag.load(Ordering::Acquire) {
            break;
        }

        match connect_res {
            Ok(true) => break, // clean shutdown
            Ok(false) => {
                attempt = 0;
            }
            Err(e) => {
                let _ = evt_tx.send(ChatEvent::Status(ChatConnectionState::Reconnecting(
                    format!("채팅 연결 끊김 ({e}) — 재연결 대기 중"),
                )));
                ctx.request_repaint();
                attempt = attempt.saturating_add(1);
            }
        }

        if wait_or_shutdown(&cmd_rx, &stop_flag, backoff_duration(attempt)) {
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn connect_and_loop(
    ws_url: &str,
    host: &str,
    channel_id: &str,
    chat_channel_id: &str,
    uid: Option<&str>,
    access_token: &str,
    extra_token: Option<&str>,
    cookie_header: Option<&str>,
    ctx: &egui::Context,
    cmd_rx: &Receiver<ChatCommand>,
    evt_tx: &Sender<ChatEvent>,
    stop_flag: &Arc<AtomicBool>,
    next_msg_id: &mut u64,
) -> Result<bool, String> {
    let addr = format!("{host}:443")
        .to_socket_addrs()
        .map_err(|e| format!("DNS 조회 실패: {e}"))?
        .next()
        .ok_or_else(|| "채팅 서버 IP를 찾지 못했습니다.".to_string())?;

    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(6))
        .map_err(|e| format!("TCP 연결 실패: {e}"))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_millis(180)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));

    let connector = TlsConnector::new().map_err(|e| format!("TLS 초기화 실패: {e}"))?;
    let tls_stream = connector
        .connect(host, tcp)
        .map_err(|e| format!("TLS 핸드셰이크 실패: {e}"))?;

    let mut req = ws_url
        .into_client_request()
        .map_err(|e| format!("WS 요청 생성 실패: {e}"))?;
    let headers = req.headers_mut();
    headers.insert("Origin", "https://chzzk.naver.com".parse().unwrap());
    headers.insert("User-Agent", CHZZK_USER_AGENT.parse().unwrap());
    if let Some(cookie) = cookie_header
        && let Ok(val) = cookie.parse()
    {
        headers.insert("Cookie", val);
    }

    let (mut ws, _) =
        tungstenite::client(req, tls_stream).map_err(|e| format!("WebSocket 연결 실패: {e}"))?;

    let auth_mode = if uid.is_some() { "SEND" } else { "READ" };
    let connect_pkt = json!({
        "ver": "3",
        "cmd": 100,
        "svcid": "game",
        "cid": chat_channel_id,
        "tid": 1,
        "bdy": {
            "uid": uid,
            "devType": 2001,
            "accTkn": access_token,
            "auth": auth_mode,
        }
    });
    ws.send(Message::Text(connect_pkt.to_string().into()))
        .map_err(|e| format!("입장 패킷 전송 실패: {e}"))?;

    let mut sid: Option<String> = None;
    let mut tid: u64 = 2;
    let mut last_ping = Instant::now();

    loop {
        if stop_flag.load(Ordering::Acquire) {
            let _ = ws.close(None);
            return Ok(true);
        }

        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                ChatCommand::Shutdown => {
                    let _ = ws.close(None);
                    return Ok(true);
                }
                ChatCommand::SendText { text, emojis } => {
                    let Some(active_sid) = sid.as_deref() else {
                        let _ = evt_tx.send(ChatEvent::SendError(
                            "아직 채팅 서버 연결이 완료되지 않았습니다.".into(),
                        ));
                        ctx.request_repaint();
                        continue;
                    };
                    if uid.is_none() {
                        let _ = evt_tx.send(ChatEvent::SendError(
                            "로그인 후 채팅을 전송할 수 있습니다.".into(),
                        ));
                        ctx.request_repaint();
                        continue;
                    }
                    let extras_str = json!({
                        "chatType": "STREAMING",
                        "emojis": emojis,
                        "osType": "PC",
                        "extraToken": extra_token.unwrap_or(""),
                        "streamingChannelId": channel_id,
                    })
                    .to_string();
                    let msg_time = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    let pkt = json!({
                        "ver": "3",
                        "cmd": 3101,
                        "svcid": "game",
                        "cid": chat_channel_id,
                        "tid": tid,
                        "sid": active_sid,
                        "bdy": {
                            "msg": text,
                            "msgTypeCode": 1,
                            "extras": extras_str,
                            "msgTime": msg_time,
                        }
                    });
                    tid += 1;
                    if let Err(e) = ws.send(Message::Text(pkt.to_string().into())) {
                        let _ = evt_tx.send(ChatEvent::SendError(format!("전송 실패: {e}")));
                        ctx.request_repaint();
                    }
                }
            }
        }

        if last_ping.elapsed() >= Duration::from_secs(20) {
            let ping_pkt = json!({ "ver": "3", "cmd": 0 });
            ws.send(Message::Text(ping_pkt.to_string().into()))
                .map_err(|e| format!("핑 전송 실패: {e}"))?;
            last_ping = Instant::now();
        }

        match ws.read() {
            Ok(Message::Text(txt)) => {
                let Ok(val) = serde_json::from_str::<Value>(&txt) else {
                    continue;
                };
                let cmd = val.get("cmd").and_then(|v| v.as_i64()).unwrap_or(-1);
                match cmd {
                    0 => {
                        let pong = json!({ "ver": "3", "cmd": 10000 });
                        let _ = ws.send(Message::Text(pong.to_string().into()));
                    }
                    10000 => {}
                    10100 => {
                        let new_sid = val
                            .get("bdy")
                            .and_then(|b| b.get("sid"))
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        if let Some(s) = new_sid {
                            sid = Some(s.clone());
                            let _ = evt_tx.send(ChatEvent::Status(ChatConnectionState::Connected));
                            let hist_pkt = json!({
                                "ver": "3",
                                "cmd": 5101,
                                "svcid": "game",
                                "cid": chat_channel_id,
                                "tid": tid,
                                "sid": s,
                                "bdy": { "recentMessageCount": 50 }
                            });
                            tid += 1;
                            let _ = ws.send(Message::Text(hist_pkt.to_string().into()));
                            ctx.request_repaint();
                        }
                    }
                    13101 => {
                        let ret_code = val.get("retCode").and_then(|v| v.as_i64()).unwrap_or(0);
                        if ret_code != 0 {
                            let ret_msg = val
                                .get("retMsg")
                                .and_then(|v| v.as_str())
                                .unwrap_or("메시지 전송이 거절되었습니다.");
                            let _ = evt_tx.send(ChatEvent::SendError(format!(
                                "{ret_msg} (code {ret_code})"
                            )));
                            ctx.request_repaint();
                        }
                    }
                    15101 | 93101 | 93102 | 94008 => {
                        if let Some(bdy) = val.get("bdy") {
                            let parsed = parse_chat_payload(cmd, bdy, next_msg_id);
                            if let Some(notice) = parsed.pinned_notice {
                                let _ = evt_tx.send(ChatEvent::PinnedNotice(notice));
                            }
                            if !parsed.messages.is_empty() {
                                if cmd == 15101 {
                                    let _ = evt_tx.send(ChatEvent::History(parsed.messages));
                                } else {
                                    for m in parsed.messages {
                                        let _ = evt_tx.send(ChatEvent::Message(m));
                                    }
                                }
                            }
                            ctx.request_repaint();
                        }
                    }
                    _ => {}
                }
            }
            Ok(Message::Ping(p)) => {
                let _ = ws.send(Message::Pong(p));
            }
            Ok(Message::Close(_)) => {
                return Err("서버가 연결을 종료했습니다".into());
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref io_err))
                if io_err.kind() == ErrorKind::WouldBlock
                    || io_err.kind() == ErrorKind::TimedOut =>
            {
                // Normal poll interval timeout
            }
            Err(e) => return Err(format!("수신 오류: {e}")),
        }
    }
}

fn backoff_duration(attempt: u32) -> Duration {
    let secs = (1u64 << attempt.min(3)).min(10);
    Duration::from_secs(secs)
}

fn wait_or_shutdown(
    cmd_rx: &Receiver<ChatCommand>,
    stop_flag: &Arc<AtomicBool>,
    dur: Duration,
) -> bool {
    let deadline = Instant::now() + dur;
    while Instant::now() < deadline {
        if stop_flag.load(Ordering::Acquire) {
            return true;
        }
        while let Ok(cmd) = cmd_rx.try_recv() {
            if matches!(cmd, ChatCommand::Shutdown) {
                return true;
            }
        }
        thread::sleep(Duration::from_millis(120));
    }
    false
}

#[derive(Debug, Default)]
pub struct ParsedPacket {
    pub messages: Vec<ChatMessage>,
    pub pinned_notice: Option<Option<String>>,
}

pub fn parse_chat_payload(cmd: i64, bdy: &Value, next_msg_id: &mut u64) -> ParsedPacket {
    let mut out = ParsedPacket::default();

    if cmd == 15101 {
        if let Some(notice_val) = bdy.get("notice") {
            let notice_txt = notice_val
                .get("content")
                .or_else(|| notice_val.get("msg"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if notice_txt.is_some() {
                out.pinned_notice = Some(notice_txt);
            }
        }
        if let Some(list) = bdy.get("messageList").and_then(|v| v.as_array()) {
            for item in list {
                if let Some(m) = parse_single_message(item, false, next_msg_id) {
                    out.messages.push(m);
                }
            }
        }
        return out;
    }

    if cmd == 94008 {
        let notice_txt = bdy
            .get("msg")
            .or_else(|| bdy.get("content"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        out.pinned_notice = Some(notice_txt);
        return out;
    }

    let is_donation_frame = cmd == 93102;
    if let Some(arr) = bdy.as_array() {
        for item in arr {
            if let Some(m) = parse_single_message(item, is_donation_frame, next_msg_id) {
                out.messages.push(m);
            }
        }
    }
    out
}

fn parse_single_message(
    item: &Value,
    is_donation_frame: bool,
    next_msg_id: &mut u64,
) -> Option<ChatMessage> {
    let raw_text = item
        .get("msg")
        .or_else(|| item.get("content"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let msg_type = item
        .get("msgTypeCode")
        .or_else(|| item.get("messageTypeCode"))
        .and_then(|v| v.as_i64())
        .unwrap_or(1);

    // Filter hidden/blinded status messages if empty
    let msg_status = item
        .get("msgStatusType")
        .or_else(|| item.get("messageStatusType"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if msg_status == "HIDDEN" || msg_status == "BLIND" {
        return None;
    }

    let profile_val: Option<Value> = match item.get("profile") {
        Some(Value::String(s)) if !s.is_empty() => serde_json::from_str(s).ok(),
        Some(v @ Value::Object(_)) => Some(v.clone()),
        _ => None,
    };

    let extras_val: Option<Value> = match item.get("extras") {
        Some(Value::String(s)) if !s.is_empty() => serde_json::from_str(s).ok(),
        Some(v @ Value::Object(_)) => Some(v.clone()),
        _ => None,
    };

    let nickname = profile_val
        .as_ref()
        .and_then(|p| p.get("nickname"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("익명")
        .to_string();

    let user_role = profile_val
        .as_ref()
        .and_then(|p| p.get("userRoleCode"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let custom_color = profile_val
        .as_ref()
        .and_then(|p| p.get("streamingProperty"))
        .and_then(|sp| sp.get("nicknameColor"))
        .and_then(|nc| nc.get("colorCode"))
        .and_then(|c| c.as_str())
        .and_then(parse_hex_color);
    let nickname_color = custom_color.unwrap_or_else(|| default_nickname_color(&nickname));

    let mut badges: Vec<String> = Vec::new();
    if let Some(p) = &profile_val {
        if let Some(url) = p
            .get("badge")
            .and_then(|b| b.get("imageUrl"))
            .and_then(|u| u.as_str())
            .filter(|s| !s.is_empty())
        {
            badges.push(url.to_string());
        }
        if let Some(arr) = p.get("activityBadges").and_then(|a| a.as_array()) {
            for ab in arr.iter().take(2) {
                if let Some(url) = ab
                    .get("imageUrl")
                    .and_then(|u| u.as_str())
                    .filter(|s| !s.is_empty())
                    && !badges.contains(&url.to_string())
                {
                    badges.push(url.to_string());
                }
            }
        }
    }

    let mut emojis: HashMap<String, String> = HashMap::new();
    let mut pay_amount: u64 = 0;
    if let Some(ex) = &extras_val {
        if let Some(map) = ex.get("emojis").and_then(|e| e.as_object()) {
            for (k, v) in map {
                if let Some(u) = v.as_str()
                    && !u.is_empty()
                {
                    emojis.insert(k.clone(), u.to_string());
                }
            }
        }
        pay_amount = ex.get("payAmount").and_then(|v| v.as_u64()).unwrap_or(0);
    }

    let kind = if pay_amount > 0 || (is_donation_frame && msg_type == 10) {
        ChatMessageKind::Donation { amount: pay_amount }
    } else if msg_type == 11 {
        ChatMessageKind::Subscription
    } else if msg_type >= 30 {
        ChatMessageKind::System
    } else {
        ChatMessageKind::Normal
    };

    if raw_text.is_empty() && matches!(kind, ChatMessageKind::Normal) {
        return None;
    }

    let segments = parse_chat_segments(&raw_text, &emojis);
    let id = *next_msg_id;
    *next_msg_id += 1;

    Some(ChatMessage {
        id,
        kind,
        nickname,
        nickname_color,
        user_role,
        badges,
        segments,
        raw_text,
        })
}

/// Split chat text into plain text spans and `{:emoji_id:}` inline emoji segments.
pub fn parse_chat_segments(text: &str, emojis: &HashMap<String, String>) -> Vec<ChatSegment> {
    let mut segments = Vec::new();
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
                if start > cursor {
                    segments.push(ChatSegment::Text(text[cursor..start].to_string()));
                }
                segments.push(ChatSegment::Emoji {
                    id: emoji_id.to_string(),
                    url: url.clone(),
                });
                cursor = end + 2;
                continue;
            }
        }
        let next_pos = start + 2;
        if next_pos > cursor {
            segments.push(ChatSegment::Text(text[cursor..next_pos].to_string()));
        }
        cursor = next_pos;
    }

    if cursor < text.len() {
        segments.push(ChatSegment::Text(text[cursor..].to_string()));
    }
    if segments.is_empty() && !text.is_empty() {
        segments.push(ChatSegment::Text(text.to_string()));
    }
    segments
}

fn parse_hex_color(hex: &str) -> Option<Color32> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    // Lift very dark custom colors slightly so they remain readable on #12151B
    let lum = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
    if lum < 75.0 {
        Some(Color32::from_rgb(
            r.saturating_add(75),
            g.saturating_add(75),
            b.saturating_add(75),
        ))
    } else {
        Some(Color32::from_rgb(r, g, b))
    }
}

fn default_nickname_color(nick: &str) -> Color32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_inline_emoji_segments() {
        let mut map = HashMap::new();
        map.insert("d_01".to_string(), "https://cdn/d01.png".to_string());
        let segs = parse_chat_segments("안녕 {:d_01:} 반가워 {:unknown:}!", &map);
        assert_eq!(
            segs,
            vec![
                ChatSegment::Text("안녕 ".into()),
                ChatSegment::Emoji {
                    id: "d_01".into(),
                    url: "https://cdn/d01.png".into()
                },
                ChatSegment::Text(" 반가워 {:unknown:}!".into()),
            ]
        );
    }

    #[test]
    fn parses_live_chat_and_donation_frames() {
        let mut next_id = 1;
        let bdy = serde_json::json!([
            {
                "msg": "테스트 {:emo1:} 화이팅",
                "msgTypeCode": 1,
                "profile": "{\"nickname\":\"시청자\",\"userRoleCode\":\"common_user\",\"streamingProperty\":{\"nicknameColor\":{\"colorCode\":\"#00FFA3\"}}}",
                "extras": "{\"emojis\":{\"emo1\":\"https://cdn/emo1.png\"}}"
            }
        ]);
        let parsed = parse_chat_payload(93101, &bdy, &mut next_id);
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].nickname, "시청자");
        assert_eq!(parsed.messages[0].kind, ChatMessageKind::Normal);
        assert_eq!(parsed.messages[0].segments.len(), 3);

        let don_bdy = serde_json::json!([
            {
                "msg": "후원 감사합니다",
                "msgTypeCode": 10,
                "profile": "{\"nickname\":\"후원자\"}",
                "extras": "{\"payAmount\":5000}"
            }
        ]);
        let don = parse_chat_payload(93102, &don_bdy, &mut next_id);
        assert_eq!(don.messages.len(), 1);
        assert_eq!(don.messages[0].kind, ChatMessageKind::Donation { amount: 5000 });
    }

    #[test]
    fn parses_recent_history_and_notice() {
        let mut next_id = 1;
        let bdy = serde_json::json!({
            "notice": { "content": "방송 규칙을 지켜주세요." },
            "messageList": [
                {
                    "content": "이전 채팅",
                    "messageTypeCode": 1,
                    "profile": "{\"nickname\":\"올드팬\"}",
                    "extras": "{}"
                }
            ]
        });
        let parsed = parse_chat_payload(15101, &bdy, &mut next_id);
        assert_eq!(
            parsed.pinned_notice,
            Some(Some("방송 규칙을 지켜주세요.".to_string()))
        );
        assert_eq!(parsed.messages.len(), 1);
        assert_eq!(parsed.messages[0].raw_text, "이전 채팅");
    }

    #[test]
    fn enforces_ring_buffer_cap() {
        let mut q: VecDeque<ChatMessage> = VecDeque::with_capacity(MAX_CHAT_MESSAGES);
        for i in 0..(MAX_CHAT_MESSAGES + 60) {
            if q.len() >= MAX_CHAT_MESSAGES {
                q.pop_front();
            }
            q.push_back(ChatMessage {
                id: i as u64,
                kind: ChatMessageKind::Normal,
                nickname: "u".into(),
                nickname_color: Color32::WHITE,
                user_role: None,
                badges: Vec::new(),
                segments: Vec::new(),
                raw_text: "m".into(),
            });
        }
        assert_eq!(q.len(), MAX_CHAT_MESSAGES);
        assert_eq!(q.front().unwrap().id, 60);
    }
}
