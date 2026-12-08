//! Official DarkSwords Bestiary catalog (`darkswords.net/library/npc`),
//! persisted locally in `ds_tracker.db` (`bestiary_mobs` & `bestiary_drops`).
//!
//! Provides real 75×100 monster portrait IDs (`flow.darkswords.net/darkswords/avatars/{id}.jpg`),
//! official monster levels, temperament (`harakter-0/1/2`), regions, and official drops
//! with item IDs, stats, and base NPC prices.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use rusqlite::params;

use crate::db::TrackerDb;
use crate::web_market::{http_get_https, url_encode};
use crate::world_db::strip_mob_flags;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MobTemperament {
    #[default]
    Passive,    // harakter-0
    Aggressive, // harakter-1 (blue on darkswords.net)
    Hostile,    // harakter-2 (red on darkswords.net)
}

impl MobTemperament {
    pub fn as_u8(self) -> u8 {
        match self {
            MobTemperament::Passive => 0,
            MobTemperament::Aggressive => 1,
            MobTemperament::Hostile => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => MobTemperament::Aggressive,
            2 => MobTemperament::Hostile,
            _ => MobTemperament::Passive,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MobTemperament::Passive => "Passive",
            MobTemperament::Aggressive => "Aggressive",
            MobTemperament::Hostile => "Hostile",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BestiaryDrop {
    pub item_id: i32,
    pub item_name: String,
    pub stats_summary: String,
    pub npc_price: u64,
}

#[derive(Clone, Debug, Default)]
pub struct BestiaryMob {
    pub name: String,
    pub avatar_id: i32,
    pub level: i32,
    pub temperament: MobTemperament,
    pub regions: Vec<String>,
    pub drops: Vec<BestiaryDrop>,
}

/// Progress message sent from background bestiary sync thread to the UI.
pub enum BestiarySyncMsg {
    Page {
        done_pages: usize,
        total_pages: usize,
        mobs: Vec<BestiaryMob>,
    },
    SingleResult(Vec<BestiaryMob>),
    Finished {
        total_mobs: usize,
    },
    Error(String),
}

pub struct BestiaryDb {
    db: TrackerDb,
    pub mobs: HashMap<String, BestiaryMob>, // key: mob_variant_key
    pub generation: u64,
    name_index: std::cell::RefCell<(u64, HashMap<String, i32>)>,
}

#[cfg(test)]
fn clean_tsv(s: &str) -> String {
    s.replace(['\t', '\r', '\n', '|', ';'], " ")
        .trim()
        .to_string()
}

pub fn normalize_mob_key(name: &str) -> String {
    strip_mob_flags(name).trim().to_lowercase()
}

/// Unique key for a distinct mob variant (handles same-name mobs in different zones/levels,
/// e.g. `Citizen` Lv. 10 in New Arkijah Town vs `Citizen` Lv. 290 in Antica Town).
pub fn mob_variant_key(name: &str, level: i32, region: &str) -> String {
    format!(
        "{}|{}|{}",
        normalize_mob_key(name),
        level.max(0),
        region.trim().to_lowercase()
    )
}

impl BestiaryDb {
    pub fn load(db: TrackerDb) -> Self {
        let mut bestiary = Self {
            db,
            mobs: HashMap::new(),
            generation: 1,
            name_index: std::cell::RefCell::new((0, HashMap::new())),
        };
        bestiary.load_from_db();
        bestiary
    }

    pub fn is_empty(&self) -> bool {
        self.mobs.is_empty()
    }

    /// Avatar id for a mob name (case-insensitive), 0 if unknown. O(1) via a per-generation index.
    pub fn avatar_id_by_name(&self, name: &str) -> i32 {
        let mut idx = self.name_index.borrow_mut();
        if idx.0 != self.generation {
            idx.0 = self.generation;
            idx.1.clear();
            for m in self.mobs.values() {
                idx.1
                    .entry(m.name.to_ascii_lowercase())
                    .or_insert(m.avatar_id);
            }
        }
        idx.1
            .get(&name.to_ascii_lowercase())
            .copied()
            .unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.mobs.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    #[cfg(test)]
    pub fn get(&self, mob_name: &str) -> Option<&BestiaryMob> {
        let nk = normalize_mob_key(mob_name);
        self.mobs
            .values()
            .find(|m| normalize_mob_key(&m.name) == nk)
    }

    pub fn merge_batch(&mut self, batch: Vec<BestiaryMob>) -> usize {
        let mut added_or_updated = 0usize;
        for mob in batch {
            if mob.name.trim().is_empty() {
                continue;
            }
            let primary_reg = mob.regions.first().map(|s| s.as_str()).unwrap_or("");
            let key = mob_variant_key(&mob.name, mob.level, primary_reg);
            match self.mobs.get_mut(&key) {
                Some(existing) => {
                    if existing.avatar_id <= 0 && mob.avatar_id > 0 {
                        existing.avatar_id = mob.avatar_id;
                    }
                    if mob.temperament.as_u8() > existing.temperament.as_u8() {
                        existing.temperament = mob.temperament;
                    }
                    for r in mob.regions {
                        if !r.is_empty() && !existing.regions.iter().any(|e| e.eq_ignore_ascii_case(&r)) {
                            existing.regions.push(r);
                        }
                    }
                    for d in mob.drops {
                        if !existing.drops.iter().any(|e| e.item_id == d.item_id && d.item_id > 0) {
                            existing.drops.push(d);
                        }
                    }
                    added_or_updated += 1;
                }
                None => {
                    self.mobs.insert(key, mob);
                    added_or_updated += 1;
                }
            }
        }
        if added_or_updated > 0 {
            self.generation = self.generation.wrapping_add(1);
        }
        added_or_updated
    }

    fn load_from_db(&mut self) {
        self.db.with_conn(|conn| {
            let Ok(mut mob_stmt) = conn.prepare(
                "SELECT variant_key, name, avatar_id, level, temperament, regions
                 FROM bestiary_mobs",
            ) else {
                return;
            };
            let Ok(mob_rows) = mob_stmt.query_map([], |row| {
                let variant_key: String = row.get(0)?;
                let name: String = row.get(1)?;
                let avatar_id: i32 = row.get(2)?;
                let level: i32 = row.get(3)?;
                let temp_u8 = row.get::<_, i64>(4)? as u8;
                let regions_raw: String = row.get(5)?;
                let regions: Vec<String> = regions_raw
                    .split('|')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                Ok((
                    variant_key,
                    BestiaryMob {
                        name,
                        avatar_id,
                        level,
                        temperament: MobTemperament::from_u8(temp_u8),
                        regions,
                        drops: Vec::new(),
                    },
                ))
            }) else {
                return;
            };
            for (k, m) in mob_rows.flatten() {
                self.mobs.insert(k, m);
            }

            if let Ok(mut drop_stmt) = conn.prepare(
                "SELECT variant_key, item_id, item_name, stats_summary, npc_price
                 FROM bestiary_drops",
            ) {
                if let Ok(drop_rows) = drop_stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        BestiaryDrop {
                            item_id: row.get(1)?,
                            item_name: row.get(2)?,
                            stats_summary: row.get(3)?,
                            npc_price: row.get::<_, i64>(4)? as u64,
                        },
                    ))
                }) {
                    for (variant_key, drop) in drop_rows.flatten() {
                        if let Some(mob) = self.mobs.get_mut(&variant_key) {
                            mob.drops.push(drop);
                        }
                    }
                }
            }
        });
        self.generation = self.generation.wrapping_add(1);
    }

    #[cfg(test)]
    pub fn load_from_tsv_str(&mut self, txt: &str) {
        for line in txt.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 6 {
                continue;
            }
            let name = c[0].trim().to_string();
            if name.is_empty() {
                continue;
            }
            let avatar_id = c[1].parse::<i32>().unwrap_or(0);
            let level = c[2].parse::<i32>().unwrap_or(0);
            let temperament = MobTemperament::from_u8(c[3].parse::<u8>().unwrap_or(0));
            let regions: Vec<String> = c[4]
                .split('|')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let mut drops = Vec::new();
            if !c[5].trim().is_empty() {
                for entry in c[5].split('|') {
                    let parts: Vec<&str> = entry.split(';').collect();
                    if parts.len() >= 2 {
                        let item_id = parts[0].parse::<i32>().unwrap_or(0);
                        let item_name = parts[1].trim().to_string();
                        let stats_summary = parts.get(2).copied().unwrap_or("").trim().to_string();
                        let npc_price = parts
                            .get(3)
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                        if !item_name.is_empty() {
                            drops.push(BestiaryDrop {
                                item_id,
                                item_name,
                                stats_summary,
                                npc_price,
                            });
                        }
                    }
                }
            }
            let primary_reg = regions.first().map(|s| s.as_str()).unwrap_or("");
            let key = mob_variant_key(&name, level, primary_reg);
            self.mobs.insert(
                key,
                BestiaryMob {
                    name,
                    avatar_id,
                    level,
                    temperament,
                    regions,
                    drops,
                },
            );
        }
        self.generation = self.generation.wrapping_add(1);
    }

    #[cfg(test)]
    pub fn to_tsv_string(&self) -> String {
        let mut lines = Vec::with_capacity(self.mobs.len() + 1);
        lines.push("name\tavatar_id\tlevel\ttemperament\tregions\tdrops".to_string());
        let mut list: Vec<&BestiaryMob> = self.mobs.values().collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        for m in list {
            let regions = m
                .regions
                .iter()
                .map(|r| clean_tsv(r))
                .filter(|r| !r.is_empty())
                .collect::<Vec<_>>()
                .join("|");
            let drops = m
                .drops
                .iter()
                .map(|d| {
                    format!(
                        "{};{};{};{}",
                        d.item_id,
                        clean_tsv(&d.item_name),
                        clean_tsv(&d.stats_summary),
                        d.npc_price
                    )
                })
                .collect::<Vec<_>>()
                .join("|");
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                clean_tsv(&m.name),
                m.avatar_id,
                m.level,
                m.temperament.as_u8(),
                regions,
                drops
            ));
        }
        lines.join("\n")
    }

    pub fn save(&self) {
        self.db.with_conn(|conn| {
            let Ok(tx) = conn.transaction() else {
                return;
            };
            if tx.execute("DELETE FROM bestiary_mobs", []).is_err() {
                return;
            }
            {
                let Ok(mut mob_stmt) = tx.prepare(
                    "INSERT OR REPLACE INTO bestiary_mobs
                     (variant_key, name, avatar_id, level, temperament, regions)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                ) else {
                    return;
                };
                let Ok(mut drop_stmt) = tx.prepare(
                    "INSERT OR REPLACE INTO bestiary_drops
                     (variant_key, item_id, item_name, stats_summary, npc_price)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                ) else {
                    return;
                };
                for (variant_key, m) in &self.mobs {
                    let regions = m
                        .regions
                        .iter()
                        .map(|r| r.trim())
                        .filter(|r| !r.is_empty())
                        .collect::<Vec<_>>()
                        .join("|");
                    let _ = mob_stmt.execute(params![
                        variant_key,
                        m.name,
                        m.avatar_id,
                        m.level,
                        m.temperament.as_u8() as i64,
                        regions,
                    ]);
                    for d in &m.drops {
                        let _ = drop_stmt.execute(params![
                            variant_key,
                            d.item_id,
                            d.item_name,
                            d.stats_summary,
                            d.npc_price as i64,
                        ]);
                    }
                }
            }
            let _ = tx.commit();
        });
    }
}

// ── HTML Parsing (`darkswords.net/library/npc`) ────────────────────────────

use crate::web_market::strip_tags;

fn extract_int_after(haystack: &str, needle: &str) -> Option<i32> {
    let pos = haystack.find(needle)? + needle.len();
    let rest = &haystack[pos..];
    let digits: String = rest
        .chars()
        .skip_while(|c| c.is_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<i32>().ok()
}

/// Parse one page of `darkswords.net/library/npc` HTML.
/// Returns `(total_found_count, parsed_mobs_on_page)`.
pub fn parse_npc_page(html: &str) -> (usize, Vec<BestiaryMob>) {
    let total_found = html
        .find("npc-count")
        .and_then(|pos| extract_int_after(&html[pos..], "Found:"))
        .unwrap_or(0)
        .max(0) as usize;

    let mut mobs = Vec::new();
    for card in html.split("<div class=\"npc-card\">").skip(1) {
        // Bound card to avoid bleeding into sidebar/footer
        let card_end = card
            .find("<p class=\"npc-hr\">")
            .or_else(|| card.find("</main>"))
            .unwrap_or(card.len());
        let block = &card[..card_end];

        let avatar_id = extract_int_after(block, "/darkswords/avatars/").unwrap_or(0);

        let temperament = if block.contains("harakter-2") {
            MobTemperament::Hostile
        } else if block.contains("harakter-1") {
            MobTemperament::Aggressive
        } else {
            MobTemperament::Passive
        };

        let name = block
            .find("npc-name")
            .and_then(|pos| {
                let after = &block[pos..];
                let b_start = after.find("<b>")? + 3;
                let rest = &after[b_start..];
                let b_end = rest.find("</b>")?;
                Some(strip_tags(&rest[..b_end]))
            })
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }

        let level = extract_int_after(block, "Level:").unwrap_or(0);

        let mut drops = Vec::new();
        for drop_block in block.split("<div class=\"npc-drop\">").skip(1) {
            let d_end = drop_block.find("</div>\n").or_else(|| drop_block.find("<p>")).unwrap_or(drop_block.len());
            let d_slice = &drop_block[..d_end];
            let item_id = extract_int_after(d_slice, "/darkswords/items/").unwrap_or(0);
            let item_name = d_slice
                .find("<b>")
                .and_then(|s| {
                    let rest = &d_slice[s + 3..];
                    let e = rest.find("</b>")?;
                    Some(strip_tags(&rest[..e]))
                })
                .unwrap_or_default();

            let mut stats_parts = Vec::new();
            let mut npc_price = 0u64;
            if let Some(after_b) = d_slice.find("</b>").map(|i| &d_slice[i + 4..]) {
                let text_end = after_b.find("</div>").unwrap_or(after_b.len());
                for seg in after_b[..text_end].split("<br>") {
                    let line = strip_tags(seg);
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(p_str) = line.strip_prefix("Price:") {
                        let digits: String = p_str
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .collect();
                        npc_price = digits.parse::<u64>().unwrap_or(0);
                    } else {
                        stats_parts.push(line);
                    }
                }
            }
            if !item_name.is_empty() {
                drops.push(BestiaryDrop {
                    item_id,
                    item_name,
                    stats_summary: stats_parts.join(" · "),
                    npc_price,
                });
            }
        }

        let mut regions = Vec::new();
        if let Some(r_pos) = block.find("<b>Region:</b>") {
            let after = &block[r_pos + "<b>Region:</b>".len()..];
            let r_end = after.find("</p>").unwrap_or(after.len());
            let raw_region = strip_tags(&after[..r_end]);
            for part in raw_region.split(',') {
                let cleaned = part.trim();
                if !cleaned.is_empty() && !regions.iter().any(|e: &String| e.eq_ignore_ascii_case(cleaned)) {
                    regions.push(cleaned.to_string());
                }
            }
        }

        mobs.push(BestiaryMob {
            name,
            avatar_id,
            level,
            temperament,
            regions,
            drops,
        });
    }

    (total_found, mobs)
}

/// Sync the entire official DarkSwords bestiary (~25 pages, 487 monsters) in a background thread.
pub fn spawn_full_sync(tx: Sender<BestiarySyncMsg>) {
    std::thread::spawn(move || {
        let first_path = "/library/npc?search=1&max=10000&page=1";
        let first_html = match http_get_https("darkswords.net", first_path) {
            Ok(h) => h,
            Err(e) => {
                let _ = tx.send(BestiarySyncMsg::Error(e));
                return;
            }
        };

        let (total_found, first_mobs) = parse_npc_page(&first_html);
        let per_page = first_mobs.len().max(20);
        let total_pages = if total_found > 0 {
            total_found.div_ceil(per_page)
        } else {
            1
        };
        let mut total_mobs = first_mobs.len();
        if tx
            .send(BestiarySyncMsg::Page {
                done_pages: 1,
                total_pages,
                mobs: first_mobs,
            })
            .is_err()
        {
            return;
        }

        for page in 2..=total_pages {
            std::thread::sleep(Duration::from_millis(90));
            let path = format!("/library/npc?search=1&max=10000&page={page}");
            match http_get_https("darkswords.net", &path) {
                Ok(html) => {
                    let (_, mobs) = parse_npc_page(&html);
                    total_mobs += mobs.len();
                    if tx
                        .send(BestiarySyncMsg::Page {
                            done_pages: page,
                            total_pages,
                            mobs,
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                Err(_) => {
                    // Skip transient page failure and keep going
                }
            }
        }

        let _ = tx.send(BestiarySyncMsg::Finished { total_mobs });
    });
}

/// Look up a single mob by name on `darkswords.net/library/npc`.
pub fn spawn_single_lookup(mob_name: String, tx: Sender<BestiarySyncMsg>) {
    std::thread::spawn(move || {
        let path = format!("/library/npc?search=1&sword={}", url_encode(&mob_name));
        match http_get_https("darkswords.net", &path) {
            Ok(html) => {
                let (_, mobs) = parse_npc_page(&html);
                let _ = tx.send(BestiarySyncMsg::SingleResult(mobs));
            }
            Err(e) => {
                let _ = tx.send(BestiarySyncMsg::Error(e));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_npc_cards_and_temperaments() {
        let sample = r#"
            <p class="npc-count">Found: 487</p>
            <div class="npc-card">
                <img class="npc-avatar" src="https://flow.darkswords.net/darkswords/avatars/238.jpg" alt="" width="75" height="100">
                <div class="npc-body">
                    <p class="npc-name harakter-0"><b>Alchemist</b></p>
                    <p>Level: 17</p>
                    <p><b>Drop:</b></p>
                    <div class="npc-drop">
                        <img src="https://flow.darkswords.net/darkswords/items/530.gif" alt="" width="75" height="75">
                        <div><b>Hooligans Chain</b><br>Armor: 3<br>Min level: 15<br>Price: 460</div>
                    </div>
                    <div class="npc-drop">
                        <img src="https://flow.darkswords.net/darkswords/items/441.gif" alt="" width="75" height="75">
                        <div><b>Hooligans Staff</b><br>Damage: 8/10<br>Hit chance: 7<br>Min level: 15<br>Price: 900</div>
                    </div>
                    <p><b>Region:</b> New Arkijah Town</p>
                </div>
            </div>
            <p class="npc-hr"><img src="https://darkswords.net/img/hr.jpg" alt=""></p>
            <div class="npc-card">
                <img class="npc-avatar" src="https://flow.darkswords.net/darkswords/avatars/149.jpg" alt="" width="75" height="100">
                <div class="npc-body">
                    <p class="npc-name harakter-2"><b>Beaver Mutant</b></p>
                    <p>Level: 175</p>
                    <p><b>Region:</b> Lake of Sorrow</p>
                </div>
            </div>
            <p class="npc-hr"><img src="https://darkswords.net/img/hr.jpg" alt=""></p>
        "#;

        let (found, mobs) = parse_npc_page(sample);
        assert_eq!(found, 487);
        assert_eq!(mobs.len(), 2);

        let alch = &mobs[0];
        assert_eq!(alch.name, "Alchemist");
        assert_eq!(alch.avatar_id, 238);
        assert_eq!(alch.level, 17);
        assert_eq!(alch.temperament, MobTemperament::Passive);
        assert_eq!(alch.regions, vec!["New Arkijah Town"]);
        assert_eq!(alch.drops.len(), 2);
        assert_eq!(alch.drops[0].item_id, 530);
        assert_eq!(alch.drops[0].item_name, "Hooligans Chain");
        assert_eq!(alch.drops[0].npc_price, 460);
        assert!(alch.drops[0].stats_summary.contains("Armor: 3"));
        assert_eq!(alch.drops[1].item_id, 441);
        assert_eq!(alch.drops[1].npc_price, 900);

        let bm = &mobs[1];
        assert_eq!(bm.name, "Beaver Mutant");
        assert_eq!(bm.avatar_id, 149);
        assert_eq!(bm.level, 175);
        assert_eq!(bm.temperament, MobTemperament::Hostile);
        assert!(bm.drops.is_empty());
    }

    #[test]
    fn sqlite_round_trip_preserves_mobs_and_drops() {
        let handle = TrackerDb::open_in_memory();
        let mut db = BestiaryDb::load(handle.clone());
        db.merge_batch(vec![BestiaryMob {
            name: "Alchemist".into(),
            avatar_id: 238,
            level: 17,
            temperament: MobTemperament::Aggressive,
            regions: vec!["New Arkijah Town".into()],
            drops: vec![BestiaryDrop {
                item_id: 530,
                item_name: "Hooligans Chain".into(),
                stats_summary: "Armor: 3 · Min level: 15".into(),
                npc_price: 460,
            }],
        }]);
        db.save();

        let db2 = BestiaryDb::load(handle);
        let m = db2.get("Alchemist").expect("Alchemist should round-trip");
        assert_eq!(m.avatar_id, 238);
        assert_eq!(m.level, 17);
        assert_eq!(m.temperament, MobTemperament::Aggressive);
        assert_eq!(m.regions, vec!["New Arkijah Town"]);
        assert_eq!(m.drops.len(), 1);
        assert_eq!(m.drops[0].item_id, 530);
        assert_eq!(m.drops[0].npc_price, 460);
    }

    #[test]
    fn tsv_round_trip_preserves_mobs_and_drops() {
        let mut db = BestiaryDb::load(TrackerDb::open_in_memory());
        db.merge_batch(vec![BestiaryMob {
            name: "Alchemist".into(),
            avatar_id: 238,
            level: 17,
            temperament: MobTemperament::Aggressive,
            regions: vec!["New Arkijah Town".into()],
            drops: vec![BestiaryDrop {
                item_id: 530,
                item_name: "Hooligans Chain".into(),
                stats_summary: "Armor: 3 · Min level: 15".into(),
                npc_price: 460,
            }],
        }]);

        let tsv = db.to_tsv_string();
        let mut db2 = BestiaryDb::load(TrackerDb::open_in_memory());
        db2.load_from_tsv_str(&tsv);

        let m = db2.get("Alchemist").expect("Alchemist should round-trip");
        assert_eq!(m.avatar_id, 238);
        assert_eq!(m.level, 17);
        assert_eq!(m.temperament, MobTemperament::Aggressive);
        assert_eq!(m.regions, vec!["New Arkijah Town"]);
        assert_eq!(m.drops.len(), 1);
        assert_eq!(m.drops[0].item_id, 530);
        assert_eq!(m.drops[0].npc_price, 460);
    }
}
