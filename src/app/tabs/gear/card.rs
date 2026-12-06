//! Shared item sprite box and stat modifier pill widgets used by Paperdoll and Inventory.

use eframe::egui::{self, Color32, CornerRadius, FontId, Rect, RichText, Stroke, StrokeKind, Ui};

use crate::reader::GearItem;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::model::{display_name, StatEntry};

pub(super) fn bonus_modifier_pill(ui: &mut Ui, entry: StatEntry, gear: &[GearItem]) -> bool {
    let col = entry.kind.color();
    let txt = entry.pill_text();
    let (title, desc) = entry.kind.tooltip_info();
    let resp = pill(ui, &txt, col);
    let hovered = resp.hovered();
    resp.on_hover_ui(|ui| {
        ui.set_max_width(300.0);
        ui.horizontal(|ui| {
            label_nowrap(ui, RichText::new(title).strong().size(13.5).color(col));
        });
        ui.label(small(&txt, TEXT_DIM));
        ui.add_space(3.0);
        ui.label(small(desc, TEXT));

        let mut sources: Vec<(&str, &str, super::model::StatValue)> = gear
            .iter()
            .filter_map(|item| {
                entry
                    .kind
                    .extract(&item.stats)
                    .map(|val| (item.slot.as_str(), display_name(item), val))
            })
            .collect();
        if !sources.is_empty() {
            sources.sort_by(|a, b| b.2.sort_key().cmp(&a.2.sort_key()));
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            label_nowrap(
                ui,
                RichText::new(format!("SOURCES ({})", sources.len()))
                    .size(10.0)
                    .strong()
                    .color(TEXT_FAINT),
            );
            ui.add_space(2.0);
            for (slot, name, val) in sources {
                ui.horizontal(|ui| {
                    label_nowrap(ui, small(slot, TEXT_DIM));
                    label_nowrap(ui, small("·", TEXT_FAINT));
                    ui.add(
                        egui::Label::new(small(name, TEXT))
                            .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        label_nowrap(
                            ui,
                            mono(val.badge_text(), col).size(11.5).strong(),
                        );
                    });
                });
            }
        }
    });
    hovered
}

/// Shared rounded sprite box with bevel-cropped UVs (used by both Paperdoll slots and Inventory grid).
pub(super) fn draw_item_sprite_box(
    ui: &mut Ui,
    rect: Rect,
    tex: Option<egui::TextureId>,
    fallback: &str,
    border_color: Color32,
    border_width: f32,
) {
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x10, 0x12, 0x18),
    );
    if let Some(tid) = tex {
        // Crop ~3px off each edge to remove the baked-in bevel border on game sprites,
        // and clip the image to the same rounded corners as the frame.
        let uv = egui::Rect::from_min_max(egui::pos2(0.04, 0.04), egui::pos2(0.96, 0.96));
        p.add(
            egui::epaint::RectShape::filled(rect, CornerRadius::same(8), Color32::WHITE)
                .with_texture(tid, uv),
        );
    } else {
        p.rect_filled(rect, CornerRadius::same(8), tint(border_color, 0.14));
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            fallback,
            FontId::proportional(26.0),
            border_color,
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(border_width, border_color),
        StrokeKind::Inside,
    );
}

/// In-game style diagonal corner rarity sheen (top-left + bottom-right alpha-gradient triangles)
/// painted over the item sprite without obscuring the center.
pub(super) fn draw_rarity_sheen(ui: &Ui, rect: Rect, is_artifact: bool, is_enchanted: bool) {
    let corner_col = if is_artifact {
        Color32::from_rgba_unmultiplied(0x14, 0xE6, 0x8A, 165)
    } else if is_enchanted {
        Color32::from_rgba_unmultiplied(0x4C, 0x9A, 0xFF, 115)
    } else {
        return;
    };

    let r = rect.shrink(1.0);
    let span_x = r.width() * 0.44;
    let span_y = r.height() * 0.44;
    let clear = Color32::TRANSPARENT;

    let mut mesh = egui::Mesh::default();
    let mut push_tri = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: a,
            uv: egui::epaint::WHITE_UV,
            color: corner_col,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: b,
            uv: egui::epaint::WHITE_UV,
            color: clear,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: c,
            uv: egui::epaint::WHITE_UV,
            color: clear,
        });
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    // Top-left corner sheen
    let tl = r.left_top();
    push_tri(
        tl,
        egui::pos2(tl.x + span_x, tl.y),
        egui::pos2(tl.x, tl.y + span_y),
    );
    // Bottom-right corner sheen
    let br = r.right_bottom();
    push_tri(
        br,
        egui::pos2(br.x - span_x, br.y),
        egui::pos2(br.x, br.y - span_y),
    );

    let p = ui.painter();
    p.add(egui::Shape::mesh(mesh));

    // Subtle crisp inner highlight ray along each corner diagonal
    let ray_col = if is_artifact {
        Color32::from_rgba_unmultiplied(0x78, 0xFF, 0xC8, 120)
    } else {
        Color32::from_rgba_unmultiplied(0x98, 0xC8, 0xFF, 90)
    };
    p.line_segment(
        [
            egui::pos2(tl.x + 2.0, tl.y + span_y * 0.42),
            egui::pos2(tl.x + span_x * 0.42, tl.y + 2.0),
        ],
        Stroke::new(1.2_f32, ray_col),
    );
    p.line_segment(
        [
            egui::pos2(br.x - 2.0, br.y - span_y * 0.42),
            egui::pos2(br.x - span_x * 0.42, br.y - 2.0),
        ],
        Stroke::new(1.2_f32, ray_col),
    );
}
