//! Prices tab: Live Web Market search, Local Price DB, Current Shop, and My Bag valuation.
//! Uses egui_extras::TableBuilder for sticky headers, resizable columns, and virtualized rows.

use eframe::egui::{self, Align, CornerRadius, Layout, RichText, Stroke, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

use crate::prices::format_ago;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::web_market::WebListing;

use crate::app::state::*;
use crate::app::TrackerApp;

impl TrackerApp {
    pub(crate) fn render_prices_tab(&mut self, ui: &mut Ui) {
        let subtitle = format!(
            "{} items  •  {} shops  •  {} listings  •  {}",
            self.price_db.unique_item_count(),
            self.price_db.unique_shop_count(),
            self.price_db.total_listings(),
            self.price_db.path_display()
        );

        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

        // 1. Page Header with two-step Clear DB confirmation
        page_header(ui, "Prices & Market", &subtitle, |ui| {
            if self.confirm_clear_db {
                if ghost_button(ui, "Cancel", TEXT_DIM).clicked() {
                    self.confirm_clear_db = false;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Confirm Clear").strong().color(BG))
                            .fill(RED)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(RADIUS_CTRL))
                            .min_size(Vec2::new(0.0, 26.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.price_db.clear();
                    self.confirm_clear_db = false;
                    self.notify(EventKind::Warn, "Cleared local price database");
                }
            } else if ghost_button(ui, format!("{} Clear DB", icons::TRASH), RED)
                .on_hover_text("Clear all locally recorded shop prices (asks confirmation)")
                .clicked()
            {
                self.confirm_clear_db = true;
            }
        });

        // 2. Sub-tab Bar & Search Controls Card
        let shop_cnt = self.current_shop.as_ref().map(|s| s.items.len()).unwrap_or(0);
        let bag_cnt: usize = self.bag_items.iter().map(|b| b.count).sum();

        let mut trigger_web_query: Option<String> = None;

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                segmented(
                    ui,
                    &mut self.price_subtab,
                    &[
                        (PriceSubTab::WebSearch, format!("{} Market", icons::GLOBE)),
                        (
                            PriceSubTab::Search,
                            format!(
                                "{} Local DB ({})",
                                icons::DATABASE,
                                self.price_db.unique_item_count()
                            ),
                        ),
                        (
                            PriceSubTab::CurrentShop,
                            format!("{} Current Shop ({shop_cnt})", icons::STOREFRONT),
                        ),
                        (
                            PriceSubTab::BagValue,
                            format!("{} My Bag ({bag_cnt})", icons::BACKPACK),
                        ),
                    ],
                );
            });

            ui.add_space(6.0);

            if self.price_subtab == PriceSubTab::WebSearch {
                ui.horizontal(|ui| {
                    let btn_w = 96.0;
                    let w = (ui.available_width() - btn_w - 8.0).max(120.0);
                    let resp = search_field(
                        ui,
                        &mut self.web_query,
                        "Item name on darkswords.net (e.g. Dog Fang)...",
                        w,
                    );
                    let enter =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let can_search = !self.web_loading && !self.web_query.trim().is_empty();
                    let label = if self.web_loading { "Searching…" } else { "Search" };
                    let clicked = primary_button(ui, label, can_search).clicked();
                    if (enter || clicked) && can_search {
                        trigger_web_query = Some(self.web_query.clone());
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    segmented(
                        ui,
                        &mut self.web_filter,
                        &[
                            (WebFilter::All, "All".into()),
                            (WebFilter::HasSell, "For Sale".into()),
                            (WebFilter::HasBuy, "Buy Orders".into()),
                        ],
                    );
                    if self.web_loading {
                        ui.add_space(6.0);
                        ui.spinner();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label_trunc(
                            ui,
                            small(
                                &self.web_status,
                                if self.web_loading { GOLD } else { TEXT_DIM },
                            ),
                        );
                    });
                });
            } else {
                let w = ui.available_width();
                search_field(
                    ui,
                    &mut self.price_search,
                    "Filter item or shop name...",
                    w,
                );

                if self.price_subtab == PriceSubTab::Search {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        label_nowrap(ui, small("Sort by:", TEXT_FAINT));
                        sort_header(ui, "Name", PriceSort::Name, &mut self.price_sort, &mut self.price_sort_asc, true);
                        sort_header(ui, "Lowest", PriceSort::Lowest, &mut self.price_sort, &mut self.price_sort_asc, true);
                        sort_header(ui, "Highest", PriceSort::Highest, &mut self.price_sort, &mut self.price_sort_asc, false);
                        sort_header(ui, "Shops", PriceSort::MostShops, &mut self.price_sort, &mut self.price_sort_asc, false);
                    });
                }
            }
        });

        let q = self.price_search.trim().to_lowercase();

        match self.price_subtab {
            PriceSubTab::WebSearch => self.render_web_market_subtab(ui),
            PriceSubTab::Search => self.render_local_db_subtab(ui, &q),
            PriceSubTab::CurrentShop => self.render_current_shop_subtab(ui, &q),
            PriceSubTab::BagValue => self.render_bag_value_subtab(ui, &q),
        }

        if let Some(wq) = trigger_web_query {
            self.start_web_search(wq);
        }
    }

    fn render_web_market_subtab(&mut self, ui: &mut Ui) {
        let min_sell = self
            .web_results
            .iter()
            .filter(|r| r.sell_price > 0)
            .map(|r| r.sell_price)
            .min();
        let sell_shops = self
            .web_results
            .iter()
            .filter(|r| r.sell_price > 0)
            .count();
        let max_buy = self
            .web_results
            .iter()
            .filter(|r| r.buy_price > 0)
            .map(|r| r.buy_price)
            .max();
        let buy_shops = self
            .web_results
            .iter()
            .filter(|r| r.buy_price > 0)
            .count();

        if !self.web_results.is_empty() {
            let sell_txt = min_sell.map(gold).unwrap_or_else(|| "—".into());
            let buy_txt = max_buy.map(gold).unwrap_or_else(|| "—".into());
            stat_strip(
                ui,
                &[
                    ("Lowest Sell", sell_txt, SELL),
                    ("Best Buy Order", buy_txt, BUY),
                    ("For Sale", format!("{sell_shops} shops"), TEXT_DIM),
                    ("Buy Orders", format!("{buy_shops} shops"), TEXT_DIM),
                ],
            );
        }

        let mut rows: Vec<WebListing> = self
            .web_results
            .iter()
            .filter(|r| match self.web_filter {
                WebFilter::All => true,
                WebFilter::HasSell => r.sell_price > 0,
                WebFilter::HasBuy => r.buy_price > 0,
            })
            .cloned()
            .collect();

        let asc = self.web_sort_asc;
        rows.sort_by(|a, b| {
            let ord = match self.web_sort {
                WebSort::Item => a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase()),
                WebSort::Sell => match (a.sell_price == 0, b.sell_price == 0) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => a.sell_price.cmp(&b.sell_price),
                },
                WebSort::BuyOrder => match (a.buy_price == 0, b.buy_price == 0) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => a.buy_price.cmp(&b.buy_price),
                },
                WebSort::Qty => a.qty.cmp(&b.qty),
                WebSort::Shop => a.shop_name.to_lowercase().cmp(&b.shop_name.to_lowercase()),
            };
            if asc { ord } else { ord.reverse() }
        });

        card(ui, |ui| {
            if rows.is_empty() {
                empty_state(
                    ui,
                    icons::GLOBE,
                    if self.web_loading {
                        "Searching darkswords.net…"
                    } else {
                        "No live market listings"
                    },
                    "Enter an item name above and press Search to query player shops.",
                );
                return;
            }

            let avail_h = ui.available_height().max(200.0);
            TableBuilder::new(ui)
                .id_salt("web_market_table")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(120.0).clip(true)) // Item
                .column(Column::initial(92.0).at_least(68.0).clip(true)) // Sell
                .column(Column::initial(92.0).at_least(68.0).clip(true)) // Buy
                .column(Column::initial(58.0).at_least(44.0).clip(true)) // Qty
                .column(Column::initial(150.0).at_least(90.0).clip(true)) // Shop
                .column(Column::initial(74.0).at_least(64.0).clip(true)) // #Loc
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(ui, "Item", WebSort::Item, &mut self.web_sort, &mut self.web_sort_asc, true);
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Sell", WebSort::Sell, &mut self.web_sort, &mut self.web_sort_asc, true);
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Buy Ord", WebSort::BuyOrder, &mut self.web_sort, &mut self.web_sort_asc, false);
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Qty", WebSort::Qty, &mut self.web_sort, &mut self.web_sort_asc, false);
                        });
                    });
                    header.col(|ui| {
                        sort_header(ui, "Shop", WebSort::Shop, &mut self.web_sort, &mut self.web_sort_asc, true);
                    });
                    header.col(|ui| {
                        header_text(ui, "Loc");
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let r = &rows[row.index()];
                        row.col(|ui| {
                            let lbl = label_trunc(ui, RichText::new(&r.item_name).color(TEXT));
                            let mut tip = vec![r.item_name.clone()];
                            if !r.item_details.is_empty() && r.item_details != r.item_name {
                                tip.push(r.item_details.clone());
                            }
                            if !r.item_code.is_empty() {
                                tip.push(format!("Code: {}", r.item_code));
                            }
                            lbl.on_hover_text(tip.join("\n"));
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if r.sell_price > 0 {
                                    let is_best = min_sell == Some(r.sell_price);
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
                                    let is_best = max_buy == Some(r.buy_price);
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
                            label_trunc(ui, small(&r.shop_name, TEXT_DIM)).on_hover_text(tip);
                        });
                        row.col(|ui| {
                            let lid = Self::parse_loc_id(&r.loc_code);
                            if lid > 0 {
                                if loc_chip(ui, lid)
                                    .on_hover_text(format!(
                                        "Go to #{lid} ({}) — also copies #ID",
                                        r.shop_name
                                    ))
                                    .clicked()
                                {
                                    self.pending.push(UiAction::MoveTo(lid, r.shop_name.clone()));
                                }
                            } else if !r.loc_code.is_empty() {
                                label_nowrap(ui, mono(&r.loc_code, TEXT_FAINT));
                            } else {
                                dash(ui);
                            }
                        });
                    });
                });
        });
    }

    fn render_local_db_subtab(&mut self, ui: &mut Ui, q: &str) {
        let mut rows = self.price_db.summaries();
        if !q.is_empty() {
            rows.retain(|s| {
                s.item_name.to_lowercase().contains(q)
                    || s.listings
                        .iter()
                        .any(|l| l.shop_name.to_lowercase().contains(q))
            });
        }
        let asc = self.price_sort_asc;
        rows.sort_by(|a, b| {
            let ord = match self.price_sort {
                PriceSort::Name => a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase()),
                PriceSort::Lowest => a.min_price.cmp(&b.min_price),
                PriceSort::Highest => a.max_price.cmp(&b.max_price),
                PriceSort::MostShops => a
                    .listings
                    .len()
                    .cmp(&b.listings.len())
                    .then_with(|| a.min_price.cmp(&b.min_price)),
            };
            if asc { ord } else { ord.reverse() }
        });

        let last_shop_name = self.current_shop.as_ref().map(|s| s.shop_name.clone());
        card_titled(
            ui,
            &format!("Recorded Items ({})", rows.len()),
            |ui| {
                if let Some(name) = &last_shop_name {
                    pill(ui, format!("Last: {name}"), GREEN);
                }
            },
            |ui| {
                if rows.is_empty() {
                    empty_state(
                        ui,
                        icons::DATABASE,
                        "No recorded prices",
                        "Open any town market or player shop in-game to capture prices automatically.",
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("local_db_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for s in rows.iter().take(200) {
                            let range = if s.listings.len() > 1 {
                                format!(
                                    "{}  —  {} .. {} g  (avg {}, {} shops)",
                                    s.item_name,
                                    format_num(s.min_price),
                                    format_num(s.max_price),
                                    format_num(s.avg_price),
                                    s.listings.len()
                                )
                            } else {
                                format!("{}  —  {}", s.item_name, gold(s.min_price))
                            };

                            egui::CollapsingHeader::new(RichText::new(range).color(TEXT))
                                .id_salt(("price_item", s.item_id))
                                .show(ui, |ui| {
                                    egui::Grid::new(("price_item_grid", s.item_id))
                                        .num_columns(6)
                                        .striped(true)
                                        .spacing([12.0, 4.0])
                                        .show(ui, |ui| {
                                            header_text(ui, "Side");
                                            header_text(ui, "Price");
                                            header_text(ui, "Qty");
                                            header_text(ui, "Shop");
                                            header_text(ui, "Loc");
                                            header_text(ui, "Seen");
                                            ui.end_row();

                                            for l in &s.listings {
                                                let is_buy = l.side.eq_ignore_ascii_case("Buy")
                                                    || l.side.eq_ignore_ascii_case("Alt");
                                                pill(
                                                    ui,
                                                    if is_buy { "BUY" } else { "SELL" },
                                                    if is_buy { BUY } else { SELL },
                                                );
                                                label_nowrap(
                                                    ui,
                                                    mono(
                                                        gold(l.price),
                                                        if is_buy { BUY } else { SELL },
                                                    )
                                                    .strong(),
                                                );
                                                label_nowrap(
                                                    ui,
                                                    mono(format!("x{}", l.qty), TEXT_DIM),
                                                );
                                                let shop_txt = if l.location.is_empty() {
                                                    l.shop_name.clone()
                                                } else {
                                                    format!("{} ({})", l.shop_name, l.location)
                                                };
                                                label_trunc(ui, small(shop_txt, TEXT_DIM));

                                                let lid = self.resolve_location_id(
                                                    l.location_id,
                                                    &l.location,
                                                );
                                                if lid > 0 {
                                                    if loc_chip(ui, lid)
                                                        .on_hover_text(format!(
                                                            "Go to #{lid} ({})",
                                                            l.shop_name
                                                        ))
                                                        .clicked()
                                                    {
                                                        self.pending.push(UiAction::MoveTo(
                                                            lid,
                                                            l.shop_name.clone(),
                                                        ));
                                                    }
                                                } else {
                                                    dash(ui);
                                                }

                                                label_nowrap(
                                                    ui,
                                                    small(
                                                        format_ago(l.timestamp_secs),
                                                        TEXT_FAINT,
                                                    ),
                                                );
                                                ui.end_row();
                                            }
                                        });
                                });
                        }
                    });
            },
        );
    }

    fn render_current_shop_subtab(&mut self, ui: &mut Ui, q: &str) {
        let Some(shop) = self.current_shop.clone() else {
            card(ui, |ui| {
                empty_state(
                    ui,
                    icons::STOREFRONT,
                    "No shop open",
                    "Open any NPC or player shop in-game to inspect its inventory and auto-save prices.",
                );
            });
            return;
        };

        let mut items: Vec<_> = shop
            .items
            .iter()
            .filter(|it| q.is_empty() || it.name.to_lowercase().contains(q))
            .cloned()
            .collect();

        let s_asc = self.shop_sort_asc;
        items.sort_by(|a, b| {
            let ord = match self.shop_sort {
                ShopSort::Side => a.buy_price.cmp(&b.buy_price),
                ShopSort::Item => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                ShopSort::Price => a.price.cmp(&b.price),
                ShopSort::Qty => a.qty.cmp(&b.qty),
            };
            if s_asc { ord } else { ord.reverse() }
        });

        card_titled(
            ui,
            &format!("{} ({} / {} items)", shop.shop_name, items.len(), shop.items.len()),
            |ui| {
                pill(ui, "LIVE CAPTURE", GREEN);
            },
            |ui| {
                if items.is_empty() {
                    empty_state(
                        ui,
                        icons::MAGNIFYING_GLASS,
                        "No matching shop items",
                        "Try clearing your filter.",
                    );
                    return;
                }

                let avail_h = ui.available_height().max(200.0);
                TableBuilder::new(ui)
                    .id_salt("current_shop_table")
                    .striped(true)
                    .resizable(true)
                    .vscroll(true)
                    .max_scroll_height(avail_h)
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .column(Column::remainder().at_least(140.0).clip(true))
                    .column(Column::initial(92.0).at_least(68.0).clip(true))
                    .column(Column::initial(92.0).at_least(68.0).clip(true))
                    .column(Column::initial(64.0).at_least(48.0).clip(true))
                    .column(Column::exact(36.0))
                    .header(26.0, |mut header| {
                        header.col(|ui| {
                            sort_header(ui, "Item", ShopSort::Item, &mut self.shop_sort, &mut self.shop_sort_asc, true);
                        });
                        header.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                sort_header(ui, "Sell", ShopSort::Price, &mut self.shop_sort, &mut self.shop_sort_asc, true);
                            });
                        });
                        header.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                sort_header(ui, "Buy Ord", ShopSort::Side, &mut self.shop_sort, &mut self.shop_sort_asc, false);
                            });
                        });
                        header.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                sort_header(ui, "Qty", ShopSort::Qty, &mut self.shop_sort, &mut self.shop_sort_asc, false);
                            });
                        });
                        header.col(|ui| {
                            header_text(ui, "Web");
                        });
                    })
                    .body(|body| {
                        body.rows(28.0, items.len(), |mut row| {
                            let it = &items[row.index()];
                            row.col(|ui| {
                                let lbl = label_trunc(ui, RichText::new(&it.name).color(TEXT));
                                if !it.description.is_empty() {
                                    lbl.on_hover_text(format!("{}\n{}", it.name, it.description));
                                } else {
                                    lbl.on_hover_text(&it.name);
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
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    label_nowrap(
                                        ui,
                                        mono(format!("x{}", format_num(it.qty.max(0) as u64)), TEXT_DIM),
                                    );
                                });
                            });
                            row.col(|ui| {
                                if icon_button(ui, icons::GLOBE, "Check live web price").clicked() {
                                    self.pending.push(UiAction::WebSearch(it.name.clone()));
                                }
                            });
                        });
                    });
            },
        );
    }

    fn render_bag_value_subtab(&mut self, ui: &mut Ui, q: &str) {
        let mut total_buy: u64 = 0;
        let mut priced_count: usize = 0;
        let mut rows = Vec::new();
        for b in &self.bag_items {
            if !q.is_empty() && !b.name.to_lowercase().contains(q) {
                continue;
            }
            let sum = self.price_db.buy_summary_for_item(b.item_id);
            let selected_price = sum.as_ref().and_then(|s| {
                let idx = self
                    .bag_market_idx
                    .get(&b.item_id)
                    .copied()
                    .unwrap_or(0)
                    % s.listings.len().max(1);
                s.listings.get(idx).map(|e| e.price)
            });
            if let Some(p) = selected_price {
                total_buy = total_buy.saturating_add(p.saturating_mul(b.count as u64));
                priced_count += b.count;
            }
            rows.push((b.clone(), sum, selected_price.unwrap_or(0)));
        }

        let b_asc = self.bag_sort_asc;
        rows.sort_by(|(ba, _, ua), (bb, _, ub)| {
            let va = ua.saturating_mul(ba.count as u64);
            let vb = ub.saturating_mul(bb.count as u64);
            let ord = match self.bag_sort {
                BagSort::Item => ba.name.to_lowercase().cmp(&bb.name.to_lowercase()),
                BagSort::Qty => ba.count.cmp(&bb.count),
                BagSort::UnitPrice => match (*ua == 0, *ub == 0) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => ua.cmp(ub),
                },
                BagSort::TotalValue => match (va == 0, vb == 0) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => return std::cmp::Ordering::Greater,
                    (false, true) => return std::cmp::Ordering::Less,
                    (false, false) => va.cmp(&vb),
                },
            };
            if b_asc { ord } else { ord.reverse() }
        });

        let mut trigger_bag_sync = false;
        let mut step_buyer: Option<(i32, isize, usize)> = None;

        // Top summary + Sync Sell Markets primary button
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                stat_tile(ui, "Est. Sell Value", gold(total_buy), BUY);
                ui.add_space(16.0);
                stat_tile(ui, "With Buy Orders", format!("{priced_count} items"), TEXT);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let sync_lbl = if self.bag_sync_running {
                        format!("Syncing {}/{}…", self.bag_sync_done, self.bag_sync_total)
                    } else {
                        format!("{} Sync Sell Markets", icons::ARROWS_CLOCKWISE)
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
                        ui.spinner();
                    }
                });
            });

            if !self.bag_sync_progress.is_empty() {
                ui.add_space(4.0);
                label_trunc(ui, small(&self.bag_sync_progress, TEAL));
            }
        });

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
            TableBuilder::new(ui)
                .id_salt("bag_value_table")
                .striped(true)
                .resizable(true)
                .vscroll(true)
                .max_scroll_height(avail_h)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(140.0).clip(true)) // Item
                .column(Column::initial(54.0).at_least(40.0).clip(true)) // Qty
                .column(Column::initial(92.0).at_least(70.0).clip(true)) // Unit Buy
                .column(Column::initial(98.0).at_least(74.0).clip(true)) // Est Total
                .column(Column::initial(220.0).at_least(150.0).clip(true)) // Sell To
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        sort_header(ui, "Item", BagSort::Item, &mut self.bag_sort, &mut self.bag_sort_asc, true);
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Qty", BagSort::Qty, &mut self.bag_sort, &mut self.bag_sort_asc, false);
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Buy Price", BagSort::UnitPrice, &mut self.bag_sort, &mut self.bag_sort_asc, false);
                        });
                    });
                    header.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            sort_header(ui, "Est. Total", BagSort::TotalValue, &mut self.bag_sort, &mut self.bag_sort_asc, false);
                        });
                    });
                    header.col(|ui| {
                        header_text(ui, "Best Buyer / Location");
                    });
                })
                .body(|body| {
                    body.rows(28.0, rows.len(), |mut row| {
                        let (b, sum, sel_price) = &rows[row.index()];
                        row.col(|ui| {
                            if icon_button(ui, icons::GLOBE, "Check live web price").clicked() {
                                self.pending.push(UiAction::WebSearch(b.name.clone()));
                            }
                            label_trunc(ui, RichText::new(&b.name).color(TEXT))
                                .on_hover_text(&b.name);
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                label_nowrap(ui, mono(format!("x{}", b.count), TEXT_DIM));
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if *sel_price > 0 {
                                    label_nowrap(ui, mono(gold(*sel_price), BUY));
                                } else {
                                    dash(ui);
                                }
                            });
                        });
                        row.col(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if *sel_price > 0 {
                                    let est = sel_price.saturating_mul(b.count as u64);
                                    label_nowrap(ui, mono(gold(est), GOLD).strong());
                                } else {
                                    label_nowrap(ui, small("no buy ord", TEXT_FAINT));
                                }
                            });
                        });
                        row.col(|ui| {
                            if let Some(s) = sum {
                                let total_buyers = s.listings.len();
                                let idx = self
                                    .bag_market_idx
                                    .get(&b.item_id)
                                    .copied()
                                    .unwrap_or(0)
                                    % total_buyers.max(1);
                                let target = &s.listings[idx];
                                let lid = self.resolve_location_id(
                                    target.location_id,
                                    &target.location,
                                );

                                // Explicit ‹ 1/N › buyer switcher
                                if total_buyers > 1 {
                                    if icon_button(ui, icons::CARET_LEFT, "Previous buyer").clicked() {
                                        step_buyer = Some((b.item_id, -1, total_buyers));
                                    }
                                    label_nowrap(
                                        ui,
                                        mono(format!("{}/{}", idx + 1, total_buyers), TEXT_FAINT)
                                            .size(11.0),
                                    );
                                    if icon_button(ui, icons::CARET_RIGHT, "Next buyer").clicked() {
                                        step_buyer = Some((b.item_id, 1, total_buyers));
                                    }
                                }

                                if lid > 0 {
                                    if loc_chip(ui, lid)
                                        .on_hover_text(format!(
                                            "Go to #{lid} ({})",
                                            target.shop_name
                                        ))
                                        .clicked()
                                    {
                                        self.pending.push(UiAction::MoveTo(
                                            lid,
                                            target.shop_name.clone(),
                                        ));
                                    }
                                } else if ghost_button(ui, "find #ID", AMBER)
                                    .on_hover_text("Look up this item's #ID on darkswords.net")
                                    .clicked()
                                {
                                    self.pending.push(UiAction::WebSearch(b.name.clone()));
                                }

                                let tip = format!(
                                    "#{} of {} buyers: {} ({})\nBuy order: {}  •  Updated {}",
                                    idx + 1,
                                    total_buyers,
                                    target.shop_name,
                                    if target.location.is_empty() {
                                        "Unknown town"
                                    } else {
                                        &target.location
                                    },
                                    gold(target.price),
                                    format_ago(target.timestamp_secs),
                                );
                                label_trunc(ui, small(&target.shop_name, BUY)).on_hover_text(tip);
                            } else {
                                dash(ui);
                            }
                        });
                    });
                });
        });

        if let Some((iid, delta, total)) = step_buyer {
            let entry = self.bag_market_idx.entry(iid).or_insert(0);
            let next = (*entry as isize + delta).rem_euclid(total.max(1) as isize) as usize;
            *entry = next;
        }
        if trigger_bag_sync {
            self.start_bag_market_sync();
        }
    }
}
