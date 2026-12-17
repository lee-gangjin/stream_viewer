use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RectAlign, Sense,
    Stroke, StrokeKind, Vec2,
};

use crate::platforms::chzzk::chat::{
    ChatConnectionState, ChatMessage, ChatMessageKind, ChatSegment,
};
use crate::platforms::chzzk::models::EmojiItem;

use super::StreamViewerApp;
use super::theme::{
    ACCENT, BG_APP, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, accent_soft, bold_font, border_hairline, font, format_viewers, lerp_color,
};
use super::widgets::{
    PillStyle, error_banner, icon_button, paint_badge, paint_icon_close, pill_button_sized,
};

impl StreamViewerApp {
    pub fn render_chat_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut close_chat = false;
        let mut trigger_login = false;
        let mut send_msg: Option<String> = None;

        let panel_resp = egui::Panel::right("chat_panel")
            .default_size(324.0)
            .min_size(300.0)
            .max_size(360.0)
            .frame(egui::Frame::new().fill(BG_PANEL))
            .show(ui, |ui| {
                // Header
                let (hdr_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
                let hdr_inner = hdr_rect.shrink2(Vec2::new(SPACE_3, SPACE_2));
                ui.scope_builder(egui::UiBuilder::new().max_rect(hdr_inner), |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.label(
                            egui::RichText::new("실시간 채팅")
                                .font(bold_font(15.0))
                                .color(TEXT_PRIMARY),
                        );

                        if let Some(session) = &self.chat_session {
                            let (dot_col, status_txt, tooltip) = match &session.state {
                                ChatConnectionState::Connected => {
                                    (ACCENT, "연결됨", "실시간 채팅 서버에 연결되었습니다.")
                                }
                                ChatConnectionState::Connecting => {
                                    (Color32::from_rgb(250, 204, 128), "연결 중", "채팅 서버에 연결하는 중입니다...")
                                }
                                ChatConnectionState::Reconnecting(msg) => (
                                    Color32::from_rgb(250, 204, 128),
                                    "재연결",
                                    msg.as_str(),
                                ),
                                ChatConnectionState::Error(msg) => {
                                    (LIVE_RED, "오류", msg.as_str())
                                }
                            };
                            let (dot_r, dot_resp) =
                                ui.allocate_exact_size(Vec2::new(62.0, 22.0), Sense::hover());
                            ui.painter().circle_filled(
                                Pos2::new(dot_r.left() + 6.0, dot_r.center().y),
                                3.5,
                                dot_col,
                            );
                            ui.painter().text(
                                Pos2::new(dot_r.left() + 14.0, dot_r.center().y),
                                egui::Align2::LEFT_CENTER,
                                status_txt,
                                font(FONT_META),
                                TEXT_SECONDARY,
                            );
                            dot_resp.on_hover_text(tooltip);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                ui.make_persistent_id("chat_close_btn"),
                                Vec2::splat(28.0),
                                true,
                                None,
                                |p, c, col| paint_icon_close(p, c, 4.2, col),
                            )
                            .on_hover_text("채팅 패널 닫기 (C)")
                            .clicked()
                            {
                                close_chat = true;
                            }
                        });
                    });
                });
                ui.painter().line_segment(
                    [
                        Pos2::new(hdr_rect.left(), hdr_rect.bottom()),
                        Pos2::new(hdr_rect.right(), hdr_rect.bottom()),
                    ],
                    Stroke::new(1.0, border_hairline()),
                );

                // No active stream / chat channel
                let Some(session) = self.chat_session.as_mut() else {
                    ui.add_space(SPACE_3);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new("재생 중인 방송의 채팅 채널이 없습니다.")
                                .font(font(FONT_BODY))
                                .color(TEXT_MUTED),
                        );
                    });
                    return;
                };

                // Pinned notice banner
                if let Some(notice) = session.pinned_notice.clone()
                    && !session.notice_dismissed
                {
                    egui::Frame::new()
                        .fill(BG_SURFACE)
                        .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let rect = ui.max_rect();
                            ui.painter().rect_filled(
                                Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                                CornerRadius::ZERO,
                                ACCENT,
                            );
                            ui.horizontal(|ui| {
                                let (b_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(38.0, 18.0), Sense::hover());
                                paint_badge(
                                    ui.painter(),
                                    b_rect.min,
                                    "공지",
                                    bold_font(FONT_META),
                                    accent_soft(),
                                    ACCENT,
                                    6.0,
                                    18.0,
                                    RADIUS_BADGE,
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&notice)
                                            .font(font(FONT_META))
                                            .color(TEXT_PRIMARY),
                                    )
                                    .wrap(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                    if icon_button(
                                        ui,
                                        ui.make_persistent_id("chat_notice_dismiss"),
                                        Vec2::splat(22.0),
                                        true,
                                        None,
                                        |p, c, col| paint_icon_close(p, c, 3.4, col),
                                    )
                                    .clicked()
                                    {
                                        session.notice_dismissed = true;
                                    }
                                });
                            });
                        });
                    ui.painter().line_segment(
                        [
                            Pos2::new(ui.max_rect().left(), ui.cursor().top()),
                            Pos2::new(ui.max_rect().right(), ui.cursor().top()),
                        ],
                        Stroke::new(1.0, border_hairline()),
                    );
                }

                // Bottom composer height reservation
                let has_send_err = session.send_error.is_some();
                let composer_h = if has_send_err { 104.0 } else { 58.0 };
                let feed_h = (ui.available_height() - composer_h).max(80.0);

                // Scrollable chat message feed
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), feed_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("chat_messages_scroll")
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add_space(SPACE_2);
                                if session.messages.is_empty() {
                                    let msg = match &session.state {
                                        ChatConnectionState::Error(e) => e.as_str(),
                                        ChatConnectionState::Connecting => {
                                            "채팅 내역을 불러오는 중..."
                                        }
                                        _ => "표시할 채팅 메시지가 아직 없습니다.",
                                    };
                                    ui.add_space(SPACE_3);
                                    ui.horizontal(|ui| {
                                        ui.add_space(SPACE_3);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(msg)
                                                    .font(font(FONT_META))
                                                    .color(TEXT_MUTED),
                                            )
                                            .wrap(),
                                        );
                                    });
                                } else {
                                    for msg in &session.messages {
                                        render_chat_row(
                                            ui,
                                            msg,
                                            &mut self.thumbs,
                                            &self.client,
                                            ctx,
                                        );
                                    }
                                }
                                ui.add_space(SPACE_2);
                            });
                    },
                );

                // Send error banner if present
                if let Some(err) = session.send_error.clone() {
                    ui.scope(|ui| {
                        ui.add_space(SPACE_1);
                        let (_, dismiss) =
                            error_banner(ui, "chat_send_err", &err, None, true);
                        if dismiss {
                            session.send_error = None;
                        }
                    });
                }

                // Composer
                let comp_rect = Rect::from_min_size(
                    Pos2::new(ui.max_rect().left(), ui.cursor().top()),
                    Vec2::new(ui.max_rect().width(), 56.0),
                );
                ui.painter().line_segment(
                    [comp_rect.left_top(), comp_rect.right_top()],
                    Stroke::new(1.0, border_hairline()),
                );

                let comp_inner = comp_rect.shrink2(Vec2::new(SPACE_2, 10.0));
                let logged_in = self
                    .user_status
                    .as_ref()
                    .is_some_and(|u| u.logged_in);

                let emojis_snapshot: Vec<EmojiItem> = session.emoji_packs.clone();

                ui.scope_builder(egui::UiBuilder::new().max_rect(comp_inner), |ui| {
                    if !logged_in {
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                egui::RichText::new("로그인 후 채팅 참여 가능")
                                    .font(font(FONT_META))
                                    .color(TEXT_MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pill_button_sized(
                                    ui,
                                    ui.make_persistent_id("chat_login_btn"),
                                    "로그인",
                                    false,
                                    !self.login_in_progress,
                                    PillStyle::Accent,
                                    28.0,
                                    10.0,
                                    FONT_META,
                                )
                                .clicked()
                                {
                                    trigger_login = true;
                                }
                            });
                        });
                        return;
                    }

                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_1;

                        // Emoji picker button
                        let emoji_btn = icon_button(
                            ui,
                            ui.make_persistent_id("chat_emoji_picker_btn"),
                            Vec2::splat(32.0),
                            true,
                            None,
                            paint_icon_smile,
                        )
                        .on_hover_text("이모티콘 선택");

                        let mut picked_emoji: Option<String> = None;
                        egui::Popup::menu(&emoji_btn)
                            .align(RectAlign::TOP)
                            .frame(
                                egui::Frame::new()
                                    .fill(BG_PANEL)
                                    .stroke(Stroke::new(1.0, border_hairline()))
                                    .corner_radius(CornerRadius::same(RADIUS_CARD))
                                    .inner_margin(Margin::same(8)),
                            )
                            .show(|ui| {
                                ui.set_width(248.0);
                                ui.label(
                                    egui::RichText::new("채널 이모티콘")
                                        .font(bold_font(FONT_META))
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(SPACE_2);
                                if emojis_snapshot.is_empty() {
                                    ui.label(
                                        egui::RichText::new("사용 가능한 채널 이모티콘이 없습니다.")
                                            .font(font(FONT_META))
                                            .color(TEXT_MUTED),
                                    );
                                } else {
                                    egui::ScrollArea::vertical()
                                        .max_height(210.0)
                                        .show(ui, |ui| {
                                            for chunk in emojis_snapshot.chunks(6) {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    for item in chunk {
                                                        let (er, eresp) = ui.allocate_exact_size(
                                                            Vec2::splat(34.0),
                                                            Sense::click(),
                                                        );
                                                        let hov = eresp.hovered();
                                                        if hov {
                                                            ui.painter().rect_filled(
                                                                er,
                                                                CornerRadius::same(6),
                                                                BG_HOVER,
                                                            );
                                                        }
                                                        let img_rect = er.shrink(3.0);
                                                        if let Some(tex) = self
                                                            .thumbs
                                                            .get_or_request(
                                                                &item.image_url,
                                                                &self.client,
                                                                ctx,
                                                            )
                                                        {
                                                            egui::Image::new(tex)
                                                                .fit_to_exact_size(img_rect.size())
                                                                .paint_at(ui, img_rect);
                                                        } else {
                                                            ui.painter().rect_filled(
                                                                img_rect,
                                                                CornerRadius::same(4),
                                                                BG_SURFACE,
                                                            );
                                                        }
                                                        if eresp
                                                            .on_hover_cursor(CursorIcon::PointingHand)
                                                            .on_hover_text(&item.emoji_id)
                                                            .clicked()
                                                        {
                                                            picked_emoji =
                                                                Some(item.emoji_id.clone());
                                                        }
                                                    }
                                                });
                                                ui.add_space(4.0);
                                            }
                                        });
                                }
                            });
                        if let Some(eid) = picked_emoji {
                            if !self.chat_input.is_empty() && !self.chat_input.ends_with(' ') {
                                self.chat_input.push(' ');
                            }
                            self.chat_input.push_str(&format!("{{:{eid}:}} "));
                        }

                        // Text input box (Korean IME safe)
                        let send_btn_w = 54.0;
                        let input_w = (ui.available_width() - send_btn_w - SPACE_1).max(80.0);
                        let (in_rect, _) =
                            ui.allocate_exact_size(Vec2::new(input_w, 34.0), Sense::hover());
                        let cid = ui.make_persistent_id("chat_composer_input");
                        let focused = ctx.memory(|m| m.has_focus(cid));
                        let focus_t = ctx.animate_bool(cid.with("foc"), focused);
                        ui.painter().rect(
                            in_rect,
                            CornerRadius::same(RADIUS_CONTROL),
                            BG_SURFACE,
                            if focus_t > 0.01 {
                                Stroke::new(1.5, lerp_color(border_hairline(), ACCENT, focus_t))
                            } else {
                                Stroke::NONE
                            },
                            StrokeKind::Inside,
                        );

                        let te_rect = in_rect.shrink2(Vec2::new(8.0, 5.0));
                        let mut enter_submit = false;
                        ui.scope_builder(egui::UiBuilder::new().max_rect(te_rect), |ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.chat_input)
                                    .id(cid)
                                    .frame(egui::Frame::NONE)
                                    .font(font(FONT_BODY))
                                    .text_color(TEXT_PRIMARY)
                                    .desired_width(te_rect.width())
                                    .hint_text("채팅 입력..."),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                enter_submit = true;
                                resp.request_focus();
                            }
                        });

                        let can_send = !self.chat_input.trim().is_empty();
                        if pill_button_sized(
                            ui,
                            ui.make_persistent_id("chat_send_btn"),
                            "전송",
                            can_send,
                            can_send,
                            if can_send {
                                PillStyle::Accent
                            } else {
                                PillStyle::Neutral
                            },
                            34.0,
                            10.0,
                            FONT_META,
                        )
                        .clicked()
                            || (enter_submit && can_send)
                        {
                            send_msg = Some(self.chat_input.clone());
                            self.chat_input.clear();
                        }
                    });
                });
            });

        // 1px left hairline border separating video from docked chat
        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.left(), rect.top()), Pos2::new(rect.left(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );

        if close_chat {
            self.show_chat = false;
        }
        if trigger_login {
            self.start_login(ctx);
        }
        if let Some(txt) = send_msg
            && let Some(session) = &mut self.chat_session
        {
            session.send_text(&txt);
        }
        let _ = BG_APP;
    }
}

fn render_chat_row(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    client: &std::sync::Arc<crate::platforms::chzzk::api::ChzzkClient>,
    ctx: &egui::Context,
) {
    ui.push_id(msg.id, |ui| {
        match msg.kind {
            ChatMessageKind::Donation { amount } => {
                egui::Frame::new()
                    .fill(accent_soft())
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(0, 255, 163, 75),
                    ))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(10, 7))
                    .outer_margin(Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&msg.nickname)
                                    .font(bold_font(FONT_BODY))
                                    .color(msg.nickname_color),
                            );
                            if amount > 0 {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "치즈 {}",
                                            format_viewers(amount).replace("명", "")
                                        ))
                                        .font(bold_font(FONT_META))
                                        .color(ACCENT),
                                    );
                                });
                            }
                        });
                        if !msg.raw_text.is_empty() {
                            ui.add_space(2.0);
                            render_inline_body(ui, msg, thumbs, client, ctx, false);
                        }
                    });
            }
            ChatMessageKind::Subscription => {
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(10, 6))
                    .outer_margin(Margin::symmetric(10, 2))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("{} 님의 구독", msg.nickname))
                                .font(bold_font(FONT_META))
                                .color(ACCENT),
                        );
                        if !msg.raw_text.is_empty() {
                            render_inline_body(ui, msg, thumbs, client, ctx, false);
                        }
                    });
            }
            ChatMessageKind::System => {
                ui.horizontal(|ui| {
                    ui.add_space(SPACE_3);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&msg.raw_text)
                                .font(font(FONT_META))
                                .color(TEXT_MUTED),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(3.0);
            }
            ChatMessageKind::Normal => {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(10, 2))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        render_inline_body(ui, msg, thumbs, client, ctx, true);
                    });
            }
        }
    });
}

fn render_inline_body(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    client: &std::sync::Arc<crate::platforms::chzzk::api::ChzzkClient>,
    ctx: &egui::Context,
    show_author: bool,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);

        if show_author {
            for badge_url in msg.badges.iter().take(2) {
                let (b_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                if let Some(tex) = thumbs.get_or_request(badge_url, client, ctx) {
                    egui::Image::new(tex)
                        .fit_to_exact_size(b_rect.size())
                        .paint_at(ui, b_rect);
                }
            }

            if let Some(role) = msg.user_role.as_deref() {
                let role_label = match role {
                    "streamer" => Some("스트리머"),
                    "streaming_channel_manager" | "streaming_chat_manager" => Some("매니저"),
                    _ => None,
                };
                if let Some(lbl) = role_label {
                    let g = ui.painter().layout_no_wrap(
                        lbl.to_owned(),
                        bold_font(FONT_META),
                        ACCENT,
                    );
                    let (r, _) = ui.allocate_exact_size(
                        Vec2::new(g.size().x + 8.0, 17.0),
                        Sense::hover(),
                    );
                    paint_badge(
                        ui.painter(),
                        r.min,
                        lbl,
                        bold_font(FONT_META),
                        accent_soft(),
                        ACCENT,
                        4.0,
                        17.0,
                        4,
                    );
                }
            }

            ui.label(
                egui::RichText::new(format!("{}:", msg.nickname))
                    .font(bold_font(FONT_BODY))
                    .color(msg.nickname_color),
            );
        }

        let has_emoji = msg
            .segments
            .iter()
            .any(|s| matches!(s, ChatSegment::Emoji { .. }));

        if !has_emoji {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&msg.raw_text)
                        .font(font(FONT_BODY))
                        .color(TEXT_PRIMARY),
                )
                .wrap(),
            );
        } else {
            for seg in &msg.segments {
                match seg {
                    ChatSegment::Text(txt) => {
                        for token in txt.split_inclusive(' ') {
                            if !token.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(token)
                                            .font(font(FONT_BODY))
                                            .color(TEXT_PRIMARY),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    }
                    ChatSegment::Emoji { id, url } => {
                        let (e_rect, e_resp) =
                            ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        if let Some(tex) = thumbs.get_or_request(url, client, ctx) {
                            egui::Image::new(tex)
                                .fit_to_exact_size(e_rect.size())
                                .paint_at(ui, e_rect);
                        } else {
                            ui.painter().rect_filled(
                                e_rect,
                                CornerRadius::same(4),
                                BG_SURFACE,
                            );
                        }
                        e_resp.on_hover_text(format!(":{id}:"));
                    }
                }
            }
        }
    });
}

fn paint_icon_smile(painter: &egui::Painter, c: Pos2, color: Color32) {
    painter.circle_stroke(c, 7.2, Stroke::new(1.5, color));
    painter.circle_filled(Pos2::new(c.x - 2.4, c.y - 1.6), 1.1, color);
    painter.circle_filled(Pos2::new(c.x + 2.4, c.y - 1.6), 1.1, color);
    let smile: Vec<Pos2> = (-4..=4)
        .map(|i| {
            let t = i as f32 / 4.0;
            let a = std::f32::consts::FRAC_PI_2 + t * 0.9;
            Pos2::new(c.x + a.cos() * 3.8, c.y + 0.3 + a.sin() * 3.4)
        })
        .collect();
    painter.add(egui::Shape::line(smile, Stroke::new(1.4, color)));
}
