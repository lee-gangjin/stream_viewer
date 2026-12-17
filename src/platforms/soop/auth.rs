use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebContext, WebViewBuilder};

const KEYRING_SERVICE: &str = "stream_viewer";
const KEYRING_SOOP_USER: &str = "soop_cookies";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SoopCookies {
    pub auth_ticket: String,
    pub cookie_header: String,
}

impl SoopCookies {
    pub fn cookie_header(&self) -> &str {
        &self.cookie_header
    }
}

pub fn load_cookies() -> Option<SoopCookies> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_SOOP_USER).ok()?;
    let raw = entry.get_password().ok()?;
    serde_json::from_str::<SoopCookies>(&raw)
        .ok()
        .filter(|c| !c.auth_ticket.is_empty() && !c.cookie_header.is_empty())
}

pub fn save_cookies(cookies: &SoopCookies) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_SOOP_USER)
        .context("Windows 자격 증명 저장소 초기화 실패")?;
    let json = serde_json::to_string(cookies)?;
    entry
        .set_password(&json)
        .context("SOOP 쿠키를 자격 증명 저장소에 저장하지 못했습니다")?;
    Ok(())
}

pub fn clear_cookies() -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_SOOP_USER)
        .context("Windows 자격 증명 저장소 초기화 실패")?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(anyhow!("SOOP 자격 증명 삭제 실패: {e}")),
    }
}

/// Runs inside `--login-soop` subprocess so WebView2 memory never remains in the main viewer.
pub fn run_login_webview() -> Result<()> {
    let temp_dir: PathBuf = std::env::temp_dir().join("stream_viewer_soop_login_wv2");
    let _ = std::fs::remove_dir_all(&temp_dir);
    let _ = std::fs::create_dir_all(&temp_dir);

    let mut event_loop = EventLoopBuilder::<()>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("SOOP 로그인")
        .with_inner_size(LogicalSize::new(480.0, 720.0))
        .build(&event_loop)
        .context("SOOP 로그인 창을 생성하지 못했습니다")?;

    let mut web_ctx = WebContext::new(Some(temp_dir.clone()));
    let mut webview = Some(
        WebViewBuilder::new_with_web_context(&mut web_ctx)
            .with_user_agent(crate::platforms::chzzk::api::CHZZK_USER_AGENT)
            .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Allow)
            .with_url("https://login.sooplive.co.kr/afreeca/login.php?szFrom=full&request_uri=https%3A%2F%2Fwww.sooplive.co.kr%2F")
            .with_on_page_load_handler(move |event, _url| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = proxy.send_event(());
                }
            })
            .build(&window)
            .context("WebView2를 초기화하지 못했습니다")?,
    );

    let logged_in = Arc::new(AtomicBool::new(false));
    let logged_in_loop = Arc::clone(&logged_in);

    event_loop.run_return(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(1));

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                webview.take();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(()) | Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if let Some(wv) = webview.as_ref()
                    && let Some(cookies) = extract_soop_cookies(wv)
                    && save_cookies(&cookies).is_ok()
                {
                    logged_in_loop.store(true, Ordering::Release);
                    webview.take();
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });

    drop(window);
    let _ = std::fs::remove_dir_all(&temp_dir);

    if logged_in.load(Ordering::Acquire) {
        Ok(())
    } else {
        Err(anyhow!("SOOP 로그인이 취소되었습니다"))
    }
}

fn extract_soop_cookies(webview: &wry::WebView) -> Option<SoopCookies> {
    let mut auth_ticket: Option<String> = None;
    let mut pairs: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for target_url in [
        "https://www.sooplive.co.kr",
        "https://sooplive.co.kr",
        "https://www.sooplive.com",
        "https://sooplive.com",
        "https://login.sooplive.co.kr",
    ] {
        if let Ok(list) = webview.cookies_for_url(target_url) {
            for c in list {
                let name = c.name().to_string();
                let val = c.value().to_string();
                if name == "AuthTicket" && !val.is_empty() {
                    auth_ticket = Some(val.clone());
                }
                if !val.is_empty() && seen.insert(name.clone()) {
                    pairs.push(format!("{name}={val}"));
                }
            }
        }
    }

    let ticket = auth_ticket?;
    Some(SoopCookies {
        auth_ticket: ticket,
        cookie_header: pairs.join("; "),
    })
}
