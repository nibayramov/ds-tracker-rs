//! Automatic character build detection, inventory equipment slot inference,
//! and build-weighted gear upgrade evaluation.

use crate::app::state::BuildArchetype;
use crate::reader::{GameSnapshot, GearItem, GearStats, InventoryItem};

use super::model::{StatKind, StatValue};

#[derive(Clone, Debug)]
pub(super) struct DetectedBuild {
    pub archetype: BuildArchetype,
    pub reason: String,
}

/// Automatically detect the player's build from primary stat allocation (`base + guild`),
/// equipped weapons/shield, and spellbook signals.
pub(super) fn detect_build(snap: &GameSnapshot) -> DetectedBuild {
    let str_v = (snap.stats.str_stat.base + snap.stats.str_stat.guild)
        .max(snap.stats.str_stat.computed_total());
    let dex_v = (snap.stats.dex.base + snap.stats.dex.guild).max(snap.stats.dex.computed_total());
    let int_v = (snap.stats.int_stat.base + snap.stats.int_stat.guild)
        .max(snap.stats.int_stat.computed_total());
    let con_v = (snap.stats.con.base + snap.stats.con.guild).max(snap.stats.con.computed_total());

    let mut has_dagger = false;
    let mut has_staff = false;
    let mut has_shield = false;
    let mut weapon_count = 0usize;

    for g in &snap.gear {
        let lower = g.base_name.to_ascii_lowercase();
        if g.slot_order == 8 || g.slot_order == 9 {
            if g.stats.base_max_dam > 0 {
                weapon_count += 1;
            }
            if lower.contains("dagger") || lower.contains("knife") || lower.contains("fang") {
                has_dagger = true;
            }
            if lower.contains("staff") || lower.contains("wand") || lower.contains("orb") {
                has_staff = true;
            }
            if lower.contains("shield") || lower.contains("buckler") || lower.contains("aegis") {
                has_shield = true;
            }
        }
    }

    let mut dex_score = dex_v as f32;
    let str_score = str_v as f32;
    let mut int_score = int_v as f32;
    let mut con_score = con_v as f32 * 0.85; // CON is a secondary stat for most builds

    if has_dagger {
        dex_score *= 1.20;
    }
    if weapon_count >= 2 && dex_v >= str_v {
        dex_score *= 1.10;
    }
    if has_staff || snap.spells.len() >= 8 {
        int_score *= 1.20;
    }
    if has_shield {
        con_score *= 1.25;
    }

    let max_score = dex_score.max(str_score).max(int_score).max(con_score);
    if max_score <= 0.0 {
        return DetectedBuild {
            archetype: BuildArchetype::Hybrid,
            reason: "No character stats yet".into(),
        };
    }

    if dex_score >= max_score && dex_score >= str_score * 1.05 && dex_score >= int_score * 1.05 {
        let tag = if has_dagger && weapon_count >= 2 {
            "Dual Daggers"
        } else if has_dagger {
            "Dagger"
        } else {
            "High DEX"
        };
        DetectedBuild {
            archetype: BuildArchetype::DexMelee,
            reason: format!("DEX {dex_v} • {tag}"),
        }
    } else if int_score >= max_score && int_score >= str_score * 1.05 && int_score >= dex_score * 1.05
    {
        let tag = if has_staff { "Staff/Wand" } else { "Caster" };
        DetectedBuild {
            archetype: BuildArchetype::Mage,
            reason: format!("INT {int_v} • {tag}"),
        }
    } else if con_score >= max_score && has_shield {
        DetectedBuild {
            archetype: BuildArchetype::Tank,
            reason: format!("CON {con_v} • Shield"),
        }
    } else if str_score >= max_score && str_score >= dex_score * 1.05 {
        DetectedBuild {
            archetype: BuildArchetype::StrMelee,
            reason: format!("STR {str_v} • Melee"),
        }
    } else {
        DetectedBuild {
            archetype: BuildArchetype::Hybrid,
            reason: format!("STR {str_v} / DEX {dex_v} / INT {int_v}"),
        }
    }
}

#[derive(Clone, Copy)]
struct StatWeights {
    base_avg_dam: f32,
    bonus_dam: f32,
    str_stat: f32,
    dex: f32,
    con: f32,
    int_stat: f32,
    chth: f32,
    ac: f32,
    abs: f32,
    chtc: f32,
    mag_dam: f32,
    hp: f32,
    mp: f32,
    hp_regen: f32,
    mp_regen: f32,
    resist: f32,
    vampire: f32,
    reflection: f32,
    soaking: f32,
}

fn weights_for(archetype: BuildArchetype) -> StatWeights {
    match archetype {
        BuildArchetype::DexMelee => StatWeights {
            base_avg_dam: 2.2,
            bonus_dam: 1.8,
            str_stat: 0.9,
            dex: 2.8,
            con: 1.1,
            int_stat: 0.3,
            chth: 0.5,
            ac: 0.35,
            abs: 0.5,
            chtc: 0.05,
            mag_dam: 0.05,
            hp: 0.08,
            mp: 0.04,
            hp_regen: 1.0,
            mp_regen: 0.8,
            resist: 0.14,
            vampire: 14.0,
            reflection: 6.0,
            soaking: 9.0,
        },
        BuildArchetype::StrMelee => StatWeights {
            base_avg_dam: 2.3,
            bonus_dam: 1.9,
            str_stat: 2.8,
            dex: 1.0,
            con: 1.3,
            int_stat: 0.2,
            chth: 0.55,
            ac: 0.4,
            abs: 0.6,
            chtc: 0.05,
            mag_dam: 0.05,
            hp: 0.09,
            mp: 0.03,
            hp_regen: 1.2,
            mp_regen: 0.6,
            resist: 0.14,
            vampire: 14.0,
            reflection: 7.0,
            soaking: 7.0,
        },
        BuildArchetype::Mage => StatWeights {
            base_avg_dam: 0.2,
            bonus_dam: 0.1,
            str_stat: 0.1,
            dex: 0.4,
            con: 1.2,
            int_stat: 3.0,
            chth: 0.05,
            ac: 0.3,
            abs: 0.45,
            chtc: 0.7,
            mag_dam: 2.0,
            hp: 0.08,
            mp: 0.12,
            hp_regen: 0.8,
            mp_regen: 2.5,
            resist: 0.18,
            vampire: 2.0,
            reflection: 5.0,
            soaking: 13.0,
        },
        BuildArchetype::Tank => StatWeights {
            base_avg_dam: 1.0,
            bonus_dam: 0.8,
            str_stat: 1.2,
            dex: 0.8,
            con: 3.0,
            int_stat: 0.3,
            chth: 0.3,
            ac: 1.1,
            abs: 1.4,
            chtc: 0.05,
            mag_dam: 0.05,
            hp: 0.18,
            mp: 0.04,
            hp_regen: 2.2,
            mp_regen: 0.6,
            resist: 0.25,
            vampire: 10.0,
            reflection: 14.0,
            soaking: 6.0,
        },
        BuildArchetype::Hybrid => StatWeights {
            base_avg_dam: 1.6,
            bonus_dam: 1.4,
            str_stat: 1.8,
            dex: 1.8,
            con: 1.5,
            int_stat: 1.5,
            chth: 0.4,
            ac: 0.45,
            abs: 0.6,
            chtc: 0.35,
            mag_dam: 1.0,
            hp: 0.10,
            mp: 0.07,
            hp_regen: 1.2,
            mp_regen: 1.2,
            resist: 0.16,
            vampire: 10.0,
            reflection: 8.0,
            soaking: 9.0,
        },
    }
}

pub(super) fn score_stats(s: &GearStats, archetype: BuildArchetype) -> f32 {
    let w = weights_for(archetype);
    let avg_dam = if s.base_min_dam > 0 || s.base_max_dam > 0 {
        (s.base_min_dam + s.base_max_dam) as f32 * 0.5
    } else {
        0.0
    };
    avg_dam * w.base_avg_dam
        + s.bonus_dam as f32 * w.bonus_dam
        + s.str_stat as f32 * w.str_stat
        + s.dex as f32 * w.dex
        + s.con as f32 * w.con
        + s.int_stat as f32 * w.int_stat
        + s.chth as f32 * w.chth
        + s.ac as f32 * w.ac
        + s.abs as f32 * w.abs
        + s.chtc as f32 * w.chtc
        + s.mag_dam as f32 * w.mag_dam
        + s.hp as f32 * w.hp
        + s.mp as f32 * w.mp
        + s.hp_regen as f32 * w.hp_regen
        + s.mp_regen as f32 * w.mp_regen
        + (s.fire_res + s.cold_res + s.light_res) as f32 * w.resist
        + s.vampire as f32 * w.vampire
        + s.reflection as f32 * w.reflection
        + s.soaking as f32 * w.soaking
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
pub(super) fn infer_equip_slot(item: &InventoryItem) -> Option<EquipSlot> {
    // Stacked items (qty > 1) are consumables/materials, never equipment.
    if item.qty > 1 {
        return None;
    }
    let has_stats = item.stats.has_any_stats();
    let is_weapon_stats = item.stats.base_min_dam > 0 || item.stats.base_max_dam > 0;
    // Items without any combat stats and without an item level (e.g. "Crab Claw" with 45/45 dur)
    // are mob drops / crafting materials, not equipment.
    if !has_stats && (item.max_durability <= 0 || item.item_level <= 0) {
        return None;
    }

    let n = item.base_name.to_ascii_lowercase();
    let contains_any = |keys: &[&str]| keys.iter().any(|k| n.contains(k));

    if contains_any(&[
        "helm", "helmet", "hood", "crown", "hat", "cap", "circlet", "tiara", "mask", "coif",
        "diadem", "visor",
    ]) {
        return Some(EquipSlot::Head);
    }
    if contains_any(&[
        "necklace", "amulet", "pendant", "collar", "choker", "talisman", "medallion",
    ]) {
        return Some(EquipSlot::Neck);
    }
    if contains_any(&["cloak", "cape", "mantle", "shroud", "wings"]) {
        return Some(EquipSlot::Cloak);
    }
    if contains_any(&[
        "armor", "armour", "breastplate", "cuirass", "plate", "mail", "tunic", "jerkin", "vest",
        "hauberk", "brigandine", "corslet", "robe",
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
            "stiletto",
        ])
    {
        return Some(EquipSlot::Weapon);
    }
    None
}

#[derive(Clone, Debug)]
pub(super) enum UpgradeStatus {
    /// Better than equipped AND equippable at current character level.
    Upgrade,
    /// Better than equipped, but requires a higher character level.
    FutureUpgrade { req_level: i32 },
    /// Equal or worse than currently equipped gear.
    NotUpgrade,
}

impl UpgradeStatus {
    pub fn is_any_upgrade(&self) -> bool {
        matches!(self, Self::Upgrade | Self::FutureUpgrade { .. })
    }
}

#[derive(Clone, Debug)]
pub(super) struct UpgradeVerdict<'a> {
    #[allow(dead_code)]
    pub slot: EquipSlot,
    pub target_slot_name: &'static str,
    pub status: UpgradeStatus,
    pub score_delta: f32,
    pub equipped: Option<&'a GearItem>,
}

#[cfg(test)]
impl UpgradeVerdict<'_> {
    /// Short `L` / `R` side tag for dual-slot equipment (Rings & Weapons).
    pub fn dual_slot_tag(&self) -> Option<&'static str> {
        match self.target_slot_name {
            "Left Ring" | "Main Hand (Left)" => Some("L"),
            "Right Ring" | "Off Hand (Right)" => Some("R"),
            _ => None,
        }
    }
}

/// Pre-computed scores for all 12 canonical equipped slots, computed once per evaluation pass.
pub(super) struct EquippedScores {
    pub scores: [f32; 12],
    pub off_is_weapon: bool,
}

impl EquippedScores {
    pub fn from_canonical(canonical: &[Option<&GearItem>; 12], archetype: BuildArchetype) -> Self {
        let mut scores = [0.0_f32; 12];
        for (i, slot) in canonical.iter().enumerate() {
            if let Some(g) = slot {
                scores[i] = score_stats(&g.stats, archetype);
            }
        }
        let off_is_weapon = canonical[9].map_or(false, |o| o.stats.base_max_dam > 0);
        Self {
            scores,
            off_is_weapon,
        }
    }
}

/// Owned upgrade verdict stored in `InventoryCache` (no `&GearItem` borrow).
#[derive(Clone, Debug)]
pub(super) struct CachedVerdict {
    pub slot: EquipSlot,
    pub target_slot_name: &'static str,
    pub canonical_idx: Option<usize>,
    pub status: UpgradeStatus,
    pub score_delta: f32,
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
            score_delta: self.score_delta,
            equipped: self.canonical_idx.and_then(|i| canonical[i]),
        }
    }
}

/// Evaluate an inventory item using pre-computed equipped slot scores (no redundant scoring).
pub(super) fn evaluate_inventory_item_cached(
    item: &InventoryItem,
    canonical: &[Option<&GearItem>; 12],
    eq_scores: &EquippedScores,
    player_level: i32,
    archetype: BuildArchetype,
) -> Option<CachedVerdict> {
    let slot = infer_equip_slot(item)?;
    let cand_score = score_stats(&item.stats, archetype);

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

    let eq_score = canonical_idx.map_or(0.0, |i| eq_scores.scores[i]);
    let delta = cand_score - eq_score;

    let status = if delta > 0.5 {
        if item.item_level > 0 && player_level > 0 && item.item_level > player_level {
            UpgradeStatus::FutureUpgrade {
                req_level: item.item_level,
            }
        } else {
            UpgradeStatus::Upgrade
        }
    } else {
        UpgradeStatus::NotUpgrade
    };

    Some(CachedVerdict {
        slot,
        target_slot_name,
        canonical_idx,
        status,
        score_delta: delta,
    })
}

/// Evaluate whether an inventory item is an upgrade for the given build & equipped gear.
#[cfg(test)]
pub(super) fn evaluate_inventory_item<'a>(
    item: &InventoryItem,
    canonical: &[Option<&'a GearItem>; 12],
    player_level: i32,
    archetype: BuildArchetype,
) -> Option<UpgradeVerdict<'a>> {
    let slot = infer_equip_slot(item)?;
    let cand_score = score_stats(&item.stats, archetype);

    let (target_slot_name, equipped) = match slot {
        EquipSlot::Ring => {
            let left = canonical[10];
            let right = canonical[11];
            match (left, right) {
                (None, _) => ("Left Ring", None),
                (_, None) => ("Right Ring", None),
                (Some(l), Some(r)) => {
                    if score_stats(&l.stats, archetype) <= score_stats(&r.stats, archetype) {
                        ("Left Ring", Some(l))
                    } else {
                        ("Right Ring", Some(r))
                    }
                }
            }
        }
        EquipSlot::Weapon => {
            let main = canonical[8];
            let off = canonical[9];
            let off_is_weapon = off.map_or(false, |o| o.stats.base_max_dam > 0);
            match (main, off) {
                (None, _) => ("Main Hand (Left)", None),
                (Some(m), Some(o)) if off_is_weapon => {
                    if score_stats(&m.stats, archetype) <= score_stats(&o.stats, archetype) {
                        ("Main Hand (Left)", Some(m))
                    } else {
                        ("Off Hand (Right)", Some(o))
                    }
                }
                (Some(m), _) => ("Main Hand (Left)", Some(m)),
            }
        }
        other => {
            let ord = other.canonical_order().unwrap_or(0) as usize;
            (other.label(), canonical[ord])
        }
    };

    let eq_score = equipped.map_or(0.0, |e| score_stats(&e.stats, archetype));
    let delta = cand_score - eq_score;

    let status = if delta > 0.5 {
        if item.item_level > 0 && player_level > 0 && item.item_level > player_level {
            UpgradeStatus::FutureUpgrade {
                req_level: item.item_level,
            }
        } else {
            UpgradeStatus::Upgrade
        }
    } else {
        UpgradeStatus::NotUpgrade
    };

    Some(UpgradeVerdict {
        slot,
        target_slot_name,
        status,
        score_delta: delta,
        equipped,
    })
}

/// Compute stat-by-stat deltas (`candidate - equipped`) for tooltip comparison.
pub(super) fn stat_deltas(cand: &GearStats, eq: &GearStats) -> Vec<(StatKind, i32)> {
    let mut diffs = Vec::new();
    let cand_avg = (cand.base_min_dam + cand.base_max_dam) / 2;
    let eq_avg = (eq.base_min_dam + eq.base_max_dam) / 2;
    if cand_avg != eq_avg {
        diffs.push((StatKind::BaseDamage, cand_avg - eq_avg));
    }
    let pairs: [(StatKind, i32, i32); 20] = [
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
    ];
    for (kind, c, e) in pairs {
        if c != e {
            diffs.push((kind, c - e));
        }
    }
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
    };
    let _ = StatValue::Flat(delta);
    format!("{sign}{delta} {name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::StatRow;

    #[test]
    fn detects_dex_and_mage_builds() {
        let mut snap = GameSnapshot::default();
        snap.stats.dex = StatRow { base: 300, guild: 80, ..Default::default() };
        snap.stats.str_stat = StatRow { base: 100, ..Default::default() };
        snap.gear.push(GearItem {
            slot_order: 8,
            base_name: "Dagger of Fighting [280]".into(),
            stats: GearStats { base_min_dam: 50, base_max_dam: 80, ..Default::default() },
            ..Default::default()
        });
        assert_eq!(detect_build(&snap).archetype, BuildArchetype::DexMelee);

        let mut mage = GameSnapshot::default();
        mage.stats.int_stat = StatRow { base: 350, guild: 90, ..Default::default() };
        mage.stats.dex = StatRow { base: 80, ..Default::default() };
        assert_eq!(detect_build(&mage).archetype, BuildArchetype::Mage);
    }

    #[test]
    fn infers_slots_and_ignores_consumables() {
        let potion = InventoryItem {
            base_name: "Healing Potion".into(),
            qty: 9,
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&potion), None);

        let helm = InventoryItem {
            base_name: "Elven Hood [280]".into(),
            max_durability: 1000,
            stats: GearStats { dex: 40, ..Default::default() },
            ..Default::default()
        };
        assert_eq!(infer_equip_slot(&helm), Some(EquipSlot::Head));
    }

    #[test]
    fn evaluates_upgrade_and_level_gate() {
        let eq_helm = GearItem {
            slot_order: 0,
            slot: "Head".into(),
            base_name: "Old Helm [200]".into(),
            stats: GearStats { dex: 15, ..Default::default() },
            ..Default::default()
        };
        let mut canonical: [Option<&GearItem>; 12] = [None; 12];
        canonical[0] = Some(&eq_helm);

        let better_helm = InventoryItem {
            base_name: "Elven Hood [280]".into(),
            item_level: 280,
            max_durability: 2000,
            stats: GearStats { dex: 50, bonus_dam: 30, ..Default::default() },
            ..Default::default()
        };

        let v_ok = evaluate_inventory_item(&better_helm, &canonical, 300, BuildArchetype::DexMelee)
            .unwrap();
        assert!(matches!(v_ok.status, UpgradeStatus::Upgrade));
        assert!(v_ok.score_delta > 0.0);

        let v_future =
            evaluate_inventory_item(&better_helm, &canonical, 250, BuildArchetype::DexMelee)
                .unwrap();
        assert!(matches!(
            v_future.status,
            UpgradeStatus::FutureUpgrade { req_level: 280 }
        ));
    }

    #[test]
    fn dual_slot_recommends_left_or_right() {
        let strong_ring = GearItem {
            slot_order: 10,
            slot: "Left Ring".into(),
            base_name: "Ring of Agility [300]".into(),
            stats: GearStats { dex: 50, ..Default::default() },
            ..Default::default()
        };
        let weak_ring = GearItem {
            slot_order: 11,
            slot: "Right Ring".into(),
            base_name: "Ring of Agility [260]".into(),
            stats: GearStats { dex: 20, ..Default::default() },
            ..Default::default()
        };
        let mut canonical: [Option<&GearItem>; 12] = [None; 12];
        canonical[10] = Some(&strong_ring);
        canonical[11] = Some(&weak_ring);

        let cand_ring = InventoryItem {
            base_name: "Ring of Agility [280]".into(),
            item_level: 280,
            max_durability: 2000,
            stats: GearStats { dex: 35, ..Default::default() },
            ..Default::default()
        };
        let v_ring = evaluate_inventory_item(&cand_ring, &canonical, 300, BuildArchetype::DexMelee)
            .unwrap();
        assert_eq!(v_ring.target_slot_name, "Right Ring");
        assert_eq!(v_ring.dual_slot_tag(), Some("R"));

        let weak_main = GearItem {
            slot_order: 8,
            slot: "Main Hand".into(),
            base_name: "Dagger [260]".into(),
            stats: GearStats { base_min_dam: 40, base_max_dam: 60, ..Default::default() },
            ..Default::default()
        };
        let strong_off = GearItem {
            slot_order: 9,
            slot: "Off Hand".into(),
            base_name: "Dagger [300]".into(),
            stats: GearStats { base_min_dam: 60, base_max_dam: 90, ..Default::default() },
            ..Default::default()
        };
        canonical[8] = Some(&weak_main);
        canonical[9] = Some(&strong_off);

        let cand_dagger = InventoryItem {
            base_name: "Dagger [280]".into(),
            item_level: 280,
            max_durability: 2000,
            stats: GearStats { base_min_dam: 55, base_max_dam: 80, ..Default::default() },
            ..Default::default()
        };
        let v_wep = evaluate_inventory_item(&cand_dagger, &canonical, 300, BuildArchetype::DexMelee)
            .unwrap();
        assert_eq!(v_wep.target_slot_name, "Main Hand (Left)");
        assert_eq!(v_wep.dual_slot_tag(), Some("L"));
    }

    #[test]
    fn equip_slot_matches_canonical_slots() {
        assert!(EquipSlot::Head.matches_canonical(0));
        assert!(!EquipSlot::Head.matches_canonical(1));
        assert!(EquipSlot::Ring.matches_canonical(10));
        assert!(EquipSlot::Ring.matches_canonical(11));
        assert!(!EquipSlot::Ring.matches_canonical(8));
        assert!(EquipSlot::Weapon.matches_canonical(8));
        assert!(EquipSlot::Weapon.matches_canonical(9));
        assert!(!EquipSlot::Shield.matches_canonical(8));
        assert!(EquipSlot::Shield.matches_canonical(9));
        assert!(!EquipSlot::Boots.matches_canonical(99));
    }
}
