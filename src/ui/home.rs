use eframe::egui::{self, Align, Layout, Margin, Pos2, Rect, Sense, Vec2};

use super::theme::{
    BG_APP, FONT_BODY, FONT_PAGE_TITLE, FONT_SECTION_TITLE, SPACE_2, SPACE_3, SPACE_4, TEXT_MUTED,
    TEXT_PRIMARY, bold_font, font,
};
use super::widgets::{
    CardAction, PillStyle, error_banner, icon_button, paint_icon_refresh, pill_button,
    render_channel_chip, render_hero_bento_card, render_live_card, render_live_card_skeleton,
    segmented_control,
};
use super::{FeedMode, LiveSort, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                // Header row with title + sort toggle + refresh
                let mut sort_changed = false;
                ui.horizontal(|ui| {
                    let heading = match &self.feed_mode {
                        FeedMode::Popular => "인기 생방송".to_string(),
                        FeedMode::Following => "팔로잉 생방송".to_string(),
                        FeedMode::Category(cat) => format!("{} 생방송", cat.category_value),
                        FeedMode::Search(kw) => format!("'{kw}' 검색 결과"),
                    };
                    ui.label(
                        egui::RichText::new(heading)
                            .font(bold_font(FONT_PAGE_TITLE))
                            .color(TEXT_PRIMARY),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        if icon_button(
                            ui,
                            ui.make_persistent_id("home_refresh"),
                            Vec2::splat(32.0),
                            !self.home_loading,
                            None,
                            paint_icon_refresh,
                        )
                        .on_hover_text("피드 새로고침")
                        .clicked()
                        {
                            let mode = self.feed_mode.clone();
                            self.load_home_feed(mode, ctx);
                        }

                        if matches!(self.feed_mode, FeedMode::Popular | FeedMode::Category(_)) {
                            let active = match self.live_sort {
                                LiveSort::Popular => 0,
                                LiveSort::Latest => 1,
                            };
                            if let Some(next) = segmented_control(
                                ui,
                                "home_live_sort",
                                &["인기순", "최신순"],
                                active,
                                Some(144.0),
                            ) {
                                let next_sort = if next == 0 {
                                    LiveSort::Popular
                                } else {
                                    LiveSort::Latest
                                };
                                if next_sort != self.live_sort {
                                    self.live_sort = next_sort;
                                    sort_changed = true;
                                }
                            }
                        }
                    });
                });

                if sort_changed {
                    let mode = self.feed_mode.clone();
                    self.load_home_feed(mode, ctx);
                }

                ui.add_space(SPACE_3);

                // Category filter chips
                let mut next_mode: Option<FeedMode> = None;
                egui::ScrollArea::horizontal()
                    .id_salt("category_chips")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_2;
                            if pill_button(
                                ui,
                                ui.make_persistent_id("cat_popular"),
                                "전체",
                                self.feed_mode == FeedMode::Popular,
                                true,
                                PillStyle::Neutral,
                            )
                            .clicked()
                            {
                                next_mode = Some(FeedMode::Popular);
                            }

                            if self.is_logged_in()
                                && pill_button(
                                    ui,
                                    ui.make_persistent_id("cat_following"),
                                    "팔로우 중",
                                    self.feed_mode == FeedMode::Following,
                                    true,
                                    PillStyle::Neutral,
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
                                if pill_button(
                                    ui,
                                    ui.make_persistent_id(("cat_chip", &cat.category_id)),
                                    &cat.category_value,
                                    selected,
                                    true,
                                    PillStyle::Neutral,
                                )
                                .clicked()
                                {
                                    next_mode = Some(FeedMode::Category(cat.clone()));
                                }
                            }
                        });
                    });

                if let Some(mode) = next_mode {
                    self.load_home_feed(mode, ctx);
                }

                ui.add_space(SPACE_3);

                if let Some(err) = self.home_error.clone() {
                    let (retry, dismiss) =
                        error_banner(ui, "home_feed_error", &err, Some("다시 시도"), true);
                    if dismiss {
                        self.home_error = None;
                    }
                    if retry {
                        let mode = self.feed_mode.clone();
                        self.load_home_feed(mode, ctx);
                    }
                    ui.add_space(SPACE_3);
                }

                let mut action: Option<CardAction> = None;

                egui::ScrollArea::vertical()
                    .id_salt("home_grid")
                    .show(ui, |ui| {
                        let avail_w = ui.available_width().max(260.0);
                        let spacing = SPACE_4;
                        let min_card_w = 290.0;
                        let cols = ((avail_w + spacing) / (min_card_w + spacing))
                            .floor()
                            .clamp(1.0, 5.0) as usize;
                        let card_w =
                            ((avail_w - spacing * (cols - 1) as f32) / cols as f32).floor();
                        let thumb_h = (card_w * 9.0 / 16.0).round();

                        if self.home_loading {
                            for _ in 0..2 {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = spacing;
                                    for _ in 0..cols {
                                        render_live_card_skeleton(ui, card_w, thumb_h);
                                    }
                                });
                                ui.add_space(spacing);
                            }
                            return;
                        }

                        // Channel search results strip
                        if matches!(self.feed_mode, FeedMode::Search(_))
                            && !self.searched_channels.is_empty()
                        {
                            ui.label(
                                egui::RichText::new("채널")
                                    .font(bold_font(FONT_SECTION_TITLE))
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(SPACE_2);
                            egui::ScrollArea::horizontal()
                                .id_salt("search_channels_row")
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_3;
                                        for ch in &self.searched_channels {
                                            if let Some(ch_id) = ch.channel_id.as_ref()
                                                && render_channel_chip(
                                                    ui,
                                                    ch,
                                                    &mut self.thumbs,
                                                    ctx,
                                                )
                                            {
                                                action = Some(CardAction::OpenChannel(ch_id.clone()));
                                            }
                                        }
                                    });
                                });
                            ui.add_space(SPACE_4);
                            ui.label(
                                egui::RichText::new("생방송")
                                    .font(bold_font(FONT_SECTION_TITLE))
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(SPACE_2);
                        }

                        if self.home_lives.is_empty() {
                            if self.home_error.is_none() {
                                ui.add_space(SPACE_4);
                                ui.label(
                                    egui::RichText::new("표시할 생방송이 없습니다.")
                                        .font(font(FONT_BODY))
                                        .color(TEXT_MUTED),
                                );
                            }
                            return;
                        }

                        let current_ch_id = self.current_live_channel_id().map(str::to_owned);
                        let show_bento = self.feed_mode == FeedMode::Popular
                            && self.home_lives.len() >= 5
                            && avail_w >= 860.0;

                        let grid_slice = if show_bento {
                            let gap = SPACE_3;
                            let left_w = ((avail_w - gap) * 0.50).floor();
                            let right_w = avail_w - gap - left_w;
                            let small_w = ((right_w - gap) * 0.50).floor();
                            let small_h = (small_w * 9.0 / 16.0).round().max(138.0);
                            let bento_h = small_h * 2.0 + gap;

                            let (bento_rect, _) =
                                ui.allocate_exact_size(Vec2::new(avail_w, bento_h), Sense::hover());

                            let large_rect =
                                Rect::from_min_size(bento_rect.min, Vec2::new(left_w, bento_h));
                            if let Some(act) = render_hero_bento_card(
                                ui,
                                &self.home_lives[0],
                                large_rect,
                                true,
                                current_ch_id.as_deref(),
                                &mut self.thumbs,
                                ctx,
                            ) {
                                action = Some(act);
                            }

                            let rx = large_rect.right() + gap;
                            for i in 0..4 {
                                let col = (i % 2) as f32;
                                let row = (i / 2) as f32;
                                let r = Rect::from_min_size(
                                    Pos2::new(rx + col * (small_w + gap), bento_rect.top() + row * (small_h + gap)),
                                    Vec2::new(small_w, small_h),
                                );
                                if let Some(act) = render_hero_bento_card(
                                    ui,
                                    &self.home_lives[1 + i],
                                    r,
                                    false,
                                    current_ch_id.as_deref(),
                                    &mut self.thumbs,
                                    ctx,
                                ) {
                                    action = Some(act);
                                }
                            }

                            ui.add_space(SPACE_4);
                            if self.home_lives.len() > 5 {
                                ui.label(
                                    egui::RichText::new("라이브")
                                        .font(bold_font(FONT_SECTION_TITLE))
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(SPACE_3);
                            }
                            &self.home_lives[5..]
                        } else {
                            &self.home_lives[..]
                        };

                        for chunk in grid_slice.chunks(cols) {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = spacing;
                                for live in chunk {
                                    if let Some(act) = render_live_card(
                                        ui,
                                        live,
                                        card_w,
                                        thumb_h,
                                        current_ch_id.as_deref(),
                                        &mut self.thumbs,
                                        ctx,
                                    ) {
                                        action = Some(act);
                                    }
                                }
                            });
                            ui.add_space(spacing);
                        }
                    });

                match action {
                    Some(CardAction::Play(ch_id)) => self.play_channel(ch_id, ctx),
                    Some(CardAction::OpenChannel(ch_id)) => self.open_channel_page(ch_id, ctx),
                    None => {}
                }
            });
    }
}
