use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, RichText, Stroke, Vec2,
};
use eframe::egui_glow;

use crate::chzzk::api::{ChzzkClient, looks_like_channel_target};
use crate::chzzk::auth;
use crate::chzzk::models::{CategorySummary, LiveSummary, ResolvedStream, UserStatus};
use crate::image_cache::ThumbnailCache;
use crate::player::mpv::MpvPlayer;

const ACCENT: Color32 = Color32::from_rgb(0, 255, 163);
const BG_APP: Color32 = Color32::from_rgb(14, 15, 19);
const BG_PANEL: Color32 = Color32::from_rgb(20, 22, 27);
const BG_CARD: Color32 = Color32::from_rgb(26, 28, 35);
const BG_CARD_HOVER: Color32 = Color32::from_rgb(34, 37, 46);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(44, 47, 56);

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainView {
    Home,
    Player,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Popular,
    Following,
}

#[derive(Clone, PartialEq, Eq)]
enum FeedMode {
    Popular,
    Following,
    Category(CategorySummary),
    Search(String),
}

enum BgMessage {
    SidebarLivesLoaded(SidebarTab, Result<Vec<LiveSummary>, String>),
    HomeLivesLoaded(Result<Vec<LiveSummary>, String>),
    CategoriesLoaded(Result<Vec<CategorySummary>, String>),
    StreamResolved(Result<ResolvedStream, String>),
    UserStatusLoaded(Result<UserStatus, String>),
    LoginFinished(Result<bool, String>),
    FollowToggled(String, Result<bool, String>),
}

pub struct ChzzkViewerApp {
    client: Arc<ChzzkClient>,
    player: Option<MpvPlayer>,
    player_init_error: Option<String>,
    thumbs: ThumbnailCache,

    view: MainView,
    feed_mode: FeedMode,
    sidebar_tab: SidebarTab,
    search_input: String,
    sidebar_filter: String,

    user_status: Option<UserStatus>,
    login_in_progress: bool,
    auth_error: Option<String>,
    follow_busy: bool,

    sidebar_lives: Vec<LiveSummary>,
    following_lives: Vec<LiveSummary>,
    sidebar_loading: bool,
    sidebar_error: Option<String>,

    home_lives: Vec<LiveSummary>,
    home_loading: bool,
    home_error: Option<String>,
    categories: Vec<CategorySummary>,

    resolving_stream: bool,
    stream_error: Option<String>,
    current_stream: Option<ResolvedStream>,
    use_llhls: bool,

    show_sidebar: bool,
    last_pointer_move: Instant,

    bg_tx: Sender<BgMessage>,
    bg_rx: Receiver<BgMessage>,
}

impl ChzzkViewerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_korean_font(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let (bg_tx, bg_rx) = mpsc::channel();
        let initial_cookies = auth::load_cookies();
        let has_initial_cookies = initial_cookies.is_some();
        let client = Arc::new(ChzzkClient::new(initial_cookies.as_ref()));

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
            client,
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
            home_loading: false,
            home_error: None,
            categories: Vec::new(),
            resolving_stream: false,
            stream_error: None,
            current_stream: None,
            use_llhls: true,
            show_sidebar: true,
            last_pointer_move: Instant::now(),
            bg_tx,
            bg_rx,
        };

        app.refresh_sidebar_lives(&cc.egui_ctx);
        app.load_categories(&cc.egui_ctx);
        app.load_home_feed(FeedMode::Popular, &cc.egui_ctx);
        if has_initial_cookies {
            app.verify_user_status(&cc.egui_ctx);
        }
        app
    }

    fn is_logged_in(&self) -> bool {
        self.user_status.as_ref().is_some_and(|u| u.logged_in)
    }

    fn verify_user_status(&mut self, ctx: &egui::Context) {
        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client.fetch_user_status().map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("로그인 상태 확인 중 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::UserStatusLoaded(res));
            ctx.request_repaint();
        });
    }

    fn start_login(&mut self, ctx: &egui::Context) {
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

    fn logout(&mut self) {
        let _ = auth::clear_cookies();
        self.client.set_cookies(None);
        self.user_status = None;
        self.auth_error = None;
        self.following_lives.clear();
        if let Some(stream) = &mut self.current_stream {
            stream.is_following = None;
        }
        if self.feed_mode == FeedMode::Following {
            self.feed_mode = FeedMode::Popular;
        }
    }

    fn toggle_follow(&mut self, channel_id: String, target_follow: bool, ctx: &egui::Context) {
        if self.follow_busy {
            return;
        }
        self.follow_busy = true;
        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client
                    .set_follow(&channel_id, target_follow)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("팔로우 변경 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::FollowToggled(channel_id, res));
            ctx.request_repaint();
        });
    }

    fn refresh_sidebar_lives(&mut self, ctx: &egui::Context) {
        if self.sidebar_loading {
            return;
        }
        let tab = self.sidebar_tab;
        if tab == SidebarTab::Following && !self.is_logged_in() {
            return;
        }

        self.sidebar_loading = true;
        self.sidebar_error = None;

        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match tab {
                SidebarTab::Popular => client.fetch_popular_lives(25),
                SidebarTab::Following => client.fetch_following_lives(),
            }))
            .map(|r| r.map_err(|e| format!("{e:#}")))
            .unwrap_or_else(|_| Err("생방송 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::SidebarLivesLoaded(tab, res));
            ctx.request_repaint();
        });
    }

    fn load_categories(&mut self, ctx: &egui::Context) {
        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client.fetch_categories(14).map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("카테고리 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::CategoriesLoaded(res));
            ctx.request_repaint();
        });
    }

    fn load_home_feed(&mut self, mode: FeedMode, ctx: &egui::Context) {
        self.feed_mode = mode.clone();
        self.home_loading = true;
        self.home_error = None;
        self.thumbs.clear_failed();

        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match mode {
                FeedMode::Popular => client.fetch_popular_lives(32),
                FeedMode::Following => client.fetch_following_lives(),
                FeedMode::Category(cat) => {
                    client.fetch_category_lives(&cat.category_type, &cat.category_id, 32)
                }
                FeedMode::Search(kw) => client.search_lives(&kw, 32),
            }))
            .map(|r| r.map_err(|e| format!("{e:#}")))
            .unwrap_or_else(|_| Err("방송 목록 요청 중 내부 오류가 발생했습니다.".into()));

            let _ = tx.send(BgMessage::HomeLivesLoaded(res));
            ctx.request_repaint();
        });
    }

    fn submit_search_or_play(&mut self, ctx: &egui::Context) {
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

    fn play_channel(&mut self, input: String, ctx: &egui::Context) {
        let trimmed = input.trim().to_string();
        if trimmed.is_empty() || self.resolving_stream {
            return;
        }
        self.view = MainView::Player;
        self.resolving_stream = true;
        self.stream_error = None;

        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client.resolve_live_stream(&trimmed).map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("방송 정보 조회 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::StreamResolved(res));
            ctx.request_repaint();
        });
    }

    fn load_resolved_stream(&mut self, stream: &ResolvedStream) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let url = if self.use_llhls {
            stream.llhls_url.as_deref().unwrap_or(&stream.hls_url)
        } else {
            &stream.hls_url
        };
        if let Err(e) = player.load_url(url) {
            self.stream_error = Some(format!("{e:#}"));
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        self.thumbs.poll(ctx);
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
                BgMessage::HomeLivesLoaded(res) => {
                    self.home_loading = false;
                    match res {
                        Ok(list) => self.home_lives = list,
                        Err(e) => self.home_error = Some(e),
                    }
                }
                BgMessage::CategoriesLoaded(res) => {
                    if let Ok(cats) = res {
                        self.categories = cats;
                    }
                }
                BgMessage::StreamResolved(res) => {
                    self.resolving_stream = false;
                    match res {
                        Ok(stream) => {
                            self.load_resolved_stream(&stream);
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
                        } else {
                            self.logout();
                        }
                    }
                    Err(e) => self.auth_error = Some(e),
                },
                BgMessage::LoginFinished(res) => {
                    self.login_in_progress = false;
                    match res {
                        Ok(true) => {
                            if let Some(cookies) = auth::load_cookies() {
                                self.client.set_cookies(Some(&cookies));
                                self.verify_user_status(ctx);
                                if self.sidebar_tab == SidebarTab::Following {
                                    self.refresh_sidebar_lives(ctx);
                                }
                            } else {
                                self.auth_error =
                                    Some("저장된 네이버 로그인 쿠키를 불러오지 못했습니다.".into());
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
                            if let Some(stream) = &mut self.current_stream
                                && stream.channel_id == ch_id
                            {
                                stream.is_following = Some(now_following);
                            }
                            if self.sidebar_tab == SidebarTab::Following {
                                self.refresh_sidebar_lives(ctx);
                            }
                        }
                        Err(e) => self.auth_error = Some(e),
                    }
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space)
                && self.view == MainView::Player
                && let Some(p) = &self.player
            {
                p.toggle_pause();
            }
            if i.key_pressed(egui::Key::M)
                && let Some(p) = &self.player
            {
                p.toggle_mute();
            }
            if i.key_pressed(egui::Key::T) {
                self.show_sidebar = !self.show_sidebar;
            }
            if i.key_pressed(egui::Key::F) && self.view == MainView::Player {
                let is_fs = i.viewport().fullscreen.unwrap_or(false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
            }
        });
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("top_bar")
            .exact_size(52.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("CHZZK").strong().size(18.0).color(ACCENT),
                            )
                            .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.view = MainView::Home;
                    }

                    ui.add_space(6.0);

                    if ui
                        .selectable_label(self.view == MainView::Home, "홈")
                        .clicked()
                    {
                        self.view = MainView::Home;
                    }

                    if let Some(stream) = &self.current_stream {
                        let watching_label = format!("시청 중: {}", stream.channel_name);
                        if ui
                            .selectable_label(self.view == MainView::Player, watching_label)
                            .clicked()
                        {
                            self.view = MainView::Player;
                        }
                    }

                    ui.add_space(10.0);

                    let search_w = (ui.available_width() - 360.0).clamp(160.0, 380.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search_input)
                            .desired_width(search_w)
                            .hint_text("스트리머 / 방송 검색 또는 채널 ID · URL 입력"),
                    );
                    let enter_pressed =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    if ui.button("검색 / 재생").clicked() || enter_pressed {
                        self.submit_search_or_play(ctx);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(if self.show_sidebar {
                                "목록 닫기 (T)"
                            } else {
                                "목록 열기 (T)"
                            })
                            .clicked()
                        {
                            self.show_sidebar = !self.show_sidebar;
                        }

                        let logged_nick = self
                            .user_status
                            .as_ref()
                            .filter(|u| u.logged_in)
                            .map(|u| u.nickname.clone().unwrap_or_else(|| "로그인됨".into()));

                        if let Some(nick) = logged_nick {
                            if ui.button("로그아웃").clicked() {
                                self.logout();
                            }
                            ui.label(RichText::new(nick).strong().color(ACCENT));
                        } else if ui
                            .add_enabled(
                                !self.login_in_progress,
                                egui::Button::new(if self.login_in_progress {
                                    "로그인 중..."
                                } else {
                                    "네이버 로그인"
                                }),
                            )
                            .clicked()
                        {
                            self.start_login(ctx);
                        }

                        if let Some(err) = &self.auth_error {
                            ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                        }
                    });
                });
            });
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::left("live_sidebar")
            .default_size(270.0)
            .min_size(210.0)
            .max_size(380.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let prev_tab = self.sidebar_tab;
                    if ui
                        .selectable_label(self.sidebar_tab == SidebarTab::Popular, "인기")
                        .clicked()
                    {
                        self.sidebar_tab = SidebarTab::Popular;
                    }
                    if ui
                        .selectable_label(self.sidebar_tab == SidebarTab::Following, "팔로우")
                        .clicked()
                    {
                        self.sidebar_tab = SidebarTab::Following;
                    }
                    if self.sidebar_tab != prev_tab {
                        self.sidebar_error = None;
                        self.refresh_sidebar_lives(ctx);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.sidebar_loading, egui::Button::new("새로고침"))
                            .clicked()
                        {
                            self.refresh_sidebar_lives(ctx);
                        }
                    });
                });
                ui.add_space(4.0);

                if self.sidebar_tab == SidebarTab::Following && !self.is_logged_in() {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("팔로우 중인 생방송을 보려면\n네이버 로그인이 필요합니다.")
                            .small()
                            .color(Color32::from_gray(175)),
                    );
                    ui.add_space(6.0);
                    if ui
                        .add_enabled(!self.login_in_progress, egui::Button::new("네이버 로그인"))
                        .clicked()
                    {
                        self.start_login(ctx);
                    }
                    return;
                }

                ui.add(
                    egui::TextEdit::singleline(&mut self.sidebar_filter)
                        .desired_width(f32::INFINITY)
                        .hint_text("목록 내 빠른 필터..."),
                );
                ui.add_space(6.0);

                let active_list = match self.sidebar_tab {
                    SidebarTab::Popular => &self.sidebar_lives,
                    SidebarTab::Following => &self.following_lives,
                };

                if self.sidebar_loading && active_list.is_empty() {
                    ui.label(RichText::new("불러오는 중...").color(Color32::from_gray(170)));
                }
                if let Some(err) = &self.sidebar_error {
                    ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                }

                let filter_lower = self.sidebar_filter.trim().to_lowercase();
                let mut clicked_channel: Option<String> = None;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for live in active_list {
                        let Some(ch) = live.channel.as_ref() else {
                            continue;
                        };
                        let Some(ch_id) = ch.channel_id.as_ref() else {
                            continue;
                        };
                        let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
                        let title = live.live_title.as_deref().unwrap_or("제목 없음");
                        let cat = live.live_category_value.as_deref().unwrap_or("");
                        if !filter_lower.is_empty()
                            && !ch_name.to_lowercase().contains(&filter_lower)
                            && !title.to_lowercase().contains(&filter_lower)
                            && !cat.to_lowercase().contains(&filter_lower)
                        {
                            continue;
                        }

                        let is_active = self
                            .current_stream
                            .as_ref()
                            .is_some_and(|s| &s.channel_id == ch_id);
                        let viewers = live.concurrent_user_count.unwrap_or(0);
                        let adult = live.adult == Some(true);

                        let frame = egui::Frame::new()
                            .fill(if is_active {
                                Color32::from_rgb(20, 48, 38)
                            } else {
                                BG_CARD
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if is_active { ACCENT } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(8.0);

                        let resp = frame
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(ch_name).strong().color(Color32::WHITE),
                                        )
                                        .truncate(),
                                    );
                                    if adult {
                                        ui.label(
                                            RichText::new("19")
                                                .small()
                                                .color(Color32::from_rgb(255, 100, 100)),
                                        );
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format_viewers(viewers))
                                                    .small()
                                                    .color(ACCENT),
                                            );
                                        },
                                    );
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(title).small().color(Color32::from_gray(200)),
                                    )
                                    .truncate(),
                                );
                                if !cat.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(cat).small().color(Color32::from_gray(130)),
                                        )
                                        .truncate(),
                                    );
                                }
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);

                        if resp.clicked() {
                            clicked_channel = Some(ch_id.clone());
                        }
                        ui.add_space(5.0);
                    }
                });

                if let Some(ch_id) = clicked_channel {
                    self.play_channel(ch_id, ctx);
                }
            });
    }

    fn render_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(18, 14)),
            )
            .show(ui, |ui| {
                // Header & Category filter chips
                ui.horizontal(|ui| {
                    let heading = match &self.feed_mode {
                        FeedMode::Popular => "인기 생방송".to_string(),
                        FeedMode::Following => "팔로우 중인 생방송".to_string(),
                        FeedMode::Category(cat) => format!("{} 생방송", cat.category_value),
                        FeedMode::Search(kw) => format!("'{kw}' 검색 결과"),
                    };
                    ui.label(RichText::new(heading).strong().size(19.0).color(Color32::WHITE));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.home_loading, egui::Button::new("새로고침"))
                            .clicked()
                        {
                            let mode = self.feed_mode.clone();
                            self.load_home_feed(mode, ctx);
                        }
                    });
                });

                ui.add_space(8.0);

                // Category chips row
                let mut next_mode: Option<FeedMode> = None;
                egui::ScrollArea::horizontal()
                    .id_salt("category_chips")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(self.feed_mode == FeedMode::Popular, "전체 인기")
                                .clicked()
                            {
                                next_mode = Some(FeedMode::Popular);
                            }
                            if self.is_logged_in()
                                && ui
                                    .selectable_label(
                                        self.feed_mode == FeedMode::Following,
                                        "팔로우 중",
                                    )
                                    .clicked()
                            {
                                next_mode = Some(FeedMode::Following);
                            }
                            for cat in &self.categories {
                                let selected = matches!(
                                    &self.feed_mode,
                                    FeedMode::Category(c) if c.category_id == cat.category_id
                                );
                                if ui.selectable_label(selected, &cat.category_value).clicked() {
                                    next_mode = Some(FeedMode::Category(cat.clone()));
                                }
                            }
                        });
                    });

                if let Some(mode) = next_mode {
                    self.load_home_feed(mode, ctx);
                }

                ui.add_space(10.0);

                if self.home_loading {
                    ui.label(RichText::new("방송 목록을 불러오는 중...").color(Color32::from_gray(180)));
                    return;
                }
                if let Some(err) = &self.home_error {
                    ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                    return;
                }
                if self.home_lives.is_empty() {
                    ui.label(
                        RichText::new("표시할 생방송이 없습니다.").color(Color32::from_gray(160)),
                    );
                    return;
                }

                let avail_w = (ui.available_width() - 18.0).max(240.0);
                let spacing = 14.0;
                let cols = ((avail_w / 290.0).floor() as usize).clamp(1, 4);
                let card_w = ((avail_w - spacing * (cols - 1) as f32) / cols as f32).floor();
                let thumb_h = (card_w * 9.0 / 16.0).round();

                let current_channel_id = self
                    .current_stream
                    .as_ref()
                    .map(|s| s.channel_id.clone());
                let mut clicked_channel: Option<String> = None;

                egui::ScrollArea::vertical()
                    .id_salt("home_grid")
                    .show(ui, |ui| {
                        for chunk in self.home_lives.chunks(cols) {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = spacing;
                                for live in chunk {
                                    if let Some(ch_id) = render_live_card(
                                        ui,
                                        live,
                                        card_w,
                                        thumb_h,
                                        current_channel_id.as_deref(),
                                        &mut self.thumbs,
                                        &self.client,
                                        ctx,
                                    ) {
                                        clicked_channel = Some(ch_id);
                                    }
                                }
                            });
                            ui.add_space(spacing);
                        }
                    });

                if let Some(ch_id) = clicked_channel {
                    self.play_channel(ch_id, ctx);
                }
            });
    }

    fn render_control_bar_contents(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pb_state: &crate::player::mpv::PlaybackState,
        is_fullscreen: bool,
    ) {
        ui.horizontal_centered(|ui| {
            if let Some(player) = &self.player {
                if ui
                    .button(if pb_state.paused { "재생" } else { "일시정지" })
                    .clicked()
                {
                    player.toggle_pause();
                }

                if ui.button("정지").clicked() {
                    player.stop();
                }

                if ui
                    .button(if pb_state.muted {
                        "음소거 해제"
                    } else {
                        "음소거"
                    })
                    .clicked()
                {
                    player.toggle_mute();
                }

                let mut vol = pb_state.volume;
                if ui
                    .add(
                        egui::Slider::new(&mut vol, 0.0..=100.0)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .changed()
                {
                    player.set_volume(vol);
                }
                ui.label(RichText::new(format!("{vol:.0}%")).small());
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(if is_fullscreen {
                        "창모드 (F)"
                    } else {
                        "전체화면 (F)"
                    })
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fullscreen));
                }

                let llhls_label = if self.use_llhls {
                    "저지연(LL-HLS)"
                } else {
                    "일반(HLS)"
                };
                if ui.button(llhls_label).clicked() {
                    self.use_llhls = !self.use_llhls;
                    if let Some(stream) = self.current_stream.clone() {
                        self.load_resolved_stream(&stream);
                    }
                }

                if let Some(player) = &self.player
                    && !pb_state.tracks.is_empty()
                {
                    let current_label = pb_state
                        .tracks
                        .iter()
                        .find(|t| t.selected)
                        .map(|t| t.label())
                        .unwrap_or_else(|| "화질".into());

                    egui::ComboBox::from_id_salt("quality_select")
                        .selected_text(current_label)
                        .width(92.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    pb_state.tracks.iter().all(|t| !t.selected),
                                    "자동",
                                )
                                .clicked()
                            {
                                player.select_video_track(None);
                            }
                            for tr in &pb_state.tracks {
                                if ui.selectable_label(tr.selected, tr.label()).clicked() {
                                    player.select_video_track(Some(tr.id));
                                }
                            }
                        });
                }
            });
        });
    }

    fn render_player(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_fullscreen: bool) {
        let pb_state = self.player.as_ref().map(|p| p.state()).unwrap_or_default();

        // In windowed mode, place info bar + control bar below the video so nothing overlaps the stream.
        if !is_fullscreen {
            egui::Panel::bottom("stream_info_bar")
                .exact_size(46.0)
                .frame(
                    egui::Frame::new()
                        .fill(BG_PANEL)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .inner_margin(egui::Margin::symmetric(14, 6)),
                )
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let mut follow_action: Option<(String, bool)> = None;
                        if let Some(stream) = &self.current_stream {
                            ui.label(
                                RichText::new(&stream.channel_name)
                                    .strong()
                                    .color(ACCENT),
                            );
                            if let Some(is_following) = stream.is_following {
                                let label = if is_following { "팔로잉 ✓" } else { "+ 팔로우" };
                                if ui
                                    .add_enabled(!self.follow_busy, egui::Button::new(label))
                                    .clicked()
                                {
                                    follow_action = Some((stream.channel_id.clone(), !is_following));
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&stream.live_title)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .truncate(),
                            );
                            if !stream.category.is_empty() {
                                ui.label(
                                    RichText::new(format!("· {}", stream.category))
                                        .small()
                                        .color(Color32::from_gray(170)),
                                );
                            }
                            ui.label(
                                RichText::new(format!(
                                    "· {}",
                                    format_viewers(stream.concurrent_users)
                                ))
                                .small()
                                .color(Color32::from_gray(170)),
                            );
                        } else {
                            ui.label(
                                RichText::new("재생 중인 방송이 없습니다.")
                                    .color(Color32::from_gray(150)),
                            );
                        }

                        if let Some((ch_id, target)) = follow_action {
                            self.toggle_follow(ch_id, target, ctx);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("홈으로").clicked() {
                                self.view = MainView::Home;
                            }
                            if pb_state.has_video && pb_state.video_w > 0 {
                                let fps_text = if pb_state.fps > 0.5 {
                                    format!("@ {:.0}fps", pb_state.fps)
                                } else {
                                    String::new()
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{}x{} {} | buf {:.1}s",
                                        pb_state.video_w,
                                        pb_state.video_h,
                                        fps_text,
                                        pb_state.cache_duration
                                    ))
                                    .small()
                                    .color(Color32::from_gray(170)),
                                );
                            }
                        });
                    });
                });

            if self.player.is_some() {
                egui::Panel::bottom("player_controls")
                    .exact_size(38.0)
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::from_rgb(15, 17, 22))
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .inner_margin(egui::Margin::symmetric(14, 5)),
                    )
                    .show(ui, |ui| {
                        self.render_control_bar_contents(ui, ctx, &pb_state, false);
                    });
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let resp = ui.interact(
                    rect,
                    ui.scope_id().with("video_surface"),
                    egui::Sense::click(),
                );

                if resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fullscreen));
                }

                if let Some(player) = &self.player
                    && pb_state.has_video
                {
                    let bridge = player.bridge();
                    let cb = egui::PaintCallback {
                        rect,
                        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                            bridge.paint(
                                painter.gl(),
                                info.viewport_in_pixels(),
                                info.clip_rect_in_pixels(),
                            );
                        })),
                    };
                    ui.painter().add(cb);
                }

                // Status / error banners
                if let Some(err) = self
                    .player_init_error
                    .as_ref()
                    .or(self.stream_error.as_ref())
                    .or(pb_state.last_error.as_ref())
                {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        err,
                        FontId::proportional(15.0),
                        Color32::from_rgb(255, 120, 120),
                    );
                } else if self.resolving_stream {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "방송 정보를 불러오는 중...",
                        FontId::proportional(16.0),
                        Color32::from_gray(220),
                    );
                } else if !pb_state.has_video {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "홈 또는 좌측 목록에서 방송을 선택해 주세요.",
                        FontId::proportional(15.0),
                        Color32::from_gray(150),
                    );
                } else if pb_state.buffering {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "버퍼링 중...",
                        FontId::proportional(15.0),
                        Color32::from_gray(220),
                    );
                }

                // Fullscreen-only auto-hiding overlay controls
                if is_fullscreen && self.player.is_some() {
                    let top_bar_rect = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.right(), (rect.top() + 44.0).min(rect.bottom())),
                    );
                    let bar_rect = egui::Rect::from_min_max(
                        egui::pos2(rect.left(), (rect.bottom() - 44.0).max(rect.top())),
                        rect.max,
                    );
                    let popup_open = egui::Popup::is_any_open(ctx);
                    let pointer_active = ctx.input(|i| {
                        let pos_in_video = i.pointer.hover_pos().is_some_and(|p| rect.contains(p));
                        let pos_on_controls = i
                            .pointer
                            .hover_pos()
                            .is_some_and(|p| bar_rect.contains(p) || top_bar_rect.contains(p));
                        (pos_in_video && i.pointer.delta() != Vec2::ZERO) || pos_on_controls
                    });
                    if pointer_active || popup_open {
                        self.last_pointer_move = Instant::now();
                    }

                    let show_controls = !pb_state.has_video
                        || pb_state.paused
                        || popup_open
                        || self.last_pointer_move.elapsed() < Duration::from_secs(3);

                    if show_controls {
                        if pb_state.has_video && !pb_state.paused && !popup_open {
                            ctx.request_repaint_after(Duration::from_millis(250));
                        }

                        ui.scope_builder(egui::UiBuilder::new().max_rect(top_bar_rect), |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(10, 12, 16, 185))
                                .inner_margin(egui::Margin::symmetric(14, 8))
                                .show(ui, |ui| {
                                    ui.horizontal_centered(|ui| {
                                        if let Some(stream) = &self.current_stream {
                                            ui.label(
                                                RichText::new(&stream.channel_name)
                                                    .strong()
                                                    .color(ACCENT),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&stream.live_title)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                });
                        });

                        ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(10, 12, 16, 215))
                                .corner_radius(CornerRadius::ZERO)
                                .inner_margin(egui::Margin::symmetric(14, 6))
                                .show(ui, |ui| {
                                    self.render_control_bar_contents(ui, ctx, &pb_state, true);
                                });
                        });
                    }
                }
            });
    }
}

impl eframe::App for ChzzkViewerApp {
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

        match self.view {
            MainView::Home => self.render_home(ui, &ctx),
            MainView::Player => self.render_player(ui, &ctx, is_fullscreen),
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.player.take();
    }
}

fn render_live_card(
    ui: &mut egui::Ui,
    live: &LiveSummary,
    card_w: f32,
    thumb_h: f32,
    current_channel_id: Option<&str>,
    thumbs: &mut ThumbnailCache,
    client: &Arc<ChzzkClient>,
    ctx: &egui::Context,
) -> Option<String> {
    let ch = live.channel.as_ref()?;
    let ch_id = ch.channel_id.as_ref()?;
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let title = live.live_title.as_deref().unwrap_or("제목 없음");
    let cat = live.live_category_value.as_deref().unwrap_or("");
    let viewers = live.concurrent_user_count.unwrap_or(0);
    let adult = live.adult == Some(true);
    let is_active = current_channel_id == Some(ch_id.as_str());

    let card_resp = ui.push_id(ch_id, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(card_w, thumb_h + 68.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let outer_rect = ui.available_rect_before_wrap();
                let hovered = ui.rect_contains_pointer(outer_rect);

                let frame = egui::Frame::new()
                    .fill(if hovered { BG_CARD_HOVER } else { BG_CARD })
                    .stroke(Stroke::new(
                        1.0,
                        if is_active || hovered {
                            ACCENT
                        } else {
                            BORDER_SUBTLE
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(8.0);

                frame.show(ui, |ui| {
                    let inner_w = (card_w - 16.0).max(80.0);
                    let inner_h = (inner_w * 9.0 / 16.0).round();
                    ui.set_width(inner_w);

                    let (thumb_rect, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, inner_h), egui::Sense::hover());

                    if let Some(thumb_url) = live.thumbnail_url(360)
                        && let Some(tex) = thumbs.get_or_request(&thumb_url, client, ctx)
                    {
                        let img = egui::Image::new(tex)
                            .fit_to_exact_size(thumb_rect.size())
                            .corner_radius(CornerRadius::same(6));
                        img.paint_at(ui, thumb_rect);
                    } else {
                        ui.painter().rect_filled(
                            thumb_rect,
                            CornerRadius::same(6),
                            Color32::from_rgb(18, 20, 26),
                        );
                    }

                    let badge_pos = egui::pos2(thumb_rect.left() + 8.0, thumb_rect.top() + 8.0);
                    let live_badge_rect =
                        egui::Rect::from_min_size(badge_pos, Vec2::new(38.0, 18.0));
                    ui.painter().rect_filled(
                        live_badge_rect,
                        CornerRadius::same(4),
                        Color32::from_rgb(225, 42, 60),
                    );
                    ui.painter().text(
                        live_badge_rect.center(),
                        Align2::CENTER_CENTER,
                        "LIVE",
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );

                    let viewer_text = format_viewers(viewers);
                    let viewer_rect = egui::Rect::from_min_size(
                        egui::pos2(live_badge_rect.right() + 5.0, badge_pos.y),
                        Vec2::new((viewer_text.chars().count() as f32 * 8.0 + 14.0).max(46.0), 18.0),
                    );
                    ui.painter().rect_filled(
                        viewer_rect,
                        CornerRadius::same(4),
                        Color32::from_rgba_unmultiplied(10, 12, 16, 200),
                    );
                    ui.painter().text(
                        viewer_rect.center(),
                        Align2::CENTER_CENTER,
                        viewer_text,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );

                    if adult {
                        let adult_rect = egui::Rect::from_min_size(
                            egui::pos2(thumb_rect.right() - 30.0, badge_pos.y),
                            Vec2::new(22.0, 18.0),
                        );
                        ui.painter().rect_filled(
                            adult_rect,
                            CornerRadius::same(4),
                            Color32::from_rgb(200, 50, 50),
                        );
                        ui.painter().text(
                            adult_rect.center(),
                            Align2::CENTER_CENTER,
                            "19",
                            FontId::proportional(11.0),
                            Color32::WHITE,
                        );
                    }

                    ui.add_space(7.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(inner_w, 19.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title)
                                        .strong()
                                        .size(13.5)
                                        .color(Color32::WHITE),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.add_space(3.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(inner_w, 17.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let name_max_w = if cat.is_empty() {
                                inner_w
                            } else {
                                (inner_w * 0.56).floor()
                            };
                            ui.allocate_ui_with_layout(
                                Vec2::new(name_max_w, 17.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(ch_name)
                                                .small()
                                                .color(Color32::from_gray(205)),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                            if !cat.is_empty() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(cat)
                                                    .small()
                                                    .color(Color32::from_gray(135)),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            }
                        },
                    );
                });
            },
        )
        .response
    });

    let click_resp = card_resp
        .inner
        .interact(egui::Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);

    if click_resp.clicked() {
        Some(ch_id.clone())
    } else {
        None
    }
}

fn format_viewers(count: u64) -> String {
    if count >= 10_000 {
        format!("{:.1}만명", count as f64 / 10_000.0)
    } else {
        format!("{count}명")
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 37, 45);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 50, 62);
    visuals.selection.bg_fill = Color32::from_rgb(0, 175, 115);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    ctx.set_visuals(visuals);
}

fn install_korean_font(ctx: &egui::Context) {
    let font_candidates = [
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\gulim.ttc",
    ];
    for path in font_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "korean".to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "korean".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("korean".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}
