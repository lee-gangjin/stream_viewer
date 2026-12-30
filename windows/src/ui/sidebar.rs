use std::collections::HashSet;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::platforms::chzzk::models::{CategorySummary, ChannelDetail, LiveSummary};

use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CONTROL, SIDEBAR_MINI_WIDTH, SIDEBAR_WIDTH, SPACE_1, SPACE_2, SPACE_3,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, accent_soft, bold_font, border_hairline, font,
    format_viewers, lerp_color, with_alpha,
};
use super::widgets::{
    CardAction, PillStyle, error_banner, icon_button, measure_badge_width, paint_badge,
    paint_circular_avatar, paint_icon_chevron, paint_icon_refresh, pill_button_sized,
};
use super::{FeedMode, MainView, StreamViewerApp};

const INITIAL_FOLLOW_ROWS: usize = 5;

impl StreamViewerApp {
    pub fn render_sidebar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.show_sidebar {
            self.render_sidebar_expanded(ui, ctx);
        } else {
            self.render_sidebar_mini_rail(ui, ctx);
        }
    }

    fn render_sidebar_mini_rail(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut clicked_play: Option<String> = None;
        let mut clicked_channel: Option<String> = None;

        let panel_resp = egui::Panel::left("live_sidebar_mini")
            .exact_size(SIDEBAR_MINI_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(8, 12)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_2;

                    // All lives icon button
                    let is_pop = self.view == MainView::Home && self.feed_mode == FeedMode::Popular;
                    if mini_nav_icon_btn(ui, "mini_nav_all", "전체 방송", is_pop, |p, c, col| {
                        let s = Stroke::new(1.6, col);
                        p.rect_stroke(
                            Rect::from_center_size(c, Vec2::new(14.0, 11.0)),
                            CornerRadius::same(2),
                            s,
                            StrokeKind::Inside,
                        );
                        p.line_segment(
                            [Pos2::new(c.x - 3.5, c.y + 7.5), Pos2::new(c.x + 3.5, c.y + 7.5)],
                            s,
                        );
                    }) {
                        self.view = MainView::Home;
                        self.load_home_feed(FeedMode::Popular, ctx);
                    }

                    // Following icon button
                    let is_fol =
                        self.view == MainView::Home && self.feed_mode == FeedMode::Following;
                    if mini_nav_icon_btn(ui, "mini_nav_fol", "팔로잉", is_fol, |p, c, col| {
                        let s = Stroke::new(1.6, col);
                        p.circle_stroke(Pos2::new(c.x, c.y - 3.0), 3.4, s);
                        let pts: Vec<Pos2> = (-4..=4)
                            .map(|i| {
                                let t = i as f32 / 4.0;
                                Pos2::new(c.x + t * 6.5, c.y + 6.5 - (1.0 - t * t) * 3.8)
                            })
                            .collect();
                        p.add(egui::Shape::line(pts, s));
                    }) {
                        if self.is_logged_in() {
                            self.view = MainView::Home;
                            self.load_home_feed(FeedMode::Following, ctx);
                        } else {
                            self.start_login(ctx);
                        }
                    }

                    // Hairline divider
                    let (div, _) = ui.allocate_exact_size(Vec2::new(32.0, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [div.left_center(), div.right_center()],
                        Stroke::new(1.0, border_hairline()),
                    );

                    // Vertical avatar stack: live followed channels + dimmed offline followed channels (or popular lives when logged out)
                    let active_cid = self.current_live_channel_id().map(str::to_owned);
                    let logged_in = self.is_logged_in();
                    let live_source: &[LiveSummary] = if logged_in {
                        &self.following_lives
                    } else {
                        &self.sidebar_lives
                    };
                    let mut live_ids: HashSet<String> = HashSet::new();
                    for l in live_source {
                        if let Some(cid) = l.channel.as_ref().and_then(|c| c.channel_id.as_ref()) {
                            live_ids.insert(cid.clone());
                        }
                    }
                    let offline_source: Vec<ChannelDetail> = if logged_in {
                        self.following_channels
                            .iter()
                            .filter(|c| {
                                let cid = c.channel_id.as_deref().unwrap_or("");
                                !cid.is_empty() && !live_ids.contains(cid)
                            })
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };

                    egui::ScrollArea::vertical()
                        .id_salt("mini_rail_scroll")
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = SPACE_2;
                                for live in live_source.iter().take(if logged_in { 64 } else { 12 }) {
                                    let Some(ch) = live.channel.as_ref() else {
                                        continue;
                                    };
                                    let Some(ch_id) = ch.channel_id.as_ref() else {
                                        continue;
                                    };
                                    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
                                    let viewers = live.concurrent_user_count.unwrap_or(0);
                                    let is_active = active_cid.as_deref() == Some(ch_id.as_str());

                                    let (av_rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                                    let ring = if is_active {
                                        Some(Stroke::new(2.0, ACCENT))
                                    } else if resp.hovered() {
                                        Some(Stroke::new(1.5, with_alpha(ACCENT, 0.75)))
                                    } else {
                                        Some(Stroke::new(1.5, LIVE_RED))
                                    };
                                    paint_circular_avatar(
                                        ui,
                                        av_rect,
                                        ch.channel_image_url.as_deref(),
                                        ch_name,
                                        &mut self.thumbs,
                                        ctx,
                                        ring,
                                    );
                                    let tip = format!(
                                        "{ch_name} · {}\n우클릭: 채널(VOD) 열기",
                                        format_viewers(viewers)
                                    );
                                    let resp = resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(tip);
                                    if resp.secondary_clicked() {
                                        clicked_channel = Some(ch_id.clone());
                                    } else if resp.clicked() {
                                        clicked_play = Some(ch_id.clone());
                                    }
                                }

                                for ch in &offline_source {
                                    let Some(ch_id) = ch.channel_id.as_ref() else {
                                        continue;
                                    };
                                    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
                                    let (av_rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                                    paint_circular_avatar(
                                        ui,
                                        av_rect,
                                        ch.channel_image_url.as_deref(),
                                        ch_name,
                                        &mut self.thumbs,
                                        ctx,
                                        resp.hovered()
                                            .then(|| Stroke::new(1.5, with_alpha(ACCENT, 0.6))),
                                    );
                                    ui.painter().circle_filled(
                                        av_rect.center(),
                                        18.0,
                                        with_alpha(BG_PANEL, if resp.hovered() { 0.35 } else { 0.60 }),
                                    );
                                    if resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(format!("{ch_name} (오프라인 · 채널/VOD)"))
                                        .clicked()
                                    {
                                        clicked_channel = Some(ch_id.clone());
                                    }
                                }
                            });
                        });
                });
            });

        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.right(), rect.top()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );

        if let Some(ch_id) = clicked_channel {
            self.open_channel_page(ch_id, ctx);
        }
        if let Some(ch_id) = clicked_play {
            self.play_channel(ch_id, ctx);
        }
    }

    fn render_sidebar_expanded(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut clicked_play: Option<String> = None;
        let mut clicked_channel: Option<String> = None;
        let mut clicked_category: Option<CategorySummary> = None;
        let mut trigger_refresh = false;
        let mut trigger_login = false;
        let mut go_popular = false;
        let mut go_following = false;

        let panel_resp = egui::Panel::left("live_sidebar_expanded")
            .exact_size(SIDEBAR_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(10, 12)),
            )
            .show(ui, |ui| {
                // Primary nav rows
                let is_pop = self.view == MainView::Home && self.feed_mode == FeedMode::Popular;
                if sidebar_nav_row(ui, "sb_nav_all", "전체 방송", is_pop) {
                    go_popular = true;
                }
                let is_fol = self.view == MainView::Home && self.feed_mode == FeedMode::Following;
                if sidebar_nav_row(ui, "sb_nav_fol", "팔로잉", is_fol) {
                    if self.is_logged_in() {
                        go_following = true;
                    } else {
                        trigger_login = true;
                    }
                }

                ui.add_space(SPACE_2);
                paint_divider(ui);
                ui.add_space(SPACE_2);

                if let Some(err) = self.sidebar_error.clone() {
                    let (retry, dismiss) =
                        error_banner(ui, "sidebar_err", &err, Some("재시도"), true);
                    if dismiss {
                        self.sidebar_error = None;
                    }
                    if retry {
                        trigger_refresh = true;
                    }
                    ui.add_space(SPACE_2);
                }

                let logged_in = self.is_logged_in();
                let active_cid = self.current_live_channel_id().map(str::to_owned);

                egui::ScrollArea::vertical()
                    .id_salt("sidebar_expanded_scroll")
                    .show(ui, |ui| {
                        // ---------------------------------------------------------
                        // Section 1: 팔로잉 채널 (live + offline with 더보기)
                        // ---------------------------------------------------------
                        let (toggled_fol, want_ref) = section_header(
                            ui,
                            "sec_following",
                            "팔로잉 채널",
                            self.sidebar_following_expanded,
                            true,
                            !self.sidebar_loading,
                        );
                        if toggled_fol {
                            self.sidebar_following_expanded = !self.sidebar_following_expanded;
                        }
                        if want_ref {
                            trigger_refresh = true;
                        }

                        if self.sidebar_following_expanded {
                            if !logged_in {
                                egui::Frame::new()
                                    .fill(BG_SURFACE)
                                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            egui::RichText::new("로그인하면 팔로잉 채널의\n방송 상태를 바로 볼 수 있어요.")
                                                .font(font(FONT_META))
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(SPACE_2);
                                        if pill_button_sized(
                                            ui,
                                            ui.make_persistent_id("sb_login_cta"),
                                            if self.login_in_progress {
                                                "로그인 중..."
                                            } else {
                                                "네이버 로그인"
                                            },
                                            false,
                                            !self.login_in_progress,
                                            PillStyle::Accent,
                                            28.0,
                                            12.0,
                                            FONT_META,
                                        )
                                        .clicked()
                                        {
                                            trigger_login = true;
                                        }
                                    });
                            } else {
                                let mut live_ids: HashSet<String> = HashSet::new();
                                for l in &self.following_lives {
                                    if let Some(cid) =
                                        l.channel.as_ref().and_then(|c| c.channel_id.as_ref())
                                    {
                                        live_ids.insert(cid.clone());
                                    }
                                }
                                let offline_list: Vec<ChannelDetail> = self
                                    .following_channels
                                    .iter()
                                    .filter(|c| {
                                        let cid = c.channel_id.as_deref().unwrap_or("");
                                        !cid.is_empty() && !live_ids.contains(cid)
                                    })
                                    .cloned()
                                    .collect();

                                let total_rows = self.following_lives.len() + offline_list.len();
                                if self.sidebar_loading && total_rows == 0 {
                                    render_sidebar_skeleton(ui, 4);
                                } else if total_rows == 0 {
                                    ui.add_space(SPACE_1);
                                    ui.label(
                                        egui::RichText::new("팔로잉 중인 채널이 없습니다.")
                                            .font(font(FONT_META))
                                            .color(TEXT_MUTED),
                                    );
                                } else {
                                    let limit = if self.sidebar_show_more_follows {
                                        total_rows
                                    } else {
                                        INITIAL_FOLLOW_ROWS
                                    };
                                    let mut shown = 0usize;

                                    for live in &self.following_lives {
                                        if shown >= limit {
                                            break;
                                        }
                                        if let Some(act) = render_live_row(
                                            ui,
                                            "sb_fol_live",
                                            live,
                                            active_cid.as_deref(),
                                            &mut self.thumbs,
                                            ctx,
                                        ) {
                                            match act {
                                                CardAction::Play(cid) => clicked_play = Some(cid),
                                                CardAction::OpenChannel(cid) => {
                                                    clicked_channel = Some(cid);
                                                }
                                            }
                                        }
                                        shown += 1;
                                    }

                                    for ch in &offline_list {
                                        if shown >= limit {
                                            break;
                                        }
                                        if let Some(cid) =
                                            render_offline_row(ui, ch, &mut self.thumbs, ctx)
                                        {
                                            clicked_channel = Some(cid);
                                        }
                                        shown += 1;
                                    }

                                    if total_rows > INITIAL_FOLLOW_ROWS {
                                        ui.add_space(SPACE_1);
                                        let more_lbl = if self.sidebar_show_more_follows {
                                            "접기".to_owned()
                                        } else {
                                            format!("더보기 ({})", total_rows - INITIAL_FOLLOW_ROWS)
                                        };
                                        if sidebar_more_btn(ui, "sb_fol_more", &more_lbl) {
                                            self.sidebar_show_more_follows =
                                                !self.sidebar_show_more_follows;
                                        }
                                    }
                                }
                            }
                        }

                        ui.add_space(SPACE_3);
                        paint_divider(ui);
                        ui.add_space(SPACE_2);

                        // ---------------------------------------------------------
                        // Section 2: 인기 카테고리
                        // ---------------------------------------------------------
                        let (toggled_cat, _) = section_header(
                            ui,
                            "sec_cats",
                            "인기 카테고리",
                            self.sidebar_cats_expanded,
                            false,
                            false,
                        );
                        if toggled_cat {
                            self.sidebar_cats_expanded = !self.sidebar_cats_expanded;
                        }
                        if self.sidebar_cats_expanded {
                            if self.categories.is_empty() {
                                ui.label(
                                    egui::RichText::new("불러오는 중...")
                                        .font(font(FONT_META))
                                        .color(TEXT_MUTED),
                                );
                            } else {
                                for cat in self.categories.iter().take(10) {
                                    let selected = matches!(
                                        &self.feed_mode,
                                        FeedMode::Category(c) if c.category_id == cat.category_id
                                    );
                                    if render_category_row(ui, cat, selected) {
                                        clicked_category = Some(cat.clone());
                                    }
                                }
                            }
                        }

                        // Compact recommended live list when logged out
                        if !logged_in && !self.sidebar_lives.is_empty() {
                            ui.add_space(SPACE_3);
                            paint_divider(ui);
                            ui.add_space(SPACE_2);
                            ui.label(
                                egui::RichText::new("추천 라이브")
                                    .font(bold_font(FONT_META))
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(SPACE_1);
                            for live in self.sidebar_lives.iter().take(10) {
                                if let Some(act) = render_live_row(
                                    ui,
                                    "sb_rec_live",
                                    live,
                                    active_cid.as_deref(),
                                    &mut self.thumbs,
                                    ctx,
                                ) {
                                    match act {
                                        CardAction::Play(cid) => clicked_play = Some(cid),
                                        CardAction::OpenChannel(cid) => {
                                            clicked_channel = Some(cid);
                                        }
                                    }
                                }
                            }
                        } else if self.sidebar_loading && self.sidebar_lives.is_empty() && !logged_in {
                            ui.add_space(SPACE_3);
                            render_sidebar_skeleton(ui, 5);
                        }
                    });
            });

        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.right(), rect.top()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );

        if trigger_login {
            self.start_login(ctx);
        }
        if trigger_refresh {
            self.refresh_sidebar(ctx);
        }
        if go_popular {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Popular, ctx);
        }
        if go_following {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Following, ctx);
        }
        if let Some(cat) = clicked_category {
            self.view = MainView::Home;
            self.load_home_feed(FeedMode::Category(cat), ctx);
        }
        if let Some(ch_id) = clicked_channel {
            self.open_channel_page(ch_id, ctx);
        }
        if let Some(ch_id) = clicked_play {
            self.play_channel(ch_id, ctx);
        }
    }
}

fn mini_nav_icon_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    tooltip: &str,
    active: bool,
    draw: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(id_salt), resp.hovered());
    let bg = if active {
        lerp_color(accent_soft(), BG_HOVER, hov_t * 0.35)
    } else {
        with_alpha(BG_HOVER, hov_t)
    };
    if active || hov_t > 0.01 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }
    let fg = if active {
        ACCENT
    } else {
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hov_t)
    };
    draw(ui.painter(), rect.center(), fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
        .clicked()
}

fn sidebar_nav_row(ui: &mut egui::Ui, id_salt: &str, label: &str, active: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(id_salt), resp.hovered());
    let bg = if active {
        lerp_color(accent_soft(), BG_HOVER, hov_t * 0.35)
    } else {
        with_alpha(BG_HOVER, hov_t)
    };
    if active || hov_t > 0.01 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }
    let fg = if active {
        ACCENT
    } else {
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hov_t)
    };
    let font_id = if active {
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
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn paint_divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [r.left_center(), r.right_center()],
        Stroke::new(1.0, border_hairline()),
    );
}

fn section_header(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    expanded: bool,
    show_refresh: bool,
    refresh_enabled: bool,
) -> (bool, bool) {
    let mut toggled = false;
    let mut refresh = false;
    ui.horizontal(|ui| {
        let label_w = (ui.available_width() - if show_refresh { 30.0 } else { 0.0 }).max(80.0);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(label_w, 26.0), Sense::click());
        let hov = resp.hovered();
        let fg = if hov { TEXT_PRIMARY } else { TEXT_SECONDARY };
        let g = ui
            .painter()
            .layout_no_wrap(title.to_owned(), bold_font(FONT_META), fg);
        ui.painter()
            .galley(Pos2::new(r.left() + 4.0, r.center().y - g.size().y * 0.5), g, fg);
        paint_icon_chevron(
            ui.painter(),
            Pos2::new(r.right() - 10.0, r.center().y),
            expanded,
            if expanded { fg } else { TEXT_MUTED },
        );
        if resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            toggled = true;
        }

        if show_refresh {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    ui.make_persistent_id((id_salt, "ref")),
                    Vec2::splat(24.0),
                    refresh_enabled,
                    None,
                    paint_icon_refresh,
                )
                .on_hover_text("목록 새로고침")
                .clicked()
                {
                    refresh = true;
                }
            });
        }
    });
    ui.add_space(SPACE_1);
    (toggled, refresh)
}

fn sidebar_more_btn(ui: &mut egui::Ui, id_salt: &str, label: &str) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(id_salt), resp.hovered());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        lerp_color(BG_SURFACE, BG_HOVER, hov_t),
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(FONT_META), TEXT_SECONDARY);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hov_t),
    );
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn render_sidebar_skeleton(ui: &mut egui::Ui, count: usize) {
    for _ in 0..count {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
        ui.painter()
            .circle_filled(Pos2::new(r.left() + 21.0, r.center().y), 15.0, BG_SURFACE);
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(r.left() + 44.0, r.top() + 9.0),
                Vec2::new((w - 96.0).max(36.0), 11.0),
            ),
            CornerRadius::same(RADIUS_BADGE),
            BG_SURFACE,
        );
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(r.left() + 44.0, r.top() + 25.0),
                Vec2::new((w - 120.0).max(28.0), 10.0),
            ),
            CornerRadius::same(RADIUS_BADGE),
            BG_SURFACE,
        );
        ui.add_space(2.0);
    }
}

fn render_live_row(
    ui: &mut egui::Ui,
    prefix: &str,
    live: &LiveSummary,
    active_cid: Option<&str>,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    ctx: &egui::Context,
) -> Option<CardAction> {
    let ch = live.channel.as_ref()?;
    let ch_id = ch.channel_id.as_ref()?;
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let cat = live.live_category_value.as_deref().unwrap_or("");
    let title = live.live_title.as_deref().unwrap_or("");
    let viewers = live.concurrent_user_count.unwrap_or(0);
    let adult = live.adult == Some(true);
    let is_active = active_cid == Some(ch_id.as_str());

    let row_w = ui.available_width();
    let row_h = 46.0;
    let row_id = ui.make_persistent_id((prefix, ch_id));
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());

    // Split hit areas: profile avatar -> channel page (VODs), rest of row -> live stream
    let av_rect = Rect::from_min_size(
        Pos2::new(row_rect.left() + 6.0, row_rect.center().y - 15.0),
        Vec2::splat(30.0),
    );
    let body_rect = Rect::from_min_max(
        Pos2::new(av_rect.right() + 2.0, row_rect.top()),
        row_rect.max,
    );
    let av_resp = ui
        .interact(av_rect, row_id.with("av"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("채널 보기 (VOD)");
    let body_resp = ui
        .interact(body_rect, row_id.with("body"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hovered = av_resp.hovered() || body_resp.hovered();
    let hover_t = ctx.animate_bool(row_id, hovered);

    if is_active || hover_t > 0.01 {
        let bg = if is_active {
            lerp_color(accent_soft(), BG_HOVER, hover_t * 0.45)
        } else {
            with_alpha(BG_HOVER, hover_t)
        };
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }
    if is_active {
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(row_rect.left() + 2.0, row_rect.top() + 9.0),
                Vec2::new(3.0, row_h - 18.0),
            ),
            CornerRadius::same(2),
            ACCENT,
        );
    }

    let av_ring = if av_resp.hovered() || is_active {
        Some(Stroke::new(1.5, ACCENT))
    } else {
        None
    };
    paint_circular_avatar(
        ui,
        av_rect,
        ch.channel_image_url.as_deref(),
        ch_name,
        thumbs,
        ctx,
        av_ring,
    );

    let viewer_galley = ui
        .painter()
        .layout_no_wrap(format_viewers(viewers), font(FONT_META), TEXT_PRIMARY);
    let right_w = 6.0 + 4.0 + viewer_galley.size().x + 6.0;
    let dot_center = Pos2::new(row_rect.right() - right_w + 3.0, row_rect.top() + 15.0);
    ui.painter().circle_filled(dot_center, 3.0, LIVE_RED);
    ui.painter().galley(
        Pos2::new(dot_center.x + 5.0, dot_center.y - viewer_galley.size().y * 0.5),
        viewer_galley,
        TEXT_PRIMARY,
    );

    let text_x = av_rect.right() + SPACE_2;
    let adult_w = if adult {
        measure_badge_width(ui, "19", bold_font(FONT_META), 4.0) + 4.0
    } else {
        0.0
    };
    let name_max = (row_rect.right() - right_w - text_x - adult_w - 2.0).max(20.0);
    let mut name_job = LayoutJob::single_section(
        ch_name.to_owned(),
        TextFormat {
            font_id: bold_font(FONT_BODY),
            color: if is_active { ACCENT } else { TEXT_PRIMARY },
            ..Default::default()
        },
    );
    name_job.wrap = TextWrapping {
        max_width: name_max,
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let name_galley = ui.painter().layout_job(name_job);
    let name_pos = Pos2::new(text_x, row_rect.top() + 6.0);
    ui.painter().galley(name_pos, name_galley.clone(), TEXT_PRIMARY);

    if adult {
        paint_badge(
            ui.painter(),
            Pos2::new(name_pos.x + name_galley.size().x + 4.0, name_pos.y + 1.0),
            "19",
            bold_font(FONT_META),
            with_alpha(LIVE_RED, 0.2),
            LIVE_RED,
            4.0,
            15.0,
            RADIUS_BADGE,
        );
    }

    let sub = if !cat.is_empty() { cat } else { title };
    let mut sub_job = LayoutJob::single_section(
        sub.to_owned(),
        TextFormat {
            font_id: font(FONT_META),
            color: TEXT_SECONDARY,
            ..Default::default()
        },
    );
    sub_job.wrap = TextWrapping {
        max_width: (row_rect.right() - 6.0 - text_x).max(20.0),
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let sub_galley = ui.painter().layout_job(sub_job);
    ui.painter()
        .galley(Pos2::new(text_x, row_rect.top() + 24.0), sub_galley, TEXT_SECONDARY);

    ui.add_space(1.0);
    if av_resp.clicked() {
        Some(CardAction::OpenChannel(ch_id.clone()))
    } else if body_resp.clicked() {
        Some(CardAction::Play(ch_id.clone()))
    } else {
        None
    }
}

fn render_offline_row(
    ui: &mut egui::Ui,
    ch: &ChannelDetail,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    ctx: &egui::Context,
) -> Option<String> {
    let ch_id = ch.channel_id.as_ref()?;
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let row_w = ui.available_width();
    let row_h = 44.0;
    let row_id = ui.make_persistent_id(("sb_off", ch_id));
    let (row_rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hover_t = ctx.animate_bool(row_id, resp.hovered());

    if hover_t > 0.01 {
        ui.painter().rect_filled(
            row_rect,
            CornerRadius::same(RADIUS_CONTROL),
            with_alpha(BG_HOVER, hover_t),
        );
    }

    let av_rect = Rect::from_min_size(
        Pos2::new(row_rect.left() + 6.0, row_rect.center().y - 14.0),
        Vec2::splat(28.0),
    );
    paint_circular_avatar(
        ui,
        av_rect,
        ch.channel_image_url.as_deref(),
        ch_name,
        thumbs,
        ctx,
        None,
    );
    // Dimmed overlay to clearly differentiate offline followed channels (matches real CHZZK)
    ui.painter().circle_filled(
        av_rect.center(),
        14.0,
        with_alpha(BG_PANEL, 0.62 - hover_t * 0.22),
    );
    ui.painter().circle_stroke(
        av_rect.center(),
        14.0,
        Stroke::new(1.0, with_alpha(TEXT_MUTED, 0.35)),
    );

    let text_x = av_rect.right() + SPACE_2;
    let mut name_job = LayoutJob::single_section(
        ch_name.to_owned(),
        TextFormat {
            font_id: font(FONT_BODY),
            color: lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t),
            ..Default::default()
        },
    );
    name_job.wrap = TextWrapping {
        max_width: (row_rect.right() - 8.0 - text_x).max(20.0),
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let name_galley = ui.painter().layout_job(name_job);
    ui.painter()
        .galley(Pos2::new(text_x, row_rect.top() + 5.0), name_galley, TEXT_SECONDARY);
    ui.painter().text(
        Pos2::new(text_x, row_rect.top() + 23.0),
        egui::Align2::LEFT_TOP,
        "오프라인",
        font(FONT_META),
        TEXT_MUTED,
    );

    ui.add_space(1.0);
    resp.clicked().then(|| ch_id.clone())
}

fn render_category_row(ui: &mut egui::Ui, cat: &CategorySummary, selected: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(("sb_cat", &cat.category_id)), resp.hovered());
    if selected || hov_t > 0.01 {
        let bg = if selected {
            lerp_color(accent_soft(), BG_HOVER, hov_t * 0.35)
        } else {
            with_alpha(BG_HOVER, hov_t)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }

    let count_text = if let Some(u) = cat.concurrent_user_count {
        format_viewers(u)
    } else if let Some(l) = cat.open_live_count {
        format!("{l}방")
    } else {
        String::new()
    };
    let count_g = ui
        .painter()
        .layout_no_wrap(count_text, font(FONT_META), TEXT_MUTED);
    let right_w = if count_g.size().x > 0.0 {
        count_g.size().x + 12.0
    } else {
        6.0
    };
    if count_g.size().x > 0.0 {
        ui.painter().galley(
            Pos2::new(
                rect.right() - count_g.size().x - 6.0,
                rect.center().y - count_g.size().y * 0.5,
            ),
            count_g,
            TEXT_MUTED,
        );
    }

    let mut name_job = LayoutJob::single_section(
        cat.category_value.clone(),
        TextFormat {
            font_id: if selected {
                bold_font(FONT_META)
            } else {
                font(FONT_META)
            },
            color: if selected {
                ACCENT
            } else {
                lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hov_t)
            },
            ..Default::default()
        },
    );
    name_job.wrap = TextWrapping {
        max_width: (rect.width() - right_w - 8.0).max(20.0),
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let g = ui.painter().layout_job(name_job);
    ui.painter().galley(
        Pos2::new(rect.left() + 6.0, rect.center().y - g.size().y * 0.5),
        g,
        TEXT_PRIMARY,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
