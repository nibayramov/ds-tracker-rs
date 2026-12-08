//! Redesigned Prices & Market tab:
//! - Four focused sub-tabs: Market (live darkswords.net), My Bag (instant-sell & Sell Route),
//!   Current Shop (live capture + vs-market deltas), and Ledger (separated Ask/Bid local DB).
//! - Master–Inspector split workspace (`>= 860px`) with stacked back-navigation on compact overlays.

mod bag;
mod ledger;
mod market;
mod shop;
mod visuals;

use eframe::egui::{self, Align, CornerRadius, CursorIcon, Layout, RichText, Stroke, Ui, Vec2};

use crate::app::state::*;
use crate::app::TrackerApp;
use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;

use visuals::{price_filter_chip, WIDE_INSPECTOR_BP};

/// Tab-local UI state for the Prices & Market tab (independent search/filter/selection per sub-tab).
pub struct PricesUiState {
    // Market (WebSearch)
    pub web_item_filter: Option<String>,
    pub web_town_filter: Option<String>,
    pub web_selected_item: Option<String>,

    // My Bag
    pub bag_search: String,
    pub bag_filter: BagFilter,
    pub bag_view: BagViewMode,
    pub bag_selected_item: Option<i32>,

    // Current Shop
    pub shop_search: String,
    pub shop_filter: ShopFilter,
    pub shop_selected_item: Option<i32>,

    // Price Ledger (Local DB)
    pub ledger_search: String,
    pub ledger_filter: LedgerFilter,
    pub ledger_sort: PriceSort,
    pub ledger_sort_asc: bool,
    pub ledger_selected_item: Option<i32>,

    // Compact (< 860px) inspector navigation
    pub compact_detail: bool,
}

impl Default for PricesUiState {
    fn default() -> Self {
        Self {
            web_item_filter: None,
            web_town_filter: None,
            web_selected_item: None,
            bag_search: String::new(),
            bag_filter: BagFilter::All,
            bag_view: BagViewMode::ByItem,
            bag_selected_item: None,
            shop_search: String::new(),
            shop_filter: ShopFilter::All,
            shop_selected_item: None,
            ledger_search: String::new(),
            ledger_filter: LedgerFilter::All,
            ledger_sort: PriceSort::Name,
            ledger_sort_asc: true,
            ledger_selected_item: None,
            compact_detail: false,
        }
    }
}

impl TrackerApp {
    /// Resolve an `item_id` from an item name by checking PriceDb, bag_items, and current_shop.
    pub(super) fn resolve_item_id_by_name(&self, name: &str) -> Option<i32> {
        let needle = name.trim();
        if needle.is_empty() {
            return None;
        }
        if let Some(id) = self.price_db.find_item_id_by_name(needle) {
            return Some(id);
        }
        if let Some(b) = self
            .bag_items
            .iter()
            .find(|b| b.item_id > 0 && b.name.eq_ignore_ascii_case(needle))
        {
            return Some(b.item_id);
        }
        if let Some(shop) = &self.current_shop {
            if let Some(it) = shop
                .items
                .iter()
                .find(|it| it.item_id > 0 && it.name.eq_ignore_ascii_case(needle))
            {
                return Some(it.item_id);
            }
        }
        None
    }

    pub(crate) fn render_prices_tab(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= WIDE_INSPECTOR_BP;
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);

        // ── 1. Clean Page Header ─────────────────────────────────────────────
        let subtitle = format!(
            "{} tracked items  ·  {} shops  ·  {} listings",
            self.price_db.unique_item_count(),
            self.price_db.unique_shop_count(),
            self.price_db.total_listings(),
        );

        let open_shop_name = self.current_shop.as_ref().map(|s| s.shop_name.clone());
        let mut jump_to_shop = false;

        page_header(ui, "Prices & Market", &subtitle, |ui| {
            if let Some(ref sname) = open_shop_name {
                let btn = egui::Button::new(
                    RichText::new(format!("{} {}", icons::STOREFRONT, sname))
                        .size(11.5)
                        .strong()
                        .color(TEAL),
                )
                .fill(tint(TEAL, 0.14))
                .stroke(Stroke::new(1.0_f32, tint(TEAL, 0.42)))
                .corner_radius(CornerRadius::same(12))
                .min_size(Vec2::new(0.0, 24.0));
                if ui
                    .add(btn)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Live shop open in-game — click to inspect")
                    .clicked()
                {
                    jump_to_shop = true;
                }
            }
        });

        if jump_to_shop {
            self.price_subtab = PriceSubTab::CurrentShop;
            self.prices_ui.compact_detail = false;
        }

        // ── 2. Unified Control Deck ──────────────────────────────────────────
        let shop_cnt = self.current_shop.as_ref().map(|s| s.items.len()).unwrap_or(0);
        let bag_cnt: usize = self.bag_items.iter().map(|b| b.count).sum();
        let ledger_cnt = self.price_db.unique_item_count();

        let mut trigger_web_query: Option<String> = None;

        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let prev = self.price_subtab;
                segmented(
                    ui,
                    &mut self.price_subtab,
                    &[
                        (PriceSubTab::WebSearch, format!("{} Market", icons::GLOBE)),
                        (
                            PriceSubTab::BagValue,
                            format!("{} My Bag ({bag_cnt})", icons::BACKPACK),
                        ),
                        (
                            PriceSubTab::CurrentShop,
                            format!("{} Current Shop ({shop_cnt})", icons::STOREFRONT),
                        ),
                        (
                            PriceSubTab::Search,
                            format!("{} Ledger ({ledger_cnt})", icons::DATABASE),
                        ),
                    ],
                );
                if self.price_subtab != prev {
                    self.prices_ui.compact_detail = false;
                }

                // Right-side contextual quick controls per sub-tab
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match self.price_subtab {
                        PriceSubTab::BagValue => {
                            segmented(
                                ui,
                                &mut self.prices_ui.bag_view,
                                &[
                                    (BagViewMode::ByItem, "By Item".into()),
                                    (BagViewMode::SellRoute, "Sell Route".into()),
                                ],
                            );
                        }
                        PriceSubTab::Search => {
                            if self.confirm_clear_db {
                                if ghost_button(ui, "Cancel", TEXT_DIM).clicked() {
                                    self.confirm_clear_db = false;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Confirm Clear").strong().color(BG),
                                        )
                                        .fill(RED)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(RADIUS_CTRL))
                                        .min_size(Vec2::new(0.0, 24.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.price_db.clear();
                                    self.prices_ui.ledger_selected_item = None;
                                    self.confirm_clear_db = false;
                                    self.notify(EventKind::Warn, "Cleared local price ledger");
                                }
                            } else if ghost_button(ui, format!("{} Clear", icons::TRASH), RED)
                                .on_hover_ui(|ui| { ui.label(format!(
                                    "Clear all locally recorded prices\nFile: {}",
                                    self.price_db.path_display()
                                )); })
                                .clicked()
                            {
                                self.confirm_clear_db = true;
                            }
                        }
                        _ => {}
                    }
                });
            });

            ui.add_space(6.0);

            // Sub-tab search & filter row
            match self.price_subtab {
                PriceSubTab::WebSearch => {
                    ui.horizontal(|ui| {
                        let btn_w = 96.0;
                        let w = (ui.available_width() - btn_w - 8.0).max(120.0);
                        let resp = search_field(
                            ui,
                            &mut self.web_query,
                            "Search item on darkswords.net (e.g. Dog Fang)...",
                            w,
                        );
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let can_search = !self.web_loading && !self.web_query.trim().is_empty();
                        let label = if self.web_loading {
                            "Searching…"
                        } else {
                            "Search"
                        };
                        let clicked = primary_button(ui, label, can_search).clicked();
                        if (enter || clicked) && can_search {
                            trigger_web_query = Some(self.web_query.clone());
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if price_filter_chip(
                            ui,
                            "All",
                            self.web_filter == WebFilter::All,
                            GOLD,
                        )
                        .clicked()
                        {
                            self.web_filter = WebFilter::All;
                        }
                        if price_filter_chip(
                            ui,
                            "For Sale",
                            self.web_filter == WebFilter::HasSell,
                            SELL,
                        )
                        .clicked()
                        {
                            self.web_filter = WebFilter::HasSell;
                        }
                        if price_filter_chip(
                            ui,
                            "Buy Orders",
                            self.web_filter == WebFilter::HasBuy,
                            BUY,
                        )
                        .clicked()
                        {
                            self.web_filter = WebFilter::HasBuy;
                        }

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
                }
                PriceSubTab::BagValue => {
                    let w = ui.available_width();
                    search_field(ui, &mut self.prices_ui.bag_search, "Filter backpack items...", w);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (f, lbl, col) in [
                            (BagFilter::All, "All", GOLD),
                            (BagFilter::HasBuyer, "Has Buyer", BUY),
                            (BagFilter::NoBuyer, "No Buyer", AMBER),
                            (BagFilter::TradableOnly, "Tradable Only", TEAL),
                        ] {
                            if price_filter_chip(ui, lbl, self.prices_ui.bag_filter == f, col)
                                .clicked()
                            {
                                self.prices_ui.bag_filter = f;
                            }
                        }
                    });
                }
                PriceSubTab::CurrentShop => {
                    let w = ui.available_width();
                    search_field(ui, &mut self.prices_ui.shop_search, "Filter shop items...", w);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (f, lbl, col) in [
                            (ShopFilter::All, "All", GOLD),
                            (ShopFilter::ForSale, "For Sale", SELL),
                            (ShopFilter::BuyOrders, "Buy Orders", BUY),
                            (ShopFilter::InBag, "In My Bag", TEAL),
                        ] {
                            if price_filter_chip(ui, lbl, self.prices_ui.shop_filter == f, col)
                                .clicked()
                            {
                                self.prices_ui.shop_filter = f;
                            }
                        }
                    });
                }
                PriceSubTab::Search => {
                    let w = ui.available_width();
                    search_field(
                        ui,
                        &mut self.prices_ui.ledger_search,
                        "Filter recorded item or shop name...",
                        w,
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (f, lbl, col) in [
                            (LedgerFilter::All, "All", GOLD),
                            (LedgerFilter::HasSell, "Has Ask", SELL),
                            (LedgerFilter::HasBuy, "Has Buy Ord", BUY),
                            (LedgerFilter::Flips, "Flips (Buy > Ask)", TEAL),
                        ] {
                            if price_filter_chip(ui, lbl, self.prices_ui.ledger_filter == f, col)
                                .clicked()
                            {
                                self.prices_ui.ledger_filter = f;
                            }
                        }
                    });
                }
            }
        });

        // ── 3. Sub-tab Body ──────────────────────────────────────────────────
        match self.price_subtab {
            PriceSubTab::WebSearch => self.render_web_market_subtab(ui, wide),
            PriceSubTab::BagValue => self.render_bag_value_subtab(ui, wide),
            PriceSubTab::CurrentShop => self.render_current_shop_subtab(ui, wide),
            PriceSubTab::Search => self.render_ledger_subtab(ui, wide),
        }

        if let Some(wq) = trigger_web_query {
            self.start_web_search(wq);
        }
    }
}
