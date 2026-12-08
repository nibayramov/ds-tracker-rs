use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::db::TrackerDb;
use crate::reader::{KnownDrop, LocationInfo, TargetInfo};

#[derive(Clone, Debug, Default)]
pub struct TrackedLocation {
    pub location_id: i32,
    pub location_name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub region: String,
    pub kingdom: String,
    pub world: String,
    pub visits: u32,
    pub last_seen: u64,
    pub marker: i32,
    pub exit_up: i32,
    pub exit_down: i32,
    pub exit_n: i32,
    pub exit_s: i32,
    pub exit_w: i32,
    pub exit_e: i32,
}

impl TrackedLocation {
    pub fn has_any_exit(&self) -> bool {
        self.exit_up != 0
            || self.exit_down != 0
            || self.exit_n != 0
            || self.exit_s != 0
            || self.exit_w != 0
            || self.exit_e != 0
    }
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
    db: TrackerDb,
    pub locations: HashMap<i32, TrackedLocation>,
    pub mobs: HashMap<(String, i32), MobSighting>, // (mob_name, location_id)
    pub drops: HashMap<(String, i32), DropRecord>, // (mob_name, item_id)
    codex_loaded: bool,
    map_tiles_loaded: bool,
    pub generation: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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

impl WorldDb {
    pub fn load(db: TrackerDb) -> Self {
        let mut world = Self {
            db,
            locations: HashMap::new(),
            mobs: HashMap::new(),
            drops: HashMap::new(),
            codex_loaded: false,
            map_tiles_loaded: false,
            generation: 1,
        };
        world.load_all();
        world
    }

    fn load_all(&mut self) {
        self.db.with_conn(|conn| {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT location_id, location_name, x, y, z, region, kingdom, world, visits, last_seen, marker,
                        exit_up, exit_down, exit_n, exit_s, exit_w, exit_e
                 FROM locations",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok(TrackedLocation {
                        location_id: row.get(0)?,
                        location_name: row.get(1)?,
                        x: row.get(2)?,
                        y: row.get(3)?,
                        z: row.get::<_, i32>(4).unwrap_or(0),
                        region: row.get(5)?,
                        kingdom: row.get(6)?,
                        world: row.get(7)?,
                        visits: row.get::<_, i64>(8)? as u32,
                        last_seen: row.get::<_, i64>(9)? as u64,
                        marker: row.get::<_, i32>(10).unwrap_or(0),
                        exit_up: row.get::<_, i32>(11).unwrap_or(0),
                        exit_down: row.get::<_, i32>(12).unwrap_or(0),
                        exit_n: row.get::<_, i32>(13).unwrap_or(0),
                        exit_s: row.get::<_, i32>(14).unwrap_or(0),
                        exit_w: row.get::<_, i32>(15).unwrap_or(0),
                        exit_e: row.get::<_, i32>(16).unwrap_or(0),
                    })
                }) {
                    for loc in rows.flatten() {
                        self.locations.insert(loc.location_id, loc);
                    }
                }
            }

            if let Ok(mut stmt) = conn.prepare(
                "SELECT mob_name, location_id, location_name, region, seen_count, last_seen, min_level, max_level
                 FROM mobs",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok(MobSighting {
                        mob_name: row.get(0)?,
                        location_id: row.get(1)?,
                        location_name: row.get(2)?,
                        region: row.get(3)?,
                        seen_count: row.get::<_, i64>(4)? as u32,
                        last_seen: row.get::<_, i64>(5)? as u64,
                        min_level: row.get(6)?,
                        max_level: row.get(7)?,
                    })
                }) {
                    for m in rows.flatten() {
                        self.mobs.insert((m.mob_name.clone(), m.location_id), m);
                    }
                }
            }

            if let Ok(mut stmt) = conn.prepare(
                "SELECT mob_name, item_id, item_name, region, craft_use, count, source, last_seen
                 FROM drops",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| {
                    Ok(DropRecord {
                        mob_name: row.get(0)?,
                        item_id: row.get(1)?,
                        item_name: row.get(2)?,
                        region: row.get(3)?,
                        craft_use: row.get(4)?,
                        count: row.get::<_, i64>(5)? as u32,
                        source: row.get(6)?,
                        last_seen: row.get::<_, i64>(7)? as u64,
                    })
                }) {
                    for d in rows.flatten() {
                        self.drops.insert((d.mob_name.clone(), d.item_id), d);
                    }
                }
            }
        });
    }

    fn upsert_location(&self, l: &TrackedLocation) {
        self.db.with_conn(|conn| {
            let _ = conn.execute(
                "INSERT INTO locations
                 (location_id, location_name, x, y, z, region, kingdom, world, visits, last_seen, marker,
                  exit_up, exit_down, exit_n, exit_s, exit_w, exit_e)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(location_id) DO UPDATE SET
                    location_name = excluded.location_name,
                    x = excluded.x,
                    y = excluded.y,
                    z = excluded.z,
                    region = excluded.region,
                    kingdom = excluded.kingdom,
                    world = excluded.world,
                    visits = excluded.visits,
                    last_seen = excluded.last_seen,
                    marker = excluded.marker,
                    exit_up = excluded.exit_up,
                    exit_down = excluded.exit_down,
                    exit_n = excluded.exit_n,
                    exit_s = excluded.exit_s,
                    exit_w = excluded.exit_w,
                    exit_e = excluded.exit_e",
                params![
                    l.location_id,
                    l.location_name,
                    l.x,
                    l.y,
                    l.z,
                    l.region,
                    l.kingdom,
                    l.world,
                    l.visits as i64,
                    l.last_seen as i64,
                    l.marker,
                    l.exit_up,
                    l.exit_down,
                    l.exit_n,
                    l.exit_s,
                    l.exit_w,
                    l.exit_e,
                ],
            );
        });
    }

    fn upsert_locations(&self, ids: &[i32]) {
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO locations
                     (location_id, location_name, x, y, z, region, kingdom, world, visits, last_seen, marker,
                      exit_up, exit_down, exit_n, exit_s, exit_w, exit_e)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                     ON CONFLICT(location_id) DO UPDATE SET
                        location_name = excluded.location_name,
                        x = excluded.x,
                        y = excluded.y,
                        z = excluded.z,
                        region = excluded.region,
                        kingdom = excluded.kingdom,
                        world = excluded.world,
                        visits = excluded.visits,
                        last_seen = excluded.last_seen,
                        marker = excluded.marker,
                        exit_up = excluded.exit_up,
                        exit_down = excluded.exit_down,
                        exit_n = excluded.exit_n,
                        exit_s = excluded.exit_s,
                        exit_w = excluded.exit_w,
                        exit_e = excluded.exit_e",
                ) else {
                    return;
                };
                for &id in ids {
                    if let Some(l) = self.locations.get(&id) {
                        let _ = stmt.execute(params![
                            l.location_id,
                            l.location_name,
                            l.x,
                            l.y,
                            l.z,
                            l.region,
                            l.kingdom,
                            l.world,
                            l.visits as i64,
                            l.last_seen as i64,
                            l.marker,
                            l.exit_up,
                            l.exit_down,
                            l.exit_n,
                            l.exit_s,
                            l.exit_w,
                            l.exit_e,
                        ]);
                    }
                }
            }
            let _ = tx.commit();
        });
    }

    fn upsert_mobs(&self, keys: &[(String, i32)]) {
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO mobs
                     (mob_name, location_id, location_name, region, seen_count, last_seen, min_level, max_level)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(mob_name, location_id) DO UPDATE SET
                        location_name = excluded.location_name,
                        region = excluded.region,
                        seen_count = excluded.seen_count,
                        last_seen = excluded.last_seen,
                        min_level = excluded.min_level,
                        max_level = excluded.max_level",
                ) else {
                    return;
                };
                for key in keys {
                    if let Some(m) = self.mobs.get(key) {
                        let _ = stmt.execute(params![
                            m.mob_name,
                            m.location_id,
                            m.location_name,
                            m.region,
                            m.seen_count as i64,
                            m.last_seen as i64,
                            m.min_level,
                            m.max_level,
                        ]);
                    }
                }
            }
            let _ = tx.commit();
        });
    }

    fn upsert_drops(&self, keys: &[(String, i32)]) {
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO drops
                     (mob_name, item_id, item_name, region, craft_use, count, source, last_seen)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(mob_name, item_id) DO UPDATE SET
                        item_name = excluded.item_name,
                        region = excluded.region,
                        craft_use = excluded.craft_use,
                        count = excluded.count,
                        source = excluded.source,
                        last_seen = excluded.last_seen",
                ) else {
                    return;
                };
                for key in keys {
                    if let Some(d) = self.drops.get(key) {
                        let _ = stmt.execute(params![
                            d.mob_name,
                            d.item_id,
                            d.item_name,
                            d.region,
                            d.craft_use,
                            d.count as i64,
                            d.source,
                            d.last_seen as i64,
                        ]);
                    }
                }
            }
            let _ = tx.commit();
        });
    }

    pub fn codex_loaded(&self) -> bool {
        self.codex_loaded
    }

    pub fn ingest_codex_drops(&mut self, known: &[KnownDrop]) {
        if self.codex_loaded || known.is_empty() {
            return;
        }
        self.codex_loaded = true;
        let mut changed_keys = Vec::new();
        for k in known {
            let clean_mob = strip_mob_flags(&k.mob_name);
            let key = (clean_mob.clone(), k.item_id);
            match self.drops.get_mut(&key) {
                Some(existing) => {
                    let mut touched = false;
                    if existing.craft_use.is_empty() && !k.craft_use.is_empty() {
                        existing.craft_use = k.craft_use.clone();
                        touched = true;
                    }
                    if existing.region.is_empty() && !k.region_hint.is_empty() {
                        existing.region = k.region_hint.clone();
                        touched = true;
                    }
                    if touched {
                        changed_keys.push(key);
                    }
                }
                None => {
                    self.drops.insert(
                        key.clone(),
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
                    changed_keys.push(key);
                }
            }
        }
        if !changed_keys.is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.upsert_drops(&changed_keys);
        }
    }

    pub fn map_tiles_loaded(&self) -> bool {
        self.map_tiles_loaded
    }

    pub fn ingest_map_tiles(&mut self, tiles: &[LocationInfo]) {
        if self.map_tiles_loaded || tiles.is_empty() {
            return;
        }
        self.map_tiles_loaded = true;
        let mut changed_ids = Vec::new();
        for t in tiles {
            if t.location_id <= 0 {
                continue;
            }
            match self.locations.get_mut(&t.location_id) {
                Some(e) => {
                    let mut touched = false;
                    if e.z != t.z {
                        e.z = t.z;
                        touched = true;
                    }
                    if e.marker != t.marker {
                        e.marker = t.marker;
                        touched = true;
                    }
                    if (e.exit_up, e.exit_down, e.exit_n, e.exit_s, e.exit_w, e.exit_e)
                        != (t.exit_up, t.exit_down, t.exit_n, t.exit_s, t.exit_w, t.exit_e)
                    {
                        e.exit_up = t.exit_up;
                        e.exit_down = t.exit_down;
                        e.exit_n = t.exit_n;
                        e.exit_s = t.exit_s;
                        e.exit_w = t.exit_w;
                        e.exit_e = t.exit_e;
                        touched = true;
                    }
                    if e.location_name.is_empty() && !t.location_name.is_empty() {
                        e.location_name = t.location_name.clone();
                        touched = true;
                    }
                    if e.region.is_empty() && !t.region.is_empty() {
                        e.region = t.region.clone();
                        touched = true;
                    }
                    if e.kingdom.is_empty() && !t.kingdom.is_empty() {
                        e.kingdom = t.kingdom.clone();
                        touched = true;
                    }
                    if e.world.is_empty() && !t.world.is_empty() {
                        e.world = t.world.clone();
                        touched = true;
                    }
                    if touched {
                        changed_ids.push(t.location_id);
                    }
                }
                None => {
                    self.locations.insert(
                        t.location_id,
                        TrackedLocation {
                            location_id: t.location_id,
                            location_name: t.location_name.clone(),
                            x: t.x,
                            y: t.y,
                            z: t.z,
                            region: t.region.clone(),
                            kingdom: t.kingdom.clone(),
                            world: t.world.clone(),
                            visits: 0,
                            last_seen: 0,
                            marker: t.marker,
                            exit_up: t.exit_up,
                            exit_down: t.exit_down,
                            exit_n: t.exit_n,
                            exit_s: t.exit_s,
                            exit_w: t.exit_w,
                            exit_e: t.exit_e,
                        },
                    );
                    changed_ids.push(t.location_id);
                }
            }
        }
        if !changed_ids.is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.upsert_locations(&changed_ids);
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
                e.z = loc.z;
                e.region = loc.region.clone();
                e.kingdom = loc.kingdom.clone();
                e.world = loc.world.clone();
                if loc.marker != 0 {
                    e.marker = loc.marker;
                }
                if loc.exit_up != 0
                    || loc.exit_down != 0
                    || loc.exit_n != 0
                    || loc.exit_s != 0
                    || loc.exit_w != 0
                    || loc.exit_e != 0
                {
                    e.exit_up = loc.exit_up;
                    e.exit_down = loc.exit_down;
                    e.exit_n = loc.exit_n;
                    e.exit_s = loc.exit_s;
                    e.exit_w = loc.exit_w;
                    e.exit_e = loc.exit_e;
                }
            }
            None => {
                self.locations.insert(
                    loc.location_id,
                    TrackedLocation {
                        location_id: loc.location_id,
                        location_name: loc.location_name.clone(),
                        x: loc.x,
                        y: loc.y,
                        z: loc.z,
                        region: loc.region.clone(),
                        kingdom: loc.kingdom.clone(),
                        world: loc.world.clone(),
                        visits: 1,
                        last_seen: ts,
                        marker: loc.marker,
                        exit_up: loc.exit_up,
                        exit_down: loc.exit_down,
                        exit_n: loc.exit_n,
                        exit_s: loc.exit_s,
                        exit_w: loc.exit_w,
                        exit_e: loc.exit_e,
                    },
                );
            }
        }
        self.generation = self.generation.wrapping_add(1);
        if let Some(entry) = self.locations.get(&loc.location_id) {
            self.upsert_location(entry);
        }
    }

    pub fn record_mobs(&mut self, loc: &LocationInfo, targets: &[TargetInfo]) {
        if loc.location_id == 0 {
            return;
        }
        let ts = now_secs();
        let mut changed_keys = Vec::new();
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
                    let mut touched = false;
                    if t.level > 0 {
                        if m.min_level == 0 || t.level < m.min_level {
                            m.min_level = t.level;
                            touched = true;
                        }
                        if t.level > m.max_level {
                            m.max_level = t.level;
                            touched = true;
                        }
                    }
                    if first_in_tick && ts.saturating_sub(m.last_seen) >= 30 {
                        m.seen_count = m.seen_count.saturating_add(1);
                        m.last_seen = ts;
                        touched = true;
                    }
                    if touched {
                        changed_keys.push(key);
                    }
                }
                None => {
                    self.mobs.insert(
                        key.clone(),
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
                    changed_keys.push(key);
                }
            }
        }
        if !changed_keys.is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.upsert_mobs(&changed_keys);
        }
    }

    /// Look up a known human-readable name for `item_id` from recorded drops or bestiary DB.
    pub fn resolve_item_name(&self, item_id: i32) -> Option<String> {
        if item_id <= 0 {
            return None;
        }
        for d in self.drops.values() {
            if d.item_id == item_id
                && !d.item_name.is_empty()
                && !d.item_name.starts_with("Item #")
            {
                return Some(d.item_name.clone());
            }
        }
        let mut found = None;
        self.db.with_conn(|conn| {
            if let Ok(name) = conn.query_row(
                "SELECT item_name FROM bestiary_drops WHERE item_id = ?1 AND item_name != '' AND item_name NOT LIKE 'Item #%' LIMIT 1",
                rusqlite::params![item_id],
                |row| row.get::<_, String>(0),
            ) {
                found = Some(name);
            }
        });
        found
    }

    /// Look up a known `item_id` for a human-readable `item_name` from recorded drops or bestiary DB.
    pub fn resolve_item_id_by_name(&self, item_name: &str) -> Option<i32> {
        let needle = item_name.trim();
        if needle.is_empty() {
            return None;
        }
        for d in self.drops.values() {
            if d.item_id > 0 && d.item_name.eq_ignore_ascii_case(needle) {
                return Some(d.item_id);
            }
        }
        let mut found = None;
        self.db.with_conn(|conn| {
            if let Ok(id) = conn.query_row(
                "SELECT item_id FROM bestiary_drops WHERE LOWER(item_name) = LOWER(?1) AND item_id > 0 LIMIT 1",
                rusqlite::params![needle],
                |row| row.get::<_, i32>(0),
            ) {
                found = Some(id);
            }
        });
        found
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
        let resolved_name = if item_name.starts_with("Item #") {
            match self.resolve_item_name(item_id) {
                Some(name) => name,
                None => return, // Never persist unresolved placeholder names
            }
        } else {
            item_name.to_string()
        };
        let ts = now_secs();
        let key = (clean_mob.clone(), item_id);
        match self.drops.get_mut(&key) {
            Some(d) => {
                d.count = d.count.saturating_add(qty_gained);
                d.source = "Live".into();
                d.last_seen = ts;
                if d.item_name.starts_with("Item #") {
                    d.item_name = resolved_name;
                }
                if d.region.is_empty() && !region.is_empty() {
                    d.region = region.to_string();
                }
            }
            None => {
                self.drops.insert(
                    key.clone(),
                    DropRecord {
                        mob_name: clean_mob,
                        item_id,
                        item_name: resolved_name,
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
        self.upsert_drops(&[key]);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingest_map_tiles_persists_six_way_exits() {
        let db = TrackerDb::open_in_memory();
        let mut world = WorldDb::load(db.clone());
        let tile = LocationInfo {
            location_id: 23760,
            location_name: "Catacombs".into(),
            x: 10,
            y: 48,
            z: -1,
            region: "Abandoned Catacombs".into(),
            exit_up: 23451,
            exit_n: 23761,
            exit_s: 23775,
            ..Default::default()
        };
        world.ingest_map_tiles(&[tile]);

        let reloaded = WorldDb::load(db);
        let loc = reloaded.locations.get(&23760).expect("persisted tile");
        assert_eq!(loc.exit_up, 23451);
        assert_eq!(loc.exit_down, 0);
        assert_eq!(loc.exit_n, 23761);
        assert_eq!(loc.exit_s, 23775);
        assert_eq!(loc.exit_w, 0);
        assert_eq!(loc.exit_e, 0);
        assert!(loc.has_any_exit());
    }
}
