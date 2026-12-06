//! Design tokens and global egui style for the "dark fantasy / gold" look.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2,
};

// ── Surfaces ────────────────────────────────────────────────────────────────
pub const BG: Color32 = Color32::from_rgb(0x0E, 0x10, 0x15);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x12, 0x14, 0x1B);
pub const SURFACE: Color32 = Color32::from_rgb(0x16, 0x19, 0x21);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x1D, 0x21, 0x2C);
pub const SURFACE_SEL: Color32 = Color32::from_rgb(0x25, 0x24, 0x22);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x2B, 0x3A);
pub const BORDER_HI: Color32 = Color32::from_rgb(0x36, 0x3D, 0x52);

// ── Text ────────────────────────────────────────────────────────────────────
pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xE9, 0xF0);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9A, 0xA3, 0xB5);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5E, 0x66, 0x78);

// ── Accents / semantics ─────────────────────────────────────────────────────
pub const GOLD: Color32 = Color32::from_rgb(0xE8, 0xBE, 0x6A);
pub const GREEN: Color32 = Color32::from_rgb(0x5F, 0xD3, 0x8D);
pub const BLUE: Color32 = Color32::from_rgb(0x6F, 0xB2, 0xF2);
pub const RED: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x6A);
pub const AMBER: Color32 = Color32::from_rgb(0xF0, 0xA8, 0x58);
pub const VIOLET: Color32 = Color32::from_rgb(0xA9, 0x8B, 0xF0);
pub const TEAL: Color32 = Color32::from_rgb(0x6C, 0xD6, 0xC4);
pub const PINK: Color32 = Color32::from_rgb(0xE5, 0x8C, 0xD8);

/// Prices: what a shop *sells* for.
pub const SELL: Color32 = GOLD;
/// Prices: what a shop *pays* (buy order).
pub const BUY: Color32 = GREEN;

// ── Type scale ──────────────────────────────────────────────────────────────
pub const SIZE_DISPLAY: f32 = 22.0;
pub const SIZE_TITLE: f32 = 16.0;
pub const SIZE_BODY: f32 = 13.5;
pub const SIZE_SMALL: f32 = 11.5;
pub const SIZE_MONO: f32 = 12.5;

pub const RADIUS_CARD: u8 = 10;
pub const RADIUS_CTRL: u8 = 6;

/// Linear mix of two colors (t = 0 → a, t = 1 → b).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Translucent tint of an accent, used for pill/chip backgrounds.
pub fn tint(c: Color32, strength: f32) -> Color32 {
    mix(SURFACE, c, strength)
}

/// Shared stat / attribute color language (STR red, DEX green, INT blue, CON amber…).
pub fn stat_color(name: &str) -> Color32 {
    match name {
        "CON" | "con" => AMBER,
        "STR" | "str" => Color32::from_rgb(0xEA, 0x7A, 0x6E),
        "DEX" | "dex" => GREEN,
        "INT" | "int" => BLUE,
        "MIN.DAM" | "MAX.DAM" | "ABS" | "dmg" => Color32::from_rgb(0xF2, 0xA3, 0x73),
        "CHTH" | "AC" | "combat" => Color32::from_rgb(0xD8, 0xC8, 0x92),
        "CHTC" | "MIN.MAG.DAM" | "MAX.MAG.DAM" | "magic" => VIOLET,
        "HP" | "HP REGEN" | "hp" => Color32::from_rgb(0xEB, 0x74, 0x74),
        "MP" | "MP REGEN" | "mp" => Color32::from_rgb(0x74, 0xAF, 0xF5),
        "Fire resist" | "fire" => Color32::from_rgb(0xF5, 0x82, 0x5F),
        "Cold resist" | "cold" => Color32::from_rgb(0x7D, 0xD2, 0xF5),
        "Lightning resist" | "light" => Color32::from_rgb(0xF5, 0xE1, 0x6E),
        "special" => PINK,
        _ => TEXT,
    }
}

pub fn durability_color(pct: f32) -> Color32 {
    if pct >= 80.0 {
        GREEN
    } else if pct >= 40.0 {
        GOLD
    } else {
        RED
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, FontId::new(SIZE_DISPLAY, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(SIZE_BODY, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(SIZE_SMALL, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(SIZE_MONO, FontFamily::Monospace)),
        ]
        .into();

        let sp = &mut s.spacing;
        sp.item_spacing = Vec2::new(8.0, 6.0);
        sp.button_padding = Vec2::new(10.0, 4.0);
        sp.interact_size = Vec2::new(36.0, 24.0);
        sp.window_margin = Margin::same(12);
        sp.menu_margin = Margin::same(6);
        sp.indent = 16.0;
        sp.scroll.bar_width = 8.0;
        sp.scroll.floating = true;

        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0_f32, BORDER_HI);
        v.window_corner_radius = CornerRadius::same(RADIUS_CARD);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(100),
        };
        v.faint_bg_color = Color32::from_rgb(0x1A, 0x1D, 0x26); // table stripes
        v.extreme_bg_color = Color32::from_rgb(0x0B, 0x0D, 0x12); // text edits
        v.code_bg_color = SURFACE_HI;
        v.hyperlink_color = BLUE;
        v.warn_fg_color = AMBER;
        v.error_fg_color = RED;
        v.selection.bg_fill = mix(SURFACE, GOLD, 0.35);
        v.selection.stroke = Stroke::new(1.0_f32, GOLD);
        v.striped = true;
        v.collapsing_header_frame = false;
        v.indent_has_left_vline = false;
        v.slider_trailing_fill = true;

        let r = CornerRadius::same(RADIUS_CTRL);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = SURFACE;
        w.noninteractive.weak_bg_fill = SURFACE;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
        w.noninteractive.corner_radius = r;

        w.inactive.bg_fill = SURFACE_HI;
        w.inactive.weak_bg_fill = SURFACE_HI;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.inactive.corner_radius = r;

        w.hovered.bg_fill = Color32::from_rgb(0x25, 0x2A, 0x38);
        w.hovered.weak_bg_fill = Color32::from_rgb(0x25, 0x2A, 0x38);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(BORDER_HI, GOLD, 0.45));
        w.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = Color32::from_rgb(0x2C, 0x30, 0x3E);
        w.active.weak_bg_fill = Color32::from_rgb(0x2C, 0x30, 0x3E);
        w.active.bg_stroke = Stroke::new(1.0_f32, GOLD);
        w.active.fg_stroke = Stroke::new(1.5_f32, TEXT);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;

        w.open.bg_fill = SURFACE_HI;
        w.open.weak_bg_fill = SURFACE_HI;
        w.open.bg_stroke = Stroke::new(1.0_f32, BORDER_HI);
        w.open.corner_radius = r;

        s.visuals = v;
        s.interaction.tooltip_delay = 0.06;
        s.interaction.show_tooltips_only_when_still = false;
    });
}
