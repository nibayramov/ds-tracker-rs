//! Automatic character build & combat-style detection, exact equipment slot mapping,
//! DarkSwords-calibrated stat-budget scoring, and 2-pass best-in-bag / dual-slot ranking.

use crate::app::state::BuildArchetype;
use crate::reader::{GameSnapshot, GearItem, GearStats, InventoryItem};

use super::model::{durability_pct, StatKind};
use super::prefs::{ContentFocus, GearRecPrefs, StatPriority, StatWeightKey, WeaponKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OffhandStyle {
    DualWield,
    Shield,
    Flexible,
}

#[derive(Clone, Debug)]
pub(crate) struct BuildContext {
    pub archetype: BuildArchetype,
    pub reason: String,
    pub preferred_weapons: [bool; 6],
    pub offhand_style: OffhandStyle,
}

impl BuildContext {
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x100000001b3);
        };
        mix(self.archetype as u64);
        mix(self.offhand_style as u64);
        let mut mask = 0u64;
        for (i, &on) in self.preferred_weapons.iter().enumerate() {
            if on {
                mask |= 1u64 << i;
            }
        }
        mix(mask);
        h
    }

    pub fn preferred_weapon_summary(&self) -> String {
        let names: Vec<&'static str> = WeaponKind::SELECTABLE
            .iter()
            .enumerate()
            .filter(|(i, _)| self.preferred_weapons[*i])
            .map(|(_, w)| w.singular())
            .collect();
        if names.is_empty() || names.len() == 6 {
            "Any".into()
        } else {
            names.join(" / ")
        }
    }
}

/// Classify a weapon's class from its base name.
pub(crate) fn classify_weapon_kind(base_name: &str) -> WeaponKind {
    let n = base_name.to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
    if has(&["dagger", "knife", "fang", "dirk", "stiletto", "sai", "kris", "kukri", "shiv"]) {
        WeaponKind::Dagger
    } else if has(&[
        "sword", "blade", "katana", "rapier", "scimitar", "sabre", "saber", "claymore", "falchion",
        "cutlass", "gladius", "estoc",
    ]) {
        WeaponKind::Sword
    } else if has(&["axe", "hatchet", "cleaver", "tomahawk"]) {
        WeaponKind::Axe
    } else if has(&["spear", "halberd", "pike", "glaive", "trident", "lance", "partisan", "naginata"]) {
        WeaponKind::Spear
    } else if has(&["mace", "hammer", "maul", "club", "flail", "stick", "lash", "morningstar", "cudgel"]) {
        WeaponKind::Mace
    } else if has(&["staff", "wand", "scepter", "sceptre", "rod"]) {
        WeaponKind::Staff
    } else {
        WeaponKind::Other
    }
}

/// Automatically detect the player's build, preferred weapon class(es), and off-hand style
/// from permanent stats (`base + guild + eq`, immune to temporary magic buffs),
/// learned skills & guilds, and equipped gear.
pub(crate) fn detect_build(snap: &GameSnapshot) -> BuildContext {
    snap.build_cache.get_or_init(|| detect_build_uncached(snap)).clone()
}

fn detect_build_uncached(snap: &GameSnapshot) -> BuildContext {
    // Permanent stat investment (exclude temporary `magic` buffs like Tiger Strength / Feline Grace)
    let perm = |r: &crate::reader::StatRow| -> i32 {
        let p = r.base + r.guild + r.eq;
        if p > 0 { p } else { r.computed_total() }
    };
    let str_v = perm(&snap.stats.str_stat);
    let dex_v = perm(&snap.stats.dex);
    let int_v = perm(&snap.stats.int_stat);
    let con_v = perm(&snap.stats.con);

    let mut preferred_weapons = [false; 6];
    let mut weapon_count = 0usize;
    let mut has_shield = false;
    let mut has_dagger = false;
    let mut has_staff = false;

    for g in &snap.gear {
        let lower = g.base_name.to_ascii_lowercase();
        if g.slot_order == 8 || g.slot_order == 9 {
            let is_shield = g.item_type == 7
                || lower.contains("shield")
                || lower.contains("buckler")
                || lower.contains("aegis");
            if is_shield {
                has_shield = true;
            } else if g.item_type == 6 || g.stats.base_max_dam > 0 {
                weapon_count += 1;
                let wk = classify_weapon_kind(&g.base_name);
                if let Some(idx) = wk.index() {
                    preferred_weapons[idx] = true;
                }
                if wk == WeaponKind::Dagger {
                    has_dagger = true;
                } else if wk == WeaponKind::Staff {
                    has_staff = true;
                }
            }
        }
    }

    // Skill signals
    let mut skill_dex_bonus = 0.0f32;
    let mut skill_str_bonus = 0.0f32;
    let mut skill_int_bonus = 0.0f32;
    let mut skill_con_bonus = 0.0f32;
    let mut has_dual_skill = false;
    let mut has_shield_skill = false;
    let mut has_backstab = false;

    for sk in snap.skills.iter() {
        let n = sk.name.to_ascii_lowercase();
        let lvl = sk.level.max(1) as f32;
        if n.contains("backstab") {
            has_backstab = true;
            preferred_weapons[WeaponKind::Dagger as usize] = true;
            skill_dex_bonus += 60.0 + lvl * 2.0;
        } else if n.contains("dagger") {
            preferred_weapons[WeaponKind::Dagger as usize] = true;
            skill_dex_bonus += 25.0 + lvl * 1.5;
        } else if n.contains("dual weapon") || n.contains("dual wield") || n.contains("two-weapon") {
            has_dual_skill = true;
        } else if n.contains("stealth") || n.contains("tumble") || n.contains("dodge") {
            skill_dex_bonus += 15.0 + lvl * 0.8;
        } else if n.contains("axe") {
            preferred_weapons[WeaponKind::Axe as usize] = true;
            skill_str_bonus += 25.0 + lvl * 1.5;
        } else if n.contains("mace") || n.contains("club") {
            preferred_weapons[WeaponKind::Mace as usize] = true;
            skill_str_bonus += 25.0 + lvl * 1.5;
        } else if n.contains("spear") || n.contains("polearm") {
            preferred_weapons[WeaponKind::Spear as usize] = true;
            skill_str_bonus += 20.0 + lvl * 1.2;
        } else if n.contains("blade") {
            skill_str_bonus += 10.0 + lvl;
            skill_dex_bonus += 10.0 + lvl;
        } else if n.contains("berserk") || n.contains("rage") {
            skill_str_bonus += 30.0 + lvl;
        } else if n.contains("staff") {
            preferred_weapons[WeaponKind::Staff as usize] = true;
            skill_int_bonus += 40.0 + lvl * 1.5;
        } else if n.contains("shield") {
            has_shield_skill = true;
            skill_con_bonus += 45.0 + lvl * 1.5;
        }
    }

    // Guild signals
    for g in snap.guilds.iter() {
        let n = g.name.to_ascii_lowercase();
        let lvl = g.level.max(1) as f32;
        if n.contains("quickness") || n.contains("agility") || n.contains("assassin") || n.contains("rogue") {
            skill_dex_bonus += lvl * 1.2;
        } else if n.contains("might") || n.contains("power") || n.contains("barbarian") {
            skill_str_bonus += lvl * 1.0;
        } else if n.contains("wizard") || n.contains("mage") || n.contains("sorcer") || n.contains("element") || n.contains("wisdom") || n.contains("mind") {
            skill_int_bonus += lvl * 1.8;
        } else if n.contains("survival") || n.contains("guard") || n.contains("knight") || n.contains("athletics") {
            skill_con_bonus += lvl * 1.2;
        }
    }

    let offhand_style = if has_shield || (has_shield_skill && weapon_count < 2) {
        OffhandStyle::Shield
    } else if weapon_count >= 2 || has_dual_skill {
        OffhandStyle::DualWield
    } else {
        OffhandStyle::Flexible
    };

    let mut dex_score = dex_v as f32 + skill_dex_bonus;
    let mut str_score = str_v as f32 + skill_str_bonus;
    let mut int_score = int_v as f32 + skill_int_bonus;
    let mut con_score = con_v as f32 * 0.85 + skill_con_bonus;

    if has_dagger || has_backstab {
        dex_score *= 1.18;
    }
    if weapon_count >= 2 && dex_v >= str_v {
        dex_score *= 1.08;
    }
    if has_staff || (snap.spells.len() >= 12 && int_v >= dex_v) {
        int_score *= 1.20;
    }
    if has_shield {
        con_score *= 1.25;
    }
    if str_v > dex_v && !has_dagger && !has_staff {
        str_score *= 1.08;
    }

    let max_score = dex_score.max(str_score).max(int_score).max(con_score);
    if max_score <= 0.0 {
        return BuildContext {
            archetype: BuildArchetype::Hybrid,
            reason: "No character stats yet".into(),
            preferred_weapons,
            offhand_style,
        };
    }

    let (archetype, reason) = if dex_score >= max_score
        && dex_score >= str_score * 1.04
        && dex_score >= int_score * 1.04
    {
        let tag = if has_dagger && weapon_count >= 2 {
            "Dual Daggers"
        } else if has_backstab || has_dagger {
            "Dagger / Backstab"
        } else {
            "High DEX"
        };
        (BuildArchetype::DexMelee, format!("DEX {dex_v} • {tag}"))
    } else if int_score >= max_score
        && int_score >= str_score * 1.04
        && int_score >= dex_score * 1.04
    {
        if !preferred_weapons.iter().any(|&b| b) {
            preferred_weapons[WeaponKind::Staff as usize] = true;
        }
        let tag = if has_staff { "Staff/Wand" } else { "Caster" };
        (BuildArchetype::Mage, format!("INT {int_v} • {tag}"))
    } else if con_score >= max_score && (has_shield || has_shield_skill) {
        (BuildArchetype::Tank, format!("CON {con_v} • Shield"))
    } else if str_score >= max_score && str_score >= dex_score * 1.04 {
        (BuildArchetype::StrMelee, format!("STR {str_v} • Melee"))
    } else {
        (
            BuildArchetype::Hybrid,
            format!("STR {str_v} / DEX {dex_v} / INT {int_v}"),
        )
    };

    BuildContext {
        archetype,
        reason,
        preferred_weapons,
        offhand_style,
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StatWeights {
    pub base_avg_dam: f32,
    pub bonus_dam: f32,
    pub mag_dam: f32,
    pub str_stat: f32,
    pub dex: f32,
    pub int_stat: f32,
    pub chth: f32,
    pub chtc: f32,
    pub con: f32,
    pub hp: f32,
    pub ac: f32,
    pub abs: f32,
    pub soaking: f32,
    pub fire_res: f32,
    pub cold_res: f32,
    pub light_res: f32,
    pub vampire: f32,
    pub reflection: f32,
    pub mana_steal: f32,
    pub suppression: f32,
    pub hp_regen: f32,
    pub mp_regen: f32,
    pub mp: f32,
    pub carry_weight: f32,
}

impl StatWeights {
    pub fn get(&self, key: StatWeightKey) -> f32 {
        match key {
            StatWeightKey::WeaponDmg => self.base_avg_dam,
            StatWeightKey::BonusDmg => self.bonus_dam,
            StatWeightKey::MagicDmg => self.mag_dam,
            StatWeightKey::Strength => self.str_stat,
            StatWeightKey::Dexterity => self.dex,
            StatWeightKey::Intelligence => self.int_stat,
            StatWeightKey::ChanceToHit => self.chth,
            StatWeightKey::ChanceToCast => self.chtc,
            StatWeightKey::Constitution => self.con,
            StatWeightKey::Health => self.hp,
            StatWeightKey::ArmorClass => self.ac,
            StatWeightKey::Absorption => self.abs,
            StatWeightKey::Soaking => self.soaking,
            StatWeightKey::FireResist => self.fire_res,
            StatWeightKey::ColdResist => self.cold_res,
            StatWeightKey::LightningResist => self.light_res,
            StatWeightKey::Vampire => self.vampire,
            StatWeightKey::Reflection => self.reflection,
            StatWeightKey::ManaSteal => self.mana_steal,
            StatWeightKey::Suppression => self.suppression,
            StatWeightKey::HpRegen => self.hp_regen,
            StatWeightKey::MpRegen => self.mp_regen,
            StatWeightKey::Mana => self.mp,
            StatWeightKey::CarryWeight => self.carry_weight,
        }
    }

    pub fn weight_for_kind(&self, kind: StatKind) -> f32 {
        self.get(StatWeightKey::from_stat_kind(kind))
    }
}

/// Base archetype weights calibrated to DarkSwords' real itemization roll budgets
/// (1 primary stat roll ~45-60, 1 damage roll ~70-115, 1 AC/CHTH/HP/Resist roll ~350-650,
/// 1 ABS roll ~180-360, 1 special % roll ~2-7%).
fn base_weights_for(archetype: BuildArchetype) -> StatWeights {
    match archetype {
        BuildArchetype::DexMelee => StatWeights {
            base_avg_dam: 3.40,
            bonus_dam: 2.80,
            mag_dam: 0.02,
            str_stat: 1.50,
            dex: 3.80,
            int_stat: 0.15,
            chth: 0.16,
            chtc: 0.02,
            con: 1.35,
            hp: 0.11,
            ac: 0.06,
            abs: 0.10,
            soaking: 7.0,
            fire_res: 0.04,
            cold_res: 0.04,
            light_res: 0.04,
            vampire: 18.0,
            reflection: 3.5,
            mana_steal: 8.0,
            suppression: 6.0,
            hp_regen: 1.40,
            mp_regen: 0.80,
            mp: 0.03,
            carry_weight: 0.20,
        },
        BuildArchetype::StrMelee => StatWeights {
            base_avg_dam: 3.50,
            bonus_dam: 2.90,
            mag_dam: 0.02,
            str_stat: 3.80,
            dex: 1.35,
            int_stat: 0.10,
            chth: 0.17,
            chtc: 0.02,
            con: 1.50,
            hp: 0.12,
            ac: 0.07,
            abs: 0.11,
            soaking: 7.5,
            fire_res: 0.04,
            cold_res: 0.04,
            light_res: 0.04,
            vampire: 18.0,
            reflection: 4.0,
            mana_steal: 6.0,
            suppression: 7.0,
            hp_regen: 1.50,
            mp_regen: 0.50,
            mp: 0.02,
            carry_weight: 0.20,
        },
        BuildArchetype::Mage => StatWeights {
            base_avg_dam: 0.15,
            bonus_dam: 0.08,
            mag_dam: 2.80,
            str_stat: 0.10,
            dex: 0.35,
            int_stat: 3.80,
            chth: 0.02,
            chtc: 0.24,
            con: 1.30,
            hp: 0.10,
            ac: 0.05,
            abs: 0.09,
            soaking: 6.5,
            fire_res: 0.05,
            cold_res: 0.05,
            light_res: 0.05,
            vampire: 2.0,
            reflection: 3.0,
            mana_steal: 16.0,
            suppression: 5.0,
            hp_regen: 1.00,
            mp_regen: 3.00,
            mp: 0.14,
            carry_weight: 0.15,
        },
        BuildArchetype::Tank => StatWeights {
            base_avg_dam: 1.10,
            bonus_dam: 0.85,
            mag_dam: 0.02,
            str_stat: 1.30,
            dex: 0.85,
            int_stat: 0.25,
            chth: 0.08,
            chtc: 0.02,
            con: 3.20,
            hp: 0.24,
            ac: 0.32,
            abs: 0.45,
            soaking: 22.0,
            fire_res: 0.14,
            cold_res: 0.14,
            light_res: 0.14,
            vampire: 12.0,
            reflection: 15.0,
            mana_steal: 6.0,
            suppression: 8.0,
            hp_regen: 2.80,
            mp_regen: 0.60,
            mp: 0.03,
            carry_weight: 0.15,
        },
        BuildArchetype::Hybrid => StatWeights {
            base_avg_dam: 1.80,
            bonus_dam: 1.45,
            mag_dam: 1.15,
            str_stat: 1.90,
            dex: 1.90,
            int_stat: 1.70,
            chth: 0.11,
            chtc: 0.10,
            con: 1.60,
            hp: 0.13,
            ac: 0.14,
            abs: 0.20,
            soaking: 15.0,
            fire_res: 0.08,
            cold_res: 0.08,
            light_res: 0.08,
            vampire: 12.0,
            reflection: 8.0,
            mana_steal: 9.0,
            suppression: 6.5,
            hp_regen: 1.50,
            mp_regen: 1.30,
            mp: 0.06,
            carry_weight: 0.18,
        },
    }
}

/// Compute effective stat weights after applying `ContentFocus` (PvE/Balanced/PvP)
/// and per-stat `StatPriority` (`Off` 0x / `Normal` 1x / `Boost` 2x).
pub(super) fn effective_weights(archetype: BuildArchetype, prefs: &GearRecPrefs) -> StatWeights {
    let mut w = base_weights_for(archetype);

    match prefs.content_focus {
        ContentFocus::PvE => {
            w.base_avg_dam *= 1.25;
            w.bonus_dam *= 1.25;
            w.mag_dam *= 1.25;
            w.str_stat *= 1.10;
            w.dex *= 1.10;
            w.int_stat *= 1.10;
            w.chth *= 1.10;
            w.chtc *= 1.10;
            w.vampire *= 1.25;
            w.mana_steal *= 1.15;
            w.carry_weight *= 1.15;
            if archetype != BuildArchetype::Tank {
                w.soaking *= 0.50;
                w.ac *= 0.55;
                w.abs *= 0.55;
                w.fire_res *= 0.50;
                w.cold_res *= 0.50;
                w.light_res *= 0.50;
                w.reflection *= 0.50;
                w.suppression *= 0.50;
            } else {
                w.fire_res *= 0.75;
                w.cold_res *= 0.75;
                w.light_res *= 0.75;
                w.reflection *= 0.75;
                w.suppression *= 0.75;
            }
            if archetype == BuildArchetype::DexMelee {
                // PvE glass-cannon Dual-Dagger tuning: flat Damage beats DEX 1-for-1 (~1.45x),
                // Strength contributes meaningfully to physical DPS (~0.63x of Damage), and
                // defensive stats (CON, Soaking, AC, Absorption) / CHTH filler do not drown out
                // primary offensive upgrades (e.g. +40 DEX vs +30 DEX / +30 CON / +4% Soaking).
                w.base_avg_dam = 5.20;
                w.bonus_dam = 4.50;
                w.dex = 3.10;
                w.str_stat = 2.85;
                w.con = 0.65;
                w.soaking = 2.50;
                // Measured in-game (combat log): 100% hit rate vs mobs at this level, so CHTH
                // adds nothing; ABS removes a flat amount from every mob hit (~15% of hits taken).
                w.chth = 0.0;
                w.ac = 0.01;
                w.abs = 0.05;
                // MP pool stays full from small amounts; only Sanctuary/buffs need mana.
                w.mana_steal = 2.5;
            }
            // Monster spells always land (wiki), so elemental resists do nothing in PvE.
            w.fire_res = 0.0;
            w.cold_res = 0.0;
            w.light_res = 0.0;
        }
        ContentFocus::Balanced => {}
        ContentFocus::PvP => {
            w.con *= 1.30;
            w.hp *= 1.45;
            w.soaking *= 1.40;
            w.abs *= 1.40;
            w.ac *= 1.25;
            w.suppression *= 1.60;
            w.reflection *= 1.35;
            w.fire_res *= 1.50;
            w.cold_res *= 1.50;
            w.light_res *= 1.50;
            w.carry_weight *= 0.25;
        }
    }

    let p = |k: StatWeightKey| prefs.priority(k).multiplier();
    w.base_avg_dam *= p(StatWeightKey::WeaponDmg);
    w.bonus_dam *= p(StatWeightKey::BonusDmg);
    w.mag_dam *= p(StatWeightKey::MagicDmg);
    w.str_stat *= p(StatWeightKey::Strength);
    w.dex *= p(StatWeightKey::Dexterity);
    w.int_stat *= p(StatWeightKey::Intelligence);
    w.chth *= p(StatWeightKey::ChanceToHit);
    w.chtc *= p(StatWeightKey::ChanceToCast);
    w.con *= p(StatWeightKey::Constitution);
    w.hp *= p(StatWeightKey::Health);
    w.ac *= p(StatWeightKey::ArmorClass);
    w.abs *= p(StatWeightKey::Absorption);
    w.soaking *= p(StatWeightKey::Soaking);
    w.fire_res *= p(StatWeightKey::FireResist);
    w.cold_res *= p(StatWeightKey::ColdResist);
    w.light_res *= p(StatWeightKey::LightningResist);
    w.vampire *= p(StatWeightKey::Vampire);
    w.reflection *= p(StatWeightKey::Reflection);
    w.mana_steal *= p(StatWeightKey::ManaSteal);
    w.suppression *= p(StatWeightKey::Suppression);
    w.hp_regen *= p(StatWeightKey::HpRegen);
    w.mp_regen *= p(StatWeightKey::MpRegen);
    w.mp *= p(StatWeightKey::Mana);
    w.carry_weight *= p(StatWeightKey::CarryWeight);
    w
}

pub(super) fn score_stats_with(s: &GearStats, w: &StatWeights) -> f32 {
    let avg_dam = if s.base_min_dam > 0 || s.base_max_dam > 0 {
        (s.base_min_dam + s.base_max_dam) as f32 * 0.5
    } else {
        0.0
    };
    avg_dam * w.base_avg_dam
        + s.bonus_dam as f32 * w.bonus_dam
        + s.mag_dam as f32 * w.mag_dam
        + s.str_stat as f32 * w.str_stat
        + s.dex as f32 * w.dex
        + s.int_stat as f32 * w.int_stat
        + s.chth as f32 * w.chth
        + s.chtc as f32 * w.chtc
        + s.con as f32 * w.con
        + s.hp as f32 * w.hp
        + s.ac as f32 * w.ac
        + s.abs as f32 * w.abs
        + s.soaking as f32 * w.soaking
        + s.fire_res as f32 * w.fire_res
        + s.cold_res as f32 * w.cold_res
        + s.light_res as f32 * w.light_res
        + s.vampire as f32 * w.vampire
        + s.reflection as f32 * w.reflection
        + s.mana_steal as f32 * w.mana_steal
        + s.suppression as f32 * w.suppression
        + s.hp_regen as f32 * w.hp_regen
        + s.mp_regen as f32 * w.mp_regen
        + s.mp as f32 * w.mp
        + s.carry_weight as f32 * w.carry_weight
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum EquipSlot {
    Head,
    Neck,
    Cloak,
    Armor,
    Gloves,
    Belt,
    Legs,
    Boots,
    Ring,
    Shield,
    Weapon,
}

impl EquipSlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Neck => "Neck",
            Self::Cloak => "Cloak",
            Self::Armor => "Armor",
            Self::Gloves => "Gloves",
            Self::Belt => "Belt",
            Self::Legs => "Legs",
            Self::Boots => "Boots",
            Self::Ring => "Ring",
            Self::Shield => "Off Hand",
            Self::Weapon => "Weapon",
        }
    }

    pub fn canonical_order(self) -> Option<u8> {
        match self {
            Self::Head => Some(0),
            Self::Neck => Some(1),
            Self::Cloak => Some(2),
            Self::Armor => Some(3),
            Self::Gloves => Some(4),
            Self::Belt => Some(5),
            Self::Legs => Some(6),
            Self::Boots => Some(7),
            Self::Shield => Some(9),
            Self::Ring | Self::Weapon => None,
        }
    }

    /// Whether an item of this `EquipSlot` can be equipped in canonical paperdoll slot `slot_idx` (0..12).
    pub fn matches_canonical(self, slot_idx: usize) -> bool {
        match slot_idx {
            0 => self == Self::Head,
            1 => self == Self::Neck,
            2 => self == Self::Cloak,
            3 => self == Self::Armor,
            4 => self == Self::Gloves,
            5 => self == Self::Belt,
            6 => self == Self::Legs,
            7 => self == Self::Boots,
            8 => self == Self::Weapon,
            9 => matches!(self, Self::Weapon | Self::Shield),
            10 | 11 => self == Self::Ring,
            _ => false,
        }
    }
}

/// Infer which equipment slot an inventory item belongs to, or `None` for non-equippable items.
/// Uses exact in-game `item_type` (`TItemList +0x10`) whenever present, with a keyword fallback
/// only for synthetic/demo items where `item_type == 0`.
pub(super) fn infer_equip_slot(item: &InventoryItem) -> Option<EquipSlot> {
    if item.qty > 1 {
        return None;
    }

    // 1. Exact DarkSwords TItemList +0x10 item type (100% accurate for all live items)
    if item.item_type != 0 {
        return match item.item_type {
            1 => Some(EquipSlot::Head),
            2 => Some(EquipSlot::Neck),
            3 => Some(EquipSlot::Cloak),
            4 => Some(EquipSlot::Armor),
            5 => Some(EquipSlot::Gloves),
            6 => Some(EquipSlot::Weapon),
            7 => Some(EquipSlot::Shield),
            8 => Some(EquipSlot::Belt),
            9 => Some(EquipSlot::Legs),
            10 => Some(EquipSlot::Boots),
            11 => Some(EquipSlot::Ring),
            _ => None, // 12=Potion, 13=Loot, 14=Tool, 15=Scroll, 16=Fishing, 17=Food
        };
    }

    // 2. Fallback for demo mode / unit tests (`item_type == 0`)
    let has_stats = item.stats.has_any_stats();
    let is_weapon_stats = item.stats.base_min_dam > 0 || item.stats.base_max_dam > 0;
    if !has_stats && (item.max_durability <= 0 || item.item_level <= 0) {
        return None;
    }

    let n = item.base_name.to_ascii_lowercase();
    let contains_any = |keys: &[&str]| keys.iter().any(|k| n.contains(k));

    if contains_any(&[
        "helm", "helmet", "hood", "crown", "hat", "cap", "circlet", "tiara", "mask", "coif",
        "diadem", "visor", "head",
    ]) {
        return Some(EquipSlot::Head);
    }
    if contains_any(&[
        "necklace", "amulet", "pendant", "collar", "choker", "talisman", "medallion", "chain",
    ]) {
        return Some(EquipSlot::Neck);
    }
    if contains_any(&["cloak", "cape", "mantle", "shroud", "wings", "robe"]) {
        return Some(EquipSlot::Cloak);
    }
    if contains_any(&[
        "armor", "armour", "breastplate", "cuirass", "plate", "mail", "tunic", "jerkin", "vest",
        "hauberk", "brigandine", "corslet", "apron",
    ]) {
        return Some(EquipSlot::Armor);
    }
    if contains_any(&[
        "gloves", "glove", "gauntlet", "bracer", "mitt", "vambrace", "handwrap", "knuckle",
    ]) {
        return Some(EquipSlot::Gloves);
    }
    if contains_any(&["belt", "girdle", "sash", "waistband"]) {
        return Some(EquipSlot::Belt);
    }
    if contains_any(&[
        "leggings", "pants", "greaves", "trousers", "cuisses", "chausses", "kilt", "tassets",
    ]) {
        return Some(EquipSlot::Legs);
    }
    if contains_any(&[
        "boots", "boot", "shoes", "sandals", "sabaton", "treads", "slippers", "clutch", "talon",
        "stride",
    ]) {
        return Some(EquipSlot::Boots);
    }
    if contains_any(&["ring", "signet", "band"]) {
        return Some(EquipSlot::Ring);
    }
    if contains_any(&["shield", "buckler", "aegis", "targe", "orb", "grimoire", "tome"]) {
        return Some(EquipSlot::Shield);
    }
    if is_weapon_stats
        || contains_any(&[
            "dagger", "sword", "axe", "mace", "hammer", "spear", "halberd", "staff", "wand",
            "bow", "crossbow", "blade", "katana", "rapier", "scimitar", "sabre", "club", "flail",
            "scythe", "claw", "knife", "fang", "glaive", "pike", "trident", "scepter", "dirk",
            "stiletto", "sai", "stick", "lash",
        ])
    {
        return Some(EquipSlot::Weapon);
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum UpgradeStatus {
    /// Better than equipped AND equippable at current character level.
    Upgrade,
    /// Better than equipped, but requires a higher character level.
    FutureUpgrade { req_level: i32 },
    /// Close trade-off (within ±5%) or flagged by sustain protection.
    Sidegrade,
    /// Filtered out by an active recommendation rule (e.g. weapon class, offhand style).
    Incompatible { reason: String },
    /// Worse than currently equipped gear (or outranked when `best_per_slot_only` is on).
    NotUpgrade,
}

impl UpgradeStatus {
    pub fn is_any_upgrade(&self) -> bool {
        matches!(self, Self::Upgrade | Self::FutureUpgrade { .. })
    }

    pub fn is_now_upgrade(&self) -> bool {
        matches!(self, Self::Upgrade)
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(super) struct UpgradeVerdict<'a> {
    #[allow(dead_code)]
    pub slot: EquipSlot,
    pub target_slot_name: &'static str,
    pub status: UpgradeStatus,
    pub cand_score: f32,
    pub eq_score: f32,
    pub score_delta: f32,
    pub pct_delta: f32,
    pub is_best_in_bag: bool,
    pub slot_rank: Option<u8>,
    pub warning: Option<String>,
    pub equipped: Option<&'a GearItem>,
}

/// Pre-computed scores for all 12 canonical equipped slots.
pub(super) struct EquippedScores {
    pub scores: [f32; 12],
    pub off_is_weapon: bool,
}

impl EquippedScores {
    pub fn from_canonical(canonical: &[Option<&GearItem>; 12], w: &StatWeights) -> Self {
        let mut scores = [0.0_f32; 12];
        for (i, slot) in canonical.iter().enumerate() {
            if let Some(g) = slot {
                scores[i] = score_stats_with(&g.stats, w);
            }
        }
        let off_is_weapon = canonical[9].map_or(false, |o| {
            o.item_type == 6 || (o.item_type != 7 && o.stats.base_max_dam > 0)
        });
        Self {
            scores,
            off_is_weapon,
        }
    }
}

/// Owned upgrade verdict stored in `InventoryCache`.
#[derive(Clone, Debug)]
pub(super) struct CachedVerdict {
    pub slot: EquipSlot,
    pub target_slot_name: &'static str,
    pub canonical_idx: Option<usize>,
    pub status: UpgradeStatus,
    pub cand_score: f32,
    pub eq_score: f32,
    pub score_delta: f32,
    pub pct_delta: f32,
    pub is_best_in_bag: bool,
    pub slot_rank: Option<u8>,
    pub warning: Option<String>,
}

impl CachedVerdict {
    /// Short `L` / `R` side tag for dual-slot equipment (Rings & Weapons).
    pub fn dual_slot_tag(&self) -> Option<&'static str> {
        match self.target_slot_name {
            "Left Ring" | "Main Hand (Left)" => Some("L"),
            "Right Ring" | "Off Hand (Right)" => Some("R"),
            _ => None,
        }
    }

    /// Convert to a borrowed `UpgradeVerdict` lazily when rendering a hovered tooltip.
    pub fn with_equipped<'a>(&self, canonical: &[Option<&'a GearItem>; 12]) -> UpgradeVerdict<'a> {
        UpgradeVerdict {
            slot: self.slot,
            target_slot_name: self.target_slot_name,
            status: self.status.clone(),
            cand_score: self.cand_score,
            eq_score: self.eq_score,
            score_delta: self.score_delta,
            pct_delta: self.pct_delta,
            is_best_in_bag: self.is_best_in_bag,
            slot_rank: self.slot_rank,
            warning: self.warning.clone(),
            equipped: self.canonical_idx.and_then(|i| canonical[i]),
        }
    }
}

fn compute_pct_delta(cand: f32, eq: f32) -> f32 {
    if eq > 1.0 {
        ((cand - eq) / eq) * 100.0
    } else if cand > 0.5 {
        100.0
    } else {
        0.0
    }
}

/// 2-pass batch evaluator:
/// - Pass 1: Score every equippable inventory item and apply compatibility/rule filters.
/// - Pass 2: Rank upgrades per slot, perform smart 2-slot assignment for Rings & Dual Weapons,
///   tag `#1 Best in bag`, and apply `best_per_slot_only` if enabled.
pub(super) fn evaluate_inventory_batch(
    items: &[InventoryItem],
    canonical: &[Option<&GearItem>; 12],
    player_level: i32,
    active_build: BuildArchetype,
    ctx: &BuildContext,
    prefs: &GearRecPrefs,
) -> Vec<Option<CachedVerdict>> {
    let weights = effective_weights(active_build, prefs);
    let eq_scores = EquippedScores::from_canonical(canonical, &weights);

    // Resolve allowed weapon mask if `match_weapon_type` is enabled
    let allowed_weapons = prefs.custom_weapons.unwrap_or(ctx.preferred_weapons);
    let any_weapon_pref = allowed_weapons.iter().any(|&b| b);

    let mut verdicts: Vec<Option<CachedVerdict>> = Vec::with_capacity(items.len());

    // ── Pass 1: Per-item evaluation ──
    for item in items {
        let Some(slot) = infer_equip_slot(item) else {
            verdicts.push(None);
            continue;
        };

        let cand_score = score_stats_with(&item.stats, &weights);
        let (target_slot_name, canonical_idx) = match slot {
            EquipSlot::Ring => match (canonical[10], canonical[11]) {
                (None, _) => ("Left Ring", Some(10)),
                (_, None) => ("Right Ring", Some(11)),
                (Some(_), Some(_)) => {
                    if eq_scores.scores[10] <= eq_scores.scores[11] {
                        ("Left Ring", Some(10))
                    } else {
                        ("Right Ring", Some(11))
                    }
                }
            },
            EquipSlot::Weapon => match (canonical[8], canonical[9]) {
                (None, _) => ("Main Hand (Left)", Some(8)),
                (Some(_), Some(_)) if eq_scores.off_is_weapon => {
                    if eq_scores.scores[8] <= eq_scores.scores[9] {
                        ("Main Hand (Left)", Some(8))
                    } else {
                        ("Off Hand (Right)", Some(9))
                    }
                }
                (Some(_), _) => ("Main Hand (Left)", Some(8)),
            },
            other => {
                let ord = other.canonical_order().unwrap_or(0) as usize;
                (other.label(), Some(ord))
            }
        };

        let eq_item = canonical_idx.and_then(|i| canonical[i]);
        let eq_score = canonical_idx.map_or(0.0, |i| eq_scores.scores[i]);
        let delta = cand_score - eq_score;
        let pct_delta = compute_pct_delta(cand_score, eq_score);

        // Rule checks (incompatibility)
        let mut incompat_reason: Option<String> = None;

        if prefs.match_weapon_type && slot == EquipSlot::Weapon && any_weapon_pref {
            let wk = classify_weapon_kind(&item.base_name);
            let is_allowed = wk.index().map_or(false, |w_idx| allowed_weapons[w_idx]);
            if !is_allowed {
                let expected = if let Some(cw) = prefs.custom_weapons {
                    let names: Vec<&str> = WeaponKind::SELECTABLE
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| cw[*i])
                        .map(|(_, w)| w.singular())
                        .collect();
                    if names.is_empty() {
                        "none".to_string()
                    } else {
                        names.join("/")
                    }
                } else {
                    ctx.preferred_weapon_summary()
                };
                incompat_reason = Some(format!(
                    "{} doesn't match {expected} build",
                    wk.singular()
                ));
            }
        }

        if incompat_reason.is_none() && prefs.respect_offhand_style {
            if slot == EquipSlot::Shield && ctx.offhand_style == OffhandStyle::DualWield {
                incompat_reason = Some("Shield (Dual Wield build)".into());
            }
        }

        if incompat_reason.is_none()
            && prefs.enchanted_only
            && !item.is_artifact
            && item.enchants.is_empty()
        {
            incompat_reason = Some("Unenchanted base item".into());
        }

        if incompat_reason.is_none()
            && prefs.ignore_broken
            && item.max_durability > 0
            && durability_pct_raw(item.durability, item.max_durability) < 10.0
        {
            incompat_reason = Some("Broken (<10% durability)".into());
        }

        let is_future = item.item_level > 0 && player_level > 0 && item.item_level > player_level;
        if incompat_reason.is_none() && is_future {
            if !prefs.include_future_upgrades {
                incompat_reason = Some(format!("Requires Lv.{} (future hidden)", item.item_level));
            } else if prefs.max_level_ahead > 0
                && (item.item_level - player_level) > prefs.max_level_ahead as i32
            {
                incompat_reason = Some(format!(
                    "Requires Lv.{} (>{} lvls ahead)",
                    item.item_level, prefs.max_level_ahead
                ));
            }
        }

        let mut warning: Option<String> = None;
        let min_pct = prefs.min_upgrade_pct as f32;

        let status = if let Some(reason) = incompat_reason {
            UpgradeStatus::Incompatible { reason }
        } else if delta > 0.5 && (eq_score <= 1.0 || pct_delta >= min_pct) {
            // Check sustain protection if enabled
            if prefs.protect_sustain {
                if let Some(eq) = eq_item {
                    let vamp_loss = eq.stats.vampire - item.stats.vampire;
                    let soak_loss = eq.stats.soaking - item.stats.soaking;
                    if vamp_loss >= 2 {
                        warning = Some(format!("Drops Vampire (-{vamp_loss}%)"));
                    } else if soak_loss >= 2 {
                        warning = Some(format!("Drops Soaking (-{soak_loss}%)"));
                    }
                }
            }
            if warning.is_some() && !is_future && pct_delta < 15.0 {
                if prefs.show_sidegrades {
                    UpgradeStatus::Sidegrade
                } else {
                    UpgradeStatus::NotUpgrade
                }
            } else if is_future {
                UpgradeStatus::FutureUpgrade {
                    req_level: item.item_level,
                }
            } else {
                UpgradeStatus::Upgrade
            }
        } else if prefs.show_sidegrades
            && !is_future
            && eq_score > 1.0
            && cand_score > 1.0
            && pct_delta.abs() <= 5.0
            && delta.abs() >= 0.1
        {
            UpgradeStatus::Sidegrade
        } else {
            UpgradeStatus::NotUpgrade
        };

        verdicts.push(Some(CachedVerdict {
            slot,
            target_slot_name,
            canonical_idx,
            status,
            cand_score,
            eq_score,
            score_delta: delta,
            pct_delta,
            is_best_in_bag: false,
            slot_rank: None,
            warning,
        }));
    }

    // ── Pass 2: Per-slot ranking & smart dual-slot assignment ──
    let dual_weapon = eq_scores.off_is_weapon || ctx.offhand_style == OffhandStyle::DualWield;

    // Rank equippable-now upgrades and future upgrades separately so a future Lv.360 item
    // never hides the best equippable-now upgrade.
    for future_pass in [false, true] {
        // Group indices by EquipSlot
        let mut by_slot: std::collections::HashMap<EquipSlot, Vec<usize>> =
            std::collections::HashMap::new();
        for (idx, v_opt) in verdicts.iter().enumerate() {
            let Some(v) = v_opt else { continue };
            let matches_tier = if future_pass {
                matches!(v.status, UpgradeStatus::FutureUpgrade { .. })
            } else {
                matches!(v.status, UpgradeStatus::Upgrade)
            };
            if matches_tier {
                by_slot.entry(v.slot).or_default().push(idx);
            }
        }

        for (slot, mut indices) in by_slot {
            // Sort descending by candidate score (then score_delta)
            indices.sort_by(|&a, &b| {
                let va = verdicts[a].as_ref().unwrap();
                let vb = verdicts[b].as_ref().unwrap();
                vb.cand_score
                    .partial_cmp(&va.cand_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            let is_dual = slot == EquipSlot::Ring || (slot == EquipSlot::Weapon && dual_weapon);
            if is_dual {
                let (idx_l, idx_r, name_l, name_r) = if slot == EquipSlot::Ring {
                    (10usize, 11usize, "Left Ring", "Right Ring")
                } else {
                    (8usize, 9usize, "Main Hand (Left)", "Off Hand (Right)")
                };
                // Determine weaker & stronger equipped slots
                let (weak_i, weak_name, strong_i, strong_name) =
                    if eq_scores.scores[idx_l] <= eq_scores.scores[idx_r] {
                        (idx_l, name_l, idx_r, name_r)
                    } else {
                        (idx_r, name_r, idx_l, name_l)
                    };

                // #1 targets weak slot
                if let Some(&first_idx) = indices.first() {
                    if let Some(v) = verdicts[first_idx].as_mut() {
                        v.is_best_in_bag = true;
                        v.slot_rank = Some(1);
                        v.canonical_idx = Some(weak_i);
                        v.target_slot_name = weak_name;
                    }
                }
                // #2 checks if it ALSO beats the stronger slot
                let mut kept_second = false;
                if let Some(&second_idx) = indices.get(1) {
                    if let Some(v) = verdicts[second_idx].as_mut() {
                        let strong_score = eq_scores.scores[strong_i];
                        let d2 = v.cand_score - strong_score;
                        let p2 = compute_pct_delta(v.cand_score, strong_score);
                        if d2 > 0.5 && (strong_score <= 1.0 || p2 >= prefs.min_upgrade_pct as f32) {
                            v.canonical_idx = Some(strong_i);
                            v.target_slot_name = strong_name;
                            v.eq_score = strong_score;
                            v.score_delta = d2;
                            v.pct_delta = p2;
                            v.is_best_in_bag = true;
                            v.slot_rank = Some(2);
                            kept_second = true;
                        } else {
                            v.slot_rank = Some(2);
                        }
                    }
                }
                let start_demote = if kept_second { 2 } else { 1 };
                for (rank_offset, &idx) in indices.iter().enumerate().skip(start_demote) {
                    if let Some(v) = verdicts[idx].as_mut() {
                        v.slot_rank = Some((rank_offset + 1).min(255) as u8);
                        if prefs.best_per_slot_only {
                            v.status = UpgradeStatus::NotUpgrade;
                            v.warning = Some("Outranked by better item in bag".into());
                        }
                    }
                }
            } else {
                for (rank, &idx) in indices.iter().enumerate() {
                    if let Some(v) = verdicts[idx].as_mut() {
                        v.slot_rank = Some((rank + 1).min(255) as u8);
                        if rank == 0 {
                            v.is_best_in_bag = true;
                        } else if prefs.best_per_slot_only {
                            v.status = UpgradeStatus::NotUpgrade;
                            v.warning = Some("Outranked by #1 item in bag".into());
                        }
                    }
                }
            }
        }
    }

    verdicts
}

fn durability_pct_raw(dur: i32, max_dur: i32) -> f32 {
    if max_dur > 0 {
        (dur as f32 / max_dur as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct WeightedStatDelta {
    pub kind: StatKind,
    pub delta: i32,
    pub weighted_impact: f32,
    pub ignored: bool,
}

/// Compute stat-by-stat deltas (`candidate - equipped`) sorted by descending
/// absolute weighted impact so the most build-relevant changes appear first.
pub(super) fn weighted_stat_deltas(
    cand: &GearStats,
    eq: &GearStats,
    weights: &StatWeights,
    prefs: &GearRecPrefs,
) -> Vec<WeightedStatDelta> {
    let mut diffs = Vec::new();
    let cand_avg = (cand.base_min_dam + cand.base_max_dam) / 2;
    let eq_avg = (eq.base_min_dam + eq.base_max_dam) / 2;
    if cand_avg != eq_avg {
        let d = cand_avg - eq_avg;
        let w = weights.weight_for_kind(StatKind::BaseDamage);
        diffs.push(WeightedStatDelta {
            kind: StatKind::BaseDamage,
            delta: d,
            weighted_impact: d as f32 * w,
            ignored: prefs.priority(StatWeightKey::WeaponDmg) == StatPriority::Off,
        });
    }
    let pairs: [(StatKind, i32, i32); 23] = [
        (StatKind::BonusDamage, cand.bonus_dam, eq.bonus_dam),
        (StatKind::Strength, cand.str_stat, eq.str_stat),
        (StatKind::Dexterity, cand.dex, eq.dex),
        (StatKind::Constitution, cand.con, eq.con),
        (StatKind::Intelligence, cand.int_stat, eq.int_stat),
        (StatKind::ChanceToHit, cand.chth, eq.chth),
        (StatKind::ArmorClass, cand.ac, eq.ac),
        (StatKind::Absorption, cand.abs, eq.abs),
        (StatKind::ChanceToCast, cand.chtc, eq.chtc),
        (StatKind::MagicDamage, cand.mag_dam, eq.mag_dam),
        (StatKind::Health, cand.hp, eq.hp),
        (StatKind::Mana, cand.mp, eq.mp),
        (StatKind::HpRegen, cand.hp_regen, eq.hp_regen),
        (StatKind::MpRegen, cand.mp_regen, eq.mp_regen),
        (StatKind::FireResist, cand.fire_res, eq.fire_res),
        (StatKind::ColdResist, cand.cold_res, eq.cold_res),
        (StatKind::LightningResist, cand.light_res, eq.light_res),
        (StatKind::Vampire, cand.vampire, eq.vampire),
        (StatKind::Reflection, cand.reflection, eq.reflection),
        (StatKind::Soaking, cand.soaking, eq.soaking),
        (StatKind::ManaSteal, cand.mana_steal, eq.mana_steal),
        (StatKind::Suppression, cand.suppression, eq.suppression),
        (StatKind::CarryWeight, cand.carry_weight, eq.carry_weight),
    ];
    for (kind, c, e) in pairs {
        if c != e {
            let d = c - e;
            let w = weights.weight_for_kind(kind);
            let key = StatWeightKey::from_stat_kind(kind);
            diffs.push(WeightedStatDelta {
                kind,
                delta: d,
                weighted_impact: d as f32 * w,
                ignored: prefs.priority(key) == StatPriority::Off,
            });
        }
    }
    diffs.sort_by(|a, b| {
        b.weighted_impact
            .abs()
            .partial_cmp(&a.weighted_impact.abs())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.delta.abs().cmp(&a.delta.abs()))
    });
    diffs
}

/// Format a stat delta label for the comparison tooltip.
pub(super) fn format_delta(kind: StatKind, delta: i32) -> String {
    let sign = if delta > 0 { "+" } else { "" };
    let name = match kind {
        StatKind::BaseDamage => "Avg Damage",
        StatKind::BonusDamage => "Damage",
        StatKind::Strength => "Strength",
        StatKind::Dexterity => "Dexterity",
        StatKind::Constitution => "Constitution",
        StatKind::Intelligence => "Intelligence",
        StatKind::ChanceToHit => "Chance to Hit",
        StatKind::ArmorClass => "Armor Class",
        StatKind::Absorption => "Absorption",
        StatKind::ChanceToCast => "Chance to Cast",
        StatKind::MagicDamage => "Magic Damage",
        StatKind::Health => "Health",
        StatKind::Mana => "Mana",
        StatKind::HpRegen => "HP Regen",
        StatKind::MpRegen => "MP Regen",
        StatKind::FireResist => "Fire Resist",
        StatKind::ColdResist => "Cold Resist",
        StatKind::LightningResist => "Lightning Resist",
        StatKind::Vampire => "Vampire %",
        StatKind::Reflection => "Reflection %",
        StatKind::Soaking => "Soaking %",
        StatKind::ManaSteal => "Mana Steal %",
        StatKind::Suppression => "Suppression %",
        StatKind::CarryWeight => "Carry Weight",
    };
    format!("{sign}{delta} {name}")
}

#[allow(dead_code)]
fn _keep_durability_import(item: &GearItem) -> f32 {
    durability_pct(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::{SkillInfo, StatRow};

    #[test]
    fn exact_item_type_maps_darkswords_slots() {
        let fenix_flame = InventoryItem {
            base_name: "Fenix Flame".into(),
            item_type: 2,
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&fenix_flame), Some(EquipSlot::Neck));

        let fenix_head = InventoryItem {
            base_name: "Fenix Head".into(),
            item_type: 1,
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&fenix_head), Some(EquipSlot::Head));

        let robe = InventoryItem {
            base_name: "Barbarians Robe".into(),
            item_type: 3,
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&robe), Some(EquipSlot::Cloak));

        let grindstone = InventoryItem {
            base_name: "Perfect Grindstone".into(),
            item_type: 14,
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&grindstone), None);
    }

    #[test]
    fn detect_build_is_immune_to_temporary_magic_buffs() {
        let mut snap = GameSnapshot::default();
        snap.stats.dex = StatRow { base: 16, guild: 64, eq: 309, magic: 896, total: 1285, ..Default::default() };
        snap.stats.str_stat = StatRow { base: 8, guild: 64, eq: 38, magic: 1104, total: 1214, ..Default::default() };
        snap.skills = vec![
            SkillInfo { name: "Backstab".into(), level: 17 },
            SkillInfo { name: "Dual Weapon".into(), level: 40 },
        ]
        .into();
        snap.gear.push(GearItem {
            slot_order: 8,
            item_type: 6,
            base_name: "Dagger of Fighting [280]".into(),
            stats: GearStats { base_min_dam: 58, base_max_dam: 90, ..Default::default() },
            ..Default::default()
        });
        snap.gear.push(GearItem {
            slot_order: 9,
            item_type: 6,
            base_name: "Dagger of Fighting [280]".into(),
            stats: GearStats { base_min_dam: 58, base_max_dam: 90, ..Default::default() },
            ..Default::default()
        });
        let ctx = detect_build(&snap);
        assert_eq!(ctx.archetype, BuildArchetype::DexMelee);
        assert_eq!(ctx.offhand_style, OffhandStyle::DualWield);
        assert!(ctx.preferred_weapons[WeaponKind::Dagger as usize]);
        assert!(!ctx.preferred_weapons[WeaponKind::Axe as usize]);
    }

    #[test]
    fn calibrated_weights_prevent_secondary_stat_swamping() {
        let prefs = GearRecPrefs::default();
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Equipped +44 DEX boots vs bag +577 AC / +504 HP / +2% Mana Steal boots
        let eq_boots = GearStats { dex: 44, ..Default::default() };
        let bag_boots = GearStats { ac: 577, hp: 504, mana_steal: 2, ..Default::default() };
        assert!(score_stats_with(&eq_boots, &w) > score_stats_with(&bag_boots, &w));

        // Equipped +30 CON / +30 DEX / 4% Soaking neck vs bag +436 CHTH Fenix Flame
        let eq_neck = GearStats { con: 30, dex: 30, soaking: 4, ..Default::default() };
        let bag_neck = GearStats { abs: 6, ac: 17, con: 18, dex: 12, chth: 436, ..Default::default() };
        assert!(score_stats_with(&eq_neck, &w) > score_stats_with(&bag_neck, &w));

        // In Balanced focus, bag +70 DEX helm beats equipped +74 dam / 7% reflection helm
        // (whereas in PvE focus, flat Damage outscores DEX 1-for-1).
        let mut bal_prefs = GearRecPrefs::default();
        bal_prefs.content_focus = ContentFocus::Balanced;
        let w_bal = effective_weights(BuildArchetype::DexMelee, &bal_prefs);
        let eq_helm = GearStats { bonus_dam: 74, reflection: 7, ..Default::default() };
        let bag_helm = GearStats { dex: 70, ..Default::default() };
        assert!(score_stats_with(&bag_helm, &w_bal) > score_stats_with(&eq_helm, &w_bal));
    }

    #[test]
    fn pve_dex_flat_damage_beats_agility_armor() {
        let mut prefs = GearRecPrefs::default();
        prefs.content_focus = ContentFocus::PvE;
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Armor of Fighting 0.4 [300] (+118 Damage) vs
        // Armor of Agility 0.4 [280] (+110 DEX, +60 Absorption, +11 INT)
        let armor_of_fighting = GearStats {
            bonus_dam: 118,
            ..Default::default()
        };
        let armor_of_agility = GearStats {
            dex: 110,
            abs: 60,
            int_stat: 11,
            ..Default::default()
        };

        let fighting_score = score_stats_with(&armor_of_fighting, &w);
        let agility_score = score_stats_with(&armor_of_agility, &w);
        assert!(
            fighting_score > agility_score,
            "Expected Armor of Fighting ({fighting_score:.1}) to outscore Armor of Agility ({agility_score:.1}) in Agile / DEX PvE"
        );
    }

    #[test]
    fn pve_dex_strength_gloves_beat_creators_violence_filler() {
        let mut prefs = GearRecPrefs::default();
        prefs.content_focus = ContentFocus::PvE;
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Gloves of Strength 0.4 [300] (+38 STR) vs
        // Creators Gloves [300] of Violence +27 (+22 Damage, +23 AC, +5 Absorption)
        let gloves_of_strength = GearStats {
            str_stat: 38,
            ..Default::default()
        };
        let creators_violence = GearStats {
            bonus_dam: 22,
            ac: 23,
            abs: 5,
            ..Default::default()
        };

        let str_score = score_stats_with(&gloves_of_strength, &w);
        let violence_score = score_stats_with(&creators_violence, &w);
        assert!(
            str_score > violence_score,
            "Expected Gloves of Strength ({str_score:.1}) to outscore Creators Gloves of Violence ({violence_score:.1}) in Agile / DEX PvE"
        );
    }

    #[test]
    fn pve_dex_quickness_suppression_gloves_beat_strength_gloves() {
        let mut prefs = GearRecPrefs::default();
        prefs.content_focus = ContentFocus::PvE;
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Creators Gloves [300] of Quickness +56 of Suppression +41 (+39 DEX, +15% Suppression) vs
        // Gloves of Strength 0.4 [300] (+38 STR)
        let creators_quickness = GearStats {
            dex: 39,
            suppression: 15,
            ..Default::default()
        };
        let gloves_of_strength = GearStats {
            str_stat: 38,
            ..Default::default()
        };

        let quickness_score = score_stats_with(&creators_quickness, &w);
        let str_score = score_stats_with(&gloves_of_strength, &w);
        assert!(
            quickness_score > str_score,
            "Expected Creators Gloves of Quickness+Suppression ({quickness_score:.1}) to outscore Gloves of Strength ({str_score:.1}) in Agile / DEX PvE"
        );
    }

    #[test]
    fn pve_dex_cloak_of_fighting_beats_cloak_of_agility() {
        let mut prefs = GearRecPrefs::default();
        prefs.content_focus = ContentFocus::PvE;
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Cloak of Fighting 1.0 [300] (+68 Damage) vs Cloak of Agility 0.4 [280] (+44 DEX)
        let cloak_of_fighting = GearStats {
            bonus_dam: 68,
            ..Default::default()
        };
        let cloak_of_agility = GearStats {
            dex: 44,
            ..Default::default()
        };

        let fighting_score = score_stats_with(&cloak_of_fighting, &w);
        let agility_score = score_stats_with(&cloak_of_agility, &w);
        assert!(
            fighting_score > agility_score,
            "Expected Cloak of Fighting ({fighting_score:.1}) to outscore Cloak of Agility ({agility_score:.1}) in Agile / DEX PvE"
        );
    }

    #[test]
    fn pve_dex_flat_damage_beats_defensive_soaking_jacket() {
        let mut prefs = GearRecPrefs::default();
        prefs.content_focus = ContentFocus::PvE;
        let w = effective_weights(BuildArchetype::DexMelee, &prefs);

        // Armor of Fighting 0.4 [300] (+118 flat Damage) vs
        // Sovereigns Magic Jacket [240] (+16% Soaking, +18 DEX, +37 AC, +21 Absorption)
        let armor_of_fighting = GearStats {
            bonus_dam: 118,
            ..Default::default()
        };
        let sovereigns_jacket = GearStats {
            soaking: 16,
            dex: 18,
            ac: 37,
            abs: 21,
            ..Default::default()
        };

        let fighting_score = score_stats_with(&armor_of_fighting, &w);
        let jacket_score = score_stats_with(&sovereigns_jacket, &w);
        assert!(
            fighting_score > jacket_score,
            "Expected Armor of Fighting ({fighting_score:.1}) to outscore Sovereigns Magic Jacket ({jacket_score:.1}) in Agile / DEX PvE"
        );
    }

    #[test]
    fn weapon_lock_and_dual_slot_optimal_assignment() {
        let weak_ring = GearItem {
            slot_order: 11,
            slot: "Right Ring".into(),
            item_type: 11,
            base_name: "Ring [260]".into(),
            stats: GearStats { dex: 20, ..Default::default() },
            ..Default::default()
        };
        let strong_ring = GearItem {
            slot_order: 10,
            slot: "Left Ring".into(),
            item_type: 11,
            base_name: "Ring [280]".into(),
            stats: GearStats { dex: 35, ..Default::default() },
            ..Default::default()
        };
        let eq_dagger = GearItem {
            slot_order: 8,
            slot: "Main Hand".into(),
            item_type: 6,
            base_name: "Dagger [280]".into(),
            stats: GearStats { base_min_dam: 50, base_max_dam: 80, ..Default::default() },
            ..Default::default()
        };
        let mut canonical: [Option<&GearItem>; 12] = [None; 12];
        canonical[8] = Some(&eq_dagger);
        canonical[10] = Some(&strong_ring);
        canonical[11] = Some(&weak_ring);

        let items = vec![
            InventoryItem {
                item_type: 11,
                base_name: "Ring A [300]".into(),
                item_level: 300,
                stats: GearStats { dex: 60, ..Default::default() },
                ..Default::default()
            },
            InventoryItem {
                item_type: 11,
                base_name: "Ring B [300]".into(),
                item_level: 300,
                stats: GearStats { dex: 50, ..Default::default() },
                ..Default::default()
            },
            InventoryItem {
                item_type: 6,
                base_name: "Fenix Axe [300]".into(),
                item_level: 300,
                stats: GearStats { base_min_dam: 120, base_max_dam: 180, ..Default::default() },
                ..Default::default()
            },
            InventoryItem {
                item_type: 6,
                base_name: "Fenix Wings".into(),
                item_level: 340,
                stats: GearStats { base_min_dam: 86, base_max_dam: 108, ..Default::default() },
                ..Default::default()
            },
        ];

        let mut ctx = BuildContext {
            archetype: BuildArchetype::DexMelee,
            reason: "DEX".into(),
            preferred_weapons: [false; 6],
            offhand_style: OffhandStyle::DualWield,
        };
        ctx.preferred_weapons[WeaponKind::Dagger as usize] = true;

        let prefs = GearRecPrefs::default();
        let out = evaluate_inventory_batch(
            &items,
            &canonical,
            306,
            BuildArchetype::DexMelee,
            &ctx,
            &prefs,
        );

        let v0 = out[0].as_ref().unwrap();
        let v1 = out[1].as_ref().unwrap();
        let v2 = out[2].as_ref().unwrap();
        let v3 = out[3].as_ref().unwrap();

        // Ring A (#1) -> Right Ring (weaker), Ring B (#2) -> Left Ring (stronger), both best-in-bag!
        assert_eq!(v0.target_slot_name, "Right Ring");
        assert!(v0.is_best_in_bag);
        assert_eq!(v1.target_slot_name, "Left Ring");
        assert!(v1.is_best_in_bag);

        // Fenix Axe & Fenix Wings (WeaponKind::Other) both blocked by weapon lock
        assert!(matches!(v2.status, UpgradeStatus::Incompatible { .. }));
        assert!(matches!(v3.status, UpgradeStatus::Incompatible { .. }));
    }

    #[test]
    fn pve_dex_agility_075_320_necklace_is_future_upgrade_over_04_300() {
        let eq_neck = GearItem {
            slot_order: 1,
            slot: "Neck".into(),
            item_type: 2,
            base_name: "Necklace of Agility 0.4 [300]".into(),
            enchants: "of Might +27 of Soaking +14".into(),
            item_level: 300,
            stats: GearStats {
                con: 30,
                dex: 30,
                soaking: 4,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut canonical: [Option<&GearItem>; 12] = [None; 12];
        canonical[1] = Some(&eq_neck);

        let inv_items = vec![InventoryItem {
            item_type: 2,
            base_name: "Necklace of Agility 0.75 [320]".into(),
            enchants: "of Sorcery +27 of Flames +44".into(),
            item_level: 320,
            stats: GearStats {
                dex: 40,
                mp: 334,
                fire_res: 487,
                ..Default::default()
            },
            ..Default::default()
        }];

        let mut ctx = BuildContext {
            archetype: BuildArchetype::DexMelee,
            reason: "DEX • Dual Daggers".into(),
            preferred_weapons: [false; 6],
            offhand_style: OffhandStyle::DualWield,
        };
        ctx.preferred_weapons[WeaponKind::Dagger as usize] = true;

        let prefs = GearRecPrefs::default();
        let out = evaluate_inventory_batch(
            &inv_items,
            &canonical,
            317,
            BuildArchetype::DexMelee,
            &ctx,
            &prefs,
        );

        let v = out[0].as_ref().expect("necklace should be evaluated");
        assert_eq!(v.target_slot_name, "Neck");
        assert_eq!(
            v.status,
            UpgradeStatus::FutureUpgrade { req_level: 320 },
            "Expected Necklace of Agility 0.75 [320] (score {:.2}) to be FutureUpgrade over 0.4 [300] (score {:.2}, delta {:+.2}, {:+.1}%)",
            v.cand_score,
            v.eq_score,
            v.score_delta,
            v.pct_delta
        );
        assert!(v.score_delta > 0.0);
        assert!(v.pct_delta >= prefs.min_upgrade_pct as f32);
    }
}
