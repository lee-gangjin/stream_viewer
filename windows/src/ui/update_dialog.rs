use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, Order, Pos2, Rect, Sense, Stroke,
    Vec2,
};

use crate::updater::{
    AvailableUpdate, CURRENT_VERSION, current_build_number, format_bytes,
};

use super::StreamViewerApp;
use super::theme::{
    ACCENT, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, FONT_SECTION_TITLE, RADIUS_CARD,
    RADIUS_CARD_LG, SPACE_2, SPACE_3, SPACE_4, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    bold_font, border_hairline, font, with_alpha,
};
use super::widgets::{PillStyle, error_banner, icon_button, paint_icon_close, pill_button_sized};

#[derive(Clone)]
pub(crate) enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(AvailableUpdate),
    Installing {
        status: String,
        downloaded: u64,
        total: u64,
    },
    Error(String),
}

impl StreamViewerApp {
    pub(crate) fn render_update_dialog(&mut self, ctx: &egui::Context) {
        if !self.update_dialog_open {
            return;
        }

        let mut close_dialog = false;
        let mut start_install: Option<AvailableUpdate> = None;
        let mut retry_check = false;

        // Translucent backdrop
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("update_dialog_backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, CornerRadius::ZERO, with_alpha(Color32::BLACK, 0.62));
                if resp.clicked() && !matches!(self.update_state, UpdateUiState::Installing { .. }) {
                    close_dialog = true;
                }
            });

        let state_snapshot = self.update_state.clone();
        egui::Area::new(egui::Id::unique("update_dialog_card"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0, border_hairline()))
                    .corner_radius(CornerRadius::same(RADIUS_CARD_LG))
                    .inner_margin(Margin::same(20))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("소프트웨어 업데이트")
                                    .font(bold_font(FONT_SECTION_TITLE))
                                    .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let can_close =
                                    !matches!(state_snapshot, UpdateUiState::Installing { .. });
                                if can_close
                                    && icon_button(
                                        ui,
                                        ui.make_persistent_id("upd_close_x"),
                                        Vec2::splat(26.0),
                                        true,
                                        None,
                                        |p, c, col| paint_icon_close(p, c, 4.0, col),
                                    )
                                    .clicked()
                                {
                                    close_dialog = true;
                                }
                            });
                        });

                        ui.add_space(SPACE_2);
                        ui.label(
                            egui::RichText::new(format!(
                                "현재 버전: v{} (b{})",
                                CURRENT_VERSION,
                                current_build_number()
                            ))
                            .font(font(FONT_META))
                            .color(TEXT_MUTED),
                        );
                        ui.add_space(SPACE_3);

                        match &state_snapshot {
                            UpdateUiState::Idle | UpdateUiState::Checking => {
                                ui.label(
                                    egui::RichText::new("새 버전을 확인하는 중...")
                                        .font(font(FONT_BODY))
                                        .color(TEXT_SECONDARY),
                                );
                            }
                            UpdateUiState::UpToDate => {
                                ui.label(
                                    egui::RichText::new("현재 최신 버전을 사용 중입니다.")
                                        .font(bold_font(FONT_BODY))
                                        .color(ACCENT),
                                );
                                ui.add_space(SPACE_4);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pill_button_sized(
                                        ui,
                                        ui.make_persistent_id("upd_ok_btn"),
                                        "확인",
                                        true,
                                        true,
                                        PillStyle::Accent,
                                        32.0,
                                        16.0,
                                        FONT_BODY,
                                    )
                                    .clicked()
                                    {
                                        close_dialog = true;
                                    }
                                });
                            }
                            UpdateUiState::Available(upd) => {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "새 버전 v{} (b{}) · {}",
                                        upd.version,
                                        upd.build_number,
                                        format_bytes(upd.package.size)
                                    ))
                                    .font(bold_font(FONT_BODY))
                                    .color(ACCENT),
                                );
                                ui.add_space(SPACE_2);

                                egui::Frame::new()
                                    .fill(BG_PANEL)
                                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .id_salt("update_notes_scroll")
                                            .max_height(180.0)
                                            .show(ui, |ui| {
                                                let body = if upd.notes.trim().is_empty() {
                                                    "변경 사항 안내가 없습니다."
                                                } else {
                                                    upd.notes.trim()
                                                };
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(body)
                                                            .font(font(FONT_META))
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });

                                ui.add_space(SPACE_4);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                    if pill_button_sized(
                                        ui,
                                        ui.make_persistent_id("upd_install_btn"),
                                        "업데이트 설치",
                                        true,
                                        true,
                                        PillStyle::Accent,
                                        32.0,
                                        16.0,
                                        FONT_BODY,
                                    )
                                    .clicked()
                                    {
                                        start_install = Some(upd.clone());
                                    }
                                    if pill_button_sized(
                                        ui,
                                        ui.make_persistent_id("upd_later_btn"),
                                        "나중에",
                                        false,
                                        true,
                                        PillStyle::Neutral,
                                        32.0,
                                        14.0,
                                        FONT_BODY,
                                    )
                                    .clicked()
                                    {
                                        close_dialog = true;
                                    }
                                    if !upd.html_url.is_empty()
                                        && pill_button_sized(
                                            ui,
                                            ui.make_persistent_id("upd_open_page"),
                                            "릴리스 보기",
                                            false,
                                            true,
                                            PillStyle::Neutral,
                                            32.0,
                                            12.0,
                                            FONT_META,
                                        )
                                        .clicked()
                                    {
                                        ctx.open_url(egui::OpenUrl::new_tab(upd.html_url.clone()));
                                    }
                                });
                            }
                            UpdateUiState::Installing {
                                status,
                                downloaded,
                                total,
                                ..
                            } => {
                                ui.label(
                                    egui::RichText::new(status)
                                        .font(font(FONT_BODY))
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(SPACE_2);
                                let frac = if *total > 0 {
                                    (*downloaded as f32 / *total as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 8.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    bar_rect,
                                    CornerRadius::same(4),
                                    BG_PANEL,
                                );
                                if frac > 0.005 {
                                    let fill = Rect::from_min_max(
                                        bar_rect.min,
                                        Pos2::new(
                                            bar_rect.left() + bar_rect.width() * frac,
                                            bar_rect.bottom(),
                                        ),
                                    );
                                    ui.painter().rect_filled(
                                        fill,
                                        CornerRadius::same(4),
                                        ACCENT,
                                    );
                                }
                                ui.add_space(SPACE_2);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} / {} ({:.0}%)",
                                        format_bytes(*downloaded),
                                        format_bytes(*total),
                                        frac * 100.0
                                    ))
                                    .font(font(FONT_META))
                                    .color(TEXT_MUTED),
                                );
                            }
                            UpdateUiState::Error(msg) => {
                                let (retry, _) = error_banner(
                                    ui,
                                    "upd_err_banner",
                                    msg,
                                    Some("다시 확인"),
                                    false,
                                );
                                if retry {
                                    retry_check = true;
                                }
                                ui.add_space(SPACE_3);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pill_button_sized(
                                        ui,
                                        ui.make_persistent_id("upd_err_close"),
                                        "닫기",
                                        false,
                                        true,
                                        PillStyle::Neutral,
                                        30.0,
                                        14.0,
                                        FONT_BODY,
                                    )
                                    .clicked()
                                    {
                                        close_dialog = true;
                                    }
                                });
                            }
                        }
                    });
            });

        if close_dialog {
            self.update_dialog_open = false;
        }
        if retry_check {
            self.start_update_check(true, ctx);
        }
        if let Some(upd) = start_install {
            self.start_update_install(upd, ctx);
        }
    }
}
