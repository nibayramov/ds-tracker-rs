//! Price Ledger sub-tab (formerly Local DB): virtualized TableBuilder over logically
//! separated Ask (For Sale) & Bid (Buy Order) summaries, with Flip detection and a
//! Master–Inspector pane displaying split shop tables and single-item removal.

use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::prices::{format_ago, ItemMarketSummary};
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use super::visuals::{
    cmp_nonzero_u64, cmp_opt_i64, compact_back_bar, draw_price_item_icon, shop_branch_chip,
    INSPECTOR_WIDTH, PANE_GAP,
};

impl TrackerApp {
    pub(super) fn render_ledger_subtab(&mut self, ui: &mut Ui, wide: bool) {
        let q = self.prices_ui.ledger_search.trim().to_lowercase();
        let mut rows: Vec<ItemMarketSummary> = self.price_db.market_summaries();

        if !q.is_empty() {
            rows.retain(|s| {
                s.item_name.to_lowercase().contains(&q)
                    || s.sell_listings
                        .iter()
                        .any(|l| l.shop_name.to_lowercase().contains(&q))
                    || s.buy_listings
                        .iter()
                        .any(|l| l.shop_name.to_lowercase().contains(&q))
            });
        }

        rows.retain(|s| match self.prices_ui.ledger_filter {
            LedgerFilter::All => true,
            LedgerFilter::HasSell => s.lowest_sell.is_some(),
            LedgerFilter::HasBuy => s.best_buy.is_some(),
            LedgerFilter::Flips => s.flip_profit().map(|p| p > 0).unwrap_or(false),
        });

        let asc = self.prices_ui.ledger_sort_asc;
        rows.sort_by(|a, b| match self.prices_ui.ledger_sort {
            PriceSort::Name => {
                let o = a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase());
                if asc { o } else { o.reverse() }
            }
            PriceSort::LowestAsk => {
                cmp_nonzero_u64(a.lowest_sell.unwrap_or(0), b.lowest_sell.unwrap_or(0), asc)
            }
            PriceSort::BestBuy => {
                cmp_nonzero_u64(a.best_buy.unwrap_or(0), b.best_buy.unwrap_or(0), asc)
            }
            PriceSort::Spread => cmp_opt_i64(a.flip_profit(), b.flip_profit(), asc),
            PriceSort::MostShops => {
                let o = a.unique_shops.cmp(&b.unique_shops);
                if asc { o } else { o.reverse() }
            }
            PriceSort::Updated => {
                let o = a.latest_ts.cmp(&b.latest_ts);
                if asc { o } else { o.reverse() }
            }
        });

        // Auto-select first item in wide mode
        if wide && self.prices_ui.ledger_selected_item.is_none() {
            if let Some(first) = rows.first() {
                self.prices_ui.ledger_selected_item = Some(first.item_id);
            }
        }

        // Compact back-navigation
        if !wide && self.prices_ui.compact_detail {
            if let Some(sel_id) = self.prices_ui.ledger_selected_item {
                if let Some(sel_sum) = rows.iter().find(|s| s.item_id == sel_id).cloned() {
                    if compact_back_bar(ui, &sel_sum.item_name) {
                        self.prices_ui.compact_detail = false;
                    } else {
                        self.render_ledger_inspector(ui, &sel_sum);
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
                        self.render_ledger_table(ui, &rows, wide);
                    },
                );
                ui.add_space(PANE_GAP);
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        let sel = self
                            .prices_ui
                            .ledger_selected_item
                            .and_then(|id| rows.iter().find(|s| s.item_id == id))
                            .cloned();
                        if let Some(sel_sum) = sel {
                            self.render_ledger_inspector(ui, &sel_sum);
                        } else {
                            card(ui, |ui| {
                                empty_state(
                                    ui,
                                    icons::DATABASE,
                                    "Select a recorded item",
                                    "Click any item in the ledger to inspect all Ask and Buy Order listings.",
                                );
                            });
                        }
                    },
                );
            });
        } else {
            self.render_ledger_table(ui, &rows, wide);
        }
    }

    fn render_ledger_table(&mut self, ui: &mut Ui, rows: &[ItemMarketSummary], wide: bool) {
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            if rows.is_empty() {
                empty_state(
                    ui,
                    icons::DATABASE,
                    "No recorded prices",
                    "Open any town market or player shop in-game, or sync your bag, to build your price ledger.",
                );
                return;
            }

            let avail_h = ui.available_height().max(200.0);
            let mut clicked_id: Option<i32> = None;

            TableBuilder::new(ui)
                .id_salt("price_ledger_table_v2")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .sense(egui::Sense::click())
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(140.0).clip(true)) // Item
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Lowest Ask
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Best Buy
                .column(Column::initial(78.0).at_least(62.0).clip(true)) // Flip/Spread
                .column(Column::initial(50.0).at_least(40.0).clip(true)) // Shops
                .column(Column::initial(64.0).at_least(54.0).clip(true)) // Updated
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "Item",
                            PriceSort::Name,
                            &mut self.prices_ui.ledger_sort,
                            &mut self.prices_ui.ledger_sort_asc,
                            true,
                        );
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Lowest Ask",
                                PriceSort::LowestAsk,
                                &mut self.prices_ui.ledger_sort,
                                &mut self.prices_ui.ledger_sort_asc,
                                true,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Best Buy",
                                PriceSort::BestBuy,
                                &mut self.prices_ui.ledger_sort,
                                &mut self.prices_ui.ledger_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Flip",
                                PriceSort::Spread,
                                &mut self.prices_ui.ledger_sort,
                                &mut self.prices_ui.ledger_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Shops",
                                PriceSort::MostShops,
                                &mut self.prices_ui.ledger_sort,
                                &mut self.prices_ui.ledger_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Seen",
                                PriceSort::Updated,
                                &mut self.prices_ui.ledger_sort,
                                &mut self.prices_ui.ledger_sort_asc,
                                false,
                            );
                        });
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let s = &rows[row.index()];
                        let is_sel = self.prices_ui.ledger_selected_item == Some(s.item_id);
                        row.set_selected(is_sel);

                        let tex = self.resolve_item_texture(&ctx, s.item_id);
                        row.col(|ui| {
                            draw_price_item_icon(ui, 20.0, tex, &s.item_name, GOLD);
                            let resp = label_trunc(
                                ui,
                                RichText::new(&s.item_name)
                                    .color(if is_sel { GOLD } else { TEXT }),
                            )
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                clicked_id = Some(s.item_id);
                            }
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(ask) = s.lowest_sell {
                                    label_nowrap(ui, mono(format_num(ask), SELL));
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(bid) = s.best_buy {
                                    label_nowrap(ui, mono(format_num(bid), BUY));
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                match s.flip_profit() {
                                    Some(p) if p > 0 => {
                                        label_nowrap(
                                            ui,
                                            mono(format!("+{}", format_num(p as u64)), TEAL).strong(),
                                        );
                                    }
                                    Some(_) => {
                                        if let Some(sp) = s.spread_pct() {
                                            label_nowrap(
                                                ui,
                                                small(format!("-{}%", sp.round() as i64), TEXT_FAINT),
                                            );
                                        } else {
                                            dash(ui);
                                        }
                                    }
                                    None => dash(ui),
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("{}", s.unique_shops), TEXT_DIM));
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, small(format_ago(s.latest_ts), TEXT_FAINT));
                            });
                        });
                        if row.response().clicked() {
                            clicked_id = Some(s.item_id);
                        }
                    });
                });

            if let Some(id) = clicked_id {
                self.prices_ui.ledger_selected_item = Some(id);
                if !wide {
                    self.prices_ui.compact_detail = true;
                }
            }
        });
    }

    fn render_ledger_inspector(&mut self, ui: &mut Ui, s: &ItemMarketSummary) {
        let ctx = ui.ctx().clone();
        let tex = self.resolve_item_texture(&ctx, s.item_id);
        let mut remove_this = false;

        card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("ledger_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_price_item_icon(ui, 42.0, tex, &s.item_name, GOLD);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            label_trunc(
                                ui,
                                RichText::new(&s.item_name)
                                    .size(SIZE_TITLE)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.horizontal_wrapped(|ui| {
                                pill(ui, format!("ID #{}", s.item_id), BLUE);
                                pill(ui, format!("{} shops", s.unique_shops), TEXT_DIM);
                            });
                        });
                    });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        stat_tile(
                            ui,
                            "Lowest Ask",
                            s.lowest_sell.map(gold).unwrap_or_else(|| "—".into()),
                            SELL,
                        );
                        ui.add_space(12.0);
                        stat_tile(
                            ui,
                            "Best Buy",
                            s.best_buy.map(gold).unwrap_or_else(|| "—".into()),
                            BUY,
                        );
                        if let Some(p) = s.flip_profit() {
                            if p > 0 {
                                ui.add_space(12.0);
                                stat_tile(ui, "Flip", format!("+{}", gold(p as u64)), TEAL);
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if ghost_button(ui, format!("{} Live Market", icons::GLOBE), GOLD).clicked()
                        {
                            self.pending.push(UiAction::WebSearch(s.item_name.clone()));
                        }
                        if ghost_button(ui, format!("{} Remove", icons::TRASH), RED)
                            .on_hover_text("Remove all recorded prices for this item from Ledger")
                            .clicked()
                        {
                            remove_this = true;
                        }
                    });

                    // Split For Sale listings
                    ui.add_space(10.0);
                    section_title(ui, &format!("For Sale ({})", s.sell_listings.len()));
                    ui.add_space(4.0);
                    if s.sell_listings.is_empty() {
                        label_nowrap(ui, small("No sell listings recorded.", TEXT_FAINT));
                    } else {
                        for (i, l) in s.sell_listings.iter().enumerate() {
                            let branches = self.ranked_shop_branches(
                                &l.shop_name,
                                l.location_id,
                                &l.location,
                                &[],
                            );
                            ui.horizontal(|ui| {
                                label_nowrap(ui, mono(gold(l.price), SELL).strong());
                                label_nowrap(ui, mono(format!("x{}", l.qty), TEXT_FAINT));
                                label_trunc(ui, small(&l.shop_name, TEXT_DIM));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(
                                        ui,
                                        small(format_ago(l.timestamp_secs), TEXT_FAINT),
                                    );
                                    if let Some(lid) = shop_branch_chip(
                                        ui,
                                        ("ledger_sell", s.item_id, i, &l.shop_name),
                                        &l.shop_name,
                                        &branches,
                                    ) {
                                        self.pending.push(UiAction::MoveTo(
                                            lid,
                                            l.shop_name.clone(),
                                        ));
                                    }
                                });
                            });
                        }
                    }

                    // Split Buy Order listings
                    ui.add_space(10.0);
                    section_title(ui, &format!("Buy Orders ({})", s.buy_listings.len()));
                    ui.add_space(4.0);
                    if s.buy_listings.is_empty() {
                        label_nowrap(ui, small("No buy orders recorded.", TEXT_FAINT));
                    } else {
                        for (i, l) in s.buy_listings.iter().enumerate() {
                            let branches = self.ranked_shop_branches(
                                &l.shop_name,
                                l.location_id,
                                &l.location,
                                &[],
                            );
                            ui.horizontal(|ui| {
                                label_nowrap(ui, mono(gold(l.price), BUY).strong());
                                label_nowrap(ui, mono(format!("x{}", l.qty), TEXT_FAINT));
                                label_trunc(ui, small(&l.shop_name, TEXT_DIM));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(
                                        ui,
                                        small(format_ago(l.timestamp_secs), TEXT_FAINT),
                                    );
                                    if let Some(lid) = shop_branch_chip(
                                        ui,
                                        ("ledger_buy", s.item_id, i, &l.shop_name),
                                        &l.shop_name,
                                        &branches,
                                    ) {
                                        self.pending.push(UiAction::MoveTo(
                                            lid,
                                            l.shop_name.clone(),
                                        ));
                                    }
                                });
                            });
                        }
                    }
                });
        });

        if remove_this {
            if self.price_db.remove_item(s.item_id) {
                self.prices_ui.ledger_selected_item = None;
                self.prices_ui.compact_detail = false;
                self.notify(
                    EventKind::Info,
                    format!("Removed \"{}\" from Price Ledger", s.item_name),
                );
            }
        }
    }
}
