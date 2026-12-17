use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::platforms::PlatformKind;

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, SPACE_1, SPACE_2, SPACE_3,
    TEXT_MUTED, TEXT_PRIMARY, TOP_BAR_HEIGHT, bold_font, border_hairline, font, lerp_color,
};
use super::widgets::{
    PillStyle, icon_button, measure_text, paint_icon_close, paint_icon_search, paint_icon_sidebar,
    pill_button_sized,
};
use super::{MainView, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let panel_resp = egui::Panel::top("top_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                let row_rect = ui.max_rect();
                let mut submit_search = false;
                let mut clear_search = false;

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_2;

                    // Brand logo
                    let brand_galley = ui.painter().layout_no_wrap(
                        "STREAM".to_owned(),
                        bold_font(17.0),
                        ACCENT,
                    );
                    let (brand_rect, brand_resp) = ui.allocate_exact_size(
                        Vec2::new(brand_galley.size().x + 6.0, 32.0),
                        Sense::click(),
                    );
                    let brand_hov = ctx.animate_bool(ui.make_persistent_id("brand_hov"), brand_resp.hovered());
                    ui.painter().galley(
                        Pos2::new(
                            brand_rect.left() + 3.0,
                            brand_rect.center().y - brand_galley.size().y * 0.5,
                        ),
                        brand_galley,
                        lerp_color(ACCENT, Color32::WHITE, brand_hov * 0.25),
                    );
                    if brand_resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.view = MainView::Home;
                    }

                    // Platform chips
                    if pill_button_sized(
                        ui,
                        ui.make_persistent_id("plat_chzzk"),
                        PlatformKind::Chzzk.label(),
                        self.active_platform == PlatformKind::Chzzk,
                        true,
                        PillStyle::Neutral,
                        30.0,
                        10.0,
                        FONT_BODY,
                    )
                    .clicked()
                    {
                        self.active_platform = PlatformKind::Chzzk;
                    }

                    pill_button_sized(
                        ui,
                        ui.make_persistent_id("plat_soop"),
                        PlatformKind::Soop.label(),
                        self.active_platform == PlatformKind::Soop,
                        false,
                        PillStyle::Neutral,
                        30.0,
                        10.0,
                        FONT_BODY,
                    )
                    .on_disabled_hover_text("SOOP 모듈 구현 예정");

                    // Hairline vertical divider
                    let (div_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                    ui.painter().line_segment(
                        [div_rect.center_top(), div_rect.center_bottom()],
                        Stroke::new(1.0, border_hairline()),
                    );

                    // View navigation pills
                    if pill_button_sized(
                        ui,
                        ui.make_persistent_id("nav_home"),
                        "홈",
                        self.view == MainView::Home,
                        true,
                        PillStyle::Neutral,
                        30.0,
                        11.0,
                        FONT_BODY,
                    )
                    .clicked()
                    {
                        self.view = MainView::Home;
                    }

                    if let Some(page) = &self.channel_page {
                        let ch_label: String = page
                            .detail
                            .channel_name
                            .as_deref()
                            .unwrap_or("채널")
                            .chars()
                            .take(12)
                            .collect();
                        if pill_button_sized(
                            ui,
                            ui.make_persistent_id("nav_channel"),
                            &ch_label,
                            self.view == MainView::Channel,
                            true,
                            PillStyle::Neutral,
                            30.0,
                            11.0,
                            FONT_BODY,
                        )
                        .clicked()
                        {
                            self.view = MainView::Channel;
                        }
                    }

                    if let Some(stream) = &self.current_stream {
                        let short_name: String = stream.channel_name.chars().take(10).collect();
                        let label = format!("● {short_name}");
                        if pill_button_sized(
                            ui,
                            ui.make_persistent_id("nav_player"),
                            &label,
                            self.view == MainView::Player,
                            true,
                            PillStyle::Neutral,
                            30.0,
                            11.0,
                            FONT_BODY,
                        )
                        .clicked()
                        {
                            self.view = MainView::Player;
                        }
                    }

                    ui.add_space(SPACE_1);

                    // Capsule search bar (max 440px, 1.5px ACCENT border on focus, clear × button)
                    let reserved_right = 300.0;
                    let search_w = (ui.available_width() - reserved_right).clamp(180.0, 440.0);
                    let search_h = 34.0;
                    let (search_rect, _) =
                        ui.allocate_exact_size(Vec2::new(search_w, search_h), Sense::hover());

                    let te_id = ui.make_persistent_id("top_search_input");
                    let has_focus = ctx.memory(|m| m.has_focus(te_id));
                    let hov_search = ui.rect_contains_pointer(search_rect);
                    let focus_t = ctx.animate_bool(te_id.with("focus"), has_focus);
                    let hov_t = ctx.animate_bool(te_id.with("hov"), hov_search);

                    let search_bg = lerp_color(BG_SURFACE, BG_HOVER, hov_t * 0.65);
                    let search_stroke = if focus_t > 0.01 {
                        Stroke::new(1.5, lerp_color(border_hairline(), ACCENT, focus_t))
                    } else {
                        Stroke::new(1.0, border_hairline())
                    };
                    ui.painter().rect(
                        search_rect,
                        CornerRadius::same(17),
                        search_bg,
                        search_stroke,
                        StrokeKind::Inside,
                    );

                    // Left search icon (clickable to submit)
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(search_rect.left() + 6.0, search_rect.top() + 2.0),
                        Vec2::splat(30.0),
                    );
                    let icon_resp = ui
                        .interact(icon_rect, te_id.with("icon"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    paint_icon_search(
                        ui.painter(),
                        icon_rect.center(),
                        lerp_color(TEXT_MUTED, ACCENT, focus_t),
                    );
                    if icon_resp.clicked() {
                        submit_search = true;
                    }

                    let show_clear = !self.search_input.is_empty();
                    let right_pad = if show_clear { 34.0 } else { 14.0 };
                    let input_rect = Rect::from_min_max(
                        Pos2::new(icon_rect.right() + 2.0, search_rect.top() + 5.0),
                        Pos2::new(search_rect.right() - right_pad, search_rect.bottom() - 5.0),
                    );

                    let mut enter_pressed = false;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(input_rect), |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_input)
                                .id(te_id)
                                .frame(egui::Frame::NONE)
                                .font(font(FONT_BODY))
                                .text_color(TEXT_PRIMARY)
                                .desired_width(input_rect.width())
                                .hint_text("스트리머 / 방송 검색 또는 채널 ID · URL"),
                        );
                        enter_pressed =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });
                    if enter_pressed {
                        submit_search = true;
                    }

                    if show_clear {
                        let clear_rect = Rect::from_min_size(
                            Pos2::new(search_rect.right() - 32.0, search_rect.top() + 2.0),
                            Vec2::splat(30.0),
                        );
                        let clear_resp = ui
                            .interact(clear_rect, te_id.with("clear"), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let chov = ctx.animate_bool(te_id.with("chov"), clear_resp.hovered());
                        paint_icon_close(
                            ui.painter(),
                            clear_rect.center(),
                            4.2,
                            lerp_color(TEXT_MUTED, TEXT_PRIMARY, chov),
                        );
                        if clear_resp.clicked() {
                            clear_search = true;
                        }
                    }

                    // Right cluster: Sidebar toggle + Login / Profile chip
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;

                        if icon_button(
                            ui,
                            ui.make_persistent_id("toggle_sidebar_btn"),
                            Vec2::splat(32.0),
                            true,
                            None,
                            |p, c, col| paint_icon_sidebar(p, c, self.show_sidebar, col),
                        )
                        .on_hover_text(if self.show_sidebar {
                            "사이드바 닫기 (T)"
                        } else {
                            "사이드바 열기 (T)"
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
                            if pill_button_sized(
                                ui,
                                ui.make_persistent_id("logout_btn"),
                                "로그아웃",
                                false,
                                true,
                                PillStyle::Neutral,
                                30.0,
                                10.0,
                                FONT_META,
                            )
                            .clicked()
                            {
                                self.logout(ctx);
                            }

                            // Profile status chip
                            let nick_sz = measure_text(ui, &nick, bold_font(FONT_BODY));
                            let chip_w = (nick_sz.x + 30.0).min(160.0);
                            let (chip_rect, _) =
                                ui.allocate_exact_size(Vec2::new(chip_w, 30.0), Sense::hover());
                            ui.painter().rect_filled(
                                chip_rect,
                                CornerRadius::same(15),
                                BG_SURFACE,
                            );
                            ui.painter().circle_filled(
                                Pos2::new(chip_rect.left() + 12.0, chip_rect.center().y),
                                3.5,
                                ACCENT,
                            );
                            let galley = ui.painter().layout_no_wrap(
                                nick,
                                bold_font(FONT_BODY),
                                TEXT_PRIMARY,
                            );
                            ui.painter()
                                .with_clip_rect(chip_rect.shrink2(Vec2::new(6.0, 0.0)))
                                .galley(
                                    Pos2::new(
                                        chip_rect.left() + 21.0,
                                        chip_rect.center().y - galley.size().y * 0.5,
                                    ),
                                    galley,
                                    TEXT_PRIMARY,
                                );
                        } else if pill_button_sized(
                            ui,
                            ui.make_persistent_id("login_btn"),
                            if self.login_in_progress {
                                "로그인 중..."
                            } else {
                                "네이버 로그인"
                            },
                            false,
                            !self.login_in_progress,
                            PillStyle::Accent,
                            30.0,
                            SPACE_3,
                            FONT_BODY,
                        )
                        .clicked()
                        {
                            self.start_login(ctx);
                        }
                    });
                });

                let _ = row_rect;
                if clear_search {
                    self.search_input.clear();
                    if matches!(self.feed_mode, super::FeedMode::Search(_)) {
                        self.load_home_feed(super::FeedMode::Popular, ctx);
                    }
                }
                if submit_search {
                    self.submit_search_or_play(ctx);
                }
            });

        // 1px bottom hairline divider
        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );
    }
}
