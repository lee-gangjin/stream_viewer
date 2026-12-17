use eframe::egui::{self, Align, Layout, Margin, Vec2};

use crate::platforms::PlatformKind;

use super::theme::{
    BG_APP, FONT_BODY, FONT_PAGE_TITLE, FONT_SECTION_TITLE, SPACE_2, SPACE_3, SPACE_4, TEXT_MUTED,
    TEXT_PRIMARY, bold_font, font,
};
use super::widgets::{
    CardAction, PillStyle, error_banner, icon_button, paint_icon_refresh, pill_button,
    render_channel_chip, render_live_card, render_live_card_skeleton,
};
use super::{FeedMode, StreamViewerApp};

impl StreamViewerApp {
    pub fn render_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                // Header row
                ui.horizontal(|ui| {
                    let heading = match &self.feed_mode {
                        FeedMode::Popular => "인기 생방송".to_string(),
                        FeedMode::Following => "팔로우 중인 생방송".to_string(),
                        FeedMode::Category(cat) => format!("{} 생방송", cat.category_value),
                        FeedMode::Search(kw) => format!("'{kw}' 검색 결과"),
                    };
                    ui.label(
                        egui::RichText::new(heading)
                            .font(bold_font(FONT_PAGE_TITLE))
                            .color(TEXT_PRIMARY),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                    });
                });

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
                                "전체 인기",
                                self.feed_mode == FeedMode::Popular,
                                true,
                                PillStyle::Neutral,
                            )
                            .clicked()
                            {
                                next_mode = Some(FeedMode::Popular);
                            }

                            if self.is_logged_in_for(self.active_platform)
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
                                    FeedMode::Category(c)
                                        if c.platform == cat.platform && c.category_id == cat.category_id
                                );
                                if pill_button(
                                    ui,
                                    ui.make_persistent_id(("cat_chip", cat.platform, &cat.category_id)),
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
                    let (retry, dismiss) = error_banner(
                        ui,
                        "home_feed_error",
                        &err,
                        Some("다시 시도"),
                        true,
                    );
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
                                                action = Some(CardAction::OpenChannel(
                                                    ch.platform,
                                                    ch_id.clone(),
                                                ));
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

                        let current_target = self
                            .current_stream
                            .as_ref()
                            .map(|s| (s.platform, s.channel_id.as_str()));
                        let show_platform_badge = self.active_platform == PlatformKind::All;

                        for chunk in self.home_lives.chunks(cols) {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = spacing;
                                for live in chunk {
                                    if let Some(act) = render_live_card(
                                        ui,
                                        live,
                                        card_w,
                                        thumb_h,
                                        current_target,
                                        show_platform_badge,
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
                    Some(CardAction::Play(plat, target)) => self.play_channel(plat, target, ctx),
                    Some(CardAction::OpenChannel(plat, ch_id)) => {
                        self.open_channel_page(plat, ch_id, ctx)
                    }
                    None => {}
                }
            });
    }
}
