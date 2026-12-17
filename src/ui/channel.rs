use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::platforms::PlatformKind;

use super::theme::{
    ACCENT, BG_APP, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, FONT_PAGE_TITLE,
    FONT_SECTION_TITLE, LIVE_RED, RADIUS_BADGE, RADIUS_CARD, RADIUS_CARD_LG, SOOP_BLUE, SPACE_2,
    SPACE_3, SPACE_4, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_soft, bold_font, font,
    format_uptime_full, format_viewers, lerp_color, with_alpha,
};
use super::widgets::{
    PillStyle, allocate_badge, error_banner, icon_button, notice_banner, paint_badge,
    paint_bottom_scrim, paint_circular_avatar, paint_icon_refresh, pill_button_sized,
    render_live_card_skeleton, render_vod_card,
};
use super::{MainView, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_channel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if pill_button_sized(
                        ui,
                        ui.make_persistent_id("ch_back_home"),
                        "← 홈으로",
                        false,
                        true,
                        PillStyle::Neutral,
                        32.0,
                        12.0,
                        FONT_BODY,
                    )
                    .clicked()
                    {
                        self.view = MainView::Home;
                    }

                    if let Some(page) = &self.channel_page
                        && let Some(ch_id) = page.detail.channel_id.clone()
                    {
                        let ch_plat = page.detail.platform;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                ui.make_persistent_id("ch_refresh"),
                                Vec2::splat(32.0),
                                !self.channel_loading,
                                None,
                                paint_icon_refresh,
                            )
                            .on_hover_text("채널 새로고침")
                            .clicked()
                            {
                                self.open_channel_page(ch_plat, ch_id, ctx);
                            }
                        });
                    }
                });

                ui.add_space(SPACE_3);

                if let Some(err) = self.channel_error.clone() {
                    let retry_target = self
                        .channel_page
                        .as_ref()
                        .and_then(|p| p.detail.channel_id.clone().map(|id| (p.detail.platform, id)));
                    let (retry, dismiss) = error_banner(
                        ui,
                        "channel_err",
                        &err,
                        retry_target.as_ref().map(|_| "다시 시도"),
                        true,
                    );
                    if dismiss {
                        self.channel_error = None;
                    }
                    if retry && let Some((plat, cid)) = retry_target {
                        self.open_channel_page(plat, cid, ctx);
                    }
                    ui.add_space(SPACE_3);
                }

                if self.channel_loading {
                    // Skeleton profile header + VOD row
                    egui::Frame::new()
                        .fill(BG_PANEL)
                        .corner_radius(CornerRadius::same(RADIUS_CARD_LG))
                        .inner_margin(Margin::same(20))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (av, _) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::hover());
                                ui.painter().circle_filled(av.center(), 34.0, BG_SURFACE);
                                ui.add_space(SPACE_3);
                                ui.vertical(|ui| {
                                    let (b1, _) = ui.allocate_exact_size(Vec2::new(180.0, 20.0), Sense::hover());
                                    ui.painter().rect_filled(b1, CornerRadius::same(RADIUS_BADGE), BG_SURFACE);
                                    ui.add_space(SPACE_2);
                                    let (b2, _) = ui.allocate_exact_size(Vec2::new(120.0, 14.0), Sense::hover());
                                    ui.painter().rect_filled(b2, CornerRadius::same(RADIUS_BADGE), BG_SURFACE);
                                });
                            });
                        });
                    ui.add_space(SPACE_4);
                    let avail_w = ui.available_width().max(260.0);
                    let spacing = SPACE_4;
                    let cols = ((avail_w + spacing) / (270.0 + spacing))
                        .floor()
                        .clamp(1.0, 5.0) as usize;
                    let card_w =
                        ((avail_w - spacing * (cols - 1) as f32) / cols as f32).floor();
                    let thumb_h = (card_w * 9.0 / 16.0).round();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = spacing;
                        for _ in 0..cols {
                            render_live_card_skeleton(ui, card_w, thumb_h);
                        }
                    });
                    return;
                }

                let Some(page) = self.channel_page.clone() else {
                    if self.channel_error.is_none() {
                        ui.label(
                            egui::RichText::new("선택된 채널이 없습니다.")
                                .font(font(FONT_BODY))
                                .color(TEXT_MUTED),
                        );
                    }
                    return;
                };

                let detail = &page.detail;
                let ch_plat = detail.platform;
                let ch_id = detail.channel_id.clone().unwrap_or_default();
                let ch_name = detail.channel_name.as_deref().unwrap_or("Unknown");
                let desc = detail.channel_description.as_deref().unwrap_or("");
                let followers = detail.follower_count.unwrap_or(0);
                let is_open = detail.open_live == Some(true);
                let is_following = detail
                    .personal_data
                    .as_ref()
                    .and_then(|p| p.following.as_ref())
                    .and_then(|f| f.following);

                let mut play_ch: Option<(PlatformKind, String)> = None;
                let mut follow_req: Option<(PlatformKind, String, bool)> = None;
                let mut trigger_login: Option<PlatformKind> = None;

                egui::ScrollArea::vertical()
                    .id_salt("channel_scroll")
                    .show(ui, |ui| {
                        // Show auth/follow error directly near channel actions
                        if let Some(err) = self.auth_error.clone() {
                            let (_, dismiss) =
                                error_banner(ui, "ch_auth_err", &err, None, true);
                            if dismiss {
                                self.auth_error = None;
                            }
                            ui.add_space(SPACE_3);
                        }

                        // Channel profile header card (surface contrast, no 1px gray box)
                        egui::Frame::new()
                            .fill(BG_PANEL)
                            .corner_radius(CornerRadius::same(RADIUS_CARD_LG))
                            .inner_margin(Margin::same(20))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (av_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(68.0),
                                        Sense::hover(),
                                    );
                                    paint_circular_avatar(
                                        ui,
                                        av_rect,
                                        detail.channel_image_url.as_deref(),
                                        ch_name,
                                        &mut self.thumbs,
                                        ctx,
                                        if is_open {
                                            Some(Stroke::new(2.0, LIVE_RED))
                                        } else {
                                            None
                                        },
                                    );

                                    ui.add_space(SPACE_4);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(ch_name)
                                                    .font(bold_font(FONT_PAGE_TITLE))
                                                    .color(TEXT_PRIMARY),
                                            );
                                            let (p_bg, p_fg) = match ch_plat {
                                                PlatformKind::Soop => {
                                                    (with_alpha(SOOP_BLUE, 0.18), SOOP_BLUE)
                                                }
                                                _ => (accent_soft(), ACCENT),
                                            };
                                            allocate_badge(
                                                ui,
                                                ch_plat.label(),
                                                bold_font(FONT_META),
                                                p_bg,
                                                p_fg,
                                                7.0,
                                                20.0,
                                                RADIUS_BADGE,
                                            );
                                            if detail.verified_mark == Some(true) {
                                                allocate_badge(
                                                    ui,
                                                    "인증",
                                                    bold_font(FONT_META),
                                                    accent_soft(),
                                                    ACCENT,
                                                    7.0,
                                                    20.0,
                                                    RADIUS_BADGE,
                                                );
                                            }
                                            if is_open {
                                                allocate_badge(
                                                    ui,
                                                    "LIVE",
                                                    bold_font(FONT_META),
                                                    LIVE_RED,
                                                    Color32::WHITE,
                                                    6.0,
                                                    20.0,
                                                    RADIUS_BADGE,
                                                );
                                            }
                                        });
                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "팔로워 {}",
                                                format_viewers(followers)
                                            ))
                                            .font(font(FONT_BODY))
                                            .color(TEXT_SECONDARY),
                                        );
                                        if !desc.is_empty() {
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(desc)
                                                        .font(font(FONT_BODY))
                                                        .color(TEXT_MUTED),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    });

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                        if is_open
                                            && pill_button_sized(
                                                ui,
                                                ui.make_persistent_id("ch_watch_live"),
                                                "생방송 시청",
                                                true,
                                                true,
                                                PillStyle::Accent,
                                                34.0,
                                                16.0,
                                                FONT_BODY,
                                            )
                                            .clicked()
                                        {
                                            play_ch = Some((ch_plat, ch_id.clone()));
                                        }

                                        if self.is_logged_in_for(ch_plat) {
                                            let following_now = is_following.unwrap_or(false);
                                            let btn_text = if self.follow_busy {
                                                "처리 중..."
                                            } else if following_now {
                                                "팔로잉 ✓"
                                            } else {
                                                "+ 팔로우"
                                            };
                                            if pill_button_sized(
                                                ui,
                                                ui.make_persistent_id(("ch_follow", ch_plat, &ch_id)),
                                                btn_text,
                                                following_now,
                                                !self.follow_busy,
                                                if following_now {
                                                    PillStyle::Accent
                                                } else {
                                                    PillStyle::Neutral
                                                },
                                                34.0,
                                                14.0,
                                                FONT_BODY,
                                            )
                                            .clicked()
                                            {
                                                follow_req = Some((ch_plat, ch_id.clone(), !following_now));
                                            }
                                        } else if pill_button_sized(
                                            ui,
                                            ui.make_persistent_id("ch_login_follow"),
                                            "로그인 후 팔로우",
                                            false,
                                            !self.login_in_progress_for(ch_plat),
                                            PillStyle::Neutral,
                                            34.0,
                                            14.0,
                                            FONT_BODY,
                                        )
                                        .clicked()
                                        {
                                            trigger_login = Some(ch_plat);
                                        }
                                    });
                                });
                            });

                        // Active live banner
                        if let Some(live) = &page.live
                            && live.status.as_deref() == Some("OPEN")
                        {
                            ui.add_space(SPACE_4);
                            ui.label(
                                egui::RichText::new("진행 중인 라이브")
                                    .font(bold_font(FONT_SECTION_TITLE))
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(SPACE_2);

                            let banner_w = ui.available_width();
                            let banner_h = 159.0;
                            let banner_id = ui.make_persistent_id(("ch_live_banner", &ch_id));
                            let (banner_rect, resp) = ui.allocate_exact_size(
                                Vec2::new(banner_w, banner_h),
                                Sense::click(),
                            );
                            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                            let hover_t = ctx.animate_bool(banner_id, resp.hovered());

                            let bg = lerp_color(BG_SURFACE, BG_HOVER, hover_t);
                            let stroke_col = lerp_color(
                                with_alpha(ACCENT, 0.30),
                                ACCENT,
                                hover_t,
                            );
                            ui.painter().rect(
                                banner_rect,
                                CornerRadius::same(RADIUS_CARD_LG),
                                bg,
                                Stroke::new(1.5, stroke_col),
                                StrokeKind::Inside,
                            );

                            let thumb_rect = Rect::from_min_size(
                                Pos2::new(banner_rect.left() + 12.0, banner_rect.top() + 12.0),
                                Vec2::new(240.0, 135.0),
                            );
                            if let Some(url) = live.thumbnail_url(480)
                                && let Some(tex) = self.thumbs.get_or_request(&url, ctx)
                            {
                                egui::Image::new(tex)
                                    .fit_to_exact_size(thumb_rect.size())
                                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                                    .paint_at(ui, thumb_rect);
                            } else {
                                ui.painter().rect_filled(
                                    thumb_rect,
                                    CornerRadius::same(RADIUS_CARD),
                                    BG_PANEL,
                                );
                            }
                            paint_bottom_scrim(
                                ui.painter(),
                                thumb_rect,
                                28.0,
                                RADIUS_CARD as f32,
                                185,
                            );
                            paint_badge(
                                ui.painter(),
                                Pos2::new(thumb_rect.left() + SPACE_2, thumb_rect.top() + SPACE_2),
                                "LIVE",
                                bold_font(FONT_META),
                                LIVE_RED,
                                Color32::WHITE,
                                6.0,
                                20.0,
                                RADIUS_BADGE,
                            );

                            let info_rect = Rect::from_min_max(
                                Pos2::new(thumb_rect.right() + SPACE_4, banner_rect.top() + 16.0),
                                Pos2::new(banner_rect.right() - 16.0, banner_rect.bottom() - 16.0),
                            );
                            ui.scope_builder(egui::UiBuilder::new().max_rect(info_rect), |ui| {
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(
                                                live.live_title.as_deref().unwrap_or("제목 없음"),
                                            )
                                            .font(bold_font(FONT_SECTION_TITLE))
                                            .color(TEXT_PRIMARY),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(SPACE_2);
                                    let cat = live.live_category_value.as_deref().unwrap_or("");
                                    let viewers = live.concurrent_user_count.unwrap_or(0);
                                    let uptime_suffix = live
                                        .open_date
                                        .as_deref()
                                        .and_then(format_uptime_full)
                                        .map(|u| format!(" · {u}"))
                                        .unwrap_or_default();
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} · {} 시청 중{}",
                                            if cat.is_empty() { "라이브" } else { cat },
                                            format_viewers(viewers),
                                            uptime_suffix
                                        ))
                                        .font(font(FONT_BODY))
                                        .color(TEXT_SECONDARY),
                                    );
                                });
                            });

                            if resp.clicked() {
                                play_ch = Some((ch_plat, ch_id.clone()));
                            }
                        }

                        // Recent VODs grid
                        ui.add_space(SPACE_4);
                        ui.label(
                            egui::RichText::new("최근 동영상 (VOD)")
                                .font(bold_font(FONT_SECTION_TITLE))
                                .color(TEXT_PRIMARY),
                        );

                        if let Some(notice) = self.channel_notice.clone() {
                            ui.add_space(SPACE_2);
                            if notice_banner(ui, "channel_vod_notice", &notice) {
                                self.channel_notice = None;
                            }
                        }

                        ui.add_space(SPACE_3);

                        if page.videos.is_empty() {
                            ui.label(
                                egui::RichText::new("등록된 동영상이 없습니다.")
                                    .font(font(FONT_BODY))
                                    .color(TEXT_MUTED),
                            );
                        } else {
                            let avail_w = ui.available_width().max(260.0);
                            let spacing = SPACE_4;
                            let cols = ((avail_w + spacing) / (270.0 + spacing))
                                .floor()
                                .clamp(1.0, 5.0) as usize;
                            let card_w =
                                ((avail_w - spacing * (cols - 1) as f32) / cols as f32).floor();
                            let thumb_h = (card_w * 9.0 / 16.0).round();

                            for chunk in page.videos.chunks(cols) {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = spacing;
                                    for vid in chunk {
                                        if render_vod_card(
                                            ui,
                                            vid,
                                            card_w,
                                            thumb_h,
                                            &mut self.thumbs,
                                            ctx,
                                        ) {
                                            self.channel_notice = Some(
                                                "VOD 재생은 Phase 3에서 지원 예정입니다.".into(),
                                            );
                                        }
                                    }
                                });
                                ui.add_space(spacing);
                            }
                        }
                    });

                if let Some(plat) = trigger_login {
                    self.start_login_for(plat, ctx);
                }
                if let Some((plat, cid, target)) = follow_req {
                    self.toggle_follow(plat, cid, target, ctx);
                }
                if let Some((plat, cid)) = play_ch {
                    self.play_channel(plat, cid, ctx);
                }
            });
    }
}
