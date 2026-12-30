use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke,
    TextStyle, Vec2,
};

// ============================================================================
// Color Palette (Matched to real CHZZK dark charcoal web theme)
// ============================================================================

pub const BG_APP: Color32 = Color32::from_rgb(20, 21, 23); // #141517
pub const BG_PANEL: Color32 = Color32::from_rgb(20, 21, 23); // #141517
pub const BG_SURFACE: Color32 = Color32::from_rgb(33, 34, 36); // #212224
pub const BG_HOVER: Color32 = Color32::from_rgb(46, 48, 51); // #2E3033
#[inline]
pub fn scrim_color(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(SCRIM_RGB.0, SCRIM_RGB.1, SCRIM_RGB.2, alpha)
}
#[inline]
pub fn bg_overlay() -> Color32 {
    scrim_color(215)
}
#[inline]
pub fn border_hairline() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 20)
}

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 240, 242); // #EEF0F2
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(165, 169, 175); // #A5A9AF
pub const TEXT_MUTED: Color32 = Color32::from_rgb(112, 117, 124); // #70757C

pub const ACCENT: Color32 = Color32::from_rgb(0, 255, 163); // #00FFA3
pub const LIVE_RED: Color32 = Color32::from_rgb(224, 32, 32); // #E02020
pub const DANGER: Color32 = Color32::from_rgb(255, 92, 108); // #FF5C6C
pub const WARNING: Color32 = Color32::from_rgb(250, 204, 128); // #FACC80
pub const SCRIM_RGB: (u8, u8, u8) = (12, 13, 15);

#[inline]
pub fn accent_soft() -> Color32 {
    Color32::from_rgba_unmultiplied(0, 255, 163, 32)
}
#[inline]
pub fn danger_soft() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 92, 108, 28)
}

// ============================================================================
// Typography Scale (Minimum 12.0px — no .small()!)
// ============================================================================

pub const FONT_PAGE_TITLE: f32 = 22.0;
pub const FONT_SECTION_TITLE: f32 = 16.5;
pub const FONT_CARD_TITLE: f32 = 13.5;
pub const FONT_BODY: f32 = 13.0;
pub const FONT_META: f32 = 12.0;

// ============================================================================
// Spacing & Radius Scale (4px Grid)
// ============================================================================

#[allow(dead_code)]
pub const SPACE_1: f32 = 4.0;
#[allow(dead_code)]
pub const SPACE_2: f32 = 8.0;
#[allow(dead_code)]
pub const SPACE_3: f32 = 12.0;
#[allow(dead_code)]
pub const SPACE_4: f32 = 16.0;
#[allow(dead_code)]
pub const SPACE_6: f32 = 24.0;
#[allow(dead_code)]
pub const SPACE_8: f32 = 32.0;

pub const RADIUS_BADGE: u8 = 5;
pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_CARD: u8 = 10;
pub const RADIUS_CARD_LG: u8 = 12;

pub const TOP_BAR_HEIGHT: f32 = 58.0;
pub const SIDEBAR_WIDTH: f32 = 240.0;
pub const SIDEBAR_MINI_WIDTH: f32 = 64.0;

// ============================================================================
// Font & Color Helpers
// ============================================================================

pub fn font(size: f32) -> FontId {
    FontId::new(size.max(FONT_META), FontFamily::Proportional)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size.max(FONT_META), FontFamily::Name("bold".into()))
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn with_alpha(c: Color32, factor: f32) -> Color32 {
    c.gamma_multiply(factor.clamp(0.0, 1.0))
}

pub fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_APP;
    visuals.faint_bg_color = BG_SURFACE;

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = BG_HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::NONE;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_CONTROL);

    visuals.selection.bg_fill = accent_soft();
    visuals.selection.stroke = Stroke::new(1.5, ACCENT);
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    };
    visuals.window_stroke = Stroke::new(1.0, border_hairline());
    visuals.window_corner_radius = CornerRadius::same(RADIUS_CARD);

    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::splat(SPACE_2);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(36.0, 28.0);

    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating_width = 2.0;
    style.spacing.scroll.floating_allocated_width = 0.0;
    style.spacing.scroll.handle_min_length = 24.0;
    style.spacing.scroll.dormant_background_opacity = 0.0;
    style.spacing.scroll.active_background_opacity = 0.12;
    style.spacing.scroll.dormant_handle_opacity = 0.28;

    let mut text_styles: BTreeMap<TextStyle, FontId> = BTreeMap::new();
    text_styles.insert(TextStyle::Small, font(FONT_META));
    text_styles.insert(TextStyle::Body, font(FONT_BODY));
    text_styles.insert(TextStyle::Button, font(FONT_BODY));
    text_styles.insert(TextStyle::Heading, bold_font(18.0));
    text_styles.insert(TextStyle::Monospace, FontId::monospace(FONT_META));
    style.text_styles = text_styles;

    ctx.set_global_style(style);
}

pub fn install_korean_font(ctx: &egui::Context) {
    let regular_candidates = [
        r"assets\fonts\Pretendard-Regular.ttf",
        r"assets\fonts\NotoSansKR-Regular.ttf",
        r"C:\Windows\Fonts\Pretendard-Regular.ttf",
        r"C:\Windows\Fonts\NotoSansKR-Regular.ttf",
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\gulim.ttc",
    ];
    let bold_candidates = [
        r"assets\fonts\Pretendard-Bold.ttf",
        r"assets\fonts\Pretendard-SemiBold.ttf",
        r"assets\fonts\NotoSansKR-Bold.ttf",
        r"C:\Windows\Fonts\Pretendard-Bold.ttf",
        r"C:\Windows\Fonts\Pretendard-SemiBold.ttf",
        r"C:\Windows\Fonts\NotoSansKR-Bold.ttf",
        r"C:\Windows\Fonts\malgunbd.ttf",
    ];

    let mut fonts = FontDefinitions::default();

    let mut has_regular = false;
    for path in regular_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("korean".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "korean".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("korean".to_owned());
            has_regular = true;
            break;
        }
    }

    let mut bold_chain: Vec<String> = Vec::new();
    for path in bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "korean_bold".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            bold_chain.push("korean_bold".to_owned());
            break;
        }
    }
    if has_regular {
        bold_chain.push("korean".to_owned());
    }
    if let Some(prop_defaults) = fonts.families.get(&FontFamily::Proportional).cloned() {
        for name in prop_defaults {
            if !bold_chain.contains(&name) {
                bold_chain.push(name);
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_chain);

    ctx.set_fonts(fonts);
}

// ============================================================================
// Formatting Helpers
// ============================================================================

pub fn format_duration(total_secs: u64) -> String {
    if total_secs == 0 {
        return String::new();
    }
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_time_clock(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn format_viewers(count: u64) -> String {
    if count >= 10_000 {
        format!("{:.1}만명", count as f64 / 10_000.0)
    } else {
        format!("{count}명")
    }
}

/// Parses `"YYYY-MM-DD HH:MM:SS"` (KST, UTC+9) into elapsed seconds from start until now.
pub fn elapsed_secs_from_kst(open_date: &str) -> Option<u64> {
    let start_epoch = parse_kst_datetime_epoch(open_date)?;
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    if now_epoch >= start_epoch {
        Some((now_epoch - start_epoch) as u64)
    } else {
        Some(0)
    }
}

pub fn format_uptime_short(open_date: &str) -> Option<String> {
    let secs = elapsed_secs_from_kst(open_date)?;
    let total_mins = secs / 60;
    let h = total_mins / 60;
    let m = total_mins % 60;
    if h > 0 {
        Some(format!("{h}시간 {m}분째"))
    } else if total_mins > 0 {
        Some(format!("{total_mins}분째"))
    } else {
        Some("방금 시작".to_string())
    }
}

pub fn format_uptime_full(open_date: &str) -> Option<String> {
    let secs = elapsed_secs_from_kst(open_date)?;
    let total_mins = secs / 60;
    let h = total_mins / 60;
    let m = total_mins % 60;
    if h > 0 {
        Some(format!("{h}시간 {m}분째 방송 중"))
    } else if total_mins > 0 {
        Some(format!("{total_mins}분째 방송 중"))
    } else {
        Some("방금 방송 시작".to_string())
    }
}

fn parse_kst_datetime_epoch(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date_part, time_part) = s.split_once([' ', 'T'])?;
    let mut dp = date_part.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next()?.parse().ok()?;
    let d: i64 = dp.next()?.parse().ok()?;

    let time_clean = time_part.split(['.', '+', 'Z']).next().unwrap_or(time_part);
    let mut tp = time_clean.split(':');
    let hh: i64 = tp.next()?.parse().ok()?;
    let mm: i64 = tp.next()?.parse().ok()?;
    let ss: i64 = tp.next().unwrap_or("0").parse().ok()?;

    // Howard Hinnant's days_from_civil algorithm (1970-01-01 = day 0)
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    let kst_secs = days * 86400 + hh * 3600 + mm * 60 + ss;
    Some(kst_secs - 9 * 3600)
}

#[cfg(test)]
mod tests {
    use super::parse_kst_datetime_epoch;

    #[test]
    fn parses_kst_datetime_to_utc_epoch() {
        // 1970-01-01 09:00:00 KST == Unix epoch 0
        assert_eq!(parse_kst_datetime_epoch("1970-01-01 09:00:00"), Some(0));
        // 2026-12-17 18:30:46 KST == 2026-12-17 09:30:46 UTC
        let a = parse_kst_datetime_epoch("2026-12-17 18:30:46").unwrap();
        let b = parse_kst_datetime_epoch("2026-12-17 19:30:46").unwrap();
        assert_eq!(b - a, 3600);
    }
}
