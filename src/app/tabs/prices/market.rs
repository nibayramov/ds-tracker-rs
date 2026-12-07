//! Live Market sub-tab: searches darkswords.net player shops with per-item best-price
//! highlighting, single-item vs multi-item KPI awareness, recent search chips, and
//! a Master–Inspector pane displaying full item details and grouped shop offers.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::web_market::WebListing;

use super::visuals::{
    cmp_nonzero_u64, compact_back_bar, draw_price_item_icon, price_filter_chip, shop_branch_chip,
    INSPECTOR_WIDTH, PANE_GAP,
};

impl TrackerApp {
    pub(super) fn render_web_market_subtab(&mut self, ui: &mut Ui, wide: bool) {
        let mut trigger_search: Option<String> = None;

        // Recent searches / quick suggestions bar when idle or browsing
        if !self.web_recent.is_empty() || self.web_results.is_empty() {
            let mut suggestions: Vec<String> = self.web_recent.clone();
            if suggestions.is_empty() {
                // Offer up to 5 tradable bag items as one-click quick lookups
                for b in self
                    .bag_items
                    .iter()
                    .filter(|b| !b.name.contains("[Soulbound]") && !b.name.starts_with("Item #"))
                    .take(5)
                {
                    suggestions.push(b.name.clone());
                }
            }
            if !suggestions.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    let lbl = if self.web_recent.is_empty() {
                        "Quick lookup:"
                    } else {
                        "Recent:"
                    };
                    label_nowrap(ui, small(lbl, TEXT_FAINT));
                    for s in &suggestions {
                        let active = self.web_query.eq_ignore_ascii_case(s);
                        if price_filter_chip(ui, s, active, GOLD).clicked() {
                            trigger_search = Some(s.clone());
                        }
                    }
                });
            }
        }

        if let Some(q) = trigger_search {
            self.start_web_search(q);
            return;
        }

        if self.web_results.is_empty() {
            card(ui, |ui| {
                empty_state(
                    ui,
                    icons::GLOBE,
                    if self.web_loading {
                        "Searching darkswords.net…"
                    } else {
                        "No live market listings"
                    },
                    "Enter an item name above and press Search to query live player shops.",
                );
            });
            return;
        }

        // Compute distinct item names & towns across all results
        let mut distinct_items: BTreeMap<String, usize> = BTreeMap::new();
        let mut distinct_towns: BTreeSet<String> = BTreeSet::new();
        for r in &self.web_results {
            *distinct_items.entry(r.item_name.clone()).or_insert(0) += 1;
            if !r.town.is_empty() {
                distinct_towns.insert(r.town.clone());
            }
        }

        // Per-item best sell & best buy (NEVER mix across different items!)
        let mut per_item_min_sell: HashMap<String, u64> = HashMap::new();
        let mut per_item_max_buy: HashMap<String, u64> = HashMap::new();
        for r in &self.web_results {
            if r.sell_price > 0 {
                per_item_min_sell
                    .entry(r.item_name.clone())
                    .and_modify(|p| *p = (*p).min(r.sell_price))
                    .or_insert(r.sell_price);
            }
            if r.buy_price > 0 {
                per_item_max_buy
                    .entry(r.item_name.clone())
                    .and_modify(|p| *p = (*p).max(r.buy_price))
                    .or_insert(r.buy_price);
            }
        }

        // Filtered rows
        let mut rows: Vec<WebListing> = self
            .web_results
            .iter()
            .filter(|r| match self.web_filter {
                WebFilter::All => true,
                WebFilter::HasSell => r.sell_price > 0,
                WebFilter::HasBuy => r.buy_price > 0,
            })
            .filter(|r| match &self.prices_ui.web_item_filter {
                Some(it) => r.item_name.eq_ignore_ascii_case(it),
                None => true,
            })
            .filter(|r| match &self.prices_ui.web_town_filter {
                Some(t) => r.town.eq_ignore_ascii_case(t),
                None => true,
            })
            .cloned()
            .collect();

        // KPI strip: single-item vs multi-item aware
        let active_single_item: Option<String> = if distinct_items.len() == 1 {
            distinct_items.keys().next().cloned()
        } else {
            self.prices_ui.web_item_filter.clone()
        };

        if let Some(ref single_name) = active_single_item {
            let min_sell = per_item_min_sell.get(single_name).copied();
            let max_buy = per_item_max_buy.get(single_name).copied();
            let sell_shops = rows.iter().filter(|r| r.sell_price > 0).count();
            let buy_shops = rows.iter().filter(|r| r.buy_price > 0).count();

            let (spread_lbl, spread_val, spread_col) = match (min_sell, max_buy) {
                (Some(ask), Some(bid)) if bid > ask => (
                    "Flip Profit",
                    format!("+{}", gold(bid - ask)),
                    TEAL,
                ),
                (Some(ask), Some(bid)) if ask > 0 => {
                    let pct = ((ask - bid) as f64 / ask as f64 * 100.0).round() as i64;
                    ("Spread", format!("-{pct}%"), TEXT_DIM)
                }
                _ => ("Spread", "—".into(), TEXT_FAINT),
            };

            stat_strip(
                ui,
                &[
                    (
                        "Lowest Ask",
                        min_sell.map(gold).unwrap_or_else(|| "—".into()),
                        SELL,
                    ),
                    (
                        "Best Buy Order",
                        max_buy.map(gold).unwrap_or_else(|| "—".into()),
                        BUY,
                    ),
                    (spread_lbl, spread_val, spread_col),
                    ("Listings", format!("{sell_shops} ask · {buy_shops} buy"), TEXT_DIM),
                ],
            );
        } else {
            let sell_cnt = rows.iter().filter(|r| r.sell_price > 0).count();
            let buy_cnt = rows.iter().filter(|r| r.buy_price > 0).count();
            stat_strip(
                ui,
                &[
                    ("Items Matched", format!("{}", distinct_items.len()), GOLD),
                    ("Total Listings", format!("{}", rows.len()), TEXT),
                    ("For Sale", format!("{sell_cnt}"), SELL),
                    ("Buy Orders", format!("{buy_cnt}"), BUY),
                ],
            );
        }

        // Multi-item & Town filter chips
        if distinct_items.len() > 1 || distinct_towns.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                if distinct_items.len() > 1 {
                    label_nowrap(ui, small("Item:", TEXT_FAINT));
                    if price_filter_chip(
                        ui,
                        "All",
                        self.prices_ui.web_item_filter.is_none(),
                        GOLD,
                    )
                    .clicked()
                    {
                        self.prices_ui.web_item_filter = None;
                    }
                    for (name, cnt) in distinct_items.iter().take(8) {
                        let active = self
                            .prices_ui
                            .web_item_filter
                            .as_deref()
                            .map(|f| f.eq_ignore_ascii_case(name))
                            .unwrap_or(false);
                        if price_filter_chip(ui, &format!("{name} ({cnt})"), active, GOLD).clicked()
                        {
                            self.prices_ui.web_item_filter =
                                if active { None } else { Some(name.clone()) };
                            self.prices_ui.web_selected_item = Some(name.clone());
                        }
                    }
                }
                if distinct_towns.len() > 1 {
                    ui.add_space(6.0);
                    label_nowrap(ui, small("Town:", TEXT_FAINT));
                    if price_filter_chip(
                        ui,
                        "Any",
                        self.prices_ui.web_town_filter.is_none(),
                        BLUE,
                    )
                    .clicked()
                    {
                        self.prices_ui.web_town_filter = None;
                    }
                    for town in distinct_towns.iter().take(6) {
                        let active = self
                            .prices_ui
                            .web_town_filter
                            .as_deref()
                            .map(|t| t.eq_ignore_ascii_case(town))
                            .unwrap_or(false);
                        if price_filter_chip(ui, town, active, BLUE).clicked() {
                            self.prices_ui.web_town_filter =
                                if active { None } else { Some(town.clone()) };
                        }
                    }
                }
            });
        }

        // Sort rows (zeros always at bottom!)
        let asc = self.web_sort_asc;
        rows.sort_by(|a, b| match self.web_sort {
            WebSort::Item => {
                let o = a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase());
                if asc { o } else { o.reverse() }
            }
            WebSort::Sell => cmp_nonzero_u64(a.sell_price, b.sell_price, asc),
            WebSort::BuyOrder => cmp_nonzero_u64(a.buy_price, b.buy_price, asc),
            WebSort::Qty => {
                let o = a.qty.cmp(&b.qty);
                if asc { o } else { o.reverse() }
            }
            WebSort::Shop => {
                let o = a.shop_name.to_lowercase().cmp(&b.shop_name.to_lowercase());
                if asc { o } else { o.reverse() }
            }
        });

        // Auto-select first item in wide mode if nothing is selected
        if wide && self.prices_ui.web_selected_item.is_none() {
            if let Some(first) = rows.first() {
                self.prices_ui.web_selected_item = Some(first.item_name.clone());
            }
        }

        // Master–Inspector layout
        if !wide && self.prices_ui.compact_detail {
            if let Some(sel_name) = self.prices_ui.web_selected_item.clone() {
                if compact_back_bar(ui, &sel_name) {
                    self.prices_ui.compact_detail = false;
                } else {
                    self.render_web_inspector(ui, &sel_name);
                }
                return;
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
                        self.render_web_table(
                            ui,
                            &rows,
                            &per_item_min_sell,
                            &per_item_max_buy,
                            wide,
                        );
                    },
                );
                ui.add_space(PANE_GAP);
                ui.allocate_ui_with_layout(
                    Vec2::new(INSPECTOR_WIDTH, avail_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        if let Some(sel_name) = self.prices_ui.web_selected_item.clone() {
                            self.render_web_inspector(ui, &sel_name);
                        } else {
                            card(ui, |ui| {
                                empty_state(
                                    ui,
                                    icons::GLOBE,
                                    "Select a listing",
                                    "Click any row to inspect item details and all shops.",
                                );
                            });
                        }
                    },
                );
            });
        } else {
            self.render_web_table(ui, &rows, &per_item_min_sell, &per_item_max_buy, wide);
        }
    }

    fn render_web_table(
        &mut self,
        ui: &mut Ui,
        rows: &[WebListing],
        per_item_min_sell: &HashMap<String, u64>,
        per_item_max_buy: &HashMap<String, u64>,
        wide: bool,
    ) {
        let ctx = ui.ctx().clone();
        card(ui, |ui| {
            if rows.is_empty() {
                empty_state(
                    ui,
                    icons::MAGNIFYING_GLASS,
                    "No listings match current filters",
                    "Try switching back to All or clearing the item/town filter.",
                );
                return;
            }

            let avail_h = ui.available_height().max(200.0);
            let mut clicked_item: Option<String> = None;

            TableBuilder::new(ui)
                .id_salt("web_market_table_v2")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .sense(egui::Sense::click())
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(130.0).clip(true)) // Item
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // For Sale
                .column(Column::initial(84.0).at_least(64.0).clip(true)) // Buy Ord
                .column(Column::initial(52.0).at_least(40.0).clip(true)) // Qty
                .column(Column::initial(130.0).at_least(84.0).clip(true)) // Shop
                .column(Column::initial(96.0).at_least(72.0).clip(true)) // #Loc
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "Item",
                            WebSort::Item,
                            &mut self.web_sort,
                            &mut self.web_sort_asc,
                            true,
                        );
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "For Sale",
                                WebSort::Sell,
                                &mut self.web_sort,
                                &mut self.web_sort_asc,
                                true,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Buy Ord",
                                WebSort::BuyOrder,
                                &mut self.web_sort,
                                &mut self.web_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(
                                ui,
                                "Qty",
                                WebSort::Qty,
                                &mut self.web_sort,
                                &mut self.web_sort_asc,
                                false,
                            );
                        });
                    });
                    header.col(|ui| {
                        sort_header(
                            ui,
                            "Shop",
                            WebSort::Shop,
                            &mut self.web_sort,
                            &mut self.web_sort_asc,
                            true,
                        );
                    });
                    header.col(|ui| {
                        header_text(ui, "Loc");
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let row_idx = row.index();
                        let r = &rows[row_idx];
                        let is_sel = self
                            .prices_ui
                            .web_selected_item
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case(&r.item_name))
                            .unwrap_or(false);
                        row.set_selected(is_sel);

                        let tex = self
                            .resolve_item_id_by_name(&r.item_name)
                            .and_then(|id| self.resolve_item_texture(&ctx, id));

                        row.col(|ui| {
                            draw_price_item_icon(ui, 20.0, tex, &r.item_name, GOLD);
                            let resp = label_trunc(
                                ui,
                                RichText::new(&r.item_name)
                                    .color(if is_sel { GOLD } else { TEXT }),
                            )
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                clicked_item = Some(r.item_name.clone());
                            }
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if r.sell_price > 0 {
                                    let is_best = per_item_min_sell.get(&r.item_name)
                                        == Some(&r.sell_price);
                                    let rt = mono(format_num(r.sell_price), SELL);
                                    label_nowrap(ui, if is_best { rt.strong() } else { rt });
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if r.buy_price > 0 {
                                    let is_best = per_item_max_buy.get(&r.item_name)
                                        == Some(&r.buy_price);
                                    let rt = mono(format_num(r.buy_price), BUY);
                                    label_nowrap(ui, if is_best { rt.strong() } else { rt });
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format_num(r.qty), TEXT_DIM));
                            });
                        });
                        row.col(|ui| {
                            let tip = if r.town.is_empty() {
                                r.shop_name.clone()
                            } else {
                                format!("{} — {}", r.shop_name, r.town)
                            };
                            if label_trunc(ui, small(&r.shop_name, TEXT_DIM))
                                .on_hover_text(tip)
                                .interact(egui::Sense::click())
                                .clicked()
                            {
                                clicked_item = Some(r.item_name.clone());
                            }
                        });
                        row.col(|ui| {
                            let lid = Self::parse_loc_id(&r.loc_code);
                            let branches = self.ranked_shop_branches(
                                &r.shop_name,
                                lid,
                                &r.town,
                                &r.branches,
                            );
                            if !branches.is_empty() {
                                if let Some(chosen) = shop_branch_chip(
                                    ui,
                                    ("web_tbl", row_idx, &r.shop_name),
                                    &r.shop_name,
                                    &branches,
                                ) {
                                    self.pending
                                        .push(UiAction::MoveTo(chosen, r.shop_name.clone()));
                                }
                            } else if !r.loc_code.is_empty() {
                                label_nowrap(ui, mono(&r.loc_code, TEXT_FAINT));
                            } else {
                                dash(ui);
                            }
                        });
                        if row.response().clicked() {
                            clicked_item = Some(r.item_name.clone());
                        }
                    });
                });

            if let Some(name) = clicked_item {
                self.prices_ui.web_selected_item = Some(name);
                if !wide {
                    self.prices_ui.compact_detail = true;
                }
            }
        });
    }

    fn render_web_inspector(&mut self, ui: &mut Ui, item_name: &str) {
        let ctx = ui.ctx().clone();
        let matching: Vec<WebListing> = self
            .web_results
            .iter()
            .filter(|r| r.item_name.eq_ignore_ascii_case(item_name))
            .cloned()
            .collect();

        if matching.is_empty() {
            card(ui, |ui| {
                empty_state(ui, icons::GLOBE, "Item not in results", "");
            });
            return;
        }

        let resolved_id = self.resolve_item_id_by_name(item_name);
        let tex = resolved_id.and_then(|id| self.resolve_item_texture(&ctx, id));
        let details = matching
            .iter()
            .find(|r| !r.item_details.is_empty() && r.item_details != r.item_name)
            .map(|r| r.item_details.clone())
            .unwrap_or_default();
        let code = matching
            .iter()
            .find(|r| !r.item_code.is_empty())
            .map(|r| r.item_code.clone())
            .unwrap_or_default();

        let mut sells: Vec<&WebListing> = matching.iter().filter(|r| r.sell_price > 0).collect();
        sells.sort_by_key(|r| r.sell_price);
        let mut buys: Vec<&WebListing> = matching.iter().filter(|r| r.buy_price > 0).collect();
        buys.sort_by(|a, b| b.buy_price.cmp(&a.buy_price));

        let min_sell = sells.first().map(|r| r.sell_price);
        let max_buy = buys.first().map(|r| r.buy_price);
        let mut save_to_ledger = false;

        card(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("web_inspector_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Header: Sprite + Name + Code
                    ui.horizontal(|ui| {
                        draw_price_item_icon(ui, 42.0, tex, item_name, GOLD);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            label_trunc(ui, RichText::new(item_name).size(SIZE_TITLE).strong().color(TEXT));
                            ui.horizontal_wrapped(|ui| {
                                if !code.is_empty() {
                                    label_nowrap(ui, mono(&code, TEXT_FAINT).size(11.0));
                                }
                                if let Some(id) = resolved_id {
                                    pill(ui, format!("ID #{id}"), BLUE);
                                }
                            });
                        });
                    });

                    if !details.is_empty() {
                        ui.add_space(6.0);
                        egui::Frame::NONE
                            .fill(SURFACE_HI)
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(small(&details, TEXT_DIM));
                            });
                    }

                    // Price summary row
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        stat_tile(
                            ui,
                            "Lowest Ask",
                            min_sell.map(gold).unwrap_or_else(|| "—".into()),
                            SELL,
                        );
                        ui.add_space(12.0);
                        stat_tile(
                            ui,
                            "Best Buy",
                            max_buy.map(gold).unwrap_or_else(|| "—".into()),
                            BUY,
                        );
                        if let (Some(ask), Some(bid)) = (min_sell, max_buy) {
                            if bid > ask {
                                ui.add_space(12.0);
                                stat_tile(ui, "Flip", format!("+{}", gold(bid - ask)), TEAL);
                            }
                        }
                    });

                    if resolved_id.is_some() {
                        ui.add_space(8.0);
                        if ghost_button(ui, format!("{} Save to Ledger", icons::DATABASE), GOLD)
                            .on_hover_text("Save all current live listings for this item into your local Price Ledger")
                            .clicked()
                        {
                            save_to_ledger = true;
                        }
                    }

                    // For Sale list
                    ui.add_space(10.0);
                    section_title(ui, &format!("For Sale ({})", sells.len()));
                    ui.add_space(4.0);
                    if sells.is_empty() {
                        label_nowrap(ui, small("No shops selling this item.", TEXT_FAINT));
                    } else {
                        for (i, r) in sells.iter().enumerate() {
                            let lid = Self::parse_loc_id(&r.loc_code);
                            let branches = self.ranked_shop_branches(
                                &r.shop_name,
                                lid,
                                &r.town,
                                &r.branches,
                            );
                            ui.horizontal(|ui| {
                                label_nowrap(ui, mono(gold(r.sell_price), SELL).strong());
                                label_nowrap(ui, mono(format!("x{}", format_num(r.qty)), TEXT_FAINT));
                                label_trunc(ui, small(&r.shop_name, TEXT_DIM));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(chosen) = shop_branch_chip(
                                        ui,
                                        ("web_sell", i, &r.shop_name),
                                        &r.shop_name,
                                        &branches,
                                    ) {
                                        self.pending
                                            .push(UiAction::MoveTo(chosen, r.shop_name.clone()));
                                    }
                                });
                            });
                        }
                    }

                    // Buy Orders list
                    ui.add_space(10.0);
                    section_title(ui, &format!("Buy Orders ({})", buys.len()));
                    ui.add_space(4.0);
                    if buys.is_empty() {
                        label_nowrap(ui, small("No active buy orders.", TEXT_FAINT));
                    } else {
                        for (i, r) in buys.iter().enumerate() {
                            let lid = Self::parse_loc_id(&r.loc_code);
                            let branches = self.ranked_shop_branches(
                                &r.shop_name,
                                lid,
                                &r.town,
                                &r.branches,
                            );
                            ui.horizontal(|ui| {
                                label_nowrap(ui, mono(gold(r.buy_price), BUY).strong());
                                label_nowrap(ui, mono(format!("x{}", format_num(r.qty)), TEXT_FAINT));
                                label_trunc(ui, small(&r.shop_name, TEXT_DIM));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(chosen) = shop_branch_chip(
                                        ui,
                                        ("web_buy", i, &r.shop_name),
                                        &r.shop_name,
                                        &branches,
                                    ) {
                                        self.pending
                                            .push(UiAction::MoveTo(chosen, r.shop_name.clone()));
                                    }
                                });
                            });
                        }
                    }
                });
        });

        if save_to_ledger {
            if let Some(iid) = resolved_id {
                let mut count = 0usize;
                for r in &matching {
                    let lid = Self::parse_loc_id(&r.loc_code);
                    if r.sell_price > 0 {
                        self.price_db.ingest_web_listing(
                            iid,
                            item_name,
                            &r.shop_name,
                            &r.town,
                            lid,
                            r.sell_price,
                            r.qty as i32,
                            "Sell",
                        );
                        count += 1;
                    }
                    if r.buy_price > 0 {
                        self.price_db.ingest_web_listing(
                            iid,
                            item_name,
                            &r.shop_name,
                            &r.town,
                            lid,
                            r.buy_price,
                            r.qty as i32,
                            "Buy",
                        );
                        count += 1;
                    }
                }
                if count > 0 {
                    self.price_db.save();
                    self.notify(
                        EventKind::Success,
                        format!("Saved {count} listings for \"{item_name}\" to Ledger"),
                    );
                }
            }
        }
    }
}
