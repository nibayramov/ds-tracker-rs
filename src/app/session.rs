//! Live session telemetry engine: tracks XP/hr, Gold/hr, cumulative gains,
//! 1-second HP%/MP% combat vitals timeline, per-zone stats, and live drops.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use crate::reader::GameSnapshot;

/// Maximum 5-second performance samples retained (~1 hour of session history).
const MAX_PERF_SAMPLES: usize = 720;
/// Maximum 1-second vitals samples retained (2 minutes of live combat history).
const MAX_VITALS_SAMPLES: usize = 120;
/// Maximum recent drops kept in the session feed.
const MAX_SESSION_DROPS: usize = 60;
/// Minimum interval between performance chart samples.
const PERF_SAMPLE_SECS: f32 = 5.0;
/// Minimum interval between vitals timeline samples.
const VITALS_SAMPLE_SECS: f32 = 1.0;

#[derive(Clone, Debug)]
pub struct SessionSample {
    /// Seconds elapsed since session start.
    pub elapsed_secs: f32,
    /// Cumulative XP gained this session.
    pub total_xp: u64,
    /// Cumulative net gold delta (pocket + bank) this session.
    pub net_gold: i64,
    /// Rolling/session XP per hour at this sample.
    pub xp_per_hr: f64,
    /// Rolling/session net gold per hour at this sample.
    pub gold_per_hr: f64,
}

#[derive(Clone, Debug)]
pub struct VitalsSample {
    pub elapsed_secs: f32,
    pub hp_pct: f32,
    pub mp_pct: f32,
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_mp: i32,
    pub max_mp: i32,
}

#[derive(Clone, Debug)]
pub struct SessionDrop {
    pub elapsed_secs: f32,
    pub mob_name: String,
    pub item_id: i32,
    pub item_name: String,
    pub qty: u32,
    pub est_unit_value: u64,
}

impl SessionDrop {
    pub fn total_value(&self) -> u64 {
        self.est_unit_value.saturating_mul(self.qty as u64)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ZoneSessionStats {
    pub region: String,
    pub xp_gained: u64,
    pub gold_delta: i64,
    pub drops: u32,
    pub secs_spent: f32,
}

impl ZoneSessionStats {
    pub fn xp_per_hr(&self) -> f64 {
        if self.secs_spent < 1.0 {
            0.0
        } else {
            self.xp_gained as f64 * 3600.0 / self.secs_spent as f64
        }
    }
}

pub struct SessionTracker {
    pub character_name: String,
    pub started_at: Instant,
    /// Optional synthetic elapsed offset (used in demo mode so elapsed time is > 0).
    demo_elapsed_offset: f32,
    last_update_at: Option<Instant>,
    last_perf_sample_secs: f32,
    last_vitals_sample_secs: f32,

    // Baseline / previous snapshot values for delta calculation
    initialized: bool,
    prev_level: i32,
    prev_exp_cur: u64,
    prev_exp_max: u64,
    start_total_gold: u64,
    prev_total_gold: u64,

    // Cumulative counters
    pub total_xp_gained: u64,
    pub net_gold_delta: i64,
    pub rooms_visited: u32,
    pub est_kills: u32,
    pub total_drop_count: u32,
    pub total_drop_value: u64,

    // Time-series ring buffers
    pub perf_samples: VecDeque<SessionSample>,
    pub vitals_samples: VecDeque<VitalsSample>,
    pub drops: VecDeque<SessionDrop>,
    pub zones: HashMap<String, ZoneSessionStats>,
    /// Monotonic generation counters bumped only when samples change.
    pub perf_gen: u64,
    pub vitals_gen: u64,
}

impl Default for SessionTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionTracker {
    pub fn new() -> Self {
        Self {
            character_name: String::new(),
            started_at: Instant::now(),
            demo_elapsed_offset: 0.0,
            last_update_at: None,
            last_perf_sample_secs: -PERF_SAMPLE_SECS,
            last_vitals_sample_secs: -VITALS_SAMPLE_SECS,
            initialized: false,
            prev_level: 0,
            prev_exp_cur: 0,
            prev_exp_max: 0,
            start_total_gold: 0,
            prev_total_gold: 0,
            total_xp_gained: 0,
            net_gold_delta: 0,
            rooms_visited: 0,
            est_kills: 0,
            total_drop_count: 0,
            total_drop_value: 0,
            perf_samples: VecDeque::with_capacity(MAX_PERF_SAMPLES),
            vitals_samples: VecDeque::with_capacity(MAX_VITALS_SAMPLES),
            drops: VecDeque::with_capacity(MAX_SESSION_DROPS),
            zones: HashMap::new(),
            perf_gen: 0,
            vitals_gen: 0,
        }
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32() + self.demo_elapsed_offset
    }

    pub fn reset(&mut self, snap: Option<&GameSnapshot>) {
        let now = Instant::now();
        self.started_at = now;
        self.demo_elapsed_offset = 0.0;
        self.last_update_at = None;
        self.last_perf_sample_secs = -PERF_SAMPLE_SECS;
        self.last_vitals_sample_secs = -VITALS_SAMPLE_SECS;
        self.initialized = false;
        self.total_xp_gained = 0;
        self.net_gold_delta = 0;
        self.rooms_visited = 0;
        self.est_kills = 0;
        self.total_drop_count = 0;
        self.total_drop_value = 0;
        self.perf_samples.clear();
        self.vitals_samples.clear();
        self.drops.clear();
        self.zones.clear();
        self.perf_gen = self.perf_gen.wrapping_add(1);
        self.vitals_gen = self.vitals_gen.wrapping_add(1);

        if let Some(s) = snap {
            self.init_from_snapshot(s, now);
        }
    }

    fn effective_exp(snap: &GameSnapshot) -> (u64, u64) {
        if snap.vitals.exp_max > 0 {
            (snap.vitals.exp_cur, snap.vitals.exp_max)
        } else {
            (snap.experience.max(0) as u64, 0)
        }
    }

    fn total_gold(snap: &GameSnapshot) -> u64 {
        snap.gold.saturating_add(snap.bank_gold)
    }

    fn region_key(snap: &GameSnapshot) -> &str {
        if !snap.location.region.is_empty() {
            &snap.location.region
        } else if !snap.location.location_name.is_empty() {
            &snap.location.location_name
        } else {
            "Unknown"
        }
    }

    fn init_from_snapshot(&mut self, snap: &GameSnapshot, now: Instant) {
        let (exp_cur, exp_max) = Self::effective_exp(snap);
        let tg = Self::total_gold(snap);
        self.character_name = snap.name.clone();
        self.started_at = now;
        self.last_update_at = Some(now);
        self.initialized = true;
        self.prev_level = snap.level;
        self.prev_exp_cur = exp_cur;
        self.prev_exp_max = exp_max;
        self.start_total_gold = tg;
        self.prev_total_gold = tg;
        self.last_perf_sample_secs = 0.0;
        self.last_vitals_sample_secs = 0.0;

        self.perf_samples.push_back(SessionSample {
            elapsed_secs: 0.0,
            total_xp: 0,
            net_gold: 0,
            xp_per_hr: 0.0,
            gold_per_hr: 0.0,
        });
        self.perf_gen = self.perf_gen.wrapping_add(1);
        self.push_vitals_sample(snap, 0.0);
    }

    /// Feed a live snapshot from `poll.rs`.
    pub fn update(&mut self, snap: &GameSnapshot, moved: bool) {
        self.update_at(snap, moved, Instant::now());
    }

    /// Deterministic update entrypoint (also used by unit tests).
    pub fn update_at(&mut self, snap: &GameSnapshot, moved: bool, now: Instant) {
        if !self.initialized
            || (!snap.name.is_empty()
                && !self.character_name.is_empty()
                && snap.name != self.character_name)
        {
            self.reset(Some(snap));
            self.started_at = now;
            self.last_update_at = Some(now);
            return;
        }

        let dt = self
            .last_update_at
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.0)
            .clamp(0.0, 10.0);
        self.last_update_at = Some(now);

        let elapsed =
            now.saturating_duration_since(self.started_at).as_secs_f32() + self.demo_elapsed_offset;

        // 1. XP delta (handles level-up XP bar wrap-around cleanly)
        let (exp_cur, exp_max) = Self::effective_exp(snap);
        let xp_delta: u64 = if snap.level > self.prev_level && self.prev_exp_max > 0 {
            let to_cap = self.prev_exp_max.saturating_sub(self.prev_exp_cur);
            to_cap.saturating_add(exp_cur)
        } else if exp_cur >= self.prev_exp_cur {
            exp_cur - self.prev_exp_cur
        } else {
            0
        };

        if xp_delta > 0 {
            self.total_xp_gained = self.total_xp_gained.saturating_add(xp_delta);
            self.est_kills = self.est_kills.saturating_add(1);
        }
        self.prev_level = snap.level;
        self.prev_exp_cur = exp_cur;
        if exp_max > 0 {
            self.prev_exp_max = exp_max;
        }

        // 2. Net gold delta (pocket + bank so banking doesn't look like a loss)
        let tg = Self::total_gold(snap);
        let gold_step = tg as i64 - self.prev_total_gold as i64;
        self.net_gold_delta = tg as i64 - self.start_total_gold as i64;
        self.prev_total_gold = tg;

        // 3. Rooms visited
        if moved {
            self.rooms_visited = self.rooms_visited.saturating_add(1);
        }

        // 4. Zone attribution (zero-allocation fast path for known zones)
        let region = Self::region_key(snap);
        if let Some(z) = self.zones.get_mut(region) {
            z.secs_spent += dt;
            z.xp_gained = z.xp_gained.saturating_add(xp_delta);
            z.gold_delta += gold_step;
        } else {
            self.zones.insert(
                region.to_string(),
                ZoneSessionStats {
                    region: region.to_string(),
                    xp_gained: xp_delta,
                    gold_delta: gold_step,
                    drops: 0,
                    secs_spent: dt,
                },
            );
        }

        // 5. Periodic performance sample (every 5s)
        if elapsed - self.last_perf_sample_secs >= PERF_SAMPLE_SECS {
            self.last_perf_sample_secs = elapsed;
            let (xp_hr, gold_hr) = self.compute_rates_at(elapsed);
            if self.perf_samples.len() >= MAX_PERF_SAMPLES {
                self.perf_samples.pop_front();
            }
            self.perf_samples.push_back(SessionSample {
                elapsed_secs: elapsed,
                total_xp: self.total_xp_gained,
                net_gold: self.net_gold_delta,
                xp_per_hr: xp_hr,
                gold_per_hr: gold_hr,
            });
            self.perf_gen = self.perf_gen.wrapping_add(1);
        }

        // 6. Periodic vitals sample (every 1s)
        if elapsed - self.last_vitals_sample_secs >= VITALS_SAMPLE_SECS {
            self.last_vitals_sample_secs = elapsed;
            self.push_vitals_sample(snap, elapsed);
        }
    }

    fn push_vitals_sample(&mut self, snap: &GameSnapshot, elapsed: f32) {
        let max_hp = snap.vitals.max_hp.max(snap.stats.hp_total).max(1);
        let cur_hp = if snap.vitals.max_hp > 0 {
            snap.vitals.cur_hp.clamp(0, max_hp)
        } else {
            max_hp
        };
        let max_mp = snap.vitals.max_mp.max(snap.stats.mp_total).max(1);
        let cur_mp = if snap.vitals.max_mp > 0 {
            snap.vitals.cur_mp.clamp(0, max_mp)
        } else {
            max_mp
        };
        let hp_pct = (cur_hp as f32 / max_hp as f32 * 100.0).clamp(0.0, 100.0);
        let mp_pct = (cur_mp as f32 / max_mp as f32 * 100.0).clamp(0.0, 100.0);

        if self.vitals_samples.len() >= MAX_VITALS_SAMPLES {
            self.vitals_samples.pop_front();
        }
        self.vitals_samples.push_back(VitalsSample {
            elapsed_secs: elapsed,
            hp_pct,
            mp_pct,
            cur_hp,
            max_hp,
            cur_mp,
            max_mp,
        });
        self.vitals_gen = self.vitals_gen.wrapping_add(1);
    }

    pub fn record_drop(
        &mut self,
        mob_name: &str,
        item_id: i32,
        item_name: &str,
        qty: u32,
        est_unit_value: u64,
        region: &str,
    ) {
        let elapsed = self.elapsed_secs();
        let val = est_unit_value.saturating_mul(qty as u64);
        self.total_drop_count = self.total_drop_count.saturating_add(qty);
        self.total_drop_value = self.total_drop_value.saturating_add(val);

        if !region.is_empty() {
            let z = self
                .zones
                .entry(region.to_string())
                .or_insert_with(|| ZoneSessionStats {
                    region: region.to_string(),
                    ..Default::default()
                });
            z.drops = z.drops.saturating_add(qty);
        }

        if self.drops.len() >= MAX_SESSION_DROPS {
            self.drops.pop_back();
        }
        self.drops.push_front(SessionDrop {
            elapsed_secs: elapsed,
            mob_name: mob_name.to_string(),
            item_id,
            item_name: item_name.to_string(),
            qty,
            est_unit_value,
        });
    }

    pub fn compute_rates_at(&self, elapsed_secs: f32) -> (f64, f64) {
        if elapsed_secs < 1.0 {
            return (0.0, 0.0);
        }
        let hrs = elapsed_secs as f64 / 3600.0;
        (
            self.total_xp_gained as f64 / hrs,
            self.net_gold_delta as f64 / hrs,
        )
    }

    pub fn xp_per_hr(&self) -> f64 {
        self.compute_rates_at(self.elapsed_secs()).0
    }

    pub fn gold_per_hr(&self) -> f64 {
        self.compute_rates_at(self.elapsed_secs()).1
    }

    /// Estimated seconds until next level based on current XP/hr and XP bar.
    pub fn eta_to_level_secs(&self, snap: &GameSnapshot) -> Option<u64> {
        let xp_hr = self.xp_per_hr();
        if xp_hr < 1.0 || snap.vitals.exp_max == 0 || snap.vitals.exp_cur >= snap.vitals.exp_max {
            return None;
        }
        let rem = snap.vitals.exp_max - snap.vitals.exp_cur;
        let secs = (rem as f64 / xp_hr * 3600.0).round();
        if secs.is_finite() && secs >= 1.0 && secs < 365.0 * 86400.0 {
            Some(secs as u64)
        } else {
            None
        }
    }

    /// Zones sorted by XP gained descending (then time spent descending).
    pub fn top_zones(&self) -> Vec<&ZoneSessionStats> {
        let mut list: Vec<&ZoneSessionStats> = self.zones.values().collect();
        list.sort_by(|a, b| {
            b.xp_gained
                .cmp(&a.xp_gained)
                .then_with(|| b.secs_spent.total_cmp(&a.secs_spent))
        });
        list
    }

    /// Populate realistic 25-minute session curves for `DS_TRACKER_DEMO=1`.
    pub fn seed_demo(&mut self, snap: &GameSnapshot) {
        self.reset(Some(snap));
        self.perf_samples.clear();
        self.vitals_samples.clear();
        self.zones.clear();
        self.drops.clear();

        let total_secs: f32 = 25.0 * 60.0; // 25 minutes
        self.demo_elapsed_offset = total_secs;
        self.started_at = Instant::now();
        self.last_perf_sample_secs = total_secs;
        self.last_vitals_sample_secs = total_secs;

        let mut cum_xp: u64 = 0;
        let mut cum_gold: i64 = 0;
        let steps = 150; // every 10s for 25m
        for i in 0..=steps {
            let t = (i as f32 / steps as f32) * total_secs;
            let wave = (i as f32 * 0.19).sin() * 0.25 + (i as f32 * 0.07).cos() * 0.15;
            let step_xp = if i == 0 {
                0
            } else {
                (440.0 * (1.0 + wave)).max(120.0) as u64
            };
            let step_gold = if i == 0 {
                0
            } else if i % 23 == 0 {
                -2_400 // potion restock dip
            } else {
                (290.0 * (1.0 + wave * 0.8)).max(60.0) as i64
            };
            cum_xp += step_xp;
            cum_gold += step_gold;
            let hrs = (t.max(10.0) as f64) / 3600.0;
            self.perf_samples.push_back(SessionSample {
                elapsed_secs: t,
                total_xp: cum_xp,
                net_gold: cum_gold,
                xp_per_hr: if i == 0 { 0.0 } else { cum_xp as f64 / hrs },
                gold_per_hr: if i == 0 { 0.0 } else { cum_gold as f64 / hrs },
            });
        }

        self.total_xp_gained = cum_xp;
        self.net_gold_delta = cum_gold;
        self.rooms_visited = 48;
        self.est_kills = 64;

        // 2-minute live HP/MP combat timeline (120 samples at 1s)
        let max_hp = snap.vitals.max_hp.max(412);
        let max_mp = snap.vitals.max_mp.max(96);
        for i in 0..120 {
            let t = total_secs - 119.0 + i as f32;
            let fight = ((i as f32 * 0.22).sin() * 14.0 + (i as f32 * 0.51).cos() * 8.0).min(0.0);
            let hp_pct = (94.0 + fight).clamp(48.0, 100.0);
            let mp_pct = (88.0 - (i % 35) as f32 * 0.85 + (i as f32 * 0.15).sin() * 5.0)
                .clamp(38.0, 100.0);
            self.vitals_samples.push_back(VitalsSample {
                elapsed_secs: t,
                hp_pct,
                mp_pct,
                cur_hp: (max_hp as f32 * hp_pct / 100.0).round() as i32,
                max_hp,
                cur_mp: (max_mp as f32 * mp_pct / 100.0).round() as i32,
                max_mp,
            });
        }

        // Zones
        self.zones.insert(
            "Elderwood Forest".into(),
            ZoneSessionStats {
                region: "Elderwood Forest".into(),
                xp_gained: (cum_xp as f64 * 0.62) as u64,
                gold_delta: (cum_gold as f64 * 0.58) as i64,
                drops: 7,
                secs_spent: 840.0,
            },
        );
        self.zones.insert(
            "Misty Hollow".into(),
            ZoneSessionStats {
                region: "Misty Hollow".into(),
                xp_gained: (cum_xp as f64 * 0.27) as u64,
                gold_delta: (cum_gold as f64 * 0.30) as i64,
                drops: 4,
                secs_spent: 450.0,
            },
        );
        self.zones.insert(
            "Sylvaran Outskirts".into(),
            ZoneSessionStats {
                region: "Sylvaran Outskirts".into(),
                xp_gained: (cum_xp as f64 * 0.11) as u64,
                gold_delta: (cum_gold as f64 * 0.12) as i64,
                drops: 1,
                secs_spent: 210.0,
            },
        );

        // Recent drops
        let demo_drops = [
            (total_secs - 45.0, "Gloomfang Wolf", 2001, "Moonleaf Herb", 2, 1850),
            (total_secs - 190.0, "Briar Stalker", 2002, "Shadow Pelt", 1, 6400),
            (total_secs - 420.0, "Gloomfang Wolf", 2003, "Silver Fang", 3, 1200),
            (total_secs - 780.0, "Hollow Sentinel", 2004, "Runed Shard", 1, 14500),
            (total_secs - 1120.0, "Briar Stalker", 2005, "Minor Healing Potion", 2, 450),
        ];
        for (t, mob, iid, name, qty, unit_val) in demo_drops {
            self.total_drop_count += qty;
            self.total_drop_value += unit_val * qty as u64;
            self.drops.push_back(SessionDrop {
                elapsed_secs: t,
                mob_name: mob.into(),
                item_id: iid,
                item_name: name.into(),
                qty,
                est_unit_value: unit_val,
            });
        }
        self.perf_gen = self.perf_gen.wrapping_add(1);
        self.vitals_gen = self.vitals_gen.wrapping_add(1);
    }
}

/// Format seconds into `24m 15s` or `1h 12m`.
pub fn format_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

/// Compact human-readable number (`12.4k`, `1.2M`, `-8.5k`).
pub fn format_compact(val: f64) -> String {
    let sign = if val < 0.0 { "-" } else { "" };
    let a = val.abs();
    if a >= 1_000_000.0 {
        format!("{sign}{:.2}M", a / 1_000_000.0)
    } else if a >= 10_000.0 {
        format!("{sign}{:.1}k", a / 1_000.0)
    } else if a >= 1_000.0 {
        format!("{sign}{:.2}k", a / 1_000.0)
    } else {
        format!("{sign}{:.0}", a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use crate::reader::{LocationInfo, VitalsInfo};

    fn mock_snap(name: &str, level: i32, exp_cur: u64, exp_max: u64, gold: u64, bank: u64) -> GameSnapshot {
        GameSnapshot {
            name: name.into(),
            level,
            experience: exp_cur as i32,
            gold,
            bank_gold: bank,
            location: LocationInfo {
                region: "Elderwood".into(),
                location_name: "Glade".into(),
                ..Default::default()
            },
            vitals: VitalsInfo {
                cur_hp: 300,
                max_hp: 400,
                cur_mp: 50,
                max_mp: 100,
                exp_cur,
                exp_max,
            },
            ..Default::default()
        }
    }

    #[test]
    fn tracks_xp_rates_and_eta() {
        let mut tr = SessionTracker::new();
        let t0 = Instant::now();
        let s0 = mock_snap("Hero", 10, 1000, 5000, 100, 500);
        tr.update_at(&s0, false, t0);

        let s1 = mock_snap("Hero", 10, 2000, 5000, 350, 500);
        tr.update_at(&s1, true, t0 + Duration::from_secs(60));

        assert_eq!(tr.total_xp_gained, 1000);
        assert_eq!(tr.net_gold_delta, 250);
        assert_eq!(tr.rooms_visited, 1);
        assert_eq!(tr.est_kills, 1);

        let (xp_hr, gold_hr) = tr.compute_rates_at(60.0);
        assert!((xp_hr - 60_000.0).abs() < 1.0);
        assert!((gold_hr - 15_000.0).abs() < 1.0);
    }

    #[test]
    fn handles_level_up_wraparound() {
        let mut tr = SessionTracker::new();
        let t0 = Instant::now();
        let s0 = mock_snap("Hero", 10, 4800, 5000, 100, 0);
        tr.update_at(&s0, false, t0);

        // Leveled up to 11, bar wrapped to 300 / 6000
        let s1 = mock_snap("Hero", 11, 300, 6000, 100, 0);
        tr.update_at(&s1, false, t0 + Duration::from_secs(10));

        assert_eq!(tr.total_xp_gained, 500); // (5000 - 4800) + 300
    }

    #[test]
    fn banking_gold_is_zero_net_delta() {
        let mut tr = SessionTracker::new();
        let t0 = Instant::now();
        let s0 = mock_snap("Hero", 10, 1000, 5000, 5000, 1000);
        tr.update_at(&s0, false, t0);

        // Deposited 4000 gold into bank
        let s1 = mock_snap("Hero", 10, 1000, 5000, 1000, 5000);
        tr.update_at(&s1, false, t0 + Duration::from_secs(10));

        assert_eq!(tr.net_gold_delta, 0);
    }

    #[test]
    fn character_switch_resets_session() {
        let mut tr = SessionTracker::new();
        let t0 = Instant::now();
        tr.update_at(&mock_snap("HeroA", 10, 1000, 5000, 100, 0), false, t0);
        tr.update_at(&mock_snap("HeroA", 10, 2000, 5000, 200, 0), false, t0 + Duration::from_secs(10));
        assert_eq!(tr.total_xp_gained, 1000);

        tr.update_at(&mock_snap("HeroB", 20, 500, 9000, 50, 0), false, t0 + Duration::from_secs(20));
        assert_eq!(tr.character_name, "HeroB");
        assert_eq!(tr.total_xp_gained, 0);
        assert_eq!(tr.net_gold_delta, 0);
    }
}
