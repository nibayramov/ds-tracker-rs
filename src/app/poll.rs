//! Game polling, automation (auto-collect / auto-attack / numpad) and background
//! web jobs. Logic moved verbatim from the original main.rs; only status messages
//! now go through `notify()` so they surface in the status bar.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::state::{AppEvent, EventKind, PriceSubTab};
use super::TrackerApp;
use crate::db::{CachedGuild, CachedQuest};
use crate::reader::{
    aggregate_bag_items, find_darkswords_pid, is_vk_down, DarkSwordsReader, GuildKind,
    LocationInfo, QuestInfo, QuestStatus, TargetInfo,
};
use crate::web_market::{self, WebListing};
use crate::world_db::TrackedLocation;

/// A corpse-loot event parsed from DarkSwords' live chat log (`TdsChatView`),
/// queued briefly until the next inventory diff supplies the exact `item_id`.
pub(crate) struct PendingChatLoot {
    pub mob_name: String,
    pub base_name: String,
    pub raw_name: String,
    pub region: String,
    pub remaining_qty: u32,
    pub at: Instant,
}

fn loot_matches_bag_name(loot: &PendingChatLoot, bag_name: &str) -> bool {
    let bn = bag_name.trim();
    if bn.is_empty() {
        return false;
    }
    if loot.base_name.eq_ignore_ascii_case(bn) || loot.raw_name.eq_ignore_ascii_case(bn) {
        return true;
    }
    // Fallback if chat raw_name has extra trailing suffix beyond bag_name
    let raw_l = loot.raw_name.to_ascii_lowercase();
    let bn_l = bn.to_ascii_lowercase();
    if let Some(rest) = raw_l.strip_prefix(&bn_l) {
        return rest.starts_with(' ') || rest.starts_with('(') || rest.starts_with('[');
    }
    false
}

/// Normalize a `TargetInfo::label` (strip aggro/flags, trailing `[level]` tags,
/// and trailing `(...)` modifier tags like `(Magic Adept)`) for exact mob matching.
pub(crate) fn normalize_target_mob_name(label: &str) -> String {
    let stripped = crate::world_db::strip_mob_flags(label);
    let mut s = stripped.trim();
    loop {
        let before = s;
        if let Some(open) = s.rfind('[') {
            if s.ends_with(']') {
                let inner = &s[open + 1..s.len() - 1];
                if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                    s = s[..open].trim();
                }
            }
        }
        if let Some(open) = s.rfind('(') {
            if s.ends_with(')') {
                s = s[..open].trim();
            }
        }
        if s == before {
            break;
        }
    }
    s.to_string()
}

/// Canonical lowercase key for matching mobs across `TargetInfo::label`,
/// `TerritoryMobEntry::mob_name`, and `extract_mission_mob(...)`.
pub(crate) fn canonical_mob_key(name: &str) -> String {
    normalize_target_mob_name(name).to_lowercase()
}

/// Resolve the display name of the player's current territory (region, falling back to location name).
pub(crate) fn current_territory_name(loc: &LocationInfo) -> String {
    let r = loc.region.trim();
    if !r.is_empty() {
        r.to_string()
    } else {
        loc.location_name.trim().to_string()
    }
}

/// Canonical mob keys for all active, tracked `InProgress` mission/kill/drop-hunt quests.
pub(crate) fn tracked_quest_mob_keys(quests: &[QuestInfo]) -> HashSet<String> {
    quests
        .iter()
        .filter(|q| q.tracked && q.status == QuestStatus::InProgress)
        .filter_map(|q| {
            super::tabs::quests::extract_mission_mob(&q.name, &q.target_name, q.quest_type)
        })
        .map(|m| canonical_mob_key(&m))
        .filter(|k| !k.is_empty())
        .collect()
}

/// Whether a mob (`mob_key`) in `territory_key` should be auto-attacked.
/// Manual per-territory overrides take precedence; otherwise active tracked quest mobs default to `true`.
pub(crate) fn is_mob_auto_attack_enabled(
    mob_key: &str,
    territory_key: &str,
    quest_mobs: &HashSet<String>,
    overrides: &HashMap<String, HashMap<String, bool>>,
) -> bool {
    if let Some(&forced) = overrides.get(territory_key).and_then(|m| m.get(mob_key)) {
        return forced;
    }
    quest_mobs.contains(mob_key)
}

/// Find the target index of a mob in the current room that is enabled for auto-attack.
/// Prefers `selected_target` if it already matches; returns `None` when no enabled mob is present.
fn find_auto_attack_mob_idx(
    targets: &[TargetInfo],
    quests: &[QuestInfo],
    selected_target: usize,
    territory_name: &str,
    overrides: &HashMap<String, HashMap<String, bool>>,
) -> Option<usize> {
    let quest_mobs = tracked_quest_mob_keys(quests);
    let territory_key = territory_name.trim().to_lowercase();
    let has_any_enabled = !quest_mobs.is_empty()
        || overrides
            .get(&territory_key)
            .map(|m| m.values().any(|&v| v))
            .unwrap_or(false);
    if !has_any_enabled {
        return None;
    }
    let matches_enabled = |t: &TargetInfo| -> bool {
        if !t.is_mob {
            return false;
        }
        let mob_key = canonical_mob_key(&t.label);
        if mob_key.is_empty() {
            return false;
        }
        is_mob_auto_attack_enabled(&mob_key, &territory_key, &quest_mobs, overrides)
    };
    targets
        .get(selected_target)
        .filter(|t| matches_enabled(t))
        .map(|_| selected_target)
        .or_else(|| targets.iter().position(matches_enabled))
}

/// Decide whether auto-attack should fire on this tick for `entity_id`.
/// Triggers immediately on room entry (`moved`) or whenever a new tracked mission mob appears
/// in `TargetPanel` (e.g., when room targets finish loading a tick after `location_id` changed),
/// and otherwise throttles repeated attacks on the same mob by `timer_due`.
fn should_trigger_auto_attack(
    moved: bool,
    entity_id: i32,
    last_entity_id: i32,
    timer_due: bool,
) -> bool {
    moved || entity_id != last_entity_id || timer_due
}

/// Decide whether `Auto-Stairs` should automatically traverse a single-stair exit upon entering
/// `loc` from `prev_loc_id`.
///
/// Guards:
/// 1. Real room transition (`prev_loc_id > 0 && loc.location_id > 0 && loc.location_id != prev_loc_id`).
/// 2. No active in-game auto-walk path (`active_path.is_empty()`).
/// 3. Not currently busy fighting or collecting (`!busy`).
/// 4. Exactly one vertical exit (`exit_up > 0` XOR `exit_down > 0`) so dual-stair rooms never guess.
/// 5. Anti-recursion guard: `dest != prev_loc_id` so stepping off stairs never bounces back (`up -> down -> up`).
fn auto_stair_destination(
    loc: &LocationInfo,
    prev_loc_id: i32,
    active_path: &[i32],
    busy: bool,
) -> Option<i32> {
    if prev_loc_id <= 0 || loc.location_id <= 0 || loc.location_id == prev_loc_id {
        return None;
    }
    if !active_path.is_empty() || busy {
        return None;
    }
    let dest = match (loc.exit_up > 0, loc.exit_down > 0) {
        (true, false) => loc.exit_up,
        (false, true) => loc.exit_down,
        _ => return None,
    };
    if dest == prev_loc_id {
        return None;
    }
    Some(dest)
}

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

    fn record_confirmed_drop(
        &mut self,
        mob_name: &str,
        item_id: i32,
        item_name: &str,
        region: &str,
        gained: u32,
    ) {
        if gained == 0 || item_id <= 0 || item_name.is_empty() {
            return;
        }
        self.world_db
            .record_live_drop(mob_name, item_id, item_name, region, gained);
        let est_unit = self
            .price_db
            .buy_summary_for_item(item_id)
            .map(|s| s.max_price)
            .or_else(|| {
                self.price_db.market_info_for_item(item_id).and_then(|m| {
                    m.best_buy
                        .as_ref()
                        .map(|q| q.price)
                        .or_else(|| m.lowest_sell.as_ref().map(|q| q.price))
                })
            })
            .unwrap_or(0);
        self.session
            .record_drop(mob_name, item_id, item_name, gained, est_unit, region);
        self.last_drop_note = format!("Drop: {} -> {} (+{})", mob_name, item_name, gained);
        self.event = ev(EventKind::Drop, self.last_drop_note.clone());
    }

    /// Flush expired chat-loot entries (>8s old without a matching bag diff) using
    /// known item_id lookup by name, and drop any that cannot be resolved.
    fn flush_expired_chat_loots(&mut self) {
        if self.pending_chat_loots.is_empty() {
            return;
        }
        let mut keep = Vec::with_capacity(self.pending_chat_loots.len());
        let mut resolved = Vec::new();
        for loot in std::mem::take(&mut self.pending_chat_loots) {
            if loot.remaining_qty == 0 {
                continue;
            }
            if loot.at.elapsed() > Duration::from_secs(8) {
                if let Some(item_id) = self.world_db.resolve_item_id_by_name(&loot.base_name) {
                    resolved.push((
                        loot.mob_name,
                        item_id,
                        loot.base_name,
                        loot.region,
                        loot.remaining_qty,
                    ));
                }
            } else {
                keep.push(loot);
            }
        }
        self.pending_chat_loots = keep;
        for (mob_name, item_id, item_name, region, qty) in resolved {
            self.record_confirmed_drop(&mob_name, item_id, &item_name, &region, qty);
        }
    }

    /// Shop → #location catalog fetched at startup (was only polled inside the Prices tab).
    pub(crate) fn poll_shop_map(&mut self) {
        if let Some(ref rx) = self.shop_map_rx {
            if let Ok(catalog) = rx.try_recv() {
                self.price_db.merge_shop_catalog(&catalog);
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
            if self.last_attach_try.elapsed() < Duration::from_millis(1000) {
                return;
            }
            self.last_attach_try = Instant::now();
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
                Some(mut snap) => {
                    self.last_read_us = t0.elapsed().as_micros();
                    self.status = format!("Live (PID {}) • {} µs", r.pid(), self.last_read_us);

                    let moved = snap.location.location_id != 0
                        && snap.location.location_id != self.last_loc_id;

                    let active_dest = snap
                        .active_path
                        .last()
                        .copied()
                        .filter(|&d| d > 0 && d != snap.location.location_id);
                    if self.resume_move_dest == Some(snap.location.location_id) {
                        self.resume_move_dest = None;
                    }

                    let busy_collecting = self.auto_collect && !snap.ground_items.is_empty();
                    if busy_collecting {
                        if r.stop_moving() {
                            if let Some(dest) = active_dest {
                                self.resume_move_dest = Some(dest);
                            }
                        }
                        // Back-off: if the ground list does not change after several pickup
                        // attempts, the item is unpickable (weight, full bag, not ours).
                        // Slow down to one attempt per 10 s instead of hammering the server.
                        let sig = snap
                            .ground_items
                            .iter()
                            .fold(0u64, |h, g| {
                                h.wrapping_mul(1_000_003)
                                    .wrapping_add(g.entity_id as u64)
                                    .wrapping_mul(31)
                                    .wrapping_add(g.amount as u64)
                            });
                        if moved || sig != self.collect_sig {
                            self.collect_sig = sig;
                            self.collect_stuck_tries = 0;
                        }
                        let interval_ms = if self.collect_stuck_tries >= 3 {
                            10_000
                        } else {
                            self.auto_collect_ms
                        };
                        let timer_due =
                            self.last_collect.elapsed() >= Duration::from_millis(interval_ms);
                        if timer_due || (moved && self.collect_stuck_tries < 3) {
                            if r.signal_collect_ground_item(0) {
                                self.collect_count += 1;
                                self.collect_stuck_tries += 1;
                                self.last_collect = Instant::now();
                            }
                        }
                    }

                    // Reset selection to #1 when moving to a new room or when target list shrinks
                    if moved || snap.targets.is_empty() || self.selected_target >= snap.targets.len() {
                        self.selected_target = 0;
                    }
                    if moved {
                        self.last_auto_attack_entity_id = 0;
                    }

                    // Resolve the preferred mob target index (selected target if it is a mob,
                    // otherwise the first mob in the room).
                    let preferred_mob_idx = snap
                        .targets
                        .get(self.selected_target)
                        .filter(|t| t.is_mob)
                        .map(|_| self.selected_target)
                        .or_else(|| snap.targets.iter().position(|t| t.is_mob));

                    let mut busy_fighting = false;
                    if self.auto_num0 && !snap.dblclick_attack_blocked {
                        // Hydrate missing quest target_name from SQLite quest_cache before matching,
                        // so non-"!Mission:" kill/drop-hunt quests match auto-attack identically to the UI.
                        for q in &mut snap.quests {
                            if q.target_name.is_empty() {
                                if let Some(p) = self.quest_cache.get(&q.quest_id) {
                                    if !p.target_name.is_empty() {
                                        q.target_name = p.target_name.clone();
                                    }
                                }
                            }
                        }
                        let territory = current_territory_name(&snap.location);
                        let attack_mob_idx = find_auto_attack_mob_idx(
                            &snap.targets,
                            &snap.quests,
                            self.selected_target,
                            &territory,
                            &self.auto_attack_overrides,
                        );
                        if let Some(idx) = attack_mob_idx {
                            busy_fighting = true;
                            if r.stop_moving() {
                                if let Some(dest) = active_dest {
                                    self.resume_move_dest = Some(dest);
                                }
                            }
                            let entity_id = snap.targets[idx].entity_id;
                            let timer_due = self.last_num0.elapsed()
                                >= Duration::from_millis(self.auto_num0_ms);
                            // Hard floor of 200 ms between attacks, even on target change.
                            let min_gap_ok =
                                self.last_num0.elapsed() >= Duration::from_millis(200);
                            if min_gap_ok
                                && should_trigger_auto_attack(
                                    moved,
                                    entity_id,
                                    self.last_auto_attack_entity_id,
                                    timer_due,
                                )
                            {
                                self.selected_target = idx;
                                if r.signal_target(idx) {
                                    self.num0_count += 1;
                                    self.last_num0 = Instant::now();
                                    self.last_auto_attack_entity_id = entity_id;
                                }
                            }
                        } else {
                            self.last_auto_attack_entity_id = 0;
                        }
                    }

                    if !busy_collecting && !busy_fighting {
                        if let Some(dest) = self.resume_move_dest {
                            if self.last_resume_attempt.elapsed() >= Duration::from_millis(800) {
                                self.last_resume_attempt = Instant::now();
                                self.resume_move_dest = None;
                                r.move_to_location(dest);
                            }
                        } else if self.auto_stairs && moved {
                            if let Some(dest) = auto_stair_destination(
                                &snap.location,
                                self.last_loc_id,
                                &snap.active_path,
                                false,
                            ) {
                                // Loop guard: stair cycles (A-B-A-B...) stop after 6 moves in 30 s.
                                self.stair_moves
                                    .retain(|t| t.elapsed() < Duration::from_secs(30));
                                if self.stair_moves.len() >= 6 {
                                    self.event = ev(
                                        EventKind::Travel,
                                        "Auto-Stairs paused: stair loop detected",
                                    );
                                } else if r.move_to_location(dest) {
                                    self.stair_moves.push(Instant::now());
                                    let dir_lbl = if dest == snap.location.exit_up {
                                        "Up"
                                    } else {
                                        "Down"
                                    };
                                    self.event = ev(
                                        EventKind::Travel,
                                        format!("Auto-Stairs: {dir_lbl} -> #{dest}"),
                                    );
                                }
                            }
                        }
                    }

                    // Numpad controls (via TargetPanel WM_LBUTTONDBLCLK memory signal, works unfocused):
                    // - Num 1..9: select & signal target #1..#9
                    // - Num 0: signal selected mob (or first mob in room)
                    if self.numpad_enabled {
                        for n in 1..=9usize {
                            let down = is_vk_down(0x60 + n as i32); // VK_NUMPAD1..VK_NUMPAD9
                            if down && !self.num_was_down[n] {
                                if snap.targets.get(n - 1).is_some() {
                                    self.selected_target = n - 1;
                                    r.signal_target(n - 1);
                                }
                            }
                            self.num_was_down[n] = down;
                        }
                        let num0_down = is_vk_down(0x60); // VK_NUMPAD0
                        if num0_down && !self.num_was_down[0] {
                            if let Some(idx) = preferred_mob_idx {
                                self.selected_target = idx;
                                r.signal_target(idx);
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
                        use std::hash::{Hash, Hasher};
                        let mut h = std::collections::hash_map::DefaultHasher::new();
                        snap.location.location_id.hash(&mut h);
                        for t in &snap.targets {
                            t.label.hash(&mut h);
                            t.level.hash(&mut h);
                        }
                        let sig = h.finish();
                        if sig != self.last_mobs_sig
                            || self.last_mobs_at.elapsed() >= Duration::from_secs(5)
                        {
                            self.last_mobs_sig = sig;
                            self.last_mobs_at = Instant::now();
                            self.world_db.record_mobs(&snap.location, &snap.targets);
                        }
                    }

                    // Read exact corpse-loot lines from DarkSwords' live chat log (TdsChatView).
                    // Ground pickups ("You pick up Mandrake Root."), crop gathering, and currency
                    // are ignored by parse_corpse_loot_line so plants are never attributed to mobs.
                    // The same lines feed the Stats page combat log (hits, Backstab, procs).
                    let chat_lines = r.poll_new_chat_lines();
                    for line in &chat_lines {
                        self.combat_log.push_line(line);
                    }
                    for loot in chat_lines
                        .iter()
                        .filter_map(|l| crate::reader::parse_corpse_loot_line(l))
                    {
                        self.pending_chat_loots.push(PendingChatLoot {
                            mob_name: loot.mob_name,
                            base_name: loot.base_name,
                            raw_name: loot.raw_name,
                            region: snap.location.region.clone(),
                            remaining_qty: loot.qty,
                            at: Instant::now(),
                        });
                    }

                    // Poll shop listings & backpack every 500ms so combat polling stays fast
                    if self.last_shop_poll.elapsed() >= Duration::from_millis(500) {
                        self.last_shop_poll = Instant::now();
                        if !self.world_db.codex_loaded() {
                            self.world_db.ingest_codex_drops(&r.read_known_drops());
                        }
                        if (!self.world_db.map_tiles_loaded() || self.region_id_map.is_empty())
                            && self.last_tiles_try.elapsed() >= Duration::from_secs(5)
                        {
                            self.last_tiles_try = Instant::now();
                            let tiles = r.read_map_tiles();
                            for t in &tiles {
                                if t.region_id > 0 && !t.region.is_empty() {
                                    self.region_id_map.entry(t.region_id).or_insert_with(|| {
                                        super::tabs::quests::RegionEntry {
                                            region: t.region.clone(),
                                            kingdom: t.kingdom.clone(),
                                            entry_loc_id: t.location_id,
                                        }
                                    });
                                }
                            }
                            if !self.world_db.map_tiles_loaded() {
                                self.world_db.ingest_map_tiles(&tiles);
                            }
                        }
                        if let Some(shop) = r
                            .read_shop()
                            .filter(|sh| {
                                !(self.current_shop.as_ref() == Some(sh)
                                    && self.last_shop_ingest.elapsed() < Duration::from_secs(45))
                            })
                        {
                            self.last_shop_ingest = Instant::now();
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
                            let mut cur_gear_counts: HashMap<i32, usize> = HashMap::new();
                            for g in &snap.gear {
                                *cur_gear_counts.entry(g.item_id).or_insert(0) += 1;
                            }

                            if let Some(ref old_counts) = self.prev_bag_counts {
                                if !self.pending_chat_loots.is_empty() {
                                    // Compute net gained bag items (excluding unequipped gear)
                                    let mut unresolved_gains: Vec<(i32, u32)> = Vec::new();
                                    let mut confirmed: Vec<(String, i32, String, String, u32)> =
                                        Vec::new();

                                    for item in &new_bag {
                                        let old_q = old_counts
                                            .get(&item.item_id)
                                            .copied()
                                            .unwrap_or(0);
                                        if item.count <= old_q {
                                            continue;
                                        }
                                        let prev_g = self
                                            .prev_gear_counts
                                            .get(&item.item_id)
                                            .copied()
                                            .unwrap_or(0);
                                        let cur_g = cur_gear_counts
                                            .get(&item.item_id)
                                            .copied()
                                            .unwrap_or(0);
                                        let unequipped = prev_g.saturating_sub(cur_g);
                                        let mut net_gained = (item.count - old_q)
                                            .saturating_sub(unequipped)
                                            as u32;
                                        if net_gained == 0 {
                                            continue;
                                        }

                                        let resolved_name = if item.name.starts_with("Item #") {
                                            self.world_db.resolve_item_name(item.item_id)
                                        } else {
                                            Some(item.name.clone())
                                        };

                                        let Some(item_name) = resolved_name else {
                                            unresolved_gains.push((item.item_id, net_gained));
                                            continue;
                                        };

                                        for loot in &mut self.pending_chat_loots {
                                            if net_gained == 0 {
                                                break;
                                            }
                                            if loot.remaining_qty == 0 {
                                                continue;
                                            }
                                            if loot_matches_bag_name(loot, &item_name) {
                                                let take = net_gained.min(loot.remaining_qty);
                                                loot.remaining_qty -= take;
                                                net_gained -= take;
                                                confirmed.push((
                                                    loot.mob_name.clone(),
                                                    item.item_id,
                                                    item_name.clone(),
                                                    loot.region.clone(),
                                                    take,
                                                ));
                                            }
                                        }
                                    }

                                    // Unambiguous 1-to-1 fallback when a freshly dropped scaled item's
                                    // TItemList name hasn't loaded yet ("Item #..."), since the chat
                                    // log already gave us the exact item name and mob name.
                                    if unresolved_gains.len() == 1 {
                                        let active_indices: Vec<usize> = self
                                            .pending_chat_loots
                                            .iter()
                                            .enumerate()
                                            .filter(|(_, l)| l.remaining_qty > 0)
                                            .map(|(i, _)| i)
                                            .collect();
                                        if active_indices.len() == 1 {
                                            let (item_id, gained) = unresolved_gains[0];
                                            let loot =
                                                &mut self.pending_chat_loots[active_indices[0]];
                                            let take = gained.min(loot.remaining_qty);
                                            loot.remaining_qty -= take;
                                            confirmed.push((
                                                loot.mob_name.clone(),
                                                item_id,
                                                loot.base_name.clone(),
                                                loot.region.clone(),
                                                take,
                                            ));
                                        }
                                    }

                                    self.pending_chat_loots.retain(|l| l.remaining_qty > 0);
                                    for (mob_name, item_id, item_name, region, qty) in confirmed {
                                        self.record_confirmed_drop(
                                            &mob_name, item_id, &item_name, &region, qty,
                                        );
                                    }
                                }
                            }
                            self.prev_bag_counts = Some(new_counts);
                            self.prev_gear_counts = cur_gear_counts;
                            self.bag_items = new_bag;
                            self.inventory_items = new_inv;
                            self.inventory_gen = self.inventory_gen.wrapping_add(1);
                        }
                        self.flush_expired_chat_loots();
                    }

                    // Persist any newly loaded 15-level guild descriptions into SQLite
                    // (guild_tree only changes when the slow read refreshes)
                    let slow_changed = snap.slow_gen != self.last_slow_gen;
                    self.last_slow_gen = snap.slow_gen;
                    for g in snap.guild_tree.iter().filter(|_| slow_changed) {
                        if !g.level_descs.is_empty() {
                            let needs_save = self
                                .guild_catalog
                                .get(&g.id)
                                .is_none_or(|c| c.level_descs != g.level_descs);
                            if needs_save {
                                let cached = CachedGuild {
                                    id: g.id,
                                    name: g.name.clone(),
                                    parent_id: g.parent_id,
                                    sort_order: g.sort_order,
                                    kind: g.kind.as_u8(),
                                    level_descs: g.level_descs.clone(),
                                };
                                self.db.upsert_guild_levels(&cached);
                                self.guild_catalog.insert(g.id, cached);
                            }
                        }
                    }

                    // Paced background "Sync All" for uncached Regular Guild descriptions
                    if self.stats_ui.guilds_ui.sync_active {
                        let ready = self
                            .stats_ui
                            .guilds_ui
                            .sync_last_sent
                            .is_none_or(|t| t.elapsed() >= Duration::from_millis(350));
                        if ready {
                            let next_uncached = snap.guild_tree.iter().find(|g| {
                                g.kind == GuildKind::Regular
                                    && g.htreeitem != 0
                                    && g.level_descs.is_empty()
                                    && self
                                        .guild_catalog
                                        .get(&g.id)
                                        .is_none_or(|c| c.level_descs.is_empty())
                            });
                            if let Some(g) = next_uncached {
                                if let Some(reader) = &self.reader {
                                    reader.select_guild_tree_item(g.htreeitem);
                                }
                                self.stats_ui.guilds_ui.sync_last_sent = Some(Instant::now());
                            } else {
                                self.stats_ui.guilds_ui.sync_active = false;
                                self.notify(
                                    EventKind::Success,
                                    "All guild descriptions synced and cached locally",
                                );
                            }
                        }
                    }

                    // Sync live quests into SQLite cache & notify on newly completed quests
                    if !snap.quests.is_empty() {
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        let mut dirty = Vec::new();
                        let mut newly_ready: Vec<String> = Vec::new();
                        for q in &mut snap.quests {
                            let prev = self.quest_cache.get(&q.quest_id);
                            if let Some(p) = prev {
                                if p.status == QuestStatus::InProgress.to_raw()
                                    && q.status == QuestStatus::ReadyToTurnIn
                                {
                                    newly_ready.push(q.name.clone());
                                }
                                // Hydrate missing details from SQLite cache when game hasn't loaded them yet
                                if q.description.is_empty() && !p.description.is_empty() {
                                    q.description = p.description.clone();
                                }
                                if q.target_name.is_empty() && !p.target_name.is_empty() {
                                    q.target_name = p.target_name.clone();
                                }
                                if q.reward.is_empty() && !p.reward.is_empty() {
                                    q.reward = p.reward.clone();
                                }
                                if q.target_loc_or_region == 0 && p.target_loc_or_region != 0 {
                                    q.target_loc_or_region = p.target_loc_or_region;
                                }
                            }
                            let changed = match prev {
                                None => true,
                                Some(p) => {
                                    p.name != q.name
                                        || p.quest_type != q.quest_type.to_raw()
                                        || p.status != q.status.to_raw()
                                        || p.current_count != q.current_count
                                        || p.required_count != q.required_count
                                        || p.tracked != q.tracked
                                        || p.target_loc_or_region != q.target_loc_or_region
                                        || p.description != q.description
                                        || p.target_name != q.target_name
                                        || p.reward != q.reward
                                        || p.display_text != q.display_text
                                }
                            };
                            if changed {
                                let (user_pinned, user_notes) = prev
                                    .map(|p| (p.user_pinned, p.user_notes.clone()))
                                    .unwrap_or_default();
                                let candidate = CachedQuest {
                                    quest_id: q.quest_id,
                                    name: q.name.clone(),
                                    quest_type: q.quest_type.to_raw(),
                                    status: q.status.to_raw(),
                                    current_count: q.current_count,
                                    required_count: q.required_count,
                                    tracked: q.tracked,
                                    target_loc_or_region: q.target_loc_or_region,
                                    description: q.description.clone(),
                                    target_name: q.target_name.clone(),
                                    reward: q.reward.clone(),
                                    display_text: q.display_text.clone(),
                                    user_pinned,
                                    user_notes,
                                    last_seen: now_secs,
                                };
                                self.quest_cache.insert(q.quest_id, candidate.clone());
                                dirty.push(candidate);
                            }
                        }
                        if !dirty.is_empty() {
                            self.db.upsert_quests(&dirty);
                        }
                        if let Some(name) = newly_ready.first() {
                            self.notify(
                                EventKind::Success,
                                format!("Quest ready to turn in: {name}"),
                            );
                        }
                    }

                    self.snap_seq = self.snap_seq.wrapping_add(1);
                    snap.seq = self.snap_seq;
                    self.snapshot = Some(snap);
                }
                None => {
                    // Keep the reader (and its caches) while the process lives, e.g. at
                    // character select; only re-attach after the process is gone.
                    self.snapshot = None;
                    if r.is_alive() {
                        self.status = "Waiting for character...".into();
                    } else {
                        self.reader = None;
                        self.status = "Lost connection — reconnecting...".into();
                    }
                }
            }
        }
    }

    pub(crate) fn start_web_search(&mut self, query: String) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        if self.web_loading {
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
                        for r in &list {
                            if !r.shop_name.is_empty() && !r.branches.is_empty() {
                                self.price_db.replace_shop_branches(&r.shop_name, &r.branches);
                            }
                        }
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

    /// Collect all known branches for `shop_name` (from persisted catalog + live visits +
    /// fallback/extra branches) and rank them by reachability and distance from the player.
    pub(crate) fn ranked_shop_branches(
        &self,
        shop_name: &str,
        fallback_loc_id: i32,
        fallback_town: &str,
        extra_branches: &[(String, i32)],
    ) -> Vec<RankedShopBranch> {
        let resolved_fallback = self.resolve_location_id(fallback_loc_id, fallback_town);
        let raw = collect_branch_candidates(
            self.price_db.branches_for_shop(shop_name),
            extra_branches,
            resolved_fallback,
            fallback_town,
        );

        let player_loc = self.snapshot.as_ref().map(|s| &s.location);
        rank_branches(&raw, &self.world_db.locations, player_loc)
    }

    pub(crate) fn navigate_to_location(&mut self, ctx: &egui::Context, loc_id: i32, label: &str) {
        if loc_id <= 0 {
            return;
        }
        self.resume_move_dest = None;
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
                let buyers: Option<Vec<WebListing>> = web_market::search_goods(&name)
                    .ok()
                    .map(|list| {
                        let exact: Vec<_> = list
                            .iter()
                            .filter(|r| r.item_name.eq_ignore_ascii_case(&name))
                            .cloned()
                            .collect();
                        let src = if exact.is_empty() { list } else { exact };
                        src.into_iter().filter(|r| r.buy_price > 0).collect()
                    });
                if tx.send((iid, name, buyers)).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        });
    }

    pub(crate) fn poll_bag_market_sync(&mut self) {
        let mut finished = false;
        let mut got_any = false;
        let mut updated = 0usize;
        if let Some(ref rx) = self.bag_sync_rx {
            loop {
                match rx.try_recv() {
                    Ok((iid, name, buyers)) => {
                        self.bag_sync_done += 1;
                        got_any = true;
                        // A failed request must not wipe stored buy orders.
                        let Some(buyers) = buyers else { continue };
                        self.price_db.clear_buys_for_item_deferred(iid);
                        for w in buyers {
                            if !w.shop_name.is_empty() && !w.branches.is_empty() {
                                self.price_db.replace_shop_branches(&w.shop_name, &w.branches);
                            }
                            let loc_id = Self::parse_loc_id(&w.loc_code);
                            if w.buy_price > 0 {
                                self.price_db.ingest_web_listing_deferred(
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
        if got_any {
            self.price_db.refresh_index();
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

    pub(crate) fn register_live_ground_images(&mut self, ctx: &egui::Context) {
        let (Some(ref reader), Some(ref snap)) = (&self.reader, &self.snapshot) else {
            return;
        };
        if self.ground_textures.len() > 128 {
            let active: std::collections::HashSet<&str> = snap
                .ground_items
                .iter()
                .map(|g| g.image_key.as_str())
                .collect();
            self.ground_textures
                .retain(|k, _| active.contains(k.as_str()));
        }
        if self.ground_decode_failed.len() > 256 {
            self.ground_decode_failed.clear();
        }
        for g in &snap.ground_items {
            let current_ver = self
                .ground_textures
                .get(&g.image_key)
                .map(|(v, _)| *v)
                .unwrap_or(0)
                .max(self.ground_decode_failed.get(&g.image_key).copied().unwrap_or(0));
            reader.with_cached_ground_image(&g.image_key, |ver, bytes| {
                if ver > current_ver {
                    if let Ok(img) = image::load_from_memory(bytes) {
                        let rgba = img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let color_img =
                            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        let tex = ctx.load_texture(
                            format!("ground_item_{}", g.image_key),
                            color_img,
                            egui::TextureOptions::LINEAR,
                        );
                        self.ground_textures.insert(g.image_key.clone(), (ver, tex));
                    } else {
                        self.ground_decode_failed.insert(g.image_key.clone(), ver);
                    }
                }
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BranchTier {
    VisitedSameWorld = 0,
    SameWorld = 1,
    VisitedOther = 2,
    OtherWorld = 3,
    Unknown = 4,
}

#[derive(Clone, Debug)]
pub(crate) struct RankedShopBranch {
    pub loc_id: i32,
    pub town: String,
    pub tier: BranchTier,
    pub dist: Option<i32>,
    pub visits: u32,
}

impl RankedShopBranch {
    pub(crate) fn is_reachable_hint(&self) -> bool {
        matches!(self.tier, BranchTier::VisitedSameWorld | BranchTier::SameWorld)
    }
}

/// Merge known web branches with the listing's own location. The listing's `fallback` ID
/// (often the player's tile from an in-game scan) is used only when no web branch is known,
/// because a known shop at an unlisted ID means the ID is stale.
pub(crate) fn collect_branch_candidates(
    known: &[(String, i32)],
    extra: &[(String, i32)],
    fallback_id: i32,
    fallback_town: &str,
) -> Vec<(String, i32)> {
    let mut raw: Vec<(String, i32)> = Vec::new();
    let mut push_unique = |raw: &mut Vec<(String, i32)>, town: &str, lid: i32| {
        if lid <= 0 {
            return;
        }
        if let Some(existing) = raw.iter_mut().find(|(_, id)| *id == lid) {
            if existing.0.is_empty() && !town.is_empty() {
                existing.0 = town.to_string();
            }
        } else {
            raw.push((town.to_string(), lid));
        }
    };
    for (t, lid) in known.iter().chain(extra) {
        push_unique(&mut raw, t, *lid);
    }
    if fallback_id > 0 && (raw.is_empty() || raw.iter().any(|(_, id)| *id == fallback_id)) {
        push_unique(&mut raw, fallback_town, fallback_id);
    }
    raw
}

pub(crate) fn rank_branches(
    raw: &[(String, i32)],
    locations: &HashMap<i32, TrackedLocation>,
    player_loc: Option<&LocationInfo>,
) -> Vec<RankedShopBranch> {
    let cur_world = player_loc
        .map(|l| l.world.as_str())
        .filter(|w| !w.is_empty());
    let cur_xy = player_loc
        .filter(|l| l.location_id > 0)
        .map(|l| (l.x, l.y));

    let mut ranked: Vec<RankedShopBranch> = raw
        .iter()
        .filter(|(_, lid)| *lid > 0)
        .map(|(town, lid)| {
            if let Some(loc) = locations.get(lid) {
                let same_world = match (cur_world, loc.world.is_empty()) {
                    (Some(cw), false) => loc.world.eq_ignore_ascii_case(cw),
                    (None, false) => true,
                    _ => false,
                };
                let tier = match (loc.visits > 0, same_world) {
                    (true, true) => BranchTier::VisitedSameWorld,
                    (false, true) => BranchTier::SameWorld,
                    (true, false) => BranchTier::VisitedOther,
                    (false, false) => BranchTier::OtherWorld,
                };
                let dist = if same_world {
                    cur_xy.map(|(cx, cy)| (loc.x - cx).abs() + (loc.y - cy).abs())
                } else {
                    None
                };
                let display_town = if !town.is_empty() {
                    town.clone()
                } else if !loc.region.is_empty() {
                    loc.region.clone()
                } else {
                    loc.location_name.clone()
                };
                RankedShopBranch {
                    loc_id: *lid,
                    town: display_town,
                    tier,
                    dist,
                    visits: loc.visits,
                }
            } else {
                RankedShopBranch {
                    loc_id: *lid,
                    town: town.clone(),
                    tier: BranchTier::Unknown,
                    dist: None,
                    visits: 0,
                }
            }
        })
        .collect();

    ranked.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| a.dist.unwrap_or(i32::MAX).cmp(&b.dist.unwrap_or(i32::MAX)))
            .then_with(|| b.visits.cmp(&a.visits))
            .then_with(|| a.loc_id.cmp(&b.loc_id))
    });
    ranked
}

#[cfg(test)]
mod branch_tests {
    use super::*;

    fn mk_loc(id: i32, x: i32, y: i32, world: &str, visits: u32) -> TrackedLocation {
        TrackedLocation {
            location_id: id,
            location_name: format!("Tile {id}"),
            x,
            y,
            z: 0,
            region: format!("Reg {id}"),
            kingdom: String::new(),
            world: world.into(),
            visits,
            last_seen: 0,
            marker: 0,
            ..Default::default()
        }
    }

    #[test]
    fn stale_fallback_ignored_when_web_branches_known() {
        let known = vec![("New Arkijah Town".to_string(), 21950)];
        let raw = collect_branch_candidates(&known, &[], 19486, "Square of Dawn (City in Clouds)");
        assert_eq!(raw, known);
        let raw = collect_branch_candidates(&[], &[], 19486, "Sun Disk");
        assert_eq!(raw, vec![("Sun Disk".to_string(), 19486)]);
        let raw = collect_branch_candidates(&[(String::new(), 21950)], &[], 21950, "Ark");
        assert_eq!(raw, vec![("Ark".to_string(), 21950)]);
    }

    #[test]
    fn ranks_visited_nearest_same_world_first() {
        let mut locs = HashMap::new();
        locs.insert(19592, mk_loc(19592, -79, 97, "", 0)); // OtherWorld
        locs.insert(5151, mk_loc(5151, 47, 18, "Tharassos", 0)); // SameWorld, dist=39
        locs.insert(23420, mk_loc(23420, 16, 48, "Tharassos", 27)); // VisitedSameWorld, dist=38
        locs.insert(21951, mk_loc(21951, 8, 12, "Tharassos", 5)); // VisitedSameWorld, dist=2

        let player = LocationInfo {
            location_id: 21950,
            x: 10,
            y: 12,
            world: "Tharassos".into(),
            ..Default::default()
        };

        let raw = vec![
            ("City in Clouds".into(), 19592),
            ("Unknown Place".into(), 99999),
            ("South Savanna".into(), 5151),
            ("Antica Town".into(), 23420),
            ("New Arkijah Town".into(), 21951),
        ];

        let ranked = rank_branches(&raw, &locs, Some(&player));
        let ids: Vec<i32> = ranked.iter().map(|b| b.loc_id).collect();
        assert_eq!(ids, vec![21951, 23420, 5151, 19592, 99999]);
        assert_eq!(ranked[0].tier, BranchTier::VisitedSameWorld);
        assert_eq!(ranked[0].dist, Some(2));
        assert_eq!(ranked[3].tier, BranchTier::OtherWorld);
        assert_eq!(ranked[4].tier, BranchTier::Unknown);
    }

    #[test]
    fn auto_attack_defaults_to_tracked_quest_mobs() {
        use crate::reader::QuestType;

        let targets = vec![
            TargetInfo { index: 1, entity_id: -1, is_mob: true, level: 325, label: "Robber Archer [325]".into() },
            TargetInfo { index: 2, entity_id: -2, is_mob: true, level: 320, label: "Robber [320]".into() },
            TargetInfo { index: 3, entity_id: -3, is_mob: true, level: 365, label: "Heras Crab".into() },
        ];
        let quests = vec![
            // Tracked & InProgress: should match "Robber [320]" (index 1), NOT "Robber Archer [325]"
            QuestInfo {
                quest_id: 1,
                name: "!Mission: Robber".into(),
                quest_type: QuestType::Kill,
                status: QuestStatus::InProgress,
                tracked: true,
                ..Default::default()
            },
            // ReadyToTurnIn: should NOT be attacked anymore
            QuestInfo {
                quest_id: 2,
                name: "!Mission: Heras Crab".into(),
                quest_type: QuestType::Kill,
                status: QuestStatus::ReadyToTurnIn,
                tracked: true,
                ..Default::default()
            },
            // Untracked: should NOT be attacked
            QuestInfo {
                quest_id: 3,
                name: "!Mission: Robber Archer".into(),
                quest_type: QuestType::Kill,
                status: QuestStatus::InProgress,
                tracked: false,
                ..Default::default()
            },
        ];
        let overrides = HashMap::new();

        assert_eq!(
            find_auto_attack_mob_idx(&targets, &quests, 0, "Dark Forest", &overrides),
            Some(1)
        );
        // When no tracked mission mob is in the room, returns None
        let other_targets = vec![targets[0].clone(), targets[2].clone()];
        assert_eq!(
            find_auto_attack_mob_idx(&other_targets, &quests, 0, "Dark Forest", &overrides),
            None
        );
        // Trailing modifier suffix like "(Magic Adept)" must still match
        assert_eq!(
            normalize_target_mob_name("Temptress (Magic Adept)"),
            "Temptress"
        );
        assert_eq!(
            normalize_target_mob_name("Temptress (Magic Adept) [280]"),
            "Temptress"
        );
    }

    #[test]
    fn auto_attack_respects_manual_check_and_uncheck_overrides() {
        use crate::reader::QuestType;

        let targets = vec![
            TargetInfo { index: 1, entity_id: -1, is_mob: true, level: 325, label: "Robber Archer [325]".into() },
            TargetInfo { index: 2, entity_id: -2, is_mob: true, level: 320, label: "Robber [320]".into() },
        ];
        let quests = vec![QuestInfo {
            quest_id: 1,
            name: "!Mission: Robber".into(),
            quest_type: QuestType::Kill,
            status: QuestStatus::InProgress,
            tracked: true,
            ..Default::default()
        }];

        // Manually uncheck the quest mob ("robber") and manually check "robber archer" in Dark Forest.
        let mut overrides: HashMap<String, HashMap<String, bool>> = HashMap::new();
        let entry = overrides.entry("dark forest".into()).or_default();
        entry.insert("robber".into(), false);
        entry.insert("robber archer".into(), true);

        // In Dark Forest: targets Robber Archer (index 0) and skips Robber.
        assert_eq!(
            find_auto_attack_mob_idx(&targets, &quests, 1, "Dark Forest", &overrides),
            Some(0)
        );
        // In another territory: overrides do not apply, so default quest mob Robber (index 1) is targeted.
        assert_eq!(
            find_auto_attack_mob_idx(&targets, &quests, 0, "Antica", &overrides),
            Some(1)
        );
    }

    #[test]
    fn auto_attack_triggers_immediately_for_new_mob_after_room_load() {
        // Tick 1: moved=true, TargetPanel still empty -> last_entity_id reset to 0.
        // Tick 2: moved=false, TargetPanel populated with entity -42, timer_due=false -> must fire immediately.
        assert!(should_trigger_auto_attack(false, -42, 0, false));
        // Tick 3: same mob -42 still present, timer_due=false -> throttled.
        assert!(!should_trigger_auto_attack(false, -42, -42, false));
        // Tick 4: same mob -42, timer_due=true -> fires again.
        assert!(should_trigger_auto_attack(false, -42, -42, true));
        // Tick 5: different tracked mob -43 appears, timer_due=false -> fires immediately.
        assert!(should_trigger_auto_attack(false, -43, -42, false));
    }

    #[test]
    fn auto_stair_destination_guards() {
        let up_room = LocationInfo {
            location_id: 100,
            exit_up: 200,
            ..Default::default()
        };
        let down_room = LocationInfo {
            location_id: 200,
            exit_down: 100,
            ..Default::default()
        };
        let dual_room = LocationInfo {
            location_id: 150,
            exit_up: 200,
            exit_down: 100,
            ..Default::default()
        };

        // Entering up_room from horizontal neighbor 99 -> goes Up to 200
        assert_eq!(auto_stair_destination(&up_room, 99, &[], false), Some(200));
        // Arriving at down_room (200) from up_room (100) -> blocked by anti-recursion guard
        assert_eq!(auto_stair_destination(&down_room, 100, &[], false), None);
        // Entering down_room (200) from another neighbor (201) -> goes Down to 100
        assert_eq!(auto_stair_destination(&down_room, 201, &[], false), Some(100));
        // Dual-stair room -> never guesses
        assert_eq!(auto_stair_destination(&dual_room, 99, &[], false), None);
        // Active path or busy fighting/collecting -> blocked
        assert_eq!(auto_stair_destination(&up_room, 99, &[100, 200], false), None);
        assert_eq!(auto_stair_destination(&up_room, 99, &[], true), None);
        // Initial connect (prev_loc_id == 0) -> blocked
        assert_eq!(auto_stair_destination(&up_room, 0, &[], false), None);
    }
}
