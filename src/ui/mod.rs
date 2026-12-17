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
use crate::platforms::chat_types::ChatSession;
use crate::platforms::chzzk::api::{ChzzkClient, looks_like_channel_target};
use crate::platforms::chzzk::auth as chzzk_auth;
use crate::platforms::chzzk::chat::connect_chzzk_chat;
use crate::platforms::chzzk::models::{
    CategorySummary, ChannelDetail, ChannelPageData, EmojiItem, LiveSummary, ResolvedStream,
    UserStatus,
};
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
    SidebarLivesLoaded(SidebarTab, Result<Vec<LiveSummary>, String>),
    HomeFeedLoaded(Result<(Vec<LiveSummary>, Vec<ChannelDetail>), String>),
    CategoriesLoaded(Result<Vec<CategorySummary>, String>),
    ChannelPageLoaded(Result<ChannelPageData, String>),
    StreamResolved(Result<ResolvedStream, String>),
    UserStatusLoaded(Result<UserStatus, String>),
    LoginFinished(Result<bool, String>),
    FollowToggled(String, Result<bool, String>),
    EmojiPacksLoaded(String, Result<Vec<EmojiItem>, String>),
}

pub struct StreamViewerApp {
    pub(crate) chzzk: Arc<ChzzkClient>,
    pub(crate) player: Option<MpvPlayer>,
    pub(crate) player_init_error: Option<String>,
    pub(crate) thumbs: ThumbnailCache,

    pub(crate) view: MainView,
    pub(crate) feed_mode: FeedMode,
    pub(crate) sidebar_tab: SidebarTab,
    pub(crate) search_input: String,
    pub(crate) sidebar_filter: String,

    pub(crate) user_status: Option<UserStatus>,
    pub(crate) login_in_progress: bool,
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
        let initial_cookies = chzzk_auth::load_cookies();
        let has_cookies = initial_cookies.is_some();
        let chzzk = Arc::new(ChzzkClient::new(initial_cookies.as_ref()));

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
            chzzk,
            player,
            player_init_error,
            thumbs: ThumbnailCache::new(),
            view: MainView::Home,
            feed_mode: FeedMode::Popular,
            sidebar_tab: SidebarTab::Popular,
            search_input: String::new(),
            sidebar_filter: String::new(),
            user_status: None,
            login_in_progress: false,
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
        if has_cookies {
            app.verify_user_status(&cc.egui_ctx);
        }
        app
    }

    pub(crate) fn is_logged_in(&self) -> bool {
        self.user_status.as_ref().is_some_and(|u| u.logged_in)
    }

    pub(crate) fn verify_user_status(&mut self, ctx: &egui::Context) {
        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk.fetch_user_status().map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("로그인 상태 확인 중 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::UserStatusLoaded(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_login(&mut self, ctx: &egui::Context) {
        if self.login_in_progress {
            return;
        }
        self.login_in_progress = true;
        self.auth_error = None;

        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("실행 파일 경로 확인 실패: {e}"))?;
                let status = std::process::Command::new(exe)
                    .arg("--login")
                    .status()
                    .map_err(|e| format!("로그인 창 실행 실패: {e}"))?;
                Ok::<bool, String>(status.success())
            }))
            .unwrap_or_else(|_| Err("로그인 프로세스 실행 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::LoginFinished(res));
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

    pub(crate) fn logout(&mut self, ctx: &egui::Context) {
        let _ = chzzk_auth::clear_cookies();
        self.chzzk.set_cookies(None);
        self.user_status = None;
        self.auth_error = None;
        self.following_lives.clear();
        if let Some(stream) = &mut self.current_stream {
            stream.is_following = None;
        }
        if let Some(page) = &mut self.channel_page {
            page.detail.personal_data = None;
        }
        if self.feed_mode == FeedMode::Following {
            self.feed_mode = FeedMode::Popular;
        }
        if let Some(stream) = self.current_stream.clone() {
            self.start_chat_for_stream(&stream, ctx);
        }
    }

    fn start_chat_for_stream(&mut self, stream: &ResolvedStream, ctx: &egui::Context) {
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

    pub(crate) fn toggle_follow(
        &mut self,
        channel_id: String,
        target_follow: bool,
        ctx: &egui::Context,
    ) {
        if self.follow_busy {
            return;
        }
        self.follow_busy = true;
        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk
                    .set_follow(&channel_id, target_follow)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("팔로우 변경 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::FollowToggled(channel_id, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn open_channel_page(&mut self, channel_id: String, ctx: &egui::Context) {
        self.view = MainView::Channel;
        self.channel_loading = true;
        self.channel_error = None;
        self.channel_notice = None;
        self.thumbs.clear_failed();

        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk
                    .fetch_channel_page(&channel_id)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("채널 정보 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::ChannelPageLoaded(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn refresh_sidebar_lives(&mut self, ctx: &egui::Context) {
        let tab = self.sidebar_tab;
        if tab == SidebarTab::Following && !self.is_logged_in() {
            return;
        }

        self.sidebar_loading = true;
        self.sidebar_error = None;

        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match tab {
                SidebarTab::Popular => chzzk.fetch_popular_lives(25).map_err(|e| format!("{e:#}")),
                SidebarTab::Following => chzzk.fetch_following_lives().map_err(|e| format!("{e:#}")),
            }))
            .unwrap_or_else(|_| Err("생방송 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::SidebarLivesLoaded(tab, res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_categories(&mut self, ctx: &egui::Context) {
        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk.fetch_categories(14).map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("카테고리 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::CategoriesLoaded(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_home_feed(&mut self, mode: FeedMode, ctx: &egui::Context) {
        self.feed_mode = mode.clone();
        self.home_loading = true;
        self.home_error = None;
        self.thumbs.clear_failed();

        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match mode {
                FeedMode::Popular => chzzk
                    .fetch_popular_lives(32)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Following => chzzk
                    .fetch_following_lives()
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Category(cat) => chzzk
                    .fetch_category_lives(&cat.category_type, &cat.category_id, 32)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Search(kw) => {
                    let lives = chzzk.search_lives(&kw, 24).map_err(|e| format!("{e:#}"))?;
                    let channels = chzzk.search_channels(&kw, 10).unwrap_or_default();
                    Ok((lives, channels))
                }
            }))
            .unwrap_or_else(|_| Err("방송 목록 요청 중 내부 오류가 발생했습니다.".into()));

            let _ = tx.send(BgMessage::HomeFeedLoaded(res));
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
        if looks_like_channel_target(&trimmed) {
            self.play_channel(trimmed, ctx);
        } else {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Search(trimmed), ctx);
        }
    }

    pub(crate) fn play_channel(&mut self, input: String, ctx: &egui::Context) {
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
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk.resolve_live_stream(&trimmed).map_err(|e| format!("{e:#}"))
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
        let url = if self.use_llhls {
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
                BgMessage::SidebarLivesLoaded(tab, res) => {
                    self.sidebar_loading = false;
                    match res {
                        Ok(list) => match tab {
                            SidebarTab::Popular => self.sidebar_lives = list,
                            SidebarTab::Following => self.following_lives = list,
                        },
                        Err(e) => self.sidebar_error = Some(e),
                    }
                }
                BgMessage::HomeFeedLoaded(res) => {
                    self.home_loading = false;
                    match res {
                        Ok((lives, channels)) => {
                            self.home_lives = lives;
                            self.searched_channels = channels;
                        }
                        Err(e) => self.home_error = Some(e),
                    }
                }
                BgMessage::CategoriesLoaded(res) => {
                    if let Ok(cats) = res {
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
                BgMessage::UserStatusLoaded(res) => match res {
                    Ok(status) => {
                        if status.logged_in {
                            self.user_status = Some(status);
                            self.auth_error = None;
                            if self.sidebar_tab == SidebarTab::Following {
                                self.refresh_sidebar_lives(ctx);
                            }
                            if let Some(stream) = self.current_stream.clone() {
                                self.start_chat_for_stream(&stream, ctx);
                            }
                        } else {
                            self.logout(ctx);
                        }
                    }
                    Err(e) => self.auth_error = Some(e),
                },
                BgMessage::LoginFinished(res) => {
                    self.login_in_progress = false;
                    match res {
                        Ok(true) => {
                            if let Some(cookies) = chzzk_auth::load_cookies() {
                                self.chzzk.set_cookies(Some(&cookies));
                                self.verify_user_status(ctx);
                                if self.sidebar_tab == SidebarTab::Following {
                                    self.refresh_sidebar_lives(ctx);
                                }
                            } else {
                                self.auth_error = Some(
                                    "저장된 네이버 로그인 쿠키를 불러오지 못했습니다.".into(),
                                );
                            }
                        }
                        Ok(false) => {}
                        Err(e) => self.auth_error = Some(e),
                    }
                }
                BgMessage::FollowToggled(ch_id, res) => {
                    self.follow_busy = false;
                    match res {
                        Ok(now_following) => {
                            self.auth_error = None;
                            if let Some(stream) = &mut self.current_stream
                                && stream.channel_id == ch_id
                            {
                                stream.is_following = Some(now_following);
                            }
                            if let Some(page) = &mut self.channel_page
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
