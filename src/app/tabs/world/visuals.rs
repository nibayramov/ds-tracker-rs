//! Zero-symbol visual primitives for the World Codex:
//! - Framed 3:4 mob portraits (`draw_mob_portrait`) with temperament rim & monogram fallback
//! - Bevel-cropped drop item sprites (`draw_drop_sprite`) with diagonal rarity sheen & count badge
//! - Interactive `(x, y)` Territory Coordinate Map (`draw_territory_map`) with click-to-travel
//! - Zero-symbol search bar, painted-chevron sort bar, filter chips, and typographic empty states

use std::collections::HashSet;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, TextWrapMode, Ui, Vec2,
};

use crate::app::tabs::gear::{draw_item_sprite_box, draw_rarity_sheen};
use crate::bestiary::MobTemperament;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::cache::UnifiedTerritory;

pub fn format_level_range(min_lvl: i32, max_lvl: i32) -> Option<String> {
    if min_lvl <= 0 {
        None
    } else if min_lvl == max_lvl || max_lvl <= 0 {
        Some(format!("Lv. {min_lvl}"))
    } else {
        Some(format!("Lv. {min_lvl}–{max_lvl}"))
    }
}

pub fn monogram(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "??".into(),
        [w] => w.chars().take(2).collect::<String>().to_uppercase(),
        [a, b, ..] => {
            let mut s = String::new();
            if let Some(c) = a.chars().next() {
                s.push(c);
            }
            if let Some(c) = b.chars().next() {
                s.push(c);
            }
            s.to_uppercase()
        }
    }
}

pub fn temperament_color(t: MobTemperament) -> Color32 {
    match t {
        MobTemperament::Passive => TEXT_DIM,
        MobTemperament::Aggressive => BLUE,
        MobTemperament::Hostile => RED,
    }
}

/// Level difficulty color relative to the player's current level.
pub fn level_difficulty_color(mob_lvl: i32, player_lvl: Option<i32>) -> Color32 {
    let Some(pl) = player_lvl.filter(|&l| l > 0) else {
        return GOLD;
    };
    if mob_lvl <= 0 {
        return TEXT_FAINT;
    }
    let diff = mob_lvl - pl;
    if diff <= -15 {
        TEXT_DIM
    } else if diff <= 5 {
        GREEN
    } else if diff <= 20 {
        GOLD
    } else if diff <= 40 {
        AMBER
    } else {
        RED
    }
}

/// Framed 3:4 mob portrait with dark obsidian backdrop, temperament/live border rim,
/// and clean typographic monogram fallback (zero symbol icons).
pub fn draw_mob_portrait(
    ui: &mut Ui,
    rect: Rect,
    tex: Option<egui::TextureId>,
    mob_name: &str,
    temperament: MobTemperament,
    in_room: bool,
    selected: bool,
) {
    let p = ui.painter();
    let radius = if rect.width() >= 70.0 { 8 } else if rect.width() >= 40.0 { 6 } else { 4 };
    let cr = CornerRadius::same(radius);

    p.rect_filled(rect, cr, Color32::from_rgb(0x0D, 0x0F, 0x15));

    if let Some(tid) = tex {
        // Subtle 2% inset crop to remove any outer border artifacts
        let uv = Rect::from_min_max(Pos2::new(0.02, 0.02), Pos2::new(0.98, 0.98));
        p.add(
            egui::epaint::RectShape::filled(rect, cr, Color32::WHITE).with_texture(tid, uv),
        );
        // Subtle bottom vignette for depth
        let vig_h = (rect.height() * 0.22).min(22.0);
        let vig_rect = Rect::from_min_max(
            Pos2::new(rect.left(), rect.bottom() - vig_h),
            rect.right_bottom(),
        );
        p.rect_filled(
            vig_rect,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: radius,
                se: radius,
            },
            Color32::from_rgba_unmultiplied(0x0B, 0x0D, 0x12, 95),
        );
    } else {
        let accent = match temperament {
            MobTemperament::Hostile => RED,
            MobTemperament::Aggressive => BLUE,
            MobTemperament::Passive => GOLD,
        };
        p.rect_filled(rect, cr, tint(accent, 0.09));
        let font_sz = (rect.width() * 0.34).clamp(9.5, 24.0);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            monogram(mob_name),
            FontId::proportional(font_sz),
            mix(accent, TEXT_DIM, 0.35),
        );
    }

    let (border_col, border_w) = if in_room {
        (TEAL, 1.8)
    } else if selected {
        (GOLD, 1.8)
    } else {
        match temperament {
            MobTemperament::Hostile => (mix(BORDER_HI, RED, 0.65), 1.4_f32),
            MobTemperament::Aggressive => (mix(BORDER_HI, BLUE, 0.55), 1.3_f32),
            MobTemperament::Passive => (BORDER_HI, 1.0_f32),
        }
    };

    p.rect_stroke(rect, cr, Stroke::new(border_w, border_col), StrokeKind::Inside);

    // Subtle top-right live presence dot when mob is currently in the player's room
    if in_room && rect.width() >= 30.0 {
        let dot_pos = Pos2::new(rect.right() - 7.0, rect.top() + 7.0);
        p.circle_filled(dot_pos, 4.5, Color32::from_rgb(0x0D, 0x0F, 0x15));
        p.circle_filled(dot_pos, 3.2, TEAL);
    }
}

/// Crisp bevel-cropped drop item sprite with diagonal artifact/enchant rarity sheen
/// and optional bottom-right live count badge.
pub fn draw_drop_sprite(
    ui: &mut Ui,
    rect: Rect,
    tex: Option<egui::TextureId>,
    item_name: &str,
    is_artifact: bool,
    is_enchanted: bool,
    live_count: u32,
) {
    let border_col = if is_artifact {
        GREEN
    } else if is_enchanted {
        BLUE
    } else if live_count > 0 {
        mix(BORDER_HI, GOLD, 0.45)
    } else {
        BORDER_HI
    };

    let fb = monogram(item_name);
    draw_item_sprite_box(ui, rect, tex, &fb, border_col, 1.2);
    if is_artifact || is_enchanted {
        draw_rarity_sheen(ui, rect, is_artifact, is_enchanted);
    }

    if live_count > 0 && rect.width() >= 30.0 {
        let p = ui.painter();
        let txt = if live_count >= 1000 {
            format!("{}k", live_count / 1000)
        } else {
            format!("x{live_count}")
        };
        let galley = p.layout_no_wrap(txt, FontId::monospace(9.5), GREEN);
        let pad = Vec2::new(4.0, 1.5);
        let bsz = galley.size() + pad * 2.0;
        let br = Rect::from_min_size(
            Pos2::new(rect.right() - bsz.x - 2.0, rect.bottom() - bsz.y - 2.0),
            bsz,
        );
        p.rect_filled(br, CornerRadius::same(3), Color32::from_rgba_unmultiplied(10, 12, 18, 220));
        p.galley(br.min + pad, galley, GREEN);
    }
}

/// Interactive `(x, y)` Territory Coordinate Map painted directly from `TrackedLocation` coordinates.
/// Returns `Some((location_id, location_name))` when a tile is clicked in interactive mode.
pub fn draw_territory_map(
    ui: &mut Ui,
    rect: Rect,
    territory: &UnifiedTerritory,
    current_loc_id: i32,
    highlight_mob_name: Option<&str>,
    interactive: bool,
) -> Option<(i32, String)> {
    let p = ui.painter();
    let cr = CornerRadius::same(if interactive { 8 } else { 6 });
    p.rect_filled(rect, cr, Color32::from_rgb(0x0B, 0x0D, 0x13));
    p.rect_stroke(rect, cr, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);

    if territory.tiles.is_empty() {
        if interactive {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No visited tile coordinates recorded for this zone yet",
                FontId::proportional(11.5),
                TEXT_FAINT,
            );
        } else {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "MAP",
                FontId::monospace(9.5),
                TEXT_FAINT,
            );
        }
        return None;
    }

    let pad = if interactive { 18.0 } else { 7.0 };
    let inner = rect.shrink(pad);
    let span_x = (territory.max_x - territory.min_x).max(1) as f32;
    let span_y = (territory.max_y - territory.min_y).max(1) as f32;

    let to_screen = |x: i32, y: i32| -> Pos2 {
        let nx = if territory.max_x == territory.min_x {
            0.5
        } else {
            (x - territory.min_x) as f32 / span_x
        };
        let ny = if territory.max_y == territory.min_y {
            0.5
        } else {
            (y - territory.min_y) as f32 / span_y
        };
        Pos2::new(
            inner.left() + nx * inner.width(),
            inner.top() + ny * inner.height(),
        )
    };

    // Subtle grid lines in interactive mode
    if interactive {
        let grid_col = Color32::from_rgba_unmultiplied(0x26, 0x2B, 0x3A, 90);
        for i in 1..4 {
            let f = i as f32 / 4.0;
            let gx = inner.left() + inner.width() * f;
            let gy = inner.top() + inner.height() * f;
            p.line_segment([Pos2::new(gx, rect.top() + 4.0), Pos2::new(gx, rect.bottom() - 4.0)], Stroke::new(1.0_f32, grid_col));
            p.line_segment([Pos2::new(rect.left() + 4.0, gy), Pos2::new(rect.right() - 4.0, gy)], Stroke::new(1.0_f32, grid_col));
        }
    }

    let highlight_tiles: HashSet<i32> = if let Some(mob_name) = highlight_mob_name {
        territory
            .tile_mobs
            .iter()
            .filter(|(_, mobs)| mobs.iter().any(|m| m.eq_ignore_ascii_case(mob_name)))
            .map(|(&tid, _)| tid)
            .collect()
    } else {
        HashSet::new()
    };

    // Draw subtle neighbor connectors between close tiles
    if territory.tiles.len() <= 220 {
        let link_col = Color32::from_rgba_unmultiplied(0x36, 0x3D, 0x52, if interactive { 130 } else { 90 });
        for i in 0..territory.tiles.len() {
            let a = &territory.tiles[i];
            let pa = to_screen(a.x, a.y);
            for b in territory.tiles.iter().skip(i + 1) {
                let dx = (a.x - b.x).abs();
                let dy = (a.y - b.y).abs();
                if (dx <= 2 && dy == 0) || (dy <= 2 && dx == 0) || (dx <= 1 && dy <= 1) {
                    let pb = to_screen(b.x, b.y);
                    p.line_segment([pa, pb], Stroke::new(1.0_f32, link_col));
                }
            }
        }
    }

    let base_r = if interactive {
        (inner.width().min(inner.height()) / ((territory.tiles.len() as f32).sqrt().max(3.0) * 3.0))
            .clamp(3.2, 6.5)
    } else {
        2.0
    };

    let resp = if interactive {
        Some(ui.interact(rect, ui.id().with(("territory_map", &territory.name)), Sense::click()))
    } else {
        None
    };
    let hover_pos = resp.as_ref().and_then(|r| r.hover_pos());
    let mut hovered_idx: Option<usize> = None;

    if let Some(hp) = hover_pos {
        let mut best_dist = (base_r + 8.0).powi(2);
        for (idx, t) in territory.tiles.iter().enumerate() {
            let pos = to_screen(t.x, t.y);
            let d2 = pos.distance_sq(hp);
            if d2 <= best_dist {
                best_dist = d2;
                hovered_idx = Some(idx);
            }
        }
    }

    for (idx, t) in territory.tiles.iter().enumerate() {
        let pos = to_screen(t.x, t.y);
        let is_cur = current_loc_id > 0 && t.location_id == current_loc_id;
        let is_hl = highlight_tiles.contains(&t.location_id);
        let has_mobs = territory.tile_mobs.contains_key(&t.location_id);
        let is_hov = hovered_idx == Some(idx);

        let col = if is_cur {
            TEAL
        } else if is_hl {
            GOLD
        } else if has_mobs {
            AMBER
        } else {
            mix(BORDER_HI, BLUE, 0.45)
        };

        let r = if is_cur || is_hl || is_hov {
            base_r + 1.5
        } else {
            base_r
        };

        if is_cur || is_hl || is_hov {
            p.circle_filled(pos, r + 3.0, col.gamma_multiply(0.28));
        }
        p.circle_filled(pos, r, col);
        if is_hov {
            p.circle_stroke(pos, r + 1.5, Stroke::new(1.2_f32, TEXT));
        }
    }

    if interactive {
        if let Some(r) = resp {
            if let Some(idx) = hovered_idx {
                let t = &territory.tiles[idx];
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let mobs_here = territory
                    .tile_mobs
                    .get(&t.location_id)
                    .map(|v| v.join(", "))
                    .unwrap_or_default();
                let mut tip = format!(
                    "#{}  {}\nCoords: ({}, {})  |  {} visits",
                    t.location_id, t.location_name, t.x, t.y, t.visits
                );
                if !mobs_here.is_empty() {
                    tip.push_str(&format!("\nMobs: {mobs_here}"));
                }
                tip.push_str("\nClick to travel here");
                r.clone().on_hover_text(tip);

                if r.clicked() {
                    return Some((t.location_id, t.location_name.clone()));
                }
            }
        }
    }

    None
}

/// Zero-symbol search field with `Ctrl+F` shortcut and painted geometric clear cross.
pub fn world_search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let focus_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F));
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x0B, 0x0D, 0x12))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CTRL))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_width((width - 22.0).max(60.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let clear_w = if text.is_empty() { 0.0 } else { 20.0 };
                let resp = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(RichText::new(hint).color(TEXT_FAINT))
                        .frame(false)
                        .desired_width((ui.available_width() - clear_w).max(40.0)),
                );
                if focus_shortcut {
                    resp.request_focus();
                }
                if !text.is_empty() {
                    let (cr, cresp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                    let col = if cresp.hovered() { TEXT } else { TEXT_DIM };
                    let c = cr.center();
                    let d = 3.5;
                    let p = ui.painter();
                    p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], Stroke::new(1.5_f32, col));
                    p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], Stroke::new(1.5_f32, col));
                    if cresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Clear search").clicked() {
                        text.clear();
                    }
                }
                resp
            })
            .inner
        })
        .inner
}

/// Zero-symbol segmented sort bar with a tiny custom-painted 5px directional chevron.
pub fn world_sort_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    asc: &mut bool,
    items: &[(T, &str, bool)],
) {
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x11, 0x13, 0x19))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for &(val, label, default_asc) in items {
                    let active = *current == val;
                    let galley = ui.painter().layout_no_wrap(
                        label.to_string(),
                        FontId::proportional(11.5),
                        if active { TEXT } else { TEXT_DIM },
                    );
                    let chevron_w = if active { 11.0 } else { 0.0 };
                    let size = Vec2::new(galley.size().x + chevron_w + 14.0, 22.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let p = ui.painter();
                    if active {
                        p.rect_filled(rect, CornerRadius::same(6), SURFACE_SEL);
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(6),
                            Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.55)),
                            StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, CornerRadius::same(6), SURFACE_HI);
                    }
                    let text_pos = Pos2::new(
                        rect.left() + 7.0,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    p.galley(text_pos, galley, if active { TEXT } else { TEXT_DIM });
                    if active {
                        let cx = rect.right() - 9.0;
                        let cy = rect.center().y;
                        let s = Stroke::new(1.4_f32, GOLD);
                        if *asc {
                            p.line_segment([Pos2::new(cx - 3.0, cy + 1.5), Pos2::new(cx, cy - 1.5)], s);
                            p.line_segment([Pos2::new(cx, cy - 1.5), Pos2::new(cx + 3.0, cy + 1.5)], s);
                        } else {
                            p.line_segment([Pos2::new(cx - 3.0, cy - 1.5), Pos2::new(cx, cy + 1.5)], s);
                            p.line_segment([Pos2::new(cx, cy + 1.5), Pos2::new(cx + 3.0, cy - 1.5)], s);
                        }
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        if active {
                            *asc = !*asc;
                        } else {
                            *current = val;
                            *asc = default_asc;
                        }
                    }
                }
            });
        });
}

/// Clean text filter chip (zero symbols).
pub fn world_filter_chip(ui: &mut Ui, label: &str, selected: bool, accent: Color32) -> Response {
    let text = RichText::new(label).size(11.5).color(if selected { accent } else { TEXT_DIM });
    let text = if selected { text.strong() } else { text };
    let btn = egui::Button::new(text)
        .fill(if selected { tint(accent, 0.16) } else { SURFACE_HI })
        .stroke(Stroke::new(
            1.0_f32,
            if selected { tint(accent, 0.45) } else { BORDER },
        ))
        .corner_radius(CornerRadius::same(12))
        .wrap_mode(TextWrapMode::Extend)
        .min_size(Vec2::new(0.0, 22.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

/// Typographic empty state with optional CTA button (zero symbol icons).
pub fn world_empty_state(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    cta_label: Option<&str>,
) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(28.0);
        ui.label(RichText::new(title).size(14.5).strong().color(TEXT_DIM));
        if !hint.is_empty() {
            ui.add_space(4.0);
            ui.label(small(hint, TEXT_FAINT));
        }
        if let Some(cta) = cta_label {
            ui.add_space(10.0);
            if ghost_button(ui, cta, GOLD).clicked() {
                clicked = true;
            }
        }
        ui.add_space(28.0);
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monogram_extracts_clean_initials() {
        assert_eq!(monogram("Angry Beaver"), "AB");
        assert_eq!(monogram("Alchemist"), "AL");
        assert_eq!(monogram("Beaver Skull"), "BS");
        assert_eq!(monogram(""), "??");
    }

    #[test]
    fn difficulty_color_scales_with_player_level() {
        assert_eq!(level_difficulty_color(10, Some(30)), TEXT_DIM);
        assert_eq!(level_difficulty_color(32, Some(30)), GREEN);
        assert_eq!(level_difficulty_color(45, Some(30)), GOLD);
        assert_eq!(level_difficulty_color(60, Some(30)), AMBER);
        assert_eq!(level_difficulty_color(90, Some(30)), RED);
        assert_eq!(level_difficulty_color(30, None), GOLD);
    }
}
