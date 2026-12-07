//! My Bag sub-tab: instant-sell valuation (highest Buy Orders) alongside Market Ask reference,
//! Untradable ([Soulbound]) handling, Master–Inspector ranked buyer selector, and a
//! Sell Route (By Shop) view grouping bag items by destination shop.

use std::collections::HashMap;

use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::prices::{format_ago, ItemMarketSummary};
use crate::reader::BagItem;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::visuals::{
    cmp_nonzero_u64, compact_back_bar, draw_price_item_icon, selectable_inspector_row,
    shop_branch_chip, INSPECTOR_WIDTH, PANE_GAP,
};

struct BagRow {
    item: BagItem,
    soulbound: bool,
    summary: Option<ItemMarketSummary>,
    selected_buy_price: u64,
    selected_shop_name: String,
    selected_town: String,
    selected_loc_id: i32,
    buyer_count: usize,
    market_ask: u64,
}

#[derive(Clone, Debug)]
struct SellRouteItem {
    item_id: i32,
    name: String,
    qty: usize,
    unit_price: u64,
    total: u64,
}

#[derive(Clone, Debug)]
struct SellRouteStop {
    shop_name: String,
    town: String,
    loc_id: i32,
    total_gold: u64,
    items: Vec<SellRouteItem>,
}

fn build_sell_route(rows: &[BagRow]) -> Vec<SellRouteStop> {
    let mut by_shop: HashMap<String, SellRouteStop> = HashMap::new();
    for r in rows {
        if r.soulbound || r.selected_buy_price == 0 || r.selected_shop_name.is_empty() {
            continue;
        }
        let key = r.selected_shop_name.to_lowercase();
        let total = r.selected_buy_price.saturating_mul(r.item.count as u64);
        let stop = by_shop.entry(key).or_insert_with(|| SellRouteStop {
            shop_name: r.selected_shop_name.clone(),
            town: r.selected_town.clone(),
            loc_id: r.selected_loc_id,
            total_gold: 0,
            items: Vec::new(),
        });
        if stop.loc_id <= 0 && r.selected_loc_id > 0 {
            stop.loc_id = r.selected_loc_id;
        }
        if stop.town.is_empty() && !r.selected_town.is_empty() {
            stop.town = r.selected_town.clone();
        }
        stop.total_gold = stop.total_gold.saturating_add(total);
        stop.items.push(SellRouteItem {
            item_id: r.item.item_id,
            name: r.item.name.clone(),
            qty: r.item.count,
            unit_price: r.selected_buy_price,
            total,
        });
    }
    let mut stops: Vec<SellRouteStop> = by_shop.into_values().collect();
    for s in &mut stops {
        s.items.sort_by(|a, b| b.total.cmp(&a.total));
    }
    stops.sort_by(|a, b| b.total_gold.cmp(&a.total_gold));
    stops
}

impl TrackerApp {
    pub(super) fn render_bag_value_subtab(&mut self, ui: &mut Ui, wide: bool) {
        let q = self.prices_ui.bag_search.trim().to_lowercase();

        let mut total_instant_sell: u64 = 0;
        let mut total_market_ask: u64 = 0;
        let mut tradable_unique: usize = 0;
        let mut priced_unique: usize = 0;

        let mut all_rows: Vec<BagRow> = Vec::with_capacity(self.bag_items.len());
        for b in &self.bag_items {
            let soulbound = b.name.contains("[Soulbound]");
            let sum = self.price_db.item_market_summary(b.item_id);
            let market_ask = sum.as_ref().and_then(|s| s.lowest_sell).unwrap_or(0);

            let (sel_price, sel_shop, sel_town, sel_loc, buyer_count) = if soulbound {
                (0, String::new(), String::new(), 0, 0)
            } else if let Some(ref s) = sum {
                let n = s.buy_listings.len();
                if n > 0 {
                    let idx = self
                        .bag_market_idx
                        .get(&b.item_id)
                        .copied()
                        .unwrap_or(0)
                        % n;
                    let target = &s.buy_listings[idx];
                    let lid = self.resolve_location_id(target.location_id, &target.location);
                    (
                        target.price,
                        target.shop_name.clone(),
                        target.location.clone(),
                        lid,
                        n,
                    )
                } else {
                    (0, String::new(), String::new(), 0, 0)
                }
            } else {
                (0, String::new(), String::new(), 0, 0)
            };

            if !soulbound {
                tradable_unique += 1;
                if sel_price > 0 {
                    priced_unique += 1;
                    total_instant_sell =
                        total_instant_sell.saturating_add(sel_price.saturating_mul(b.count as u64));
                }
                if market_ask > 0 {
                    total_market_ask =
                        total_market_ask.saturating_add(market_ask.saturating_mul(b.count as u64));
                }
            }

            all_rows.push(BagRow {
                item: b.clone(),
                soulbound,
                summary: sum,
                selected_buy_price: sel_price,
                selected_shop_name: sel_shop,
                selected_town: sel_town,
                selected_loc_id: sel_loc,
                buyer_count,
                market_ask,
            });
        }

        // Top summary + Sync Live Buyers
        let mut trigger_bag_sync = false;
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                stat_tile(ui, "Instant Sell", gold(total_instant_sell), BUY);
                ui.add_space(16.0);
                stat_tile(
                    ui,
                    "Market Ask Ref",
                    if total_market_ask > 0 {
                        gold(total_market_ask)
                    } else {
                        "—".into()
                    },
                    SELL,
                );
                ui.add_space(16.0);
                stat_tile(
                    ui,
                    "Tradable Priced",
                    format!("{priced_unique} / {tradable_unique}"),
                    TEXT,
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sync_lbl = if self.bag_sync_running {
                        format!("Syncing {}/{}…", self.bag_sync_done, self.bag_sync_total)
                    } else {
                        format!("{} Sync Live Buyers", icons::ARROWS_CLOCKWISE)
                    };
                    if primary_button(ui, &sync_lbl, !self.bag_sync_running)
                        .on_hover_text(
                            "Fetch live Buy Orders & #Locations from darkswords.net for all tradable bag items",
                        )
                        .clicked()
                    {
                        trigger_bag_sync = true;
                    }
                    if self.bag_sync_running {
                        let ratio = if self.bag_sync_total > 0 {
                            self.bag_sync_done as f32 / self.bag_sync_total as f32
                        } else {
                            0.0
                        };
                        progress(ui, ratio, GOLD, 72.0, 6.0);
                    }
                });
            });

            if !self.bag_sync_progress.is_empty() {
                ui.add_space(4.0);
                label_trunc(ui, small(&self.bag_sync_progress, TEAL));
            }
        });

        if trigger_bag_sync {
            self.start_bag_market_sync();
        }

        // Apply search & filter
        let mut rows: Vec<BagRow> = all_rows
            .into_iter()
            .filter(|r| q.is_empty() || r.item.name.to_lowercase().contains(&q))
            .filter(|r| match self.prices_ui.bag_filter {
                BagFilter::All => true,
                BagFilter::HasBuyer => !r.soulbound && r.selected_buy_price > 0,
                BagFilter::NoBuyer => !r.soulbound && r.selected_buy_price == 0,
                BagFilter::TradableOnly => !r.soulbound,
            })
            .collect();

        // Sell Route (By Shop) view mode
        if self.prices_ui.bag_view == BagViewMode::SellRoute {
            self.render_bag_sell_route(ui, &rows);
            return;
        }

        // Sort rows for By Item table
        let asc = self.bag_sort_asc;
        rows.sort_by(|a, b| {
            let va = a.selected_buy_price.saturating_mul(a.item.count as u64);
            let vb = b.selected_buy_price.saturating_mul(b.item.count as u64);
            match self.bag_sort {
                BagSort::Item => {
                    let o = a.item.name.to_lowercase().cmp(&b.item.name.to_lowercase());
                    if asc { o } else { o.reverse() }
                }
                BagSort::Qty => {
                    let o = a.item.count.cmp(&b.item.count);
                    if asc { o } else { o.reverse() }
                }
                BagSort::UnitPrice => cmp_nonzero_u64(a.selected_buy_price, b.selected_buy_price, asc),
                BagSort::MarketAsk => cmp_nonzero_u64(a.market_ask, b.market_ask, asc),
                BagSort::TotalValue => cmp_nonzero_u64(va, vb, asc),
            }
        });

        // Auto-select first item in wide mode
        if wide && self.prices_ui.bag_selected_item.is_none() {
            if let Some(first) = rows.first() {
                self.prices_ui.bag_selected_item = Some(first.item.item_id);
            }
        }

        // Compact back-navigation
        if !wide && self.prices_ui.compact_detail {
            if let Some(sel_id) = self.prices_ui.bag_selected_item {
                if let Some(sel_row) = rows.iter().find(|r| r.item.item_id == sel_id) {
                    if compact_back_bar(ui, &sel_row.item.name) {
                        self.prices_ui.compact_detail = false;
                    } else {
                        self.render_bag_inspector(ui, sel_row);
                    }
                    return;
                }
            }
        }

        let avail_h = ui.available_height().max(220.0);
        if wide {
            let total_w = ui.available_width();
            let left_w = (total_w - INSPECTOR_WIDTH - PANE_GAP).max(360.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        self.render_bag_table(ui, &rows, wide);
                    },
                );
                ui.add_space(PANE_GAP);
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        let sel = self
                            .prices_ui
                            .bag_selected_item
                            .and_then(|id| rows.iter().find(|r| r.item.item_id == id));
                        if let Some(sel_row) = sel {
                            self.render_bag_inspector(ui, sel_row);
                        } else {
                            card(ui, |ui| {
                                empty_state(
                                    ui,
                                    icons::BACKPACK,
                                    "Select a backpack item",
                                    "Click any item to compare buyers and pick your sell target.",
                                );
                            });
                        }
                    },
                );
            });
        } else {
            self.render_bag_table(ui, &rows, wide);
        }
    }

    fn render_bag_table(&mut self, ui: &mut Ui, rows: &[BagRow], wide: bool) {
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            if rows.is_empty() {
                empty_state(
                    ui,
                    icons::BACKPACK,
                    "No backpack items found",
                    if self.snapshot.is_none() {
                        "Connect to DarkSwords.exe to inspect and valuate your backpack."
                    } else {
                        "Your backpack is empty or no items match the filter."
                    },
                );
                return;
            }

            let avail_h = ui.available_height().max(200.0);
            let mut clicked_id: Option<i32> = None;

            TableBuilder::new(ui)
                .id_salt("bag_value_table_v2")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .sense(egui::Sense::click())
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(140.0).clip(true)) // Item
                .column(Column::initial(48.0).at_least(38.0).clip(true)) // Qty
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Shop Pays
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Est Total
                .column(Column::initial(150.0).at_least(100.0).clip(true)) // Buyer
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "Item",
                            BagSort::Item,
                            &mut self.bag_sort,
                            &mut self.bag_sort_asc,
                            true,
                        );
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Qty",
                                BagSort::Qty,
                                &mut self.bag_sort,
                                &mut self.bag_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Shop Pays",
                                BagSort::UnitPrice,
                                &mut self.bag_sort,
                                &mut self.bag_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Est. Total",
                                BagSort::TotalValue,
                                &mut self.bag_sort,
                                &mut self.bag_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        header_text(ui, "Target Buyer");
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let r = &rows[row.index()];
                        let is_sel = self.prices_ui.bag_selected_item == Some(r.item.item_id);
                        row.set_selected(is_sel);

                        let tex = self.resolve_item_texture(&ctx, r.item.item_id);
                        row.col(|ui| {
                            draw_price_item_icon(ui, 20.0, tex, &r.item.name, BUY);
                            let resp = label_trunc(
                                ui,
                                RichText::new(&r.item.name)
                                    .color(if is_sel { GOLD } else { TEXT }),
                            )
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                clicked_id = Some(r.item.item_id);
                            }
                            if r.soulbound {
                                pill(ui, "Untradable", TEXT_FAINT);
                            }
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("x{}", r.item.count), TEXT_DIM));
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if r.selected_buy_price > 0 {
                                    label_nowrap(ui, mono(format_num(r.selected_buy_price), BUY));
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if r.soulbound {
                                    dash(ui);
                                } else if r.selected_buy_price > 0 {
                                    let est = r
                                        .selected_buy_price
                                        .saturating_mul(r.item.count as u64);
                                    label_nowrap(ui, mono(gold(est), GOLD).strong());
                                } else {
                                    label_nowrap(ui, small("no buyer", TEXT_FAINT));
                                }
                            });
                        });
                        row.col(|ui| {
                            if r.soulbound {
                                dash(ui);
                            } else if r.selected_buy_price > 0 {
                                let branches = self.ranked_shop_branches(
                                    &r.selected_shop_name,
                                    r.selected_loc_id,
                                    &r.selected_town,
                                    &[],
                                );
                                if let Some(lid) = shop_branch_chip(
                                    ui,
                                    ("bag_tbl", r.item.item_id, &r.selected_shop_name),
                                    &r.selected_shop_name,
                                    &branches,
                                ) {
                                    self.pending.push(UiAction::MoveTo(
                                        lid,
                                        r.selected_shop_name.clone(),
                                    ));
                                }
                                let suffix = if r.buyer_count > 1 {
                                    format!(" (+{})", r.buyer_count - 1)
                                } else {
                                    String::new()
                                };
                                if label_trunc(
                                    ui,
                                    small(format!("{}{}", r.selected_shop_name, suffix), BUY),
                                )
                                .interact(egui::Sense::click())
                                .clicked()
                                {
                                    clicked_id = Some(r.item.item_id);
                                }
                            } else {
                                dash(ui);
                            }
                        });
                        if row.response().clicked() {
                            clicked_id = Some(r.item.item_id);
                        }
                    });
                });

            if let Some(id) = clicked_id {
                self.prices_ui.bag_selected_item = Some(id);
                if !wide {
                    self.prices_ui.compact_detail = true;
                }
            }
        });
    }

    fn render_bag_inspector(&mut self, ui: &mut Ui, r: &BagRow) {
        let ctx = ui.ctx().clone();
        let tex = self.resolve_item_texture(&ctx, r.item.item_id);
        let mut pick_buyer_idx: Option<usize> = None;

        card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("bag_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_price_item_icon(ui, 42.0, tex, &r.item.name, BUY);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            label_trunc(
                                ui,
                                RichText::new(&r.item.name)
                                    .size(SIZE_TITLE)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.horizontal_wrapped(|ui| {
                                pill(ui, format!("In Bag ×{}", r.item.count), GOLD);
                                if r.soulbound {
                                    pill(ui, "Untradable", TEXT_FAINT);
                                }
                            });
                        });
                    });

                    ui.add_space(8.0);
                    if !r.soulbound {
                        let est = r
                            .selected_buy_price
                            .saturating_mul(r.item.count as u64);
                        ui.horizontal_wrapped(|ui| {
                            stat_tile(
                                ui,
                                "Est. Sell",
                                if est > 0 { gold(est) } else { "—".into() },
                                BUY,
                            );
                            ui.add_space(12.0);
                            stat_tile(
                                ui,
                                "Market Ask",
                                if r.market_ask > 0 {
                                    gold(r.market_ask)
                                } else {
                                    "—".into()
                                },
                                SELL,
                            );
                            if r.selected_buy_price > 0 && r.market_ask > 0 {
                                let ratio = (r.selected_buy_price as f64 / r.market_ask as f64
                                    * 100.0)
                                    .round() as i64;
                                ui.add_space(12.0);
                                stat_tile(
                                    ui,
                                    "% of Ask",
                                    format!("{ratio}%"),
                                    if ratio >= 85 {
                                        TEAL
                                    } else if ratio >= 60 {
                                        GOLD
                                    } else {
                                        AMBER
                                    },
                                );
                            }
                        });

                        ui.add_space(8.0);
                        if ghost_button(ui, format!("{} Search Live Market", icons::GLOBE), GOLD)
                            .clicked()
                        {
                            self.pending.push(UiAction::WebSearch(r.item.name.clone()));
                        }

                        ui.add_space(10.0);
                        let buyers = r
                            .summary
                            .as_ref()
                            .map(|s| s.buy_listings.as_slice())
                            .unwrap_or(&[]);
                        section_title(ui, &format!("Ranked Buyers ({})", buyers.len()));
                        ui.add_space(4.0);

                        if buyers.is_empty() {
                            label_nowrap(
                                ui,
                                small(
                                    "No buy orders recorded. Click Sync Live Buyers or Search Live Market.",
                                    TEXT_FAINT,
                                ),
                            );
                        } else {
                            let cur_idx = self
                                .bag_market_idx
                                .get(&r.item.item_id)
                                .copied()
                                .unwrap_or(0)
                                % buyers.len();
                            for (i, b) in buyers.iter().enumerate() {
                                let selected = i == cur_idx;
                                let branches = self.ranked_shop_branches(
                                    &b.shop_name,
                                    b.location_id,
                                    &b.location,
                                    &[],
                                );
                                let resp = selectable_inspector_row(ui, selected, BUY, |ui| {
                                    ui.horizontal(|ui| {
                                        label_nowrap(
                                            ui,
                                            mono(gold(b.price), BUY).strong(),
                                        );
                                        label_trunc(ui, small(&b.shop_name, TEXT));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if let Some(lid) = shop_branch_chip(
                                                    ui,
                                                    ("bag_insp", r.item.item_id, i, &b.shop_name),
                                                    &b.shop_name,
                                                    &branches,
                                                ) {
                                                    self.pending.push(UiAction::MoveTo(
                                                        lid,
                                                        b.shop_name.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        let town = branches
                                            .first()
                                            .map(|br| br.town.as_str())
                                            .filter(|t| !t.is_empty())
                                            .or_else(|| {
                                                if b.location.is_empty() {
                                                    None
                                                } else {
                                                    Some(b.location.as_str())
                                                }
                                            })
                                            .unwrap_or("Unknown town");
                                        label_trunc(ui, small(town, TEXT_FAINT));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                label_nowrap(
                                                    ui,
                                                    small(format_ago(b.timestamp_secs), TEXT_FAINT),
                                                );
                                            },
                                        );
                                    });
                                });
                                if resp.clicked() {
                                    pick_buyer_idx = Some(i);
                                }
                                ui.add_space(4.0);
                            }
                        }
                    } else {
                        label_nowrap(
                            ui,
                            small("Soulbound items cannot be sold to player shops.", TEXT_FAINT),
                        );
                    }
                });
        });

        if let Some(idx) = pick_buyer_idx {
            self.bag_market_idx.insert(r.item.item_id, idx);
        }
    }

    fn render_bag_sell_route(&mut self, ui: &mut Ui, rows: &[BagRow]) {
        let ctx = ui.ctx().clone();
        let stops = build_sell_route(rows);

        if stops.is_empty() {
            card(ui, |ui| {
                empty_state(
                    ui,
                    icons::MAP_TRIFOLD,
                    "No sell route available",
                    "Click \"Sync Live Buyers\" above to find player shops buying your backpack items.",
                );
            });
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("bag_sell_route_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for (i, stop) in stops.iter().enumerate() {
                    let branches = self.ranked_shop_branches(
                        &stop.shop_name,
                        stop.loc_id,
                        &stop.town,
                        &[],
                    );
                    let display_town = branches
                        .first()
                        .map(|br| br.town.as_str())
                        .filter(|t| !t.is_empty())
                        .unwrap_or(&stop.town);
                    card(ui, |ui| {
                        ui.horizontal(|ui| {
                            pill(ui, format!("Stop #{}", i + 1), TEAL);
                            label_trunc(
                                ui,
                                RichText::new(&stop.shop_name)
                                    .size(SIZE_TITLE)
                                    .strong()
                                    .color(TEXT),
                            );
                            if !display_town.is_empty() {
                                label_trunc(ui, small(display_town, TEXT_DIM));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(lid) = shop_branch_chip(
                                    ui,
                                    ("sell_route", i, &stop.shop_name),
                                    &stop.shop_name,
                                    &branches,
                                ) {
                                    self.pending.push(UiAction::MoveTo(
                                        lid,
                                        stop.shop_name.clone(),
                                    ));
                                }
                                ui.add_space(6.0);
                                label_nowrap(ui, mono(gold(stop.total_gold), GOLD).strong());
                            });
                        });

                        ui.add_space(6.0);
                        for it in &stop.items {
                            let tex = self.resolve_item_texture(&ctx, it.item_id);
                            ui.horizontal(|ui| {
                                draw_price_item_icon(ui, 18.0, tex, &it.name, BUY);
                                label_trunc(ui, RichText::new(&it.name).color(TEXT));
                                label_nowrap(ui, mono(format!("x{}", it.qty), TEXT_DIM));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(ui, mono(gold(it.total), BUY).strong());
                                    label_nowrap(
                                        ui,
                                        small(format!("@ {}", format_num(it.unit_price)), TEXT_FAINT),
                                    );
                                });
                            });
                        }
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sell_route_groups_by_selected_buyer() {
        let rows = vec![
            BagRow {
                item: BagItem { item_id: 1, name: "Wolf Pelt".into(), count: 10 },
                soulbound: false,
                summary: None,
                selected_buy_price: 80,
                selected_shop_name: "Northgate".into(),
                selected_town: "Frostmere".into(),
                selected_loc_id: 3310,
                buyer_count: 1,
                market_ask: 100,
            },
            BagRow {
                item: BagItem { item_id: 2, name: "Dog Fang".into(), count: 5 },
                soulbound: false,
                summary: None,
                selected_buy_price: 100,
                selected_shop_name: "Northgate".into(),
                selected_town: "Frostmere".into(),
                selected_loc_id: 3310,
                buyer_count: 1,
                market_ask: 120,
            },
            BagRow {
                item: BagItem { item_id: 3, name: "Relic [Soulbound]".into(), count: 1 },
                soulbound: true,
                summary: None,
                selected_buy_price: 9999,
                selected_shop_name: "Northgate".into(),
                selected_town: "Frostmere".into(),
                selected_loc_id: 3310,
                buyer_count: 1,
                market_ask: 0,
            },
        ];

        let stops = build_sell_route(&rows);
        assert_eq!(stops.len(), 1);
        assert_eq!(stops[0].shop_name, "Northgate");
        assert_eq!(stops[0].items.len(), 2);
        assert_eq!(stops[0].total_gold, 10 * 80 + 5 * 100);
    }
}
