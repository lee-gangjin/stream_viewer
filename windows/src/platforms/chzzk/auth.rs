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
const LEGACY_KEYRING_SERVICE: &str = "chzzk_viewer";
const KEYRING_USER: &str = "naver_cookies";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NaverCookies {
    pub nid_aut: String,
    pub nid_ses: String,
}

impl NaverCookies {
    pub fn cookie_header(&self) -> String {
        format!("NID_AUT={}; NID_SES={}", self.nid_aut, self.nid_ses)
    }
}

pub fn load_cookies() -> Option<NaverCookies> {
    for service in [KEYRING_SERVICE, LEGACY_KEYRING_SERVICE] {
        let Some(entry) = keyring::Entry::new(service, KEYRING_USER).ok() else {
            continue;
        };
        let Some(raw) = entry.get_password().ok() else {
            continue;
        };
        if let Some(cookies) = serde_json::from_str::<NaverCookies>(&raw)
            .ok()
            .filter(|c| !c.nid_aut.is_empty() && !c.nid_ses.is_empty())
        {
            return Some(cookies);
        }
    }
    None
}

pub fn save_cookies(cookies: &NaverCookies) -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .context("Windows 자격 증명 저장소 초기화 실패")?;
    let json = serde_json::to_string(cookies)?;
    entry
        .set_password(&json)
        .context("쿠키를 자격 증명 저장소에 저장하지 못했습니다")?;
    Ok(())
}

pub fn clear_cookies() -> Result<()> {
    for service in [KEYRING_SERVICE, LEGACY_KEYRING_SERVICE] {
        let entry = keyring::Entry::new(service, KEYRING_USER)
            .context("Windows 자격 증명 저장소 초기화 실패")?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(anyhow!("자격 증명 삭제 실패: {e}")),
        }
    }
    Ok(())
}

/// Runs inside the isolated `--login` child process so WebView2 memory never stays in the main viewer.
pub fn run_login_webview() -> Result<()> {
    let temp_dir: PathBuf = std::env::temp_dir().join("stream_viewer_login_wv2");
    let _ = std::fs::remove_dir_all(&temp_dir);
    let _ = std::fs::create_dir_all(&temp_dir);

    let mut event_loop = EventLoopBuilder::<()>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("네이버 로그인 - CHZZK")
        .with_inner_size(LogicalSize::new(480.0, 720.0))
        .build(&event_loop)
        .context("로그인 창을 생성하지 못했습니다")?;

    let mut web_ctx = WebContext::new(Some(temp_dir.clone()));
    let mut webview = Some(
        WebViewBuilder::new_with_web_context(&mut web_ctx)
            .with_user_agent(crate::platforms::chzzk::api::CHZZK_USER_AGENT)
            .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Allow)
            .with_url("https://nid.naver.com/nidlogin.login?url=https%3A%2F%2Fchzzk.naver.com%2F")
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
                    && let Some(cookies) = extract_naver_cookies(wv)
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
        Err(anyhow!("로그인이 취소되었습니다"))
    }
}

fn extract_naver_cookies(webview: &wry::WebView) -> Option<NaverCookies> {
    let mut nid_aut: Option<String> = None;
    let mut nid_ses: Option<String> = None;

    for target_url in ["https://chzzk.naver.com", "https://naver.com"] {
        if let Ok(list) = webview.cookies_for_url(target_url) {
            for c in list {
                match c.name() {
                    "NID_AUT" if !c.value().is_empty() => {
                        nid_aut = Some(c.value().to_string());
                    }
                    "NID_SES" if !c.value().is_empty() => {
                        nid_ses = Some(c.value().to_string());
                    }
                    _ => {}
                }
            }
        }
    }

    match (nid_aut, nid_ses) {
        (Some(aut), Some(ses)) => Some(NaverCookies {
            nid_aut: aut,
            nid_ses: ses,
        }),
        _ => None,
    }
}
