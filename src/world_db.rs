use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::reader::{KnownDrop, LocationInfo, TargetInfo};

#[derive(Clone, Debug)]
pub struct TrackedLocation {
    pub location_id: i32,
    pub location_name: String,
    pub x: i32,
    pub y: i32,
    pub region: String,
    pub kingdom: String,
    pub world: String,
    pub visits: u32,
    pub last_seen: u64,
}

#[derive(Clone, Debug)]
pub struct MobSighting {
    pub mob_name: String,
    pub location_id: i32,
    pub location_name: String,
    pub region: String,
    pub seen_count: u32,
    pub last_seen: u64,
    pub min_level: i32,
    pub max_level: i32,
}

#[derive(Clone, Debug)]
pub struct DropRecord {
    pub mob_name: String,
    pub item_id: i32,
    pub item_name: String,
    pub region: String,
    pub craft_use: String,
    pub count: u32,       // 0 = known from TItemList, >0 = observed live
    pub source: String,   // "Live" or "Codex"
    pub last_seen: u64,
}

pub struct WorldDb {
    loc_path: PathBuf,
    mob_path: PathBuf,
    drop_path: PathBuf,
    pub locations: HashMap<i32, TrackedLocation>,
    pub mobs: HashMap<(String, i32), MobSighting>, // (mob_name, location_id)
    pub drops: HashMap<(String, i32), DropRecord>, // (mob_name, item_id)
    codex_loaded: bool,
    pub generation: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

pub fn strip_mob_flags(name: &str) -> String {
    let mut s = name.trim();
    while s.ends_with(')') {
        if let Some(open) = s.rfind('(') {
            let prefix = s[..open].trim_end();
            if prefix.is_empty() {
                break;
            }
            s = prefix;
        } else {
            break;
        }
    }
    s.to_string()
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl WorldDb {
    pub fn load() -> Self {
        let dir = exe_dir();
        let mut db = Self {
            loc_path: dir.join("ds_locations.tsv"),
            mob_path: dir.join("ds_mobs.tsv"),
            drop_path: dir.join("ds_drops.tsv"),
            locations: HashMap::new(),
            mobs: HashMap::new(),
            drops: HashMap::new(),
            codex_loaded: false,
            generation: 1,
        };
        db.load_locations();
        db.load_mobs();
        db.load_drops();
        db
    }

    fn load_locations(&mut self) {
        let Ok(txt) = fs::read_to_string(&self.loc_path) else {
            return;
        };
        for line in txt.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 9 {
                continue;
            }
            let Ok(location_id) = c[0].parse::<i32>() else {
                continue;
            };
            self.locations.insert(
                location_id,
                TrackedLocation {
                    location_id,
                    location_name: c[1].to_string(),
                    x: c[2].parse().unwrap_or(0),
                    y: c[3].parse().unwrap_or(0),
                    region: c[4].to_string(),
                    kingdom: c[5].to_string(),
                    world: c[6].to_string(),
                    visits: c[7].parse().unwrap_or(1),
                    last_seen: c[8].parse().unwrap_or(0),
                },
            );
        }
    }

    fn load_mobs(&mut self) {
        let Ok(txt) = fs::read_to_string(&self.mob_path) else {
            return;
        };
        let mut migrated = false;
        for line in txt.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 6 {
                continue;
            }
            let raw_name = c[0];
            let mob_name = strip_mob_flags(raw_name);
            if mob_name != raw_name {
                migrated = true;
            }
            let Ok(location_id) = c[1].parse::<i32>() else {
                continue;
            };
            let seen_count: u32 = c[4].parse().unwrap_or(1);
            let last_seen: u64 = c[5].parse().unwrap_or(0);
            let min_level: i32 = c.get(6).and_then(|s| s.parse().ok()).unwrap_or(0);
            let max_level: i32 = c.get(7).and_then(|s| s.parse().ok()).unwrap_or(0);
            let key = (mob_name.clone(), location_id);
            match self.mobs.get_mut(&key) {
                Some(existing) => {
                    existing.seen_count = existing.seen_count.saturating_add(seen_count);
                    existing.last_seen = existing.last_seen.max(last_seen);
                    if min_level > 0 && (existing.min_level == 0 || min_level < existing.min_level) {
                        existing.min_level = min_level;
                    }
                    if max_level > existing.max_level {
                        existing.max_level = max_level;
                    }
                    migrated = true;
                }
                None => {
                    self.mobs.insert(
                        key,
                        MobSighting {
                            mob_name,
                            location_id,
                            location_name: c[2].to_string(),
                            region: c[3].to_string(),
                            seen_count,
                            last_seen,
                            min_level,
                            max_level,
                        },
                    );
                }
            }
        }
        if migrated {
            self.save_mobs();
        }
    }

    fn load_drops(&mut self) {
        let Ok(txt) = fs::read_to_string(&self.drop_path) else {
            return;
        };
        let mut migrated = false;
        for line in txt.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 8 {
                continue;
            }
            let raw_name = c[0];
            let mob_name = strip_mob_flags(raw_name);
            if mob_name != raw_name {
                migrated = true;
            }
            let Ok(item_id) = c[1].parse::<i32>() else {
                continue;
            };
            let count: u32 = c[5].parse().unwrap_or(0);
            let source = c[6].to_string();
            let last_seen: u64 = c[7].parse().unwrap_or(0);
            let key = (mob_name.clone(), item_id);
            match self.drops.get_mut(&key) {
                Some(existing) => {
                    existing.count = existing.count.saturating_add(count);
                    if source == "Live" {
                        existing.source = "Live".into();
                    }
                    if existing.region.is_empty() && !c[3].is_empty() {
                        existing.region = c[3].to_string();
                    }
                    if existing.craft_use.is_empty() && !c[4].is_empty() {
                        existing.craft_use = c[4].to_string();
                    }
                    existing.last_seen = existing.last_seen.max(last_seen);
                    migrated = true;
                }
                None => {
                    self.drops.insert(
                        key,
                        DropRecord {
                            mob_name,
                            item_id,
                            item_name: c[2].to_string(),
                            region: c[3].to_string(),
                            craft_use: c[4].to_string(),
                            count,
                            source,
                            last_seen,
                        },
                    );
                }
            }
        }
        if migrated {
            self.save_drops();
        }
    }

    pub fn save_locations(&self) {
        let mut lines = Vec::with_capacity(self.locations.len() + 1);
        lines.push("location_id\tlocation_name\tx\ty\tregion\tkingdom\tworld\tvisits\tlast_seen".into());
        let mut list: Vec<_> = self.locations.values().collect();
        list.sort_by_key(|l| l.location_id);
        for l in list {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                l.location_id,
                clean(&l.location_name),
                l.x,
                l.y,
                clean(&l.region),
                clean(&l.kingdom),
                clean(&l.world),
                l.visits,
                l.last_seen
            ));
        }
        let _ = fs::write(&self.loc_path, lines.join("\n"));
    }

    pub fn save_mobs(&self) {
        let mut lines = Vec::with_capacity(self.mobs.len() + 1);
        lines.push(
            "mob_name\tlocation_id\tlocation_name\tregion\tseen_count\tlast_seen\tmin_level\tmax_level"
                .into(),
        );
        let mut list: Vec<_> = self.mobs.values().collect();
        list.sort_by(|a, b| a.mob_name.cmp(&b.mob_name).then_with(|| a.location_id.cmp(&b.location_id)));
        for m in list {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                clean(&m.mob_name),
                m.location_id,
                clean(&m.location_name),
                clean(&m.region),
                m.seen_count,
                m.last_seen,
                m.min_level,
                m.max_level
            ));
        }
        let _ = fs::write(&self.mob_path, lines.join("\n"));
    }

    pub fn save_drops(&self) {
        let mut lines = Vec::with_capacity(self.drops.len() + 1);
        lines.push("mob_name\titem_id\titem_name\tregion\tcraft_use\tcount\tsource\tlast_seen".into());
        let mut list: Vec<_> = self.drops.values().collect();
        list.sort_by(|a, b| a.mob_name.cmp(&b.mob_name).then_with(|| a.item_name.cmp(&b.item_name)));
        for d in list {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                clean(&d.mob_name),
                d.item_id,
                clean(&d.item_name),
                clean(&d.region),
                clean(&d.craft_use),
                d.count,
                clean(&d.source),
                d.last_seen
            ));
        }
        let _ = fs::write(&self.drop_path, lines.join("\n"));
    }

    pub fn ingest_codex_drops(&mut self, known: &[KnownDrop]) {
        if self.codex_loaded || known.is_empty() {
            return;
        }
        self.codex_loaded = true;
        let mut changed = false;
        for k in known {
            let clean_mob = strip_mob_flags(&k.mob_name);
            let key = (clean_mob.clone(), k.item_id);
            match self.drops.get_mut(&key) {
                Some(existing) => {
                    if existing.craft_use.is_empty() && !k.craft_use.is_empty() {
                        existing.craft_use = k.craft_use.clone();
                        changed = true;
                    }
                    if existing.region.is_empty() && !k.region_hint.is_empty() {
                        existing.region = k.region_hint.clone();
                        changed = true;
                    }
                }
                None => {
                    self.drops.insert(
                        key,
                        DropRecord {
                            mob_name: clean_mob,
                            item_id: k.item_id,
                            item_name: k.item_name.clone(),
                            region: k.region_hint.clone(),
                            craft_use: k.craft_use.clone(),
                            count: 0,
                            source: "Codex".into(),
                            last_seen: 0,
                        },
                    );
                    changed = true;
                }
            }
        }
        if changed {
            self.generation = self.generation.wrapping_add(1);
            self.save_drops();
        }
    }

    pub fn record_location_visit(&mut self, loc: &LocationInfo) {
        if loc.location_id == 0 || loc.location_name.is_empty() {
            return;
        }
        let ts = now_secs();
        match self.locations.get_mut(&loc.location_id) {
            Some(e) => {
                e.visits = e.visits.saturating_add(1);
                e.last_seen = ts;
                e.location_name = loc.location_name.clone();
                e.x = loc.x;
                e.y = loc.y;
                e.region = loc.region.clone();
                e.kingdom = loc.kingdom.clone();
                e.world = loc.world.clone();
            }
            None => {
                self.locations.insert(
                    loc.location_id,
                    TrackedLocation {
                        location_id: loc.location_id,
                        location_name: loc.location_name.clone(),
                        x: loc.x,
                        y: loc.y,
                        region: loc.region.clone(),
                        kingdom: loc.kingdom.clone(),
                        world: loc.world.clone(),
                        visits: 1,
                        last_seen: ts,
                    },
                );
            }
        }
        self.generation = self.generation.wrapping_add(1);
        self.save_locations();
    }

    pub fn record_mobs(&mut self, loc: &LocationInfo, targets: &[TargetInfo]) {
        if loc.location_id == 0 {
            return;
        }
        let ts = now_secs();
        let mut changed = false;
        let mut seen_names = HashSet::new();
        for t in targets {
            if !t.is_mob || t.label.is_empty() || t.label.starts_with("pers ") || t.label.starts_with("Target #") {
                continue;
            }
            let base_name = strip_mob_flags(&t.label);
            if base_name.is_empty() {
                continue;
            }
            let key = (base_name.clone(), loc.location_id);
            let first_in_tick = seen_names.insert(base_name.clone());
            match self.mobs.get_mut(&key) {
                Some(m) => {
                    if t.level > 0 {
                        if m.min_level == 0 || t.level < m.min_level {
                            m.min_level = t.level;
                            changed = true;
                        }
                        if t.level > m.max_level {
                            m.max_level = t.level;
                            changed = true;
                        }
                    }
                    if first_in_tick && ts.saturating_sub(m.last_seen) >= 30 {
                        m.seen_count = m.seen_count.saturating_add(1);
                        m.last_seen = ts;
                        changed = true;
                    }
                }
                None => {
                    self.mobs.insert(
                        key,
                        MobSighting {
                            mob_name: base_name,
                            location_id: loc.location_id,
                            location_name: loc.location_name.clone(),
                            region: loc.region.clone(),
                            seen_count: 1,
                            last_seen: ts,
                            min_level: t.level,
                            max_level: t.level,
                        },
                    );
                    changed = true;
                }
            }
        }
        if changed {
            self.generation = self.generation.wrapping_add(1);
            self.save_mobs();
        }
    }

    pub fn record_live_drop(
        &mut self,
        mob_name: &str,
        item_id: i32,
        item_name: &str,
        region: &str,
        qty_gained: u32,
    ) {
        let clean_mob = strip_mob_flags(mob_name);
        if clean_mob.is_empty() || item_id <= 0 || item_name.is_empty() || qty_gained == 0 {
            return;
        }
        let ts = now_secs();
        let key = (clean_mob.clone(), item_id);
        match self.drops.get_mut(&key) {
            Some(d) => {
                d.count = d.count.saturating_add(qty_gained);
                d.source = "Live".into();
                d.last_seen = ts;
                if d.region.is_empty() && !region.is_empty() {
                    d.region = region.to_string();
                }
            }
            None => {
                self.drops.insert(
                    key,
                    DropRecord {
                        mob_name: clean_mob,
                        item_id,
                        item_name: item_name.to_string(),
                        region: region.to_string(),
                        craft_use: String::new(),
                        count: qty_gained,
                        source: "Live".into(),
                        last_seen: ts,
                    },
                );
            }
        }
        self.generation = self.generation.wrapping_add(1);
        self.save_drops();
    }

    pub fn unique_mob_count(&self) -> usize {
        let mut set = HashSet::new();
        for m in self.mobs.values() {
            set.insert(m.mob_name.as_str());
        }
        for d in self.drops.values() {
            set.insert(d.mob_name.as_str());
        }
        set.len()
    }

    pub fn unique_region_count(&self) -> usize {
        let mut set = HashSet::new();
        for l in self.locations.values() {
            let key = if !l.region.is_empty() {
                l.region.as_str()
            } else if !l.location_name.is_empty() {
                l.location_name.as_str()
            } else {
                continue;
            };
            set.insert(key);
        }
        for m in self.mobs.values() {
            let key = if !m.region.is_empty() {
                m.region.as_str()
            } else if !m.location_name.is_empty() {
                m.location_name.as_str()
            } else {
                continue;
            };
            set.insert(key);
        }
        set.len()
    }
}
