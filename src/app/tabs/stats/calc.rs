//! Combat & character telemetry calculations for the Stats tab:
//! - End Damage (normal swing, Dual-Wield round, Backstab burst, Magic, Grindstone/Frenzy)
//! - Effective HP Pool (Base HP + Heroic Shield + Soaking/ABS + Sanctuary + AC/Tumble evasion + Elemental eHP)
//! - Live Affect categorization (timed buffs/potions, superpowers/shields, toggles)
//! - Combat Triggers & Procs with exact/estimated trigger chances & weapon synergy
//! - Bag consumable scanner (potions, grindstones, catalysts, elixirs)

use std::collections::BTreeMap;

use crate::app::tabs::gear::{classify_weapon_kind, WeaponKind};
use crate::reader::{ActiveAffect, GameSnapshot, InventoryItem, StatRow};
use crate::skills_db;

/// Interactive "What-If" scenario toggles on the Stats page.
#[derive(Clone, Debug)]
pub struct StatsScenario {
    pub grindstone_2x: bool,
    pub sanctuary_50: bool,
    pub shadowdance_2x_ac: bool,
    pub frenzy_on: bool,
    pub target_level: i32,
    pub target_level_custom: bool,
}

impl Default for StatsScenario {
    fn default() -> Self {
        Self {
            grindstone_2x: false,
            sanctuary_50: false,
            shadowdance_2x_ac: false,
            frenzy_on: false,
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
    pub dual_wield_round_avg: f32,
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
    pub abs_total: i32,
    pub ac_base: i32,
    pub ac_effective: i32,
    pub sanctuary_active: bool,
    pub shadowdance_active: bool,
    pub phys_mitigation_pct: f32,
    pub evasion_est_pct: f32,
    pub phys_ehp_guaranteed: f32,
    pub phys_ehp_evasive: f32,
    pub fire_res: i32,
    pub cold_res: i32,
    pub light_res: i32,
    pub fire_mit_pct: f32,
    pub cold_mit_pct: f32,
    pub light_mit_pct: f32,
    pub fire_ehp: f32,
    pub cold_ehp: f32,
    pub light_ehp: f32,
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

pub fn stat_row<'a>(snap: &'a GameSnapshot, name: &str) -> Option<&'a StatRow> {
    snap.stats
        .table
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
        .map(|e| &e.row)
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
        let lo = a.name.to_ascii_lowercase();
        if lo.contains("heroic shield") || lo.contains("shield") {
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
                    WeaponKind::Dagger => s.has_dagger = true,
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

/// Diminishing-returns resistance mitigation curve (capped at 75% for display).
fn resist_mitigation_pct(resist: i32, target_level: i32) -> f32 {
    if resist <= 0 {
        return 0.0;
    }
    let scale = (target_level.max(10) as f32) * 3.0;
    let r = resist as f32;
    ((r / (r + scale)) * 100.0).clamp(0.0, 75.0)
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

pub fn compute_telemetry(
    snap: &GameSnapshot,
    inv: &[InventoryItem],
    scenario: &StatsScenario,
) -> StatsTelemetry {
    let special = compute_special_stats(snap);
    let target_lv = scenario.effective_target_level(snap.level);

    // Live affect detection
    let sanctuary_live = has_affect_matching(&snap.affects, &["sanctuary"]);
    let shadowdance_live = has_affect_matching(&snap.affects, &["shadowdance"]);
    let frenzy_live = has_affect_matching(&snap.affects, &["frenzy"]);
    let grindstone_live = has_affect_matching(&snap.affects, &["grindstone", "catalyst"]);

    let sanctuary_on = sanctuary_live || scenario.sanctuary_50;
    let shadowdance_on = shadowdance_live || scenario.shadowdance_2x_ac;
    let frenzy_on = frenzy_live || scenario.frenzy_on;
    let grindstone_on = grindstone_live || scenario.grindstone_2x;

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
    if frenzy_on && !frenzy_live {
        // Only apply simulated Frenzy bonus if not already reflected in live TStatsForm magic column
        phys_mult *= 1.25;
    }
    let magic_mult = if grindstone_on { 2.0 } else { 1.0 };

    let normal_min = eff_min_base * phys_mult;
    let normal_max = eff_max_base * phys_mult;
    let normal_avg = (normal_min + normal_max) * 0.5;

    let dual_lvl = find_skill_level(snap, "Dual Weapon").unwrap_or(0);
    let dual_wield_offhand_factor = if special.is_dual_wield {
        // Off-hand scales with Dual Weapon skill (up to ~0.75 at Lv.40)
        (0.35 + (dual_lvl.clamp(0, 40) as f32 / 40.0) * 0.40).clamp(0.35, 0.75)
    } else {
        0.0
    };
    let dual_wield_round_avg = normal_avg * (1.0 + dual_wield_offhand_factor);

    let dex_total = stat_total(snap, "DEX");
    let backstab_lvl = find_skill_level(snap, "Backstab").unwrap_or(0);
    let has_backstab = backstab_lvl > 0 && special.has_dagger;
    // Verified DarkSwords formula: SH = min(95%, 42 + DEX / 2)
    let backstab_chance_pct = if has_backstab {
        (42.0 + (dex_total.max(0) as f32) * 0.5).clamp(42.0, 95.0)
    } else {
        0.0
    };
    // Backstab burst scales with skill level (est. 1.5x .. 2.7x weapon hit)
    let bs_mult = 1.5 + (backstab_lvl.clamp(0, 20) as f32 / 20.0) * 1.2;
    let backstab_min = normal_min * bs_mult;
    let backstab_max = normal_max * bs_mult;

    let mag_min_raw = stat_total(snap, "MIN.MAG.DAM") as f32;
    let mag_max_raw = stat_total(snap, "MAX.MAG.DAM") as f32;
    let magic_min = mag_min_raw.min(mag_max_raw.max(mag_min_raw)) * magic_mult;
    let magic_max = mag_min_raw.max(mag_max_raw) * magic_mult;
    let magic_avg = (magic_min + magic_max) * 0.5;

    let chth_total = stat_total(snap, "CHTH");
    let chtc_total = stat_total(snap, "CHTC");
    let expected_mob_ac = (target_lv as f32) * 3.0;
    let hit_chance_est_pct = if chth_total > 0 {
        let ratio = chth_total as f32 / (chth_total as f32 + expected_mob_ac.max(10.0) * 0.35);
        (ratio * 100.0).clamp(5.0, 95.0)
    } else {
        50.0
    };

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
    let soaking_capped = soaking_raw.clamp(0, 60);
    let abs_total = stat_total(snap, "ABS");
    let ac_base = stat_total(snap, "AC");
    let ac_effective = if shadowdance_on && !shadowdance_live {
        ac_base * 2
    } else {
        ac_base
    };

    // Physical mitigation combines Soaking % + ABS contribution (capped at 60% standard DarkSwords cap)
    let abs_mit_est = if abs_total > 0 {
        let scale = (target_lv as f32) * 4.5 + 100.0;
        ((abs_total as f32) / (abs_total as f32 + scale) * 45.0).clamp(0.0, 45.0)
    } else {
        0.0
    };
    let phys_mitigation_pct = (soaking_capped as f32 + abs_mit_est).clamp(0.0, 60.0);

    // Evasion estimate from effective AC + Tumble + Defensive Stance vs target level
    let tumble_lvl = find_skill_level(snap, "Tumble").unwrap_or(0);
    let def_stance_lvl = find_skill_level(snap, "Defensive Stance").unwrap_or(0);
    let ac_evasion = if ac_effective > 0 {
        let mob_chth = (target_lv as f32) * 4.0 + 40.0;
        (ac_effective as f32 / (ac_effective as f32 + mob_chth * 1.4)) * 55.0
    } else {
        0.0
    };
    let skill_evasion =
        (tumble_lvl.clamp(0, 20) as f32) * 0.45 + (def_stance_lvl.clamp(0, 40) as f32) * 0.25;
    let evasion_est_pct = (ac_evasion + skill_evasion).clamp(0.0, 70.0);

    let sanc_mult = if sanctuary_on { 2.0 } else { 1.0 };
    let phys_ehp_guaranteed = (raw_pool as f32) / (1.0 - phys_mitigation_pct / 100.0) * sanc_mult;
    let phys_ehp_evasive = phys_ehp_guaranteed / (1.0 - evasion_est_pct / 100.0);

    let fire_res = stat_total(snap, "Fire resist");
    let cold_res = stat_total(snap, "Cold resist");
    let light_res = stat_total(snap, "Lightning resist");
    let fire_mit_pct = resist_mitigation_pct(fire_res, target_lv);
    let cold_mit_pct = resist_mitigation_pct(cold_res, target_lv);
    let light_mit_pct = resist_mitigation_pct(light_res, target_lv);

    let fire_ehp = (raw_pool as f32) / (1.0 - fire_mit_pct / 100.0) * sanc_mult;
    let cold_ehp = (raw_pool as f32) / (1.0 - cold_mit_pct / 100.0) * sanc_mult;
    let light_ehp = (raw_pool as f32) / (1.0 - light_mit_pct / 100.0) * sanc_mult;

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
        ac_effective,
        sanctuary_active: sanctuary_on,
        shadowdance_active: shadowdance_on,
        phys_mitigation_pct,
        evasion_est_pct,
        phys_ehp_guaranteed,
        phys_ehp_evasive,
        fire_res,
        cold_res,
        light_res,
        fire_mit_pct,
        cold_mit_pct,
        light_mit_pct,
        fire_ehp,
        cold_ehp,
        light_ehp,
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
                    if special.has_dagger {
                        (true, "Dagger".into())
                    } else {
                        (false, "Needs Dagger".into())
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

            let (chance_label, is_exact) = if sname == "Backstab" {
                let ch = (42.0 + (dex_total.max(0) as f32) * 0.5).clamp(42.0, 95.0);
                (format!("{ch:.0}%"), true)
            } else if sname == "Shadowdance" {
                (
                    if shadowdance_live {
                        "ACTIVE".into()
                    } else {
                        "2× AC".into()
                    },
                    true,
                )
            } else {
                let pct = ((lvl.max(0) as f32 / meta.typical_max.max(1) as f32) * 100.0)
                    .clamp(0.0, 100.0);
                (format!("Lv.{lvl}/{} ({pct:.0}%)", meta.typical_max), false)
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
    use crate::reader::{FullStatEntry, GearItem, GearStats, SkillInfo, StatsInfo, VitalsInfo};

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
                    affect_id: 1146,
                    name: "Guild Reset".into(),
                    value: Some("5".into()),
                    time_str: Some("03:57:53".into()),
                    remaining_secs: 14_273,
                    is_timed: true,
                    ..Default::default()
                },
                ActiveAffect {
                    affect_id: 49,
                    name: "Trigger: Racial".into(),
                    remaining_secs: -1,
                    is_toggle: true,
                    ..Default::default()
                },
                ActiveAffect {
                    affect_id: 1141,
                    name: "Heroic Shield".into(),
                    value: Some("3768".into()),
                    remaining_secs: -1,
                    ..Default::default()
                },
            ],
            skills: vec![
                SkillInfo { name: "Backstab".into(), level: 17 },
                SkillInfo { name: "Dual Weapon".into(), level: 40 },
            ],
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
        let mut sc = StatsScenario::default();
        let t1 = compute_telemetry(&snap, &[], &sc);
        assert!(t1.damage.inverted_raw);
        assert_eq!(t1.damage.normal_min, 5202.0);
        assert_eq!(t1.damage.normal_max, 5687.0);

        sc.grindstone_2x = true;
        let t2 = compute_telemetry(&snap, &[], &sc);
        assert!((t2.damage.normal_avg - t1.damage.normal_avg * 2.0).abs() < 0.1);
    }

    #[test]
    fn ehp_includes_heroic_shield_and_sanctuary() {
        let snap = sample_snap();
        let mut sc = StatsScenario::default();
        let t1 = compute_telemetry(&snap, &[], &sc);
        assert_eq!(t1.ehp.heroic_shield, 3768);
        assert_eq!(t1.ehp.raw_pool, 1724 + 3768);

        sc.sanctuary_50 = true;
        let t2 = compute_telemetry(&snap, &[], &sc);
        assert!((t2.ehp.phys_ehp_guaranteed - t1.ehp.phys_ehp_guaranteed * 2.0).abs() < 1.0);
    }

    #[test]
    fn backstab_chance_caps_at_95_and_affects_group_cleanly() {
        let snap = sample_snap();
        let t = compute_telemetry(&snap, &[], &StatsScenario::default());
        // DEX 389 -> 42 + 194.5 -> capped at 95%
        assert_eq!(t.damage.backstab_chance_pct, 95.0);
        assert_eq!(t.affects.timed.len(), 1);
        assert_eq!(t.affects.toggles.len(), 1);
        assert_eq!(t.affects.permanent.len(), 1);
    }
}
