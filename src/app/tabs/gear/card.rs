//! Individual gear slot card, empty slot placeholder, shared item sprite box, and stat pill widgets.

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::state::UiAction;
use crate::reader::GearItem;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::model::{
    collect_stat_entries, display_name, durability_pct, fallback_icon, slot_color, StatEntry,
};
use super::tooltip::render_gear_tooltip;

const GEAR_CARD_MIN_HEIGHT: f32 = 100.0;

pub(super) fn modifier_pill(ui: &mut Ui, entry: StatEntry) {
    let col = entry.kind.color();
    let txt = entry.pill_text();
    let (title, desc) = entry.kind.tooltip_info();
    pill(ui, &txt, col).on_hover_ui(|ui| {
        ui.set_max_width(280.0);
        ui.horizontal(|ui| {
            label_nowrap(ui, RichText::new(title).strong().size(13.5).color(col));
        });
        ui.label(small(&txt, TEXT_DIM));
        ui.add_space(3.0);
        ui.label(small(desc, TEXT));
    });
}

/// Shared 75x75 rounded sprite box with bevel-cropped UVs (used by both Gear cards and Inventory grid).
pub(super) fn draw_item_sprite_box(
    ui: &mut Ui,
    rect: Rect,
    tex: Option<egui::TextureId>,
    fallback: &str,
    border_color: Color32,
    border_width: f32,
) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(0x10, 0x12, 0x18));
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
            FontId::proportional(28.0),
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

fn item_icon_box(
    ui: &mut Ui,
    tex: Option<egui::TextureId>,
    item: &GearItem,
    color: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(75.0, 75.0), Sense::hover());
    let fallback = if tex.is_none() {
        fallback_icon(item.slot_order, &item.slot, &item.base_name)
    } else {
        ""
    };
    draw_item_sprite_box(ui, rect, tex, fallback, tint(color, 0.38), 1.0);
    resp
}

pub(super) fn render_gear_card(
    ui: &mut Ui,
    item: &GearItem,
    tex: Option<egui::TextureId>,
    actions: &mut Vec<UiAction>,
) {
    let dur_pct = durability_pct(item);
    card(ui, |ui| {
        ui.set_min_height(GEAR_CARD_MIN_HEIGHT);
        let sc = slot_color(item.slot_order, &item.slot);
        let name = display_name(item);

        // Native 75x75 in-game sprite on the left; item header & stats on the right
        ui.horizontal_top(|ui| {
            let icon_resp = item_icon_box(ui, tex, item, sc);
            icon_resp.on_hover_ui(|ui| render_gear_tooltip(ui, item, name));

            let right_w = ui.available_width().max(120.0);
            ui.allocate_ui(Vec2::new(right_w, 75.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        pill(ui, &item.slot, sc);
                        if item.is_artifact {
                            label_nowrap(
                                ui,
                                RichText::new(icons::STAR).size(13.0).strong().color(GOLD),
                            )
                            .on_hover_text("Enchanted / Artifact [*]");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icons::GLOBE, "Search this item on darkswords.net")
                                .clicked()
                            {
                                actions.push(UiAction::WebSearch(item.base_name.clone()));
                            }
                            if item.item_level > 0 {
                                label_nowrap(
                                    ui,
                                    mono(format!("Lv.{}", item.item_level), TEXT_DIM),
                                );
                            }
                        });
                    });

                    ui.horizontal(|ui| {
                        label_trunc(ui, RichText::new(name).size(14.5).strong().color(TEXT))
                            .on_hover_ui(|ui| render_gear_tooltip(ui, item, name));

                        if item.max_durability > 0 {
                            let dc = durability_color(dur_pct);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("{dur_pct:.0}%"), dc).size(11.5))
                                    .on_hover_text(format!(
                                        "Durability: {} / {} ({dur_pct:.1}%)",
                                        format_num(item.durability.max(0) as u64),
                                        format_num(item.max_durability.max(0) as u64)
                                    ));
                            });
                        }
                    });

                    let entries = collect_stat_entries(&item.stats);
                    if !entries.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                            for entry in entries {
                                modifier_pill(ui, entry);
                            }
                        });
                    }
                });
            });
        });
    });
}

pub(super) fn render_empty_slot(ui: &mut Ui, slot_name: &str) {
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x13, 0x15, 0x1C))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x20, 0x24, 0x31)))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(GEAR_CARD_MIN_HEIGHT);
            ui.horizontal(|ui| {
                pill(ui, slot_name, TEXT_FAINT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label_nowrap(ui, small("Empty slot", TEXT_FAINT));
                });
            });
        });
}
