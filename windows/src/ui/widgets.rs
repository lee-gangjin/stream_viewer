use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Vec2,
    epaint::{Mesh, Vertex},
    text::{LayoutJob, TextFormat, TextWrapping},
};

use crate::image_cache::ThumbnailCache;
use crate::platforms::chzzk::models::{ChannelDetail, LiveSummary, VideoSummary};

use super::theme::{
    ACCENT, BG_APP, BG_HOVER, BG_PANEL, BG_SURFACE, DANGER, FONT_BODY, FONT_CARD_TITLE, FONT_META,
    LIVE_RED, RADIUS_BADGE, RADIUS_CARD, RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, accent_soft, bg_overlay, bold_font, border_hairline, danger_soft,
    font, format_duration, format_uptime_short, format_viewers, lerp_color, scrim_color,
    with_alpha,
};

pub enum CardAction {
    Play(String),
    OpenChannel(String),
}

// ============================================================================
// Text Measurement & 2-line Elided Layout
// ============================================================================

pub fn measure_text(ui: &egui::Ui, text: &str, font_id: FontId) -> Vec2 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font_id, TEXT_PRIMARY)
        .size()
}

pub fn paint_two_line_text(
    ui: &egui::Ui,
    rect: Rect,
    text: &str,
    font_id: FontId,
    color: Color32,
) {
    let mut job = LayoutJob::simple(text.to_owned(), font_id, color, rect.width().max(16.0));
    job.wrap = TextWrapping {
        max_width: rect.width().max(16.0),
        max_rows: 2,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(rect.min, galley, color);
}

// ============================================================================
// Gradient Scrims (Mesh)
// ============================================================================

/// Vertical gradient scrim along the bottom of a rounded rectangle (e.g. thumbnail).
pub fn paint_bottom_scrim(
    painter: &egui::Painter,
    rect: Rect,
    scrim_height: f32,
    bottom_corner_radius: f32,
    bottom_alpha: u8,
) {
    let h = scrim_height.min(rect.height()).max(1.0);
    let top_y = rect.bottom() - h;
    let r = bottom_corner_radius.min(h * 0.5).min(rect.width() * 0.5).max(0.0);

    let mut mesh = Mesh::default();
    let top_col = Color32::TRANSPARENT;
    let bot_col = scrim_color(bottom_alpha);

    if r <= 0.5 {
        let idx = mesh.vertices.len() as u32;
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), top_y), uv: Pos2::ZERO, color: top_col });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), top_y), uv: Pos2::ZERO, color: top_col });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), rect.bottom()), uv: Pos2::ZERO, color: bot_col });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), rect.bottom()), uv: Pos2::ZERO, color: bot_col });
        mesh.add_triangle(idx, idx + 1, idx + 2);
        mesh.add_triangle(idx, idx + 2, idx + 3);
        painter.add(Shape::mesh(mesh));
        return;
    }

    // Main upper band (top_y .. bottom - r)
    let mid_y = rect.bottom() - r;
    let mid_t = ((mid_y - top_y) / h).clamp(0.0, 1.0);
    let mid_col = scrim_color((bottom_alpha as f32 * mid_t) as u8);

    let i0 = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), top_y), uv: Pos2::ZERO, color: top_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), top_y), uv: Pos2::ZERO, color: top_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), mid_y), uv: Pos2::ZERO, color: mid_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), mid_y), uv: Pos2::ZERO, color: mid_col });
    mesh.add_triangle(i0, i0 + 1, i0 + 2);
    mesh.add_triangle(i0, i0 + 2, i0 + 3);

    // Center lower band (left+r .. right-r)
    let i1 = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left() + r, mid_y), uv: Pos2::ZERO, color: mid_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right() - r, mid_y), uv: Pos2::ZERO, color: mid_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right() - r, rect.bottom()), uv: Pos2::ZERO, color: bot_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left() + r, rect.bottom()), uv: Pos2::ZERO, color: bot_col });
    mesh.add_triangle(i1, i1 + 1, i1 + 2);
    mesh.add_triangle(i1, i1 + 2, i1 + 3);

    // Rounded bottom-left & bottom-right corner fans
    let steps = 6usize;
    let bl_center = Pos2::new(rect.left() + r, mid_y);
    let bl_c_idx = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex { pos: bl_center, uv: Pos2::ZERO, color: mid_col });
    for s in 0..=steps {
        let ang = std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_2 * (s as f32 / steps as f32);
        let p = Pos2::new(bl_center.x + ang.cos() * r, bl_center.y + ang.sin() * r);
        let t = ((p.y - top_y) / h).clamp(0.0, 1.0);
        let c = scrim_color((bottom_alpha as f32 * t) as u8);
        mesh.vertices.push(Vertex { pos: p, uv: Pos2::ZERO, color: c });
        if s > 0 {
            let cur = bl_c_idx + 1 + s as u32;
            mesh.add_triangle(bl_c_idx, cur - 1, cur);
        }
    }

    let br_center = Pos2::new(rect.right() - r, mid_y);
    let br_c_idx = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex { pos: br_center, uv: Pos2::ZERO, color: mid_col });
    for s in 0..=steps {
        let ang = std::f32::consts::FRAC_PI_2 * (s as f32 / steps as f32);
        let p = Pos2::new(br_center.x + ang.cos() * r, br_center.y + ang.sin() * r);
        let t = ((p.y - top_y) / h).clamp(0.0, 1.0);
        let c = scrim_color((bottom_alpha as f32 * t) as u8);
        mesh.vertices.push(Vertex { pos: p, uv: Pos2::ZERO, color: c });
        if s > 0 {
            let cur = br_c_idx + 1 + s as u32;
            mesh.add_triangle(br_c_idx, cur - 1, cur);
        }
    }

    painter.add(Shape::mesh(mesh));
}

pub fn paint_top_scrim(painter: &egui::Painter, rect: Rect, scrim_height: f32, top_alpha: u8) {
    let h = scrim_height.min(rect.height()).max(1.0);
    let bot_y = rect.top() + h;
    let top_col = scrim_color(top_alpha);
    let bot_col = Color32::TRANSPARENT;

    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), rect.top()), uv: Pos2::ZERO, color: top_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), rect.top()), uv: Pos2::ZERO, color: top_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.right(), bot_y), uv: Pos2::ZERO, color: bot_col });
    mesh.vertices.push(Vertex { pos: Pos2::new(rect.left(), bot_y), uv: Pos2::ZERO, color: bot_col });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

// ============================================================================
// Badges & Circular Avatar
// ============================================================================

/// Allocates exact Galley-measured space in a Ui layout and paints the badge.
#[allow(clippy::too_many_arguments)]
pub fn allocate_badge(
    ui: &mut egui::Ui,
    text: &str,
    font_id: FontId,
    bg: Color32,
    fg: Color32,
    pad_x: f32,
    height: f32,
    radius: u8,
) -> Rect {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font_id, fg);
    let w = (galley.size().x + pad_x * 2.0).ceil();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius), bg);
    let text_pos = Pos2::new(
        rect.left() + pad_x,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, fg);
    rect
}

pub fn measure_badge_width(ui: &egui::Ui, text: &str, font_id: FontId, pad_x: f32) -> f32 {
    (measure_text(ui, text, font_id).x + pad_x * 2.0).ceil()
}

/// Draws a pill/badge whose width is strictly measured from Galley (never guessed).
pub fn paint_badge(
    painter: &egui::Painter,
    min_pos: Pos2,
    text: &str,
    font_id: FontId,
    bg: Color32,
    fg: Color32,
    pad_x: f32,
    height: f32,
    radius: u8,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_owned(), font_id, fg);
    let w = (galley.size().x + pad_x * 2.0).ceil();
    let rect = Rect::from_min_size(min_pos, Vec2::new(w, height));
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    let text_pos = Pos2::new(
        rect.left() + pad_x,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, fg);
    rect
}

pub fn paint_badge_right_aligned(
    painter: &egui::Painter,
    right_top: Pos2,
    text: &str,
    font_id: FontId,
    bg: Color32,
    fg: Color32,
    pad_x: f32,
    height: f32,
    radius: u8,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_owned(), font_id, fg);
    let w = (galley.size().x + pad_x * 2.0).ceil();
    let rect = Rect::from_min_size(Pos2::new(right_top.x - w, right_top.y), Vec2::new(w, height));
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    let text_pos = Pos2::new(
        rect.left() + pad_x,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, fg);
    rect
}

pub fn paint_circular_avatar(
    ui: &mut egui::Ui,
    rect: Rect,
    url: Option<&str>,
    fallback_name: &str,
    thumbs: &mut ThumbnailCache,
    ctx: &egui::Context,
    ring_stroke: Option<Stroke>,
) {
    let radius = (rect.height() * 0.5).round().clamp(1.0, 255.0) as u8;
    if let Some(u) = url
        && !u.is_empty()
        && let Some(tex) = thumbs.get_or_request(u, ctx)
    {
        egui::Image::new(tex)
            .fit_to_exact_size(rect.size())
            .corner_radius(CornerRadius::same(radius))
            .paint_at(ui, rect);
    } else {
        ui.painter().circle_filled(rect.center(), rect.width() * 0.5, BG_SURFACE);
        if let Some(ch) = fallback_name.chars().next() {
            let sz = (rect.height() * 0.44).max(FONT_META);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                ch.to_uppercase().to_string(),
                bold_font(sz),
                TEXT_SECONDARY,
            );
        }
    }

    if let Some(stroke) = ring_stroke {
        ui.painter()
            .circle_stroke(rect.center(), rect.width() * 0.5, stroke);
    }
}

// ============================================================================
// Interactive Controls (Painter + animate_bool)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillStyle {
    Neutral,
    Accent,
    Danger,
}

pub fn pill_button(
    ui: &mut egui::Ui,
    id: Id,
    label: &str,
    selected: bool,
    enabled: bool,
    style: PillStyle,
) -> Response {
    pill_button_sized(ui, id, label, selected, enabled, style, 30.0, 12.0, FONT_BODY)
}

#[allow(clippy::too_many_arguments)]
pub fn pill_button_sized(
    ui: &mut egui::Ui,
    id: Id,
    label: &str,
    selected: bool,
    enabled: bool,
    style: PillStyle,
    height: f32,
    pad_x: f32,
    font_size: f32,
) -> Response {
    let font_id = if selected {
        bold_font(font_size)
    } else {
        font(font_size)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), TEXT_PRIMARY);
    let desired_w = (galley.size().x + pad_x * 2.0).ceil();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(desired_w, height),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hovered = enabled && resp.hovered();
    let hover_t = ui.ctx().animate_bool(id.with("hover"), hovered);

    let (bg, fg, stroke) = match (style, selected, enabled) {
        (PillStyle::Accent, true, _) => (ACCENT, BG_APP, Stroke::NONE),
        (PillStyle::Accent, false, true) => (
            lerp_color(accent_soft(), with_alpha(ACCENT, 0.22), hover_t),
            ACCENT,
            Stroke::new(1.0, with_alpha(ACCENT, 0.34)),
        ),
        (PillStyle::Danger, _, true) => (
            lerp_color(danger_soft(), with_alpha(DANGER, 0.20), hover_t),
            DANGER,
            Stroke::new(1.0, with_alpha(DANGER, 0.38)),
        ),
        (_, true, true) => (
            lerp_color(accent_soft(), with_alpha(ACCENT, 0.18), hover_t),
            ACCENT,
            Stroke::new(1.0, with_alpha(ACCENT, 0.48)),
        ),
        (_, _, false) => (BG_SURFACE, TEXT_MUTED, Stroke::NONE),
        (PillStyle::Neutral, false, true) => (
            lerp_color(BG_SURFACE, BG_HOVER, hover_t),
            lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t),
            Stroke::NONE,
        ),
    };

    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect(rect, CornerRadius::same(RADIUS_CONTROL), bg, stroke, StrokeKind::Inside);
        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Segmented control in a single dark track with an animated active pill.
pub fn segmented_control(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[&str],
    active: usize,
    total_width: Option<f32>,
) -> Option<usize> {
    let height = 32.0;
    let count = items.len().max(1);
    let track_w = total_width.unwrap_or_else(|| {
        let mut max_item = 52.0f32;
        for &item in items {
            let sz = measure_text(ui, item, bold_font(FONT_BODY));
            max_item = max_item.max(sz.x + 24.0);
        }
        max_item * count as f32 + 6.0
    });

    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(track_w, height), Sense::hover());
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(RADIUS_CONTROL), BG_SURFACE);

    let inner = track_rect.shrink(3.0);
    let seg_w = inner.width() / count as f32;
    let mut clicked: Option<usize> = None;

    for (idx, &label) in items.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(inner.left() + idx as f32 * seg_w, inner.top()),
            Vec2::new(seg_w, inner.height()),
        );
        let id = ui.make_persistent_id((id_salt, idx));
        let resp = ui
            .interact(seg_rect, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let is_active = idx == active;
        let active_t = ui.ctx().animate_bool(id.with("act"), is_active);
        let hover_t = ui.ctx().animate_bool(id.with("hov"), resp.hovered());

        let pill_bg = if is_active {
            lerp_color(BG_HOVER, accent_soft(), active_t)
        } else {
            with_alpha(BG_HOVER, hover_t * 0.6)
        };
        if active_t > 0.01 || hover_t > 0.01 {
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same(RADIUS_BADGE), pill_bg);
        }

        let text_col = lerp_color(
            lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t),
            ACCENT,
            active_t,
        );
        let font_id = if is_active {
            bold_font(FONT_BODY)
        } else {
            font(FONT_BODY)
        };
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font_id, text_col);
        let pos = Pos2::new(
            seg_rect.center().x - galley.size().x * 0.5,
            seg_rect.center().y - galley.size().y * 0.5,
        );
        ui.painter().galley(pos, galley, text_col);

        if resp.clicked() {
            clicked = Some(idx);
        }
    }

    clicked
}

/// Custom Painter-drawn icon button (used in top bar, sidebar, player bar).
pub fn icon_button(
    ui: &mut egui::Ui,
    id: Id,
    size: Vec2,
    enabled: bool,
    bg_alpha_override: Option<f32>,
    draw_icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(
        size,
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hover_t = ui
        .ctx()
        .animate_bool(id, enabled && resp.hovered());
    let alpha = bg_alpha_override.unwrap_or(1.0);

    if hover_t > 0.01 {
        let bg = with_alpha(BG_HOVER, hover_t * 0.9 * alpha);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
    }

    let fg = if !enabled {
        with_alpha(TEXT_MUTED, alpha)
    } else {
        with_alpha(lerp_color(TEXT_SECONDARY, TEXT_PRIMARY, hover_t), alpha)
    };
    draw_icon(ui.painter(), rect.center(), fg);

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Custom Painter-drawn volume slider with smooth thumb hover scaling.
pub fn custom_volume_slider(
    ui: &mut egui::Ui,
    id: Id,
    volume: &mut f64,
    alpha: f32,
) -> Response {
    let desired = Vec2::new(88.0, 26.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click_and_drag());

    let track_h = 4.0;
    let pad_x = 8.0;
    let track_left = rect.left() + pad_x;
    let track_right = rect.right() - pad_x;
    let track_w = (track_right - track_left).max(1.0);
    let center_y = rect.center().y;

    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let ratio = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
        *volume = (ratio * 100.0) as f64;
        resp.mark_changed();
    }

    let active_t = ui
        .ctx()
        .animate_bool(id.with("active"), resp.hovered() || resp.dragged());
    let frac = (*volume as f32 / 100.0).clamp(0.0, 1.0);
    let thumb_x = track_left + track_w * frac;

    let track_rect = Rect::from_min_max(
        Pos2::new(track_left, center_y - track_h * 0.5),
        Pos2::new(track_right, center_y + track_h * 0.5),
    );
    ui.painter().rect_filled(
        track_rect,
        CornerRadius::same(2),
        with_alpha(TEXT_PRIMARY, 0.22 * alpha),
    );

    if frac > 0.005 {
        let fill_rect = Rect::from_min_max(
            Pos2::new(track_left, center_y - track_h * 0.5),
            Pos2::new(thumb_x, center_y + track_h * 0.5),
        );
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same(2), with_alpha(ACCENT, alpha));
    }

    let thumb_r = 5.5 + active_t * 2.0;
    ui.painter().circle_filled(
        Pos2::new(thumb_x, center_y),
        thumb_r,
        with_alpha(TEXT_PRIMARY, alpha),
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ============================================================================
// Vector Icons (Painter)
// ============================================================================

pub fn paint_icon_search(painter: &egui::Painter, c: Pos2, color: Color32) {
    let center = Pos2::new(c.x - 1.5, c.y - 1.5);
    painter.circle_stroke(center, 5.2, Stroke::new(1.7, color));
    painter.line_segment(
        [Pos2::new(center.x + 3.6, center.y + 3.6), Pos2::new(c.x + 6.2, c.y + 6.2)],
        Stroke::new(1.8, color),
    );
}

pub fn paint_icon_close(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let s = Stroke::new(1.8, color);
    painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)], s);
    painter.line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)], s);
}

pub fn paint_icon_refresh(painter: &egui::Painter, c: Pos2, color: Color32) {
    let r = 6.0;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let ang = -0.35 + (i as f32 / 18.0) * std::f32::consts::PI * 1.55;
            Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r)
        })
        .collect();
    painter.add(Shape::line(pts.clone(), Stroke::new(1.7, color)));
    if let Some(&tip) = pts.last() {
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(tip.x + 3.5, tip.y - 1.0),
                Pos2::new(tip.x - 2.5, tip.y - 3.0),
                Pos2::new(tip.x - 0.5, tip.y + 3.2),
            ],
            color,
            Stroke::NONE,
        ));
    }
}

pub fn paint_icon_play_pause(painter: &egui::Painter, c: Pos2, paused: bool, color: Color32) {
    if paused {
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(c.x - 4.5, c.y - 6.5),
                Pos2::new(c.x + 6.5, c.y),
                Pos2::new(c.x - 4.5, c.y + 6.5),
            ],
            color,
            Stroke::NONE,
        ));
    } else {
        let bar_w = 3.2;
        let bar_h = 12.5;
        let left = Rect::from_center_size(Pos2::new(c.x - 3.3, c.y), Vec2::new(bar_w, bar_h));
        let right = Rect::from_center_size(Pos2::new(c.x + 3.3, c.y), Vec2::new(bar_w, bar_h));
        painter.rect_filled(left, CornerRadius::same(1), color);
        painter.rect_filled(right, CornerRadius::same(1), color);
    }
}

pub fn paint_icon_stop(painter: &egui::Painter, c: Pos2, color: Color32) {
    let r = Rect::from_center_size(c, Vec2::splat(10.0));
    painter.rect_filled(r, CornerRadius::same(2), color);
}

pub fn paint_icon_volume(
    painter: &egui::Painter,
    c: Pos2,
    muted: bool,
    volume: f64,
    color: Color32,
) {
    // Speaker cone
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 7.0, c.y - 3.0),
            Pos2::new(c.x - 3.5, c.y - 3.0),
            Pos2::new(c.x + 1.0, c.y - 6.5),
            Pos2::new(c.x + 1.0, c.y + 6.5),
            Pos2::new(c.x - 3.5, c.y + 3.0),
            Pos2::new(c.x - 7.0, c.y + 3.0),
        ],
        color,
        Stroke::NONE,
    ));

    if muted || volume <= 0.5 {
        let s = Stroke::new(1.8, LIVE_RED);
        painter.line_segment([Pos2::new(c.x + 3.5, c.y - 3.5), Pos2::new(c.x + 8.5, c.y + 3.5)], s);
        painter.line_segment([Pos2::new(c.x + 8.5, c.y - 3.5), Pos2::new(c.x + 3.5, c.y + 3.5)], s);
    } else {
        let s = Stroke::new(1.5, color);
        let arc1: Vec<Pos2> = (-4..=4)
            .map(|i| {
                let a = (i as f32 / 4.0) * 0.65;
                Pos2::new(c.x + 2.2 + a.cos() * 3.0, c.y + a.sin() * 3.8)
            })
            .collect();
        painter.add(Shape::line(arc1, s));

        if volume > 45.0 {
            let arc2: Vec<Pos2> = (-4..=4)
                .map(|i| {
                    let a = (i as f32 / 4.0) * 0.72;
                    Pos2::new(c.x + 2.8 + a.cos() * 5.6, c.y + a.sin() * 6.5)
                })
                .collect();
            painter.add(Shape::line(arc2, s));
        }
    }
}

pub fn paint_icon_fullscreen(
    painter: &egui::Painter,
    c: Pos2,
    is_fullscreen: bool,
    color: Color32,
) {
    let s = Stroke::new(1.7, color);
    let o = 6.5;
    let l = 4.0;
    if !is_fullscreen {
        // Expand outward corners
        // TL
        painter.line_segment([Pos2::new(c.x - o, c.y - o + l), Pos2::new(c.x - o, c.y - o)], s);
        painter.line_segment([Pos2::new(c.x - o, c.y - o), Pos2::new(c.x - o + l, c.y - o)], s);
        // TR
        painter.line_segment([Pos2::new(c.x + o - l, c.y - o), Pos2::new(c.x + o, c.y - o)], s);
        painter.line_segment([Pos2::new(c.x + o, c.y - o), Pos2::new(c.x + o, c.y - o + l)], s);
        // BR
        painter.line_segment([Pos2::new(c.x + o, c.y + o - l), Pos2::new(c.x + o, c.y + o)], s);
        painter.line_segment([Pos2::new(c.x + o, c.y + o), Pos2::new(c.x + o - l, c.y + o)], s);
        // BL
        painter.line_segment([Pos2::new(c.x - o + l, c.y + o), Pos2::new(c.x - o, c.y + o)], s);
        painter.line_segment([Pos2::new(c.x - o, c.y + o), Pos2::new(c.x - o, c.y + o - l)], s);
    } else {
        // Compress inward corners
        let i = 2.5;
        // TL
        painter.line_segment([Pos2::new(c.x - o, c.y - i), Pos2::new(c.x - i, c.y - i)], s);
        painter.line_segment([Pos2::new(c.x - i, c.y - i), Pos2::new(c.x - i, c.y - o)], s);
        // TR
        painter.line_segment([Pos2::new(c.x + i, c.y - o), Pos2::new(c.x + i, c.y - i)], s);
        painter.line_segment([Pos2::new(c.x + i, c.y - i), Pos2::new(c.x + o, c.y - i)], s);
        // BR
        painter.line_segment([Pos2::new(c.x + o, c.y + i), Pos2::new(c.x + i, c.y + i)], s);
        painter.line_segment([Pos2::new(c.x + i, c.y + i), Pos2::new(c.x + i, c.y + o)], s);
        // BL
        painter.line_segment([Pos2::new(c.x - i, c.y + o), Pos2::new(c.x - i, c.y + i)], s);
        painter.line_segment([Pos2::new(c.x - i, c.y + i), Pos2::new(c.x - o, c.y + i)], s);
    }
}

pub fn paint_icon_pin(painter: &egui::Painter, c: Pos2, pinned: bool, color: Color32) {
    if pinned {
        // Upright filled pushpin
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(c.x, c.y - 4.8), Vec2::new(8.0, 3.0)),
            CornerRadius::same(1),
            color,
        );
        painter.add(Shape::convex_polygon(
            vec![
                Pos2::new(c.x - 3.2, c.y - 3.3),
                Pos2::new(c.x + 3.2, c.y - 3.3),
                Pos2::new(c.x + 4.8, c.y + 2.0),
                Pos2::new(c.x - 4.8, c.y + 2.0),
            ],
            color,
            Stroke::NONE,
        ));
        painter.line_segment(
            [Pos2::new(c.x, c.y + 2.0), Pos2::new(c.x, c.y + 7.2)],
            Stroke::new(1.8, color),
        );
    } else {
        // Tilted outlined pushpin
        let s = Stroke::new(1.5, color);
        painter.line_segment(
            [Pos2::new(c.x - 1.0, c.y - 6.5), Pos2::new(c.x + 6.5, c.y + 1.0)],
            s,
        );
        painter.line_segment(
            [Pos2::new(c.x + 0.2, c.y - 5.3), Pos2::new(c.x - 3.2, c.y - 1.8)],
            s,
        );
        painter.line_segment(
            [Pos2::new(c.x + 5.3, c.y - 0.2), Pos2::new(c.x + 1.8, c.y + 3.2)],
            s,
        );
        painter.line_segment(
            [Pos2::new(c.x - 4.6, c.y - 0.4), Pos2::new(c.x + 0.4, c.y + 4.6)],
            s,
        );
        painter.line_segment(
            [Pos2::new(c.x - 2.1, c.y + 2.1), Pos2::new(c.x - 6.2, c.y + 6.2)],
            Stroke::new(1.7, color),
        );
    }
}

pub fn paint_icon_menu(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.7, color);
    for dy in [-5.0, 0.0, 5.0] {
        painter.line_segment([Pos2::new(c.x - 7.0, c.y + dy), Pos2::new(c.x + 7.0, c.y + dy)], s);
    }
}

pub fn paint_icon_gear(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.5, color);
    painter.circle_stroke(c, 3.0, s);
    painter.circle_stroke(c, 6.0, Stroke::new(1.2, with_alpha(color, 0.65)));
    for i in 0..8 {
        let ang = i as f32 * std::f32::consts::FRAC_PI_4;
        let inner = Pos2::new(c.x + ang.cos() * 5.2, c.y + ang.sin() * 5.2);
        let outer = Pos2::new(c.x + ang.cos() * 7.6, c.y + ang.sin() * 7.6);
        painter.line_segment([inner, outer], Stroke::new(1.9, color));
    }
}

pub fn paint_icon_theater(painter: &egui::Painter, c: Pos2, active: bool, color: Color32) {
    let rect = Rect::from_center_size(c, Vec2::new(15.0, 10.5));
    let stroke_col = if active { ACCENT } else { color };
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.6, stroke_col),
        StrokeKind::Inside,
    );
    if active {
        painter.rect_filled(rect.shrink(3.0), CornerRadius::same(1), with_alpha(ACCENT, 0.35));
    } else {
        let split_x = rect.right() - 4.0;
        painter.line_segment(
            [Pos2::new(split_x, rect.top() + 1.0), Pos2::new(split_x, rect.bottom() - 1.0)],
            Stroke::new(1.2, stroke_col),
        );
    }
}

pub fn paint_icon_mini_player(painter: &egui::Painter, c: Pos2, color: Color32) {
    let rect = Rect::from_center_size(c, Vec2::new(15.0, 10.5));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.6, color),
        StrokeKind::Inside,
    );
    let pip = Rect::from_min_max(
        Pos2::new(rect.right() - 7.0, rect.bottom() - 5.5),
        Pos2::new(rect.right() - 1.5, rect.bottom() - 1.5),
    );
    painter.rect_filled(pip, CornerRadius::same(1), color);
}

pub fn paint_icon_cinema(painter: &egui::Painter, c: Pos2, active: bool, color: Color32) {
    let rect = Rect::from_center_size(c, Vec2::new(16.0, 11.5));
    let stroke_col = if active { ACCENT } else { color };
    let fill = if active {
        with_alpha(ACCENT, 0.28)
    } else {
        Color32::TRANSPARENT
    };
    painter.rect(
        rect,
        CornerRadius::same(2),
        fill,
        Stroke::new(1.6, stroke_col),
        StrokeKind::Inside,
    );
    // Inner play-area corners signifying full in-window expansion
    let inner = rect.shrink2(Vec2::new(3.0, 2.5));
    let s = Stroke::new(1.4, stroke_col);
    let arm = 2.6;
    for (p, dx, dy) in [
        (inner.left_top(), 1.0, 1.0),
        (inner.right_top(), -1.0, 1.0),
        (inner.left_bottom(), 1.0, -1.0),
        (inner.right_bottom(), -1.0, -1.0),
    ] {
        painter.line_segment([p, Pos2::new(p.x + dx * arm, p.y)], s);
        painter.line_segment([p, Pos2::new(p.x, p.y + dy * arm)], s);
    }
}

pub fn paint_icon_download(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.7, color);
    painter.line_segment([Pos2::new(c.x, c.y - 6.0), Pos2::new(c.x, c.y + 2.5)], s);
    painter.line_segment([Pos2::new(c.x - 3.8, c.y - 1.0), Pos2::new(c.x, c.y + 2.8)], s);
    painter.line_segment([Pos2::new(c.x + 3.8, c.y - 1.0), Pos2::new(c.x, c.y + 2.8)], s);
    painter.line_segment([Pos2::new(c.x - 6.0, c.y + 6.0), Pos2::new(c.x + 6.0, c.y + 6.0)], s);
}

pub fn paint_icon_link(painter: &egui::Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6, color);
    painter.rect_stroke(
        Rect::from_center_size(Pos2::new(c.x - 3.2, c.y + 1.2), Vec2::new(7.4, 4.6)),
        CornerRadius::same(2),
        s,
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        Rect::from_center_size(Pos2::new(c.x + 3.2, c.y - 1.2), Vec2::new(7.4, 4.6)),
        CornerRadius::same(2),
        s,
        StrokeKind::Inside,
    );
}

pub fn paint_icon_chevron(painter: &egui::Painter, c: Pos2, expanded: bool, color: Color32) {
    let s = Stroke::new(1.7, color);
    if expanded {
        // Pointing up (^) when expanded — matches CHZZK sidebar
        painter.line_segment([Pos2::new(c.x - 4.5, c.y + 2.0), Pos2::new(c.x, c.y - 2.5)], s);
        painter.line_segment([Pos2::new(c.x, c.y - 2.5), Pos2::new(c.x + 4.5, c.y + 2.0)], s);
    } else {
        // Pointing down (v) when collapsed
        painter.line_segment([Pos2::new(c.x - 4.5, c.y - 2.0), Pos2::new(c.x, c.y + 2.5)], s);
        painter.line_segment([Pos2::new(c.x, c.y + 2.5), Pos2::new(c.x + 4.5, c.y - 2.0)], s);
    }
}

pub fn paint_icon_skip(painter: &egui::Painter, c: Pos2, forward: bool, color: Color32) {
    let dir = if forward { 1.0 } else { -1.0 };
    let pts = vec![
        Pos2::new(c.x - 3.5 * dir, c.y - 5.0),
        Pos2::new(c.x + 3.5 * dir, c.y),
        Pos2::new(c.x - 3.5 * dir, c.y + 5.0),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    painter.line_segment(
        [Pos2::new(c.x + 4.5 * dir, c.y - 4.5), Pos2::new(c.x + 4.5 * dir, c.y + 4.5)],
        Stroke::new(1.6, color),
    );
}

pub fn paint_verified_mark(painter: &egui::Painter, c: Pos2) {
    painter.circle_filled(c, 5.5, ACCENT);
    let s = Stroke::new(1.4, BG_APP);
    painter.line_segment([Pos2::new(c.x - 2.6, c.y + 0.1), Pos2::new(c.x - 0.6, c.y + 2.1)], s);
    painter.line_segment([Pos2::new(c.x - 0.6, c.y + 2.1), Pos2::new(c.x + 2.8, c.y - 1.9)], s);
}

// ============================================================================
// Banners & Skeletons
// ============================================================================

/// Prominent inline error banner with optional retry and dismiss actions.
pub fn error_banner(
    ui: &mut egui::Ui,
    id_salt: &str,
    message: &str,
    retry_label: Option<&str>,
    dismissible: bool,
) -> (bool, bool) {
    let mut retry = false;
    let mut dismiss = false;

    egui::Frame::new()
        .fill(danger_soft())
        .stroke(Stroke::new(1.0, with_alpha(DANGER, 0.35)))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
        .show(ui, |ui| {
            let dot_space = 16.0;
            let mut right_w = 0.0;
            if dismissible {
                right_w += 24.0;
            }
            if let Some(lbl) = retry_label {
                if dismissible {
                    right_w += SPACE_2;
                }
                right_w += measure_text(ui, lbl, bold_font(FONT_META)).x + 22.0;
            }
            let gap = if right_w > 0.0 { SPACE_2 } else { 0.0 };
            let text_w = (ui.available_width() - dot_space - right_w - gap).max(60.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.painter().circle_filled(
                    Pos2::new(ui.cursor().left() + 5.0, ui.cursor().center().y),
                    4.0,
                    DANGER,
                );
                ui.add_space(dot_space);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(text_w);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(message)
                                    .font(font(FONT_BODY))
                                    .color(TEXT_PRIMARY),
                            )
                            .wrap(),
                        );
                    },
                );
                if right_w > 0.0 {
                    ui.add_space(gap);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        if dismissible {
                            let r = icon_button(
                                ui,
                                ui.make_persistent_id((id_salt, "dismiss")),
                                Vec2::splat(24.0),
                                true,
                                None,
                                |p, c, col| paint_icon_close(p, c, 4.0, col),
                            );
                            if r.clicked() {
                                dismiss = true;
                            }
                        }
                        if let Some(lbl) = retry_label
                            && pill_button_sized(
                                ui,
                                ui.make_persistent_id((id_salt, "retry")),
                                lbl,
                                false,
                                true,
                                PillStyle::Danger,
                                26.0,
                                10.0,
                                FONT_META,
                            )
                            .clicked()
                        {
                            retry = true;
                        }
                    });
                }
            });
        });

    (retry, dismiss)
}

pub fn notice_banner(ui: &mut egui::Ui, id_salt: &str, message: &str) -> bool {
    let mut dismiss = false;
    egui::Frame::new()
        .fill(accent_soft())
        .stroke(Stroke::new(1.0, with_alpha(ACCENT, 0.30)))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(message)
                        .font(font(FONT_BODY))
                        .color(ACCENT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        ui.make_persistent_id((id_salt, "notice_close")),
                        Vec2::splat(22.0),
                        true,
                        None,
                        |p, c, col| paint_icon_close(p, c, 3.8, col),
                    )
                    .clicked()
                    {
                        dismiss = true;
                    }
                });
            });
        });
    dismiss
}

pub fn render_live_card_skeleton(ui: &mut egui::Ui, card_w: f32, thumb_h: f32) {
    let meta_h = 68.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(card_w, thumb_h + SPACE_2 + meta_h), Sense::hover());
    let thumb_rect = Rect::from_min_size(rect.min, Vec2::new(card_w, thumb_h));
    ui.painter()
        .rect_filled(thumb_rect, CornerRadius::same(RADIUS_CARD), BG_SURFACE);

    let av_center = Pos2::new(rect.left() + 16.0, thumb_rect.bottom() + SPACE_2 + 16.0);
    ui.painter().circle_filled(av_center, 16.0, BG_SURFACE);

    let text_x = rect.left() + 32.0 + SPACE_2;
    let text_w = (card_w - 40.0).max(40.0);
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(text_x, thumb_rect.bottom() + SPACE_2 + 2.0), Vec2::new(text_w * 0.88, 13.0)),
        CornerRadius::same(RADIUS_BADGE),
        BG_SURFACE,
    );
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(text_x, thumb_rect.bottom() + SPACE_2 + 21.0), Vec2::new(text_w * 0.56, 12.0)),
        CornerRadius::same(RADIUS_BADGE),
        BG_SURFACE,
    );
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(text_x, thumb_rect.bottom() + SPACE_2 + 39.0), Vec2::new(text_w * 0.4, 11.0)),
        CornerRadius::same(RADIUS_BADGE),
        BG_SURFACE,
    );
}

// ============================================================================
// Cards & Channel Chips (Borderless Surface Contrast + Animated Hover)
// ============================================================================

pub fn render_channel_chip(
    ui: &mut egui::Ui,
    ch: &ChannelDetail,
    thumbs: &mut ThumbnailCache,
    ctx: &egui::Context,
) -> bool {
    let ch_id = ch.channel_id.as_deref().unwrap_or("");
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let followers = ch.follower_count.unwrap_or(0);
    let is_open = ch.open_live == Some(true);

    let chip_id = ui.make_persistent_id(("channel_chip", ch_id, ch_name));
    let name_w = measure_text(ui, ch_name, bold_font(FONT_BODY)).x;
    let meta_text = format!("팔로워 {}", format_viewers(followers));
    let meta_w = measure_text(ui, &meta_text, font(FONT_META)).x;
    let live_extra = if is_open { 44.0 } else { 0.0 };
    let w = (12.0 + 38.0 + 10.0 + (name_w + live_extra).max(meta_w) + 14.0).clamp(180.0, 290.0);
    let h = 58.0;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hover_t = ctx.animate_bool(chip_id, resp.hovered());
    let bg = lerp_color(BG_SURFACE, BG_HOVER, hover_t);
    let stroke = if is_open {
        Stroke::new(1.0, lerp_color(with_alpha(ACCENT, 0.44), ACCENT, hover_t))
    } else if hover_t > 0.01 {
        Stroke::new(1.0, with_alpha(border_hairline(), hover_t))
    } else {
        Stroke::NONE
    };

    ui.painter()
        .rect(rect, CornerRadius::same(RADIUS_CARD), bg, stroke, StrokeKind::Inside);

    let av_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 19.0),
        Vec2::splat(38.0),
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

    let text_x = av_rect.right() + 10.0;
    let text_max_w = (rect.right() - text_x - 10.0).max(40.0);
    let mut name_job = LayoutJob::single_section(
        ch_name.to_owned(),
        TextFormat {
            font_id: bold_font(FONT_BODY),
            color: TEXT_PRIMARY,
            ..Default::default()
        },
    );
    name_job.wrap = TextWrapping {
        max_width: (text_max_w - live_extra).max(30.0),
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let name_galley = ui.painter().layout_job(name_job);
    let name_pos = Pos2::new(text_x, rect.top() + 11.0);
    ui.painter().galley(name_pos, name_galley.clone(), TEXT_PRIMARY);

    if is_open {
        paint_badge(
            ui.painter(),
            Pos2::new(name_pos.x + name_galley.size().x + 6.0, name_pos.y + 1.0),
            "LIVE",
            bold_font(FONT_META),
            LIVE_RED,
            Color32::WHITE,
            5.0,
            17.0,
            RADIUS_BADGE,
        );
    }

    ui.painter().text(
        Pos2::new(text_x, rect.bottom() - 12.0),
        Align2::LEFT_BOTTOM,
        meta_text,
        font(FONT_META),
        TEXT_SECONDARY,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[allow(clippy::too_many_arguments)]
pub fn render_live_card(
    ui: &mut egui::Ui,
    live: &LiveSummary,
    card_w: f32,
    thumb_h: f32,
    current_channel_id: Option<&str>,
    thumbs: &mut ThumbnailCache,
    ctx: &egui::Context,
) -> Option<CardAction> {
    let ch = live.channel.as_ref()?;
    let ch_id = ch.channel_id.as_ref()?;
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let title = live.live_title.as_deref().unwrap_or("제목 없음");
    let cat = live.live_category_value.as_deref().unwrap_or("");
    let viewers = live.concurrent_user_count.unwrap_or(0);
    let adult = live.adult == Some(true);
    let is_active = current_channel_id == Some(ch_id.as_str());

    // Fixed consistent card height: 16:9 thumb + 10px gap + 74px fixed meta block
    let meta_h = 74.0;
    let total_h = thumb_h + 10.0 + meta_h;
    let card_id = ui.make_persistent_id(("live_card", ch_id));
    let mut channel_clicked = false;
    let mut card_clicked = false;

    ui.push_id(ch_id.as_str(), |ui| {
        let (card_rect, _) = ui.allocate_exact_size(Vec2::new(card_w, total_h), Sense::hover());
        let thumb_rect = Rect::from_min_size(card_rect.min, Vec2::new(card_w, thumb_h));

        // Thumbnail interaction & hover animation
        let thumb_resp = ui
            .interact(thumb_rect, card_id.with("thumb"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hovered_card = ui.rect_contains_pointer(card_rect);
        let hover_t = ctx.animate_bool(card_id.with("hov"), hovered_card);

        if let Some(thumb_url) = live.thumbnail_url(480)
            && let Some(tex) = thumbs.get_or_request(&thumb_url, ctx)
        {
            egui::Image::new(tex)
                .fit_to_exact_size(thumb_rect.size())
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .paint_at(ui, thumb_rect);
        } else {
            ui.painter()
                .rect_filled(thumb_rect, CornerRadius::same(RADIUS_CARD), BG_SURFACE);
        }

        // Subtle brightness lift + bottom scrim on thumbnail
        if hover_t > 0.01 {
            ui.painter().rect_filled(
                thumb_rect,
                CornerRadius::same(RADIUS_CARD),
                with_alpha(Color32::WHITE, 0.055 * hover_t),
            );
        }
        paint_bottom_scrim(ui.painter(), thumb_rect, 34.0, RADIUS_CARD as f32, 200);

        // Hover / Active 1.5px ACCENT ring around thumbnail
        if is_active || hover_t > 0.01 {
            let ring_alpha = if is_active { 1.0 } else { hover_t * 0.9 };
            ui.painter().rect_stroke(
                thumb_rect,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(1.5, with_alpha(ACCENT, ring_alpha)),
                StrokeKind::Inside,
            );
        }

        // Top-left combined CHZZK-style LIVE | viewer badge + optional uptime pill
        let live_rect = paint_badge(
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
        let viewer_rect = paint_badge(
            ui.painter(),
            Pos2::new(live_rect.right() + SPACE_1, thumb_rect.top() + SPACE_2),
            &format_viewers(viewers),
            font(FONT_META),
            bg_overlay(),
            TEXT_PRIMARY,
            6.0,
            20.0,
            RADIUS_BADGE,
        );

        if let Some(uptime) = live.open_date.as_deref().and_then(format_uptime_short) {
            let right_limit = if adult {
                thumb_rect.right() - SPACE_2 - measure_badge_width(ui, "19", bold_font(FONT_META), 5.0) - SPACE_1
            } else {
                thumb_rect.right() - SPACE_2
            };
            let up_w = measure_badge_width(ui, &uptime, font(FONT_META), 6.0);
            if viewer_rect.right() + SPACE_1 + up_w <= right_limit {
                paint_badge(
                    ui.painter(),
                    Pos2::new(viewer_rect.right() + SPACE_1, thumb_rect.top() + SPACE_2),
                    &uptime,
                    font(FONT_META),
                    bg_overlay(),
                    TEXT_SECONDARY,
                    6.0,
                    20.0,
                    RADIUS_BADGE,
                );
            }
        }

        if adult {
            paint_badge_right_aligned(
                ui.painter(),
                Pos2::new(thumb_rect.right() - SPACE_2, thumb_rect.top() + SPACE_2),
                "19",
                bold_font(FONT_META),
                with_alpha(LIVE_RED, 0.92),
                Color32::WHITE,
                5.0,
                20.0,
                RADIUS_BADGE,
            );
        }

        if thumb_resp.clicked() {
            card_clicked = true;
        }

        // Meta area below thumbnail
        let meta_top = thumb_rect.bottom() + 10.0;
        let av_rect = Rect::from_min_size(Pos2::new(card_rect.left(), meta_top + 2.0), Vec2::splat(32.0));
        let av_resp = ui
            .interact(av_rect, card_id.with("avatar"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let av_ring = if av_resp.hovered() {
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
        if av_resp.clicked() {
            channel_clicked = true;
        }

        let text_x = av_rect.right() + SPACE_2 + 2.0;
        let text_w = (card_rect.right() - text_x).max(40.0);

        // Title (fixed 2-line box height = 36px)
        let title_rect = Rect::from_min_size(Pos2::new(text_x, meta_top), Vec2::new(text_w, 36.0));
        let title_resp = ui
            .interact(title_rect, card_id.with("title"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        paint_two_line_text(
            ui,
            title_rect,
            title,
            bold_font(FONT_CARD_TITLE),
            lerp_color(TEXT_PRIMARY, Color32::WHITE, hover_t),
        );
        if title_resp.clicked() {
            card_clicked = true;
        }

        // Streamer name (12.5px, clickable -> Channel)
        let name_rect = Rect::from_min_size(
            Pos2::new(text_x, title_rect.bottom() + 2.0),
            Vec2::new(text_w, 17.0),
        );
        let name_resp = ui
            .interact(name_rect, card_id.with("ch_name"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let name_col = if name_resp.hovered() {
            ACCENT
        } else {
            TEXT_SECONDARY
        };
        let mut name_job = LayoutJob::single_section(
            ch_name.to_owned(),
            TextFormat {
                font_id: font(12.5),
                color: name_col,
                ..Default::default()
            },
        );
        name_job.wrap = TextWrapping {
            max_width: text_w,
            max_rows: 1,
            overflow_character: Some('…'),
            ..Default::default()
        };
        let name_galley = ui.painter().layout_job(name_job);
        let name_w_drawn = name_galley.size().x;
        ui.painter().galley(name_rect.min, name_galley, name_col);
        if ch.verified_mark == Some(true) && name_w_drawn + 16.0 < text_w {
            paint_verified_mark(
                ui.painter(),
                Pos2::new(name_rect.left() + name_w_drawn + 9.0, name_rect.center().y),
            );
        }
        if name_resp.clicked() {
            channel_clicked = true;
        }

        // Category line (12.0px, mint ACCENT matching real CHZZK)
        if !cat.is_empty() {
            let cat_rect = Rect::from_min_size(
                Pos2::new(text_x, name_rect.bottom() + 1.0),
                Vec2::new(text_w, 16.0),
            );
            let mut cat_job = LayoutJob::single_section(
                cat.to_owned(),
                TextFormat {
                    font_id: bold_font(FONT_META),
                    color: with_alpha(ACCENT, 0.90),
                    ..Default::default()
                },
            );
            cat_job.wrap = TextWrapping {
                max_width: text_w,
                max_rows: 1,
                overflow_character: Some('…'),
                ..Default::default()
            };
            let cat_galley = ui.painter().layout_job(cat_job);
            ui.painter().galley(cat_rect.min, cat_galley, ACCENT);
        }
    });

    if channel_clicked {
        Some(CardAction::OpenChannel(ch_id.clone()))
    } else if card_clicked {
        Some(CardAction::Play(ch_id.clone()))
    } else {
        None
    }
}

/// Renders a CHZZK-style Home Bento card with info overlaid on the bottom scrim.
#[allow(clippy::too_many_arguments)]
pub fn render_hero_bento_card(
    ui: &mut egui::Ui,
    live: &LiveSummary,
    rect: Rect,
    is_large: bool,
    current_channel_id: Option<&str>,
    thumbs: &mut ThumbnailCache,
    ctx: &egui::Context,
) -> Option<CardAction> {
    let ch = live.channel.as_ref()?;
    let ch_id = ch.channel_id.as_ref()?;
    let ch_name = ch.channel_name.as_deref().unwrap_or("Unknown");
    let title = live.live_title.as_deref().unwrap_or("제목 없음");
    let cat = live.live_category_value.as_deref().unwrap_or("");
    let viewers = live.concurrent_user_count.unwrap_or(0);
    let adult = live.adult == Some(true);
    let is_active = current_channel_id == Some(ch_id.as_str());

    let card_id = ui.make_persistent_id(("hero_bento", ch_id));
    let thumb_resp = ui
        .interact(rect, card_id.with("thumb"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover_t = ctx.animate_bool(card_id.with("hov"), ui.rect_contains_pointer(rect));

    let thumb_size = if is_large { 720 } else { 480 };
    if let Some(url) = live.thumbnail_url(thumb_size)
        && let Some(tex) = thumbs.get_or_request(&url, ctx)
    {
        egui::Image::new(tex)
            .fit_to_exact_size(rect.size())
            .corner_radius(CornerRadius::same(RADIUS_CARD))
            .paint_at(ui, rect);
    } else {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_CARD), BG_SURFACE);
    }

    if hover_t > 0.01 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(RADIUS_CARD),
            with_alpha(Color32::WHITE, 0.05 * hover_t),
        );
    }
    paint_bottom_scrim(
        ui.painter(),
        rect,
        if is_large { 104.0 } else { 82.0 },
        RADIUS_CARD as f32,
        228,
    );

    if is_active || hover_t > 0.01 {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CARD),
            Stroke::new(1.5, with_alpha(ACCENT, if is_active { 1.0 } else { hover_t * 0.9 })),
            StrokeKind::Inside,
        );
    }

    let live_rect = paint_badge(
        ui.painter(),
        Pos2::new(rect.left() + SPACE_2, rect.top() + SPACE_2),
        "LIVE",
        bold_font(FONT_META),
        LIVE_RED,
        Color32::WHITE,
        6.0,
        20.0,
        RADIUS_BADGE,
    );
    let v_rect = paint_badge(
        ui.painter(),
        Pos2::new(live_rect.right() + SPACE_1, rect.top() + SPACE_2),
        &format_viewers(viewers),
        font(FONT_META),
        bg_overlay(),
        TEXT_PRIMARY,
        6.0,
        20.0,
        RADIUS_BADGE,
    );
    if (is_large || rect.width() >= 300.0)
        && let Some(uptime) = live.open_date.as_deref().and_then(format_uptime_short)
    {
        let right_limit = if adult {
            rect.right() - SPACE_2 - measure_badge_width(ui, "19", bold_font(FONT_META), 5.0) - SPACE_1
        } else {
            rect.right() - SPACE_2
        };
        let up_w = measure_badge_width(ui, &uptime, font(FONT_META), 6.0);
        if v_rect.right() + SPACE_1 + up_w <= right_limit {
            paint_badge(
                ui.painter(),
                Pos2::new(v_rect.right() + SPACE_1, rect.top() + SPACE_2),
                &uptime,
                font(FONT_META),
                bg_overlay(),
                TEXT_SECONDARY,
                6.0,
                20.0,
                RADIUS_BADGE,
            );
        }
    }
    if adult {
        paint_badge_right_aligned(
            ui.painter(),
            Pos2::new(rect.right() - SPACE_2, rect.top() + SPACE_2),
            "19",
            bold_font(FONT_META),
            with_alpha(LIVE_RED, 0.92),
            Color32::WHITE,
            5.0,
            20.0,
            RADIUS_BADGE,
        );
    }

    // Bottom overlay metadata: circular avatar + title + streamer name + mint category
    let av_sz = if is_large { 40.0 } else { 32.0 };
    let pad = if is_large { 14.0 } else { 10.0 };
    let av_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad, rect.bottom() - pad - av_sz),
        Vec2::splat(av_sz),
    );
    let av_resp = ui
        .interact(av_rect, card_id.with("av"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("채널 보기 (VOD)");
    paint_circular_avatar(
        ui,
        av_rect,
        ch.channel_image_url.as_deref(),
        ch_name,
        thumbs,
        ctx,
        av_resp.hovered().then(|| Stroke::new(1.5, ACCENT)),
    );

    let text_x = av_rect.right() + SPACE_2;
    let text_w = (rect.right() - pad - text_x).max(40.0);
    let title_font = if is_large { 16.0 } else { FONT_CARD_TITLE };
    let mut title_job = LayoutJob::single_section(
        title.to_owned(),
        TextFormat {
            font_id: bold_font(title_font),
            color: TEXT_PRIMARY,
            ..Default::default()
        },
    );
    title_job.wrap = TextWrapping {
        max_width: text_w,
        max_rows: 1,
        overflow_character: Some('…'),
        ..Default::default()
    };
    let title_galley = ui.painter().layout_job(title_job);
    ui.painter().galley(
        Pos2::new(text_x, av_rect.top() + if is_large { 1.0 } else { -1.0 }),
        title_galley,
        TEXT_PRIMARY,
    );

    let sub_y = av_rect.bottom() - 16.0;
    let name_galley = ui.painter().layout_no_wrap(
        ch_name.to_owned(),
        font(FONT_META),
        TEXT_SECONDARY,
    );
    let name_w = name_galley.size().x.min(text_w * 0.6);
    let name_rect = Rect::from_min_size(Pos2::new(text_x, sub_y), Vec2::new(name_w, 16.0));
    let name_resp = ui
        .interact(name_rect, card_id.with("name"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("채널 보기 (VOD)");
    let name_col = if name_resp.hovered() {
        ACCENT
    } else {
        TEXT_SECONDARY
    };
    ui.painter()
        .with_clip_rect(name_rect)
        .galley(Pos2::new(text_x, sub_y), name_galley, name_col);
    let mut cx = text_x + name_w + 5.0;
    if ch.verified_mark == Some(true) && cx + 12.0 < rect.right() - pad {
        paint_verified_mark(ui.painter(), Pos2::new(cx + 4.0, sub_y + 7.5));
        cx += 13.0;
    }
    if !cat.is_empty() && cx + 30.0 < rect.right() - pad {
        let mut cat_job = LayoutJob::single_section(
            format!("·  {cat}"),
            TextFormat {
                font_id: bold_font(FONT_META),
                color: ACCENT,
                ..Default::default()
            },
        );
        cat_job.wrap = TextWrapping {
            max_width: (rect.right() - pad - cx).max(20.0),
            max_rows: 1,
            overflow_character: Some('…'),
            ..Default::default()
        };
        let cat_galley = ui.painter().layout_job(cat_job);
        ui.painter().galley(Pos2::new(cx, sub_y), cat_galley, ACCENT);
    }

    if av_resp.clicked() || name_resp.clicked() {
        Some(CardAction::OpenChannel(ch_id.clone()))
    } else if thumb_resp.clicked() {
        Some(CardAction::Play(ch_id.clone()))
    } else {
        None
    }
}

pub fn render_vod_card(
    ui: &mut egui::Ui,
    vid: &VideoSummary,
    card_w: f32,
    thumb_h: f32,
    thumbs: &mut ThumbnailCache,
    ctx: &egui::Context,
) -> bool {
    let title = vid.video_title.as_deref().unwrap_or("제목 없음");
    let views = vid.read_count.unwrap_or(0);
    let dur_text = format_duration(vid.duration.unwrap_or(0));
    let date_short = vid
        .publish_date
        .as_deref()
        .and_then(|d| d.split(' ').next())
        .unwrap_or("");

    let meta_h = 56.0;
    let total_h = thumb_h + SPACE_2 + meta_h;
    let vod_id = ui.make_persistent_id(("vod_card", vid.video_no.unwrap_or(0), title));

    let (card_rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, total_h), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hover_t = ctx.animate_bool(vod_id, resp.hovered());

    let thumb_rect = Rect::from_min_size(card_rect.min, Vec2::new(card_w, thumb_h));
    if let Some(url) = vid.thumbnail_image_url.as_deref()
        && !url.is_empty()
        && let Some(tex) = thumbs.get_or_request(url, ctx)
    {
        egui::Image::new(tex)
            .fit_to_exact_size(thumb_rect.size())
            .corner_radius(CornerRadius::same(RADIUS_CARD))
            .paint_at(ui, thumb_rect);
    } else {
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(RADIUS_CARD), BG_SURFACE);
    }

    paint_bottom_scrim(ui.painter(), thumb_rect, 30.0, RADIUS_CARD as f32, 190);
    if hover_t > 0.01 {
        ui.painter().rect_stroke(
            thumb_rect,
            CornerRadius::same(RADIUS_CARD),
            Stroke::new(1.5, with_alpha(ACCENT, hover_t * 0.9)),
            StrokeKind::Inside,
        );
    }

    if !dur_text.is_empty() {
        paint_badge_right_aligned(
            ui.painter(),
            Pos2::new(thumb_rect.right() - SPACE_2, thumb_rect.bottom() - 26.0),
            &dur_text,
            font(FONT_META),
            bg_overlay(),
            TEXT_PRIMARY,
            6.0,
            19.0,
            RADIUS_BADGE,
        );
    }

    let title_rect = Rect::from_min_size(
        Pos2::new(card_rect.left(), thumb_rect.bottom() + SPACE_2),
        Vec2::new(card_w, 36.0),
    );
    paint_two_line_text(ui, title_rect, title, bold_font(FONT_CARD_TITLE), TEXT_PRIMARY);

    let meta_str = if date_short.is_empty() {
        format!("조회 {}", format_viewers(views))
    } else {
        format!("조회 {} · {date_short}", format_viewers(views))
    };
    ui.painter().text(
        Pos2::new(card_rect.left(), title_rect.bottom() + 2.0),
        Align2::LEFT_TOP,
        meta_str,
        font(FONT_META),
        TEXT_MUTED,
    );

    resp.clicked()
}

/// Keeps `BG_PANEL` background clear of unused warning if needed.
#[allow(dead_code)]
fn _keep_imports() {
    let _ = (BG_PANEL, SPACE_1, SPACE_3);
}
