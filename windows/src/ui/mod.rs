mod channel;
mod chat_panel;
mod home;
mod player_bar;
mod sidebar;
mod theme;
mod top_bar;
mod update_dialog;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use eframe::egui::{self, Align2, CornerRadius, Margin, Order, Stroke, Vec2};

use crate::image_cache::ThumbnailCache;
use crate::platforms::chat_types::ChatSession;
use crate::platforms::chzzk::api::{
    ChzzkClient, looks_like_channel_target, looks_like_video_target,
};
use crate::platforms::chzzk::auth as chzzk_auth;
use crate::platforms::chzzk::chat::connect_chzzk_chat;
use crate::platforms::chzzk::models::{
    CategorySummary, ChannelDetail, ChannelPageData, EmojiItem, LiveSummary, ResolvedMedia,
    ResolvedStream, UserStatus, VideoSummary,
};
use crate::player::mpv::MpvPlayer;

use theme::{BG_PANEL, RADIUS_CARD, border_hairline, configure_style, install_korean_font};
use update_dialog::UpdateUiState;
use widgets::error_banner;

const MAX_RECENT_SEARCHES: usize = 8;
const VOD_PAGE_SIZE: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainView {
    Home,
    Channel,
    Player,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LiveSort {
    Popular,
    Latest,
}

impl LiveSort {
    pub fn api_str(self) -> &'static str {
        match self {
            Self::Popular => "POPULAR",
            Self::Latest => "LATEST",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VodSort {
    Latest,
    Popular,
}

impl VodSort {
    pub fn api_str(self) -> &'static str {
        match self {
            Self::Latest => "LATEST",
            Self::Popular => "POPULAR",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum FeedMode {
    Popular,
    Following,
    Category(CategorySummary),
    Search(String),
}

enum BgMessage {
    SidebarLivesLoaded(Result<Vec<LiveSummary>, String>),
    FollowingLivesLoaded(Result<Vec<LiveSummary>, String>),
    FollowingChannelsLoaded(Result<Vec<ChannelDetail>, String>),
    HomeFeedLoaded {
        req_id: u64,
        res: Result<(Vec<LiveSummary>, Vec<ChannelDetail>), String>,
    },
    CategoriesLoaded(Result<Vec<CategorySummary>, String>),
    ChannelPageLoaded {
        req_id: u64,
        res: Result<ChannelPageData, String>,
    },
    ChannelVideosLoaded {
        channel_id: String,
        sort: VodSort,
        reset: bool,
        res: Result<(Vec<VideoSummary>, Option<u64>), String>,
    },
    MediaResolved {
        req_id: u64,
        res: Result<ResolvedMedia, String>,
    },
    UserStatusLoaded(Result<UserStatus, String>),
    LoginFinished(Result<bool, String>),
    FollowToggled(String, Result<bool, String>),
    EmojiPacksLoaded(String, Result<Vec<EmojiItem>, String>),
    UpdateChecked {
        manual: bool,
        res: Result<Option<crate::updater::AvailableUpdate>, String>,
    },
    UpdateInstallStatus(String),
    UpdateInstallProgress {
        downloaded: u64,
        total: u64,
    },
    UpdateInstallFinished(Result<(), String>),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct AppSettings {
    volume: f64,
    muted: bool,
    preferred_height: Option<i64>,
    use_llhls: bool,
    show_chat: bool,
    show_sidebar: bool,
    chat_font_large: bool,
    chat_show_timestamps: bool,
    chat_show_donations: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            volume: 80.0,
            muted: false,
            preferred_height: None,
            use_llhls: true,
            show_chat: true,
            show_sidebar: true,
            chat_font_large: false,
            chat_show_timestamps: false,
            chat_show_donations: true,
        }
    }
}

pub struct StreamViewerApp {
    pub(crate) chzzk: Arc<ChzzkClient>,
    pub(crate) player: Option<MpvPlayer>,
    pub(crate) player_init_error: Option<String>,
    pub(crate) thumbs: ThumbnailCache,

    pub(crate) view: MainView,
    pub(crate) last_browse_view: MainView,
    pub(crate) feed_mode: FeedMode,
    pub(crate) live_sort: LiveSort,
    pub(crate) search_input: String,
    pub(crate) recent_searches: Vec<String>,
    pub(crate) search_dropdown_open: bool,

    pub(crate) user_status: Option<UserStatus>,
    pub(crate) login_in_progress: bool,
    pub(crate) auth_error: Option<String>,
    pub(crate) follow_busy: bool,

    pub(crate) sidebar_lives: Vec<LiveSummary>,
    pub(crate) following_lives: Vec<LiveSummary>,
    pub(crate) following_channels: Vec<ChannelDetail>,
    pub(crate) sidebar_loading: bool,
    pub(crate) sidebar_error: Option<String>,
    pub(crate) sidebar_following_expanded: bool,
    pub(crate) sidebar_cats_expanded: bool,
    pub(crate) sidebar_show_more_follows: bool,

    pub(crate) home_lives: Vec<LiveSummary>,
    pub(crate) searched_channels: Vec<ChannelDetail>,
    pub(crate) home_loading: bool,
    pub(crate) home_error: Option<String>,
    home_req_id: u64,
    pub(crate) categories: Vec<CategorySummary>,

    pub(crate) channel_page: Option<ChannelPageData>,
    pub(crate) channel_loading: bool,
    pub(crate) channel_error: Option<String>,
    pub(crate) channel_notice: Option<String>,
    pub(crate) channel_last_requested_id: Option<String>,
    channel_req_id: u64,
    pub(crate) channel_vod_sort: VodSort,
    pub(crate) channel_vod_page: usize,
    pub(crate) channel_vod_loading_more: bool,
    pub(crate) channel_vod_has_more: bool,

    pub(crate) resolving_stream: bool,
    media_req_id: u64,
    pub(crate) stream_error: Option<String>,
    pub(crate) player_notice: Option<String>,
    pub(crate) current_media: Option<ResolvedMedia>,
    pub(crate) use_llhls: bool,
    pub(crate) preferred_height: Option<i64>,
    pub(crate) applied_preferred_for_url: Option<String>,

    pub(crate) show_sidebar: bool,
    pub(crate) show_chat: bool,
    pub(crate) theater_mode: bool,
    pub(crate) cinema_mode: bool,
    pub(crate) cinema_chat_open: bool,
    pub(crate) always_on_top: bool,
    pub(crate) chat_session: Option<ChatSession>,
    pub(crate) chat_input: String,
    pub(crate) chat_font_large: bool,
    pub(crate) chat_show_timestamps: bool,
    pub(crate) chat_show_donations: bool,
    pub(crate) chat_auto_scroll: bool,
    pub(crate) chat_scroll_to_bottom: bool,
    pub(crate) chat_focus_requested: bool,
    pub(crate) last_pointer_move: Instant,
    pub(crate) vod_seek_drag: Option<f64>,

    pub(crate) update_dialog_open: bool,
    pub(crate) update_state: UpdateUiState,
    pub(crate) update_available_badge: bool,

    last_saved_settings: AppSettings,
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

        let settings = load_app_settings();

        let (player, player_init_error) = match (&cc.gl, &cc.get_proc_address) {
            (Some(gl), Some(get_proc)) => {
                match MpvPlayer::new(Arc::clone(gl), Arc::clone(get_proc), cc.egui_ctx.clone()) {
                    Ok(p) => {
                        p.set_volume(settings.volume);
                        p.set_muted(settings.muted);
                        (Some(p), None)
                    }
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
            last_browse_view: MainView::Home,
            feed_mode: FeedMode::Popular,
            live_sort: LiveSort::Popular,
            search_input: String::new(),
            recent_searches: load_recent_searches(),
            search_dropdown_open: false,
            user_status: None,
            login_in_progress: false,
            auth_error: None,
            follow_busy: false,
            sidebar_lives: Vec::new(),
            following_lives: Vec::new(),
            following_channels: Vec::new(),
            sidebar_loading: false,
            sidebar_error: None,
            sidebar_following_expanded: true,
            sidebar_cats_expanded: true,
            sidebar_show_more_follows: false,
            home_lives: Vec::new(),
            searched_channels: Vec::new(),
            home_loading: false,
            home_error: None,
            home_req_id: 0,
            categories: Vec::new(),
            channel_page: None,
            channel_loading: false,
            channel_error: None,
            channel_notice: None,
            channel_last_requested_id: None,
            channel_req_id: 0,
            channel_vod_sort: VodSort::Latest,
            channel_vod_page: 0,
            channel_vod_loading_more: false,
            channel_vod_has_more: false,
            resolving_stream: false,
            media_req_id: 0,
            stream_error: None,
            player_notice: None,
            current_media: None,
            use_llhls: settings.use_llhls,
            preferred_height: settings.preferred_height,
            applied_preferred_for_url: None,
            show_sidebar: settings.show_sidebar,
            show_chat: settings.show_chat,
            theater_mode: false,
            cinema_mode: false,
            cinema_chat_open: false,
            always_on_top: false,
            chat_session: None,
            chat_input: String::new(),
            chat_font_large: settings.chat_font_large,
            chat_show_timestamps: settings.chat_show_timestamps,
            chat_show_donations: settings.chat_show_donations,
            chat_auto_scroll: true,
            chat_scroll_to_bottom: false,
            chat_focus_requested: false,
            last_pointer_move: Instant::now(),
            vod_seek_drag: None,
            update_dialog_open: false,
            update_state: UpdateUiState::Idle,
            update_available_badge: false,
            last_saved_settings: settings,
            bg_tx,
            bg_rx,
        };

        app.refresh_sidebar(&cc.egui_ctx);
        app.load_categories(&cc.egui_ctx);
        app.load_home_feed(FeedMode::Popular, &cc.egui_ctx);
        if has_cookies {
            app.verify_user_status(&cc.egui_ctx);
        }
        app.start_update_check(false, &cc.egui_ctx);
        app
    }

    pub(crate) fn start_update_check(&mut self, manual: bool, ctx: &egui::Context) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking | UpdateUiState::Installing { .. }
        ) {
            if manual {
                self.update_dialog_open = true;
            }
            return;
        }
        self.update_state = UpdateUiState::Checking;
        if manual {
            self.update_dialog_open = true;
        }
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::updater::check_for_update().map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("업데이트 확인 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::UpdateChecked { manual, res });
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_update_install(
        &mut self,
        update: crate::updater::AvailableUpdate,
        ctx: &egui::Context,
    ) {
        if matches!(self.update_state, UpdateUiState::Installing { .. }) {
            return;
        }
        let total = update.package.size;
        self.update_state = UpdateUiState::Installing {
            status: "업데이트 준비 중...".into(),
            downloaded: 0,
            total,
        };
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let tx_ev = tx.clone();
            let ctx_ev = ctx.clone();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::updater::download_verify_and_launch_helper(&update, |ev| {
                    match ev {
                        crate::updater::UpdateInstallEvent::Status(s) => {
                            let _ = tx_ev.send(BgMessage::UpdateInstallStatus(s));
                        }
                        crate::updater::UpdateInstallEvent::Progress { downloaded, total } => {
                            let _ = tx_ev.send(BgMessage::UpdateInstallProgress {
                                downloaded,
                                total,
                            });
                        }
                    }
                    ctx_ev.request_repaint();
                })
                .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("업데이트 설치 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::UpdateInstallFinished(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn is_logged_in(&self) -> bool {
        self.user_status.as_ref().is_some_and(|u| u.logged_in)
    }

    pub(crate) fn current_live_channel_id(&self) -> Option<&str> {
        match self.current_media.as_ref()? {
            ResolvedMedia::Live(s) => Some(s.channel_id.as_str()),
            ResolvedMedia::Vod(_) => None,
        }
    }

    pub(crate) fn mini_player_visible(&self) -> bool {
        self.view != MainView::Player && self.current_media.is_some()
    }

    pub(crate) fn enter_mini_player(&mut self, ctx: &egui::Context) {
        if self.current_media.is_none() {
            return;
        }
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if is_fs {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.theater_mode = false;
        self.cinema_mode = false;
        self.cinema_chat_open = false;
        self.view = match self.last_browse_view {
            MainView::Channel if self.channel_page.is_some() => MainView::Channel,
            _ => MainView::Home,
        };
    }

    pub(crate) fn close_mini_player(&mut self) {
        if let Some(p) = &self.player {
            p.stop();
        }
        self.chat_session = None;
        self.current_media = None;
        self.stream_error = None;
        self.player_notice = None;
        self.vod_seek_drag = None;
        self.cinema_mode = false;
        self.cinema_chat_open = false;
    }

    pub(crate) fn chat_visible(&self) -> bool {
        if self.cinema_mode {
            self.cinema_chat_open
        } else {
            self.show_chat
        }
    }

    pub(crate) fn toggle_chat(&mut self) {
        if self.cinema_mode {
            self.cinema_chat_open = !self.cinema_chat_open;
        } else {
            self.show_chat = !self.show_chat;
        }
    }

    pub(crate) fn toggle_cinema_mode(&mut self, ctx: &egui::Context) {
        if self.cinema_mode {
            self.cinema_mode = false;
            self.cinema_chat_open = false;
        } else {
            let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            if is_fs {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.theater_mode = false;
            self.cinema_mode = true;
            self.cinema_chat_open = false;
        }
    }

    pub(crate) fn add_recent_search(&mut self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.recent_searches.retain(|x| x != q);
        self.recent_searches.insert(0, q.to_string());
        self.recent_searches.truncate(MAX_RECENT_SEARCHES);
        save_recent_searches(&self.recent_searches);
    }

    pub(crate) fn remove_recent_search(&mut self, query: &str) {
        self.recent_searches.retain(|x| x != query);
        save_recent_searches(&self.recent_searches);
    }

    pub(crate) fn clear_recent_searches(&mut self) {
        self.recent_searches.clear();
        save_recent_searches(&self.recent_searches);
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
        self.following_channels.clear();
        if let Some(media) = &mut self.current_media {
            media.set_is_following(None);
        }
        if let Some(page) = &mut self.channel_page {
            page.detail.personal_data = None;
        }
        if self.feed_mode == FeedMode::Following {
            self.feed_mode = FeedMode::Popular;
        }
        if let Some(ResolvedMedia::Live(stream)) = self.current_media.clone() {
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
        self.chat_auto_scroll = true;
        self.chat_scroll_to_bottom = true;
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
        if self.follow_busy || channel_id.is_empty() {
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
        self.channel_req_id = self.channel_req_id.wrapping_add(1);
        let req_id = self.channel_req_id;
        self.view = MainView::Channel;
        self.channel_loading = true;
        self.channel_error = None;
        self.channel_notice = None;
        self.channel_last_requested_id = Some(channel_id.clone());
        self.channel_vod_sort = VodSort::Latest;
        self.channel_vod_page = 0;
        self.channel_vod_has_more = true;
        self.channel_vod_loading_more = false;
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
            let _ = tx.send(BgMessage::ChannelPageLoaded { req_id, res });
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_channel_videos(&mut self, sort: VodSort, reset: bool, ctx: &egui::Context) {
        let Some(channel_id) = self
            .channel_page
            .as_ref()
            .and_then(|p| p.detail.channel_id.clone())
        else {
            return;
        };
        if self.channel_vod_loading_more {
            return;
        }
        let page = if reset { 0 } else { self.channel_vod_page + 1 };
        self.channel_vod_sort = sort;
        self.channel_vod_loading_more = true;

        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();
        let cid = channel_id.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk
                    .fetch_channel_videos(&cid, sort.api_str(), page, VOD_PAGE_SIZE)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("VOD 목록 조회 중 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::ChannelVideosLoaded {
                channel_id,
                sort,
                reset,
                res,
            });
            ctx.request_repaint();
        });
    }

    pub(crate) fn refresh_sidebar(&mut self, ctx: &egui::Context) {
        self.sidebar_loading = true;
        self.sidebar_error = None;

        let chzzk_a = Arc::clone(&self.chzzk);
        let tx_a = self.bg_tx.clone();
        let ctx_a = ctx.clone();
        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk_a.fetch_popular_lives(20).map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("생방송 목록 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx_a.send(BgMessage::SidebarLivesLoaded(res));
            ctx_a.request_repaint();
        });

        if self.chzzk.has_cookies() {
            let chzzk_b = Arc::clone(&self.chzzk);
            let tx_b = self.bg_tx.clone();
            let ctx_b = ctx.clone();
            thread::spawn(move || {
                let lives = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    chzzk_b.fetch_following_lives().map_err(|e| format!("{e:#}"))
                }))
                .unwrap_or_else(|_| Err("팔로우 생방송 조회 오류".into()));
                let _ = tx_b.send(BgMessage::FollowingLivesLoaded(lives));
                ctx_b.request_repaint();
            });

            let chzzk_c = Arc::clone(&self.chzzk);
            let tx_c = self.bg_tx.clone();
            let ctx_c = ctx.clone();
            thread::spawn(move || {
                let chs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    chzzk_c.fetch_following_channels(505).map_err(|e| format!("{e:#}"))
                }))
                .unwrap_or_else(|_| Err("팔로우 채널 조회 오류".into()));
                let _ = tx_c.send(BgMessage::FollowingChannelsLoaded(chs));
                ctx_c.request_repaint();
            });
        }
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
        self.home_req_id = self.home_req_id.wrapping_add(1);
        let req_id = self.home_req_id;
        self.feed_mode = mode.clone();
        self.home_loading = true;
        self.home_error = None;
        self.thumbs.clear_failed();

        let sort = self.live_sort.api_str().to_string();
        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match mode {
                FeedMode::Popular => chzzk
                    .fetch_lives(36, &sort)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Following => chzzk
                    .fetch_following_lives()
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Category(cat) => chzzk
                    .fetch_category_lives(&cat.category_type, &cat.category_id, 32, &sort)
                    .map(|l| (l, Vec::new()))
                    .map_err(|e| format!("{e:#}")),
                FeedMode::Search(kw) => {
                    let lives = chzzk.search_lives(&kw, 24).map_err(|e| format!("{e:#}"))?;
                    let channels = chzzk.search_channels(&kw, 12).unwrap_or_default();
                    Ok((lives, channels))
                }
            }))
            .unwrap_or_else(|_| Err("방송 목록 요청 중 내부 오류가 발생했습니다.".into()));

            let _ = tx.send(BgMessage::HomeFeedLoaded { req_id, res });
            ctx.request_repaint();
        });
    }

    pub(crate) fn submit_search_or_play(&mut self, ctx: &egui::Context) {
        self.search_dropdown_open = false;
        let trimmed = self.search_input.trim().to_string();
        if trimmed.is_empty() {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Popular, ctx);
            return;
        }
        if looks_like_video_target(&trimmed) {
            self.play_vod(trimmed, ctx);
        } else if looks_like_channel_target(&trimmed) {
            self.play_channel(trimmed, ctx);
        } else {
            self.add_recent_search(&trimmed);
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Search(trimmed), ctx);
        }
    }

    pub(crate) fn play_channel(&mut self, input: String, ctx: &egui::Context) {
        let trimmed = input.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.media_req_id = self.media_req_id.wrapping_add(1);
        let req_id = self.media_req_id;
        self.view = MainView::Player;
        self.resolving_stream = true;
        self.stream_error = None;
        self.player_notice = None;
        self.vod_seek_drag = None;
        self.last_pointer_move = Instant::now();

        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk
                    .resolve_live_stream(&trimmed)
                    .map(ResolvedMedia::Live)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("방송 정보 조회 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::MediaResolved { req_id, res });
            ctx.request_repaint();
        });
    }

    pub(crate) fn play_vod(&mut self, input: String, ctx: &egui::Context) {
        let trimmed = input.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.media_req_id = self.media_req_id.wrapping_add(1);
        let req_id = self.media_req_id;
        self.view = MainView::Player;
        self.resolving_stream = true;
        self.stream_error = None;
        self.player_notice = None;
        self.vod_seek_drag = None;
        self.last_pointer_move = Instant::now();

        let preferred_height = self.preferred_height;
        let chzzk = Arc::clone(&self.chzzk);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                chzzk
                    .resolve_vod_stream(&trimmed, preferred_height)
                    .map(ResolvedMedia::Vod)
                    .map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("VOD 정보 조회 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::MediaResolved { req_id, res });
            ctx.request_repaint();
        });
    }

    pub(crate) fn load_resolved_media(&mut self, media: &ResolvedMedia) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (url, referer, origin, cookie, is_vod) = match media {
            ResolvedMedia::Live(stream) => {
                let u = if self.use_llhls {
                    stream.llhls_url.as_deref().unwrap_or(&stream.hls_url)
                } else {
                    &stream.hls_url
                };
                (
                    u,
                    stream.http_referer.as_deref(),
                    stream.http_origin.as_deref(),
                    stream.http_cookie.as_deref(),
                    false,
                )
            }
            ResolvedMedia::Vod(vod) => (
                vod.stream_url.as_str(),
                vod.http_referer.as_deref(),
                vod.http_origin.as_deref(),
                vod.http_cookie.as_deref(),
                true,
            ),
        };
        self.applied_preferred_for_url = None;
        if let Err(e) = player.load_url_with_mode(
            url,
            referer,
            origin,
            cookie,
            is_vod,
            self.preferred_height,
        ) {
            self.stream_error = Some(format!("{e:#}"));
        }
    }

    pub(crate) fn copy_current_url(&mut self, ctx: &egui::Context) {
        if let Some(media) = &self.current_media {
            ctx.copy_text(media.web_url());
            self.player_notice = Some("링크를 클립보드에 복사했습니다.".into());
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        self.thumbs.poll(ctx);
        if let Some(session) = &mut self.chat_session {
            session.poll();
        }
        // Apply preferred resolution once video tracks arrive after switching media
        if let (Some(pref_h), Some(media), Some(player)) = (
            self.preferred_height,
            self.current_media.as_ref(),
            self.player.as_ref(),
        ) {
            let key = media.web_url();
            if self.applied_preferred_for_url.as_deref() != Some(key.as_str()) {
                let st = player.state();
                if st.has_video && !st.tracks.is_empty() && !st.audio_only {
                    player.apply_preferred_height(Some(pref_h));
                    self.applied_preferred_for_url = Some(key);
                }
            }
        }
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMessage::SidebarLivesLoaded(res) => {
                    self.sidebar_loading = false;
                    match res {
                        Ok(list) => self.sidebar_lives = list,
                        Err(e) => self.sidebar_error = Some(e),
                    }
                }
                BgMessage::FollowingLivesLoaded(res) => match res {
                    Ok(list) => self.following_lives = list,
                    Err(e) => self.sidebar_error = Some(format!("팔로잉 라이브 조회 실패: {e}")),
                },
                BgMessage::FollowingChannelsLoaded(res) => match res {
                    Ok(list) => self.following_channels = list,
                    Err(e) => self.sidebar_error = Some(format!("팔로잉 채널 조회 실패: {e}")),
                },
                BgMessage::HomeFeedLoaded { req_id, res } => {
                    if req_id != self.home_req_id {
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
                BgMessage::CategoriesLoaded(res) => {
                    if let Ok(cats) = res {
                        self.categories = cats;
                    }
                }
                BgMessage::ChannelPageLoaded { req_id, res } => {
                    if req_id != self.channel_req_id {
                        continue;
                    }
                    self.channel_loading = false;
                    match res {
                        Ok(page) => {
                            self.channel_vod_has_more = match page.videos_total_pages {
                                Some(tp) => 1 < tp,
                                None => page.videos.len() >= VOD_PAGE_SIZE,
                            };
                            self.channel_page = Some(page);
                        }
                        Err(e) => self.channel_error = Some(e),
                    }
                }
                BgMessage::ChannelVideosLoaded {
                    channel_id,
                    sort,
                    reset,
                    res,
                } => {
                    self.channel_vod_loading_more = false;
                    if let Some(page) = &mut self.channel_page
                        && page.detail.channel_id.as_deref() == Some(channel_id.as_str())
                        && sort == self.channel_vod_sort
                    {
                        match res {
                            Ok((list, total_pages)) => {
                                let next_page = if reset { 0 } else { self.channel_vod_page + 1 };
                                self.channel_vod_page = next_page;
                                page.videos_total_pages = total_pages;
                                self.channel_vod_has_more = match total_pages {
                                    Some(tp) => (next_page as u64) + 1 < tp,
                                    None => list.len() >= VOD_PAGE_SIZE,
                                };
                                if reset {
                                    page.videos = list;
                                } else {
                                    page.videos.extend(list);
                                }
                            }
                            Err(e) => self.channel_error = Some(e),
                        }
                    }
                }
                BgMessage::MediaResolved { req_id, res } => {
                    if req_id != self.media_req_id {
                        continue;
                    }
                    self.resolving_stream = false;
                    match res {
                        Ok(media) => {
                            self.load_resolved_media(&media);
                            match &media {
                                ResolvedMedia::Live(stream) => {
                                    self.start_chat_for_stream(stream, ctx);
                                }
                                ResolvedMedia::Vod(_) => {
                                    self.chat_session = None;
                                }
                            }
                            self.current_media = Some(media);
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
                            self.refresh_sidebar(ctx);
                            if let Some(ResolvedMedia::Live(stream)) = self.current_media.clone() {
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
                                self.refresh_sidebar(ctx);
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
                            if let Some(media) = &mut self.current_media
                                && media.channel_id() == ch_id
                            {
                                media.set_is_following(Some(now_following));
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
                            self.refresh_sidebar(ctx);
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
                BgMessage::UpdateChecked { manual, res } => match res {
                    Ok(Some(upd)) => {
                        self.update_available_badge = true;
                        self.update_state = UpdateUiState::Available(upd);
                        self.update_dialog_open = true;
                    }
                    Ok(None) => {
                        self.update_available_badge = false;
                        self.update_state = UpdateUiState::UpToDate;
                        if manual {
                            self.update_dialog_open = true;
                        }
                    }
                    Err(e) => {
                        if manual {
                            self.update_state = UpdateUiState::Error(e);
                            self.update_dialog_open = true;
                        } else {
                            self.update_state = UpdateUiState::Idle;
                        }
                    }
                },
                BgMessage::UpdateInstallStatus(s) => {
                    if let UpdateUiState::Installing { status, .. } = &mut self.update_state {
                        *status = s;
                    }
                }
                BgMessage::UpdateInstallProgress { downloaded, total } => {
                    if let UpdateUiState::Installing {
                        downloaded: d,
                        total: t,
                        ..
                    } = &mut self.update_state
                    {
                        *d = downloaded;
                        *t = total;
                    }
                }
                BgMessage::UpdateInstallFinished(res) => match res {
                    Ok(()) => {
                        // Helper verified `helper-ready` handshake; exit so it can replace & relaunch.
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => {
                        self.update_state = UpdateUiState::Error(e);
                        self.update_dialog_open = true;
                    }
                },
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut toggle_aot = false;
        let mut toggle_mini = false;
        let mut toggle_cinema = false;
        let is_vod = self.current_media.as_ref().is_some_and(ResolvedMedia::is_vod);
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
            if i.key_pressed(egui::Key::ArrowUp)
                && self.view == MainView::Player
                && let Some(p) = &self.player
            {
                let v = (p.state().volume + 5.0).clamp(0.0, 100.0);
                p.set_volume(v);
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::ArrowDown)
                && self.view == MainView::Player
                && let Some(p) = &self.player
            {
                let v = (p.state().volume - 5.0).clamp(0.0, 100.0);
                p.set_volume(v);
                self.last_pointer_move = Instant::now();
            }
            if is_vod
                && self.view == MainView::Player
                && let Some(p) = &self.player
            {
                if i.key_pressed(egui::Key::ArrowLeft) {
                    p.seek_relative(-10.0);
                    self.last_pointer_move = Instant::now();
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    p.seek_relative(10.0);
                    self.last_pointer_move = Instant::now();
                }
            }
            if i.key_pressed(egui::Key::T) && !self.theater_mode && !self.cinema_mode {
                self.show_sidebar = !self.show_sidebar;
            }
            if i.key_pressed(egui::Key::A) {
                toggle_aot = true;
            }
            if i.key_pressed(egui::Key::W) && self.view == MainView::Player {
                self.cinema_mode = false;
                self.cinema_chat_open = false;
                self.theater_mode = !self.theater_mode;
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::E) && self.view == MainView::Player {
                toggle_cinema = true;
            }
            if i.key_pressed(egui::Key::Escape)
                && self.view == MainView::Player
                && self.cinema_mode
                && !i.viewport().fullscreen.unwrap_or(false)
            {
                toggle_cinema = true;
            }
            if i.key_pressed(egui::Key::C) && self.view == MainView::Player && !is_vod {
                self.toggle_chat();
                self.last_pointer_move = Instant::now();
            }
            if i.key_pressed(egui::Key::J)
                && self.view == MainView::Player
                && !is_vod
                && self.chat_visible()
                && self.is_logged_in()
            {
                self.chat_focus_requested = true;
            }
            if i.key_pressed(egui::Key::F) && self.view == MainView::Player {
                let is_fs = i.viewport().fullscreen.unwrap_or(false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
            }
            if i.key_pressed(egui::Key::I) && self.current_media.is_some() {
                toggle_mini = true;
            }
        });
        if toggle_aot {
            self.toggle_always_on_top(ctx);
        }
        if toggle_cinema {
            self.toggle_cinema_mode(ctx);
            self.last_pointer_move = Instant::now();
        }
        if toggle_mini {
            if self.view == MainView::Player {
                self.enter_mini_player(ctx);
            } else {
                self.view = MainView::Player;
                self.last_pointer_move = Instant::now();
            }
        }
    }

    fn render_global_auth_toast(&mut self, ctx: &egui::Context) {
        if self.view != MainView::Home {
            return;
        }
        let Some(err) = self.auth_error.clone() else {
            return;
        };

        let bottom_offset = if self.mini_player_visible() {
            let mini_h = if self.player.as_ref().is_some_and(|p| p.state().audio_only) {
                64.0
            } else {
                let w = (ctx.content_rect().width() - 40.0).clamp(240.0, 320.0);
                (w * 9.0 / 16.0).round()
            };
            -(20.0 + mini_h + 12.0)
        } else {
            -20.0
        };

        egui::Area::new(egui::Id::unique("global_auth_toast"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-20.0, bottom_offset))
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
        let is_vod = self.current_media.as_ref().is_some_and(ResolvedMedia::is_vod);
        let in_cinema = self.view == MainView::Player && self.cinema_mode;
        let hide_chrome_for_theater = self.view == MainView::Player && self.theater_mode;

        if !is_fullscreen && !in_cinema {
            self.render_top_bar(ui, &ctx);
        }

        if !is_fullscreen && !in_cinema && !hide_chrome_for_theater {
            self.render_sidebar(ui, &ctx);
        }

        if self.view == MainView::Player && self.chat_visible() && !is_vod && !is_fullscreen {
            self.render_chat_panel(ui, &ctx);
        }

        if matches!(self.view, MainView::Home | MainView::Channel) {
            self.last_browse_view = self.view;
        }

        match self.view {
            MainView::Home => self.render_home(ui, &ctx),
            MainView::Channel => self.render_channel(ui, &ctx),
            MainView::Player => self.render_player(ui, &ctx, is_fullscreen),
        }

        let mini_visible = self.mini_player_visible();
        if mini_visible {
            self.render_mini_player(&ctx);
        }

        // Keep draining libmpv render updates when video isn't visible so audio doesn't stall.
        if let Some(player) = &self.player {
            let pb_state = player.state();
            let video_rendered =
                (self.view == MainView::Player || mini_visible) && !pb_state.audio_only;
            if pb_state.has_video && !video_rendered {
                let bridge = player.bridge();
                let cb_rect =
                    egui::Rect::from_min_size(ui.painter().clip_rect().min, Vec2::splat(1.0));
                let cb = egui::PaintCallback {
                    rect: cb_rect,
                    callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
                        bridge.skip_frame(painter.gl(), info.clip_rect_in_pixels());
                    })),
                };
                ui.painter().add(cb);
            }
        }

        self.render_global_auth_toast(&ctx);
        self.render_update_dialog(&ctx);
        self.save_settings_if_changed();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings_if_changed();
        self.chat_session.take();
        self.player.take();
    }
}

impl StreamViewerApp {
    fn current_settings(&self) -> AppSettings {
        let (volume, muted) = self
            .player
            .as_ref()
            .map(|p| {
                let st = p.state();
                (st.volume.round().clamp(0.0, 100.0), st.muted)
            })
            .unwrap_or((self.last_saved_settings.volume, self.last_saved_settings.muted));
        AppSettings {
            volume,
            muted,
            preferred_height: self.preferred_height,
            use_llhls: self.use_llhls,
            show_chat: self.show_chat,
            show_sidebar: self.show_sidebar,
            chat_font_large: self.chat_font_large,
            chat_show_timestamps: self.chat_show_timestamps,
            chat_show_donations: self.chat_show_donations,
        }
    }

    fn save_settings_if_changed(&mut self) {
        let current = self.current_settings();
        if current != self.last_saved_settings {
            save_app_settings(&current);
            self.last_saved_settings = current;
        }
    }
}

fn app_settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("stream_viewer").join("settings.json"))
}

fn load_app_settings() -> AppSettings {
    let Some(path) = app_settings_path() else {
        return AppSettings::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AppSettings::default();
    };
    let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
    settings.volume = if settings.volume.is_finite() {
        settings.volume.round().clamp(0.0, 100.0)
    } else {
        80.0
    };
    settings
}

fn save_app_settings(settings: &AppSettings) {
    let Some(path) = app_settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
}

fn recent_searches_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("stream_viewer").join("recent_searches.json"))
}

fn load_recent_searches() -> Vec<String> {
    let Some(path) = recent_searches_path() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .take(MAX_RECENT_SEARCHES)
        .collect()
}

fn save_recent_searches(items: &[String]) {
    let Some(path) = recent_searches_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(items) {
        let _ = std::fs::write(path, json);
    }
}
