//! Generation-cached unified World Codex index merging:
//! - Live `WorldDb` (visited tiles with `(x, y)`, mob sightings, live & codex drops)
//! - Official `BestiaryDb` (`avatar_id`, official level, temperament, official drops/stats/NPC prices)
//! - `PriceDb` (live market sell/buy prices)
//!
//! Only rebuilds when `(world_db.generation, bestiary_db.generation, price_db.total_listings())` changes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::bestiary::{mob_variant_key, normalize_mob_key, BestiaryDb, MobTemperament};
use crate::prices::PriceDb;
use crate::world_db::{MobSighting, TrackedLocation, WorldDb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropSource {
    Live,
    Official,
    Codex,
}

impl DropSource {
    pub fn label(self) -> &'static str {
        match self {
            DropSource::Live => "Live",
            DropSource::Official => "Official",
            DropSource::Codex => "Codex",
        }
    }
}

#[derive(Clone, Debug)]
pub struct UnifiedDrop {
    pub mob_name: String,
    pub mob_key: String,
    pub mob_avatar_id: i32,
    pub mob_level: i32,
    pub item_id: i32,
    pub item_name: String,
    pub is_artifact: bool,
    pub is_enchanted: bool,
    pub region: String,
    pub craft_use: String,
    pub stats_summary: String,
    pub count: u32,
    pub source: DropSource,
    pub npc_price: u64,
    pub market_sell: Option<u64>,
    pub market_buy: Option<u64>,
    pub best_tile_id: i32,
    pub best_tile_name: String,
}

impl UnifiedDrop {
    pub fn display_price(&self) -> Option<(u64, bool)> {
        if let Some(p) = self.market_sell.filter(|&v| v > 0) {
            Some((p, true))
        } else if let Some(p) = self.market_buy.filter(|&v| v > 0) {
            Some((p, true))
        } else if self.npc_price > 0 {
            Some((self.npc_price, false))
        } else {
            None
        }
    }

    pub fn sort_price(&self) -> u64 {
        self.display_price().map(|(p, _)| p).unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
pub struct UnifiedMob {
    pub key: String,
    pub name: String,
    pub avatar_id: i32,
    pub has_official: bool,
    pub min_lvl: i32,
    pub max_lvl: i32,
    pub temperament: MobTemperament,
    pub total_seen: u32,
    pub regions: Vec<String>,
    pub sights: Vec<MobSighting>,
    pub drops: Vec<UnifiedDrop>,
}

impl UnifiedMob {
    pub fn primary_region(&self) -> &str {
        self.regions.first().map(|s| s.as_str()).unwrap_or("")
    }

    pub fn encountered(&self) -> bool {
        self.total_seen > 0 || self.drops.iter().any(|d| d.count > 0)
    }
}

#[derive(Clone, Debug)]
pub struct TerritoryMobEntry {
    pub mob_key: String,
    pub mob_name: String,
    pub avatar_id: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub temperament: MobTemperament,
    pub total_seen: u32,
    pub tiles: Vec<(i32, String, u32)>,
    pub drop_item_ids: Vec<(i32, String, bool, bool)>,
}

#[derive(Clone, Debug)]
pub struct ExitTarget {
    pub location_name: String,
    pub region: String,
    pub z: i32,
}

#[derive(Clone, Debug)]
pub struct UnifiedTerritory {
    pub name: String,
    pub kingdom: String,
    pub tiles: Vec<TrackedLocation>,
    pub levels: Vec<i32>,
    pub total_visits: u32,
    pub min_level: i32,
    pub max_level: i32,
    pub mobs: Vec<TerritoryMobEntry>,
    pub tile_mobs: HashMap<i32, Vec<String>>,
    pub tile_shops: HashMap<i32, Vec<String>>,
    pub exit_targets: HashMap<i32, ExitTarget>,
    pub notable_drops: Vec<UnifiedDrop>,
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
}

impl UnifiedTerritory {
    /// Best default floor/level to display: the player's current floor if they are inside
    /// this territory, otherwise ground floor (`0`) if present, otherwise the lowest floor.
    pub fn default_level(&self, current_loc_id: i32) -> i32 {
        if current_loc_id > 0 {
            if let Some(t) = self.tiles.iter().find(|t| t.location_id == current_loc_id) {
                return t.z;
            }
        }
        if self.levels.contains(&0) {
            0
        } else {
            self.levels.first().copied().unwrap_or(0)
        }
    }

    /// Return the floor (`z`) of the player's current tile if it belongs to this territory.
    pub fn player_level(&self, current_loc_id: i32) -> Option<i32> {
        if current_loc_id <= 0 {
            return None;
        }
        self.tiles
            .iter()
            .find(|t| t.location_id == current_loc_id)
            .map(|t| t.z)
    }
}

pub struct WorldIndexCache {
    sig: (u64, u64, usize),
    pub mobs: Vec<UnifiedMob>,
    pub mob_by_key: HashMap<String, usize>,
    pub territories: Vec<std::rc::Rc<UnifiedTerritory>>,
    pub territory_by_name: HashMap<String, usize>,
    pub drops: Vec<UnifiedDrop>,
    pub drops_by_item: HashMap<i32, Vec<usize>>,
    pub encountered_mob_count: usize,
    pub live_drop_count: usize,
}

fn detect_item_rarity(name: &str) -> (bool, bool) {
    let is_artifact = name.contains("[*]");
    let is_enchanted = is_artifact || name.contains(" of ") && name.contains('+');
    (is_artifact, is_enchanted)
}

impl WorldIndexCache {
    pub fn new() -> Self {
        Self {
            sig: (u64::MAX, u64::MAX, usize::MAX),
            mobs: Vec::new(),
            mob_by_key: HashMap::new(),
            territories: Vec::new(),
            territory_by_name: HashMap::new(),
            drops: Vec::new(),
            drops_by_item: HashMap::new(),
            encountered_mob_count: 0,
            live_drop_count: 0,
        }
    }

    pub fn ensure_fresh(&mut self, world: &WorldDb, bestiary: &BestiaryDb, prices: &PriceDb) {
        let sig = (world.generation, bestiary.generation, prices.revision() as usize);
        if self.sig == sig {
            return;
        }
        self.sig = sig;
        self.rebuild(world, bestiary, prices);
    }

    fn rebuild(&mut self, world: &WorldDb, bestiary: &BestiaryDb, prices: &PriceDb) {
        self.mobs.clear();
        self.mob_by_key.clear();
        self.territories.clear();
        self.territory_by_name.clear();
        self.drops.clear();
        self.drops_by_item.clear();
        self.encountered_mob_count = 0;
        self.live_drop_count = 0;

        // 1. Seed distinct mob variants from BestiaryDb (handles same-name mobs in different zones/levels)
        let mut variant_order: Vec<String> = Vec::new();
        let mut variants_by_name: HashMap<String, Vec<String>> = HashMap::new();
        let mut display_names: HashMap<String, String> = HashMap::new();

        for (vkey, m) in &bestiary.mobs {
            variant_order.push(vkey.clone());
            variants_by_name
                .entry(normalize_mob_key(&m.name))
                .or_default()
                .push(vkey.clone());
            display_names.insert(vkey.clone(), m.name.clone());
        }

        // Helper: find the best matching official variant for a live sighting/drop by (name, region, level),
        // or create a distinct local variant key if no official entry matches.
        let mut sights_by_vkey: HashMap<String, Vec<MobSighting>> = HashMap::new();
        let mut world_drops_by_vkey: HashMap<String, Vec<&crate::world_db::DropRecord>> =
            HashMap::new();

        let match_or_create_vkey = |raw_name: &str,
                                    region: &str,
                                    level: i32,
                                    variant_order: &mut Vec<String>,
                                    variants_by_name: &mut HashMap<String, Vec<String>>,
                                    display_names: &mut HashMap<String, String>|
         -> String {
            let nk = normalize_mob_key(raw_name);
            if let Some(cands) = variants_by_name.get(&nk) {
                // 1. Exact region match
                if !region.is_empty() {
                    if let Some(vk) = cands.iter().find(|vk| {
                        bestiary
                            .mobs
                            .get(*vk)
                            .map(|bm| bm.regions.iter().any(|r| r.eq_ignore_ascii_case(region)))
                            .unwrap_or(false)
                    }) {
                        return vk.clone();
                    }
                }
                // 2. Exact or closest level match if level > 0
                if level > 0 {
                    if let Some(vk) = cands
                        .iter()
                        .filter_map(|vk| {
                            bestiary
                                .mobs
                                .get(vk)
                                .filter(|bm| bm.level > 0)
                                .map(|bm| (vk, (bm.level - level).abs()))
                        })
                        .min_by_key(|(_, diff)| *diff)
                        .filter(|(_, diff)| *diff <= 15)
                        .map(|(vk, _)| vk)
                    {
                        return vk.clone();
                    }
                }
                // 3. Single known variant for this name -> reuse it
                if cands.len() == 1 {
                    return cands[0].clone();
                }
            }

            // Otherwise create a standalone local variant keyed by (name, 0, region)
            let local_vk = mob_variant_key(raw_name, 0, region);
            if !display_names.contains_key(&local_vk) {
                variant_order.push(local_vk.clone());
                variants_by_name
                    .entry(nk)
                    .or_default()
                    .push(local_vk.clone());
                display_names.insert(local_vk.clone(), raw_name.to_string());
            }
            local_vk
        };

        for s in world.mobs.values() {
            if normalize_mob_key(&s.mob_name).is_empty() {
                continue;
            }
            let vk = match_or_create_vkey(
                &s.mob_name,
                &s.region,
                s.min_level,
                &mut variant_order,
                &mut variants_by_name,
                &mut display_names,
            );
            sights_by_vkey.entry(vk).or_default().push(s.clone());
        }

        for d in world.drops.values() {
            if normalize_mob_key(&d.mob_name).is_empty() {
                continue;
            }
            let vk = match_or_create_vkey(
                &d.mob_name,
                &d.region,
                0,
                &mut variant_order,
                &mut variants_by_name,
                &mut display_names,
            );
            world_drops_by_vkey.entry(vk).or_default().push(d);
        }

        // 2. Build UnifiedMob list
        for key in variant_order {
            let Some(display_name) = display_names.get(&key).cloned() else {
                continue;
            };
            let official = bestiary.mobs.get(&key);
            let mut sights = sights_by_vkey.remove(&key).unwrap_or_default();
            sights.sort_by(|a, b| {
                b.seen_count
                    .cmp(&a.seen_count)
                    .then_with(|| a.location_id.cmp(&b.location_id))
            });

            let mut min_lvl = sights
                .iter()
                .filter(|s| s.min_level > 0)
                .map(|s| s.min_level)
                .min()
                .unwrap_or(0);
            let mut max_lvl = sights
                .iter()
                .filter(|s| s.max_level > 0)
                .map(|s| s.max_level)
                .max()
                .unwrap_or(0);

            if let Some(off) = official {
                if off.level > 0 {
                    if min_lvl == 0 || off.level < min_lvl {
                        min_lvl = off.level;
                    }
                    if off.level > max_lvl {
                        max_lvl = off.level;
                    }
                }
            }

            let total_seen: u32 = sights.iter().map(|s| s.seen_count).sum();
            let avatar_id = official.map(|o| o.avatar_id).unwrap_or(0);
            let temperament = official
                .map(|o| o.temperament)
                .unwrap_or(MobTemperament::Passive);

            let mut regions: Vec<String> = Vec::new();
            let mut push_region = |r: &str| {
                let t = r.trim();
                if !t.is_empty() && !regions.iter().any(|e| e.eq_ignore_ascii_case(t)) {
                    regions.push(t.to_string());
                }
            };
            for s in &sights {
                push_region(&s.region);
            }
            if let Some(off) = official {
                for r in &off.regions {
                    push_region(r);
                }
            }
            let best_tile_id = sights.first().map(|s| s.location_id).unwrap_or(0);
            let best_tile_name = sights
                .first()
                .map(|s| s.location_name.clone())
                .unwrap_or_default();

            if let Some(wdrops) = world_drops_by_vkey.get(&key) {
                for d in wdrops {
                    push_region(&d.region);
                }
            }
            drop(push_region);
            let default_region = regions.first().cloned().unwrap_or_default();

            // Merge drops: WorldDb (Live / Codex) + Official Bestiary drops
            let mut drop_map: HashMap<i32, UnifiedDrop> = HashMap::new();
            if let Some(wdrops) = world_drops_by_vkey.get(&key) {
                for d in wdrops {
                    let (is_artifact, is_enchanted) = detect_item_rarity(&d.item_name);
                    let ps = prices.summary_for_item(d.item_id);
                    let market_sell = ps.as_ref().map(|p| p.min_price);
                    let market_buy = prices
                        .buy_summary_for_item(d.item_id)
                        .map(|b| b.max_price);
                    let source = if d.count > 0 {
                        DropSource::Live
                    } else {
                        DropSource::Codex
                    };
                    drop_map.insert(
                        d.item_id,
                        UnifiedDrop {
                            mob_name: display_name.clone(),
                            mob_key: key.clone(),
                            mob_avatar_id: avatar_id,
                            mob_level: min_lvl,
                            item_id: d.item_id,
                            item_name: d.item_name.clone(),
                            is_artifact,
                            is_enchanted,
                            region: if !d.region.is_empty() {
                                d.region.clone()
                            } else {
                                default_region.clone()
                            },
                            craft_use: d.craft_use.clone(),
                            stats_summary: String::new(),
                            count: d.count,
                            source,
                            npc_price: 0,
                            market_sell,
                            market_buy,
                            best_tile_id,
                            best_tile_name: best_tile_name.clone(),
                        },
                    );
                }
            }

            if let Some(off) = official {
                for od in &off.drops {
                    if let Some(existing) = drop_map.get_mut(&od.item_id) {
                        if existing.stats_summary.is_empty() {
                            existing.stats_summary = od.stats_summary.clone();
                        }
                        if existing.npc_price == 0 {
                            existing.npc_price = od.npc_price;
                        }
                    } else {
                        let (is_artifact, is_enchanted) = detect_item_rarity(&od.item_name);
                        let ps = prices.summary_for_item(od.item_id);
                        let market_sell = ps.as_ref().map(|p| p.min_price);
                        let market_buy = prices
                            .buy_summary_for_item(od.item_id)
                            .map(|b| b.max_price);
                        drop_map.insert(
                            od.item_id,
                            UnifiedDrop {
                                mob_name: display_name.clone(),
                                mob_key: key.clone(),
                                mob_avatar_id: avatar_id,
                                mob_level: min_lvl,
                                item_id: od.item_id,
                                item_name: od.item_name.clone(),
                                is_artifact,
                                is_enchanted,
                                region: regions.first().cloned().unwrap_or_default(),
                                craft_use: String::new(),
                                stats_summary: od.stats_summary.clone(),
                                count: 0,
                                source: DropSource::Official,
                                npc_price: od.npc_price,
                                market_sell,
                                market_buy,
                                best_tile_id,
                                best_tile_name: best_tile_name.clone(),
                            },
                        );
                    }
                }
            }

            let mut drops: Vec<UnifiedDrop> = drop_map.into_values().collect();
            drops.sort_by(|a, b| {
                b.count
                    .cmp(&a.count)
                    .then_with(|| b.sort_price().cmp(&a.sort_price()))
                    .then_with(|| a.item_name.to_lowercase().cmp(&b.item_name.to_lowercase()))
            });

            let mob = UnifiedMob {
                key: key.clone(),
                name: display_name,
                avatar_id,
                has_official: official.is_some(),
                min_lvl,
                max_lvl,
                temperament,
                total_seen,
                regions,
                sights,
                drops,
            };
            if mob.encountered() {
                self.encountered_mob_count += 1;
            }
            self.mobs.push(mob);
        }

        self.mobs
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        for (idx, m) in self.mobs.iter().enumerate() {
            self.mob_by_key.insert(m.key.clone(), idx);
            for d in &m.drops {
                if d.count > 0 {
                    self.live_drop_count += 1;
                }
                let drop_idx = self.drops.len();
                self.drops.push(d.clone());
                if d.item_id > 0 {
                    self.drops_by_item.entry(d.item_id).or_default().push(drop_idx);
                }
            }
        }

        // 3. Build UnifiedTerritory list
        let shops_by_loc = prices.shop_names_by_location();
        let mut tmap: BTreeMap<String, UnifiedTerritory> = BTreeMap::new();
        for l in world.locations.values() {
            let rname = if !l.region.is_empty() {
                l.region.clone()
            } else if !l.location_name.is_empty() {
                l.location_name.clone()
            } else {
                continue;
            };
            let grp = tmap.entry(rname.clone()).or_insert_with(|| UnifiedTerritory {
                name: rname,
                kingdom: String::new(),
                tiles: Vec::new(),
                levels: Vec::new(),
                total_visits: 0,
                min_level: 0,
                max_level: 0,
                mobs: Vec::new(),
                tile_mobs: HashMap::new(),
                tile_shops: HashMap::new(),
                exit_targets: HashMap::new(),
                notable_drops: Vec::new(),
                min_x: i32::MAX,
                max_x: i32::MIN,
                min_y: i32::MAX,
                max_y: i32::MIN,
            });
            if grp.kingdom.is_empty() && !l.kingdom.is_empty() {
                grp.kingdom = l.kingdom.clone();
            }
            grp.total_visits = grp.total_visits.saturating_add(l.visits);
            grp.min_x = grp.min_x.min(l.x);
            grp.max_x = grp.max_x.max(l.x);
            grp.min_y = grp.min_y.min(l.y);
            grp.max_y = grp.max_y.max(l.y);
            if let Some(shops) = shops_by_loc.get(&l.location_id) {
                grp.tile_shops.insert(l.location_id, shops.clone());
            }
            for nb_id in [l.exit_up, l.exit_down, l.exit_n, l.exit_s, l.exit_w, l.exit_e] {
                if nb_id > 0 && !grp.exit_targets.contains_key(&nb_id) {
                    if let Some(nb) = world.locations.get(&nb_id) {
                        if !nb.region.eq_ignore_ascii_case(&grp.name) || nb.z != l.z {
                            grp.exit_targets.insert(
                                nb_id,
                                ExitTarget {
                                    location_name: nb.location_name.clone(),
                                    region: nb.region.clone(),
                                    z: nb.z,
                                },
                            );
                        }
                    }
                }
            }
            grp.tiles.push(l.clone());
        }

        // Populate territory mobs from UnifiedMobs
        for m in &self.mobs {
            let mut mob_regions: HashSet<String> = HashSet::new();
            for r in &m.regions {
                mob_regions.insert(r.clone());
            }
            for rname in mob_regions {
                let grp = tmap.entry(rname.clone()).or_insert_with(|| UnifiedTerritory {
                    name: rname.clone(),
                    kingdom: String::new(),
                    tiles: Vec::new(),
                    levels: Vec::new(),
                    total_visits: 0,
                    min_level: 0,
                    max_level: 0,
                    mobs: Vec::new(),
                    tile_mobs: HashMap::new(),
                    tile_shops: HashMap::new(),
                    exit_targets: HashMap::new(),
                    notable_drops: Vec::new(),
                    min_x: 0,
                    max_x: 0,
                    min_y: 0,
                    max_y: 0,
                });

                let mut tiles: Vec<(i32, String, u32)> = m
                    .sights
                    .iter()
                    .filter(|s| s.region.eq_ignore_ascii_case(&rname))
                    .map(|s| (s.location_id, s.location_name.clone(), s.seen_count))
                    .collect();
                tiles.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

                for (tid, _, _) in &tiles {
                    let list = grp.tile_mobs.entry(*tid).or_default();
                    if !list.contains(&m.name) {
                        list.push(m.name.clone());
                    }
                }

                let zone_seen: u32 = tiles.iter().map(|t| t.2).sum();
                if m.min_lvl > 0 && (grp.min_level == 0 || m.min_lvl < grp.min_level) {
                    grp.min_level = m.min_lvl;
                }
                if m.max_lvl > grp.max_level {
                    grp.max_level = m.max_lvl;
                }

                let drop_item_ids: Vec<(i32, String, bool, bool)> = m
                    .drops
                    .iter()
                    .filter(|d| d.item_id > 0)
                    .take(5)
                    .map(|d| (d.item_id, d.item_name.clone(), d.is_artifact, d.is_enchanted))
                    .collect();

                grp.mobs.push(TerritoryMobEntry {
                    mob_key: m.key.clone(),
                    mob_name: m.name.clone(),
                    avatar_id: m.avatar_id,
                    min_level: m.min_lvl,
                    max_level: m.max_lvl,
                    temperament: m.temperament,
                    total_seen: zone_seen,
                    tiles,
                    drop_item_ids,
                });
            }
        }

        for mut grp in tmap.into_values() {
            if grp.total_visits == 0 && grp.mobs.is_empty() {
                continue;
            }
            if grp.tiles.is_empty() {
                grp.min_x = 0;
                grp.max_x = 0;
                grp.min_y = 0;
                grp.max_y = 0;
            } else {
                let z_set: BTreeSet<i32> = grp.tiles.iter().map(|t| t.z).collect();
                grp.levels = z_set.into_iter().collect();
            }
            grp.tiles.sort_by(|a, b| {
                b.visits
                    .cmp(&a.visits)
                    .then_with(|| a.location_id.cmp(&b.location_id))
            });
            grp.mobs.sort_by(|a, b| {
                match (a.min_level == 0, b.min_level == 0) {
                    (true, true) => a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase()),
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    (false, false) => a
                        .min_level
                        .cmp(&b.min_level)
                        .then_with(|| a.mob_name.to_lowercase().cmp(&b.mob_name.to_lowercase())),
                }
            });

            // Collect unique notable drops for this territory (preferring valuable / live / craft drops)
            let mut seen_items: HashSet<i32> = HashSet::new();
            let mut notable: Vec<UnifiedDrop> = Vec::new();
            for tm in &grp.mobs {
                if let Some(&midx) = self.mob_by_key.get(&tm.mob_key) {
                    for d in &self.mobs[midx].drops {
                        if d.item_id > 0 && seen_items.insert(d.item_id) {
                            notable.push(d.clone());
                        }
                    }
                }
            }
            notable.sort_by(|a, b| {
                b.sort_price()
                    .cmp(&a.sort_price())
                    .then_with(|| b.count.cmp(&a.count))
                    .then_with(|| a.item_name.cmp(&b.item_name))
            });
            notable.truncate(16);
            grp.notable_drops = notable;

            let tidx = self.territories.len();
            self.territory_by_name.insert(grp.name.to_lowercase(), tidx);
            self.territories.push(std::rc::Rc::new(grp));
        }
    }

    pub fn get_mob(&self, key: &str) -> Option<&UnifiedMob> {
        self.mob_by_key
            .get(key)
            .and_then(|&i| self.mobs.get(i))
            .or_else(|| {
                let nk = normalize_mob_key(key);
                self.mobs.iter().find(|m| normalize_mob_key(&m.name) == nk)
            })
    }

    pub fn get_territory_rc(&self, name: &str) -> Option<std::rc::Rc<UnifiedTerritory>> {
        self.territory_by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&i| self.territories.get(i))
            .cloned()
    }

    pub fn get_territory(&self, name: &str) -> Option<&UnifiedTerritory> {
        self.territory_by_name
            .get(&name.trim().to_lowercase())
            .and_then(|&i| self.territories.get(i))
            .map(|r| &**r)
    }
}
