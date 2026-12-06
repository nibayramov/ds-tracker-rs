//! Game polling, automation (auto-collect / auto-attack / numpad) and background
//! web jobs. Logic moved verbatim from the original main.rs; only status messages
//! now go through `notify()` so they surface in the status bar.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::state::{AppEvent, EventKind, PriceSubTab};
use super::TrackerApp;
use crate::reader::{
    aggregate_bag_items, click_target, find_darkswords_pid, is_process_foreground, is_vk_down,
    send_key_g, send_key_num0, DarkSwordsReader,
};
use crate::web_market::{self, WebListing};

/// Build a status-bar event (free fn so it can be assigned while other fields are borrowed).
pub(crate) fn ev(kind: EventKind, text: impl Into<String>) -> Option<AppEvent> {
    Some(AppEvent {
        kind,
        text: text.into(),
        at: Instant::now(),
    })
}

impl TrackerApp {
    pub(crate) fn notify(&mut self, kind: EventKind, text: impl Into<String>) {
        self.event = ev(kind, text);
    }

    /// Shop → #location catalog fetched at startup (was only polled inside the Prices tab).
    pub(crate) fn poll_shop_map(&mut self) {
        if let Some(ref rx) = self.shop_map_rx {
            if let Ok(catalog) = rx.try_recv() {
                let filled = self.price_db.backfill_location_ids(&catalog);
                self.shop_map_rx = None;
                if filled > 0 {
                    self.notify(
                        EventKind::Info,
                        format!("Matched #Location IDs for {filled} shop listings"),
                    );
                }
            }
        }
    }

    pub(crate) fn poll(&mut self) {
        self.last_poll = Instant::now();
        let t0 = Instant::now();

        if self.reader.is_none() {
            match find_darkswords_pid() {
                Some(pid) => match DarkSwordsReader::attach(pid) {
                    Ok(r) => {
                        self.status = format!("Connected (PID {pid})");
                        self.reader = Some(r);
                    }
                    Err(e) => {
                        self.status = e;
                        self.snapshot = None;
                        return;
                    }
                },
                None => {
                    self.status = "Waiting for DarkSwords.exe...".into();
                    self.snapshot = None;
                    return;
                }
            }
        }

        if let Some(ref r) = self.reader {
            match r.snapshot() {
                Some(snap) => {
                    self.last_read_us = t0.elapsed().as_micros();
                    self.status = format!("Live (PID {}) • {} µs", r.pid(), self.last_read_us);

                    let moved = snap.location.location_id != 0
                        && snap.location.location_id != self.last_loc_id;

                    if self.auto_collect {
                        let timer_due = self.last_collect.elapsed()
                            >= Duration::from_millis(self.auto_collect_ms);
                        if moved || timer_due {
                            if send_key_g(r.pid()) {
                                self.collect_count += 1;
                                self.last_collect = Instant::now();
                            }
                        }
                    }

                    // Reset selection to #1 when moving to a new room or when target list shrinks
                    if moved || snap.targets.is_empty() || self.selected_target >= snap.targets.len() {
                        self.selected_target = 0;
                    }

                    if self.auto_num0 {
                        let timer_due = self.last_num0.elapsed()
                            >= Duration::from_millis(self.auto_num0_ms);
                        if (moved || timer_due) && is_process_foreground(r.pid()) {
                            if self.numpad_enabled {
                                if let Some(t) = snap
                                    .targets
                                    .get(self.selected_target)
                                    .or_else(|| snap.targets.first())
                                {
                                    click_target(snap.target_hwnd, t.click_x, t.click_y);
                                }
                            }
                            if send_key_num0(r.pid()) {
                                self.num0_count += 1;
                                self.last_num0 = Instant::now();
                            }
                        }
                    }

                    // Numpad controls:
                    // - Num 1..9: click/select target #1..#9
                    // - Num 0: if targets exist, click selected target (defaults to #1) so in-game Num 0 attacks it
                    if self.numpad_enabled {
                        for n in 1..=9usize {
                            let down = is_vk_down(0x60 + n as i32); // VK_NUMPAD1..VK_NUMPAD9
                            if down && !self.num_was_down[n] {
                                if let Some(t) = snap.targets.get(n - 1) {
                                    self.selected_target = n - 1;
                                    click_target(snap.target_hwnd, t.click_x, t.click_y);
                                }
                            }
                            self.num_was_down[n] = down;
                        }
                        let num0_down = is_vk_down(0x60); // VK_NUMPAD0
                        if num0_down && !self.num_was_down[0] {
                            if let Some(t) = snap.targets.get(self.selected_target).or_else(|| snap.targets.first()) {
                                click_target(snap.target_hwnd, t.click_x, t.click_y);
                            }
                        }
                        self.num_was_down[0] = num0_down;
                    }

                    self.last_loc_id = snap.location.location_id;
                    self.session.update(&snap, moved);

                    // Record location visits & mobs seen in room
                    if moved {
                        self.world_db.record_location_visit(&snap.location);
                    }
                    if !snap.targets.is_empty() {
                        self.world_db.record_mobs(&snap.location, &snap.targets);
                        let active_mob = snap
                            .targets
                            .get(self.selected_target)
                            .filter(|t| t.is_mob && !t.label.starts_with("pers "))
                            .or_else(|| {
                                snap.targets
                                    .iter()
                                    .find(|t| t.is_mob && !t.label.starts_with("pers "))
                            });
                        if let Some(m) = active_mob {
                            self.last_mob_in_room = Some((
                                m.label.clone(),
                                snap.location.location_id,
                                snap.location.region.clone(),
                                Instant::now(),
                            ));
                        }
                    }

                    // Poll shop listings & backpack every 500ms so combat polling stays fast
                    if self.last_shop_poll.elapsed() >= Duration::from_millis(500) {
                        self.last_shop_poll = Instant::now();
                        self.world_db.ingest_codex_drops(&r.read_known_drops());
                        if !self.world_db.map_tiles_loaded() {
                            self.world_db.ingest_map_tiles(&r.read_map_tiles());
                        }
                        if let Some(shop) = r.read_shop() {
                            let loc_label = if snap.location.location_name.is_empty() {
                                snap.location.region.clone()
                            } else if snap.location.region.is_empty() {
                                snap.location.location_name.clone()
                            } else {
                                format!("{} ({})", snap.location.location_name, snap.location.region)
                            };
                            let added = self.price_db.ingest_shop(
                                &shop,
                                &loc_label,
                                snap.location.location_id,
                            );
                            if added > 0 {
                                self.event = ev(
                                    EventKind::Success,
                                    format!("Saved {added} prices from \"{}\"", shop.shop_name),
                                );
                            }
                            self.current_shop = Some(shop);
                        }
                        if let Some(new_inv) = r.read_inventory_if_changed() {
                            let new_bag = aggregate_bag_items(&new_inv);
                            let new_counts: HashMap<i32, usize> =
                                new_bag.iter().map(|b| (b.item_id, b.count)).collect();
                            if let Some(ref old_counts) = self.prev_bag_counts {
                                // Attribute newly looted items to the mob just fought in this room
                                // (only if gold did not decrease, avoiding shop purchases)
                                if snap.gold >= self.prev_gold {
                                    if let Some((ref mob_name, mob_loc, ref mob_reg, seen_at)) =
                                        self.last_mob_in_room
                                    {
                                        if mob_loc == snap.location.location_id
                                            && seen_at.elapsed() <= Duration::from_secs(15)
                                        {
                                            for item in &new_bag {
                                                let old_q = old_counts
                                                    .get(&item.item_id)
                                                    .copied()
                                                    .unwrap_or(0);
                                                if item.count > old_q {
                                                    let gained = (item.count - old_q) as u32;
                                                    self.world_db.record_live_drop(
                                                        mob_name,
                                                        item.item_id,
                                                        &item.name,
                                                        mob_reg,
                                                        gained,
                                                    );
                                                    let est_unit = self
                                                        .price_db
                                                        .buy_summary_for_item(item.item_id)
                                                        .map(|s| s.max_price)
                                                        .or_else(|| {
                                                            self.price_db
                                                                .market_info_for_item(item.item_id)
                                                                .and_then(|m| {
                                                                    m.best_buy
                                                                        .as_ref()
                                                                        .map(|q| q.price)
                                                                        .or_else(|| {
                                                                            m.lowest_sell
                                                                                .as_ref()
                                                                                .map(|q| q.price)
                                                                        })
                                                                })
                                                        })
                                                        .unwrap_or(0);
                                                    self.session.record_drop(
                                                        mob_name,
                                                        item.item_id,
                                                        &item.name,
                                                        gained,
                                                        est_unit,
                                                        mob_reg,
                                                    );
                                                    self.last_drop_note = format!(
                                                        "Drop: {} -> {} (+{})",
                                                        mob_name, item.name, gained
                                                    );
                                                    self.event = ev(
                                                        EventKind::Drop,
                                                        self.last_drop_note.clone(),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            self.prev_bag_counts = Some(new_counts);
                            self.prev_gold = snap.gold;
                            self.bag_items = new_bag;
                            self.inventory_items = new_inv;
                            self.inventory_gen = self.inventory_gen.wrapping_add(1);
                        }
                    }

                    self.snapshot = Some(snap);
                }
                None => {
                    self.reader = None;
                    self.snapshot = None;
                    self.status = "Lost connection — reconnecting...".into();
                }
            }
        }
    }

    pub(crate) fn start_web_search(&mut self, query: String) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.web_query = q.clone();
        self.price_subtab = PriceSubTab::WebSearch;
        self.web_loading = true;
        self.web_status = format!("Searching darkswords.net for \"{q}\"...");
        self.prices_ui.web_item_filter = None;
        self.prices_ui.web_town_filter = None;
        self.prices_ui.web_selected_item = None;
        self.prices_ui.compact_detail = false;
        // Record in recent searches (deduped, most recent first, max 6)
        self.web_recent.retain(|r| !r.eq_ignore_ascii_case(&q));
        self.web_recent.insert(0, q.clone());
        self.web_recent.truncate(6);
        let (tx, rx) = mpsc::channel();
        self.web_rx = Some(rx);
        std::thread::spawn(move || {
            let res = web_market::search_goods(&q);
            let _ = tx.send((q, res));
        });
    }

    pub(crate) fn poll_web_search(&mut self) {
        if let Some(ref rx) = self.web_rx {
            if let Ok((q, res)) = rx.try_recv() {
                self.web_loading = false;
                self.web_rx = None;
                match res {
                    Ok(list) => {
                        self.web_status = if list.is_empty() {
                            format!("No player shop listings found for \"{q}\"")
                        } else {
                            format!("Found {} listings for \"{q}\"", list.len())
                        };
                        self.web_results = list;
                    }
                    Err(e) => {
                        self.web_status = format!("Search failed: {e}");
                        self.event = ev(EventKind::Warn, format!("Market search failed: {e}"));
                    }
                }
            }
        }
    }

    pub(crate) fn parse_loc_id(loc_code: &str) -> i32 {
        loc_code
            .trim()
            .trim_start_matches('#')
            .parse::<i32>()
            .unwrap_or(0)
    }

    pub(crate) fn resolve_location_id(&self, loc_id: i32, location_text: &str) -> i32 {
        if loc_id > 0 {
            return loc_id;
        }
        let lt = location_text.trim().to_lowercase();
        if lt.is_empty() {
            return 0;
        }
        for l in self.world_db.locations.values() {
            let full = format!("{} ({})", l.location_name, l.region).to_lowercase();
            if full == lt || l.location_name.to_lowercase() == lt {
                return l.location_id;
            }
        }
        0
    }

    pub(crate) fn navigate_to_location(&mut self, ctx: &egui::Context, loc_id: i32, label: &str) {
        if loc_id <= 0 {
            return;
        }
        ctx.copy_text(format!("#{loc_id}"));
        let moved = self
            .reader
            .as_ref()
            .map(|r| r.move_to_location(loc_id))
            .unwrap_or(false);
        if moved {
            self.notify(EventKind::Travel, format!("Moving to {label} (#{loc_id})"));
            return;
        }
        self.notify(
            EventKind::Info,
            format!("Copied #{loc_id} ({label}) — open the in-game Map to move"),
        );
    }

    pub(crate) fn start_bag_market_sync(&mut self) {
        if self.bag_sync_running {
            return;
        }
        let items: Vec<(i32, String)> = self
            .bag_items
            .iter()
            .filter(|b| !b.name.contains("[Soulbound]") && !b.name.starts_with("Item #"))
            .map(|b| (b.item_id, b.name.clone()))
            .collect();
        if items.is_empty() {
            self.bag_sync_progress = "No tradable items in backpack.".into();
            return;
        }
        self.bag_sync_running = true;
        self.bag_sync_total = items.len();
        self.bag_sync_done = 0;
        self.bag_sync_found = 0;
        self.bag_sync_progress = format!("Syncing 0/{} tradable items...", items.len());
        let (tx, rx) = mpsc::channel();
        self.bag_sync_rx = Some(rx);
        std::thread::spawn(move || {
            for (iid, name) in items {
                let buyers: Vec<WebListing> = web_market::search_goods(&name)
                    .ok()
                    .map(|list| {
                        let exact: Vec<_> = list
                            .iter()
                            .filter(|r| r.item_name.eq_ignore_ascii_case(&name))
                            .cloned()
                            .collect();
                        let src = if exact.is_empty() { list } else { exact };
                        src.into_iter().filter(|r| r.buy_price > 0).collect()
                    })
                    .unwrap_or_default();
                if tx.send((iid, name, buyers)).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        });
    }

    pub(crate) fn poll_bag_market_sync(&mut self) {
        let mut finished = false;
        let mut updated = 0usize;
        if let Some(ref rx) = self.bag_sync_rx {
            loop {
                match rx.try_recv() {
                    Ok((iid, name, buyers)) => {
                        self.bag_sync_done += 1;
                        self.price_db.clear_buys_for_item(iid);
                        for w in buyers {
                            let loc_id = Self::parse_loc_id(&w.loc_code);
                            if w.buy_price > 0 {
                                self.price_db.ingest_web_listing(
                                    iid,
                                    &name,
                                    &w.shop_name,
                                    &w.town,
                                    loc_id,
                                    w.buy_price,
                                    w.qty as i32,
                                    "Buy",
                                );
                                updated += 1;
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }
        if updated > 0 {
            self.bag_sync_found += updated;
            self.price_db.save();
        }
        if self.bag_sync_running && !finished {
            self.bag_sync_progress = format!(
                "Synced {}/{} items · {} buy orders found",
                self.bag_sync_done, self.bag_sync_total, self.bag_sync_found
            );
        }
        if finished {
            self.bag_sync_running = false;
            self.bag_sync_rx = None;
            self.bag_sync_progress = format!(
                "Synced {} items · {} buy orders found",
                self.bag_sync_done, self.bag_sync_found
            );
            self.notify(
                EventKind::Success,
                format!(
                    "Synced {} bag items ({} buy orders)",
                    self.bag_sync_done, self.bag_sync_found
                ),
            );
        }
    }

    pub(crate) fn start_bestiary_sync(&mut self) {
        if self.bestiary_sync_running {
            return;
        }
        self.bestiary_db.clear();
        let (tx, rx) = mpsc::channel();
        self.bestiary_sync_rx = Some(rx);
        self.bestiary_sync_running = true;
        self.bestiary_sync_done = 0;
        self.bestiary_sync_total = 0;
        crate::bestiary::spawn_full_sync(tx);
    }

    pub(crate) fn lookup_bestiary_mob(&mut self, mob_name: String) {
        if self.bestiary_sync_running {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.bestiary_sync_rx = Some(rx);
        self.bestiary_sync_running = true;
        self.bestiary_sync_done = 0;
        self.bestiary_sync_total = 1;
        crate::bestiary::spawn_single_lookup(mob_name, tx);
    }

    pub(crate) fn poll_bestiary_sync(&mut self) {
        let mut finished = false;
        let mut changed = false;
        let mut final_msg: Option<(EventKind, String)> = None;

        if let Some(ref rx) = self.bestiary_sync_rx {
            loop {
                match rx.try_recv() {
                    Ok(crate::bestiary::BestiarySyncMsg::Page {
                        done_pages,
                        total_pages,
                        mobs,
                    }) => {
                        self.bestiary_sync_done = done_pages;
                        self.bestiary_sync_total = total_pages;
                        if self.bestiary_db.merge_batch(mobs) > 0 {
                            changed = true;
                        }
                    }
                    Ok(crate::bestiary::BestiarySyncMsg::SingleResult(mobs)) => {
                        self.bestiary_sync_done = 1;
                        self.bestiary_sync_total = 1;
                        let n = self.bestiary_db.merge_batch(mobs);
                        if n > 0 {
                            changed = true;
                            final_msg = Some((
                                EventKind::Success,
                                format!("Updated {n} bestiary entry from darkswords.net"),
                            ));
                        } else {
                            final_msg = Some((
                                EventKind::Info,
                                "No matching entry found in official bestiary".into(),
                            ));
                        }
                        finished = true;
                        break;
                    }
                    Ok(crate::bestiary::BestiarySyncMsg::Finished { total_mobs }) => {
                        finished = true;
                        final_msg = Some((
                            EventKind::Success,
                            format!("Synced {total_mobs} monsters from official DarkSwords Bestiary"),
                        ));
                        break;
                    }
                    Ok(crate::bestiary::BestiarySyncMsg::Error(e)) => {
                        finished = true;
                        final_msg = Some((
                            EventKind::Warn,
                            format!("Bestiary sync failed: {e}"),
                        ));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }

        if changed && (finished || self.bestiary_sync_done % 5 == 0) {
            self.bestiary_db.save();
        }
        if finished {
            self.bestiary_sync_running = false;
            self.bestiary_sync_rx = None;
            if let Some((kind, text)) = final_msg {
                self.notify(kind, text);
            }
        }
    }

    pub(crate) fn register_live_mob_portraits(&mut self, ctx: &egui::Context) {
        let (Some(ref reader), Some(ref snap)) = (&self.reader, &self.snapshot) else {
            return;
        };
        for t in &snap.targets {
            if !t.is_mob || t.label.starts_with("pers ") || t.label.starts_with("Target #") {
                continue;
            }
            let mem_ver = reader.cached_mob_image_version(&t.label);
            if mem_ver > self.mob_avatars.live_version(&t.label) {
                reader.with_cached_mob_image(&t.label, |ver, bytes| {
                    self.mob_avatars.register_live_bytes(ctx, &t.label, ver, bytes);
                });
            }
        }
    }
}
