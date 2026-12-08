//! Combat & character telemetry calculations for the Stats tab:
//! - End Damage (normal swing, Dual-Wield round, Backstab burst, Magic, Grindstone/Frenzy)
//! - Effective HP Pool (Base HP + Heroic Shield + Soaking/ABS + Sanctuary + AC/Tumble evasion + Elemental eHP)
//! - Live Affect categorization (timed buffs/potions, superpowers/shields, toggles)
//! - Combat Triggers & Procs with exact/estimated trigger chances & weapon synergy
//! - Bag consumable scanner (potions, grindstones, catalysts, elixirs)

use std::collections::BTreeMap;

use crate::app::tabs::gear::{classify_weapon_kind, WeaponKind};
use crate::combat_log::CombatLog;
use crate::reader::{ActiveAffect, GameSnapshot, InventoryItem};
use crate::skills_db;

/// Interactive "What-If" scenario toggles on the Stats page.
#[derive(Clone, Debug, PartialEq)]
pub struct StatsScenario {
    pub target_level: i32,
    pub target_level_custom: bool,
}

impl Default for StatsScenario {
    fn default() -> Self {
        Self {
            target_level: 0,
            target_level_custom: false,
        }
    }
}

impl StatsScenario {
    pub fn effective_target_level(&self, char_level: i32) -> i32 {
        if self.target_level_custom && self.target_level > 0 {
            self.target_level
        } else {
            char_level.max(1)
        }
    }
}

/// Aggregated special modifiers from equipped gear.
#[derive(Clone, Debug, Default)]
pub struct SpecialStats {
    pub vampire_pct: i32,
    pub reflection_pct: i32,
    pub soaking_pct: i32,
    pub mana_steal_pct: i32,
    pub suppression_pct: i32,
    pub carry_weight: i32,
    pub weapon_count: usize,
    pub has_dagger: bool,
    /// Dagger in the main (right) hand: required by Backstab.
    pub main_dagger: bool,
    pub has_sword: bool,
    pub has_spear: bool,
    pub has_staff: bool,
    pub has_shield: bool,
    pub is_dual_wield: bool,
    pub main_weapon_name: Option<String>,
    pub off_weapon_name: Option<String>,
}

/// Complete offense & end-damage telemetry.
#[derive(Clone, Debug, Default)]
pub struct DamageReport {
    pub raw_min_dam: i32,
    pub raw_max_dam: i32,
    pub inverted_raw: bool,
    pub normal_min: f32,
    pub normal_max: f32,
    pub normal_avg: f32,
    pub dual_wield_offhand_factor: f32,
    /// Normal damage per round. The game's MIN/MAX.DAM already include the off-hand (chat
    /// shows one hit line per round), so the estimate is the swing average; with combat-log
    /// data it is the measured hits per round (riposte and massacre included).
    pub dual_wield_round_avg: f32,
    pub round_measured: bool,
    pub backstab_measured: bool,
    pub backstab_avg: f32,
    pub has_backstab: bool,
    pub backstab_chance_pct: f32,
    pub backstab_min: f32,
    pub backstab_max: f32,
    pub magic_min: f32,
    pub magic_max: f32,
    pub magic_avg: f32,
    pub chth_total: i32,
    pub chtc_total: i32,
    pub hit_chance_est_pct: f32,
    pub vampire_heal_per_hit: f32,
    pub mana_steal_per_hit: f32,
    pub phys_mult: f32,
    pub magic_mult: f32,
}

/// Complete survivability & Effective HP Pool telemetry.
#[derive(Clone, Debug, Default)]
pub struct EffectiveHpReport {
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_mp: i32,
    pub max_mp: i32,
    pub heroic_shield: i32,
    pub raw_pool: i32,
    pub soaking_raw: i32,
    pub soaking_capped: i32,
    /// Защита: flat amount subtracted from every physical hit.
    pub abs_total: i32,
    pub ac_base: i32,
    pub sanctuary_active: bool,
    pub shadowdance_active: bool,
    /// Soaking (Поглощение, cap 60%). ABS is flat and not part of this.
    pub phys_mitigation_pct: f32,
    /// PvP chance to dodge a physical hit from an opponent with equal CHTH (AC vs CHTH curve).
    /// Monster physical hits always land, so this is 0 in PvE.
    pub pvp_dodge_pct: f32,
    /// Tumble: chance to dodge special moves (10 + 2 * lvl %).
    pub tumble_dodge_pct: f32,
    /// PvE physical eHP: (HP + shield) / (1 - soaking) * Sanctuary.
    pub phys_ehp_guaranteed: f32,
    /// PvP physical eHP including AC dodge.
    pub phys_ehp_pvp: f32,
    /// Opponent cast chance used for the PvP resist estimate.
    pub resist_ref_chtc: i32,
    pub fire_res: i32,
    pub cold_res: i32,
    pub light_res: i32,
    pub fire_mit_pct: f32,
    pub cold_mit_pct: f32,
    pub light_mit_pct: f32,
    /// PvP elemental eHP (monster spells always land, so PvE elemental eHP is the raw pool).
    pub fire_ehp: f32,
    pub cold_ehp: f32,
    pub light_ehp: f32,
    pub elem_ehp_pve: f32,
    pub hp_regen: i32,
    pub mp_regen: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TriggerKind {
    AutoToggle,
    Opener,
    OnHitProc,
    DefensiveProc,
    Racial,
}

impl TriggerKind {
    pub fn label(self) -> &'static str {
        match self {
            TriggerKind::AutoToggle => "Toggle",
            TriggerKind::Opener => "Opener",
            TriggerKind::OnHitProc => "On-Hit",
            TriggerKind::DefensiveProc => "Defense",
            TriggerKind::Racial => "Racial",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TriggerEntry {
    pub name: String,
    pub kind: TriggerKind,
    pub level: i32,
    pub max_level: i32,
    pub active: bool,
    pub chance_label: String,
    pub is_exact: bool,
    pub synergy_ok: bool,
    pub synergy_note: String,
    pub effect_summary: String,
}

#[derive(Clone, Debug)]
pub struct BagConsumable {
    pub name: String,
    pub qty: usize,
    pub category: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct AffectGroups {
    pub timed: Vec<ActiveAffect>,
    pub permanent: Vec<ActiveAffect>,
    pub toggles: Vec<ActiveAffect>,
}

/// Complete computed telemetry snapshot for one frame.
#[derive(Clone, Debug)]
pub struct StatsTelemetry {
    pub special: SpecialStats,
    pub damage: DamageReport,
    pub ehp: EffectiveHpReport,
    pub affects: AffectGroups,
    pub triggers: Vec<TriggerEntry>,
    pub consumables: Vec<BagConsumable>,
    pub sanctuary_live: bool,
    pub shadowdance_live: bool,
    pub frenzy_live: bool,
    pub grindstone_live: bool,
}

pub fn stat_total(snap: &GameSnapshot, name: &str) -> i32 {
    if let Some(entry) = snap
        .stats
        .table
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
    {
        return entry.row.computed_total();
    }
    match name {
        "CON" => snap.stats.con.computed_total(),
        "STR" => snap.stats.str_stat.computed_total(),
        "DEX" => snap.stats.dex.computed_total(),
        "INT" => snap.stats.int_stat.computed_total(),
        "HP" => snap.stats.hp_total,
        "MP" => snap.stats.mp_total,
        _ => 0,
    }
}

fn find_skill_level(snap: &GameSnapshot, needle: &str) -> Option<i32> {
    let lo = needle.to_ascii_lowercase();
    snap.skills
        .iter()
        .chain(snap.spells.iter())
        .find(|s| s.name.to_ascii_lowercase() == lo)
        .map(|s| s.level)
}

fn has_affect_matching(affects: &[ActiveAffect], keywords: &[&str]) -> bool {
    affects.iter().any(|a| {
        let lo = a.name.to_ascii_lowercase();
        keywords.iter().any(|k| lo.contains(k))
    })
}

fn parse_heroic_shield(affects: &[ActiveAffect]) -> i32 {
    for a in affects {
        // Only damage-absorbing HP shields; "Mirror Shield", "Shield of Faith", etc. are not HP.
        let lo = a.name.to_lowercase();
        if ["heroic shield", "щит героя", "power shield", "силовой щит"]
            .iter()
            .any(|k| lo.contains(k))
        {
            if let Some(val) = &a.value {
                let digits: String = val.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(v) = digits.parse::<i32>() {
                    if v > 0 {
                        return v;
                    }
                }
            }
        }
    }
    0
}

pub fn compute_special_stats(snap: &GameSnapshot) -> SpecialStats {
    let mut s = SpecialStats::default();
    for g in &snap.gear {
        s.vampire_pct += g.stats.vampire;
        s.reflection_pct += g.stats.reflection;
        s.soaking_pct += g.stats.soaking;
        s.mana_steal_pct += g.stats.mana_steal;
        s.suppression_pct += g.stats.suppression;
        s.carry_weight += g.stats.carry_weight;

        let lower = g.base_name.to_ascii_lowercase();
        if g.slot_order == 8 || g.slot_order == 9 {
            let is_shield = g.item_type == 7
                || lower.contains("shield")
                || lower.contains("buckler")
                || lower.contains("aegis");
            if is_shield {
                s.has_shield = true;
            } else if g.item_type == 6 || g.stats.base_max_dam > 0 || g.slot_order == 8 {
                s.weapon_count += 1;
                let wk = classify_weapon_kind(&g.base_name);
                match wk {
                    WeaponKind::Dagger => {
                        s.has_dagger = true;
                        if g.slot_order == 8 {
                            s.main_dagger = true;
                        }
                    }
                    WeaponKind::Sword => s.has_sword = true,
                    WeaponKind::Spear => s.has_spear = true,
                    WeaponKind::Staff => s.has_staff = true,
                    _ => {}
                }
                if g.slot_order == 8 {
                    s.main_weapon_name = Some(g.base_name.clone());
                } else {
                    s.off_weapon_name = Some(g.base_name.clone());
                }
            }
        }
    }
    s.is_dual_wield = s.weapon_count >= 2 && !s.has_shield;
    s
}

/// Physical hit chance (wiki "Шанс Удара" / "Броня"):
/// `t = ln(AC / CHTH)`, `z = -0.50 + 0.45t - 0.15t^2 + 0.22t^3`, `p = 1 / (1 + e^z)`.
/// CHTH <= 0 never hits; AC <= 0 is always hit.
pub fn phys_hit_chance(chth: f32, ac: f32) -> f32 {
    if chth <= 0.0 {
        return 0.0;
    }
    if ac <= 0.0 {
        return 1.0;
    }
    let t = (ac / chth).ln();
    let z = -0.50 + 0.45 * t - 0.15 * t * t + 0.22 * t * t * t;
    1.0 / (1.0 + z.clamp(-50.0, 50.0).exp())
}

/// Share of a player's spell damage that resistance removes (wiki "Магический урон"):
/// hit chance `p = CHTC / (CHTC + res)`, a miss still deals damage x p, so expected damage
/// taken is `p(2 - p)` and the mitigation is `(1 - p)^2`. Monsters always land spells.
fn resist_mitigation_pct(resist: i32, opp_chtc: i32) -> f32 {
    if resist <= 0 {
        return 0.0;
    }
    if opp_chtc <= 0 {
        return 100.0;
    }
    let p = opp_chtc as f32 / (opp_chtc as f32 + resist as f32);
    ((1.0 - p) * (1.0 - p) * 100.0).clamp(0.0, 100.0)
}

/// Tumble special-move dodge (wiki "Кувырок"): 12% at Lv.1, +2% per level, 50% at Lv.20.
pub fn tumble_dodge_pct(lvl: i32) -> f32 {
    if lvl <= 0 {
        0.0
    } else {
        (10 + 2 * lvl.min(20)) as f32
    }
}

/// Dual Weapon off-hand hit chance and damage factor (wiki "Два Оружия"): 125% at Lv.40.
/// The wiki gives no per-level table, so levels in between are linear (estimate).
pub fn dual_offhand_factor(lvl: i32) -> f32 {
    1.25 * (lvl.clamp(0, 40) as f32 / 40.0)
}

/// Backstab damage (wiki "Удар в спину", approximate): `DAM*1.8 + DEX/24 + DAM/100`.
pub fn backstab_damage(dam: f32, dex: i32) -> f32 {
    dam * 1.8 + dex.max(0) as f32 / 24.0 + dam / 100.0
}

pub fn format_duration(secs: i32) -> String {
    if secs < 0 {
        return "Permanent".into();
    }
    let s = secs as u64;
    let days = s / 86_400;
    let hrs = (s % 86_400) / 3600;
    let mins = (s % 3600) / 60;
    let rem = s % 60;
    if days > 0 {
        format!("{days}d {hrs:02}:{mins:02}:{rem:02}")
    } else if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{rem:02}")
    } else {
        format!("{mins:02}:{rem:02}")
    }
}

pub fn scan_bag_consumables(inv: &[InventoryItem]) -> Vec<BagConsumable> {
    let mut map: BTreeMap<String, (usize, &'static str)> = BTreeMap::new();
    for item in inv {
        let lo = item.base_name.to_ascii_lowercase();
        let cat = if lo.contains("grindstone") || lo.contains("точил") {
            Some("Grindstone")
        } else if lo.contains("catalyst") || lo.contains("катализ") {
            Some("Catalyst")
        } else if lo.contains("potion") || lo.contains("elixir") || lo.contains("зель") || lo.contains("эликсир") {
            Some("Potion")
        } else if lo.contains("antidot") || lo.contains("антидот") {
            Some("Antidote")
        } else if lo.contains("scroll") || lo.contains("свиток") {
            Some("Scroll")
        } else {
            None
        };
        if let Some(c) = cat {
            let entry = map.entry(item.base_name.clone()).or_insert((0, c));
            entry.0 += item.qty.max(1);
        }
    }
    let mut out: Vec<BagConsumable> = map
        .into_iter()
        .map(|(name, (qty, category))| BagConsumable { name, qty, category })
        .collect();
    out.sort_by(|a, b| a.category.cmp(b.category).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Backstab base trigger chance at combat start (wiki "Удар в спину").
pub const BACKSTAB_BASE_CHANCE: f32 = 95.0;
/// Soaking (Поглощение) cap.
pub const SOAKING_CAP: i32 = 60;

pub fn compute_telemetry(
    snap: &GameSnapshot,
    inv: &[InventoryItem],
    scenario: &StatsScenario,
    log: Option<&CombatLog>,
) -> StatsTelemetry {
    let special = compute_special_stats(snap);
    let target_lv = scenario.effective_target_level(snap.level);

    // Live affect detection
    let sanctuary_live = has_affect_matching(&snap.affects, &["sanctuary"]);
    let shadowdance_live = has_affect_matching(&snap.affects, &["shadowdance"]);
    let frenzy_live = has_affect_matching(&snap.affects, &["frenzy"]);
    let grindstone_live = snap.grindstone_active;

    let sanctuary_on = sanctuary_live;
    let shadowdance_on = shadowdance_live;
    let grindstone_on = grindstone_live;

    // ── Damage Report ──
    let raw_min = stat_total(snap, "MIN.DAM");
    let raw_max = stat_total(snap, "MAX.DAM");
    let inverted_raw = raw_min > raw_max && raw_max > 0;
    let eff_min_base = if raw_max > 0 {
        raw_min.min(raw_max)
    } else {
        raw_min
    } as f32;
    let eff_max_base = raw_min.max(raw_max) as f32;

    let mut phys_mult = 1.0f32;
    if grindstone_on {
        phys_mult *= 2.0;
    }
    let magic_mult = if grindstone_on { 2.0 } else { 1.0 };

    let normal_min = eff_min_base * phys_mult;
    let normal_max = eff_max_base * phys_mult;
    let normal_avg = (normal_min + normal_max) * 0.5;

    let dual_lvl = find_skill_level(snap, "Dual Weapon").unwrap_or(0);
    // Off-hand hit chance and damage both scale with Dual Weapon (125% at Lv.40).
    let dual_wield_offhand_factor = if special.is_dual_wield {
        dual_offhand_factor(dual_lvl)
    } else {
        0.0
    };
    let measured_round = log.and_then(|l| l.round_avg());
    let round_measured = measured_round.is_some();
    let dual_wield_round_avg = measured_round.unwrap_or(normal_avg);

    let dex_total = stat_total(snap, "DEX");
    let backstab_lvl = find_skill_level(snap, "Backstab").unwrap_or(0);
    // Backstab fires at combat start with a dagger in the right (main) hand.
    let has_backstab = backstab_lvl > 0 && special.main_dagger;
    // Wiki: 95% base chance (x2 vs a target that is not fighting); Shadowdance adds +5% per round.
    let backstab_chance_pct = if has_backstab { BACKSTAB_BASE_CHANCE } else { 0.0 };
    // The wiki formula underestimates live Backstabs by ~2.5x; prefer measured full stabs.
    let measured_bs = log.and_then(|l| l.backstab_measured());
    let backstab_measured = measured_bs.is_some();
    let (backstab_min, backstab_avg, backstab_max) = measured_bs.unwrap_or_else(|| {
        let lo = backstab_damage(normal_min, dex_total);
        let hi = backstab_damage(normal_max, dex_total);
        (lo, (lo + hi) * 0.5, hi)
    });

    let mag_min_raw = stat_total(snap, "MIN.MAG.DAM") as f32;
    let mag_max_raw = stat_total(snap, "MAX.MAG.DAM") as f32;
    let magic_min = mag_min_raw.min(mag_max_raw.max(mag_min_raw)) * magic_mult;
    let magic_max = mag_min_raw.max(mag_max_raw) * magic_mult;
    let magic_avg = (magic_min + magic_max) * 0.5;

    let chth_total = stat_total(snap, "CHTH");
    let chtc_total = stat_total(snap, "CHTC");
    // Mob AC is not readable: estimate it from the target level, then apply the wiki hit curve.
    let expected_mob_ac = (target_lv.max(1) as f32) * 3.0;
    let hit_chance_est_pct = phys_hit_chance(chth_total as f32, expected_mob_ac) * 100.0;

    let vampire_heal_per_hit = normal_avg * (special.vampire_pct.max(0) as f32 / 100.0);
    let mana_steal_per_hit = normal_avg * (special.mana_steal_pct.max(0) as f32 / 100.0);

    let damage = DamageReport {
        raw_min_dam: raw_min,
        raw_max_dam: raw_max,
        inverted_raw,
        normal_min,
        normal_max,
        normal_avg,
        dual_wield_offhand_factor,
        dual_wield_round_avg,
        round_measured,
        backstab_measured,
        backstab_avg,
        has_backstab,
        backstab_chance_pct,
        backstab_min,
        backstab_max,
        magic_min,
        magic_max,
        magic_avg,
        chth_total,
        chtc_total,
        hit_chance_est_pct,
        vampire_heal_per_hit,
        mana_steal_per_hit,
        phys_mult,
        magic_mult,
    };

    // ── Effective HP Pool Report ──
    let max_hp = if snap.vitals.max_hp > 0 {
        snap.vitals.max_hp
    } else {
        stat_total(snap, "HP").max(snap.stats.hp_total)
    };
    let cur_hp = if snap.vitals.max_hp > 0 {
        snap.vitals.cur_hp
    } else {
        max_hp
    };
    let max_mp = if snap.vitals.max_mp > 0 {
        snap.vitals.max_mp
    } else {
        stat_total(snap, "MP").max(snap.stats.mp_total)
    };
    let cur_mp = if snap.vitals.max_mp > 0 {
        snap.vitals.cur_mp
    } else {
        max_mp
    };

    let heroic_shield = parse_heroic_shield(&snap.affects);
    let raw_pool = (max_hp + heroic_shield).max(1);
    let soaking_raw = special.soaking_pct;
    let soaking_capped = soaking_raw.clamp(0, SOAKING_CAP);
    // ABS (Защита) is a flat amount subtracted from every physical hit, not a percentage.
    let abs_total = stat_total(snap, "ABS");
    let ac_base = stat_total(snap, "AC");

    // Soaking (Поглощение) reduces damage taken by a percentage, capped at 60%.
    let phys_mitigation_pct = soaking_capped as f32;

    // Monster physical hits always land, so AC only dodges in PvP. Estimate it against an
    // opponent with the same CHTH as this character (wiki AC vs CHTH curve).
    let chth_total = damage.chth_total;
    let pvp_dodge_pct = if chth_total > 0 && ac_base > 0 {
        (1.0 - phys_hit_chance(chth_total as f32, ac_base as f32)) * 100.0
    } else {
        0.0
    };
    let tumble_dodge = tumble_dodge_pct(find_skill_level(snap, "Tumble").unwrap_or(0));

    // Sanctuary: 50% resistance to all damage.
    let sanc_mult = if sanctuary_on { 2.0 } else { 1.0 };
    let phys_ehp_guaranteed = (raw_pool as f32) / (1.0 - phys_mitigation_pct / 100.0) * sanc_mult;
    let phys_ehp_pvp = phys_ehp_guaranteed / (1.0 - pvp_dodge_pct.min(95.0) / 100.0);

    // Monster spells always land, so resists only matter vs players. Estimate against a caster
    // of the target level: wiki Human/Drow CHTC = (INT/1.8 + lvl/2) * 3, with INT ~ lvl.
    let fire_res = stat_total(snap, "Fire resist");
    let cold_res = stat_total(snap, "Cold resist");
    let light_res = stat_total(snap, "Lightning resist");
    let resist_ref_chtc = (((target_lv.max(1) as f32) / 1.8 + target_lv.max(1) as f32 / 2.0) * 3.0)
        .round() as i32;
    let fire_mit_pct = resist_mitigation_pct(fire_res, resist_ref_chtc);
    let cold_mit_pct = resist_mitigation_pct(cold_res, resist_ref_chtc);
    let light_mit_pct = resist_mitigation_pct(light_res, resist_ref_chtc);

    let elem_ehp = |mit: f32| (raw_pool as f32) / (1.0 - mit.min(99.0) / 100.0) * sanc_mult;
    let fire_ehp = elem_ehp(fire_mit_pct);
    let cold_ehp = elem_ehp(cold_mit_pct);
    let light_ehp = elem_ehp(light_mit_pct);
    let elem_ehp_pve = raw_pool as f32 * sanc_mult;

    let ehp = EffectiveHpReport {
        cur_hp,
        max_hp,
        cur_mp,
        max_mp,
        heroic_shield,
        raw_pool,
        soaking_raw,
        soaking_capped,
        abs_total,
        ac_base,
        sanctuary_active: sanctuary_on,
        shadowdance_active: shadowdance_on,
        phys_mitigation_pct,
        pvp_dodge_pct,
        tumble_dodge_pct: tumble_dodge,
        phys_ehp_guaranteed,
        phys_ehp_pvp,
        resist_ref_chtc,
        fire_res,
        cold_res,
        light_res,
        fire_mit_pct,
        cold_mit_pct,
        light_mit_pct,
        fire_ehp,
        cold_ehp,
        light_ehp,
        elem_ehp_pve,
        hp_regen: stat_total(snap, "HP REGEN"),
        mp_regen: stat_total(snap, "MP REGEN"),
    };

    // ── Affect Grouping ──
    let mut affects = AffectGroups::default();
    for a in &snap.affects {
        if a.is_toggle || a.name.to_ascii_lowercase().starts_with("trigger:") {
            affects.toggles.push(a.clone());
        } else if a.remaining_secs > 0 {
            affects.timed.push(a.clone());
        } else {
            affects.permanent.push(a.clone());
        }
    }
    affects.timed.sort_by_key(|a| a.remaining_secs);

    // ── Combat Triggers & Procs ──
    let mut triggers = Vec::new();
    for t in &affects.toggles {
        triggers.push(TriggerEntry {
            name: t.name.clone(),
            kind: TriggerKind::AutoToggle,
            level: 1,
            max_level: 1,
            active: true,
            chance_label: "ON".into(),
            is_exact: true,
            synergy_ok: true,
            synergy_note: "Active in client".into(),
            effect_summary: "Automatic combat trigger enabled".into(),
        });
    }

    let proc_specs: &[(&str, TriggerKind)] = &[
        ("Backstab", TriggerKind::Opener),
        ("Dual Weapon", TriggerKind::OnHitProc),
        ("Open Wounds", TriggerKind::OnHitProc),
        ("Seeking Blade", TriggerKind::OnHitProc),
        ("Disarm", TriggerKind::OnHitProc),
        ("Riposte", TriggerKind::DefensiveProc),
        ("Tumble", TriggerKind::DefensiveProc),
        ("Defensive Stance", TriggerKind::DefensiveProc),
        ("Reflect Shield", TriggerKind::DefensiveProc),
        ("Two-Weapon Defense", TriggerKind::DefensiveProc),
        ("Shadowdance", TriggerKind::Racial),
    ];

    for &(sname, kind) in proc_specs {
        if let Some(lvl) = find_skill_level(snap, sname) {
            let meta = skills_db::lookup_skill(sname);
            let (synergy_ok, synergy_note) = match meta.weapon_req {
                skills_db::WeaponReq::Dagger => {
                    if special.main_dagger {
                        (true, "Main-hand Dagger".into())
                    } else {
                        (false, "Needs main-hand Dagger".into())
                    }
                }
                skills_db::WeaponReq::Sword => {
                    if special.has_sword {
                        (true, "Sword".into())
                    } else {
                        (false, "Needs Sword".into())
                    }
                }
                skills_db::WeaponReq::DualWield => {
                    if special.is_dual_wield {
                        (true, "Dual-Wield".into())
                    } else {
                        (false, "Needs 2 Weapons".into())
                    }
                }
                skills_db::WeaponReq::Shield => {
                    if special.has_shield {
                        (true, "Shield".into())
                    } else {
                        (false, "Needs Shield".into())
                    }
                }
                _ => (true, "Any weapon".into()),
            };

            // Chances/effects from the DarkSwords wiki where it gives numbers; otherwise the level.
            let (chance_label, is_exact) = match sname {
                "Backstab" => (format!("{BACKSTAB_BASE_CHANCE:.0}% opener"), true),
                "Shadowdance" => (
                    if shadowdance_live {
                        "ACTIVE".into()
                    } else {
                        "40 s: Backstab +5% / round".into()
                    },
                    true,
                ),
                "Tumble" => (format!("{:.0}% dodge", tumble_dodge_pct(lvl)), true),
                "Disarm" => (format!("{}%", (5 + lvl.clamp(1, 20))), true),
                "Open Wounds" => {
                    let ch = 15.5 + (lvl.clamp(1, 20) - 1) as f32 * (9.5 / 19.0);
                    (format!("{ch:.1}%"), false)
                }
                "Seeking Blade" => (
                    format!("miss = {:.1}% max", 2.5 * lvl.clamp(0, 20) as f32),
                    true,
                ),
                "Dual Weapon" => (
                    format!("{:.0}% off-hand", dual_offhand_factor(lvl) * 100.0),
                    lvl >= 40,
                ),
                _ => (format!("Lv.{lvl}/{}", meta.typical_max), false),
            };

            triggers.push(TriggerEntry {
                name: sname.into(),
                kind,
                level: lvl,
                max_level: meta.typical_max,
                active: synergy_ok,
                chance_label,
                is_exact,
                synergy_ok,
                synergy_note,
                effect_summary: meta.short_desc.into(),
            });
        }
    }

    let consumables = scan_bag_consumables(inv);

    StatsTelemetry {
        special,
        damage,
        ehp,
        affects,
        triggers,
        consumables,
        sanctuary_live,
        shadowdance_live,
        frenzy_live,
        grindstone_live,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{FullStatEntry, GearItem, GearStats, SkillInfo, StatRow, StatsInfo, VitalsInfo};

    fn make_row(base: i32, guild: i32, eq: i32, magic: i32, presents: i32) -> StatRow {
        StatRow {
            base,
            guild,
            eq,
            magic,
            presents,
            total: base + guild + eq + magic + presents,
        }
    }

    fn sample_snap() -> GameSnapshot {
        GameSnapshot {
            name: "Raul369".into(),
            level: 306,
            vitals: VitalsInfo {
                cur_hp: 1724,
                max_hp: 1724,
                cur_mp: 1529,
                max_mp: 1529,
                exp_cur: 206_654,
                exp_max: 206_654,
            },
            stats: StatsInfo {
                dex: make_row(16, 64, 309, 0, 0),
                hp_total: 1724,
                mp_total: 1529,
                table: vec![
                    FullStatEntry { name: "DEX", group: 0, row: make_row(16, 64, 309, 0, 0) },
                    FullStatEntry { name: "MIN.DAM", group: 1, row: make_row(499, 208, 450, 4530, 0) },
                    FullStatEntry { name: "MAX.DAM", group: 1, row: make_row(499, 208, 514, 3981, 0) },
                    FullStatEntry { name: "ABS", group: 1, row: make_row(76, 15, 0, 0, 0) },
                    FullStatEntry { name: "CHTH", group: 2, row: make_row(389, 278, 266, 1539, 0) },
                    FullStatEntry { name: "AC", group: 2, row: make_row(388, 618, 0, 0, 0) },
                    FullStatEntry { name: "HP", group: 4, row: make_row(705, 795, 0, 0, 224) },
                    FullStatEntry { name: "MP", group: 4, row: make_row(560, 0, 770, 0, 199) },
                    FullStatEntry { name: "Fire resist", group: 6, row: make_row(87, 0, 0, 0, 0) },
                    FullStatEntry { name: "Cold resist", group: 6, row: make_row(87, 0, 676, 0, 0) },
                    FullStatEntry { name: "Lightning resist", group: 6, row: make_row(87, 0, 629, 0, 0) },
                ],
                ..Default::default()
            },
            affects: vec![
                ActiveAffect {
                    name: "Guild Reset".into(),
                    value: Some("5".into()),
                    remaining_secs: 14_273,
                    ..Default::default()
                },
                ActiveAffect {
                    name: "Trigger: Racial".into(),
                    remaining_secs: -1,
                    is_toggle: true,
                    ..Default::default()
                },
                ActiveAffect {
                    name: "Heroic Shield".into(),
                    value: Some("3768".into()),
                    remaining_secs: -1,
                    ..Default::default()
                },
            ],
            skills: vec![
                SkillInfo { name: "Backstab".into(), level: 17 },
                SkillInfo { name: "Dual Weapon".into(), level: 40 },
            ]
            .into(),
            gear: vec![
                GearItem {
                    slot_order: 8,
                    slot: "Main Hand".into(),
                    item_type: 6,
                    base_name: "Dagger of Fighting".into(),
                    stats: GearStats { base_min_dam: 58, base_max_dam: 90, ..Default::default() },
                    ..Default::default()
                },
                GearItem {
                    slot_order: 9,
                    slot: "Off Hand".into(),
                    item_type: 6,
                    base_name: "Dagger of Fighting".into(),
                    stats: GearStats { vampire: 10, soaking: 10, ..Default::default() },
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn handles_inverted_min_max_and_grindstone() {
        let snap = sample_snap();
        let sc = StatsScenario::default();
        let t1 = compute_telemetry(&snap, &[], &sc, None);
        assert!(t1.damage.inverted_raw);
        assert_eq!(t1.damage.normal_min, 5202.0);
        assert_eq!(t1.damage.normal_max, 5687.0);

        let mut snap2 = snap.clone();
        snap2.grindstone_active = true;
        let t2 = compute_telemetry(&snap2, &[], &sc, None);
        assert!((t2.damage.normal_avg - t1.damage.normal_avg * 2.0).abs() < 0.1);
    }

    #[test]
    fn ehp_includes_heroic_shield_and_sanctuary() {
        let snap = sample_snap();
        let sc = StatsScenario::default();
        let t1 = compute_telemetry(&snap, &[], &sc, None);
        assert_eq!(t1.ehp.heroic_shield, 3768);
        assert_eq!(t1.ehp.raw_pool, 1724 + 3768);

        let mut snap2 = snap.clone();
        snap2.affects.push(ActiveAffect {
            name: "Sanctuary".into(),
            value: None,
            remaining_secs: 60,
            is_toggle: false,
        });
        let t2 = compute_telemetry(&snap2, &[], &sc, None);
        assert!((t2.ehp.phys_ehp_guaranteed - t1.ehp.phys_ehp_guaranteed * 2.0).abs() < 1.0);
    }

    #[test]
    fn backstab_uses_wiki_chance_and_damage() {
        let snap = sample_snap();
        let t = compute_telemetry(&snap, &[], &StatsScenario::default(), None);
        assert!(t.damage.has_backstab);
        assert_eq!(t.damage.backstab_chance_pct, 95.0);
        // DAM*1.8 + DEX/24 + DAM/100 with DEX 389
        let want = 5202.0 * 1.8 + 389.0 / 24.0 + 52.02;
        assert!((t.damage.backstab_min - want).abs() < 0.5);

        // Dagger only in the off-hand: no Backstab.
        let mut snap2 = snap.clone();
        snap2.gear[0].base_name = "Long Sword".into();
        let t2 = compute_telemetry(&snap2, &[], &StatsScenario::default(), None);
        assert!(!t2.damage.has_backstab);
    }

    #[test]
    fn hit_curve_matches_wiki_table() {
        // AC/CHTH ratio -> hit chance from the wiki table (its 0.5 row is about 3% below the formula).
        for (ratio, want) in [(0.25, 0.88), (0.5, 0.69), (1.0, 0.62), (2.0, 0.55), (4.0, 0.40)] {
            let p = phys_hit_chance(100.0, 100.0 * ratio);
            assert!((p - want).abs() < 0.035, "ratio {ratio}: {p}");
        }
        assert_eq!(phys_hit_chance(0.0, 10.0), 0.0);
        assert_eq!(phys_hit_chance(10.0, 0.0), 1.0);
    }

    #[test]
    fn skill_tables_follow_wiki() {
        assert_eq!(tumble_dodge_pct(0), 0.0);
        assert_eq!(tumble_dodge_pct(1), 12.0);
        assert_eq!(tumble_dodge_pct(20), 50.0);
        assert!((dual_offhand_factor(40) - 1.25).abs() < 1e-6);
        let t = compute_telemetry(&sample_snap(), &[], &StatsScenario::default(), None);
        assert!((t.damage.dual_wield_offhand_factor - 1.25).abs() < 1e-6);
    }

    #[test]
    fn pve_ehp_ignores_ac_and_abs_and_only_hp_shields_count() {
        let mut snap = sample_snap();
        snap.affects.push(ActiveAffect {
            name: "Mirror Shield".into(),
            value: Some("20".into()),
            remaining_secs: 60,
            is_toggle: false,
        });
        let t = compute_telemetry(&snap, &[], &StatsScenario::default(), None);
        assert_eq!(t.ehp.heroic_shield, 3768);
        // Soaking 10% only; ABS is flat and AC does not dodge monsters.
        assert_eq!(t.ehp.phys_mitigation_pct, 10.0);
        let want = (1724.0 + 3768.0) / 0.9;
        assert!((t.ehp.phys_ehp_guaranteed - want).abs() < 1.0);
        assert!(t.ehp.phys_ehp_pvp >= t.ehp.phys_ehp_guaranteed);
        assert_eq!(t.ehp.elem_ehp_pve, (1724 + 3768) as f32);
    }

    #[test]
    fn measured_log_overrides_round_and_backstab() {
        let mut log = CombatLog::default();
        for _ in 0..10 {
            log.push_line("You hit Hydra for 20000 HP.");
        }
        log.push_line("You riposte the attack of Hydra.");
        log.push_line("You hit Hydra for 20000 HP.");
        for d in [80000, 90000, 100000] {
            log.push_line(&format!("You sneak around and suddenly stab Hydra for {d} HP."));
        }
        log.push_line("You sneak around and kill Hydra with your stab, that deals 500 damage.");
        let t = compute_telemetry(&sample_snap(), &[], &StatsScenario::default(), Some(&log));
        assert!(t.damage.round_measured);
        // 11 hit lines over 10 rounds (one riposte)
        assert!((t.damage.dual_wield_round_avg - 22000.0).abs() < 0.5);
        assert!(t.damage.backstab_measured);
        assert_eq!(t.damage.backstab_min, 80000.0);
        assert_eq!(t.damage.backstab_avg, 90000.0);

        let est = compute_telemetry(&sample_snap(), &[], &StatsScenario::default(), None);
        assert_eq!(est.damage.dual_wield_round_avg, est.damage.normal_avg);
    }

    #[test]
    fn affects_group_cleanly() {
        let snap = sample_snap();
        let t = compute_telemetry(&snap, &[], &StatsScenario::default(), None);
        assert_eq!(t.affects.timed.len(), 1);
        assert_eq!(t.affects.toggles.len(), 1);
        assert_eq!(t.affects.permanent.len(), 1);
    }
}
