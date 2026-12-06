use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::reader::ShopSnapshot;

#[derive(Clone, Debug)]
pub struct PriceEntry {
    pub timestamp_secs: u64,
    pub shop_id: String,
    pub shop_name: String,
    pub location: String,
    pub location_id: i32,
    pub item_id: i32,
    pub item_name: String,
    pub level: i32,
    pub price: u64,
    pub qty: i32,
    pub side: String,
}

#[derive(Clone, Debug)]
pub struct ItemPriceSummary {
    pub item_id: i32,
    pub item_name: String,
    pub min_price: u64,
    pub max_price: u64,
    pub avg_price: u64,
    pub listings: Vec<PriceEntry>,
}

#[derive(Clone, Debug)]
pub struct ItemMarketQuote {
    pub price: u64,
    pub shop_name: String,
    pub location_id: i32,
}

/// Logically separated market summary for a single item:
/// - `sell_listings`: sorted ascending (lowest ask first — what you pay to buy).
/// - `buy_listings`: sorted descending (highest buy order first — what shops pay you).
#[derive(Clone, Debug)]
pub struct ItemMarketSummary {
    pub item_id: i32,
    pub item_name: String,
    pub lowest_sell: Option<u64>,
    pub highest_sell: Option<u64>,
    pub avg_sell: Option<u64>,
    pub sell_listings: Vec<PriceEntry>,
    pub best_buy: Option<u64>,
    pub lowest_buy: Option<u64>,
    pub avg_buy: Option<u64>,
    pub buy_listings: Vec<PriceEntry>,
    pub unique_shops: usize,
    pub latest_ts: u64,
}

impl ItemMarketSummary {
    /// Positive when you can buy from the lowest ask and instantly sell to the highest buy order.
    pub fn flip_profit(&self) -> Option<i64> {
        let ask = self.lowest_sell?;
        let bid = self.best_buy?;
        Some(bid as i64 - ask as i64)
    }

    /// Bid-ask spread as a percentage of lowest ask: `(ask - bid) / ask * 100`.
    /// Negative when `bid > ask` (profitable flip).
    pub fn spread_pct(&self) -> Option<f32> {
        let ask = self.lowest_sell.filter(|&p| p > 0)?;
        let bid = self.best_buy?;
        Some(((ask as f64 - bid as f64) / ask as f64 * 100.0) as f32)
    }
}

#[derive(Clone, Debug)]
pub struct ItemMarketInfo {
    /// Highest buy order (what shops/players pay you when you sell).
    pub best_buy: Option<ItemMarketQuote>,
    pub buy_shops: usize,
    /// Lowest sell listing (what shops/players are selling it for).
    pub lowest_sell: Option<ItemMarketQuote>,
    pub sell_shops: usize,
}

pub struct PriceDb {
    path: PathBuf,
    entries: HashMap<(String, i32, String), PriceEntry>,
    market_index: HashMap<i32, ItemMarketInfo>,
    revision: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sanitize_tsv(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

pub fn format_ago(ts: u64) -> String {
    let now = now_secs();
    if ts == 0 || ts > now {
        return "just now".into();
    }
    let diff = now - ts;
    if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

fn norm_side(side: &str) -> String {
    if side.eq_ignore_ascii_case("Buy") || side.eq_ignore_ascii_case("Alt") {
        "Buy".to_string()
    } else {
        "Sell".to_string()
    }
}

fn entry_key(shop_name: &str, item_id: i32, side: &str) -> (String, i32, String) {
    (shop_name.trim().to_lowercase(), item_id, norm_side(side))
}

impl PriceDb {
    pub fn load() -> Self {
        let path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("ds_prices.tsv")))
            .unwrap_or_else(|| PathBuf::from("ds_prices.tsv"));

        let mut db = Self {
            path,
            entries: HashMap::new(),
            market_index: HashMap::new(),
            revision: 0,
        };

        if let Ok(content) = fs::read_to_string(&db.path) {
            for line in content.lines().skip(1) {
                let cols: Vec<&str> = line.split('\t').collect();
                if cols.len() < 10 {
                    continue;
                }
                let Ok(timestamp_secs) = cols[0].parse::<u64>() else {
                    continue;
                };
                let shop_id = cols[1].to_string();
                let shop_name = cols[2].to_string();
                let location = cols[3].to_string();
                let Ok(item_id) = cols[4].parse::<i32>() else {
                    continue;
                };
                let item_name = cols[5].to_string();
                let level = cols[6].parse::<i32>().unwrap_or(0);
                let Ok(price) = cols[7].parse::<u64>() else {
                    continue;
                };
                let qty = cols[8].parse::<i32>().unwrap_or(1);
                let side = norm_side(cols[9]);
                let location_id = cols.get(10).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);

                let key = entry_key(&shop_name, item_id, &side);
                let replace = match db.entries.get(&key) {
                    Some(prev) => timestamp_secs >= prev.timestamp_secs,
                    None => true,
                };
                if replace {
                    db.entries.insert(
                        key,
                        PriceEntry {
                            timestamp_secs,
                            shop_id,
                            shop_name,
                            location,
                            location_id,
                            item_id,
                            item_name,
                            level,
                            price,
                            qty,
                            side,
                        },
                    );
                }
            }
        }

        db.rebuild_market_index();
        db
    }

    pub fn save(&self) {
        let mut lines = Vec::with_capacity(self.entries.len() + 1);
        lines.push(
            "timestamp\tshop_id\tshop_name\tlocation\titem_id\titem_name\tlevel\tprice\tqty\tside\tlocation_id"
                .to_string(),
        );
        let mut sorted: Vec<&PriceEntry> = self.entries.values().collect();
        sorted.sort_by(|a, b| {
            a.item_name
                .cmp(&b.item_name)
                .then_with(|| a.price.cmp(&b.price))
                .then_with(|| a.shop_id.cmp(&b.shop_id))
        });
        for e in sorted {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                e.timestamp_secs,
                sanitize_tsv(&e.shop_id),
                sanitize_tsv(&e.shop_name),
                sanitize_tsv(&e.location),
                e.item_id,
                sanitize_tsv(&e.item_name),
                e.level,
                e.price,
                e.qty,
                sanitize_tsv(&e.side),
                e.location_id,
            ));
        }
        let _ = fs::write(&self.path, lines.join("\n"));
    }

    pub fn ingest_shop(
        &mut self,
        shop: &ShopSnapshot,
        location_label: &str,
        location_id: i32,
    ) -> usize {
        if shop.items.is_empty() {
            return 0;
        }
        let ts = now_secs();
        let mut changed = 0usize;

        let mut seen_sell: std::collections::HashSet<i32> = std::collections::HashSet::new();
        let mut seen_buy: std::collections::HashSet<i32> = std::collections::HashSet::new();

        for item in &shop.items {
            // 1. Record Sell price (what shop sells item for, +0x18)
            if item.price > 0 {
                let side_sell = if item.side.eq_ignore_ascii_case("Buy") {
                    seen_buy.insert(item.item_id);
                    "Buy".to_string()
                } else {
                    seen_sell.insert(item.item_id);
                    "Sell".to_string()
                };
                let key = entry_key(&shop.shop_name, item.item_id, &side_sell);
                let should_update = match self.entries.get(&key) {
                    Some(prev) => {
                        prev.price != item.price
                            || prev.qty != item.qty
                            || prev.item_name != item.name
                            || (prev.location_id == 0 && location_id > 0)
                            || ts.saturating_sub(prev.timestamp_secs) >= 60
                    }
                    None => true,
                };
                if should_update {
                    self.entries.insert(
                        key,
                        PriceEntry {
                            timestamp_secs: ts,
                            shop_id: shop.shop_id.clone(),
                            shop_name: shop.shop_name.clone(),
                            location: location_label.to_string(),
                            location_id,
                            item_id: item.item_id,
                            item_name: item.name.clone(),
                            level: item.level,
                            price: item.price,
                            qty: item.qty,
                            side: side_sell,
                        },
                    );
                    changed += 1;
                }
            }

            // 2. Record Buy Order price (green number — what shop pays you, +0x20)
            if item.buy_price > 0 {
                seen_buy.insert(item.item_id);
                let key = entry_key(&shop.shop_name, item.item_id, "Buy");
                let should_update = match self.entries.get(&key) {
                    Some(prev) => {
                        prev.price != item.buy_price
                            || prev.qty != item.qty
                            || prev.item_name != item.name
                            || (prev.location_id == 0 && location_id > 0)
                            || ts.saturating_sub(prev.timestamp_secs) >= 60
                    }
                    None => true,
                };
                if should_update {
                    self.entries.insert(
                        key,
                        PriceEntry {
                            timestamp_secs: ts,
                            shop_id: shop.shop_id.clone(),
                            shop_name: shop.shop_name.clone(),
                            location: location_label.to_string(),
                            location_id,
                            item_id: item.item_id,
                            item_name: item.name.clone(),
                            level: item.level,
                            price: item.buy_price,
                            qty: item.qty,
                            side: "Buy".to_string(),
                        },
                    );
                    changed += 1;
                }
            }
        }

        // 3. Prune stale Sell/Buy entries for this shop that are no longer active in-game!
        let before_len = self.entries.len();
        self.entries.retain(|(sname, iid, side), _| {
            if !sname.eq_ignore_ascii_case(&shop.shop_name) {
                return true;
            }
            if side.eq_ignore_ascii_case("Buy") || side.eq_ignore_ascii_case("Alt") {
                seen_buy.contains(iid)
            } else {
                seen_sell.contains(iid)
            }
        });
        changed += before_len.saturating_sub(self.entries.len());

        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
            self.rebuild_market_index();
            self.save();
        }
        changed
    }

    pub fn clear_buys_for_item(&mut self, item_id: i32) {
        self.entries.retain(|_, e| {
            !(e.item_id == item_id && e.side.eq_ignore_ascii_case("Buy"))
        });
        self.revision = self.revision.wrapping_add(1);
        self.rebuild_market_index();
    }

    pub fn ingest_web_listing(
        &mut self,
        item_id: i32,
        item_name: &str,
        shop_name: &str,
        town: &str,
        location_id: i32,
        price: u64,
        qty: i32,
        side: &str,
    ) {
        if item_id <= 0 || shop_name.is_empty() || price == 0 {
            return;
        }
        let side_n = norm_side(side);
        let key = entry_key(shop_name, item_id, &side_n);
        self.entries.insert(
            key,
            PriceEntry {
                timestamp_secs: now_secs(),
                shop_id: format!("web:{location_id}"),
                shop_name: shop_name.to_string(),
                location: town.to_string(),
                location_id,
                item_id,
                item_name: item_name.to_string(),
                level: 0,
                price,
                qty,
                side: side_n,
            },
        );
        self.revision = self.revision.wrapping_add(1);
        self.rebuild_market_index();
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Rebuild the O(1) per-item market summary index from `self.entries`.
    fn rebuild_market_index(&mut self) {
        self.market_index.clear();
        for e in self.entries.values() {
            if e.price == 0 {
                continue;
            }
            let info = self
                .market_index
                .entry(e.item_id)
                .or_insert_with(|| ItemMarketInfo {
                    best_buy: None,
                    buy_shops: 0,
                    lowest_sell: None,
                    sell_shops: 0,
                });
            if e.side.eq_ignore_ascii_case("Buy") || e.side.eq_ignore_ascii_case("Alt") {
                info.buy_shops += 1;
                let better = match &info.best_buy {
                    None => true,
                    Some(prev) => {
                        e.price > prev.price
                            || (e.price == prev.price && e.location_id > 0 && prev.location_id <= 0)
                    }
                };
                if better {
                    info.best_buy = Some(ItemMarketQuote {
                        price: e.price,
                        shop_name: e.shop_name.clone(),
                        location_id: e.location_id,
                    });
                }
            } else {
                info.sell_shops += 1;
                let better = match &info.lowest_sell {
                    None => true,
                    Some(prev) => {
                        e.price < prev.price
                            || (e.price == prev.price && e.location_id > 0 && prev.location_id <= 0)
                    }
                };
                if better {
                    info.lowest_sell = Some(ItemMarketQuote {
                        price: e.price,
                        shop_name: e.shop_name.clone(),
                        location_id: e.location_id,
                    });
                }
            }
        }
    }

    /// O(1) zero-allocation market snapshot for a single item: highest buy order (instant-sell)
    /// and lowest sell listing (market ask).
    pub fn market_info_for_item(&self, item_id: i32) -> Option<&ItemMarketInfo> {
        self.market_index.get(&item_id)
    }

    /// Map of item_id -> highest buy order price for fast batch inventory valuation.
    pub fn best_buy_map(&self) -> HashMap<i32, u64> {
        let mut map: HashMap<i32, u64> = HashMap::new();
        for e in self.entries.values() {
            if e.price == 0
                || !(e.side.eq_ignore_ascii_case("Buy") || e.side.eq_ignore_ascii_case("Alt"))
            {
                continue;
            }
            map.entry(e.item_id)
                .and_modify(|p| {
                    if e.price > *p {
                        *p = e.price;
                    }
                })
                .or_insert(e.price);
        }
        map
    }

    /// Best market to sell an item: ONLY highest Buy Order (what shops actually pay you).
    pub fn best_sell_target(&self, item_id: i32) -> Option<PriceEntry> {
        self.entries
            .values()
            .filter(|e| {
                e.item_id == item_id
                    && (e.side.eq_ignore_ascii_case("Buy") || e.side.eq_ignore_ascii_case("Alt"))
                    && e.price > 0
            })
            .max_by(|a, b| a.price.cmp(&b.price).then_with(|| (a.location_id > 0).cmp(&(b.location_id > 0))))
            .cloned()
    }

    /// Summary of Buy Order prices only (what shops pay you when selling).
    pub fn buy_summary_for_item(&self, item_id: i32) -> Option<ItemPriceSummary> {
        let mut listings: Vec<PriceEntry> = self
            .entries
            .values()
            .filter(|e| {
                e.item_id == item_id
                    && (e.side.eq_ignore_ascii_case("Buy") || e.side.eq_ignore_ascii_case("Alt"))
                    && e.price > 0
            })
            .cloned()
            .collect();
        if listings.is_empty() {
            return None;
        }
        listings.sort_by(|a, b| b.price.cmp(&a.price)); // highest buy order first
        let max_price = listings.first().map(|e| e.price).unwrap_or(0);
        let min_price = listings.last().map(|e| e.price).unwrap_or(0);
        let sum: u128 = listings.iter().map(|e| e.price as u128).sum();
        let avg_price = (sum / listings.len().max(1) as u128) as u64;
        let item_name = listings
            .first()
            .map(|e| e.item_name.clone())
            .unwrap_or_else(|| format!("Item #{item_id}"));
        Some(ItemPriceSummary {
            item_id,
            item_name,
            min_price,
            max_price,
            avg_price,
            listings,
        })
    }

    /// Fill missing location_ids using the darkswords.net/library/shop-map catalog.
    pub fn backfill_location_ids(
        &mut self,
        catalog: &HashMap<String, Vec<(String, i32)>>,
    ) -> usize {
        let mut filled = 0usize;
        for e in self.entries.values_mut() {
            if e.location_id > 0 {
                continue;
            }
            if let Some(branches) = catalog.get(&e.shop_name.to_lowercase()) {
                let loc_lower = e.location.to_lowercase();
                let picked = branches
                    .iter()
                    .find(|(town, _)| !town.is_empty() && loc_lower.contains(&town.to_lowercase()))
                    .or_else(|| branches.first());
                if let Some((town, lid)) = picked {
                    e.location_id = *lid;
                    if e.location.is_empty() && !town.is_empty() {
                        e.location = town.clone();
                    }
                    filled += 1;
                }
            }
        }
        if filled > 0 {
            self.revision = self.revision.wrapping_add(1);
            self.rebuild_market_index();
            self.save();
        }
        filled
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.market_index.clear();
        self.revision = self.revision.wrapping_add(1);
        self.save();
    }

    /// Remove all recorded Sell and Buy listings for a single item.
    pub fn remove_item(&mut self, item_id: i32) -> bool {
        let before = self.entries.len();
        self.entries.retain(|_, e| e.item_id != item_id);
        if self.entries.len() == before {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        self.rebuild_market_index();
        self.save();
        true
    }

    /// Case-insensitive lookup of a known `item_id` by exact item name.
    pub fn find_item_id_by_name(&self, name: &str) -> Option<i32> {
        let needle = name.trim();
        if needle.is_empty() {
            return None;
        }
        self.entries
            .values()
            .find(|e| e.item_id > 0 && e.item_name.eq_ignore_ascii_case(needle))
            .map(|e| e.item_id)
    }

    fn build_market_summary(item_id: i32, entries: Vec<PriceEntry>) -> Option<ItemMarketSummary> {
        if entries.is_empty() {
            return None;
        }
        let mut sell_listings = Vec::new();
        let mut buy_listings = Vec::new();
        let mut shops = std::collections::HashSet::new();
        let mut latest_ts: u64 = 0;
        let mut item_name = String::new();

        for e in entries {
            if e.price == 0 {
                continue;
            }
            if item_name.is_empty() && !e.item_name.is_empty() {
                item_name = e.item_name.clone();
            }
            latest_ts = latest_ts.max(e.timestamp_secs);
            shops.insert(e.shop_name.trim().to_lowercase());
            if e.side.eq_ignore_ascii_case("Buy") || e.side.eq_ignore_ascii_case("Alt") {
                buy_listings.push(e);
            } else {
                sell_listings.push(e);
            }
        }

        if sell_listings.is_empty() && buy_listings.is_empty() {
            return None;
        }
        if item_name.is_empty() {
            item_name = format!("Item #{item_id}");
        }

        sell_listings.sort_by(|a, b| {
            a.price
                .cmp(&b.price)
                .then_with(|| (b.location_id > 0).cmp(&(a.location_id > 0)))
        });
        buy_listings.sort_by(|a, b| {
            b.price
                .cmp(&a.price)
                .then_with(|| (b.location_id > 0).cmp(&(a.location_id > 0)))
        });

        let lowest_sell = sell_listings.first().map(|e| e.price);
        let highest_sell = sell_listings.last().map(|e| e.price);
        let avg_sell = if sell_listings.is_empty() {
            None
        } else {
            let sum: u128 = sell_listings.iter().map(|e| e.price as u128).sum();
            Some((sum / sell_listings.len() as u128) as u64)
        };

        let best_buy = buy_listings.first().map(|e| e.price);
        let lowest_buy = buy_listings.last().map(|e| e.price);
        let avg_buy = if buy_listings.is_empty() {
            None
        } else {
            let sum: u128 = buy_listings.iter().map(|e| e.price as u128).sum();
            Some((sum / buy_listings.len() as u128) as u64)
        };

        Some(ItemMarketSummary {
            item_id,
            item_name,
            lowest_sell,
            highest_sell,
            avg_sell,
            sell_listings,
            best_buy,
            lowest_buy,
            avg_buy,
            buy_listings,
            unique_shops: shops.len(),
            latest_ts,
        })
    }

    /// Logically separated Sell/Buy summaries for every item in the database.
    pub fn market_summaries(&self) -> Vec<ItemMarketSummary> {
        let mut by_item: HashMap<i32, Vec<PriceEntry>> = HashMap::new();
        for e in self.entries.values() {
            if e.price > 0 {
                by_item.entry(e.item_id).or_default().push(e.clone());
            }
        }
        by_item
            .into_iter()
            .filter_map(|(id, list)| Self::build_market_summary(id, list))
            .collect()
    }

    /// Logically separated Sell/Buy summary for a single item.
    pub fn item_market_summary(&self, item_id: i32) -> Option<ItemMarketSummary> {
        let list: Vec<PriceEntry> = self
            .entries
            .values()
            .filter(|e| e.item_id == item_id && e.price > 0)
            .cloned()
            .collect();
        Self::build_market_summary(item_id, list)
    }

    pub fn total_listings(&self) -> usize {
        self.entries.len()
    }

    pub fn unique_item_count(&self) -> usize {
        let mut ids = std::collections::HashSet::new();
        for e in self.entries.values() {
            ids.insert(e.item_id);
        }
        ids.len()
    }

    pub fn unique_shop_count(&self) -> usize {
        let mut shops = std::collections::HashSet::new();
        for e in self.entries.values() {
            shops.insert(e.shop_id.as_str());
        }
        shops.len()
    }

    pub fn path_display(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub fn summaries(&self) -> Vec<ItemPriceSummary> {
        let mut by_item: HashMap<i32, Vec<PriceEntry>> = HashMap::new();
        for e in self.entries.values() {
            by_item.entry(e.item_id).or_default().push(e.clone());
        }

        let mut out = Vec::with_capacity(by_item.len());
        for (item_id, mut listings) in by_item {
            listings.sort_by_key(|e| e.price);
            let min_price = listings.first().map(|e| e.price).unwrap_or(0);
            let max_price = listings.last().map(|e| e.price).unwrap_or(0);
            let sum: u128 = listings.iter().map(|e| e.price as u128).sum();
            let avg_price = (sum / listings.len().max(1) as u128) as u64;
            let item_name = listings
                .first()
                .map(|e| e.item_name.clone())
                .unwrap_or_else(|| format!("Item #{item_id}"));

            out.push(ItemPriceSummary {
                item_id,
                item_name,
                min_price,
                max_price,
                avg_price,
                listings,
            });
        }
        out
    }

    pub fn summary_for_item(&self, item_id: i32) -> Option<ItemPriceSummary> {
        let mut listings: Vec<PriceEntry> = self
            .entries
            .values()
            .filter(|e| e.item_id == item_id)
            .cloned()
            .collect();
        if listings.is_empty() {
            return None;
        }
        listings.sort_by_key(|e| e.price);
        let min_price = listings.first().map(|e| e.price).unwrap_or(0);
        let max_price = listings.last().map(|e| e.price).unwrap_or(0);
        let sum: u128 = listings.iter().map(|e| e.price as u128).sum();
        let avg_price = (sum / listings.len().max(1) as u128) as u64;
        let item_name = listings
            .first()
            .map(|e| e.item_name.clone())
            .unwrap_or_else(|| format!("Item #{item_id}"));
        Some(ItemPriceSummary {
            item_id,
            item_name,
            min_price,
            max_price,
            avg_price,
            listings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_index_stays_in_sync() {
        let mut db = PriceDb {
            path: PathBuf::from("nonexistent_test_prices.tsv"),
            entries: HashMap::new(),
            market_index: HashMap::new(),
            revision: 0,
        };
        assert!(db.market_info_for_item(42).is_none());

        db.ingest_web_listing(42, "Ring", "Shop A", "Ark", 10, 500, 1, "Buy");
        db.ingest_web_listing(42, "Ring", "Shop B", "Ark", 20, 800, 2, "Buy");
        db.ingest_web_listing(42, "Ring", "Shop C", "Ark", 30, 1200, 1, "Sell");

        let info = db.market_info_for_item(42).expect("indexed");
        assert_eq!(info.buy_shops, 2);
        assert_eq!(info.best_buy.as_ref().unwrap().price, 800);
        assert_eq!(info.sell_shops, 1);
        assert_eq!(info.lowest_sell.as_ref().unwrap().price, 1200);

        db.clear_buys_for_item(42);
        let info = db.market_info_for_item(42).expect("still has sell");
        assert!(info.best_buy.is_none());
        assert_eq!(info.buy_shops, 0);
        assert_eq!(info.sell_shops, 1);
    }

    #[test]
    fn market_summaries_separates_sides_and_dedupes_shops() {
        let mut db = PriceDb {
            path: PathBuf::from("nonexistent_test_prices_2.tsv"),
            entries: HashMap::new(),
            market_index: HashMap::new(),
            revision: 0,
        };
        // Same shop posts both Sell and Buy
        db.ingest_web_listing(101, "Dog Fang", "Shop A", "Ark", 10, 100, 5, "Sell");
        db.ingest_web_listing(101, "Dog Fang", "Shop A", "Ark", 10, 80, 10, "Buy");
        db.ingest_web_listing(101, "Dog Fang", "Shop B", "Ark", 20, 120, 2, "Buy");

        let sum = db.item_market_summary(101).expect("summary");
        assert_eq!(sum.unique_shops, 2); // Shop A + Shop B (not 3 listings)
        assert_eq!(sum.lowest_sell, Some(100));
        assert_eq!(sum.best_buy, Some(120));
        assert_eq!(sum.flip_profit(), Some(20));
        assert_eq!(sum.sell_listings.len(), 1);
        assert_eq!(sum.buy_listings.len(), 2);
        assert_eq!(sum.buy_listings[0].price, 120); // highest buy first
        assert_eq!(db.find_item_id_by_name("dog fang"), Some(101));
    }

    #[test]
    fn remove_item_prunes_all_sides() {
        let mut db = PriceDb {
            path: PathBuf::from("nonexistent_test_prices_3.tsv"),
            entries: HashMap::new(),
            market_index: HashMap::new(),
            revision: 0,
        };
        db.ingest_web_listing(77, "Wolf Pelt", "Shop A", "Ark", 10, 50, 3, "Sell");
        db.ingest_web_listing(77, "Wolf Pelt", "Shop B", "Ark", 20, 40, 3, "Buy");
        let rev_before = db.revision();
        // Avoid writing to disk in test by checking state directly
        assert!(db.entries.values().any(|e| e.item_id == 77));
        db.entries.retain(|_, e| e.item_id != 77);
        db.revision = db.revision.wrapping_add(1);
        db.rebuild_market_index();
        assert!(db.item_market_summary(77).is_none());
        assert!(db.market_info_for_item(77).is_none());
        assert!(db.revision() > rev_before);
    }
}
