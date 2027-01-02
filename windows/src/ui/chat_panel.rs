use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RectAlign, Sense,
    Stroke, StrokeKind, Vec2,
};

use crate::platforms::chat_types::{
    ChatConnectionState, ChatMessage, ChatMessageKind, ChatSegment,
};
use crate::platforms::chzzk::models::EmojiItem;

use super::StreamViewerApp;
use super::theme::{
    ACCENT, BG_HOVER, BG_PANEL, BG_SURFACE, FONT_BODY, FONT_META, LIVE_RED, RADIUS_BADGE,
    RADIUS_CARD, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING, accent_soft, bg_overlay, bold_font, border_hairline, font,
    format_viewers, lerp_color, with_alpha,
};
use super::widgets::{
    PillStyle, allocate_badge, error_banner, icon_button, measure_text, paint_icon_close,
    paint_icon_gear, pill_button_sized,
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
                egui::Panel::top("chat_header_panel")
                    .exact_size(46.0)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(BG_PANEL)
                            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                egui::RichText::new("채팅")
                                    .font(bold_font(15.0))
                                    .color(TEXT_PRIMARY),
                            );

                            if let Some(session) = &self.chat_session {
                                let (dot_col, status_txt, tooltip) = match &session.state {
                                    ChatConnectionState::Connected => {
                                        (ACCENT, "연결됨", "실시간 채팅 서버에 연결되었습니다.")
                                    }
                                    ChatConnectionState::Connecting => (
                                        WARNING,
                                        "연결 중",
                                        "채팅 서버에 연결하는 중입니다...",
                                    ),
                                    ChatConnectionState::Reconnecting(msg) => {
                                        (WARNING, "재연결", msg.as_str())
                                    }
                                    ChatConnectionState::Error(msg) => {
                                        (LIVE_RED, "오류", msg.as_str())
                                    }
                                };
                                let st_galley = ui.painter().layout_no_wrap(
                                    status_txt.to_owned(),
                                    font(FONT_META),
                                    TEXT_SECONDARY,
                                );
                                let status_w = (16.0 + st_galley.size().x + 4.0).ceil();
                                let (dot_r, dot_resp) =
                                    ui.allocate_exact_size(Vec2::new(status_w, 22.0), Sense::hover());
                                ui.painter().circle_filled(
                                    Pos2::new(dot_r.left() + 6.0, dot_r.center().y),
                                    3.5,
                                    dot_col,
                                );
                                ui.painter().galley(
                                    Pos2::new(
                                        dot_r.left() + 14.0,
                                        dot_r.center().y - st_galley.size().y * 0.5,
                                    ),
                                    st_galley,
                                    TEXT_SECONDARY,
                                );
                                dot_resp.on_hover_text(tooltip);
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_1;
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

                                // Chat display settings gear popup
                                let gear_resp = icon_button(
                                    ui,
                                    ui.make_persistent_id("chat_settings_btn"),
                                    Vec2::splat(28.0),
                                    true,
                                    None,
                                    paint_icon_gear,
                                )
                                .on_hover_text("채팅 설정");

                                egui::Popup::menu(&gear_resp)
                                    .align(RectAlign::BOTTOM)
                                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                                    .frame(
                                        egui::Frame::new()
                                            .fill(BG_PANEL)
                                            .stroke(Stroke::new(1.0, border_hairline()))
                                            .corner_radius(CornerRadius::same(RADIUS_CARD))
                                            .inner_margin(Margin::same(10)),
                                    )
                                    .show(|ui| {
                                        ui.set_min_width(180.0);
                                        ui.label(
                                            egui::RichText::new("채팅 표시 설정")
                                                .font(bold_font(FONT_META))
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(SPACE_2);
                                        if setting_toggle_row(
                                            ui,
                                            "chat_opt_large",
                                            "글자 크기 크게",
                                            self.chat_font_large,
                                        ) {
                                            self.chat_font_large = !self.chat_font_large;
                                        }
                                        if setting_toggle_row(
                                            ui,
                                            "chat_opt_time",
                                            "타임스탬프 표시",
                                            self.chat_show_timestamps,
                                        ) {
                                            self.chat_show_timestamps = !self.chat_show_timestamps;
                                        }
                                        if setting_toggle_row(
                                            ui,
                                            "chat_opt_don",
                                            "치즈 후원 메시지 표시",
                                            self.chat_show_donations,
                                        ) {
                                            self.chat_show_donations = !self.chat_show_donations;
                                        }
                                    });
                            });
                        });
                    });

                let hdr_y = ui.min_rect().top() + 46.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(ui.max_rect().left(), hdr_y),
                        Pos2::new(ui.max_rect().right(), hdr_y),
                    ],
                    Stroke::new(1.0, border_hairline()),
                );

                // No active stream / chat channel
                if self.chat_session.is_none() {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_PANEL))
                        .show(ui, |ui| {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    egui::RichText::new("재생 중인 방송의 채팅 채널이 없습니다.")
                                        .font(font(FONT_BODY))
                                        .color(TEXT_MUTED),
                                );
                            });
                        });
                    return;
                }

                // Pinned notice banner
                let pinned_notice = self
                    .chat_session
                    .as_ref()
                    .and_then(|s| (!s.notice_dismissed).then(|| s.pinned_notice.clone()).flatten());
                if let Some(notice) = pinned_notice {
                    let mut dismiss_notice = false;
                    let n_resp = egui::Panel::top("chat_pinned_notice")
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(BG_SURFACE)
                                .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                        )
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let rect = ui.max_rect();
                            ui.painter().rect_filled(
                                Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                                CornerRadius::ZERO,
                                ACCENT,
                            );
                            ui.horizontal(|ui| {
                                allocate_badge(
                                    ui,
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
                                        dismiss_notice = true;
                                    }
                                });
                            });
                        });
                    let nr = n_resp.response.rect;
                    ui.painter().line_segment(
                        [Pos2::new(nr.left(), nr.bottom()), Pos2::new(nr.right(), nr.bottom())],
                        Stroke::new(1.0, border_hairline()),
                    );
                    if dismiss_notice && let Some(session) = &mut self.chat_session {
                        session.notice_dismissed = true;
                    }
                }

                // Bottom composer + dynamic send error banner
                let logged_in = self.is_logged_in();
                let login_busy = self.login_in_progress;
                let send_error = self
                    .chat_session
                    .as_ref()
                    .and_then(|s| s.send_error.clone());
                let emojis_snapshot: Vec<EmojiItem> = self
                    .chat_session
                    .as_ref()
                    .map(|s| s.emoji_packs.clone())
                    .unwrap_or_default();

                let bottom_resp = egui::Panel::bottom("chat_composer_panel")
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(BG_PANEL)
                            .inner_margin(Margin::symmetric(SPACE_2 as i8, SPACE_2 as i8)),
                    )
                    .show(ui, |ui| {
                        let mut clear_send_err = false;
                        if let Some(err) = &send_error {
                            let (_, dismiss) =
                                error_banner(ui, "chat_send_err", err, None, true);
                            if dismiss {
                                clear_send_err = true;
                            }
                            ui.add_space(SPACE_2);
                        }
                        if clear_send_err && let Some(session) = &mut self.chat_session {
                            session.send_error = None;
                        }

                        if !logged_in {
                            ui.horizontal(|ui| {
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
                                        !login_busy,
                                        PillStyle::Accent,
                                        30.0,
                                        12.0,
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

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = SPACE_1;

                            let emoji_btn = icon_button(
                                ui,
                                ui.make_persistent_id("chat_emoji_picker_btn"),
                                Vec2::splat(34.0),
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
                                        .inner_margin(Margin::same(SPACE_2 as i8)),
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
                                                        ui.spacing_mut().item_spacing.x = SPACE_1;
                                                        for item in chunk {
                                                            let (er, eresp) = ui.allocate_exact_size(
                                                                Vec2::splat(34.0),
                                                                Sense::click(),
                                                            );
                                                            if eresp.hovered() {
                                                                ui.painter().rect_filled(
                                                                    er,
                                                                    CornerRadius::same(RADIUS_BADGE),
                                                                    BG_HOVER,
                                                                );
                                                            }
                                                            let img_rect = er.shrink(3.0);
                                                            if let Some(tex) = self
                                                                .thumbs
                                                                .get_or_request(
                                                                    &item.image_url,
                                                                    ctx,
                                                                )
                                                            {
                                                                egui::Image::new(tex)
                                                                    .fit_to_exact_size(img_rect.size())
                                                                    .paint_at(ui, img_rect);
                                                            } else {
                                                                ui.painter().rect_filled(
                                                                    img_rect,
                                                                    CornerRadius::same(RADIUS_BADGE),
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
                                                    ui.add_space(SPACE_1);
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

                            let send_btn_w = 56.0;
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

                            let te_rect = in_rect.shrink2(Vec2::new(SPACE_2, 5.0));
                            let mut enter_submit = false;
                            let ime_composing = ctx.input(|i| {
                                i.events.iter().any(|e| {
                                    matches!(e, egui::Event::Ime(egui::ImeEvent::Preedit { text: s, .. }) if !s.is_empty())
                                })
                            });
                            ui.scope_builder(egui::UiBuilder::new().max_rect(te_rect), |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.chat_input)
                                        .id(cid)
                                        .frame(egui::Frame::NONE)
                                        .font(font(FONT_BODY))
                                        .text_color(TEXT_PRIMARY)
                                        .desired_width(te_rect.width())
                                        .hint_text(
                                            egui::RichText::new("채팅을 입력해주세요 (J)")
                                                .font(font(FONT_BODY))
                                                .color(TEXT_SECONDARY),
                                        ),
                                );
                                if self.chat_focus_requested {
                                    resp.request_focus();
                                    self.chat_focus_requested = false;
                                }
                                let enter_key = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter_key && (resp.lost_focus() || resp.has_focus()) {
                                    if !ime_composing {
                                        enter_submit = true;
                                    }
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

                let br = bottom_resp.response.rect;
                ui.painter().line_segment(
                    [br.left_top(), br.right_top()],
                    Stroke::new(1.0, border_hairline()),
                );

                // Message feed with smart auto-scroll & floating "↓ 새 메시지 보기" pill
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BG_PANEL))
                    .show(ui, |ui| {
                        let feed_rect = ui.available_rect_before_wrap();
                        let font_size = if self.chat_font_large { 14.5 } else { FONT_BODY };
                        let show_time = self.chat_show_timestamps;
                        let show_don = self.chat_show_donations;

                        let force_bottom = std::mem::take(&mut self.chat_scroll_to_bottom);
                        let scroll_id = ui.make_persistent_id("chat_messages_scroll");
                        if force_bottom {
                            // Clear residual scroll momentum and restore sticky-to-end state.
                            egui::scroll_area::State::default().store(ctx, scroll_id);
                        }
                        let mut scroll_area = egui::ScrollArea::vertical()
                            .id_salt("chat_messages_scroll")
                            .stick_to_bottom(self.chat_auto_scroll)
                            .auto_shrink([false, false]);
                        if force_bottom {
                            scroll_area = scroll_area.vertical_scroll_offset(1.0e9);
                        }
                        let scroll_out = scroll_area.show(ui, |ui| {
                                let Some(session) = self.chat_session.as_ref() else {
                                    return;
                                };
                                ui.add_space(SPACE_2);
                                if session.messages.is_empty() {
                                    match &session.state {
                                        ChatConnectionState::Connecting
                                        | ChatConnectionState::Reconnecting(_) => {
                                            render_chat_skeleton(ui);
                                        }
                                        ChatConnectionState::Error(e) => {
                                            ui.add_space(SPACE_2);
                                            egui::Frame::new()
                                                .inner_margin(Margin::symmetric(SPACE_3 as i8, 0))
                                                .show(ui, |ui| {
                                                    error_banner(
                                                        ui,
                                                        "chat_conn_err",
                                                        e,
                                                        None,
                                                        false,
                                                    );
                                                });
                                        }
                                        ChatConnectionState::Connected => {
                                            ui.add_space(SPACE_3);
                                            ui.horizontal(|ui| {
                                                ui.add_space(SPACE_3);
                                                ui.label(
                                                    egui::RichText::new(
                                                        "표시할 채팅 메시지가 아직 없습니다.",
                                                    )
                                                    .font(font(FONT_META))
                                                    .color(TEXT_MUTED),
                                                );
                                            });
                                        }
                                    }
                                } else {
                                    for msg in &session.messages {
                                        if !show_don
                                            && matches!(msg.kind, ChatMessageKind::Donation { .. })
                                        {
                                            continue;
                                        }
                                        render_chat_row(
                                            ui,
                                            msg,
                                            font_size,
                                            show_time,
                                            &mut self.thumbs,
                                            ctx,
                                        );
                                    }
                                }
                                ui.add_space(SPACE_2);
                            });

                        // Only exit auto-scroll when the user actually scrolls up; keep pinned
                        // through message bursts, emoji height changes, and float rounding.
                        let prev_offset_key = scroll_out.id.with("prev_offset_y");
                        let prev_offset_y: Option<f32> = ctx.data(|d| d.get_temp(prev_offset_key));
                        let cur_offset_y = scroll_out.state.clamped_offset().y;
                        let max_scroll_y =
                            (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
                        let dist_from_bottom = (max_scroll_y - cur_offset_y).max(0.0);
                        ctx.data_mut(|d| d.insert_temp(prev_offset_key, cur_offset_y));

                        if force_bottom {
                            ctx.request_repaint();
                        } else if self.chat_auto_scroll {
                            let wheel_up_in_feed = ctx.input(|i| {
                                let in_feed =
                                    i.pointer.hover_pos().is_some_and(|p| feed_rect.contains(p));
                                in_feed && i.smooth_scroll_delta.y > 0.0
                            });
                            let dragged_up = prev_offset_y
                                .is_some_and(|prev| cur_offset_y < prev - 0.5 && dist_from_bottom > 2.0);
                            if wheel_up_in_feed || dragged_up {
                                if max_scroll_y > 20.0 && dist_from_bottom > 24.0 {
                                    self.chat_auto_scroll = false;
                                }
                            } else if dist_from_bottom > 2.0 {
                                self.chat_scroll_to_bottom = true;
                                ctx.request_repaint();
                            }
                        } else if dist_from_bottom <= 16.0 {
                            self.chat_auto_scroll = true;
                        }

                        let last_seen_key = scroll_out.id.with("last_seen_msg_id");
                        let latest_msg_id = self
                            .chat_session
                            .as_ref()
                            .and_then(|s| s.messages.back().map(|m| m.id))
                            .unwrap_or(0);
                        if self.chat_auto_scroll {
                            ctx.data_mut(|d| d.insert_temp(last_seen_key, latest_msg_id));
                        } else {
                            let last_seen_id: u64 =
                                ctx.data(|d| d.get_temp(last_seen_key)).unwrap_or(latest_msg_id);
                            let unread_count = self
                                .chat_session
                                .as_ref()
                                .map(|s| {
                                    s.messages
                                        .iter()
                                        .rev()
                                        .take_while(|m| m.id > last_seen_id)
                                        .filter(|m| {
                                            show_don
                                                || !matches!(m.kind, ChatMessageKind::Donation { .. })
                                        })
                                        .count()
                                })
                                .unwrap_or(0);
                            let pill_label = if unread_count == 0 {
                                "↓ 새 메시지 보기".to_string()
                            } else if unread_count > 99 {
                                "↓ 새 메시지 99+".to_string()
                            } else {
                                format!("↓ 새 메시지 {unread_count}개")
                            };
                            let text_w = measure_text(ui, &pill_label, bold_font(FONT_META)).x;
                            let pill_w = text_w + 24.0;
                            let pill_rect = Rect::from_center_size(
                                Pos2::new(feed_rect.center().x, feed_rect.bottom() - 22.0),
                                Vec2::new(pill_w, 28.0),
                            );
                            let resp = ui
                                .interact(
                                    pill_rect,
                                    ui.make_persistent_id("chat_scroll_bottom_pill"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let hov = resp.hovered();
                            ui.painter().rect(
                                pill_rect,
                                CornerRadius::same(14),
                                if hov { BG_HOVER } else { bg_overlay() },
                                Stroke::new(1.0, with_alpha(ACCENT, 0.7)),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                pill_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                pill_label,
                                bold_font(FONT_META),
                                ACCENT,
                            );
                            if resp.clicked() {
                                self.chat_auto_scroll = true;
                                self.chat_scroll_to_bottom = true;
                                ctx.data_mut(|d| d.insert_temp(last_seen_key, latest_msg_id));
                            }
                        }
                    });
            });

        // 1px left hairline border separating video from docked chat
        let rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [Pos2::new(rect.left(), rect.top()), Pos2::new(rect.left(), rect.bottom())],
            Stroke::new(1.0, border_hairline()),
        );

        if close_chat {
            if self.cinema_mode {
                self.cinema_chat_open = false;
            } else {
                self.show_chat = false;
            }
        }
        if trigger_login {
            self.start_login(ctx);
        }
        if let Some(txt) = send_msg
            && let Some(session) = &mut self.chat_session
        {
            session.send_text(&txt);
        }
    }
}

fn setting_toggle_row(ui: &mut egui::Ui, id_salt: &str, label: &str, on: bool) -> bool {
    let w = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hov_t = ui
        .ctx()
        .animate_bool(ui.make_persistent_id(id_salt), resp.hovered());
    if hov_t > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(RADIUS_BADGE),
            with_alpha(BG_HOVER, hov_t),
        );
    }
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(FONT_BODY), TEXT_PRIMARY);
    ui.painter().galley(
        Pos2::new(rect.left() + 6.0, rect.center().y - g.size().y * 0.5),
        g,
        TEXT_PRIMARY,
    );

    let pill = Rect::from_center_size(Pos2::new(rect.right() - 18.0, rect.center().y), Vec2::new(28.0, 16.0));
    ui.painter().rect_filled(
        pill,
        CornerRadius::same(8),
        if on { ACCENT } else { BG_SURFACE },
    );
    let knob_x = if on { pill.right() - 8.0 } else { pill.left() + 8.0 };
    ui.painter().circle_filled(
        Pos2::new(knob_x, pill.center().y),
        5.5,
        if on { BG_PANEL } else { TEXT_MUTED },
    );
    resp.clicked()
}

fn render_chat_skeleton(ui: &mut egui::Ui) {
    const ROW_WIDTHS: [(f32, f32); 7] = [
        (0.24, 0.56),
        (0.20, 0.68),
        (0.28, 0.42),
        (0.18, 0.72),
        (0.26, 0.50),
        (0.22, 0.64),
        (0.30, 0.36),
    ];
    let avail = (ui.available_width() - SPACE_3 * 2.0).max(120.0);
    for (nw, mw) in ROW_WIDTHS {
        ui.horizontal(|ui| {
            ui.add_space(SPACE_3);
            let (r, _) = ui.allocate_exact_size(Vec2::new(avail, 22.0), Sense::hover());
            let name_w = (avail * nw).round();
            let msg_w = (avail * mw).round();
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(r.left(), r.top() + 4.0), Vec2::new(name_w, 13.0)),
                CornerRadius::same(RADIUS_BADGE),
                BG_SURFACE,
            );
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.left() + name_w + SPACE_2, r.top() + 4.0),
                    Vec2::new(msg_w.min((avail - name_w - SPACE_2).max(20.0)), 13.0),
                ),
                CornerRadius::same(RADIUS_BADGE),
                BG_SURFACE,
            );
        });
        ui.add_space(SPACE_1);
    }
}

fn render_chat_row(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    font_size: f32,
    show_timestamp: bool,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    ctx: &egui::Context,
) {
    ui.push_id(msg.id, |ui| match msg.kind {
        ChatMessageKind::Donation { amount } => {
            egui::Frame::new()
                .fill(accent_soft())
                .stroke(Stroke::new(1.0, with_alpha(ACCENT, 0.30)))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::symmetric(10, 7))
                .outer_margin(Margin::symmetric(10, 3))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if show_timestamp && !msg.timestamp.is_empty() {
                            ui.label(
                                egui::RichText::new(&msg.timestamp)
                                    .font(font(FONT_META))
                                    .color(TEXT_MUTED),
                            );
                        }
                        ui.label(
                            egui::RichText::new(&msg.nickname)
                                .font(bold_font(font_size))
                                .color(msg.nickname_color),
                        );
                        if amount > 0 {
                            let label =
                                format!("치즈 {}", format_viewers(amount).replace("명", ""));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(label)
                                        .font(bold_font(FONT_META))
                                        .color(ACCENT),
                                );
                            });
                        }
                    });
                    if !msg.raw_text.is_empty() {
                        ui.add_space(2.0);
                        render_inline_body(ui, msg, font_size, false, thumbs, ctx, false);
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
                    ui.horizontal(|ui| {
                        if show_timestamp && !msg.timestamp.is_empty() {
                            ui.label(
                                egui::RichText::new(&msg.timestamp)
                                    .font(font(FONT_META))
                                    .color(TEXT_MUTED),
                            );
                        }
                        ui.label(
                            egui::RichText::new(format!("{} 님의 구독", msg.nickname))
                                .font(bold_font(FONT_META))
                                .color(ACCENT),
                        );
                    });
                    if !msg.raw_text.is_empty() {
                        render_inline_body(ui, msg, font_size, false, thumbs, ctx, false);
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
                    render_inline_body(ui, msg, font_size, show_timestamp, thumbs, ctx, true);
                });
        }
    });
}

fn render_inline_body(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    font_size: f32,
    show_timestamp: bool,
    thumbs: &mut crate::image_cache::ThumbnailCache,
    ctx: &egui::Context,
    show_author: bool,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(SPACE_1, 3.0);

        if show_timestamp && show_author && !msg.timestamp.is_empty() {
            ui.label(
                egui::RichText::new(&msg.timestamp)
                    .font(font(FONT_META))
                    .color(TEXT_MUTED),
            );
        }

        if show_author {
            for badge_url in msg.badges.iter().take(2) {
                let (b_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                if let Some(tex) = thumbs.get_or_request(badge_url, ctx) {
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
                    allocate_badge(
                        ui,
                        lbl,
                        bold_font(FONT_META),
                        accent_soft(),
                        ACCENT,
                        4.0,
                        17.0,
                        RADIUS_BADGE,
                    );
                }
            }

            ui.label(
                egui::RichText::new(format!("{}:", msg.nickname))
                    .font(bold_font(font_size))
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
                        .font(font(font_size))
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
                                            .font(font(font_size))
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
                        if let Some(tex) = thumbs.get_or_request(url, ctx) {
                            egui::Image::new(tex)
                                .fit_to_exact_size(e_rect.size())
                                .paint_at(ui, e_rect);
                        } else {
                            ui.painter().rect_filled(
                                e_rect,
                                CornerRadius::same(RADIUS_BADGE),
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
