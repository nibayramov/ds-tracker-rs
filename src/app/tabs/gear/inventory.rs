//! Exact 5-per-row Inventory grid matching DarkSwords in-game layout,
//! with build-aware upgrade power-up arrows and rich comparison tooltips.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::app::state::{BuildArchetype, InvFilter, UiAction};
use crate::app::TrackerApp;
use crate::reader::{GearItem, InventoryItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::build::{evaluate_inventory_item, UpgradeStatus, UpgradeVerdict};
use super::card::draw_item_sprite_box;
use super::model::fallback_icon;
use super::tooltip::{render_item_tooltip, TooltipItem};

/// Exact in-game inventory column count (5 items per row).
const INV_COLS: usize = 5;
const TILE_SIZE: f32 = 75.0;

impl TrackerApp {
    pub(super) fn render_inventory_view(
        &mut self,
        ui: &mut Ui,
        canonical: &[Option<&GearItem>; 12],
        player_level: i32,
        archetype: BuildArchetype,
    ) {
        // Pre-evaluate all inventory items once for counts & rendering
        let inv_snapshot = self.inventory_items.clone();
        let evaluated: Vec<(&InventoryItem, Option<UpgradeVerdict<'_>>)> = inv_snapshot
            .iter()
            .map(|item| {
                let verdict = evaluate_inventory_item(item, canonical, player_level, archetype);
                (item, verdict)
            })
            .collect();

        let total_count = evaluated.len();
        let equip_count = evaluated.iter().filter(|(_, v)| v.is_some()).count();
        let upgrade_count = evaluated
            .iter()
            .filter(|(_, v)| v.as_ref().is_some_and(|x| x.status.is_any_upgrade()))
            .count();

        // Filter bar + Search
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let filters = [
                (InvFilter::All, format!("All ({total_count})")),
                (InvFilter::Equipment, format!("Equipment ({equip_count})")),
                (
                    InvFilter::Upgrades,
                    format!("{} Upgrades ({upgrade_count})", icons::ARROW_FAT_UP),
                ),
            ];
            for (f, label) in filters {
                let active = self.inv_filter == f;
                let col = if f == InvFilter::Upgrades && upgrade_count > 0 {
                    GREEN
                } else if active {
                    GOLD
                } else {
                    TEXT_DIM
                };
                let fill = if active {
                    tint(col, 0.16)
                } else {
                    SURFACE
                };
                let stroke = Stroke::new(1.0_f32, if active { tint(col, 0.5) } else { BORDER });
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(12.0).color(col))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    self.inv_filter = f;
                }
            }

            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.inv_search)
                    .hint_text("Filter inventory...")
                    .desired_width(180.0),
            );
            if !self.inv_search.is_empty() && icon_button(ui, icons::X, "Clear filter").clicked() {
                self.inv_search.clear();
            }
        });

        let query = self.inv_search.trim().to_ascii_lowercase();
        let filtered: Vec<&(&InventoryItem, Option<UpgradeVerdict<'_>>)> = evaluated
            .iter()
            .filter(|(item, verdict)| {
                let pass_filter = match self.inv_filter {
                    InvFilter::All => true,
                    InvFilter::Equipment => verdict.is_some(),
                    InvFilter::Upgrades => {
                        verdict.as_ref().is_some_and(|v| v.status.is_any_upgrade())
                    }
                };
                if !pass_filter {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                item.base_name.to_ascii_lowercase().contains(&query)
                    || item.enchants.to_ascii_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            card(ui, |ui| {
                let msg = if total_count == 0 {
                    "Inventory is empty (open your in-game inventory if items haven't loaded yet)."
                } else {
                    "No inventory items match the current filter."
                };
                ui.label(small(msg, TEXT_DIM));
            });
            return;
        }

        // Exact 5-per-row grid matching in-game inventory
        card(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
            for row in filtered.chunks(INV_COLS) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (item, verdict) in row {
                        let tex = self.resolve_item_texture(ui.ctx(), item.item_id);
                        let resp =
                            render_inventory_tile(ui, item, tex, verdict.as_ref(), player_level);
                        if resp.clicked() {
                            self.pending
                                .push(UiAction::WebSearch(item.base_name.clone()));
                        }
                        let slot_lbl = verdict
                            .as_ref()
                            .map(|v| v.slot.label())
                            .unwrap_or("Inventory Item");
                        let tip_item = TooltipItem::from_inventory(item, slot_lbl);
                        resp.on_hover_ui(|ui| {
                            render_item_tooltip(ui, &tip_item, verdict.as_ref());
                        });
                    }
                });
            }
        });
    }
}

fn render_inventory_tile(
    ui: &mut Ui,
    item: &InventoryItem,
    tex: Option<egui::TextureId>,
    verdict: Option<&UpgradeVerdict<'_>>,
    player_level: i32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(TILE_SIZE, TILE_SIZE), Sense::click());

    let is_upgrade = matches!(verdict.map(|v| &v.status), Some(UpgradeStatus::Upgrade));
    let is_future = matches!(
        verdict.map(|v| &v.status),
        Some(UpgradeStatus::FutureUpgrade { .. })
    );

    let (border_col, border_w) = if is_upgrade {
        (GREEN, 2.0)
    } else if is_future {
        (AMBER, 1.5)
    } else if item.is_artifact {
        (tint(GOLD, 0.65), 1.2)
    } else if resp.hovered() {
        (BORDER_HI, 1.2)
    } else {
        (BORDER, 1.0)
    };

    let fallback = if tex.is_none() {
        verdict
            .and_then(|v| v.slot.canonical_order())
            .map(|ord| fallback_icon(ord, "", &item.base_name))
            .unwrap_or(icons::BACKPACK)
    } else {
        ""
    };

    draw_item_sprite_box(ui, rect, tex, fallback, border_col, border_w);

    let p = ui.painter();

    // Top-right borderless double-chevron up indicator (bright green + crisp drop shadow + optional L/R tag)
    if is_upgrade || is_future {
        let accent = if is_upgrade {
            Color32::from_rgb(0x34, 0xF5, 0x7A)
        } else {
            Color32::from_rgb(0x4A, 0xDE, 0x80)
        };
        let side = verdict.and_then(|v| v.dual_slot_tag());

        // Double chevron anchor in top-right corner
        let chev_center = Pos2::new(rect.right() - 12.5, rect.top() + 12.5);
        draw_double_chevron_up(p, chev_center, accent);

        if let Some(side_lbl) = side {
            let font = FontId::monospace(13.0);
            let pos = Pos2::new(chev_center.x - 11.0, chev_center.y + 0.5);
            // Crisp dark outline for high contrast over bright sprites (no box/border)
            for (dx, dy) in [
                (-1.2, 0.0),
                (1.2, 0.0),
                (0.0, -1.2),
                (0.0, 1.2),
                (-1.0, -1.0),
                (1.0, 1.0),
            ] {
                p.text(
                    pos + Vec2::new(dx, dy),
                    Align2::RIGHT_CENTER,
                    side_lbl,
                    font.clone(),
                    Color32::from_black_alpha(235),
                );
            }
            p.text(pos, Align2::RIGHT_CENTER, side_lbl, font, accent);
        }
    }

    // Bottom-right stack count badge (`×14`)
    if item.qty > 1 {
        let txt = format!("×{}", item.qty);
        let galley = p.layout_no_wrap(txt, FontId::monospace(10.5), TEXT);
        let sz = galley.size() + Vec2::new(6.0, 2.0);
        let badge = egui::Rect::from_min_size(
            Pos2::new(rect.right() - sz.x - 3.0, rect.bottom() - sz.y - 3.0),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(4), Color32::from_black_alpha(200));
        p.rect_stroke(badge, CornerRadius::same(4), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        p.galley(badge.center() - galley.size() / 2.0, galley, TEXT);
    }

    // Bottom-left item level tag (red if above player level, blue if equippable)
    if item.item_level > 0 {
        let lvl_col = if player_level > 0 && item.item_level > player_level {
            RED
        } else {
            BLUE
        };
        let txt = item.item_level.to_string();
        let galley = p.layout_no_wrap(txt, FontId::monospace(9.5), lvl_col);
        let sz = galley.size() + Vec2::new(5.0, 2.0);
        let badge = egui::Rect::from_min_size(
            Pos2::new(rect.left() + 3.0, rect.bottom() - sz.y - 3.0),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(4), Color32::from_black_alpha(190));
        p.galley(badge.center() - galley.size() / 2.0, galley, lvl_col);
    }

    resp
}

/// Draw a clean, borderless double-chevron-up (`^^`) with a dark drop shadow for high contrast.
fn draw_double_chevron_up(p: &egui::Painter, center: Pos2, color: Color32) {
    let half_w = 7.2_f32;
    let h = 5.0_f32;
    let gap = 5.6_f32;

    let top_y = center.y - gap * 0.5 - h * 0.5;
    let bot_y = center.y + gap * 0.5 - h * 0.5;

    let chevron = |y: f32, dy: f32| {
        vec![
            Pos2::new(center.x - half_w, y + h + dy),
            Pos2::new(center.x, y + dy),
            Pos2::new(center.x + half_w, y + h + dy),
        ]
    };

    let shadow = Stroke::new(5.6_f32, Color32::from_black_alpha(230));
    let fg = Stroke::new(3.0_f32, color);

    for y in [top_y, bot_y] {
        p.add(egui::Shape::line(chevron(y, 1.0), shadow));
        p.add(egui::Shape::line(chevron(y, 0.0), fg));
    }
}
