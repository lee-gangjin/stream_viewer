use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;
use native_tls::TlsConnector;
use tungstenite::Message;
use tungstenite::client::IntoClientRequest;

use crate::platforms::PlatformKind;
use crate::platforms::chat_types::{
    ChatCommand, ChatConnectionState, ChatEvent, ChatMessage, ChatMessageKind, ChatSegment,
    ChatSession, default_nickname_color,
};
use crate::platforms::chzzk::api::CHZZK_USER_AGENT;
use crate::platforms::chzzk::models::SoopChatConnectInfo;

const SOOP_MAGIC: &[u8; 2] = b"\x1b\t";
const SOOP_SEP: char = '\x0c';

pub fn connect_soop_chat(
    info: SoopChatConnectInfo,
    auth_ticket: Option<String>,
    ctx: egui::Context,
) -> ChatSession {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (evt_tx, evt_rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let channel_id = info.bj_id.clone();
    let stop_clone = Arc::clone(&stop_flag);

    let worker = thread::spawn(move || {
        run_soop_chat_worker(info, auth_ticket, ctx, cmd_rx, evt_tx, stop_clone);
    });

    ChatSession::from_parts(
        PlatformKind::Soop,
        channel_id,
        cmd_tx,
        evt_rx,
        stop_flag,
        worker,
    )
}

pub fn encode_soop_packet(opcode: &str, fields: &[&str]) -> Vec<u8> {
    let mut payload = String::new();
    for f in fields {
        payload.push(SOOP_SEP);
        payload.push_str(f);
    }
    if payload.is_empty() {
        payload.push(SOOP_SEP);
    }
    let body_bytes = payload.as_bytes();
    let header = format!("\x1b\t{:04}{:06}00", opcode, body_bytes.len());
    let mut out = Vec::with_capacity(header.len() + body_bytes.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(body_bytes);
    out
}

pub fn decode_soop_packet(data: &[u8]) -> Option<(String, Vec<String>)> {
    if data.len() < 14 || &data[0..2] != SOOP_MAGIC {
        return None;
    }
    let opcode = std::str::from_utf8(&data[2..6]).ok()?.to_string();
    let payload = std::str::from_utf8(&data[14..]).ok()?;
    let fields = payload
        .trim_start_matches(SOOP_SEP)
        .split(SOOP_SEP)
        .map(str::to_string)
        .collect();
    Some((opcode, fields))
}

fn run_soop_chat_worker(
    info: SoopChatConnectInfo,
    auth_ticket: Option<String>,
    ctx: egui::Context,
    cmd_rx: Receiver<ChatCommand>,
    evt_tx: Sender<ChatEvent>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut attempt: u32 = 0;
    let mut next_msg_id: u64 = 1;

    while !stop_flag.load(Ordering::Acquire) {
        let status = if attempt == 0 {
            ChatConnectionState::Connecting
        } else {
            ChatConnectionState::Reconnecting(format!("SOOP 채팅 재연결 중 (시도 {attempt})..."))
        };
        let _ = evt_tx.send(ChatEvent::Status(status));
        ctx.request_repaint();

        match connect_and_loop(
            &info,
            auth_ticket.as_deref(),
            &ctx,
            &cmd_rx,
            &evt_tx,
            &stop_flag,
            &mut next_msg_id,
        ) {
            Ok(true) => break,
            Ok(false) => attempt = 0,
            Err(e) => {
                let _ = evt_tx.send(ChatEvent::Status(ChatConnectionState::Reconnecting(
                    format!("SOOP 채팅 연결 끊김 ({e})"),
                )));
                ctx.request_repaint();
                attempt = attempt.saturating_add(1);
            }
        }

        let wait_secs = (1u64 << attempt.min(3)).min(10);
        let deadline = Instant::now() + Duration::from_secs(wait_secs);
        while Instant::now() < deadline {
            if stop_flag.load(Ordering::Acquire) {
                return;
            }
            while let Ok(cmd) = cmd_rx.try_recv() {
                if matches!(cmd, ChatCommand::Shutdown) {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(120));
        }
    }
}

fn connect_and_loop(
    info: &SoopChatConnectInfo,
    auth_ticket: Option<&str>,
    ctx: &egui::Context,
    cmd_rx: &Receiver<ChatCommand>,
    evt_tx: &Sender<ChatEvent>,
    stop_flag: &Arc<AtomicBool>,
    next_msg_id: &mut u64,
) -> Result<bool, String> {
    let port = info.chat_port.saturating_add(1);
    let addr = format!("{}:{port}", info.chat_domain)
        .to_socket_addrs()
        .map_err(|e| format!("DNS 실패: {e}"))?
        .next()
        .ok_or_else(|| "SOOP 채팅 서버 IP를 찾지 못했습니다.".to_string())?;

    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(6))
        .map_err(|e| format!("TCP 연결 실패: {e}"))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_millis(180)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));

    let connector = TlsConnector::new().map_err(|e| format!("TLS 초기화 실패: {e}"))?;
    let tls_stream = connector
        .connect(&info.chat_domain, tcp)
        .map_err(|e| format!("TLS 핸드셰이크 실패: {e}"))?;

    let ws_url = format!("wss://{}:{port}/Websocket/{}", info.chat_domain, info.bj_id);
    let mut req = ws_url
        .into_client_request()
        .map_err(|e| format!("WS 요청 생성 실패: {e}"))?;
    let headers = req.headers_mut();
    headers.insert("Sec-WebSocket-Protocol", "chat".parse().unwrap());
    headers.insert("Origin", "https://play.sooplive.co.kr".parse().unwrap());
    headers.insert("User-Agent", CHZZK_USER_AGENT.parse().unwrap());

    let (mut ws, _) =
        tungstenite::client(req, tls_stream).map_err(|e| format!("WS 연결 실패: {e}"))?;

    // Opcode 0001: Login / Guest Handshake
    let ticket = auth_ticket.unwrap_or("");
    let pkt_login = encode_soop_packet("0001", &[ticket, "", "16", ""]);
    ws.send(Message::Binary(pkt_login.into()))
        .map_err(|e| format!("로그인 패킷 전송 실패: {e}"))?;

    let mut joined = false;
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
                ChatCommand::SendText { text, .. } => {
                    if !joined {
                        let _ = evt_tx.send(ChatEvent::SendError(
                            "아직 SOOP 채팅방 입장이 완료되지 않았습니다.".into(),
                        ));
                        ctx.request_repaint();
                        continue;
                    }
                    if ticket.is_empty() {
                        let _ = evt_tx.send(ChatEvent::SendError(
                            "SOOP 로그인 후 채팅을 전송할 수 있습니다.".into(),
                        ));
                        ctx.request_repaint();
                        continue;
                    }
                    let pkt = encode_soop_packet("0005", &[&text, "0", "0", ""]);
                    if let Err(e) = ws.send(Message::Binary(pkt.into())) {
                        let _ = evt_tx.send(ChatEvent::SendError(format!("전송 실패: {e}")));
                        ctx.request_repaint();
                    }
                }
            }
        }

        if last_ping.elapsed() >= Duration::from_secs(50) {
            let ping = encode_soop_packet("0000", &[""]);
            ws.send(Message::Binary(ping.into()))
                .map_err(|e| format!("핑 전송 실패: {e}"))?;
            last_ping = Instant::now();
        }

        match ws.read() {
            Ok(Message::Binary(bytes)) => {
                if let Some((opcode, fields)) = decode_soop_packet(&bytes) {
                    match opcode.as_str() {
                        "0001" if !joined => {
                            let ftk = if ticket.is_empty() { info.ftk.as_str() } else { "" };
                            let join_pkt = encode_soop_packet("0002", &[&info.chat_no, ftk, "0", ""]);
                            ws.send(Message::Binary(join_pkt.into()))
                                .map_err(|e| format!("채팅방 입장 패킷 전송 실패: {e}"))?;
                        }
                        "0002" => {
                            joined = true;
                            let _ = evt_tx.send(ChatEvent::Status(ChatConnectionState::Connected));
                            ctx.request_repaint();
                        }
                        "0005" => {
                            if let Some(msg) = parse_soop_chatmesg(&fields, next_msg_id) {
                                let _ = evt_tx.send(ChatEvent::Message(msg));
                                ctx.request_repaint();
                            }
                        }
                        "0018" => {
                            if let Some(msg) = parse_soop_balloon(&fields, next_msg_id) {
                                let _ = evt_tx.send(ChatEvent::Message(msg));
                                ctx.request_repaint();
                            }
                        }
                        "0104" => {
                            if let Some(notice) = fields.first().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                                let _ = evt_tx.send(ChatEvent::PinnedNotice(Some(notice.to_string())));
                                ctx.request_repaint();
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Message::Ping(p)) => {
                let _ = ws.send(Message::Pong(p));
            }
            Ok(Message::Close(_)) => return Err("서버가 연결을 종료했습니다".into()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref io_err))
                if io_err.kind() == ErrorKind::WouldBlock
                    || io_err.kind() == ErrorKind::TimedOut => {}
            Err(e) => return Err(format!("수신 오류: {e}")),
        }
    }
}

pub fn parse_soop_chatmesg(fields: &[String], next_msg_id: &mut u64) -> Option<ChatMessage> {
    let text = fields.first()?.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let nick = fields
        .get(5)
        .filter(|s| !s.is_empty())
        .or_else(|| fields.get(1).filter(|s| !s.is_empty()))
        .cloned()
        .unwrap_or_else(|| "익명".into());
    let color = default_nickname_color(&nick);
    let id = *next_msg_id;
    *next_msg_id += 1;

    Some(ChatMessage {
        id,
        kind: ChatMessageKind::Normal,
        nickname: nick,
        nickname_color: color,
        user_role: None,
        badges: Vec::new(),
        segments: vec![ChatSegment::Text(text.clone())],
        raw_text: text,
    })
}

fn parse_soop_balloon(fields: &[String], next_msg_id: &mut u64) -> Option<ChatMessage> {
    let sender = fields
        .get(2)
        .filter(|s| !s.is_empty())
        .or_else(|| fields.get(1).filter(|s| !s.is_empty()))
        .cloned()
        .unwrap_or_else(|| "후원자".into());
    let count = fields
        .get(3)
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let text = if count > 0 {
        format!("별풍선 {count}개를 선물했습니다!")
    } else {
        "별풍선을 선물했습니다!".into()
    };
    let id = *next_msg_id;
    *next_msg_id += 1;
    Some(ChatMessage {
        id,
        kind: ChatMessageKind::Donation { amount: count },
        nickname_color: default_nickname_color(&sender),
        nickname: sender,
        user_role: None,
        badges: Vec::new(),
        segments: vec![ChatSegment::Text(text.clone())],
        raw_text: text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_binary_soop_packet() {
        let raw = encode_soop_packet("0005", &["안녕하세요", "0", "0", ""]);
        assert_eq!(&raw[0..2], b"\x1b\t");
        let (op, fields) = decode_soop_packet(&raw).unwrap();
        assert_eq!(op, "0005");
        assert_eq!(fields, vec!["안녕하세요", "0", "0", ""]);
    }

    #[test]
    fn parses_soop_chatmesg_fields() {
        let mut id = 1;
        let fields = vec![
            "테스트 채팅".into(),
            "user1".into(),
            "0".into(),
            "0".into(),
            "0".into(),
            "숲유저".into(),
        ];
        let msg = parse_soop_chatmesg(&fields, &mut id).unwrap();
        assert_eq!(msg.nickname, "숲유저");
        assert_eq!(msg.raw_text, "테스트 채팅");
    }
}
