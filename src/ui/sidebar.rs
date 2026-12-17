use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Margin, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::platforms::PlatformKind;

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CONTROL, SIDEBAR_WIDTH, SOOP_BLUE, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_soft, bold_font, border_hairline, font, format_viewers,
    lerp_color, with_alpha,
};
use super::widgets::{
    PillStyle, error_banner, icon_button, measure_badge_width, measure_text, paint_badge,
    paint_circular_avatar, paint_icon_close, paint_icon_refresh, paint_icon_search,
    pill_button_sized, segmented_control,
};
use super::{SidebarTab, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let panel_resp = egui::Panel::left("live_sidebar")
            .default_size(SIDEBAR_WIDTH)
            .min_size(248.0)
            .max_size(276.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::same(SPACE_3 as i8)),
            )
            .show(ui, |ui| {
                // Header: Segmented Control (인기 / 팔로우) + Refresh button
                ui.horizontal(|ui| {
                    let prev_tab = self.sidebar_tab;
                    let active_idx = match self.sidebar_tab {
                        SidebarTab::Popular => 0,
                        SidebarTab::Following => 1,
                    };
                    let seg_w = (ui.available_width() - 38.0).max(120.0);
                    if let Some(next_idx) = segmented_control(
                        ui,
                        "sidebar_tabs",
                        &["인기", "팔로우"],
                        active_idx,
                        Some(seg_w),
                    ) {
                        self.sidebar_tab = if next_idx == 0 {
                            SidebarTab::Popular
                        } else {
                            SidebarTab::Following
                        };
                    }
                    if self.sidebar_tab != prev_tab {
                        self.sidebar_error = None;
                        self.refresh_sidebar_lives(ctx);
                    }

                    if icon_button(
                        ui,
                        ui.make_persistent_id("sidebar_refresh"),
                        Vec2::splat(32.0),
                        !self.sidebar_loading,
                        None,
                        paint_icon_refresh,
                    )
                    .on_hover_text("목록 새로고침")
                    .clicked()
                    {
                        self.refresh_sidebar_lives(ctx);
                    }
                });

                ui.add_space(SPACE_2);

                let active_plat = self.active_platform;
                if self.sidebar_tab == SidebarTab::Following && !self.is_logged_in_for(active_plat) {
                    let login_plat = match active_plat {
                        PlatformKind::Soop => PlatformKind::Soop,
                        _ => PlatformKind::Chzzk,
                    };
                    let login_busy = self.login_in_progress_for(login_plat);
                    let prompt_msg = match active_plat {
                        PlatformKind::Soop => "SOOP 즐겨찾기 생방송을 보려면\nSOOP 로그인이 필요합니다.",
                        PlatformKind::Chzzk => "팔로우 중인 생방송을 보려면\n네이버 로그인이 필요합니다.",
                        PlatformKind::All => "팔로우·즐겨찾기 생방송을 보려면\n치지직 또는 SOOP 로그인이 필요합니다.",
                    };
                    egui::Frame::new()
                        .fill(BG_SURFACE)
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new(prompt_msg)
                                    .font(font(FONT_BODY))
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(SPACE_3);
                            if pill_button_sized(
                                ui,
                                ui.make_persistent_id("sidebar_login_cta"),
                                if login_busy {
                                    "로그인 중..."
                                } else if login_plat == PlatformKind::Soop {
                                    "SOOP 로그인"
                                } else {
                                    "네이버 로그인"
                                },
                                false,
                                !login_busy,
                                PillStyle::Accent,
                                32.0,
                                14.0,
                                FONT_BODY,
                            )
                            .clicked()
                            {
                                self.start_login_for(login_plat, ctx);
                            }
                        });
                    return;
                }

                // Quick filter input
                let filter_w = ui.available_width();
                let (filter_rect, _) =
                    ui.allocate_exact_size(Vec2::new(filter_w, 32.0), Sense::hover());
                let fid = ui.make_persistent_id("sidebar_filter_input");
                let f_focus = ctx.memory(|m| m.has_focus(fid));
                let f_focus_t = ctx.animate_bool(fid.with("foc"), f_focus);
                let f_stroke = if f_focus_t > 0.01 {
                    Stroke::new(1.5, lerp_color(border_hairline(), ACCENT, f_focus_t))
                } else {
                    Stroke::NONE
                };
                ui.painter().rect(
                    filter_rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    BG_SURFACE,
                    f_stroke,
                    StrokeKind::Inside,
                );
                paint_icon_search(
                    ui.painter(),
                    Pos2::new(filter_rect.left() + 15.0, filter_rect.center().y),
                    lerp_color(TEXT_MUTED, ACCENT, f_focus_t),
                );
                let has_filter = !self.sidebar_filter.is_empty();
                let f_input_rect = Rect::from_min_max(
                    Pos2::new(filter_rect.left() + 28.0, filter_rect.top() + 5.0),
                    Pos2::new(
                        filter_rect.right() - if has_filter { 28.0 } else { 10.0 },
                        filter_rect.bottom() - 5.0,
                    ),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(f_input_rect), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sidebar_filter)
                            .id(fid)
                            .frame(egui::Frame::NONE)
                            .font(font(FONT_BODY))
                            .text_color(TEXT_PRIMARY)
                            .desired_width(f_input_rect.width())
                            .hint_text(
                                egui::RichText::new("목록 내 빠른 필터...")
                                    .font(font(FONT_BODY))
                                    .color(TEXT_SECONDARY),
                            ),
                    );
                });
                if has_filter {
                    let clr_rect = Rect::from_min_size(
                        Pos2::new(filter_rect.right() - 26.0, filter_rect.top() + 3.0),
                        Vec2::splat(26.0),
                    );
                    let clr_resp = ui
                        .interact(clr_rect, fid.with("clr"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    paint_icon_close(ui.painter(), clr_rect.center(), 3.6, TEXT_MUTED);
                    if clr_resp.clicked() {
                        self.sidebar_filter.clear();
                    }
                }

                ui.add_space(SPACE_2);

                if let Some(err) = self.sidebar_error.clone() {
                    let (retry, dismiss) = error_banner(
                        ui,
                        "sidebar_err",
                        &err,
                        Some("재시도"),
                        true,
                    );
                    if dismiss {
                        self.sidebar_error = None;
                    }
                    if retry {
                        self.refresh_sidebar_lives(ctx);
                    }
                    ui.add_space(SPACE_2);
                }

                let active_list = match self.sidebar_tab {
                    SidebarTab::Popular => &self.sidebar_lives,
                    SidebarTab::Following => &self.following_lives,
                };

                if self.sidebar_loading && active_list.is_empty() {
                    for _ in 0..7 {
                        let w = ui.available_width();
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::hover());
                        ui.painter()
                            .circle_filled(Pos2::new(r.left() + 25.0, r.center().y), 17.0, BG_SURFACE);
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(r.left() + 52.0, r.top() + 11.0),
                                Vec2::new((w - 110.0).max(40.0), 12.0),
                            ),
                            CornerRadius::same(RADIUS_BADGE),
                            BG_SURFACE,
                        );
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(r.left() + 52.0, r.top() + 29.0),
                                Vec2::new((w - 135.0).max(30.0), 11.0),
                            ),
                            CornerRadius::same(RADIUS_BADGE),
                            BG_SURFACE,
                        );
                        ui.add_space(SPACE_1);
                    }
                    return;
                }

                let filter_lower = self.sidebar_filter.trim().to_lowercase();
                let mut clicked_stream: Option<(PlatformKind, String)> = None;
                let show_plat_tag = self.active_platform == PlatformKind::All;

                egui::ScrollArea::vertical()
                    .id_salt("sidebar_list_scroll")
                    .show(ui, |ui| {
                        let mut shown = 0usize;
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
                            shown += 1;

                            let is_active = self
                                .current_stream
                                .as_ref()
                                .is_some_and(|s| s.platform == live.platform && &s.channel_id == ch_id);
                            let viewers = live.concurrent_user_count.unwrap_or(0);
                            let adult = live.adult == Some(true);

                            let row_w = ui.available_width();
                            let row_h = 52.0;
                            let row_id = ui.make_persistent_id(("sb_row", live.platform, ch_id));
                            let (row_rect, resp) =
                                ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::click());
                            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                            let hover_t = ctx.animate_bool(row_id, resp.hovered());

                            let row_bg = if is_active {
                                lerp_color(accent_soft(), BG_HOVER, hover_t * 0.45)
                            } else {
                                with_alpha(BG_HOVER, hover_t)
                            };
                            if is_active || hover_t > 0.01 {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(RADIUS_CONTROL),
                                    row_bg,
                                );
                            }
                            if is_active {
                                let bar = Rect::from_min_size(
                                    Pos2::new(row_rect.left() + 2.0, row_rect.top() + 10.0),
                                    Vec2::new(3.0, row_h - 20.0),
                                );
                                ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
                            }

                            // Left 34px circular avatar
                            let av_rect = Rect::from_min_size(
                                Pos2::new(row_rect.left() + SPACE_2, row_rect.center().y - 17.0),
                                Vec2::splat(34.0),
                            );
                            paint_circular_avatar(
                                ui,
                                av_rect,
                                ch.channel_image_url.as_deref(),
                                ch_name,
                                &mut self.thumbs,
                                ctx,
                                if is_active {
                                    Some(Stroke::new(1.5, ACCENT))
                                } else {
                                    None
                                },
                            );

                            // Right: 6px LIVE_RED dot + viewer count (12px)
                            let viewer_str = format_viewers(viewers);
                            let viewer_galley = ui.painter().layout_no_wrap(
                                viewer_str,
                                font(FONT_META),
                                TEXT_PRIMARY,
                            );
                            let right_block_w = 6.0 + 5.0 + viewer_galley.size().x + SPACE_2;
                            let dot_center = Pos2::new(
                                row_rect.right() - right_block_w + 3.0,
                                row_rect.top() + 17.0,
                            );
                            ui.painter().circle_filled(dot_center, 3.0, LIVE_RED);
                            ui.painter().galley(
                                Pos2::new(
                                    dot_center.x + 6.0,
                                    dot_center.y - viewer_galley.size().y * 0.5,
                                ),
                                viewer_galley,
                                TEXT_PRIMARY,
                            );

                            // Center: 1-line nickname (13px) + 2-line category/title (12px)
                            let text_x = av_rect.right() + SPACE_2 + 2.0;
                            let name_avail = (row_rect.right() - right_block_w - text_x - 4.0).max(30.0);
                            let plat_tag_w = if show_plat_tag {
                                measure_badge_width(ui, live.platform.label(), bold_font(FONT_META), 4.0) + 4.0
                            } else {
                                0.0
                            };
                            let adult_w = if adult {
                                measure_badge_width(ui, "19", bold_font(FONT_META), 4.0) + 4.0
                            } else {
                                0.0
                            };

                            let mut name_job = LayoutJob::single_section(
                                ch_name.to_owned(),
                                TextFormat {
                                    font_id: bold_font(FONT_BODY),
                                    color: if is_active { ACCENT } else { TEXT_PRIMARY },
                                    ..Default::default()
                                },
                            );
                            name_job.wrap = TextWrapping {
                                max_width: (name_avail - adult_w - plat_tag_w).max(20.0),
                                max_rows: 1,
                                overflow_character: Some('…'),
                                ..Default::default()
                            };
                            let name_galley = ui.painter().layout_job(name_job);
                            let name_pos = Pos2::new(text_x, row_rect.top() + 8.0);
                            ui.painter().galley(name_pos, name_galley.clone(), TEXT_PRIMARY);

                            let mut badge_x = name_pos.x + name_galley.size().x + 4.0;
                            if show_plat_tag {
                                let (p_bg, p_fg) = match live.platform {
                                    PlatformKind::Soop => (with_alpha(SOOP_BLUE, 0.18), SOOP_BLUE),
                                    _ => (accent_soft(), ACCENT),
                                };
                                let br = paint_badge(
                                    ui.painter(),
                                    Pos2::new(badge_x, name_pos.y + 1.0),
                                    live.platform.label(),
                                    bold_font(FONT_META),
                                    p_bg,
                                    p_fg,
                                    4.0,
                                    16.0,
                                    RADIUS_BADGE,
                                );
                                badge_x = br.right() + 4.0;
                            }
                            if adult {
                                paint_badge(
                                    ui.painter(),
                                    Pos2::new(badge_x, name_pos.y + 1.0),
                                    "19",
                                    bold_font(FONT_META),
                                    with_alpha(LIVE_RED, 0.18),
                                    LIVE_RED,
                                    4.0,
                                    16.0,
                                    RADIUS_BADGE,
                                );
                            }

                            let sub_text = if !cat.is_empty() { cat } else { title };
                            let sub_avail = (row_rect.right() - SPACE_2 - text_x).max(30.0);
                            let mut sub_job = LayoutJob::single_section(
                                sub_text.to_owned(),
                                TextFormat {
                                    font_id: font(FONT_META),
                                    color: TEXT_SECONDARY,
                                    ..Default::default()
                                },
                            );
                            sub_job.wrap = TextWrapping {
                                max_width: sub_avail,
                                max_rows: 1,
                                overflow_character: Some('…'),
                                ..Default::default()
                            };
                            let sub_galley = ui.painter().layout_job(sub_job);
                            ui.painter().galley(
                                Pos2::new(text_x, row_rect.top() + 28.0),
                                sub_galley,
                                TEXT_SECONDARY,
                            );

                            if resp.clicked() {
                                let target = live
                                    .stream_id
                                    .as_ref()
                                    .filter(|_| live.platform == PlatformKind::Soop)
                                    .map(|bno| format!("https://play.sooplive.co.kr/{ch_id}/{bno}"))
                                    .unwrap_or_else(|| ch_id.clone());
                                clicked_stream = Some((live.platform, target));
                            }
                            let _ = measure_text;
                            ui.add_space(2.0);
                        }

                        if shown == 0 && !self.sidebar_loading {
                            ui.add_space(SPACE_3);
                            ui.painter().text(
                                Pos2::new(ui.max_rect().center().x, ui.cursor().top() + 14.0),
                                Align2::CENTER_CENTER,
                                if filter_lower.is_empty() {
                                    "표시할 생방송이 없습니다."
                                } else {
                                    "일치하는 방송이 없습니다."
                                },
                                font(FONT_META),
                                TEXT_MUTED,
                            );
                        }
                    });

                if let Some((plat, target)) = clicked_stream {
                    self.play_channel(plat, target, ctx);
                }
            });

        // 1px right hairline divider
        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.right(), rect.top()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );
    }
}
