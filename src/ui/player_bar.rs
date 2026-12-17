use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RectAlign,
    Sense, Stroke, StrokeKind, Vec2, emath,
    text::{LayoutJob, TextFormat, TextWrapping},
};
use eframe::egui_glow;

use crate::platforms::PlatformKind;

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CARD_LG, RADIUS_CONTROL, SPACE_2, SPACE_3, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, accent_soft, bg_overlay, bold_font, border_hairline, font,
    format_uptime_full, format_viewers, lerp_color, with_alpha,
};
use super::widgets::{
    allocate_badge, custom_volume_slider, error_banner, icon_button, notice_banner, paint_badge,
    paint_bottom_scrim, paint_icon_fullscreen, paint_icon_pin, paint_icon_play_pause,
    paint_icon_stop, paint_icon_volume, paint_top_scrim,
};
use super::{MainView, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_player(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_fullscreen: bool) {
        let pb_state = self.player.as_ref().map(|p| p.state()).unwrap_or_default();

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::BLACK))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();

                let top_overlay_rect = Rect::from_min_max(
                    rect.min,
                    Pos2::new(rect.right(), (rect.top() + 58.0).min(rect.bottom())),
                );
                let floating_bar_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 16.0, (rect.bottom() - 62.0).max(rect.top())),
                    Pos2::new(
                        (rect.right() - 16.0).max(rect.left() + 16.0),
                        (rect.bottom() - 14.0).max(rect.top()),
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

                if (in_video && pointer_moved) || on_controls || popup_open {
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

                // Render video frame via libmpv OpenGL FBO bridge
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
                        let retry_target = self
                            .current_stream
                            .as_ref()
                            .map(|s| (s.platform, s.channel_id.clone()));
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
                        if retry && let Some((plat, cid)) = retry_target {
                            self.play_channel(plat, cid, ctx);
                        }
                    });
                } else if self.resolving_stream {
                    let msg = "방송 정보를 불러오는 중...";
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
                        "홈 또는 좌측 목록에서 방송을 선택해 주세요.",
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

                // Inline follow error / chat notice floating just above the control bar
                if controls_alpha > 0.05 {
                    let mut toast_y = floating_bar_rect.top() - 48.0;
                    if let Some(notice) = self.player_notice.clone() {
                        let toast_rect = Rect::from_min_max(
                            Pos2::new(rect.left() + 20.0, toast_y),
                            Pos2::new((rect.left() + 420.0).min(rect.right() - 20.0), toast_y + 38.0),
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
                }

                // =====================================================================
                // Top & Bottom YouTube-style Fading Overlay Controls
                // =====================================================================
                if controls_alpha > 0.01 {
                    // 1) Top gradient scrim + stream info bar
                    paint_top_scrim(ui.painter(), rect, 82.0, (195.0 * controls_alpha) as u8);
                    let top_inner = top_overlay_rect.shrink2(Vec2::new(18.0, 10.0));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(top_inner), |ui| {
                        let mut follow_action: Option<(PlatformKind, String, bool)> = None;
                        let mut open_channel: Option<(PlatformKind, String)> = None;
                        let mut go_home = false;

                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_2;

                            if let Some(stream) = &self.current_stream {
                                // LIVE badge (Galley-measured width)
                                allocate_badge(
                                    ui,
                                    "LIVE",
                                    bold_font(FONT_META),
                                    with_alpha(LIVE_RED, controls_alpha),
                                    with_alpha(Color32::WHITE, controls_alpha),
                                    6.0,
                                    20.0,
                                    RADIUS_BADGE,
                                );

                                // Clickable channel name
                                let ch_galley = ui.painter().layout_no_wrap(
                                    stream.channel_name.clone(),
                                    bold_font(15.0),
                                    with_alpha(ACCENT, controls_alpha),
                                );
                                let (ch_rect, ch_resp) = ui.allocate_exact_size(
                                    Vec2::new(ch_galley.size().x + 6.0, 28.0),
                                    Sense::click(),
                                );
                                let ch_hov = ctx.animate_bool(
                                    ui.make_persistent_id("player_ch_hov"),
                                    ch_resp.hovered(),
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        ch_rect.left() + 3.0,
                                        ch_rect.center().y - ch_galley.size().y * 0.5,
                                    ),
                                    ch_galley,
                                    with_alpha(
                                        lerp_color(ACCENT, Color32::WHITE, ch_hov * 0.35),
                                        controls_alpha,
                                    ),
                                );
                                if ch_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("채널 페이지 열기")
                                    .clicked()
                                {
                                    open_channel = Some((stream.platform, stream.channel_id.clone()));
                                }

                                // Follow toggle pill
                                if let Some(is_following) = stream.is_following {
                                    let lbl = if self.follow_busy {
                                        "..."
                                    } else if is_following {
                                        "팔로잉 ✓"
                                    } else {
                                        "+ 팔로우"
                                    };
                                    if faded_pill(
                                        ui,
                                        ui.make_persistent_id("player_follow"),
                                        lbl,
                                        is_following,
                                        !self.follow_busy,
                                        controls_alpha,
                                    )
                                    .clicked()
                                    {
                                        follow_action = Some((
                                            stream.platform,
                                            stream.channel_id.clone(),
                                            !is_following,
                                        ));
                                    }
                                }

                                // Stream title + meta (truncated nicely)
                                let reserved_right = 290.0;
                                let title_avail = (ui.available_width() - reserved_right).max(80.0);
                                let mut meta_suffix = String::new();
                                if !stream.category.is_empty() {
                                    meta_suffix.push_str(&format!("  ·  {}", stream.category));
                                }
                                meta_suffix.push_str(&format!(
                                    "  ·  {}",
                                    format_viewers(stream.concurrent_users)
                                ));
                                if let Some(uptime) =
                                    stream.open_date.as_deref().and_then(format_uptime_full)
                                {
                                    meta_suffix.push_str(&format!("  ·  {uptime}"));
                                }

                                let mut title_job = LayoutJob::default();
                                title_job.append(
                                    &stream.live_title,
                                    0.0,
                                    TextFormat {
                                        font_id: bold_font(14.0),
                                        color: with_alpha(TEXT_PRIMARY, controls_alpha),
                                        ..Default::default()
                                    },
                                );
                                title_job.append(
                                    &meta_suffix,
                                    0.0,
                                    TextFormat {
                                        font_id: font(FONT_META),
                                        color: with_alpha(TEXT_SECONDARY, controls_alpha),
                                        ..Default::default()
                                    },
                                );
                                title_job.wrap = TextWrapping {
                                    max_width: title_avail,
                                    max_rows: 1,
                                    overflow_character: Some('…'),
                                    ..Default::default()
                                };
                                let title_galley = ui.painter().layout_job(title_job);
                                let (t_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(title_galley.size().x.min(title_avail), 24.0),
                                    Sense::hover(),
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        t_rect.left(),
                                        t_rect.center().y - title_galley.size().y * 0.5,
                                    ),
                                    title_galley,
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
                            self.view = MainView::Home;
                        }
                        if let Some((plat, ch_id, target)) = follow_action {
                            self.toggle_follow(plat, ch_id, target, ctx);
                        }
                        if let Some((plat, ch_id)) = open_channel {
                            if is_fullscreen {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                            }
                            self.open_channel_page(plat, ch_id, ctx);
                        }
                    });

                    // 2) Bottom gradient scrim + floating rounded control bar
                    if self.player.is_some() {
                        paint_bottom_scrim(
                            ui.painter(),
                            rect,
                            96.0,
                            0.0,
                            (225.0 * controls_alpha) as u8,
                        );

                        ui.painter().rect(
                            floating_bar_rect,
                            CornerRadius::same(RADIUS_CARD_LG),
                            with_alpha(bg_overlay(), controls_alpha),
                            Stroke::new(1.0, with_alpha(border_hairline(), controls_alpha)),
                            StrokeKind::Inside,
                        );

                        let bar_inner = floating_bar_rect.shrink2(Vec2::new(14.0, 6.0));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(bar_inner), |ui| {
                            self.render_floating_control_bar(
                                ui,
                                ctx,
                                &pb_state,
                                is_fullscreen,
                                controls_alpha,
                            );
                        });
                    }
                }
            });
    }

    fn render_floating_control_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pb_state: &crate::player::mpv::PlaybackState,
        is_fullscreen: bool,
        alpha: f32,
    ) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_2;

            if let Some(player) = &self.player {
                // Play / Pause
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_play_pause"),
                    Vec2::splat(34.0),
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

                // Stop
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_stop"),
                    Vec2::splat(32.0),
                    true,
                    Some(alpha),
                    paint_icon_stop,
                )
                .on_hover_text("재생 정지")
                .clicked()
                {
                    player.stop();
                }

                // Mute / Unmute
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_mute"),
                    Vec2::splat(34.0),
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
            }

            // Right side controls
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_2;

                // Fullscreen (F)
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_fullscreen"),
                    Vec2::splat(34.0),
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

                // Always on top (A)
                let aot_pinned = self.always_on_top;
                if icon_button(
                    ui,
                    ui.make_persistent_id("pb_always_on_top"),
                    Vec2::splat(34.0),
                    true,
                    Some(alpha),
                    |p, c, col| {
                        paint_icon_pin(
                            p,
                            c,
                            aot_pinned,
                            if aot_pinned { with_alpha(ACCENT, alpha) } else { col },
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

                // Chat panel toggle (C)
                let chat_label = if self.show_chat {
                    "채팅 켜짐 (C)"
                } else {
                    "채팅 (C)"
                };
                if faded_pill(
                    ui,
                    ui.make_persistent_id("pb_chat_toggle"),
                    chat_label,
                    self.show_chat,
                    true,
                    alpha,
                )
                .on_hover_text(if self.show_chat {
                    "채팅 패널 닫기 (C)"
                } else {
                    "채팅 패널 열기 (C)"
                })
                .clicked()
                {
                    self.show_chat = !self.show_chat;
                }

                // LL-HLS low-latency toggle (CHZZK streams with LL-HLS)
                if self
                    .current_stream
                    .as_ref()
                    .is_some_and(|s| s.platform == PlatformKind::Chzzk)
                {
                    let llhls_label = if self.use_llhls {
                        "● 저지연 LL-HLS"
                    } else {
                        "일반 HLS"
                    };
                    if faded_pill(
                        ui,
                        ui.make_persistent_id("pb_llhls"),
                        llhls_label,
                        self.use_llhls,
                        true,
                        alpha,
                    )
                    .on_hover_text("저지연(LL-HLS) / 일반(HLS) 전환")
                    .clicked()
                    {
                        self.use_llhls = !self.use_llhls;
                        if let Some(stream) = self.current_stream.clone() {
                            self.load_resolved_stream(&stream);
                        }
                    }
                }

                // Quality selector popup (opens upward!)
                if !pb_state.tracks.is_empty() {
                    let current_label = pb_state
                        .tracks
                        .iter()
                        .find(|t| t.selected)
                        .map(|t| t.label())
                        .unwrap_or_else(|| "자동 화질".into());

                    let q_resp = faded_pill(
                        ui,
                        ui.make_persistent_id("pb_quality_btn"),
                        &format!("{current_label} ▾"),
                        false,
                        true,
                        alpha,
                    )
                    .on_hover_text("영상 화질 선택");

                    let tracks = pb_state.tracks.clone();
                    let mut selected_track: Option<Option<i64>> = None;

                    egui::Popup::menu(&q_resp)
                        .align(RectAlign::TOP)
                        .frame(
                            egui::Frame::new()
                                .fill(BG_PANEL)
                                .stroke(Stroke::new(1.0, border_hairline()))
                                .corner_radius(CornerRadius::same(RADIUS_CARD))
                                .inner_margin(Margin::same(6)),
                        )
                        .show(|ui| {
                            ui.set_min_width(124.0);
                            let auto_selected = tracks.iter().all(|t| !t.selected);
                            if quality_menu_item(ui, "자동", auto_selected) {
                                selected_track = Some(None);
                            }
                            for tr in &tracks {
                                if quality_menu_item(ui, &tr.label(), tr.selected) {
                                    selected_track = Some(Some(tr.id));
                                }
                            }
                        });

                    if let Some(choice) = selected_track
                        && let Some(player) = &self.player
                    {
                        player.select_video_track(choice);
                    }
                }
            });
        });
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
    let desired_w = (galley.size().x + 20.0).ceil();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(desired_w, 28.0),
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

fn quality_menu_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let w = ui.available_width().max(108.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(("q_item", label)), resp.hovered());

    let bg = if selected {
        lerp_color(accent_soft(), BG_SURFACE, hov_t * 0.3)
    } else {
        with_alpha(BG_HOVER, hov_t)
    };
    if selected || hov_t > 0.01 {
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
