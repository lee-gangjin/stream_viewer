use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
use eframe::egui_glow;

use crate::chzzk::api::ChzzkClient;
use crate::chzzk::models::{LiveSummary, ResolvedStream};
use crate::player::mpv::MpvPlayer;

enum BgMessage {
    LivesLoaded(Result<Vec<LiveSummary>, String>),
    StreamResolved(Result<ResolvedStream, String>),
}

pub struct ChzzkViewerApp {
    client: Arc<ChzzkClient>,
    player: Option<MpvPlayer>,
    player_init_error: Option<String>,

    channel_input: String,
    sidebar_filter: String,
    lives: Vec<LiveSummary>,
    lives_loading: bool,
    lives_error: Option<String>,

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
        let client = Arc::new(ChzzkClient::new());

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
            channel_input: String::new(),
            sidebar_filter: String::new(),
            lives: Vec::new(),
            lives_loading: false,
            lives_error: None,
            resolving_stream: false,
            stream_error: None,
            current_stream: None,
            use_llhls: true,
            show_sidebar: true,
            last_pointer_move: Instant::now(),
            bg_tx,
            bg_rx,
        };

        app.refresh_popular_lives(&cc.egui_ctx);
        app
    }

    fn refresh_popular_lives(&mut self, ctx: &egui::Context) {
        if self.lives_loading {
            return;
        }
        self.lives_loading = true;
        self.lives_error = None;

        let client = Arc::clone(&self.client);
        let tx = self.bg_tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                client.fetch_popular_lives(25).map_err(|e| format!("{e:#}"))
            }))
            .unwrap_or_else(|_| Err("인기 생방송 요청 중 내부 오류가 발생했습니다.".into()));
            let _ = tx.send(BgMessage::LivesLoaded(res));
            ctx.request_repaint();
        });
    }

    fn play_channel(&mut self, input: String, ctx: &egui::Context) {
        let trimmed = input.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.channel_input = trimmed.clone();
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

    fn poll_background(&mut self) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMessage::LivesLoaded(res) => {
                    self.lives_loading = false;
                    match res {
                        Ok(list) => self.lives = list,
                        Err(e) => self.lives_error = Some(e),
                    }
                }
                BgMessage::StreamResolved(res) => {
                    self.resolving_stream = false;
                    match res {
                        Ok(stream) => {
                            self.load_resolved_stream(&stream);
                            self.current_stream = Some(stream);
                            self.stream_error = None;
                        }
                        Err(e) => self.stream_error = Some(e),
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
            if i.key_pressed(egui::Key::F) {
                let is_fs = i.viewport().fullscreen.unwrap_or(false);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
            }
        });
    }
}

impl eframe::App for ChzzkViewerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_background();
        self.handle_shortcuts(&ctx);

        let is_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let pb_state = self.player.as_ref().map(|p| p.state()).unwrap_or_default();

        if !is_fullscreen {
            egui::Panel::top("top_bar")
                .exact_size(48.0)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            RichText::new("CHZZK")
                                .strong()
                                .size(17.0)
                                .color(Color32::from_rgb(0, 255, 163)),
                        );
                        ui.add_space(6.0);

                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.channel_input)
                                .desired_width(320.0)
                                .hint_text("채널 ID 또는 chzzk.naver.com/live/... 입력"),
                        );
                        let enter_pressed =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                        if (ui.button("재생").clicked() || enter_pressed)
                            && !self.resolving_stream
                        {
                            let target = self.channel_input.clone();
                            self.play_channel(target, &ctx);
                        }

                        if ui
                            .button(if self.show_sidebar {
                                "목록 숨김 (T)"
                            } else {
                                "목록 보기 (T)"
                            })
                            .clicked()
                        {
                            self.show_sidebar = !self.show_sidebar;
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pb_state.has_video && pb_state.video_w > 0 {
                                ui.label(
                                    RichText::new(format!(
                                        "{}x{} @ {:.0}fps | buf {:.1}s",
                                        pb_state.video_w,
                                        pb_state.video_h,
                                        pb_state.fps,
                                        pb_state.cache_duration
                                    ))
                                    .small()
                                    .color(Color32::from_gray(170)),
                                );
                            }
                            if let Some(stream) = &self.current_stream {
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} ({}명)",
                                        stream.channel_name,
                                        stream.live_title,
                                        stream.concurrent_users
                                    ))
                                    .color(Color32::from_gray(230)),
                                );
                            }
                        });
                    });
                });
        }

        if self.show_sidebar && !is_fullscreen {
            egui::Panel::left("live_sidebar")
                .default_size(290.0)
                .min_size(220.0)
                .max_size(420.0)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("인기 생방송").strong().size(15.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(!self.lives_loading, egui::Button::new("새로고침"))
                                .clicked()
                            {
                                self.refresh_popular_lives(&ctx);
                            }
                        });
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sidebar_filter)
                            .desired_width(f32::INFINITY)
                            .hint_text("채널 / 제목 / 카테고리 필터..."),
                    );
                    ui.separator();

                    if self.lives_loading && self.lives.is_empty() {
                        ui.label("불러오는 중...");
                    }
                    if let Some(err) = &self.lives_error {
                        ui.colored_label(Color32::from_rgb(255, 110, 110), err);
                    }

                    let filter_lower = self.sidebar_filter.trim().to_lowercase();
                    let mut clicked_channel: Option<String> = None;
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for live in &self.lives {
                            let Some(ch) = live.channel.as_ref() else {
                                continue;
                            };
                            let Some(ch_id) = ch.channel_id.as_ref() else {
                                continue;
                            };
                            let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
                            let title = live.live_title.as_deref().unwrap_or("Untitled");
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

                            let fill = if is_active {
                                Color32::from_rgb(24, 52, 42)
                            } else {
                                Color32::from_rgb(28, 30, 36)
                            };
                            let stroke = if is_active {
                                Stroke::new(1.0, Color32::from_rgb(0, 255, 163))
                            } else {
                                Stroke::new(1.0, Color32::from_rgb(44, 46, 54))
                            };

                            let resp = egui::Frame::new()
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(ch_name)
                                                .strong()
                                                .color(Color32::WHITE),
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
                                                    RichText::new(format!("{viewers}명"))
                                                        .small()
                                                        .color(Color32::from_rgb(0, 230, 150)),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(title)
                                            .small()
                                            .color(Color32::from_gray(205)),
                                    );
                                    if !cat.is_empty() {
                                        ui.label(
                                            RichText::new(cat)
                                                .small()
                                                .color(Color32::from_gray(135)),
                                        );
                                    }
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.clicked() {
                                clicked_channel = Some(ch_id.clone());
                            }
                            ui.add_space(4.0);
                        }
                    });

                    if let Some(ch_id) = clicked_channel {
                        self.play_channel(ch_id, &ctx);
                    }
                });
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

                if resp.hovered() && ctx.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    self.last_pointer_move = Instant::now();
                }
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
                            bridge.paint(painter.gl(), info.viewport_in_pixels());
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
                        "좌측 목록에서 방송을 선택하거나 상단에 채널 ID / URL을 입력하세요.",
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

                // Bottom overlay controls
                let show_controls = !pb_state.has_video
                    || pb_state.paused
                    || self.last_pointer_move.elapsed() < Duration::from_secs(3);

                if show_controls && self.player.is_some() {
                    if pb_state.has_video && !pb_state.paused {
                        ctx.request_repaint_after(Duration::from_millis(250));
                    }
                    let bar_rect = egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 12.0, (rect.bottom() - 54.0).max(rect.top())),
                        egui::pos2(rect.right() - 12.0, rect.bottom() - 10.0),
                    );

                    ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(14, 16, 20, 215))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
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
                                            .button(if pb_state.muted { "음소거 해제" } else { "음소거" })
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

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .button(if is_fullscreen {
                                                    "창모드 (F)"
                                                } else {
                                                    "전체화면 (F)"
                                                })
                                                .clicked()
                                            {
                                                ctx.send_viewport_cmd(
                                                    egui::ViewportCommand::Fullscreen(
                                                        !is_fullscreen,
                                                    ),
                                                );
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
                                                    .width(90.0)
                                                    .show_ui(ui, |ui| {
                                                        if ui
                                                            .selectable_label(
                                                                pb_state
                                                                    .tracks
                                                                    .iter()
                                                                    .all(|t| !t.selected),
                                                                "자동",
                                                            )
                                                            .clicked()
                                                        {
                                                            player.select_video_track(None);
                                                        }
                                                        for tr in &pb_state.tracks {
                                                            if ui
                                                                .selectable_label(
                                                                    tr.selected,
                                                                    tr.label(),
                                                                )
                                                                .clicked()
                                                            {
                                                                player
                                                                    .select_video_track(Some(tr.id));
                                                            }
                                                        }
                                                    });
                                            }
                                        },
                                    );
                                });
                            });
                    });
                }
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Drop MpvPlayer while GL context is still alive so FBO & render_ctx clean up safely.
        self.player.take();
    }
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(16, 17, 21);
    visuals.window_fill = Color32::from_rgb(20, 22, 27);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(24, 26, 32);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 37, 45);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 50, 62);
    visuals.selection.bg_fill = Color32::from_rgb(0, 180, 120);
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
