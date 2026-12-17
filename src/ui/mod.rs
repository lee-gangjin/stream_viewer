mod channel;
mod chat_panel;
mod home;
mod player_bar;
mod sidebar;
mod theme;
mod top_bar;
mod widgets;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, CornerRadius, Margin, Order, Stroke, Vec2};

use crate::image_cache::ThumbnailCache;
use crate::platforms::PlatformKind;
use crate::platforms::chat_types::ChatSession;
use crate::platforms::chzzk::api::{ChzzkClient, looks_like_channel_target};
use crate::platforms::chzzk::auth as chzzk_auth;
use crate::platforms::chzzk::chat::connect_chzzk_chat;
use crate::platforms::chzzk::models::{
    CategorySummary, ChannelDetail, ChannelPageData, EmojiItem, LiveSummary, ResolvedStream,
    UserStatus,
};
use crate::platforms::soop::api::{SoopClient, looks_like_soop_target};
use crate::platforms::soop::auth as soop_auth;
use crate::platforms::soop::chat::connect_soop_chat;
use crate::player::mpv::MpvPlayer;

use theme::{BG_PANEL, RADIUS_CARD, border_hairline, configure_style, install_korean_font};
use widgets::error_banner;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainView {
    Home,
    Channel,
    Player,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarTab {
    Popular,
    Following,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum FeedMode {
    Popular,
    Following,
    Category(CategorySummary),
    Search(String),
}

enum BgMessage {
    SidebarLivesLoaded(PlatformKind, SidebarTab, Result<Vec<LiveSummary>, String>),
    HomeFeedLoaded(PlatformKind, Result<(Vec<LiveSummary>, Vec<ChannelDetail>), String>),
    CategoriesLoaded(PlatformKind, Result<Vec<CategorySummary>, String>),
    ChannelPageLoaded(Result<ChannelPageData, String>),
    StreamResolved(Result<ResolvedStream, String>),
    UserStatusLoaded(PlatformKind, Result<UserStatus, String>),
    LoginFinished(PlatformKind, Result<bool, String>),
    FollowToggled(PlatformKind, String, Result<bool, String>),
    EmojiPacksLoaded(String, Result<Vec<EmojiItem>, String>),
}

pub struct StreamViewerApp {
    pub(crate) active_platform: PlatformKind,
    pub(crate) chzzk: Arc<ChzzkClient>,
    pub(crate) soop: Arc<SoopClient>,
    pub(crate) player: Option<MpvPlayer>,
    pub(crate) player_init_error: Option<String>,
    pub(crate) thumbs: ThumbnailCache,

    pub(crate) view: MainView,
    pub(crate) feed_mode: FeedMode,
    pub(crate) sidebar_tab: SidebarTab,
    pub(crate) search_input: String,
    pub(crate) sidebar_filter: String,

    pub(crate) user_status: Option<UserStatus>,
    pub(crate) soop_user_status: Option<UserStatus>,
    pub(crate) chzzk_login_in_progress: bool,
    pub(crate) soop_login_in_progress: bool,
    pub(crate) auth_error: Option<String>,
    pub(crate) follow_busy: bool,

    pub(crate) sidebar_lives: Vec<LiveSummary>,
    pub(crate) following_lives: Vec<LiveSummary>,
    pub(crate) sidebar_loading: bool,
    pub(crate) sidebar_error: Option<String>,

    pub(crate) home_lives: Vec<LiveSummary>,
    pub(crate) searched_channels: Vec<ChannelDetail>,
    pub(crate) home_loading: bool,
    pub(crate) home_error: Option<String>,
    pub(crate) categories: Vec<CategorySummary>,

    pub(crate) channel_page: Option<ChannelPageData>,
    pub(crate) channel_loading: bool,
    pub(crate) channel_error: Option<String>,
    pub(crate) channel_notice: Option<String>,

    pub(crate) resolving_stream: bool,
    pub(crate) stream_error: Option<String>,
    pub(crate) player_notice: Option<String>,
    pub(crate) current_stream: Option<ResolvedStream>,
    pub(crate) use_llhls: bool,

    pub(crate) show_sidebar: bool,
    pub(crate) show_chat: bool,
    pub(crate) always_on_top: bool,
    pub(crate) chat_session: Option<ChatSession>,
    pub(crate) chat_input: String,
    pub(crate) last_pointer_move: Instant,

    bg_tx: Sender<BgMessage>,
    bg_rx: Receiver<BgMessage>,
}

impl StreamViewerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_korean_font(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let (bg_tx, bg_rx) = mpsc::channel();
        let initial_chzzk_cookies = chzzk_auth::load_cookies();
        let has_chzzk_cookies = initial_chzzk_cookies.is_some();
        let chzzk = Arc::new(ChzzkClient::new(initial_chzzk_cookies.as_ref()));

        let initial_soop_cookies = soop_auth::load_cookies();
        let has_soop_cookies = initial_soop_cookies.is_some();
        let soop = Arc::new(SoopClient::new(initial_soop_cookies.as_ref()));

        let (player, player_init_error) = match (&cc.gl, &cc.get_proc_address) {
            (Some(gl), Some(get_proc)) => {
                match MpvPlayer::new(Arc::clone(gl), Arc::clone(get_proc), cc.egui_ctx.clone()) {
                    Ok(p) => (Some(p), None),
                    Err(e) => (None, Some(format!("{e:#}"))),
                }
            }
            _ => (None, Some("OpenGL 컨텍스트를 초기화하지 못했습니다.".into())),
        };

        let mut app = Self {
            active_platform: PlatformKind::All,
            chzzk,
            soop,
            player,
            player_init_error,
            thumbs: ThumbnailCache::new(),
            view: MainView::Home,
            feed_mode: FeedMode::Popular,
            sidebar_tab: SidebarTab::Popular,
            search_input: String::new(),
            sidebar_filter: String::new(),
            user_status: None,
            soop_user_status: None,
            chzzk_login_in_progress: false,
            soop_login_in_progress: false,
            auth_error: None,
            follow_busy: false,
            sidebar_lives: Vec::new(),
            following_lives: Vec::new(),
            sidebar_loading: false,
            sidebar_error: None,
            home_lives: Vec::new(),
            searched_channels: Vec::new(),
            home_loading: false,
            home_error: None,
            categories: Vec::new(),
            channel_page: None,
            channel_loading: false,
            channel_error: None,
            channel_notice: None,
            resolving_stream: false,
            stream_error: None,
            player_notice: None,
            current_stream: None,
            use_llhls: true,
            show_sidebar: true,
            show_chat: true,
            always_on_top: false,
            chat_session: None,
            chat_input: String::new(),
            last_pointer_move: Instant::now(),
            bg_tx,
            bg_rx,
        };

        app.refresh_sidebar_lives(&cc.egui_ctx);
        app.load_categories(&cc.egui_ctx);
        app.load_home_feed(FeedMode::Popular, &cc.egui_ctx);
        if has_chzzk_cookies {
            app.verify_user_status(PlatformKind::Chzzk, &cc.egui_ctx);
        }
        if has_soop_cookies {
            app.verify_user_status(PlatformKind::Soop, &cc.egui_ctx);
        }
        app
    }

    pub(crate) fn is_logged_in_for(&self, platform: PlatformKind) -> bool {
        let ch = self.user_status.as_ref().is_some_and(|u| u.logged_in);
        let sp = self.soop_user_status.as_ref().is_some_and(|u| u.logged_in);
        match platform {
            PlatformKind::Chzzk => ch,
            PlatformKind::Soop => sp,
            PlatformKind::All => ch || sp,
        }
    }

    pub(crate) fn login_in_progress_for(&self, platform: PlatformKind) -> bool {
        match platform {
            PlatformKind::Chzzk => self.chzzk_login_in_progress,
            PlatformKind::Soop => self.soop_login_in_progress,
            PlatformKind::All => self.chzzk_login_in_progress || self.soop_login_in_progress,
        }
    }

    pub(crate) fn set_active_platform(&mut self, platform: PlatformKind, ctx: &egui::Context) {
        self.active_platform = platform;
        self.sidebar_error = None;
        self.home_error = None;
        self.sidebar_lives.clear();
        self.following_lives.clear();
        self.categories.clear();
        let next_mode = match &self.feed_mode {
            FeedMode::Search(kw) => FeedMode::Search(kw.clone()),
            FeedMode::Following if self.is_logged_in_for(platform) => FeedMode::Following,
            _ => FeedMode::Popular,
        };
        self.refresh_sidebar_lives(ctx);
        self.load_categories(ctx);
        self.load_home_feed(next_mode, ctx);
    }

    pub(crate) fn verify_user_status(&mut self, platform: PlatformKind, ctx: &egui::Context) {
        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match platform {
                PlatformKind::Soop => soop.fetch_user_status().map_err(|e| format!("{e:#}")),
                _ => chzzk.fetch_user_status().map_err(|e| format!("{e:#}")),
            }))
            .unwrap_or_else(|_| Err("로그인 상태 확인 중 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::UserStatusLoaded(platform, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_login_for(&mut self, platform: PlatformKind, ctx: &egui::Context) {
        let target = match platform {
            PlatformKind::Soop => PlatformKind::Soop,
            _ => PlatformKind::Chzzk,
        };
        match target {
            PlatformKind::Chzzk => {
                if self.chzzk_login_in_progress {
                    return;
                }
                self.chzzk_login_in_progress = true;
            }
            PlatformKind::Soop => {
                if self.soop_login_in_progress {
                    return;
                }
                self.soop_login_in_progress = true;
            }
            PlatformKind::All => return,
        }
        self.auth_error = None;

        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        let arg = match target {
            PlatformKind::Soop => "--login-soop",
            _ => "--login",
        };

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("실행 파일 경로 확인 실패: {e}"))?;
                let status = std::process::Command::new(exe)
                    .arg(arg)
                    .status()
                    .map_err(|e| format!("로그인 창 실행 실패: {e}"))?;
                Ok::<bool, String>(status.success())
            }))
            .unwrap_or_else(|_| Err("로그인 프로세스 실행 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::LoginFinished(target, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn toggle_always_on_top(&mut self, ctx: &egui::Context) {
        self.always_on_top = !self.always_on_top;
        let level = if self.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
    }

    pub(crate) fn logout_platform(&mut self, platform: PlatformKind, ctx: &egui::Context) {
        match platform {
            PlatformKind::Soop => {
                let _ = soop_auth::clear_cookies();
                self.soop.set_cookies(None);
                self.soop_user_status = None;
            }
            _ => {
                let _ = chzzk_auth::clear_cookies();
                self.chzzk.set_cookies(None);
                self.user_status = None;
            }
        }
        self.auth_error = None;
        self.following_lives.retain(|l| l.platform != platform);
        if let Some(stream) = &mut self.current_stream
            && stream.platform == platform
        {
            stream.is_following = None;
        }
        if let Some(page) = &mut self.channel_page
            && page.detail.platform == platform
        {
            page.detail.personal_data = None;
        }
        if self.feed_mode == FeedMode::Following && !self.is_logged_in_for(self.active_platform) {
            self.feed_mode = FeedMode::Popular;
        }
        if let Some(stream) = self.current_stream.clone()
            && stream.platform == platform
        {
            self.start_chat_for_stream(&stream, ctx);
        }
    }

    fn start_chat_for_stream(&mut self, stream: &ResolvedStream, ctx: &egui::Context) {
        match stream.platform {
            PlatformKind::Soop => {
                let Some(info) = stream.soop_chat.clone() else {
                    self.chat_session = None;
                    return;
                };
                self.chat_session = Some(connect_soop_chat(
                    info,
                    self.soop.auth_ticket(),
                    ctx.clone(),
                ));
            }
            _ => {
                let Some(chat_cid) = stream.chat_channel_id.clone() else {
                    self.chat_session = None;
                    return;
                };
                let uid = self
                    .user_status
                    .as_ref()
                    .filter(|u| u.logged_in)
                    .and_then(|u| u.user_id_hash.clone());
                self.chat_session = Some(connect_chzzk_chat(
                    stream.channel_id.clone(),
                    chat_cid,
                    uid,
                    Arc::clone(&self.chzzk),
                    ctx.clone(),
                ));

                let client = Arc::clone(&self.chzzk);
                let ch_id = stream.channel_id.clone();
                let tx = self.bg_tx.clone();
                let ctx = ctx.clone();
                thread::spawn(move || {
                    let res = client
                        .fetch_emoji_packs(&ch_id)
                        .map_err(|e| format!("{e:#}"));
                    let _ = tx.send(BgMessage::EmojiPacksLoaded(ch_id, res));
                    ctx.request_repaint();
                });
            }
        }
    }

    pub(crate) fn toggle_follow(
        &mut self,
        platform: PlatformKind,
        channel_id: String,
        target_follow: bool,
        ctx: &egui::Context,
    ) {
        if self.follow_busy {
            return;
        }
        self.follow_busy = true;
        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match platform {
                PlatformKind::Soop => soop
                    .set_follow(&channel_id, target_follow)
                    .map_err(|e| format!("{e:#}")),
                _ => chzzk
                    .set_follow(&channel_id, target_follow)
                    .map_err(|e| format!("{e:#}")),
            }))
            .unwrap_or_else(|_| Err("팔로우 변경 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::FollowToggled(platform, channel_id, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn open_channel_page(
        &mut self,
        platform: PlatformKind,
        channel_id: String,
        ctx: &egui::Context,
    ) {
        self.view = MainView::Channel;
        self.channel_loading = true;
        self.channel_error = None;
        self.channel_notice = None;
        self.thumbs.clear_failed();

        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match platform {
                PlatformKind::Soop => soop
                    .fetch_channel_page(&channel_id)
                    .map_err(|e| format!("{e:#}")),
                _ => chzzk
                    .fetch_channel_page(&channel_id)
                    .map_err(|e| format!("{e:#}")),
            }))
            .unwrap_or_else(|_| Err("채널 정보 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::ChannelPageLoaded(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn refresh_sidebar_lives(&mut self, ctx: &egui::Context) {
        let tab = self.sidebar_tab;
        let plat = self.active_platform;
        if tab == SidebarTab::Following && !self.is_logged_in_for(plat) {
            return;
        }

        self.sidebar_loading = true;
        self.sidebar_error = None;

        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match (plat, tab) {
                (PlatformKind::Chzzk, SidebarTab::Popular) => {
                    chzzk.fetch_popular_lives(25).map_err(|e| format!("{e:#}"))
                }
                (PlatformKind::Chzzk, SidebarTab::Following) => {
                    chzzk.fetch_following_lives().map_err(|e| format!("{e:#}"))
                }
                (PlatformKind::Soop, SidebarTab::Popular) => {
                    soop.fetch_popular_lives(25).map_err(|e| format!("{e:#}"))
                }
                (PlatformKind::Soop, SidebarTab::Following) => {
                    soop.fetch_following_lives().map_err(|e| format!("{e:#}"))
                }
                (PlatformKind::All, SidebarTab::Popular) => {
                    fetch_merged_lives(
                        || chzzk.fetch_popular_lives(20),
                        || soop.fetch_popular_lives(20),
                    )
                }
                (PlatformKind::All, SidebarTab::Following) => {
                    fetch_merged_lives(
                        || chzzk.fetch_following_lives(),
                        || soop.fetch_following_lives(),
                    )
                }
            }))
            .unwrap_or_else(|_| Err("생방송 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::SidebarLivesLoaded(plat, tab, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_categories(&mut self, ctx: &egui::Context) {
        let plat = self.active_platform;
        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match plat {
                PlatformKind::Chzzk => chzzk.fetch_categories(14).map_err(|e| format!("{e:#}")),
                PlatformKind::Soop => soop.fetch_categories(14).map_err(|e| format!("{e:#}")),
                PlatformKind::All => {
                    let (ch, sp) = thread::scope(|s| {
                        let a = s.spawn(|| chzzk.fetch_categories(8));
                        let b = s.spawn(|| soop.fetch_categories(8));
                        (a.join().ok().and_then(|r| r.ok()), b.join().ok().and_then(|r| r.ok()))
                    });
                    let mut merged = Vec::new();
                    if let Some(c) = ch {
                        merged.extend(c);
                    }
                    if let Some(s) = sp {
                        merged.extend(s);
                    }
                    Ok(merged)
                }
            }))
            .unwrap_or_else(|_| Err("카테고리 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::CategoriesLoaded(plat, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_home_feed(&mut self, mode: FeedMode, ctx: &egui::Context) {
        let plat = self.active_platform;
        self.feed_mode = mode.clone();
        self.home_loading = true;
        self.home_error = None;
        self.thumbs.clear_failed();

        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match (plat, mode) {
                (PlatformKind::Chzzk, FeedMode::Popular) => chzzk
                    .fetch_popular_lives(32)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                (PlatformKind::Chzzk, FeedMode::Following) => chzzk
                    .fetch_following_lives()
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                (PlatformKind::Soop, FeedMode::Popular) => soop
                    .fetch_popular_lives(32)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                (PlatformKind::Soop, FeedMode::Following) => soop
                    .fetch_following_lives()
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                (PlatformKind::All, FeedMode::Popular) => fetch_merged_lives(
                    || chzzk.fetch_popular_lives(24),
                    || soop.fetch_popular_lives(24),
                )
                .map(|l| (l, Vec::new())),
                (PlatformKind::All, FeedMode::Following) => fetch_merged_lives(
                    || chzzk.fetch_following_lives(),
                    || soop.fetch_following_lives(),
                )
                .map(|l| (l, Vec::new())),
                (_, FeedMode::Category(cat)) => match cat.platform {
                    PlatformKind::Soop => soop
                        .fetch_category_lives(&cat.category_id, 32)
                        .map(|l| (l, Vec::new()))
                        .map_err(|e| format!("{e:#}")),
                    _ => chzzk
                        .fetch_category_lives(&cat.category_type, &cat.category_id, 32)
                        .map(|l| (l, Vec::new()))
                        .map_err(|e| format!("{e:#}")),
                },
                (PlatformKind::Chzzk, FeedMode::Search(kw)) => {
                    let lives = chzzk.search_lives(&kw, 24).map_err(|e| format!("{e:#}"))?;
                    let channels = chzzk.search_channels(&kw, 10).unwrap_or_default();
                    Ok((lives, channels))
                }
                (PlatformKind::Soop, FeedMode::Search(kw)) => {
                    let lives = soop.search_lives(&kw, 24).map_err(|e| format!("{e:#}"))?;
                    let channels = soop.search_channels(&kw, 10).unwrap_or_default();
                    Ok((lives, channels))
                }
                (PlatformKind::All, FeedMode::Search(kw)) => {
                    let (ch_lives, sp_lives, ch_chs, sp_chs) = thread::scope(|s| {
                        let a = s.spawn(|| chzzk.search_lives(&kw, 16));
                        let b = s.spawn(|| soop.search_lives(&kw, 16));
                        let c = s.spawn(|| chzzk.search_channels(&kw, 6).unwrap_or_default());
                        let d = s.spawn(|| soop.search_channels(&kw, 6).unwrap_or_default());
                        (
                            a.join().unwrap_or_else(|_| Err(anyhow::anyhow!("CHZZK 검색 실패"))),
                            b.join().unwrap_or_else(|_| Err(anyhow::anyhow!("SOOP 검색 실패"))),
                            c.join().unwrap_or_default(),
                            d.join().unwrap_or_default(),
                        )
                    });
                    let lives = merge_live_results(ch_lives, sp_lives)?;
                    let mut channels = ch_chs;
                    channels.extend(sp_chs);
                    Ok((lives, channels))
                }
            }))
            .unwrap_or_else(|_| Err("방송 목록 요청 중 내부 오류가 발생했습니다.".into()));

            let _ = tx.send(BgMessage::HomeFeedLoaded(plat, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn submit_search_or_play(&mut self, ctx: &egui::Context) {
        let trimmed = self.search_input.trim().to_string();
        if trimmed.is_empty() {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Popular, ctx);
            return;
        }
        if looks_like_soop_target(&trimmed) {
            self.play_channel(PlatformKind::Soop, trimmed, ctx);
        } else if looks_like_channel_target(&trimmed) {
            self.play_channel(PlatformKind::Chzzk, trimmed, ctx);
        } else {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Search(trimmed), ctx);
        }
    }

    pub(crate) fn play_channel(
        &mut self,
        platform: PlatformKind,
        input: String,
        ctx: &egui::Context,
    ) {
        let trimmed = input.trim().to_string();
        if trimmed.is_empty() || self.resolving_stream {
            return;
        }
        self.view = MainView::Player;
        self.resolving_stream = true;
        self.stream_error = None;
        self.player_notice = None;
        self.last_pointer_move = Instant::now();

        let chzzk = Arc::clone(&self.chzzk);
        let soop = Arc::clone(&self.soop);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match platform {
                PlatformKind::Soop => soop.resolve_live_stream(&trimmed).map_err(|e| format!("{e:#}")),
                _ => chzzk.resolve_live_stream(&trimmed).map_err(|e| format!("{e:#}")),
            }))
            .unwrap_or_else(|_| Err("방송 정보 조회 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::StreamResolved(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_resolved_stream(&mut self, stream: &ResolvedStream) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let url = if self.use_llhls && stream.platform == PlatformKind::Chzzk {
            stream.llhls_url.as_deref().unwrap_or(&stream.hls_url)
        } else {
            &stream.hls_url
        };
        if let Err(e) = player.load_url_with_headers(
            url,
            stream.http_referer.as_deref(),
            stream.http_origin.as_deref(),
            stream.http_cookie.as_deref(),
        ) {
            self.stream_error = Some(format!("{e:#}"));
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        self.thumbs.poll(ctx);
        if let Some(session) = &mut self.chat_session {
            session.poll();
        }
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMessage::SidebarLivesLoaded(plat, tab, res) => {
                    if plat != self.active_platform {
                        continue;
                    }
                    self.sidebar_loading = false;
                    match res {
                        Ok(list) => match tab {
                            SidebarTab::Popular => self.sidebar_lives = list,
                            SidebarTab::Following => self.following_lives = list,
                        },
                        Err(e) => self.sidebar_error = Some(e),
                    }
                }
                BgMessage::HomeFeedLoaded(plat, res) => {
                    if plat != self.active_platform {
                        continue;
                    }
                    self.home_loading = false;
                    match res {
                        Ok((lives, channels)) => {
                            self.home_lives = lives;
                            self.searched_channels = channels;
                        }
                        Err(e) => self.home_error = Some(e),
                    }
                }
                BgMessage::CategoriesLoaded(plat, res) => {
                    if plat == self.active_platform
                        && let Ok(cats) = res
                    {
                        self.categories = cats;
                    }
                }
                BgMessage::ChannelPageLoaded(res) => {
                    self.channel_loading = false;
                    match res {
                        Ok(page) => self.channel_page = Some(page),
                        Err(e) => self.channel_error = Some(e),
                    }
                }
                BgMessage::StreamResolved(res) => {
                    self.resolving_stream = false;
                    match res {
                        Ok(stream) => {
                            self.load_resolved_stream(&stream);
                            self.start_chat_for_stream(&stream, ctx);
                            self.current_stream = Some(stream);
                            self.stream_error = None;
                            self.last_pointer_move = Instant::now();
                        }
                        Err(e) => self.stream_error = Some(e),
                    }
                }
                BgMessage::UserStatusLoaded(plat, res) => match res {
                    Ok(status) => {
                        if status.logged_in {
                            match plat {
                                PlatformKind::Soop => self.soop_user_status = Some(status),
                                _ => self.user_status = Some(status),
                            }
                            self.auth_error = None;
                            if self.sidebar_tab == SidebarTab::Following {
                                self.refresh_sidebar_lives(ctx);
                            }
                            if let Some(stream) = self.current_stream.clone()
                                && stream.platform == plat
                            {
                                self.start_chat_for_stream(&stream, ctx);
                            }
                        } else {
                            self.logout_platform(plat, ctx);
                        }
                    }
                    Err(e) => self.auth_error = Some(e),
                },
                BgMessage::LoginFinished(plat, res) => {
                    match plat {
                        PlatformKind::Soop => self.soop_login_in_progress = false,
                        _ => self.chzzk_login_in_progress = false,
                    }
                    match res {
                        Ok(true) => match plat {
                            PlatformKind::Soop => {
                                if let Some(cookies) = soop_auth::load_cookies() {
                                    self.soop.set_cookies(Some(&cookies));
                                    self.verify_user_status(PlatformKind::Soop, ctx);
                                    if self.sidebar_tab == SidebarTab::Following {
                                        self.refresh_sidebar_lives(ctx);
                                    }
                                } else {
                                    self.auth_error = Some(
                                        "저장된 SOOP 로그인 쿠키를 불러오지 못했습니다.".into(),
                                    );
                                }
                            }
                            _ => {
                                if let Some(cookies) = chzzk_auth::load_cookies() {
                                    self.chzzk.set_cookies(Some(&cookies));
                                    self.verify_user_status(PlatformKind::Chzzk, ctx);
                                    if self.sidebar_tab == SidebarTab::Following {
                                        self.refresh_sidebar_lives(ctx);
                                    }
                                } else {
                                    self.auth_error = Some(
                                        "저장된 네이버 로그인 쿠키를 불러오지 못했습니다.".into(),
                                    );
                                }
                            }
                        },
                        Ok(false) => {}
                        Err(e) => self.auth_error = Some(e),
                    }
                }
                BgMessage::FollowToggled(plat, ch_id, res) => {
                    self.follow_busy = false;
                    match res {
                        Ok(now_following) => {
                            self.auth_error = None;
                            if let Some(stream) = &mut self.current_stream
                                && stream.platform == plat
                                && stream.channel_id == ch_id
                            {
                                stream.is_following = Some(now_following);
                            }
                            if let Some(page) = &mut self.channel_page
                                && page.detail.platform == plat
                                && page.detail.channel_id.as_deref() == Some(ch_id.as_str())
                            {
                                let prev = page
                                    .detail
                                    .personal_data
                                    .as_ref()
                                    .and_then(|p| p.following.as_ref())
                                    .and_then(|f| f.following)
                                    .unwrap_or(!now_following);
                                if prev != now_following
                                    && let Some(cnt) = &mut page.detail.follower_count
                                {
                                    if now_following {
                                        *cnt = cnt.saturating_add(1);
                                    } else {
                                        *cnt = cnt.saturating_sub(1);
                                    }
                                }
                                page.detail.personal_data = Some(
                                    crate::platforms::chzzk::models::ChannelPersonalData {
                                        following: Some(
                                            crate::platforms::chzzk::models::FollowingState {
                                                following: Some(now_following),
                                            },
                                        ),
                                    },
                                );
                            }
                            if self.sidebar_tab == SidebarTab::Following {
                                self.refresh_sidebar_lives(ctx);
                            }
                        }
                        Err(e) => self.auth_error = Some(e),
                    }
                }
                BgMessage::EmojiPacksLoaded(ch_id, res) => {
                    if let Ok(packs) = res
                        && let Some(session) = &mut self.chat_session
                        && session.platform == PlatformKind::Chzzk
                        && session.channel_id == ch_id
                    {
                        session.set_emoji_packs(packs);
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut toggle_aot = false;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space)
                && self.view == MainView::Player
                && let Some(p) = &self.player
            {
                p.toggle_pause();
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::M)
                && let Some(p) = &self.player
            {
                p.toggle_mute();
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::T) {
                self.show_sidebar = !self.show_sidebar;
            }
            if i.key_pressed(egui::Key::A) {
                toggle_aot = true;
            }
            if i.key_pressed(egui::Key::C) && self.view == MainView::Player {
                self.show_chat = !self.show_chat;
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::F) && self.view == MainView::Player {
                let is_fs = i.viewport().fullscreen.unwrap_or(false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
            }
        });
        if toggle_aot {
            self.toggle_always_on_top(ctx);
        }
    }

    fn render_global_auth_toast(&mut self, ctx: &egui::Context) {
        if self.view != MainView::Home {
            return;
        }
        let Some(err) = self.auth_error.clone() else {
            return;
        };

        egui::Area::new(egui::Id::unique("global_auth_toast"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -20.0))
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, border_hairline()))
                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let (_, dismiss) =
                            error_banner(ui, "global_auth_err", &err, None, true);
                        if dismiss {
                            self.auth_error = None;
                        }
                    });
            });
    }
}

impl eframe::App for StreamViewerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_background(&ctx);
        self.handle_shortcuts(&ctx);

        let is_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));

        if !is_fullscreen {
            self.render_top_bar(ui, &ctx);
        }

        if self.show_sidebar && !is_fullscreen {
            self.render_sidebar(ui, &ctx);
        }

        if self.view == MainView::Player && self.show_chat {
            self.render_chat_panel(ui, &ctx);
        }

        match self.view {
            MainView::Home => self.render_home(ui, &ctx),
            MainView::Channel => self.render_channel(ui, &ctx),
            MainView::Player => self.render_player(ui, &ctx, is_fullscreen),
        }

        self.render_global_auth_toast(&ctx);
        let _ = Color32::TRANSPARENT;
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.chat_session.take();
        self.player.take();
    }
}

fn fetch_merged_lives<F1, F2>(f_chzzk: F1, f_soop: F2) -> Result<Vec<LiveSummary>, String>
where
    F1: FnOnce() -> anyhow::Result<Vec<LiveSummary>> + Send,
    F2: FnOnce() -> anyhow::Result<Vec<LiveSummary>> + Send,
{
    let (a, b) = thread::scope(|s| {
        let h1 = s.spawn(f_chzzk);
        let h2 = s.spawn(f_soop);
        (
            h1.join().unwrap_or_else(|_| Err(anyhow::anyhow!("CHZZK 조회 스레드 오류"))),
            h2.join().unwrap_or_else(|_| Err(anyhow::anyhow!("SOOP 조회 스레드 오류"))),
        )
    });
    merge_live_results(a, b)
}

fn merge_live_results(
    a: anyhow::Result<Vec<LiveSummary>>,
    b: anyhow::Result<Vec<LiveSummary>>,
) -> Result<Vec<LiveSummary>, String> {
    match (a, b) {
        (Ok(mut list_a), Ok(list_b)) => {
            list_a.extend(list_b);
            list_a.sort_by(|x, y| {
                y.concurrent_user_count
                    .unwrap_or(0)
                    .cmp(&x.concurrent_user_count.unwrap_or(0))
            });
            Ok(list_a)
        }
        (Ok(list_a), Err(_)) => Ok(list_a),
        (Err(_), Ok(list_b)) => Ok(list_b),
        (Err(e1), Err(e2)) => Err(format!("CHZZK: {e1:#} / SOOP: {e2:#}")),
    }
}
