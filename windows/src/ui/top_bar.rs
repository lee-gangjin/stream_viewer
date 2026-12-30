use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind, Vec2,
};

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_CARD,
    RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    TOP_BAR_HEIGHT, bold_font, border_hairline, font, lerp_color, with_alpha,
};
use super::widgets::{
    PillStyle, icon_button, measure_text, paint_icon_close, paint_icon_download, paint_icon_menu,
    paint_icon_pin, paint_icon_search, pill_button_sized,
};
use super::{FeedMode, MainView, ResolvedMedia, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut search_bar_rect: Option<Rect> = None;
        let mut submit_search = false;
        let mut clear_search = false;
        let mut clicked_recent: Option<String> = None;
        let mut remove_recent: Option<String> = None;
        let mut clear_all_recents = false;

        let panel_resp = egui::Panel::top("top_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_2;

                    // Left hamburger menu (toggles mini-rail / expanded sidebar or exits theater mode)
                    if icon_button(
                        ui,
                        ui.make_persistent_id("top_menu_btn"),
                        Vec2::splat(34.0),
                        true,
                        None,
                        paint_icon_menu,
                    )
                    .on_hover_text(if self.theater_mode {
                        "극장 모드 종료 (W)"
                    } else if self.show_sidebar {
                        "사이드바 접기 (T)"
                    } else {
                        "사이드바 펼치기 (T)"
                    })
                    .clicked()
                    {
                        if self.theater_mode {
                            self.theater_mode = false;
                        } else {
                            self.show_sidebar = !self.show_sidebar;
                        }
                    }

                    // Brand logo
                    let brand_galley = ui.painter().layout_no_wrap(
                        "STREAM".to_owned(),
                        bold_font(18.0),
                        ACCENT,
                    );
                    let (brand_rect, brand_resp) = ui.allocate_exact_size(
                        Vec2::new(brand_galley.size().x + 6.0, 32.0),
                        Sense::click(),
                    );
                    let brand_hov =
                        ctx.animate_bool(ui.make_persistent_id("brand_hov"), brand_resp.hovered());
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
                        self.theater_mode = false;
                        self.view = MainView::Home;
                    }

                    // Hairline vertical divider
                    let (div_rect, _) =
                        ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                    ui.painter().line_segment(
                        [div_rect.center_top(), div_rect.center_bottom()],
                        Stroke::new(1.0, border_hairline()),
                    );

                    // Top nav pills
                    if pill_button_sized(
                        ui,
                        ui.make_persistent_id("nav_home"),
                        "전체 방송",
                        self.view == MainView::Home && self.feed_mode == FeedMode::Popular,
                        true,
                        PillStyle::Neutral,
                        30.0,
                        11.0,
                        FONT_BODY,
                    )
                    .clicked()
                    {
                        self.theater_mode = false;
                        self.view = MainView::Home;
                        if self.feed_mode != FeedMode::Popular {
                            self.load_home_feed(FeedMode::Popular, ctx);
                        }
                    }

                    if self.is_logged_in()
                        && pill_button_sized(
                            ui,
                            ui.make_persistent_id("nav_following"),
                            "팔로잉",
                            self.view == MainView::Home && self.feed_mode == FeedMode::Following,
                            true,
                            PillStyle::Neutral,
                            30.0,
                            11.0,
                            FONT_BODY,
                        )
                        .clicked()
                    {
                        self.theater_mode = false;
                        self.view = MainView::Home;
                        self.load_home_feed(FeedMode::Following, ctx);
                    }

                    if let Some(page) = &self.channel_page {
                        let ch_label: String = page
                            .detail
                            .channel_name
                            .as_deref()
                            .unwrap_or("채널")
                            .chars()
                            .take(10)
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
                            self.theater_mode = false;
                            self.view = MainView::Channel;
                        }
                    }

                    if let Some(media) = &self.current_media {
                        let short_name: String = media.channel_name().chars().take(10).collect();
                        let label = match media {
                            ResolvedMedia::Live(_) => format!("● {short_name}"),
                            ResolvedMedia::Vod(_) => format!("VOD · {short_name}"),
                        };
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

                    // Capsule search bar (max 460px, 1.5px ACCENT border on focus, recent dropdown)
                    let reserved_right = 240.0;
                    let search_w = (ui.available_width() - reserved_right).clamp(160.0, 460.0);
                    let search_h = 36.0;
                    let (search_rect, _) =
                        ui.allocate_exact_size(Vec2::new(search_w, search_h), Sense::hover());
                    search_bar_rect = Some(search_rect);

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
                        CornerRadius::same(18),
                        search_bg,
                        search_stroke,
                        StrokeKind::Inside,
                    );

                    // Left search icon (clickable to submit)
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(search_rect.left() + 6.0, search_rect.top() + 3.0),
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
                    let right_pad = if show_clear { 36.0 } else { 14.0 };
                    let input_rect = Rect::from_min_max(
                        Pos2::new(icon_rect.right() + 2.0, search_rect.top() + 6.0),
                        Pos2::new(search_rect.right() - right_pad, search_rect.bottom() - 6.0),
                    );

                    let mut enter_pressed = false;
                    let ime_composing = ctx.input(|i| {
                        i.events.iter().any(|e| {
                            matches!(e, egui::Event::Ime(egui::ImeEvent::Preedit { text: s, .. }) if !s.is_empty())
                        })
                    });
                    ui.scope_builder(egui::UiBuilder::new().max_rect(input_rect), |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_input)
                                .id(te_id)
                                .frame(egui::Frame::NONE)
                                .font(font(FONT_BODY))
                                .text_color(TEXT_PRIMARY)
                                .desired_width(input_rect.width())
                                .hint_text(
                                    egui::RichText::new("채널, 라이브, 동영상 검색 또는 URL 입력")
                                        .font(font(FONT_BODY))
                                        .color(TEXT_SECONDARY),
                                ),
                        );
                        if (resp.gained_focus() || resp.clicked())
                            && !self.recent_searches.is_empty()
                        {
                            self.search_dropdown_open = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter))
                            && (resp.lost_focus() || resp.has_focus())
                        {
                            if ime_composing {
                                resp.request_focus();
                            } else {
                                enter_pressed = true;
                            }
                        }
                    });
                    if enter_pressed {
                        submit_search = true;
                    }

                    if show_clear {
                        let clear_rect = Rect::from_min_size(
                            Pos2::new(search_rect.right() - 34.0, search_rect.top() + 3.0),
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

                    // Right cluster: Always-On-Top Pin + Account controls
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;

                        let aot_pinned = self.always_on_top;
                        if icon_button(
                            ui,
                            ui.make_persistent_id("top_aot_btn"),
                            Vec2::splat(32.0),
                            true,
                            None,
                            |p, c, col| {
                                paint_icon_pin(
                                    p,
                                    c,
                                    aot_pinned,
                                    if aot_pinned { ACCENT } else { col },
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

                        let has_upd = self.update_available_badge;
                        let upd_resp = icon_button(
                            ui,
                            ui.make_persistent_id("top_update_btn"),
                            Vec2::splat(32.0),
                            true,
                            None,
                            |p, c, col| {
                                paint_icon_download(p, c, if has_upd { ACCENT } else { col });
                                if has_upd {
                                    p.circle_filled(Pos2::new(c.x + 8.0, c.y - 8.0), 3.5, ACCENT);
                                }
                            },
                        )
                        .on_hover_text(if has_upd {
                            "새 업데이트 사용 가능 — 클릭하여 설치"
                        } else {
                            "업데이트 확인"
                        });
                        if upd_resp.clicked() {
                            if has_upd {
                                self.update_dialog_open = true;
                            } else {
                                self.start_update_check(true, ctx);
                            }
                        }

                        self.render_account_controls(ui, ctx);
                    });
                });
            });

        // 1px bottom hairline divider
        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );

        // Recent searches dropdown overlay
        if self.search_dropdown_open
            && !self.recent_searches.is_empty()
            && let Some(srect) = search_bar_rect
        {
            let drop_pos = Pos2::new(srect.left(), srect.bottom() + 4.0);
            let drop_w = srect.width();
            let items = self.recent_searches.clone();
            let area_resp = egui::Area::new(egui::Id::unique("recent_search_dropdown"))
                .order(Order::Foreground)
                .fixed_pos(drop_pos)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, border_hairline()))
                        .corner_radius(CornerRadius::same(RADIUS_CARD))
                        .inner_margin(Margin::same(SPACE_2 as i8))
                        .show(ui, |ui| {
                            ui.set_width((drop_w - SPACE_2 * 2.0).max(160.0));
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("최근 검색어")
                                        .font(bold_font(FONT_META))
                                        .color(TEXT_SECONDARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (clr_r, clr_resp) = ui.allocate_exact_size(
                                        Vec2::new(
                                            measure_text(ui, "전체 삭제", font(FONT_META)).x + 8.0,
                                            22.0,
                                        ),
                                        Sense::click(),
                                    );
                                    let hov = clr_resp.hovered();
                                    ui.painter().text(
                                        clr_r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "전체 삭제",
                                        font(FONT_META),
                                        if hov { LIVE_RED } else { TEXT_MUTED },
                                    );
                                    if clr_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        clear_all_recents = true;
                                    }
                                });
                            });
                            ui.add_space(SPACE_1);

                            for (idx, q) in items.iter().enumerate() {
                                let row_w = ui.available_width();
                                let (row_rect, row_resp) =
                                    ui.allocate_exact_size(Vec2::new(row_w, 30.0), Sense::click());
                                let hov_t = ctx.animate_bool(
                                    ui.make_persistent_id(("rec_q", idx, q)),
                                    row_resp.hovered(),
                                );
                                if hov_t > 0.01 {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(RADIUS_CONTROL),
                                        with_alpha(BG_HOVER, hov_t),
                                    );
                                }
                                paint_icon_search(
                                    ui.painter(),
                                    Pos2::new(row_rect.left() + 12.0, row_rect.center().y),
                                    TEXT_MUTED,
                                );
                                let del_rect = Rect::from_min_size(
                                    Pos2::new(row_rect.right() - 26.0, row_rect.top() + 3.0),
                                    Vec2::splat(24.0),
                                );
                                let del_resp = ui
                                    .interact(
                                        del_rect,
                                        ui.make_persistent_id(("rec_del", idx, q)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                let del_hov = del_resp.hovered();
                                paint_icon_close(
                                    ui.painter(),
                                    del_rect.center(),
                                    3.6,
                                    if del_hov { TEXT_PRIMARY } else { TEXT_MUTED },
                                );
                                let max_tw = (del_rect.left() - (row_rect.left() + 28.0) - 4.0)
                                    .max(20.0);
                                let galley = ui.painter().layout_no_wrap(
                                    q.clone(),
                                    font(FONT_BODY),
                                    TEXT_PRIMARY,
                                );
                                ui.painter()
                                    .with_clip_rect(Rect::from_min_size(
                                        Pos2::new(row_rect.left() + 28.0, row_rect.top()),
                                        Vec2::new(max_tw, row_rect.height()),
                                    ))
                                    .galley(
                                        Pos2::new(
                                            row_rect.left() + 28.0,
                                            row_rect.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        TEXT_PRIMARY,
                                    );

                                if del_resp.clicked() {
                                    remove_recent = Some(q.clone());
                                } else if row_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    clicked_recent = Some(q.clone());
                                }
                            }
                        });
                });

            let drop_rect = area_resp.response.rect;
            let esc_or_outside = ctx.input(|i| {
                if i.key_pressed(egui::Key::Escape) {
                    return true;
                }
                if i.pointer.any_pressed()
                    && let Some(pos) = i.pointer.interact_pos()
                {
                    return !srect.contains(pos) && !drop_rect.contains(pos);
                }
                false
            });
            if esc_or_outside {
                self.search_dropdown_open = false;
            }
        }

        if clear_all_recents {
            self.clear_recent_searches();
            self.search_dropdown_open = false;
        }
        if let Some(q) = remove_recent {
            self.remove_recent_search(&q);
        }
        if let Some(q) = clicked_recent {
            self.search_input = q;
            self.submit_search_or_play(ctx);
        }
        if clear_search {
            self.search_input.clear();
            if matches!(self.feed_mode, FeedMode::Search(_)) {
                self.load_home_feed(FeedMode::Popular, ctx);
            }
        }
        if submit_search {
            self.submit_search_or_play(ctx);
        }
    }

    fn render_account_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let nick = self
            .user_status
            .as_ref()
            .filter(|u| u.logged_in)
            .map(|u| u.nickname.clone().unwrap_or_else(|| "로그인됨".into()));
        if let Some(n) = nick {
            if pill_button_sized(
                ui,
                ui.make_persistent_id("chzzk_logout_btn"),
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
            paint_account_chip(ui, &n, ACCENT);
        } else if pill_button_sized(
            ui,
            ui.make_persistent_id("chzzk_login_btn"),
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
    }
}

fn paint_account_chip(ui: &mut egui::Ui, nick: &str, dot_color: Color32) {
    let nick_sz = measure_text(ui, nick, bold_font(FONT_BODY));
    let chip_w = (nick_sz.x + 30.0).min(150.0);
    let (chip_rect, _) = ui.allocate_exact_size(Vec2::new(chip_w, 30.0), Sense::hover());
    ui.painter()
        .rect_filled(chip_rect, CornerRadius::same(15), BG_SURFACE);
    ui.painter().circle_filled(
        Pos2::new(chip_rect.left() + 12.0, chip_rect.center().y),
        3.5,
        dot_color,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(nick.to_owned(), bold_font(FONT_BODY), TEXT_PRIMARY);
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
}
