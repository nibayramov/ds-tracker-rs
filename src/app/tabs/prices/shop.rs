//! Current Shop sub-tab: live in-game shop capture with zero-bottom sorting,
//! vs-Market delta badges, backpack ownership cross-check ("You Can Sell Here"),
//! and a Master–Inspector panel comparing this shop against other known shops.

use std::collections::HashMap;

use eframe::egui::{self, Align, Color32, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::prices::format_ago;
use crate::reader::ShopItem;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::visuals::{
    cmp_nonzero_u64, cmp_opt_i64, compact_back_bar, draw_price_item_icon, price_delta_badge,
    shop_branch_chip, INSPECTOR_WIDTH, PANE_GAP,
};

struct ShopRow {
    item: ShopItem,
    bag_qty: usize,
    /// Delta badge text + color + numeric sort score (higher = better deal for player).
    delta_badge: Option<(String, Color32)>,
    deal_score: Option<i64>,
}

fn compute_vs_market(
    shop_name: &str,
    it: &ShopItem,
    other_lowest_sell: Option<u64>,
    other_best_buy: Option<u64>,
) -> (Option<(String, Color32)>, Option<i64>) {
    let _ = shop_name;
    // Prefer comparing Buy Order if the shop is buying, else compare Sell Ask
    if it.price > 0 {
        if let Some(mkt_ask) = other_lowest_sell.filter(|&p| p > 0) {
            let pct = ((it.price as f64 - mkt_ask as f64) / mkt_ask as f64 * 100.0).round() as i64;
            if it.price < mkt_ask {
                return (Some((format!("{pct}%"), TEAL)), Some(-pct));
            } else if it.price == mkt_ask {
                return (Some(("Best".into(), GREEN)), Some(0));
            } else {
                return (
                    Some((
                        format!("+{pct}%"),
                        if pct >= 25 { RED } else { AMBER },
                    )),
                    Some(-pct),
                );
            }
        }
    }
    if it.buy_price > 0 {
        if let Some(mkt_bid) = other_best_buy.filter(|&p| p > 0) {
            let pct = ((it.buy_price as f64 - mkt_bid as f64) / mkt_bid as f64 * 100.0).round() as i64;
            if it.buy_price > mkt_bid {
                return (Some((format!("+{pct}%"), TEAL)), Some(pct));
            } else if it.buy_price == mkt_bid {
                return (Some(("Top Bid".into(), GREEN)), Some(0));
            } else {
                return (
                    Some((
                        format!("{pct}%"),
                        if pct <= -25 { RED } else { AMBER },
                    )),
                    Some(pct),
                );
            }
        }
    }
    (None, None)
}

impl TrackerApp {
    pub(super) fn render_current_shop_subtab(&mut self, ui: &mut Ui, wide: bool) {
        let Some(shop) = self.current_shop.clone() else {
            card(ui, |ui| {
                empty_state(
                    ui,
                    icons::STOREFRONT,
                    "No shop open",
                    "Open any NPC or player shop in-game to inspect its inventory, compare vs market, and auto-save prices.",
                );
            });
            return;
        };

        let bag_map: HashMap<i32, usize> = self
            .bag_items
            .iter()
            .map(|b| (b.item_id, b.count))
            .collect();

        let mut for_sale_cnt = 0usize;
        let mut buy_ord_cnt = 0usize;
        let mut sellable_here_gold: u64 = 0;
        let mut sellable_here_items = 0usize;

        let mut all_rows: Vec<ShopRow> = Vec::with_capacity(shop.items.len());
        for it in &shop.items {
            if it.price > 0 {
                for_sale_cnt += 1;
            }
            if it.buy_price > 0 {
                buy_ord_cnt += 1;
            }
            let bag_qty = bag_map.get(&it.item_id).copied().unwrap_or(0);
            if bag_qty > 0 && it.buy_price > 0 {
                sellable_here_items += 1;
                sellable_here_gold =
                    sellable_here_gold.saturating_add(it.buy_price.saturating_mul(bag_qty as u64));
            }

            // Compare against other shops in PriceDb (excluding this shop itself)
            let (other_sell, other_buy) = if let Some(sum) = self.price_db.item_market_summary(it.item_id) {
                let os = sum
                    .sell_listings
                    .iter()
                    .find(|e| !e.shop_name.eq_ignore_ascii_case(&shop.shop_name))
                    .map(|e| e.price);
                let ob = sum
                    .buy_listings
                    .iter()
                    .find(|e| !e.shop_name.eq_ignore_ascii_case(&shop.shop_name))
                    .map(|e| e.price);
                (os, ob)
            } else {
                (None, None)
            };

            let (delta_badge, deal_score) =
                compute_vs_market(&shop.shop_name, it, other_sell, other_buy);

            all_rows.push(ShopRow {
                item: it.clone(),
                bag_qty,
                delta_badge,
                deal_score,
            });
        }

        // Top summary strip
        stat_strip(
            ui,
            &[
                ("Shop", shop.shop_name.clone(), TEAL),
                ("For Sale", format!("{for_sale_cnt}"), SELL),
                ("Buy Orders", format!("{buy_ord_cnt}"), BUY),
                (
                    "Sellable Here",
                    if sellable_here_gold > 0 {
                        format!("{} ({sellable_here_items})", gold(sellable_here_gold))
                    } else {
                        "—".into()
                    },
                    if sellable_here_gold > 0 { BUY } else { TEXT_FAINT },
                ),
            ],
        );

        // Filter
        let q = self.prices_ui.shop_search.trim().to_lowercase();
        let mut rows: Vec<ShopRow> = all_rows
            .into_iter()
            .filter(|r| q.is_empty() || r.item.name.to_lowercase().contains(&q))
            .filter(|r| match self.prices_ui.shop_filter {
                ShopFilter::All => true,
                ShopFilter::ForSale => r.item.price > 0,
                ShopFilter::BuyOrders => r.item.buy_price > 0,
                ShopFilter::InBag => r.bag_qty > 0,
            })
            .collect();

        // Sort (zeros ALWAYS at bottom!)
        let asc = self.shop_sort_asc;
        rows.sort_by(|a, b| match self.shop_sort {
            ShopSort::Item => {
                let o = a.item.name.to_lowercase().cmp(&b.item.name.to_lowercase());
                if asc { o } else { o.reverse() }
            }
            ShopSort::Price => cmp_nonzero_u64(a.item.price, b.item.price, asc),
            ShopSort::BuyOrder => cmp_nonzero_u64(a.item.buy_price, b.item.buy_price, asc),
            ShopSort::Qty => {
                let o = a.item.qty.cmp(&b.item.qty);
                if asc { o } else { o.reverse() }
            }
            ShopSort::VsMarket => cmp_opt_i64(a.deal_score, b.deal_score, asc),
        });

        // Auto-select first item in wide mode
        if wide && self.prices_ui.shop_selected_item.is_none() {
            if let Some(first) = rows.first() {
                self.prices_ui.shop_selected_item = Some(first.item.item_id);
            }
        }

        // Compact back-navigation
        if !wide && self.prices_ui.compact_detail {
            if let Some(sel_id) = self.prices_ui.shop_selected_item {
                if let Some(sel_row) = rows.iter().find(|r| r.item.item_id == sel_id) {
                    if compact_back_bar(ui, &sel_row.item.name) {
                        self.prices_ui.compact_detail = false;
                    } else {
                        self.render_shop_inspector(ui, &shop.shop_name, sel_row);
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
                        self.render_shop_table(ui, &rows, wide);
                    },
                );
                ui.add_space(PANE_GAP);
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        let sel = self
                            .prices_ui
                            .shop_selected_item
                            .and_then(|id| rows.iter().find(|r| r.item.item_id == id));
                        if let Some(sel_row) = sel {
                            self.render_shop_inspector(ui, &shop.shop_name, sel_row);
                        } else {
                            card(ui, |ui| {
                                empty_state(
                                    ui,
                                    icons::STOREFRONT,
                                    "Select a shop item",
                                    "Click any row to compare this shop's prices against other recorded shops.",
                                );
                            });
                        }
                    },
                );
            });
        } else {
            self.render_shop_table(ui, &rows, wide);
        }
    }

    fn render_shop_table(&mut self, ui: &mut Ui, rows: &[ShopRow], wide: bool) {
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            if rows.is_empty() {
                empty_state(
                    ui,
                    icons::MAGNIFYING_GLASS,
                    "No matching shop items",
                    "Try clearing your search or switching back to All.",
                );
                return;
            }

            let avail_h = ui.available_height().max(200.0);
            let mut clicked_id: Option<i32> = None;

            TableBuilder::new(ui)
                .id_salt("current_shop_table_v2")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .sense(egui::Sense::click())
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(140.0).clip(true)) // Item
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // For Sale
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Buy Ord
                .column(Column::initial(74.0).at_least(58.0).clip(true)) // vs Market
                .column(Column::initial(54.0).at_least(42.0).clip(true)) // Qty
                .column(Column::exact(32.0)) // Web
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "Item",
                            ShopSort::Item,
                            &mut self.shop_sort,
                            &mut self.shop_sort_asc,
                            true,
                        );
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "For Sale",
                                ShopSort::Price,
                                &mut self.shop_sort,
                                &mut self.shop_sort_asc,
                                true,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Buy Ord",
                                ShopSort::BuyOrder,
                                &mut self.shop_sort,
                                &mut self.shop_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "vs Mkt",
                            ShopSort::VsMarket,
                            &mut self.shop_sort,
                            &mut self.shop_sort_asc,
                            false,
                        );
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Qty",
                                ShopSort::Qty,
                                &mut self.shop_sort,
                                &mut self.shop_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        header_text(ui, "Web");
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let r = &rows[row.index()];
                        let it = &r.item;
                        let is_sel = self.prices_ui.shop_selected_item == Some(it.item_id);
                        row.set_selected(is_sel);

                        let tex = self.resolve_item_texture(&ctx, it.item_id);
                        row.col(|ui| {
                            draw_price_item_icon(ui, 20.0, tex, &it.name, GOLD);
                            let resp = label_trunc(
                                ui,
                                RichText::new(&it.name).color(if is_sel { GOLD } else { TEXT }),
                            )
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                clicked_id = Some(it.item_id);
                            }
                            if r.bag_qty > 0 {
                                pill(ui, format!("Bag ×{}", r.bag_qty), TEAL);
                            }
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if it.price > 0 {
                                    label_nowrap(ui, mono(format_num(it.price), SELL).strong());
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if it.buy_price > 0 {
                                    label_nowrap(ui, mono(format_num(it.buy_price), BUY).strong());
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            if let Some((ref txt, col)) = r.delta_badge {
                                price_delta_badge(ui, txt, col);
                            } else {
                                dash(ui);
                            }
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(
                                    ui,
                                    mono(
                                        format!("x{}", format_num(it.qty.max(0) as u64)),
                                        TEXT_DIM,
                                    ),
                                );
                            });
                        });
                        row.col(|ui| {
                            if icon_button(ui, icons::GLOBE, "Check live web price").clicked() {
                                self.pending.push(UiAction::WebSearch(it.name.clone()));
                            }
                        });
                        if row.response().clicked() {
                            clicked_id = Some(it.item_id);
                        }
                    });
                });

            if let Some(id) = clicked_id {
                self.prices_ui.shop_selected_item = Some(id);
                if !wide {
                    self.prices_ui.compact_detail = true;
                }
            }
        });
    }

    fn render_shop_inspector(&mut self, ui: &mut Ui, shop_name: &str, r: &ShopRow) {
        let ctx = ui.ctx().clone();
        let it = &r.item;
        let tex = self.resolve_item_texture(&ctx, it.item_id);
        let summary = self.price_db.item_market_summary(it.item_id);

        card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("shop_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_price_item_icon(ui, 42.0, tex, &it.name, GOLD);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            label_trunc(
                                ui,
                                RichText::new(&it.name)
                                    .size(SIZE_TITLE)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.horizontal_wrapped(|ui| {
                                if r.bag_qty > 0 {
                                    pill(ui, format!("In Bag ×{}", r.bag_qty), TEAL);
                                }
                                if let Some((ref txt, col)) = r.delta_badge {
                                    price_delta_badge(ui, txt, col);
                                }
                            });
                        });
                    });

                    if !it.description.is_empty() {
                        ui.add_space(6.0);
                        egui::Frame::NONE
                            .fill(SURFACE_HI)
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(small(&it.description, TEXT_DIM));
                            });
                    }

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        stat_tile(
                            ui,
                            "This Shop Ask",
                            if it.price > 0 {
                                gold(it.price)
                            } else {
                                "—".into()
                            },
                            SELL,
                        );
                        ui.add_space(12.0);
                        stat_tile(
                            ui,
                            "This Shop Buy",
                            if it.buy_price > 0 {
                                gold(it.buy_price)
                            } else {
                                "—".into()
                            },
                            BUY,
                        );
                    });

                    if r.bag_qty > 0 && it.buy_price > 0 {
                        ui.add_space(6.0);
                        let payout = it.buy_price.saturating_mul(r.bag_qty as u64);
                        label_nowrap(
                            ui,
                            small(
                                format!("Selling your ×{} here yields {}", r.bag_qty, gold(payout)),
                                TEAL,
                            ),
                        );
                    }

                    ui.add_space(8.0);
                    if ghost_button(ui, format!("{} Search Live Market", icons::GLOBE), GOLD)
                        .clicked()
                    {
                        self.pending.push(UiAction::WebSearch(it.name.clone()));
                    }

                    // Other known shops from PriceDb
                    if let Some(sum) = summary {
                        let other_sells: Vec<_> = sum
                            .sell_listings
                            .iter()
                            .filter(|e| !e.shop_name.eq_ignore_ascii_case(shop_name))
                            .collect();
                        let other_buys: Vec<_> = sum
                            .buy_listings
                            .iter()
                            .filter(|e| !e.shop_name.eq_ignore_ascii_case(shop_name))
                            .collect();

                        ui.add_space(10.0);
                        section_title(ui, &format!("Other Shops Selling ({})", other_sells.len()));
                        ui.add_space(4.0);
                        if other_sells.is_empty() {
                            label_nowrap(ui, small("No other sell listings recorded.", TEXT_FAINT));
                        } else {
                            for (i, e) in other_sells.iter().enumerate() {
                                let branches = self.ranked_shop_branches(
                                    &e.shop_name,
                                    e.location_id,
                                    &e.location,
                                    &[],
                                );
                                ui.horizontal(|ui| {
                                    label_nowrap(ui, mono(gold(e.price), SELL).strong());
                                    label_trunc(ui, small(&e.shop_name, TEXT_DIM));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        label_nowrap(
                                            ui,
                                            small(format_ago(e.timestamp_secs), TEXT_FAINT),
                                        );
                                        if let Some(lid) = shop_branch_chip(
                                            ui,
                                            ("shop_sell", e.item_id, i, &e.shop_name),
                                            &e.shop_name,
                                            &branches,
                                        ) {
                                            self.pending.push(UiAction::MoveTo(
                                                lid,
                                                e.shop_name.clone(),
                                            ));
                                        }
                                    });
                                });
                            }
                        }

                        ui.add_space(10.0);
                        section_title(ui, &format!("Other Buy Orders ({})", other_buys.len()));
                        ui.add_space(4.0);
                        if other_buys.is_empty() {
                            label_nowrap(ui, small("No other buy orders recorded.", TEXT_FAINT));
                        } else {
                            for (i, e) in other_buys.iter().enumerate() {
                                let branches = self.ranked_shop_branches(
                                    &e.shop_name,
                                    e.location_id,
                                    &e.location,
                                    &[],
                                );
                                ui.horizontal(|ui| {
                                    label_nowrap(ui, mono(gold(e.price), BUY).strong());
                                    label_trunc(ui, small(&e.shop_name, TEXT_DIM));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        label_nowrap(
                                            ui,
                                            small(format_ago(e.timestamp_secs), TEXT_FAINT),
                                        );
                                        if let Some(lid) = shop_branch_chip(
                                            ui,
                                            ("shop_buy", e.item_id, i, &e.shop_name),
                                            &e.shop_name,
                                            &branches,
                                        ) {
                                            self.pending.push(UiAction::MoveTo(
                                                lid,
                                                e.shop_name.clone(),
                                            ));
                                        }
                                    });
                                });
                            }
                        }
                    }
                });
        });
    }
}
