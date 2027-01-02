use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RectAlign,
    Sense, Stroke, StrokeKind, Vec2, emath,
    text::{LayoutJob, TextFormat, TextWrapping},
};
use eframe::egui_glow;

use crate::platforms::chzzk::models::ResolvedMedia;

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CARD_LG, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_soft, bg_overlay, bold_font, border_hairline, font,
    format_time_clock, format_uptime_full, format_viewers, lerp_color, with_alpha,
};
use super::widgets::{
    PillStyle, allocate_badge, custom_volume_slider, error_banner, icon_button, notice_banner,
    paint_badge, paint_badge_right_aligned, paint_bottom_scrim, paint_icon_cinema,
    paint_icon_close, paint_icon_fullscreen, paint_icon_gear, paint_icon_link,
    paint_icon_mini_player, paint_icon_pin, paint_icon_play_pause, paint_icon_skip,
    paint_icon_stop, paint_icon_theater, paint_icon_volume, paint_top_scrim, pill_button_sized,
};
use super::{MainView, StreamViewerApp};

const VOD_SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

impl StreamViewerApp {
    pub fn render_player(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_fullscreen: bool) {
        let pb_state = self.player.as_ref().map(|p| p.state()).unwrap_or_default();
        let is_vod = self.current_media.as_ref().is_some_and(ResolvedMedia::is_vod);

        // Windowed mode: CHZZK-style stream/VOD info bar docked directly below video
        if !is_fullscreen && !self.theater_mode && !self.cinema_mode && self.current_media.is_some() {
            self.render_player_info_bar(ui, ctx);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();

                let top_overlay_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right(), (rect.top() + 56.0).min(rect.bottom())),
                );
                let floating_bar_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 14.0, (rect.bottom() - 72.0).max(rect.top())),
                    Pos2::new(
                        (rect.right() - 14.0).max(rect.left() + 14.0),
                        (rect.bottom() - 12.0).max(rect.top()),
                    ),
                );

                let popup_open = egui::Popup::is_any_open(ctx);
                let (in_video, on_controls, pointer_moved) = ctx.input(|i| {
                    let pos = i.pointer.hover_pos();
                    let in_v = pos.is_some_and(|p| rect.contains(p));
                    let on_c = pos
                        .is_some_and(|p| floating_bar_rect.contains(p) || top_overlay_rect.contains(p));
                    let moved = i.pointer.delta() != Vec2::ZERO;
                    (in_v, on_c, moved)
                });

                if (in_video && pointer_moved)
                    || on_controls
                    || popup_open
                    || self.vod_seek_drag.is_some()
                {
                    self.last_pointer_move = Instant::now();
                }

                let has_overlay_err = self.player_init_error.is_some()
                    || self.stream_error.is_some()
                    || pb_state.last_error.is_some();

                let show_controls = !pb_state.has_video
                    || pb_state.paused
                    || self.resolving_stream
                    || has_overlay_err
                    || popup_open
                    || on_controls
                    || self.vod_seek_drag.is_some()
                    || (in_video && self.last_pointer_move.elapsed() < Duration::from_millis(2500));

                if show_controls
                    && pb_state.has_video
                    && !pb_state.paused
                    && !popup_open
                    && !on_controls
                {
                    ctx.request_repaint_after(Duration::from_millis(150));
                }

                let controls_alpha = ctx.animate_bool_with_time_and_easing(
                    ui.make_persistent_id("player_controls_vis"),
                    show_controls,
                    0.22,
                    emath::easing::cubic_out,
                );

                // Video surface interaction (underlays controls)
                let video_resp = ui.interact(
                    rect,
                    ui.scope_id().with("video_surface"),
                    Sense::click(),
                );
                if !on_controls {
                    if video_resp.clicked() {
                        self.last_pointer_move = Instant::now();
                    }
                    if video_resp.double_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fullscreen));
                    }
                }

                // Render video frame via libmpv OpenGL FBO bridge (hidden in radio mode to avoid frozen frame)
                if let Some(player) = &self.player
                    && pb_state.has_video
                    && !pb_state.audio_only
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

                // Subtle top-right LIVE badge in windowed mode (mirrors real CHZZK player)
                if !is_fullscreen
                    && !self.theater_mode
                    && !self.cinema_mode
                    && !is_vod
                    && pb_state.has_video
                    && controls_alpha < 0.25
                {
                    paint_badge_right_aligned(
                        ui.painter(),
                        Pos2::new(rect.right() - 14.0, rect.top() + 14.0),
                        "LIVE",
                        bold_font(FONT_META),
                        LIVE_RED,
                        Color32::WHITE,
                        6.0,
                        20.0,
                        RADIUS_BADGE,
                    );
                }

                // Radio mode overlay hint when audio-only is enabled
                if pb_state.audio_only && pb_state.has_video {
                    let msg = "라디오 모드 (오디오 전용 재생 중)";
                    let g = ui
                        .painter()
                        .layout_no_wrap(msg.to_owned(), bold_font(15.0), ACCENT);
                    let w = g.size().x + 36.0;
                    paint_badge(
                        ui.painter(),
                        Pos2::new(rect.center().x - w * 0.5, rect.center().y - 20.0),
                        msg,
                        bold_font(15.0),
                        bg_overlay(),
                        ACCENT,
                        18.0,
                        40.0,
                        RADIUS_CARD,
                    );
                }

                // Center status / error overlay
                if let Some(err) = self
                    .player_init_error
                    .as_ref()
                    .or(self.stream_error.as_ref())
                    .or(pb_state.last_error.as_ref())
                    .cloned()
                {
                    let box_w = (rect.width() - 64.0).clamp(260.0, 520.0);
                    let err_rect = Rect::from_center_size(rect.center(), Vec2::new(box_w, 96.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(err_rect), |ui| {
                        let retry_target = self.current_media.as_ref().map(|m| match m {
                            ResolvedMedia::Live(s) => (false, s.channel_id.clone()),
                            ResolvedMedia::Vod(v) => (true, v.video_no.to_string()),
                        });
                        let (retry, dismiss) = error_banner(
                            ui,
                            "player_stream_err",
                            &err,
                            retry_target.as_ref().map(|_| "다시 연결"),
                            self.stream_error.is_some(),
                        );
                        if dismiss {
                            self.stream_error = None;
                        }
                        if retry && let Some((retry_vod, id)) = retry_target {
                            if retry_vod {
                                self.play_vod(id, ctx);
                            } else {
                                self.play_channel(id, ctx);
                            }
                        }
                    });
                } else if self.resolving_stream {
                    let msg = if is_vod {
                        "VOD 정보를 불러오는 중..."
                    } else {
                        "방송 정보를 불러오는 중..."
                    };
                    let g = ui
                        .painter()
                        .layout_no_wrap(msg.to_owned(), font(FONT_BODY), TEXT_PRIMARY);
                    let w = g.size().x + 32.0;
                    paint_badge(
                        ui.painter(),
                        Pos2::new(rect.center().x - w * 0.5, rect.center().y - 18.0),
                        msg,
                        font(FONT_BODY),
                        bg_overlay(),
                        TEXT_PRIMARY,
                        16.0,
                        36.0,
                        RADIUS_CARD,
                    );
                } else if !pb_state.has_video {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "홈 또는 좌측 목록에서 방송이나 VOD를 선택해 주세요.",
                        font(15.0),
                        TEXT_SECONDARY,
                    );
                } else if pb_state.buffering {
                    let galley = ui.painter().layout_no_wrap(
                        "버퍼링 중...".to_owned(),
                        font(FONT_BODY),
                        TEXT_PRIMARY,
                    );
                    let w = galley.size().x + 28.0;
                    paint_badge(
                        ui.painter(),
                        Pos2::new(rect.center().x - w * 0.5, rect.center().y - 17.0),
                        "버퍼링 중...",
                        font(FONT_BODY),
                        bg_overlay(),
                        TEXT_PRIMARY,
                        14.0,
                        34.0,
                        RADIUS_CARD,
                    );
                }

                // Inline notice / auth toast floating just above the control bar
                let mut toast_y = floating_bar_rect.top() - 48.0;
                if let Some(notice) = self.player_notice.clone() {
                    let toast_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 20.0, toast_y),
                        Pos2::new((rect.left() + 380.0).min(rect.right() - 20.0), toast_y + 38.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(toast_rect), |ui| {
                        if notice_banner(ui, "player_notice_toast", &notice) {
                            self.player_notice = None;
                        }
                    });
                    toast_y -= 44.0;
                }
                if let Some(err) = self.auth_error.clone() {
                    let toast_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 20.0, toast_y),
                        Pos2::new((rect.left() + 480.0).min(rect.right() - 20.0), toast_y + 38.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(toast_rect), |ui| {
                        let (_, dismiss) = error_banner(ui, "player_auth_toast", &err, None, true);
                        if dismiss {
                            self.auth_error = None;
                        }
                    });
                }

                // Top & Bottom YouTube/CHZZK-style Fading Overlay Controls
                if controls_alpha > 0.01 {
                    // 1) Compact top scrim (always in fullscreen/theater; light title/home in windowed)
                    paint_top_scrim(ui.painter(), rect, 74.0, (185.0 * controls_alpha) as u8);
                    let top_inner = top_overlay_rect.shrink2(Vec2::new(16.0, 10.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(top_inner), |ui| {
                        let mut go_home = false;
                        let mut open_channel: Option<String> = None;

                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_2;

                            if (is_fullscreen || self.theater_mode || self.cinema_mode)
                                && let Some(media) = &self.current_media
                            {
                                let (badge_txt, badge_bg) = match media {
                                    ResolvedMedia::Live(_) => ("LIVE", LIVE_RED),
                                    ResolvedMedia::Vod(_) => ("VOD", BG_SURFACE),
                                };
                                allocate_badge(
                                    ui,
                                    badge_txt,
                                    bold_font(FONT_META),
                                    with_alpha(badge_bg, controls_alpha),
                                    with_alpha(Color32::WHITE, controls_alpha),
                                    6.0,
                                    20.0,
                                    RADIUS_BADGE,
                                );

                                let ch_g = ui.painter().layout_no_wrap(
                                    media.channel_name().to_owned(),
                                    bold_font(14.0),
                                    with_alpha(ACCENT, controls_alpha),
                                );
                                let (ch_r, ch_resp) = ui.allocate_exact_size(
                                    Vec2::new(ch_g.size().x + 6.0, 26.0),
                                    Sense::click(),
                                );
                                ui.painter().galley(
                                    Pos2::new(ch_r.left() + 3.0, ch_r.center().y - ch_g.size().y * 0.5),
                                    ch_g,
                                    with_alpha(ACCENT, controls_alpha),
                                );
                                if ch_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    open_channel = Some(media.channel_id().to_owned());
                                }

                                let title_avail = (ui.available_width() - 230.0).max(60.0);
                                let mut job = LayoutJob::single_section(
                                    media.title().to_owned(),
                                    TextFormat {
                                        font_id: bold_font(14.0),
                                        color: with_alpha(TEXT_PRIMARY, controls_alpha),
                                        ..Default::default()
                                    },
                                );
                                job.wrap = TextWrapping {
                                    max_width: title_avail,
                                    max_rows: 1,
                                    overflow_character: Some('…'),
                                    ..Default::default()
                                };
                                let tg = ui.painter().layout_job(job);
                                let (tr, _) = ui.allocate_exact_size(
                                    Vec2::new(tg.size().x.min(title_avail), 24.0),
                                    Sense::hover(),
                                );
                                ui.painter().galley(
                                    Pos2::new(tr.left(), tr.center().y - tg.size().y * 0.5),
                                    tg,
                                    TEXT_PRIMARY,
                                );
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                if faded_pill(
                                    ui,
                                    ui.make_persistent_id("player_home_btn"),
                                    if is_fullscreen { "창모드 / 홈" } else { "홈으로" },
                                    false,
                                    true,
                                    controls_alpha,
                                )
                                .clicked()
                                {
                                    go_home = true;
                                }

                                if pb_state.has_video && pb_state.video_w > 0 {
                                    let fps_text = if pb_state.fps > 0.5 {
                                        format!(" @ {:.0}fps", pb_state.fps)
                                    } else {
                                        String::new()
                                    };
                                    let stats = format!(
                                        "{}x{}{} · buf {:.1}s",
                                        pb_state.video_w,
                                        pb_state.video_h,
                                        fps_text,
                                        pb_state.cache_duration
                                    );
                                    ui.label(
                                        egui::RichText::new(stats)
                                            .font(font(FONT_META))
                                            .color(with_alpha(TEXT_SECONDARY, controls_alpha)),
                                    );
                                }
                            });
                        });

                        if go_home {
                            if is_fullscreen {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                            }
                            self.theater_mode = false;
                            self.cinema_mode = false;
                            self.cinema_chat_open = false;
                            self.view = MainView::Home;
                        }
                        if let Some(ch_id) = open_channel {
                            if is_fullscreen {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                            }
                            self.theater_mode = false;
                            self.cinema_mode = false;
                            self.cinema_chat_open = false;
                            self.open_channel_page(ch_id, ctx);
                        }
                    });

                    // 2) Bottom gradient scrim + seek/progress bar + floating rounded control bar
                    if self.player.is_some() {
                        paint_bottom_scrim(
                            ui.painter(),
                            rect,
                            108.0,
                            0.0,
                            (230.0 * controls_alpha) as u8,
                        );

                        ui.painter().rect(
                            floating_bar_rect,
                            CornerRadius::same(RADIUS_CARD_LG),
                            with_alpha(bg_overlay(), controls_alpha),
                            Stroke::new(1.0, with_alpha(border_hairline(), controls_alpha)),
                            StrokeKind::Inside,
                        );

                        // Neon-green seek / progress bar strip directly above buttons
                        let bar_rect = Rect::from_min_max(
                            Pos2::new(floating_bar_rect.left() + 14.0, floating_bar_rect.top() + 5.0),
                            Pos2::new(floating_bar_rect.right() - 14.0, floating_bar_rect.top() + 19.0),
                        );
                        self.render_seek_bar(ui, bar_rect, &pb_state, is_vod, controls_alpha);

                        // Control buttons row
                        let controls_rect = Rect::from_min_max(
                            Pos2::new(floating_bar_rect.left() + 12.0, floating_bar_rect.top() + 20.0),
                            Pos2::new(floating_bar_rect.right() - 12.0, floating_bar_rect.bottom() - 4.0),
                        );
                        ui.scope_builder(egui::UiBuilder::new().max_rect(controls_rect), |ui| {
                            self.render_floating_control_bar(
                                ui,
                                ctx,
                                &pb_state,
                                is_vod,
                                is_fullscreen,
                                controls_alpha,
                            );
                        });
                    }
                }
            });
    }

    fn render_player_info_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(media) = self.current_media.clone() else {
            return;
        };
        let mut follow_action: Option<(String, bool)> = None;
        let mut open_channel: Option<String> = None;
        let mut want_copy = false;

        let info_resp = egui::Panel::bottom("player_info_bar")
            .exact_size(78.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(18, 12)),
            )
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // Row 1: Title + actions (link copy, follow)
                    ui.horizontal(|ui| {
                        let badge_txt = if media.is_vod() { "VOD" } else { "LIVE" };
                        let badge_bg = if media.is_vod() { BG_SURFACE } else { LIVE_RED };
                        allocate_badge(
                            ui,
                            badge_txt,
                            bold_font(FONT_META),
                            badge_bg,
                            Color32::WHITE,
                            6.0,
                            19.0,
                            RADIUS_BADGE,
                        );

                        let title_max = (ui.available_width() - 220.0).max(80.0);
                        let mut job = LayoutJob::single_section(
                            media.title().to_owned(),
                            TextFormat {
                                font_id: bold_font(15.5),
                                color: TEXT_PRIMARY,
                                ..Default::default()
                            },
                        );
                        job.wrap = TextWrapping {
                            max_width: title_max,
                            max_rows: 1,
                            overflow_character: Some('…'),
                            ..Default::default()
                        };
                        let tg = ui.painter().layout_job(job);
                        let (tr, _) = ui.allocate_exact_size(
                            Vec2::new(tg.size().x.min(title_max), 22.0),
                            Sense::hover(),
                        );
                        ui.painter()
                            .galley(Pos2::new(tr.left(), tr.center().y - tg.size().y * 0.5), tg, TEXT_PRIMARY);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_2;

                            if let Some(is_following) = media.is_following() {
                                let lbl = if self.follow_busy {
                                    "처리 중..."
                                } else if is_following {
                                    "팔로잉 ✓"
                                } else {
                                    "+ 팔로우"
                                };
                                if pill_button_sized(
                                    ui,
                                    ui.make_persistent_id("info_follow_btn"),
                                    lbl,
                                    is_following,
                                    !self.follow_busy,
                                    if is_following {
                                        PillStyle::Accent
                                    } else {
                                        PillStyle::Neutral
                                    },
                                    28.0,
                                    12.0,
                                    FONT_META,
                                )
                                .clicked()
                                {
                                    follow_action = Some((media.channel_id().to_owned(), !is_following));
                                }
                            }

                            if icon_button(
                                ui,
                                ui.make_persistent_id("info_copy_link"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                paint_icon_link,
                            )
                            .on_hover_text("주소 복사")
                            .clicked()
                            {
                                want_copy = true;
                            }
                        });
                    });

                    // Row 2: Clickable streamer + mint category + viewers/uptime OR VOD views/date/duration
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        let ch_g = ui.painter().layout_no_wrap(
                            media.channel_name().to_owned(),
                            bold_font(FONT_BODY),
                            TEXT_PRIMARY,
                        );
                        let (ch_r, ch_resp) = ui.allocate_exact_size(
                            Vec2::new(ch_g.size().x + 2.0, 20.0),
                            Sense::click(),
                        );
                        let ch_col = if ch_resp.hovered() {
                            ACCENT
                        } else {
                            TEXT_PRIMARY
                        };
                        ui.painter().galley(
                            Pos2::new(ch_r.left(), ch_r.center().y - ch_g.size().y * 0.5),
                            ch_g,
                            ch_col,
                        );
                        if ch_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("채널 페이지 열기")
                            .clicked()
                        {
                            open_channel = Some(media.channel_id().to_owned());
                        }

                        if !media.category().is_empty() {
                            allocate_badge(
                                ui,
                                media.category(),
                                bold_font(FONT_META),
                                accent_soft(),
                                ACCENT,
                                6.0,
                                18.0,
                                RADIUS_BADGE,
                            );
                        }

                        let meta = match &media {
                            ResolvedMedia::Live(s) => {
                                let mut m = format!("시청자 {}", format_viewers(s.concurrent_users));
                                if let Some(up) =
                                    s.open_date.as_deref().and_then(format_uptime_full)
                                {
                                    m.push_str(&format!("  ·  {up}"));
                                }
                                m
                            }
                            ResolvedMedia::Vod(v) => {
                                let mut m = format!("조회 {}", format_viewers(v.read_count));
                                if let Some(d) =
                                    v.publish_date.as_deref().and_then(|s| s.split(' ').next())
                                {
                                    m.push_str(&format!("  ·  {d}"));
                                }
                                if v.duration_secs > 0 {
                                    m.push_str(&format!(
                                        "  ·  {}",
                                        format_time_clock(v.duration_secs)
                                    ));
                                }
                                m
                            }
                        };
                        ui.label(
                            egui::RichText::new(meta)
                                .font(font(FONT_META))
                                .color(TEXT_SECONDARY),
                        );
                    });
                });
            });

        let r = info_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
            Stroke::new(1.0, border_hairline()),
        );

        if want_copy {
            self.copy_current_url(ctx);
        }
        if let Some((cid, target)) = follow_action {
            self.toggle_follow(cid, target, ctx);
        }
        if let Some(cid) = open_channel {
            self.open_channel_page(cid, ctx);
        }
    }

    fn render_seek_bar(
        &mut self,
        ui: &mut egui::Ui,
        bar_rect: Rect,
        pb_state: &crate::player::mpv::PlaybackState,
        is_vod: bool,
        alpha: f32,
    ) {
        let cy = bar_rect.center().y;
        if !is_vod || pb_state.duration_secs <= 0.5 {
            // Solid neon-green live edge bar
            let line = Rect::from_min_max(
                Pos2::new(bar_rect.left(), cy - 1.5),
                Pos2::new(bar_rect.right(), cy + 1.5),
            );
            ui.painter()
                .rect_filled(line, CornerRadius::same(2), with_alpha(ACCENT, alpha * 0.9));
            return;
        }

        let resp = ui
            .interact(
                bar_rect,
                ui.make_persistent_id("vod_seek_bar"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let hov_t = ui.ctx().animate_bool(
            ui.make_persistent_id("vod_seek_hov"),
            resp.hovered() || resp.dragged(),
        );

        let dur = pb_state.duration_secs.max(1.0);
        if resp.dragged()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let ratio = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
            self.vod_seek_drag = Some(ratio as f64 * dur);
        }

        let display_pos = self.vod_seek_drag.unwrap_or(pb_state.position_secs).clamp(0.0, dur);
        let frac = (display_pos / dur) as f32;
        let thumb_x = bar_rect.left() + bar_rect.width() * frac;

        let track_h = 3.0 + hov_t * 2.0;
        ui.painter().rect_filled(
            Rect::from_min_max(
                Pos2::new(bar_rect.left(), cy - track_h * 0.5),
                Pos2::new(bar_rect.right(), cy + track_h * 0.5),
            ),
            CornerRadius::same(2),
            with_alpha(TEXT_PRIMARY, 0.25 * alpha),
        );
        if frac > 0.002 {
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(bar_rect.left(), cy - track_h * 0.5),
                    Pos2::new(thumb_x, cy + track_h * 0.5),
                ),
                CornerRadius::same(2),
                with_alpha(ACCENT, alpha),
            );
        }
        ui.painter().circle_filled(
            Pos2::new(thumb_x, cy),
            4.5 + hov_t * 2.5,
            with_alpha(ACCENT, alpha),
        );

        if resp.hovered() || resp.dragged() {
            let tip_secs = if let Some(pos) = resp.hover_pos() {
                let ratio = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                ratio as f64 * dur
            } else {
                display_pos
            };
            resp.clone()
                .on_hover_text(format_time_clock(tip_secs.round() as u64));
        }

        if let Some(player) = &self.player {
            if resp.drag_stopped()
                && let Some(target) = self.vod_seek_drag.take()
            {
                player.seek_absolute(target);
            } else if resp.clicked()
                && let Some(pos) = resp.interact_pointer_pos()
            {
                let ratio = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                player.seek_absolute(ratio as f64 * dur);
                self.vod_seek_drag = None;
            }
        }
    }

    fn render_floating_control_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pb_state: &crate::player::mpv::PlaybackState,
        is_vod: bool,
        is_fullscreen: bool,
        alpha: f32,
    ) {
        let mut reload_media = false;
        let mut new_preferred_height: Option<Option<i64>> = None;
        let mut select_track: Option<Option<i64>> = None;
        let mut toggle_audio_only = false;
        let mut set_speed: Option<f64> = None;

        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_2;

            if let Some(player) = &self.player {
                // Play / Pause
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_play_pause"),
                    Vec2::splat(32.0),
                    true,
                    Some(alpha),
                    |p, c, col| paint_icon_play_pause(p, c, pb_state.paused, col),
                )
                .on_hover_text(if pb_state.paused {
                    "재생 (Space)"
                } else {
                    "일시정지 (Space)"
                })
                .clicked()
                {
                    player.toggle_pause();
                }

                // VOD -10s / +10s skip buttons
                if is_vod {
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_skip_back"),
                        Vec2::splat(28.0),
                        true,
                        Some(alpha),
                        |p, c, col| paint_icon_skip(p, c, false, col),
                    )
                    .on_hover_text("10초 뒤로 (←)")
                    .clicked()
                    {
                        player.seek_relative(-10.0);
                    }
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_skip_fwd"),
                        Vec2::splat(28.0),
                        true,
                        Some(alpha),
                        |p, c, col| paint_icon_skip(p, c, true, col),
                    )
                    .on_hover_text("10초 앞으로 (→)")
                    .clicked()
                    {
                        player.seek_relative(10.0);
                    }
                } else {
                    // Stop (live)
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_stop"),
                        Vec2::splat(28.0),
                        true,
                        Some(alpha),
                        paint_icon_stop,
                    )
                    .on_hover_text("재생 정지")
                    .clicked()
                    {
                        player.stop();
                    }
                }

                // Mute / Unmute
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_mute"),
                    Vec2::splat(30.0),
                    true,
                    Some(alpha),
                    |p, c, col| paint_icon_volume(p, c, pb_state.muted, pb_state.volume, col),
                )
                .on_hover_text(if pb_state.muted {
                    "음소거 해제 (M)"
                } else {
                    "음소거 (M)"
                })
                .clicked()
                {
                    player.toggle_mute();
                }

                // Custom volume slider
                let mut vol = pb_state.volume;
                if custom_volume_slider(
                    ui,
                    ui.make_persistent_id("pb_volume_slider"),
                    &mut vol,
                    alpha,
                )
                .changed()
                {
                    player.set_volume(vol);
                }

                ui.label(
                    egui::RichText::new(format!("{vol:.0}%"))
                        .font(font(FONT_META))
                        .color(with_alpha(TEXT_PRIMARY, alpha)),
                );

                // Live edge button OR VOD time clock
                if is_vod {
                    let pos = self
                        .vod_seek_drag
                        .unwrap_or(pb_state.position_secs)
                        .max(0.0)
                        .round() as u64;
                    let dur = pb_state.duration_secs.max(0.0).round() as u64;
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            format_time_clock(pos),
                            format_time_clock(dur)
                        ))
                        .font(font(FONT_META))
                        .color(with_alpha(TEXT_SECONDARY, alpha)),
                    );
                } else if faded_pill(
                    ui,
                    ui.make_persistent_id("pb_live_edge"),
                    "● 실시간",
                    !pb_state.paused,
                    true,
                    alpha,
                )
                .on_hover_text("최신 실시간 지점으로 이동")
                .clicked()
                {
                    player.seek_live_edge();
                }
            }

            // Right side controls
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_2;

                // Fullscreen (F)
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_fullscreen"),
                    Vec2::splat(30.0),
                    true,
                    Some(alpha),
                    |p, c, col| paint_icon_fullscreen(p, c, is_fullscreen, col),
                )
                .on_hover_text(if is_fullscreen {
                    "창모드 (F)"
                } else {
                    "전체화면 (F)"
                })
                .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fullscreen));
                }

                // Chat toggle (C) — live only
                if !is_vod {
                    let chat_on = self.chat_visible();
                    let chat_label = if chat_on {
                        "채팅 켜짐 (C)"
                    } else {
                        "채팅 (C)"
                    };
                    if faded_pill(
                        ui,
                        ui.make_persistent_id("pb_chat_toggle"),
                        chat_label,
                        chat_on,
                        true,
                        alpha,
                    )
                    .on_hover_text("채팅 패널 열기/닫기 (C)")
                    .clicked()
                    {
                        self.toggle_chat();
                    }
                }

                // Mini-player (I)
                if !is_fullscreen && self.current_media.is_some() {
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_mini_player"),
                        Vec2::splat(30.0),
                        true,
                        Some(alpha),
                        paint_icon_mini_player,
                    )
                    .on_hover_text("미니 플레이어 (I)")
                    .clicked()
                    {
                        self.enter_mini_player(ctx);
                    }
                }

                // Cinema / in-window fullscreen mode (E)
                if !is_fullscreen {
                    let cinema_on = self.cinema_mode;
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_cinema"),
                        Vec2::splat(30.0),
                        true,
                        Some(alpha),
                        |p, c, col| paint_icon_cinema(p, c, cinema_on, col),
                    )
                    .on_hover_text(if cinema_on {
                        "영화관 모드 종료 (E / Esc)"
                    } else {
                        "영화관 모드 (E) · 채팅은 C"
                    })
                    .clicked()
                    {
                        self.toggle_cinema_mode(ctx);
                    }
                }

                // Theater / Wide mode (W)
                if !is_fullscreen {
                    let theater_on = self.theater_mode;
                    if icon_button(
                        ui,
                        ui.make_persistent_id("pb_theater"),
                        Vec2::splat(30.0),
                        true,
                        Some(alpha),
                        |p, c, col| paint_icon_theater(p, c, theater_on, col),
                    )
                    .on_hover_text(if theater_on {
                        "기본 보기 (W)"
                    } else {
                        "극장 모드 (W)"
                    })
                    .clicked()
                    {
                        self.cinema_mode = false;
                        self.cinema_chat_open = false;
                        self.theater_mode = !self.theater_mode;
                    }
                }

                // Settings gear popup (quality + LL-HLS + radio mode + VOD speed + shortcuts)
                let gear_resp = icon_button(
                    ui,
                    ui.make_persistent_id("pb_settings_btn"),
                    Vec2::splat(30.0),
                    true,
                    Some(alpha),
                    paint_icon_gear,
                )
                .on_hover_text("재생 설정");

                let tracks = pb_state.tracks.clone();
                let cur_audio_only = pb_state.audio_only;
                let cur_speed = pb_state.speed;
                let cur_llhls = self.use_llhls;
                let pref_h = self.preferred_height;

                egui::Popup::menu(&gear_resp)
                    .align(RectAlign::TOP)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .frame(
                        egui::Frame::new()
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(1.0, border_hairline()))
                            .corner_radius(CornerRadius::same(RADIUS_CARD))
                            .inner_margin(Margin::same(10)),
                    )
                    .show(|ui| {
                        ui.set_min_width(210.0);

                        // 1) Quality
                        ui.label(
                            egui::RichText::new("화질 (기본 선호 저장)")
                                .font(bold_font(FONT_META))
                                .color(TEXT_SECONDARY),
                        );
                        ui.add_space(SPACE_1);
                        let auto_sel = pref_h.is_none() && tracks.iter().all(|t| !t.selected);
                        if menu_item(ui, "자동", auto_sel) {
                            select_track = Some(None);
                            new_preferred_height = Some(None);
                        }
                        for tr in &tracks {
                            if menu_item(ui, &tr.label(), tr.selected) {
                                select_track = Some(Some(tr.id));
                                new_preferred_height =
                                    Some((tr.height > 0).then_some(tr.height));
                            }
                        }

                        // 2) Latency (live only)
                        if !is_vod {
                            ui.add_space(SPACE_2);
                            ui.label(
                                egui::RichText::new("지연 시간")
                                    .font(bold_font(FONT_META))
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(SPACE_1);
                            if menu_item(ui, "저지연 (LL-HLS)", cur_llhls) && !cur_llhls {
                                self.use_llhls = true;
                                reload_media = true;
                            }
                            if menu_item(ui, "일반 (HLS)", !cur_llhls) && cur_llhls {
                                self.use_llhls = false;
                                reload_media = true;
                            }
                        }

                        // 3) Audio-only (Radio mode)
                        ui.add_space(SPACE_2);
                        if menu_item(ui, "라디오 모드 (오디오 전용)", cur_audio_only) {
                            toggle_audio_only = true;
                        }

                        // 4) VOD Speed
                        if is_vod {
                            ui.add_space(SPACE_2);
                            ui.label(
                                egui::RichText::new("재생 속도")
                                    .font(bold_font(FONT_META))
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(SPACE_1);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(SPACE_1);
                                for spd in VOD_SPEEDS {
                                    let sel = (cur_speed - spd).abs() < 0.05;
                                    if pill_button_sized(
                                        ui,
                                        ui.make_persistent_id(("spd", (spd * 100.0) as i32)),
                                        &format!("{spd}x"),
                                        sel,
                                        true,
                                        if sel {
                                            PillStyle::Accent
                                        } else {
                                            PillStyle::Neutral
                                        },
                                        26.0,
                                        8.0,
                                        FONT_META,
                                    )
                                    .clicked()
                                    {
                                        set_speed = Some(spd);
                                    }
                                }
                            });
                        }

                        // 5) Shortcut summary
                        ui.add_space(SPACE_2);
                        ui.label(
                            egui::RichText::new("단축키")
                                .font(bold_font(FONT_META))
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Space 재생 · M 음소거 · ↑↓ 볼륨\n←→ VOD 10초 · W 극장 · E 영화관\nC 채팅 · J 채팅입력 · T 사이드바\nI 미니 · A 고정 · F 전체",
                            )
                            .font(font(FONT_META))
                            .color(TEXT_MUTED),
                        );
                    });

                // Always on top (A)
                let aot_pinned = self.always_on_top;
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_always_on_top"),
                    Vec2::splat(30.0),
                    true,
                    Some(alpha),
                    |p, c, col| {
                        paint_icon_pin(
                            p,
                            c,
                            aot_pinned,
                            if aot_pinned {
                                with_alpha(ACCENT, alpha)
                            } else {
                                col
                            },
                        )
                    },
                )
                .on_hover_text(if aot_pinned {
                    "항상 위에 고정 해제 (A)"
                } else {
                    "항상 위에 고정 (A)"
                })
                .clicked()
                {
                    self.toggle_always_on_top(ctx);
                }
            });
        });

        if let Some(pref) = new_preferred_height {
            self.preferred_height = pref;
        }
        if let Some(choice) = select_track
            && let Some(player) = &self.player
        {
            player.select_video_track(choice);
        }
        if toggle_audio_only && let Some(player) = &self.player {
            let next_audio_only = !pb_state.audio_only;
            player.set_audio_only(next_audio_only);
            if !next_audio_only {
                player.apply_preferred_height(self.preferred_height);
                self.applied_preferred_for_url = None;
            }
        }
        if let Some(spd) = set_speed
            && let Some(player) = &self.player
        {
            player.set_speed(spd);
        }
        if reload_media && let Some(media) = self.current_media.clone() {
            self.load_resolved_media(&media);
        }
    }
}

fn faded_pill(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    active: bool,
    enabled: bool,
    alpha: f32,
) -> egui::Response {
    let font_id = if active {
        bold_font(FONT_META)
    } else {
        font(FONT_META)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id, TEXT_PRIMARY);
    let desired_w = (galley.size().x + 18.0).ceil();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(desired_w, 26.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hover_t = ui.ctx().animate_bool(id.with("hov"), enabled && resp.hovered());

    let base_bg = if active {
        lerp_color(accent_soft(), with_alpha(ACCENT, 0.22), hover_t)
    } else {
        lerp_color(with_alpha(Color32::WHITE, 0.07), BG_HOVER, hover_t)
    };
    let stroke = if active {
        Stroke::new(1.0, with_alpha(ACCENT, 0.55 * alpha))
    } else {
        Stroke::NONE
    };
    let fg = if !enabled {
        TEXT_MUTED
    } else if active {
        ACCENT
    } else {
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t)
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        with_alpha(base_bg, alpha),
        stroke,
        StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        with_alpha(fg, alpha),
    );

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn menu_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let w = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(("p_menu", label)), resp.hovered());

    if selected || hov_t > 0.01 {
        let bg = if selected {
            lerp_color(accent_soft(), BG_SURFACE, hov_t * 0.3)
        } else {
            with_alpha(BG_HOVER, hov_t)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_BADGE), bg);
    }

    let fg = if selected { ACCENT } else { TEXT_PRIMARY };
    let font_id = if selected {
        bold_font(FONT_BODY)
    } else {
        font(FONT_BODY)
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_id, fg);
    ui.painter().galley(
        Pos2::new(rect.left() + SPACE_3, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );

    if selected {
        ui.painter()
            .circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 3.0, ACCENT);
    }

    resp.clicked()
}

impl StreamViewerApp {
    pub(crate) fn render_mini_player(&mut self, ctx: &egui::Context) {
        let Some(media) = self.current_media.clone() else {
            return;
        };
        let pb_state = self.player.as_ref().map(|p| p.state()).unwrap_or_default();
        let is_vod = media.is_vod();
        let channel_name = media.channel_name().to_owned();
        let title = media.title().to_owned();
        let mini_w = (ctx.content_rect().width() - 40.0).clamp(240.0, 320.0);
        let mini_h = if pb_state.audio_only {
            64.0
        } else {
            (mini_w * 9.0 / 16.0).round()
        };

        let mut expand = false;
        let mut close_mini = false;
        let mut toggle_pause = false;
        let mut toggle_mute = false;
        let mut new_volume: Option<f64> = None;

        let shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 175),
        };

        egui::Area::new(egui::Id::unique("mini_player_overlay"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -20.0))
            .show(ctx, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(mini_w, mini_h), Sense::hover());
                let hov = ui.rect_contains_pointer(rect);
                if hov {
                    let wheel_y: f32 = ctx.input(|i| {
                        i.raw
                            .events
                            .iter()
                            .filter_map(|e| match e {
                                egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                                _ => None,
                            })
                            .sum()
                    });
                    if wheel_y.abs() > 0.1 {
                        let step = if wheel_y > 0.0 { 5.0 } else { -5.0 };
                        new_volume = Some((pb_state.volume + step).clamp(0.0, 100.0));
                    }
                }
                let hov_t = ctx.animate_bool_with_time_and_easing(
                    ui.make_persistent_id("mini_player_hov"),
                    hov,
                    0.16,
                    emath::easing::cubic_out,
                );
                let rim_color = lerp_color(border_hairline(), with_alpha(ACCENT, 0.55), hov_t);

                if pb_state.audio_only {
                    // Compact radio-mode bar instead of a blank black box
                    ui.painter().add(shadow.as_shape(rect, CornerRadius::same(RADIUS_CARD)));
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(RADIUS_CARD),
                        BG_SURFACE,
                        Stroke::new(1.0, rim_color),
                        StrokeKind::Inside,
                    );

                    let right_btns_w = 4.0 * 28.0 + 3.0 * 2.0 + 10.0;
                    let body_rect = Rect::from_min_max(
                        rect.min,
                        Pos2::new((rect.right() - right_btns_w).max(rect.left()), rect.bottom()),
                    );
                    let body_resp = ui
                        .interact(body_rect, ui.make_persistent_id("mini_radio_body"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("플레이어로 돌아가기 (I)");
                    if body_resp.clicked() {
                        expand = true;
                    }

                    // Live/radio indicator dot + channel & title
                    let text_left = body_rect.left() + 12.0;
                    let text_w = (body_rect.right() - text_left - 8.0).max(40.0);
                    ui.painter().circle_filled(
                        Pos2::new(text_left + 4.0, rect.center().y - 9.0),
                        4.0,
                        ACCENT,
                    );
                    let mut ch_job = LayoutJob::default();
                    ch_job.wrap = TextWrapping::truncate_at_width((text_w - 14.0).max(20.0));
                    ch_job.append(
                        &channel_name,
                        0.0,
                        TextFormat::simple(bold_font(FONT_BODY), TEXT_PRIMARY),
                    );
                    let ch_galley = ui.painter().layout_job(ch_job);
                    ui.painter().galley(
                        Pos2::new(text_left + 14.0, rect.center().y - 17.0),
                        ch_galley,
                        TEXT_PRIMARY,
                    );

                    let mut sub_job = LayoutJob::default();
                    sub_job.wrap = TextWrapping::truncate_at_width(text_w);
                    sub_job.append(
                        if is_vod {
                            format!("라디오 · VOD · {title}")
                        } else {
                            format!("라디오 모드 · {title}")
                        }
                        .as_str(),
                        0.0,
                        TextFormat::simple(font(FONT_META), TEXT_SECONDARY),
                    );
                    let sub_galley = ui.painter().layout_job(sub_job);
                    ui.painter().galley(
                        Pos2::new(text_left, rect.center().y + 3.0),
                        sub_galley,
                        TEXT_SECONDARY,
                    );

                    let btn_rect = Rect::from_min_max(
                        Pos2::new(body_rect.right(), rect.top()),
                        Pos2::new(rect.right() - 8.0, rect.bottom()),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_close_r"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                |p, c, col| paint_icon_close(p, c, 4.2, col),
                            )
                            .on_hover_text("미니 플레이어 닫기")
                            .clicked()
                            {
                                close_mini = true;
                            }
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_expand_r"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                |p, c, col| paint_icon_fullscreen(p, c, false, col),
                            )
                            .on_hover_text("플레이어로 돌아가기 (I)")
                            .clicked()
                            {
                                expand = true;
                            }
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_mute_r"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                |p, c, col| {
                                    paint_icon_volume(p, c, pb_state.muted, pb_state.volume, col)
                                },
                            )
                            .on_hover_text(if pb_state.muted {
                                "음소거 해제 (M)"
                            } else {
                                "음소거 (M)"
                            })
                            .clicked()
                            {
                                toggle_mute = true;
                            }
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_play_r"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                |p, c, col| paint_icon_play_pause(p, c, pb_state.paused, col),
                            )
                            .on_hover_text(if pb_state.paused { "재생" } else { "일시정지" })
                            .clicked()
                            {
                                toggle_pause = true;
                            }
                        });
                    });
                    return;
                }

                // 16:9 video mini-player
                ui.painter().add(shadow.as_shape(rect, CornerRadius::same(RADIUS_BADGE)));
                ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);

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
                } else {
                    let status = if self.resolving_stream {
                        "불러오는 중..."
                    } else if self.stream_error.is_some() || pb_state.last_error.is_some() {
                        "재생 오류"
                    } else {
                        "연결 중..."
                    };
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        status,
                        font(FONT_META),
                        TEXT_SECONDARY,
                    );
                }

                let top_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right(), rect.top() + 36.0),
                );
                let bottom_rect = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.bottom() - 40.0),
                    rect.max,
                );

                // Hover scrims (drawn below badges/controls so text stays crisp)
                if hov_t > 0.02 {
                    paint_top_scrim(ui.painter(), rect, 48.0, (190.0 * hov_t).round() as u8);
                    paint_bottom_scrim(
                        ui.painter(),
                        rect,
                        56.0,
                        0.0,
                        (210.0 * hov_t).round() as u8,
                    );
                }

                // Subtle always-on badge (top-left)
                paint_badge(
                    ui.painter(),
                    Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
                    if is_vod { "VOD" } else { "LIVE" },
                    bold_font(FONT_META),
                    if is_vod { bg_overlay() } else { LIVE_RED },
                    Color32::WHITE,
                    6.0,
                    20.0,
                    RADIUS_BADGE,
                );

                // Click video surface to return to full Player view
                let on_top_btns = ctx.input(|i| {
                    i.pointer.hover_pos().is_some_and(|p| {
                        Rect::from_min_max(
                            Pos2::new(rect.right() - 72.0, rect.top()),
                            Pos2::new(rect.right(), top_rect.bottom()),
                        )
                        .contains(p)
                            || bottom_rect.contains(p)
                    })
                });
                let body_resp = ui
                    .interact(rect, ui.make_persistent_id("mini_video_body"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if !on_top_btns && body_resp.clicked() {
                    expand = true;
                }

                // Hover controls
                if hov_t > 0.02 {

                    // Top-right: expand & close buttons
                    let top_btns_rect = Rect::from_min_max(
                        Pos2::new(rect.right() - 72.0, rect.top() + 4.0),
                        Pos2::new(rect.right() - 6.0, rect.top() + 34.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(top_btns_rect), |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_close"),
                                Vec2::splat(28.0),
                                true,
                                Some(hov_t),
                                |p, c, col| paint_icon_close(p, c, 4.4, col),
                            )
                            .on_hover_text("미니 플레이어 닫기")
                            .clicked()
                            {
                                close_mini = true;
                            }
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_expand"),
                                Vec2::splat(28.0),
                                true,
                                Some(hov_t),
                                |p, c, col| paint_icon_fullscreen(p, c, false, col),
                            )
                            .on_hover_text("플레이어로 돌아가기 (I)")
                            .clicked()
                            {
                                expand = true;
                            }
                        });
                    });

                    // Bottom controls: play/pause + mute + truncated streamer name
                    let bot_inner = bottom_rect.shrink2(Vec2::new(6.0, 4.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(bot_inner), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_play"),
                                Vec2::splat(28.0),
                                true,
                                Some(hov_t),
                                |p, c, col| paint_icon_play_pause(p, c, pb_state.paused, col),
                            )
                            .on_hover_text(if pb_state.paused { "재생" } else { "일시정지" })
                            .clicked()
                            {
                                toggle_pause = true;
                            }
                            if icon_button(
                                ui,
                                ui.make_persistent_id("mini_mute"),
                                Vec2::splat(28.0),
                                true,
                                Some(hov_t),
                                |p, c, col| {
                                    paint_icon_volume(p, c, pb_state.muted, pb_state.volume, col)
                                },
                            )
                            .on_hover_text(if pb_state.muted {
                                "음소거 해제 (M)"
                            } else {
                                "음소거 (M)"
                            })
                            .clicked()
                            {
                                toggle_mute = true;
                            }

                            let vol_text = if pb_state.muted {
                                "음소거".to_string()
                            } else {
                                format!("{:.0}%", pb_state.volume)
                            };
                            let vol_galley = ui.painter().layout_no_wrap(
                                vol_text,
                                font(FONT_META),
                                with_alpha(TEXT_SECONDARY, hov_t),
                            );
                            let vol_w = vol_galley.size().x;
                            let text_w = (ui.available_width() - vol_w - 6.0).max(24.0);
                            let mut label_job = LayoutJob::default();
                            label_job.wrap = TextWrapping::truncate_at_width(text_w);
                            label_job.append(
                                &channel_name,
                                0.0,
                                TextFormat::simple(
                                    bold_font(FONT_META),
                                    with_alpha(TEXT_PRIMARY, hov_t),
                                ),
                            );
                            let g = ui.painter().layout_job(label_job);
                            let (tr, tresp) =
                                ui.allocate_exact_size(Vec2::new(text_w, 24.0), Sense::click());
                            ui.painter().galley(
                                Pos2::new(tr.left(), tr.center().y - g.size().y * 0.5),
                                g,
                                with_alpha(TEXT_PRIMARY, hov_t),
                            );
                            if tresp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("플레이어로 돌아가기 (I)")
                                .clicked()
                            {
                                expand = true;
                            }

                            let (vr, _) =
                                ui.allocate_exact_size(Vec2::new(vol_w, 24.0), Sense::hover());
                            ui.painter().galley(
                                Pos2::new(vr.left(), vr.center().y - vol_galley.size().y * 0.5),
                                vol_galley,
                                with_alpha(TEXT_SECONDARY, hov_t),
                            );
                        });
                    });
                }

                // Crisp outer border over the blitted video frame
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, rim_color),
                    StrokeKind::Inside,
                );
            });

        if let Some(v) = new_volume
            && let Some(p) = &self.player
        {
            p.set_volume(v);
        }
        if toggle_pause && let Some(p) = &self.player {
            p.toggle_pause();
        }
        if toggle_mute && let Some(p) = &self.player {
            p.toggle_mute();
        }
        if close_mini {
            self.close_mini_player();
        } else if expand {
            self.view = MainView::Player;
            self.last_pointer_move = Instant::now();
        }
    }
}
