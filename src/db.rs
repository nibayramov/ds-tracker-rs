//! Unified SQLite persistence layer (`ds_tracker.db`).
//!
//! Stores all tracker data in a single portable SQLite database file next to the
//! executable (overridable via `DS_TRACKER_DB`):
//! - `prices`: scanned player/NPC shop listings (replaces `ds_prices.tsv`)
//! - `locations`, `mobs`, `drops`: tracked world data (replaces `ds_locations.tsv`, `ds_mobs.tsv`, `ds_drops.tsv`)
//! - `bestiary_mobs`, `bestiary_drops`: official bestiary catalog (replaces `ds_bestiary.tsv`)
//! - `settings`: key-value preferences such as `gear_prefs` (replaces `ds_gear_prefs.cfg`)
//! - `item_icons`, `mob_avatars`: cached sprite/portrait BLOBs (replaces `item_icons/` & `mob_avatars/`)
//! - `meta`: schema metadata

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension};


const SCHEMA_VERSION: i32 = 5;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS prices (
    shop_key       TEXT    NOT NULL,
    item_id        INTEGER NOT NULL,
    side           TEXT    NOT NULL,
    timestamp_secs INTEGER NOT NULL,
    shop_id        TEXT    NOT NULL,
    shop_name      TEXT    NOT NULL,
    location       TEXT    NOT NULL,
    location_id    INTEGER NOT NULL DEFAULT 0,
    item_name      TEXT    NOT NULL,
    level          INTEGER NOT NULL DEFAULT 0,
    price          INTEGER NOT NULL,
    qty            INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (shop_key, item_id, side)
);
CREATE INDEX IF NOT EXISTS idx_prices_item_id ON prices(item_id);
DROP INDEX IF EXISTS idx_prices_item_name;

CREATE TABLE IF NOT EXISTS locations (
    location_id   INTEGER PRIMARY KEY,
    location_name TEXT    NOT NULL,
    x             INTEGER NOT NULL DEFAULT 0,
    y             INTEGER NOT NULL DEFAULT 0,
    z             INTEGER NOT NULL DEFAULT 0,
    region        TEXT    NOT NULL DEFAULT '',
    kingdom       TEXT    NOT NULL DEFAULT '',
    world         TEXT    NOT NULL DEFAULT '',
    visits        INTEGER NOT NULL DEFAULT 1,
    last_seen     INTEGER NOT NULL DEFAULT 0,
    marker        INTEGER NOT NULL DEFAULT 0,
    exit_up       INTEGER NOT NULL DEFAULT 0,
    exit_down     INTEGER NOT NULL DEFAULT 0,
    exit_n        INTEGER NOT NULL DEFAULT 0,
    exit_s        INTEGER NOT NULL DEFAULT 0,
    exit_w        INTEGER NOT NULL DEFAULT 0,
    exit_e        INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS mobs (
    mob_name      TEXT    NOT NULL,
    location_id   INTEGER NOT NULL,
    location_name TEXT    NOT NULL DEFAULT '',
    region        TEXT    NOT NULL DEFAULT '',
    seen_count    INTEGER NOT NULL DEFAULT 1,
    last_seen     INTEGER NOT NULL DEFAULT 0,
    min_level     INTEGER NOT NULL DEFAULT 0,
    max_level     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (mob_name, location_id)
);

CREATE TABLE IF NOT EXISTS drops (
    mob_name   TEXT    NOT NULL,
    item_id    INTEGER NOT NULL,
    item_name  TEXT    NOT NULL DEFAULT '',
    region     TEXT    NOT NULL DEFAULT '',
    craft_use  TEXT    NOT NULL DEFAULT '',
    count      INTEGER NOT NULL DEFAULT 0,
    source     TEXT    NOT NULL DEFAULT 'Codex',
    last_seen  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (mob_name, item_id)
);

CREATE TABLE IF NOT EXISTS bestiary_mobs (
    variant_key TEXT    PRIMARY KEY,
    name        TEXT    NOT NULL,
    avatar_id   INTEGER NOT NULL DEFAULT 0,
    level       INTEGER NOT NULL DEFAULT 0,
    temperament INTEGER NOT NULL DEFAULT 0,
    regions     TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS bestiary_drops (
    variant_key   TEXT    NOT NULL,
    item_id       INTEGER NOT NULL,
    item_name     TEXT    NOT NULL,
    stats_summary TEXT    NOT NULL DEFAULT '',
    npc_price     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (variant_key, item_id, item_name),
    FOREIGN KEY (variant_key) REFERENCES bestiary_mobs(variant_key) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_bestiary_drops_item_id ON bestiary_drops(item_id);
CREATE INDEX IF NOT EXISTS idx_bestiary_drops_lname ON bestiary_drops(LOWER(item_name));

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS item_icons (
    item_id    INTEGER PRIMARY KEY,
    image_data BLOB    NOT NULL
);

CREATE TABLE IF NOT EXISTS mob_avatars (
    cache_key  TEXT PRIMARY KEY,
    image_data BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS guild_catalog (
    guild_id    INTEGER PRIMARY KEY,
    name        TEXT    NOT NULL,
    parent_id   INTEGER NOT NULL DEFAULT 0,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    kind        INTEGER NOT NULL DEFAULT 0,
    levels_text TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS shop_locations (
    shop_key    TEXT    NOT NULL,
    location_id INTEGER NOT NULL,
    town        TEXT    NOT NULL DEFAULT '',
    PRIMARY KEY (shop_key, location_id)
);

CREATE TABLE IF NOT EXISTS quests (
    quest_id             INTEGER PRIMARY KEY,
    name                 TEXT    NOT NULL,
    quest_type           INTEGER NOT NULL DEFAULT 0,
    status               INTEGER NOT NULL DEFAULT 0,
    current_count        INTEGER NOT NULL DEFAULT 0,
    required_count       INTEGER NOT NULL DEFAULT 0,
    tracked              INTEGER NOT NULL DEFAULT 0,
    target_loc_or_region INTEGER NOT NULL DEFAULT 0,
    description          TEXT    NOT NULL DEFAULT '',
    target_name          TEXT    NOT NULL DEFAULT '',
    reward               TEXT    NOT NULL DEFAULT '',
    display_text         TEXT    NOT NULL DEFAULT '',
    user_pinned          INTEGER NOT NULL DEFAULT 0,
    user_notes           TEXT    NOT NULL DEFAULT '',
    last_seen            INTEGER NOT NULL DEFAULT 0
);
"#;

#[derive(Clone, Debug, Default)]
pub struct CachedGuild {
    pub id: i32,
    pub name: String,
    pub parent_id: Option<i32>,
    pub sort_order: i32,
    pub kind: u8,
    pub level_descs: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CachedQuest {
    pub quest_id: i32,
    pub name: String,
    pub quest_type: i32,
    pub status: i32,
    pub current_count: i32,
    pub required_count: i32,
    pub tracked: bool,
    pub target_loc_or_region: i32,
    pub description: String,
    pub target_name: String,
    pub reward: String,
    pub display_text: String,
    pub user_pinned: bool,
    pub user_notes: String,
    pub last_seen: i64,
}

#[derive(Clone)]
pub struct TrackerDb {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_db_path() -> PathBuf {
    if let Some(env_path) = std::env::var_os("DS_TRACKER_DB") {
        if !env_path.is_empty() {
            return PathBuf::from(env_path);
        }
    }
    exe_dir().join("ds_tracker.db")
}

impl TrackerDb {
    /// Open the default on-disk database (`DS_TRACKER_DB` or `<exe_dir>/ds_tracker.db`),
    /// falling back to an in-memory database if the disk path cannot be opened.
    pub fn open_default() -> Self {
        let path = default_db_path();
        Self::open_at(path).unwrap_or_else(|_| Self::open_in_memory())
    }

    /// Open (or create) a database at `path`, initialize schema, and run one-time
    /// legacy file migration from `path.parent()` if not yet performed.
    pub fn open_at(path: PathBuf) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(&path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
        })
    }

    /// Create an isolated in-memory database (for unit tests).
    #[allow(dead_code)]
    pub fn open_in_memory() -> Self {
        let conn = Connection::open_in_memory().expect("open in-memory sqlite");
        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
        init_schema(&conn).expect("init in-memory schema");
        Self {
            conn: Arc::new(Mutex::new(conn)),
            path: PathBuf::from(":memory:"),
        }
    }

    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn with_conn<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Connection) -> R,
    {
        let mut guard = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    // ── Settings KV ─────────────────────────────────────────────────────────

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.with_conn(|conn| {
            conn.prepare_cached("SELECT value FROM settings WHERE key = ?1")
                .and_then(|mut st| st.query_row(params![key], |row| row.get::<_, String>(0)))
                .optional()
            .ok()
            .flatten()
        })
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        self.with_conn(|conn| {
            let _ = conn
                .prepare_cached(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                )
                .and_then(|mut st| st.execute(params![key, value]));
        });
    }

    // ── Item Icons BLOB Cache ───────────────────────────────────────────────

    pub fn get_item_icon(&self, item_id: i32) -> Option<Vec<u8>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT image_data FROM item_icons WHERE item_id = ?1",
                params![item_id],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .filter(|b| !b.is_empty())
        })
    }

    #[cfg(test)]
    pub fn put_item_icon(&self, item_id: i32, bytes: &[u8]) {
        if item_id <= 0 || bytes.is_empty() {
            return;
        }
        self.with_conn(|conn| {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO item_icons (item_id, image_data) VALUES (?1, ?2)",
                params![item_id, bytes],
            );
        });
    }

    // ── Mob Avatars BLOB Cache ──────────────────────────────────────────────

    pub fn get_mob_avatar(&self, cache_key: &str) -> Option<Vec<u8>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT image_data FROM mob_avatars WHERE cache_key = ?1",
                params![cache_key],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .filter(|b| !b.is_empty())
        })
    }

    pub fn put_mob_avatar(&self, cache_key: &str, bytes: &[u8]) {
        if cache_key.is_empty() || bytes.is_empty() {
            return;
        }
        self.with_conn(|conn| {
            let _ = conn.execute(
                "INSERT OR REPLACE INTO mob_avatars (cache_key, image_data) VALUES (?1, ?2)",
                params![cache_key, bytes],
            );
        });
    }

    pub fn put_mob_avatar_if_absent(&self, cache_key: &str, bytes: &[u8]) {
        if cache_key.is_empty() || bytes.is_empty() {
            return;
        }
        self.with_conn(|conn| {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO mob_avatars (cache_key, image_data) VALUES (?1, ?2)",
                params![cache_key, bytes],
            );
        });
    }

    // ── Guild Catalog & Level Descriptions Cache ────────────────────────────

    pub fn load_guild_catalog(&self) -> HashMap<i32, CachedGuild> {
        self.with_conn(|conn| {
            let mut out = HashMap::new();
            let Ok(mut stmt) = conn.prepare(
                "SELECT guild_id, name, parent_id, sort_order, kind, levels_text FROM guild_catalog",
            ) else {
                return out;
            };
            let Ok(rows) = stmt.query_map([], |row| {
                let id: i32 = row.get(0)?;
                let name: String = row.get(1)?;
                let pid: i32 = row.get(2)?;
                let sort_order: i32 = row.get(3)?;
                let kind: i32 = row.get(4)?;
                let levels_text: String = row.get(5)?;
                Ok((id, name, pid, sort_order, kind, levels_text))
            }) else {
                return out;
            };
            for r in rows.flatten() {
                let (id, name, pid, sort_order, kind, levels_text) = r;
                let level_descs: Vec<String> = if levels_text.trim().is_empty() {
                    Vec::new()
                } else {
                    levels_text.split('\n').map(|s| s.to_string()).collect()
                };
                out.insert(
                    id,
                    CachedGuild {
                        id,
                        name,
                        parent_id: if pid > 0 { Some(pid) } else { None },
                        sort_order,
                        kind: kind.clamp(0, 255) as u8,
                        level_descs,
                    },
                );
            }
            out
        })
    }

    pub fn upsert_guild_levels(&self, g: &CachedGuild) {
        if g.id <= 0 || g.name.trim().is_empty() {
            return;
        }
        let levels_text = g
            .level_descs
            .iter()
            .map(|s| s.replace('\n', " "))
            .collect::<Vec<_>>()
            .join("\n");
        let pid = g.parent_id.unwrap_or(0);
        self.with_conn(|conn| {
            let _ = conn.execute(
                "INSERT INTO guild_catalog (guild_id, name, parent_id, sort_order, kind, levels_text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(guild_id) DO UPDATE SET
                    name = excluded.name,
                    parent_id = excluded.parent_id,
                    sort_order = excluded.sort_order,
                    kind = excluded.kind,
                    levels_text = CASE WHEN excluded.levels_text != '' THEN excluded.levels_text ELSE guild_catalog.levels_text END",
                params![g.id, g.name, pid, g.sort_order, g.kind as i32, levels_text],
            );
        });
    }

    pub fn load_quests(&self) -> HashMap<i32, CachedQuest> {
        self.with_conn(|c| {
            let mut out = HashMap::new();
            let Ok(mut stmt) = c.prepare(
                "SELECT quest_id, name, quest_type, status, current_count, required_count,
                        tracked, target_loc_or_region, description, target_name, reward,
                        display_text, user_pinned, user_notes, last_seen
                 FROM quests",
            ) else {
                return out;
            };
            let Ok(rows) = stmt.query_map([], |r| {
                Ok(CachedQuest {
                    quest_id: r.get(0)?,
                    name: r.get(1)?,
                    quest_type: r.get(2)?,
                    status: r.get(3)?,
                    current_count: r.get(4)?,
                    required_count: r.get(5)?,
                    tracked: r.get::<_, i32>(6)? != 0,
                    target_loc_or_region: r.get(7)?,
                    description: r.get(8)?,
                    target_name: r.get(9)?,
                    reward: r.get(10)?,
                    display_text: r.get(11)?,
                    user_pinned: r.get::<_, i32>(12)? != 0,
                    user_notes: r.get(13)?,
                    last_seen: r.get(14)?,
                })
            }) else {
                return out;
            };
            for row in rows.flatten() {
                out.insert(row.quest_id, row);
            }
            out
        })
    }

    pub fn upsert_quests(&self, quests: &[CachedQuest]) {
        if quests.is_empty() {
            return;
        }
        self.with_conn(|c| {
            let Ok(tx) = c.unchecked_transaction() else {
                return;
            };
            {
                let Ok(mut stmt) = tx.prepare(
                    "INSERT INTO quests (
                        quest_id, name, quest_type, status, current_count, required_count,
                        tracked, target_loc_or_region, description, target_name, reward,
                        display_text, user_pinned, user_notes, last_seen
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(quest_id) DO UPDATE SET
                        name = excluded.name,
                        quest_type = excluded.quest_type,
                        status = excluded.status,
                        current_count = excluded.current_count,
                        required_count = excluded.required_count,
                        tracked = excluded.tracked,
                        target_loc_or_region = CASE WHEN excluded.target_loc_or_region != 0 THEN excluded.target_loc_or_region ELSE quests.target_loc_or_region END,
                        description = CASE WHEN excluded.description != '' THEN excluded.description ELSE quests.description END,
                        target_name = CASE WHEN excluded.target_name != '' THEN excluded.target_name ELSE quests.target_name END,
                        reward = CASE WHEN excluded.reward != '' THEN excluded.reward ELSE quests.reward END,
                        display_text = CASE WHEN excluded.display_text != '' THEN excluded.display_text ELSE quests.display_text END,
                        last_seen = excluded.last_seen",
                ) else {
                    return;
                };
                for q in quests {
                    let _ = stmt.execute(params![
                        q.quest_id,
                        q.name,
                        q.quest_type,
                        q.status,
                        q.current_count,
                        q.required_count,
                        q.tracked as i32,
                        q.target_loc_or_region,
                        q.description,
                        q.target_name,
                        q.reward,
                        q.display_text,
                        q.user_pinned as i32,
                        q.user_notes,
                        q.last_seen,
                    ]);
                }
            }
            let _ = tx.commit();
        });
    }

    pub fn set_quest_pinned(&self, quest_id: i32, pinned: bool) {
        self.with_conn(|c| {
            let _ = c.execute(
                "UPDATE quests SET user_pinned = ?2 WHERE quest_id = ?1",
                params![quest_id, pinned as i32],
            );
        });
    }

    pub fn set_quest_notes(&self, quest_id: i32, notes: &str) {
        self.with_conn(|c| {
            let _ = c.execute(
                "UPDATE quests SET user_notes = ?2 WHERE quest_id = ?1",
                params![quest_id, notes],
            );
        });
    }
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA_SQL)?;
    let ver: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if ver < 2 {
        let _ = conn.execute(
            "ALTER TABLE locations ADD COLUMN marker INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if ver < 3 {
        let _ = conn.execute(
            "ALTER TABLE locations ADD COLUMN z INTEGER NOT NULL DEFAULT 0",
            [],
        );
    }
    if ver < 5 {
        for col in ["exit_up", "exit_down", "exit_n", "exit_s", "exit_w", "exit_e"] {
            let _ = conn.execute(
                &format!("ALTER TABLE locations ADD COLUMN {col} INTEGER NOT NULL DEFAULT 0"),
                [],
            );
        }
    }
    if ver < SCHEMA_VERSION {
        conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
    }
    Ok(())
}

// ── One-Time Legacy Migration ───────────────────────────────────────────────

pub(crate) fn norm_side(side: &str) -> &'static str {
    if side.eq_ignore_ascii_case("Buy") || side.eq_ignore_ascii_case("Alt") {
        "Buy"
    } else {
        "Sell"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "ds_tracker_db_test_{tag}_{}_{nanos}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn settings_and_blob_roundtrip() {
        let db = TrackerDb::open_in_memory();
        assert_eq!(db.get_setting("gear_prefs"), None);
        db.set_setting("gear_prefs", "content_focus=PvP\n");
        assert_eq!(
            db.get_setting("gear_prefs").as_deref(),
            Some("content_focus=PvP\n")
        );

        assert_eq!(db.get_item_icon(42), None);
        db.put_item_icon(42, &[1, 2, 3, 4]);
        assert_eq!(db.get_item_icon(42), Some(vec![1, 2, 3, 4]));

        assert_eq!(db.get_mob_avatar("id:7"), None);
        db.put_mob_avatar("id:7", &[9, 8, 7]);
        assert_eq!(db.get_mob_avatar("id:7"), Some(vec![9, 8, 7]));
        db.put_mob_avatar_if_absent("id:7", &[1, 1, 1]);
        assert_eq!(db.get_mob_avatar("id:7"), Some(vec![9, 8, 7]));
    }

    #[test]
    fn guild_catalog_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ds_tracker_guild_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = TrackerDb::open_at(dir.join("ds_tracker.db")).unwrap();

        let entry = CachedGuild {
            id: 6,
            name: "School of Defense".into(),
            parent_id: Some(9),
            sort_order: 19,
            kind: 0,
            level_descs: vec![
                "+ 3 AC".into(),
                "+ 3 AC".into(),
                "+ 3 AC  + 1 Sweeping Swing".into(),
            ],
        };
        db.upsert_guild_levels(&entry);
        let loaded = db.load_guild_catalog();
        let got = loaded.get(&6).expect("cached guild should exist");
        assert_eq!(got.name, "School of Defense");
        assert_eq!(got.parent_id, Some(9));
        assert_eq!(got.level_descs.len(), 3);
        assert_eq!(got.level_descs[2], "+ 3 AC  + 1 Sweeping Swing");

        // Upserting with empty level_descs must not wipe existing descriptions
        let empty = CachedGuild {
            level_descs: Vec::new(),
            ..entry.clone()
        };
        db.upsert_guild_levels(&empty);
        let reloaded = db.load_guild_catalog();
        assert_eq!(reloaded.get(&6).unwrap().level_descs.len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quests_cache_preserves_details_and_notes() {
        let db = TrackerDb::open_in_memory();
        let full = CachedQuest {
            quest_id: 356,
            name: "Spirit of Five Spheres (Black)".into(),
            quest_type: 2,
            status: 1,
            current_count: 0,
            required_count: 1,
            tracked: true,
            target_loc_or_region: 525,
            description: "Collect five spheres.".into(),
            target_name: "Sealed Bottle".into(),
            reward: "1 Sphere Spirit Bottle".into(),
            display_text: "Collected 0 of 1".into(),
            user_pinned: false,
            user_notes: String::new(),
            last_seen: 1000,
        };
        db.upsert_quests(&[full.clone()]);
        db.set_quest_pinned(356, true);
        db.set_quest_notes(356, "Talk to Morter");

        // Later poll where details_loaded == false (empty strings) must preserve details, pin, and notes.
        let partial = CachedQuest {
            current_count: 1,
            status: 2,
            description: String::new(),
            target_name: String::new(),
            reward: String::new(),
            display_text: String::new(),
            user_pinned: false,
            user_notes: String::new(),
            last_seen: 2000,
            ..full
        };
        db.upsert_quests(&[partial]);

        let loaded = db.load_quests();
        let got = loaded.get(&356).expect("quest 356 should exist");
        assert_eq!(got.current_count, 1);
        assert_eq!(got.status, 2);
        assert_eq!(got.description, "Collect five spheres.");
        assert_eq!(got.target_name, "Sealed Bottle");
        assert_eq!(got.reward, "1 Sphere Spirit Bottle");
        assert!(got.user_pinned);
        assert_eq!(got.user_notes, "Talk to Morter");
    }
}
