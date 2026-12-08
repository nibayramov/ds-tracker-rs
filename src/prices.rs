use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::db::TrackerDb;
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
    db: TrackerDb,
    entries: HashMap<(String, i32, String), PriceEntry>,
    market_index: HashMap<i32, ItemMarketInfo>,
    shop_branches: HashMap<String, Vec<(String, i32)>>,
    revision: u64,
    unique_items_cache: std::cell::Cell<(u64, usize)>,
    saved_revision: std::cell::Cell<u64>,
    summary_cache: std::cell::RefCell<(u64, HashMap<i32, Option<ItemMarketSummary>>)>,
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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
    crate::db::norm_side(side).to_string()
}

fn entry_key(shop_name: &str, item_id: i32, side: &str) -> (String, i32, String) {
    (shop_name.trim().to_lowercase(), item_id, norm_side(side))
}

impl PriceDb {
    pub fn load(db: TrackerDb) -> Self {
        let mut price_db = Self {
            db,
            entries: HashMap::new(),
            market_index: HashMap::new(),
            shop_branches: HashMap::new(),
            revision: 0,
            unique_items_cache: std::cell::Cell::new((u64::MAX, 0)),
            saved_revision: std::cell::Cell::new(0),
            summary_cache: std::cell::RefCell::new((u64::MAX, HashMap::new())),
        };

        price_db.db.with_conn(|conn| {
            let Ok(mut stmt) = conn.prepare(
                "SELECT timestamp_secs, shop_id, shop_name, location, location_id,
                        item_id, item_name, level, price, qty, side
                 FROM prices",
            ) else {
                return;
            };
            let Ok(rows) = stmt.query_map([], |row| {
                Ok(PriceEntry {
                    timestamp_secs: row.get::<_, i64>(0)? as u64,
                    shop_id: row.get(1)?,
                    shop_name: row.get(2)?,
                    location: row.get(3)?,
                    location_id: row.get(4)?,
                    item_id: row.get(5)?,
                    item_name: row.get(6)?,
                    level: row.get(7)?,
                    price: row.get::<_, i64>(8)? as u64,
                    qty: row.get(9)?,
                    side: norm_side(&row.get::<_, String>(10)?),
                })
            }) else {
                return;
            };

            for entry in rows.flatten() {
                let key = entry_key(&entry.shop_name, entry.item_id, &entry.side);
                let replace = match price_db.entries.get(&key) {
                    Some(prev) => entry.timestamp_secs >= prev.timestamp_secs,
                    None => true,
                };
                if replace {
                    price_db.entries.insert(key, entry);
                }
            }

            // Older builds stored the player's tile (labelled "Tile (Region)") as a shop branch
            // on every in-game shop read, producing dozens of bogus branches per shop. Web and
            // shop-map towns never contain parentheses, so drop those rows.
            let _ = conn.execute("DELETE FROM shop_locations WHERE town LIKE '%(%)'", []);

            if let Ok(mut stmt) = conn.prepare(
                "SELECT shop_key, town, location_id FROM shop_locations ORDER BY location_id ASC",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i32>(2)?,
                    ))
                }) {
                    for (shop_key, town, lid) in rows.flatten() {
                        if lid > 0 && !shop_key.is_empty() {
                            let list = price_db.shop_branches.entry(shop_key).or_default();
                            if !list.iter().any(|(_, existing)| *existing == lid) {
                                list.push((town, lid));
                            }
                        }
                    }
                }
            }
        });

        price_db.rebuild_market_index();
        price_db
    }

    pub fn save(&self) {
        if self.saved_revision.get() == self.revision {
            return;
        }
        self.saved_revision.set(self.revision);
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            if tx.execute("DELETE FROM prices", []).is_err() {
                return;
            }
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT OR REPLACE INTO prices
                     (shop_key, item_id, side, timestamp_secs, shop_id, shop_name, location,
                      location_id, item_name, level, price, qty)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                ) else {
                    return;
                };
                for ((shop_key, _, _), e) in &self.entries {
                    let _ = stmt.execute(params![
                        shop_key,
                        e.item_id,
                        e.side,
                        e.timestamp_secs as i64,
                        e.shop_id,
                        e.shop_name,
                        e.location,
                        e.location_id,
                        e.item_name,
                        e.level,
                        e.price as i64,
                        e.qty,
                    ]);
                }
            }
            let _ = tx.commit();
        });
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

        // The player's tile is not a reliable shop location (the shop snapshot stays readable
        // while walking around), so it is never stored as a shop branch. Branches come only
        // from darkswords.net (shop-map catalog / shop-search rows).

        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
            self.rebuild_market_index();
            self.save();
        }
        changed
    }

    #[cfg(test)]
    pub fn clear_buys_for_item(&mut self, item_id: i32) {
        self.clear_buys_for_item_deferred(item_id);
        self.rebuild_market_index();
    }

    /// Like `clear_buys_for_item` but leaves the market index stale; call `refresh_index` after a batch.
    pub fn clear_buys_for_item_deferred(&mut self, item_id: i32) {
        self.entries.retain(|_, e| {
            !(e.item_id == item_id && e.side.eq_ignore_ascii_case("Buy"))
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn refresh_index(&mut self) {
        self.rebuild_market_index();
    }

    #[allow(clippy::too_many_arguments)]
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
        self.ingest_web_listing_deferred(item_id, item_name, shop_name, town, location_id, price, qty, side);
        self.rebuild_market_index();
    }

    /// Like `ingest_web_listing` but leaves the market index stale; call `refresh_index` after a batch.
    #[allow(clippy::too_many_arguments)]
    pub fn ingest_web_listing_deferred(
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
        if location_id > 0 {
            self.merge_shop_branches(shop_name, &[(town.to_string(), location_id)]);
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Return all known `(town, location_id)` branches for a shop (case-insensitive).
    pub fn branches_for_shop(&self, shop_name: &str) -> &[(String, i32)] {
        let key = shop_name.trim().to_lowercase();
        self.shop_branches
            .get(&key)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Merge one or more `(town, location_id)` branches for a single shop and persist to SQLite.
    pub fn merge_shop_branches(&mut self, shop_name: &str, branches: &[(String, i32)]) -> bool {
        self.merge_branches(std::iter::once((shop_name, branches))) > 0
    }

    /// Replace a shop's branches with the full list from a darkswords.net shop-search row
    /// (each row lists every current branch of the shop). Returns true if anything changed.
    pub fn replace_shop_branches(&mut self, shop_name: &str, branches: &[(String, i32)]) -> bool {
        self.replace_branches(std::iter::once((shop_name, branches))) > 0
    }

    /// Apply the full `shop-map` catalog: every listed shop's branches become exactly the
    /// catalog's (dropping moved/closed locations). Shops absent from the catalog are kept.
    pub fn merge_shop_catalog(&mut self, catalog: &HashMap<String, Vec<(String, i32)>>) -> usize {
        self.replace_branches(catalog.iter().map(|(k, v)| (k.as_str(), v.as_slice())))
    }

    /// Authoritative replace: returns the number of shops whose branch list changed.
    fn replace_branches<'a>(
        &mut self,
        shops: impl Iterator<Item = (&'a str, &'a [(String, i32)])>,
    ) -> usize {
        let mut changed: Vec<(String, Vec<(String, i32)>)> = Vec::new();
        for (raw_key, branches) in shops {
            let key = raw_key.trim().to_lowercase();
            if key.is_empty() {
                continue;
            }
            let mut fresh: Vec<(String, i32)> = Vec::new();
            for (town, lid) in branches {
                if *lid > 0 && !fresh.iter().any(|(_, id)| id == lid) {
                    fresh.push((town.trim().to_string(), *lid));
                }
            }
            if fresh.is_empty() {
                continue;
            }
            let same = self
                .shop_branches
                .get(&key)
                .is_some_and(|old| *old == fresh);
            if !same {
                self.shop_branches.insert(key.clone(), fresh.clone());
                changed.push((key, fresh));
            }
        }
        if changed.is_empty() {
            return 0;
        }
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            {
                let Ok(mut del) = tx.prepare("DELETE FROM shop_locations WHERE shop_key = ?1")
                else {
                    return;
                };
                let Ok(mut ins) = tx.prepare(
                    "INSERT OR REPLACE INTO shop_locations (shop_key, location_id, town)
                     VALUES (?1, ?2, ?3)",
                ) else {
                    return;
                };
                for (key, list) in &changed {
                    let _ = del.execute(params![key]);
                    for (town, lid) in list {
                        let _ = ins.execute(params![key, lid, town]);
                    }
                }
            }
            let _ = tx.commit();
        });
        changed.len()
    }

    /// Shared merge: returns the number of rows inserted or updated.
    fn merge_branches<'a>(
        &mut self,
        shops: impl Iterator<Item = (&'a str, &'a [(String, i32)])>,
    ) -> usize {
        let mut to_upsert: Vec<(String, String, i32)> = Vec::new();
        for (raw_key, branches) in shops {
            let key = raw_key.trim().to_lowercase();
            if key.is_empty() {
                continue;
            }
            let list = self.shop_branches.entry(key.clone()).or_default();
            for (town, lid) in branches {
                if *lid <= 0 {
                    continue;
                }
                let town_clean = town.trim().to_string();
                if let Some(existing) = list.iter_mut().find(|(_, id)| *id == *lid) {
                    if existing.0.is_empty() && !town_clean.is_empty() {
                        existing.0 = town_clean.clone();
                        to_upsert.push((key.clone(), town_clean, *lid));
                    }
                } else {
                    list.push((town_clean.clone(), *lid));
                    to_upsert.push((key.clone(), town_clean, *lid));
                }
            }
        }
        if to_upsert.is_empty() {
            return 0;
        }
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO shop_locations (shop_key, location_id, town)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(shop_key, location_id) DO UPDATE SET
                        town = CASE WHEN excluded.town != '' THEN excluded.town ELSE shop_locations.town END",
                ) else {
                    return;
                };
                for (key, town, lid) in &to_upsert {
                    let _ = stmt.execute(params![key, lid, town]);
                }
            }
            let _ = tx.commit();
        });
        to_upsert.len()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Map of `location_id -> unique scanned shop names` for map markers.
    pub fn shop_names_by_location(&self) -> HashMap<i32, Vec<String>> {
        let mut by_loc: HashMap<i32, Vec<String>> = HashMap::new();
        for e in self.entries.values() {
            if e.location_id <= 0 || e.shop_name.is_empty() {
                continue;
            }
            let list = by_loc.entry(e.location_id).or_default();
            if !list.iter().any(|n| n.eq_ignore_ascii_case(&e.shop_name)) {
                list.push(e.shop_name.clone());
            }
        }
        for list in by_loc.values_mut() {
            list.sort_by_key(|s| s.to_lowercase());
        }
        by_loc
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

    /// Fill missing or stale location_ids using the darkswords.net/library/shop-map catalog.
    /// An ID not among the shop's current catalog branches is treated as stale.
    pub fn backfill_location_ids(
        &mut self,
        catalog: &HashMap<String, Vec<(String, i32)>>,
    ) -> usize {
        let mut filled = 0usize;
        for e in self.entries.values_mut() {
            if let Some(branches) = catalog.get(&e.shop_name.trim().to_lowercase()) {
                if e.location_id > 0 && branches.iter().any(|(_, lid)| *lid == e.location_id) {
                    continue;
                }
                let loc_lower = e.location.to_lowercase();
                let picked = branches
                    .iter()
                    .find(|(town, _)| !town.is_empty() && loc_lower.contains(&town.to_lowercase()))
                    .or_else(|| branches.first());
                if let Some((town, lid)) = picked {
                    e.location_id = *lid;
                    if !town.is_empty() {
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
        self.db.with_conn(|conn| {
            let _ = conn.execute("DELETE FROM prices", []);
        });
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
        self.db.with_conn(|conn| {
            let _ = conn.execute("DELETE FROM prices WHERE item_id = ?1", params![item_id]);
        });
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
        let mut cache = self.summary_cache.borrow_mut();
        if cache.0 != self.revision {
            cache.0 = self.revision;
            cache.1.clear();
        }
        if let Some(hit) = cache.1.get(&item_id) {
            return hit.clone();
        }
        let res = self.compute_item_market_summary(item_id);
        cache.1.insert(item_id, res.clone());
        res
    }

    fn compute_item_market_summary(&self, item_id: i32) -> Option<ItemMarketSummary> {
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
        let (rev, n) = self.unique_items_cache.get();
        if rev == self.revision {
            return n;
        }
        let ids: std::collections::HashSet<i32> = self.entries.values().map(|e| e.item_id).collect();
        self.unique_items_cache.set((self.revision, ids.len()));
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
        self.db.path().to_string_lossy().into_owned()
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
        let mut db = PriceDb::load(TrackerDb::open_in_memory());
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
        let mut db = PriceDb::load(TrackerDb::open_in_memory());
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
        let handle = TrackerDb::open_in_memory();
        let mut db = PriceDb::load(handle.clone());
        db.ingest_web_listing(77, "Wolf Pelt", "Shop A", "Ark", 10, 50, 3, "Sell");
        db.ingest_web_listing(77, "Wolf Pelt", "Shop B", "Ark", 20, 40, 3, "Buy");
        db.save();
        let rev_before = db.revision();
        assert!(db.remove_item(77));
        assert!(db.item_market_summary(77).is_none());
        assert!(db.market_info_for_item(77).is_none());
        assert!(db.revision() > rev_before);

        let reloaded = PriceDb::load(handle);
        assert!(reloaded.item_market_summary(77).is_none());
    }

    #[test]
    fn catalog_replaces_stale_branches_and_load_drops_scan_rows() {
        let handle = TrackerDb::open_in_memory();
        let mut db = PriceDb::load(handle.clone());
        db.merge_shop_branches("Nest", &[("Ice Castle".into(), 13243), ("City in Clouds".into(), 19590)]);
        handle.with_conn(|c| {
            c.execute(
                "INSERT INTO shop_locations (shop_key, location_id, town) VALUES ('other', 19486, 'Square of Dawn (City in Clouds)')",
                [],
            )
            .unwrap();
        });

        let mut catalog = HashMap::new();
        catalog.insert("nest".to_string(), vec![("New Arkijah Town".to_string(), 21950)]);
        assert_eq!(db.merge_shop_catalog(&catalog), 1);
        assert_eq!(db.branches_for_shop("Nest"), &[("New Arkijah Town".to_string(), 21950)]);

        let reloaded = PriceDb::load(handle);
        assert_eq!(reloaded.branches_for_shop("nest"), &[("New Arkijah Town".to_string(), 21950)]);
        assert!(reloaded.branches_for_shop("other").is_empty());
    }

    #[test]
    fn backfill_rewrites_stale_location_id() {
        let mut db = PriceDb::load(TrackerDb::open_in_memory());
        db.ingest_web_listing(5, "Feather", "Nest", "Square of Dawn (City in Clouds)", 19486, 100, 1, "Sell");
        db.ingest_web_listing(6, "Pelt", "Other", "Ark", 10, 100, 1, "Sell");
        let mut catalog = HashMap::new();
        catalog.insert("nest".to_string(), vec![("New Arkijah Town".to_string(), 21950)]);
        catalog.insert("other".to_string(), vec![("Ark".to_string(), 10)]);
        assert_eq!(db.backfill_location_ids(&catalog), 1);
        let s = db.item_market_summary(5).unwrap();
        assert_eq!(s.sell_listings[0].location_id, 21950);
        assert_eq!(s.sell_listings[0].location, "New Arkijah Town");
    }
}
