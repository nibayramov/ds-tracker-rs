//! Exact 5-per-row Inventory grid matching DarkSwords in-game layout,
//! with generation-cached upgrade evaluation, viewport row culling,
//! zero-allocation tile badges, and lazy comparison tooltips.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Pos2, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};

use crate::app::state::{HoverSlotKind, HoveredSlotHint, InvFilter, UiAction};
use crate::app::TrackerApp;
use crate::reader::{bag_cell_center, GameSnapshot, GearItem, InventoryItem};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::build::{StatWeights, UpgradeStatus};
use super::cache::CachedInvItem;
use super::dnd::{active_payload, paint_drag_source, paint_drop_target, InvDragPayload};
use super::card::{draw_item_sprite_box, draw_rarity_sheen};
use super::model::CANONICAL_SLOTS;

/// Exact in-game inventory column count (5 items per row).
const INV_COLS: usize = 5;
const TILE_SIZE: f32 = 75.0;
const ROW_GAP: f32 = 10.0;
const ROW_STEP: f32 = TILE_SIZE + ROW_GAP;
/// In-game bag capacity in rows (75 cells / 5 columns).
const BAG_MAX_ROWS: usize = 15;

impl TrackerApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_inventory_view(
        &mut self,
        ui: &mut Ui,
        snap: &GameSnapshot,
        canonical: &[Option<&GearItem>; 12],
        carry_bonus: i32,
        gear_fp: u64,
        prefs_fp: u64,
        active_weights: &StatWeights,
        profile_label: &str,
        show_inline_summary: bool,
    ) {
        let player_level = snap.level;
        self.hovered_inv_target = None;
        let est_sell_value = self.inv_cache.est_sell_value();
        let priced_qty = self.inv_cache.priced_qty();
        let bag_weight = self.inv_cache.bag_weight();
        let max_weight = max_carry_weight(snap, carry_bonus);
        let pct = carry_pct(bag_weight, max_weight);
        let cap_col = capacity_color(pct);

        let total_count = self.inv_cache.total_count();
        let equip_count = self.inv_cache.equip_count();
        let upgrade_count = self.inv_cache.upgrade_count();
        let sellable_count = self.inv_cache.sellable_count();

        // In 2-column or compact mode, show Market Value + Currencies inline above the grid.
        // In 3-column fullscreen mode, these live in the dedicated Right Sidebar.
        if show_inline_summary {
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    stat_tile(ui, "Inventory Value", gold(est_sell_value), BUY);
                    ui.add_space(14.0);
                    stat_tile(ui, "With Buy Orders", format!("{priced_qty} items"), TEXT);
                    ui.add_space(14.0);
                    stat_tile(ui, "Gold", gold(snap.gold), GOLD);
                    if snap.bank_gold > 0 {
                        ui.add_space(14.0);
                        stat_tile(ui, "Bank", gold(snap.bank_gold), TEXT_DIM);
                    }
                });
                if !snap.currencies.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        for (cname, val) in &snap.currencies {
                            let col = currency_accent(cname);
                            pill(ui, &format!("{cname}: {}", fmt_u64(*val)), col);
                        }
                    });
                }
                if !self.bag_sync_progress.is_empty() {
                    ui.add_space(4.0);
                    label_trunc(ui, small(&self.bag_sync_progress, TEAL));
                }
            });
        }

        // Capacity / Weight bar pinned at the top of the Inventory pane
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} Capacity", icons::BACKPACK))
                        .size(12.0)
                        .color(TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("{pct}%"))
                        .size(13.5)
                        .strong()
                        .color(cap_col),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(small(format!("{bag_weight} / {max_weight}"), TEXT_DIM));
                });
            });
            ui.add_space(4.0);
            let frac = (bag_weight as f32 / max_weight.max(1) as f32).clamp(0.0, 1.0);
            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 5.0),
                Sense::hover(),
            );
            let p = ui.painter();
            p.rect_filled(bar_rect, CornerRadius::same(3), BORDER);
            if frac > 0.0 {
                let mut fill = bar_rect;
                fill.max.x = bar_rect.min.x + bar_rect.width() * frac;
                p.rect_filled(fill, CornerRadius::same(3), cap_col);
            }
        });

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
                (
                    InvFilter::Sellable,
                    format!("{} Sellable ({sellable_count})", icons::COINS),
                ),
            ];
            for (f, label) in filters {
                let active = self.inv_filter == f;
                let col = if f == InvFilter::Upgrades && upgrade_count > 0 {
                    GREEN
                } else if f == InvFilter::Sellable && sellable_count > 0 {
                    BUY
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

            // Active paperdoll slot filter chip (click × to clear)
            if let Some(slot_idx) = self.selected_gear_slot {
                if let Some(def) = CANONICAL_SLOTS.get(slot_idx) {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("Slot: {} {}", def.name, icons::X))
                                    .size(12.0)
                                    .strong()
                                    .color(GOLD),
                            )
                            .fill(tint(GOLD, 0.18))
                            .stroke(Stroke::new(1.0_f32, tint(GOLD, 0.55)))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Clear slot filter")
                        .clicked()
                    {
                        self.selected_gear_slot = None;
                    }
                }
            }
        });

        let search_w = (ui.available_width() - 4.0).clamp(180.0, 440.0);
        search_field(ui, &mut self.inv_search, "Filter inventory...", search_w);

        let filtered_len = self
            .inv_cache
            .sync_filter(self.inv_filter, self.selected_gear_slot, &self.inv_search)
            .len();

        if filtered_len == 0 {
            card(ui, |ui| {
                let msg = if total_count == 0 {
                    "Inventory is empty (open your in-game inventory if items haven't loaded yet)."
                } else if let Some(slot_idx) = self.selected_gear_slot {
                    let name = CANONICAL_SLOTS
                        .get(slot_idx)
                        .map(|d| d.name)
                        .unwrap_or("this slot");
                    return {
                        ui.label(small(
                            format!("No inventory items found for {name}."),
                            TEXT_DIM,
                        ));
                    };
                } else {
                    "No inventory items match the current filter."
                };
                ui.label(small(msg, TEXT_DIM));
            });
            return;
        }

        let spatial_mode = self.inv_filter == InvFilter::All
            && self.selected_gear_slot.is_none()
            && self.inv_search.trim().is_empty();

        // Top of grid row 0 in bag-panel pixels (same origin `build_spatial_grid` uses).
        let bag_y0 = self.inventory_items.iter().map(|i| i.grid_y).min().unwrap_or(0);
        let drag_payload = active_payload(ui.ctx());
        let mut drop_action: Option<UiAction> = None;

        let grid_rows: Vec<[Option<usize>; INV_COLS]> = if spatial_mode {
            let mut rows = build_spatial_grid(&self.inventory_items);
            // One spare empty row so items can be dropped below the last occupied row.
            if !rows.is_empty() && rows.len() < BAG_MAX_ROWS {
                rows.push([None; INV_COLS]);
            }
            rows
        } else {
            let slice = self.inv_cache.sync_filter(
                self.inv_filter,
                self.selected_gear_slot,
                &self.inv_search,
            );
            slice
                .chunks(INV_COLS)
                .map(|chunk| {
                    let mut row = [None; INV_COLS];
                    for (i, &idx) in chunk.iter().enumerate() {
                        row[i] = Some(idx);
                    }
                    row
                })
                .collect()
        };

        let total_rows = grid_rows.len();

        // Exact 5-per-row viewport-culled grid matching in-game inventory
        card(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(ROW_GAP, ROW_GAP);

            let grid_top = ui.cursor().top();
            let clip = ui.clip_rect();
            let vis_rows = visible_row_range(grid_top, clip.top(), clip.bottom(), total_rows);

            // Reserve exact height for off-screen rows above the viewport
            if vis_rows.start > 0 {
                let top_h = vis_rows.start as f32 * ROW_STEP - ROW_GAP;
                if top_h > 0.0 {
                    ui.allocate_space(Vec2::new(1.0, top_h));
                }
            }

            // Paint only visible rows (+1 overscan row above/below)
            for row_idx in vis_rows.clone() {
                let row_cells = grid_rows[row_idx];

                // Resolve textures for just this visible row (up to 5 items) before borrowing items/cache
                let mut row_tex = [None; INV_COLS];
                let ctx = ui.ctx().clone();
                for (slot_i, cell) in row_cells.iter().enumerate() {
                    if let Some(item_idx) = *cell {
                        let item_id = self.inventory_items[item_idx].item_id;
                        row_tex[slot_i] = self.resolve_item_texture(&ctx, item_id);
                    }
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_GAP;
                    for (slot_i, cell) in row_cells.iter().enumerate() {
                        let Some(item_idx) = *cell else {
                            if spatial_mode {
                                let resp = render_empty_inventory_tile(ui);
                                if resp.dnd_hover_payload::<InvDragPayload>().is_some() {
                                    paint_drop_target(ui, resp.rect, true);
                                }
                                if let Some(p) = resp.dnd_release_payload::<InvDragPayload>() {
                                    drop_action = self.bag_drop_action(
                                        *p,
                                        bag_cell_center(bag_y0, slot_i as i32, row_idx as i32),
                                        snap,
                                    );
                                }
                            }
                            continue;
                        };
                        let item = &self.inventory_items[item_idx];
                        let cached = self.inv_cache.entry(item_idx);
                        let has_buy = self.inv_cache.has_buy_order(item_idx);
                        let resp = render_inventory_tile(
                            ui,
                            item,
                            cached,
                            row_tex[slot_i],
                            player_level,
                            has_buy,
                        );
                        if resp.drag_started() && item.slot_ptr != 0 {
                            egui::DragAndDrop::set_payload(
                                ui.ctx(),
                                InvDragPayload::Bag {
                                    slot_ptr: item.slot_ptr,
                                    item_id: item.item_id,
                                    fits: cached.verdict.as_ref().and_then(|v| v.canonical_idx),
                                },
                            );
                        }
                        if let Some(p) = drag_payload.as_deref() {
                            if matches!(p, InvDragPayload::Bag { slot_ptr, .. } if *slot_ptr == item.slot_ptr) {
                                paint_drag_source(ui, resp.rect);
                            } else if resp.contains_pointer() {
                                // Occupied cell: bag item swaps places (in-game swap),
                                // equipped item is unequipped.
                                paint_drop_target(
                                    ui,
                                    resp.rect,
                                    spatial_mode || matches!(p, InvDragPayload::Equipped { .. }),
                                );
                            }
                        }
                        if let Some(p) = resp.dnd_release_payload::<InvDragPayload>() {
                            match *p {
                                InvDragPayload::Equipped { .. } => {
                                    drop_action = self.bag_drop_action(*p, (0, 0), snap);
                                }
                                // Drop on another item: the game swaps the two cells.
                                InvDragPayload::Bag { slot_ptr, .. }
                                    if spatial_mode && slot_ptr != item.slot_ptr =>
                                {
                                    drop_action = self.bag_drop_action(
                                        *p,
                                        bag_cell_center(bag_y0, slot_i as i32, row_idx as i32),
                                        snap,
                                    );
                                }
                                _ => {}
                            }
                        }
                        if resp.hovered() {
                            if let Some(ref v) = cached.verdict {
                                if let Some(slot_idx) = v.canonical_idx {
                                    let kind = match v.status {
                                        UpgradeStatus::Upgrade => HoverSlotKind::Upgrade,
                                        UpgradeStatus::FutureUpgrade { .. } => {
                                            HoverSlotKind::FutureUpgrade
                                        }
                                        UpgradeStatus::Sidegrade => HoverSlotKind::Sidegrade,
                                        UpgradeStatus::Incompatible { .. }
                                        | UpgradeStatus::NotUpgrade => HoverSlotKind::SameSlot,
                                    };
                                    self.hovered_inv_target =
                                        Some(HoveredSlotHint { slot_idx, kind });
                                }
                            }
                        }
                        if resp.clicked() && has_buy {
                            // Only items with the gold coin (active buy order) icon open Market.
                            self.pending
                                .push(UiAction::WebSearch(item.base_name.clone()));
                        }
                        // Lazy + hover-cached tooltip: O(1) market lookup, zero per-frame allocations on hit
                        resp.on_hover_ui(|ui| {
                            let slot_lbl = cached
                                .verdict
                                .as_ref()
                                .map(|v| v.slot.label())
                                .unwrap_or("Inventory Item");
                            let verdict = cached
                                .verdict
                                .as_ref()
                                .map(|v| v.with_equipped(canonical));
                            let market = self.price_db.market_info_for_item(item.item_id);
                            self.tooltip_cache.render_inventory(
                                ui,
                                item,
                                slot_lbl,
                                verdict.as_ref(),
                                active_weights,
                                &self.gear_prefs,
                                profile_label,
                                market,
                                self.inventory_gen,
                                gear_fp,
                                self.price_db.revision(),
                                prefs_fp,
                            );
                        });
                    }
                });
            }

            if let Some(a) = drop_action.take() {
                self.pending.push(a);
            }

            // Reserve exact height for off-screen rows below the viewport
            let remaining = total_rows.saturating_sub(vis_rows.end);
            if remaining > 0 {
                let bot_h = remaining as f32 * ROW_STEP - ROW_GAP;
                if bot_h > 0.0 {
                    ui.allocate_space(Vec2::new(1.0, bot_h));
                }
            }
        });
    }

    /// Fullscreen 3rd-column sidebar: Currencies, Market Valuation & Sync, Upgrades & Top Loot.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_inventory_sidebar(
        &mut self,
        ui: &mut Ui,
        snap: &GameSnapshot,
        canonical: &[Option<&GearItem>; 12],
        carry_bonus: i32,
        gear_fp: u64,
        prefs_fp: u64,
        active_weights: &StatWeights,
        profile_label: &str,
    ) {
        let est_sell_value = self.inv_cache.est_sell_value();
        let priced_qty = self.inv_cache.priced_qty();
        let bag_weight = self.inv_cache.bag_weight();
        let max_weight = max_carry_weight(snap, carry_bonus);
        let pct = carry_pct(bag_weight, max_weight);
        let cap_col = capacity_color(pct);

        // 1. Currencies Card (matching in-game Inventory left panel)
        card(ui, |ui| {
            section_title(ui, "CURRENCIES");
            ui.add_space(4.0);

            // Primary gold balances
            currency_row(ui, "Gold", snap.gold, GOLD, true);
            currency_row(ui, "Bank Gold", snap.bank_gold, Color32::from_rgb(230, 195, 110), false);
            if snap.bank_gold > 0 {
                let combined = snap.gold.saturating_add(snap.bank_gold);
                ui.horizontal(|ui| {
                    ui.label(small("Total Gold", TEXT_FAINT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(small(gold(combined), TEXT_DIM));
                    });
                });
            }

            if !snap.currencies.is_empty() {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
                for (cname, val) in &snap.currencies {
                    currency_row(ui, cname, *val, currency_accent(cname), false);
                }
            }
        });

        // 2. Market Valuation & Weight Card
        let mut trigger_bag_sync = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, "BAG VALUATION");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sync_lbl = if self.bag_sync_running {
                        format!("Syncing {}/{}…", self.bag_sync_done, self.bag_sync_total)
                    } else {
                        format!("{} Sync Markets", icons::ARROWS_CLOCKWISE)
                    };
                    if primary_button(ui, &sync_lbl, !self.bag_sync_running)
                        .on_hover_text(
                            "Fetch live Buy Orders & prices from darkswords.net for your inventory",
                        )
                        .clicked()
                    {
                        trigger_bag_sync = true;
                    }
                    if self.bag_sync_running {
                        ui.spinner();
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                stat_tile(ui, "Est. Sell Value", gold(est_sell_value), BUY);
                ui.add_space(18.0);
                stat_tile(ui, "With Buy Orders", format!("{priced_qty} items"), TEXT);
                ui.add_space(18.0);
                stat_tile(
                    ui,
                    "Capacity",
                    format!("{pct}% ({bag_weight}/{max_weight})"),
                    cap_col,
                );
            });
            if !self.bag_sync_progress.is_empty() {
                ui.add_space(4.0);
                label_trunc(ui, small(&self.bag_sync_progress, TEAL));
            }
        });
        if trigger_bag_sync {
            self.start_bag_market_sync();
        }

        // 3. Upgrade Candidates & Quick Rules Card
        let upgrade_indices: Vec<usize> = self
            .inv_cache
            .upgrade_indices()
            .iter()
            .copied()
            .take(8)
            .collect();
        let mut quick_changed = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, &format!("UPGRADES ({})", self.inv_cache.upgrade_count()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .link(small(format!("{} Rules", icons::SLIDERS_HORIZONTAL), GOLD))
                        .on_hover_text("Open full Recommendation Options panel")
                        .clicked()
                    {
                        self.show_gear_options = !self.show_gear_options;
                    }
                    if !upgrade_indices.is_empty() {
                        ui.add_space(6.0);
                        if ui
                            .link(small("Filter", GREEN))
                            .on_hover_text("Show only upgrades in the inventory grid")
                            .clicked()
                        {
                            self.inv_filter = InvFilter::Upgrades;
                        }
                    }
                });
            });
            ui.add_space(3.0);
            // Compact quick-toggle checkmarks
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 2.0);
                if ui
                    .checkbox(&mut self.gear_prefs.include_future_upgrades, small("Future Lvls", TEXT_DIM))
                    .changed()
                {
                    quick_changed = true;
                }
                if ui
                    .checkbox(&mut self.gear_prefs.best_per_slot_only, small("#1 Only", TEXT_DIM))
                    .changed()
                {
                    quick_changed = true;
                }
                if ui
                    .checkbox(&mut self.gear_prefs.match_weapon_type, small("Wep Lock", TEXT_DIM))
                    .changed()
                {
                    quick_changed = true;
                }
            });
            if upgrade_indices.is_empty() {
                ui.add_space(4.0);
                ui.label(small("No upgrades in bag under current rules.", TEXT_FAINT));
            } else {
                ui.add_space(4.0);
                for idx in upgrade_indices {
                    let Some(item) = self.inventory_items.get(idx) else {
                        continue;
                    };
                    let cached = self.inv_cache.entry(idx);
                    let Some(ref v) = cached.verdict else {
                        continue;
                    };
                    let pct_lbl = format!("+{:.0}%", v.pct_delta.max(0.0));
                    let (badge, col) = match v.status {
                        UpgradeStatus::Upgrade => (pct_lbl, GREEN),
                        UpgradeStatus::FutureUpgrade { req_level } => {
                            (format!("Lv.{req_level} {pct_lbl}"), AMBER)
                        }
                        _ => continue,
                    };
                    let slot_lbl = v.slot.label();
                    let prefix = if v.is_best_in_bag {
                        format!("{} ", icons::STAR)
                    } else {
                        String::new()
                    };
                    let row_resp = ui.horizontal(|ui| {
                        if !prefix.is_empty() {
                            label_nowrap(ui, RichText::new(&prefix).size(11.0).color(GOLD));
                        }
                        let resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(&item.base_name).size(12.0).color(TEXT),
                                )
                                .truncate()
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            if let Some(slot_idx) = v.canonical_idx {
                                self.selected_gear_slot = Some(slot_idx);
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            pill(ui, &badge, col);
                            ui.label(small(slot_lbl, TEXT_DIM));
                        });
                        resp
                    }).inner;

                    if row_resp.hovered() {
                        if let Some(slot_idx) = v.canonical_idx {
                            let kind = if v.status.is_now_upgrade() {
                                HoverSlotKind::Upgrade
                            } else {
                                HoverSlotKind::FutureUpgrade
                            };
                            self.hovered_inv_target = Some(HoveredSlotHint { slot_idx, kind });
                        }
                    }
                    row_resp.on_hover_ui(|ui| {
                        let verdict = v.with_equipped(canonical);
                        let market = self.price_db.market_info_for_item(item.item_id);
                        self.tooltip_cache.render_inventory(
                            ui,
                            item,
                            slot_lbl,
                            Some(&verdict),
                            active_weights,
                            &self.gear_prefs,
                            profile_label,
                            market,
                            self.inventory_gen,
                            gear_fp,
                            self.price_db.revision(),
                            prefs_fp,
                        );
                    });
                }
            }
        });
        if quick_changed {
            self.gear_prefs.save(&self.db);
        }

        // 4. Top Valuable Loot Card (sorted by total buy-order value)
        let top_items: Vec<_> = self.inv_cache.top_valuable().to_vec();
        if !top_items.is_empty() {
            card(ui, |ui| {
                section_title(ui, "TOP VALUABLE LOOT");
                ui.add_space(4.0);
                for entry in &top_items {
                    ui.horizontal(|ui| {
                        let qty_str = if entry.qty > 1 {
                            format!(" ×{}", entry.qty)
                        } else {
                            String::new()
                        };
                        let resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(format!("{}{qty_str}", entry.name))
                                        .size(12.0)
                                        .color(TEXT),
                                )
                                .truncate()
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_ui(|ui| { ui.label(format!(
                                "Best Buy Order: {} each — click to search market",
                                gold(entry.unit_price)
                            )); });
                        if resp.clicked() {
                            self.pending.push(UiAction::WebSearch(entry.name.clone()));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(gold(entry.total_value))
                                    .size(12.0)
                                    .strong()
                                    .color(BUY),
                            );
                        });
                    });
                }
            });
        }
    }
}

impl TrackerApp {
    /// Turn a drop on the bag grid into a game action. `to` is the target cell center
    /// (bag-panel pixels); unused for equipped items, which go to the first free cell.
    fn bag_drop_action(
        &self,
        payload: InvDragPayload,
        to: (i32, i32),
        snap: &GameSnapshot,
    ) -> Option<UiAction> {
        match payload {
            InvDragPayload::Bag { slot_ptr, .. } => {
                let name = self
                    .inventory_items
                    .iter()
                    .find(|i| i.slot_ptr == slot_ptr)
                    .map(|i| i.base_name.clone())
                    .unwrap_or_default();
                Some(UiAction::MoveBagItem { slot_ptr, to, name })
            }
            InvDragPayload::Equipped { equip_idx, .. } => {
                let name = snap
                    .gear
                    .iter()
                    .find(|g| g.slot_order as usize == equip_idx)
                    .map(|g| g.base_name.clone())
                    .unwrap_or_default();
                Some(UiAction::UnequipItem { equip_idx, name })
            }
        }
    }
}

fn max_carry_weight(snap: &GameSnapshot, carry_bonus: i32) -> i32 {
    let base_str = (snap.stats.str_stat.base + snap.stats.str_stat.guild).max(0);
    100 + base_str * 10 + carry_bonus.max(0)
}

fn carry_pct(bag_weight: i32, max_weight: i32) -> i32 {
    ((bag_weight.max(0) as f32 / max_weight.max(1) as f32) * 100.0).round() as i32
}

fn capacity_color(pct: i32) -> Color32 {
    if pct >= 90 {
        RED
    } else if pct >= 75 {
        AMBER
    } else {
        GREEN
    }
}

fn currency_row(ui: &mut Ui, name: &str, amount: u64, accent: Color32, bold: bool) {
    ui.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.2, accent);
        ui.label(RichText::new(name).size(12.5).color(if bold { TEXT } else { TEXT_DIM }));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let txt = if bold {
                RichText::new(fmt_u64(amount)).size(13.0).strong().color(accent)
            } else {
                RichText::new(fmt_u64(amount)).size(12.5).color(TEXT)
            };
            ui.label(txt);
        });
    });
}

use crate::ui::widgets::format_num as fmt_u64;

fn currency_accent(name: &str) -> Color32 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("emerald") {
        GREEN
    } else if lower.contains("ruby") {
        Color32::from_rgb(235, 78, 120)
    } else if lower.contains("sapphire") {
        BLUE
    } else if lower.contains("platinum") || lower.contains("palladium") {
        Color32::from_rgb(185, 210, 235)
    } else if lower.contains("gold") || lower.contains("coin") || lower.contains("ticket") {
        GOLD
    } else if lower.contains("achievement") || lower.contains("honor") {
        TEAL
    } else {
        AMBER
    }
}

/// Build a 5-column spatial grid preserving exact in-game `(grid_x, grid_y)` positions
/// and leaving `None` for empty inventory slots.
fn build_spatial_grid(items: &[InventoryItem]) -> Vec<[Option<usize>; INV_COLS]> {
    if items.is_empty() {
        return Vec::new();
    }
    let max_x = items.iter().map(|i| i.grid_x).max().unwrap_or(0);
    let min_y = items.iter().map(|i| i.grid_y).min().unwrap_or(0);
    let pixel_coords = max_x >= 14;

    let mut rows: Vec<[Option<usize>; INV_COLS]> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let (row, col) = if pixel_coords {
            let c = ((item.grid_x - 14) as f32 / 81.0).round().clamp(0.0, 4.0) as usize;
            let r = ((item.grid_y - min_y) as f32 / 81.0).round().max(0.0) as usize;
            (r, c)
        } else {
            (
                item.grid_y.max(0) as usize,
                item.grid_x.clamp(0, (INV_COLS - 1) as i32) as usize,
            )
        };
        if row >= rows.len() {
            rows.resize(row + 1, [None; INV_COLS]);
        }
        if rows[row][col].is_none() {
            rows[row][col] = Some(idx);
        } else {
            // Collision fallback: place in first free cell on this row or next row
            if let Some(free_c) = rows[row].iter().position(|c| c.is_none()) {
                rows[row][free_c] = Some(idx);
            } else {
                let mut next = [None; INV_COLS];
                next[0] = Some(idx);
                rows.push(next);
            }
        }
    }
    rows
}

fn render_empty_inventory_tile(ui: &mut Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(TILE_SIZE, TILE_SIZE), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x11, 0x13, 0x1A),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, Color32::from_rgb(0x1E, 0x22, 0x2E)),
        StrokeKind::Inside,
    );
    resp
}

/// Compute the visible row range `[start..end)` intersecting `[clip_top..clip_bottom]`,
/// with 1 row of overscan above and below for smooth scrolling.
fn visible_row_range(
    grid_top: f32,
    clip_top: f32,
    clip_bottom: f32,
    total_rows: usize,
) -> Range<usize> {
    if total_rows == 0 {
        return 0..0;
    }
    let rel_top = (clip_top - grid_top).max(0.0);
    let rel_bot = (clip_bottom - grid_top).max(0.0);
    let first = ((rel_top / ROW_STEP).floor() as usize).saturating_sub(1);
    let last = (((rel_bot / ROW_STEP).ceil() as usize) + 1).min(total_rows);
    let first = first.min(last);
    first..last
}

fn render_inventory_tile(
    ui: &mut Ui,
    item: &InventoryItem,
    cached: &CachedInvItem,
    tex: Option<egui::TextureId>,
    player_level: i32,
    has_buy_order: bool,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(TILE_SIZE, TILE_SIZE), Sense::click_and_drag());

    let verdict = cached.verdict.as_ref();
    let is_upgrade = matches!(verdict.map(|v| &v.status), Some(UpgradeStatus::Upgrade));
    let is_future = matches!(
        verdict.map(|v| &v.status),
        Some(UpgradeStatus::FutureUpgrade { .. })
    );
    let is_sidegrade = matches!(verdict.map(|v| &v.status), Some(UpgradeStatus::Sidegrade));
    let is_best = verdict.is_some_and(|v| v.is_best_in_bag);

    let (border_col, border_w) = if is_upgrade {
        (GREEN, if is_best { 2.2 } else { 1.6 })
    } else if is_future {
        (AMBER, if is_best { 1.8 } else { 1.4 })
    } else if is_sidegrade {
        (TEAL, 1.3)
    } else if item.is_artifact {
        (tint(GOLD, 0.65), 1.2)
    } else if resp.hovered() {
        (BORDER_HI, 1.2)
    } else {
        (BORDER, 1.0)
    };

    let fallback = if tex.is_none() {
        cached.fallback_icon
    } else {
        ""
    };

    draw_item_sprite_box(ui, rect, tex, fallback, border_col, border_w);
    draw_rarity_sheen(ui, rect, item.is_artifact, !item.enchants.is_empty());

    let p = ui.painter();

    // Top-left filled vector gold coin for items with an active market buy order
    if has_buy_order {
        draw_gold_coin(p, Pos2::new(rect.left() + 11.0, rect.top() + 11.0));
    }

    // Top-right upgrade / future / sidegrade indicator
    if is_upgrade || is_future {
        let accent = if is_upgrade {
            Color32::from_rgb(0x34, 0xF5, 0x7A)
        } else {
            AMBER
        };
        let side = verdict.and_then(|v| v.dual_slot_tag());

        let chev_center = Pos2::new(rect.right() - 12.5, rect.top() + 12.5);
        draw_double_chevron_up(p, chev_center, accent);

        // Crisp gold #1 Best-in-Bag indicator dot above chevron
        if is_best {
            p.circle(
                Pos2::new(rect.right() - 5.5, rect.top() + 5.5),
                3.0,
                GOLD,
                Stroke::new(0.8_f32, Color32::from_black_alpha(220)),
            );
        }

        if let Some(side_lbl) = side {
            let font = FontId::monospace(13.0);
            let shadow_galley = p.layout_no_wrap(
                side_lbl.to_owned(),
                font.clone(),
                Color32::from_black_alpha(235),
            );
            let fg_galley = p.layout_no_wrap(side_lbl.to_owned(), font, accent);
            let sz = fg_galley.size();
            let base = Pos2::new(chev_center.x - 11.0 - sz.x, chev_center.y + 0.5 - sz.y * 0.5);
            for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2)] {
                p.galley(
                    base + Vec2::new(dx, dy),
                    Arc::clone(&shadow_galley),
                    Color32::from_black_alpha(235),
                );
            }
            p.galley(base, fg_galley, accent);
        }
    } else if is_sidegrade {
        let galley = p.layout_no_wrap("≈".to_owned(), FontId::monospace(13.0), TEAL);
        let sz = galley.size() + Vec2::new(5.0, 1.0);
        let badge = egui::Rect::from_min_size(
            Pos2::new(rect.right() - sz.x - 3.0, rect.top() + 3.0),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(4), Color32::from_black_alpha(195));
        p.galley(badge.center() - galley.size() / 2.0, galley, TEAL);
    }

    // Bottom-right stack count badge (`×14`) using pre-formatted cached string
    if let Some(ref txt) = cached.qty_label {
        let galley = p.layout_no_wrap(txt.clone(), FontId::monospace(10.5), TEXT);
        let sz = galley.size() + Vec2::new(6.0, 2.0);
        let badge = egui::Rect::from_min_size(
            Pos2::new(rect.right() - sz.x - 3.0, rect.bottom() - sz.y - 3.0),
            sz,
        );
        p.rect_filled(badge, CornerRadius::same(4), Color32::from_black_alpha(200));
        p.rect_stroke(
            badge,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, BORDER),
            StrokeKind::Inside,
        );
        p.galley(badge.center() - galley.size() / 2.0, galley, TEXT);
    }

    // Bottom-left item level tag (red if above player level, blue if equippable)
    if let Some(ref txt) = cached.lvl_label {
        let lvl_col = if player_level > 0 && item.item_level > player_level {
            RED
        } else {
            BLUE
        };
        let galley = p.layout_no_wrap(txt.clone(), FontId::monospace(9.5), lvl_col);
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

/// Draw a crisp filled vector gold coin (outer rim, bright face, inner embossed ring,
/// specular highlight, and dark drop shadow) for items with active market buy orders.
fn draw_gold_coin(p: &egui::Painter, center: Pos2) {
    let r = 6.5;
    // Soft dark drop shadow
    p.circle_filled(
        center + Vec2::new(0.8, 1.0),
        r + 0.8,
        Color32::from_black_alpha(200),
    );
    // Outer gold rim + dark outline
    p.circle(
        center,
        r,
        Color32::from_rgb(0xE8, 0xA8, 0x18),
        Stroke::new(1.0_f32, Color32::from_rgb(0x6B, 0x3D, 0x05)),
    );
    // Bright inner gold face
    p.circle_filled(center, r - 1.6, Color32::from_rgb(0xFD, 0xD8, 0x35));
    // Subtle inner embossed ring
    p.circle_stroke(
        center,
        r - 1.8,
        Stroke::new(0.8_f32, Color32::from_rgb(0xB8, 0x74, 0x09)),
    );
    // Specular shine highlight (top-left)
    p.circle_filled(
        center + Vec2::new(-1.8, -1.8),
        1.4,
        Color32::from_rgba_unmultiplied(0xFF, 0xFA, 0xD1, 210),
    );
    // Center embossed vertical bar (classic gold coin detail)
    p.line_segment(
        [
            Pos2::new(center.x, center.y - 2.3),
            Pos2::new(center.x, center.y + 2.3),
        ],
        Stroke::new(1.3_f32, Color32::from_rgb(0x9A, 0x5B, 0x06)),
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_row_range_handles_scroll_positions() {
        // Empty
        assert_eq!(visible_row_range(100.0, 0.0, 600.0, 0), 0..0);

        // Top of grid, 20 rows, 300px viewport (~4 rows visible + 1 overscan)
        let top = visible_row_range(100.0, 100.0, 400.0, 20);
        assert_eq!(top.start, 0);
        assert!(top.end >= 4 && top.end <= 6);

        // Scrolled down 10 rows (850px)
        let mid = visible_row_range(100.0, 950.0, 1250.0, 20);
        assert_eq!(mid.start, 9); // row 10 minus 1 overscan
        assert!(mid.end >= 14 && mid.end <= 16);

        // Small inventory (3 rows)
        let small = visible_row_range(100.0, 100.0, 800.0, 3);
        assert_eq!(small, 0..3);
    }
}
