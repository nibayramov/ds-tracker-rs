//! Pure domain & presentation model for the Gear tab:
//! - Single source of truth for canonical equipment slots (`CANONICAL_SLOTS`)
//! - Strongly-typed stat metadata (`StatKind`, `StatValue`, `StatEntry`)
//! - Single-pass `GearSummary` aggregation
//! - Zero-allocation `display_name` and `parse_imbues` helpers

use eframe::egui::Color32;

use crate::reader::{GearItem, GearStats};
use crate::ui::{icons, theme};

/// Canonical equipment slot definition (indexed by `slot_order` 0..12).
#[derive(Clone, Copy, Debug)]
pub(super) struct SlotDef {
    pub name: &'static str,
    pub color: Color32,
    pub default_icon: &'static str,
}

pub(super) const CANONICAL_SLOTS: [SlotDef; 12] = [
    SlotDef { name: "Head",       color: theme::BLUE,   default_icon: icons::CROWN },
    SlotDef { name: "Neck",       color: theme::VIOLET, default_icon: icons::MEDAL },
    SlotDef { name: "Cloak",      color: theme::BLUE,   default_icon: icons::HOODIE },
    SlotDef { name: "Armor",      color: theme::BLUE,   default_icon: icons::SHIELD_CHEVRON },
    SlotDef { name: "Gloves",     color: theme::BLUE,   default_icon: icons::HAND },
    SlotDef { name: "Belt",       color: theme::BLUE,   default_icon: icons::BELT },
    SlotDef { name: "Legs",       color: theme::BLUE,   default_icon: icons::PANTS },
    SlotDef { name: "Boots",      color: theme::BLUE,   default_icon: icons::BOOT },
    SlotDef { name: "Main Hand",  color: theme::AMBER,  default_icon: icons::SWORD },
    SlotDef { name: "Off Hand",   color: theme::AMBER,  default_icon: icons::SWORD },
    SlotDef { name: "Left Ring",  color: theme::VIOLET, default_icon: icons::DIAMOND },
    SlotDef { name: "Right Ring", color: theme::VIOLET, default_icon: icons::DIAMOND },
];

pub(super) fn slot_color(slot_order: u8, slot_name: &str) -> Color32 {
    if let Some(def) = CANONICAL_SLOTS.get(slot_order as usize) {
        return def.color;
    }
    match slot_name {
        "Main Hand" | "Off Hand" => theme::AMBER,
        "Left Ring" | "Right Ring" | "Neck" => theme::VIOLET,
        _ => theme::BLUE,
    }
}

/// Lazily resolved fallback icon (only called when no in-game sprite texture is available).
pub(super) fn fallback_icon(slot_order: u8, slot_name: &str, base_name: &str) -> &'static str {
    if slot_order == 8 || slot_order == 9 || matches!(slot_name, "Main Hand" | "Off Hand") {
        let lower = base_name.to_ascii_lowercase();
        if lower.contains("dagger") || lower.contains("knife") || lower.contains("fang") {
            return icons::KNIFE;
        } else if lower.contains("axe") {
            return icons::AXE;
        } else if lower.contains("staff") || lower.contains("wand") {
            return icons::MAGIC_WAND;
        } else if lower.contains("shield") {
            return icons::SHIELD;
        }
        return icons::SWORD;
    }
    CANONICAL_SLOTS
        .get(slot_order as usize)
        .map(|d| d.default_icon)
        .unwrap_or(icons::SHIELD)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatKind {
    BaseDamage,
    BonusDamage,
    Strength,
    Dexterity,
    Constitution,
    Intelligence,
    ChanceToHit,
    ArmorClass,
    Absorption,
    ChanceToCast,
    MagicDamage,
    Health,
    Mana,
    HpRegen,
    MpRegen,
    FireResist,
    ColdResist,
    LightningResist,
    Vampire,
    Reflection,
    Soaking,
    ManaSteal,
    Suppression,
    CarryWeight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatValue {
    Flat(i32),
    Range(i32, i32),
    Percent(i32),
}

impl StatValue {
    /// Short contribution label for paperdoll badges & breakdown rows (e.g. `+45`, `2%`, `58-90`).
    pub fn badge_text(self) -> String {
        match self {
            Self::Flat(v) if v >= 0 => format!("+{v}"),
            Self::Flat(v) => v.to_string(),
            Self::Range(lo, hi) => format!("{lo}-{hi}"),
            Self::Percent(v) => format!("{v}%"),
        }
    }

    pub fn sort_key(self) -> i32 {
        match self {
            Self::Flat(v) | Self::Percent(v) => v,
            Self::Range(lo, hi) => lo + hi,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StatEntry {
    pub kind: StatKind,
    pub value: StatValue,
}

impl StatKind {
    /// Extract this stat's non-zero contribution from an item's `GearStats` in O(1).
    pub(super) fn extract(self, s: &GearStats) -> Option<StatValue> {
        match self {
            Self::BaseDamage => {
                if s.base_min_dam > 0 || s.base_max_dam > 0 {
                    Some(StatValue::Range(s.base_min_dam, s.base_max_dam))
                } else {
                    None
                }
            }
            Self::BonusDamage => (s.bonus_dam != 0).then_some(StatValue::Flat(s.bonus_dam)),
            Self::Strength => (s.str_stat != 0).then_some(StatValue::Flat(s.str_stat)),
            Self::Dexterity => (s.dex != 0).then_some(StatValue::Flat(s.dex)),
            Self::Constitution => (s.con != 0).then_some(StatValue::Flat(s.con)),
            Self::Intelligence => (s.int_stat != 0).then_some(StatValue::Flat(s.int_stat)),
            Self::ChanceToHit => (s.chth != 0).then_some(StatValue::Flat(s.chth)),
            Self::ArmorClass => (s.ac != 0).then_some(StatValue::Flat(s.ac)),
            Self::Absorption => (s.abs != 0).then_some(StatValue::Flat(s.abs)),
            Self::ChanceToCast => (s.chtc != 0).then_some(StatValue::Flat(s.chtc)),
            Self::MagicDamage => (s.mag_dam != 0).then_some(StatValue::Flat(s.mag_dam)),
            Self::Health => (s.hp != 0).then_some(StatValue::Flat(s.hp)),
            Self::Mana => (s.mp != 0).then_some(StatValue::Flat(s.mp)),
            Self::HpRegen => (s.hp_regen != 0).then_some(StatValue::Flat(s.hp_regen)),
            Self::MpRegen => (s.mp_regen != 0).then_some(StatValue::Flat(s.mp_regen)),
            Self::FireResist => (s.fire_res != 0).then_some(StatValue::Flat(s.fire_res)),
            Self::ColdResist => (s.cold_res != 0).then_some(StatValue::Flat(s.cold_res)),
            Self::LightningResist => (s.light_res != 0).then_some(StatValue::Flat(s.light_res)),
            Self::Vampire => (s.vampire != 0).then_some(StatValue::Percent(s.vampire)),
            Self::Reflection => (s.reflection != 0).then_some(StatValue::Percent(s.reflection)),
            Self::Soaking => (s.soaking != 0).then_some(StatValue::Percent(s.soaking)),
            Self::ManaSteal => (s.mana_steal != 0).then_some(StatValue::Percent(s.mana_steal)),
            Self::Suppression => (s.suppression != 0).then_some(StatValue::Percent(s.suppression)),
            Self::CarryWeight => (s.carry_weight != 0).then_some(StatValue::Flat(s.carry_weight)),
        }
    }
    pub fn color(self) -> Color32 {
        let key = match self {
            Self::BaseDamage | Self::BonusDamage => "dmg",
            Self::Strength => "str",
            Self::Dexterity => "dex",
            Self::Constitution => "con",
            Self::Intelligence => "int",
            Self::ChanceToHit | Self::ArmorClass | Self::Absorption => "combat",
            Self::ChanceToCast | Self::MagicDamage => "magic",
            Self::Health | Self::HpRegen => "hp",
            Self::Mana | Self::MpRegen => "mp",
            Self::FireResist => "fire",
            Self::ColdResist => "cold",
            Self::LightningResist => "light",
            Self::Vampire | Self::Reflection | Self::Soaking | Self::ManaSteal | Self::Suppression => "special",
            Self::CarryWeight => "combat",
        };
        theme::stat_color(key)
    }

    pub fn tooltip_label(self) -> &'static str {
        match self {
            Self::BaseDamage => "Base Damage:",
            Self::BonusDamage => "+ Damage:",
            Self::Strength => "+ Strength:",
            Self::Dexterity => "+ Dexterity:",
            Self::Constitution => "+ Constitution:",
            Self::Intelligence => "+ Intelligence:",
            Self::ChanceToHit => "+ Chance to Hit:",
            Self::ArmorClass => "+ Armor Class:",
            Self::Absorption => "+ Absorption:",
            Self::ChanceToCast => "+ Chance to Cast:",
            Self::MagicDamage => "+ Magic Damage:",
            Self::Health => "+ Health:",
            Self::Mana => "+ Mana:",
            Self::HpRegen => "+ HP Regen:",
            Self::MpRegen => "+ MP Regen:",
            Self::FireResist => "+ Fire Resist:",
            Self::ColdResist => "+ Cold Resist:",
            Self::LightningResist => "+ Lightning Resist:",
            Self::Vampire => "+ % Vampire:",
            Self::Reflection => "+ % Reflection:",
            Self::Soaking => "+ % Damage Soaked:",
            Self::ManaSteal => "+ % Mana Steal:",
            Self::Suppression => "+ % Suppression:",
            Self::CarryWeight => "+ Carry Weight:",
        }
    }

    pub fn tooltip_info(self) -> (&'static str, &'static str) {
        match self {
            Self::BaseDamage => (
                "Base Weapon Damage",
                "Minimum and maximum physical damage range dealt by this weapon before stat and skill multipliers.",
            ),
            Self::BonusDamage => (
                "Bonus Physical Damage",
                "Flat physical damage added directly to your melee attack range.",
            ),
            Self::Strength => (
                "Strength (STR)",
                "Increases physical melee damage, carrying capacity, and scales Strength-based combat skills.",
            ),
            Self::Dexterity => (
                "Dexterity (DEX)",
                "Increases accuracy (Chance to Hit), Armor Class / evasion, agile weapon damage (e.g. Daggers), and skills like Backstab.",
            ),
            Self::Constitution => (
                "Constitution (CON)",
                "Increases maximum Health (HP), natural HP recovery, and overall physical survivability.",
            ),
            Self::Intelligence => (
                "Intelligence (INT)",
                "Increases maximum Mana (MP), magical potency, Chance to Cast, and mental defenses.",
            ),
            Self::ChanceToHit => (
                "Chance to Hit (CHTH)",
                "Physical attack accuracy — lowers your chance to miss high-evasion or higher-level enemies.",
            ),
            Self::ArmorClass => (
                "Armor Class (AC)",
                "Physical defense rating that makes enemies miss more often and mitigates incoming melee hits.",
            ),
            Self::Absorption => (
                "Absorption (ABS)",
                "Flat reduction subtracted from incoming physical damage on each hit.",
            ),
            Self::ChanceToCast => (
                "Chance to Cast (CHTC)",
                "Spell accuracy — increases the chance to successfully land offensive spells and debuffs.",
            ),
            Self::MagicDamage => (
                "Magic Damage",
                "Increases the raw damage dealt by elemental and offensive spells.",
            ),
            Self::Health => (
                "Maximum Health (HP)",
                "Directly increases your maximum Hit Points pool.",
            ),
            Self::Mana => (
                "Maximum Mana (MP)",
                "Directly increases your maximum Mana Points pool for casting spells and abilities.",
            ),
            Self::HpRegen => (
                "Health Regeneration",
                "Restores additional Health automatically each tick.",
            ),
            Self::MpRegen => (
                "Mana Regeneration",
                "Restores additional Mana automatically each tick.",
            ),
            Self::FireResist => (
                "Fire Resistance",
                "Reduces incoming Fire-element magic damage.",
            ),
            Self::ColdResist => (
                "Cold Resistance",
                "Reduces incoming Cold / Ice-element magic damage.",
            ),
            Self::LightningResist => (
                "Lightning Resistance",
                "Reduces incoming Lightning / Air-element magic damage.",
            ),
            Self::Vampire => (
                "Vampire (Lifesteal)",
                "Restores Health equal to a percentage of the physical damage you deal.",
            ),
            Self::Reflection => (
                "Damage Reflection",
                "Reflects a percentage of incoming melee damage back onto the attacker.",
            ),
            Self::Soaking => (
                "Damage Soaking",
                "Absorbs a percentage of incoming damage, significantly improving combat survivability.",
            ),
            Self::ManaSteal => (
                "Mana Steal (Understanding)",
                "Restores Mana equal to a percentage of the damage you deal on hit.",
            ),
            Self::Suppression => (
                "Damage Suppression",
                "Reduces reflected damage you take when attacking enemies with Reflection.",
            ),
            Self::CarryWeight => (
                "Carry Capacity (Lightness)",
                "Increases your maximum inventory carrying weight limit.",
            ),
        }
    }
}

impl StatEntry {
    pub fn pill_text(self) -> String {
        match (self.kind, self.value) {
            (StatKind::BaseDamage, StatValue::Range(lo, hi)) => format!("Damage {lo}-{hi}"),
            (StatKind::BonusDamage, StatValue::Flat(v)) => format!("+{v} Damage"),
            (StatKind::Strength, StatValue::Flat(v)) => format!("+{v} Strength"),
            (StatKind::Dexterity, StatValue::Flat(v)) => format!("+{v} Dexterity"),
            (StatKind::Constitution, StatValue::Flat(v)) => format!("+{v} Constitution"),
            (StatKind::Intelligence, StatValue::Flat(v)) => format!("+{v} Intelligence"),
            (StatKind::ChanceToHit, StatValue::Flat(v)) => format!("+{v} Chance to Hit"),
            (StatKind::ArmorClass, StatValue::Flat(v)) => format!("+{v} Armor Class"),
            (StatKind::Absorption, StatValue::Flat(v)) => format!("+{v} Absorption"),
            (StatKind::ChanceToCast, StatValue::Flat(v)) => format!("+{v} Chance to Cast"),
            (StatKind::MagicDamage, StatValue::Flat(v)) => format!("+{v} Magic Damage"),
            (StatKind::Health, StatValue::Flat(v)) => format!("+{v} Health"),
            (StatKind::Mana, StatValue::Flat(v)) => format!("+{v} Mana"),
            (StatKind::HpRegen, StatValue::Flat(v)) => format!("+{v} HP Regen"),
            (StatKind::MpRegen, StatValue::Flat(v)) => format!("+{v} MP Regen"),
            (StatKind::FireResist, StatValue::Flat(v)) => format!("Fire Resist +{v}"),
            (StatKind::ColdResist, StatValue::Flat(v)) => format!("Cold Resist +{v}"),
            (StatKind::LightningResist, StatValue::Flat(v)) => format!("Lightning Resist +{v}"),
            (StatKind::Vampire, StatValue::Percent(v)) => format!("Vampire {v}%"),
            (StatKind::Reflection, StatValue::Percent(v)) => format!("Reflection {v}%"),
            (StatKind::Soaking, StatValue::Percent(v)) => format!("Soaking {v}%"),
            (StatKind::ManaSteal, StatValue::Percent(v)) => format!("Mana Steal {v}%"),
            (StatKind::Suppression, StatValue::Percent(v)) => format!("Suppression {v}%"),
            (StatKind::CarryWeight, StatValue::Flat(v)) => format!("+{v} Carry Weight"),
            (_, StatValue::Flat(v)) => format!("+{v}"),
            (_, StatValue::Range(lo, hi)) => format!("{lo}-{hi}"),
            (_, StatValue::Percent(v)) => format!("{v}%"),
        }
    }

    pub fn value_text(self) -> String {
        match self.value {
            StatValue::Flat(v) => v.to_string(),
            StatValue::Range(lo, hi) => format!("{lo}-{hi}"),
            StatValue::Percent(v) => format!("{v}%"),
        }
    }
}

/// Extract all non-zero stats in display order. Used by both stat pills and item tooltips.
pub(super) fn collect_stat_entries(s: &GearStats) -> Vec<StatEntry> {
    let mut out = Vec::with_capacity(8);
    if s.base_min_dam > 0 || s.base_max_dam > 0 {
        out.push(StatEntry {
            kind: StatKind::BaseDamage,
            value: StatValue::Range(s.base_min_dam, s.base_max_dam),
        });
    }
    let flat_fields: [(StatKind, i32); 18] = [
        (StatKind::BonusDamage, s.bonus_dam),
        (StatKind::Strength, s.str_stat),
        (StatKind::Dexterity, s.dex),
        (StatKind::Constitution, s.con),
        (StatKind::Intelligence, s.int_stat),
        (StatKind::ChanceToHit, s.chth),
        (StatKind::ArmorClass, s.ac),
        (StatKind::Absorption, s.abs),
        (StatKind::ChanceToCast, s.chtc),
        (StatKind::MagicDamage, s.mag_dam),
        (StatKind::Health, s.hp),
        (StatKind::Mana, s.mp),
        (StatKind::HpRegen, s.hp_regen),
        (StatKind::MpRegen, s.mp_regen),
        (StatKind::FireResist, s.fire_res),
        (StatKind::ColdResist, s.cold_res),
        (StatKind::LightningResist, s.light_res),
        (StatKind::CarryWeight, s.carry_weight),
    ];
    for (kind, v) in flat_fields {
        if v != 0 {
            out.push(StatEntry {
                kind,
                value: StatValue::Flat(v),
            });
        }
    }
    let pct_fields: [(StatKind, i32); 5] = [
        (StatKind::Vampire, s.vampire),
        (StatKind::Reflection, s.reflection),
        (StatKind::Soaking, s.soaking),
        (StatKind::ManaSteal, s.mana_steal),
        (StatKind::Suppression, s.suppression),
    ];
    for (kind, v) in pct_fields {
        if v != 0 {
            out.push(StatEntry {
                kind,
                value: StatValue::Percent(v),
            });
        }
    }
    out
}

/// Single-pass summary of all equipped gear for the current frame.
pub(super) struct GearSummary<'a> {
    pub totals: GearStats,
    pub total_weight: i32,
    pub enchanted_count: usize,
    pub lowest_durability: Option<(&'a str, f32)>,
    pub canonical: [Option<&'a GearItem>; 12],
    pub extras: Vec<&'a GearItem>,
}

impl<'a> GearSummary<'a> {
    pub fn from_gear(gear: &'a [GearItem]) -> Self {
        let mut totals = GearStats::default();
        let mut total_weight = 0i32;
        let mut enchanted_count = 0usize;
        let mut lowest_durability: Option<(&'a str, f32)> = None;
        let mut canonical: [Option<&'a GearItem>; 12] = [None; 12];
        let mut extras = Vec::new();

        for item in gear {
            totals += &item.stats;
            total_weight += item.weight;
            if !item.enchants.is_empty() {
                enchanted_count += 1;
            }
            if item.max_durability > 0 {
                let pct = durability_pct(item);
                if lowest_durability.map_or(true, |(_, cur)| pct < cur) {
                    lowest_durability = Some((item.slot.as_str(), pct));
                }
            }
            let ord = item.slot_order as usize;
            if ord < 12 && canonical[ord].is_none() {
                canonical[ord] = Some(item);
            } else {
                extras.push(item);
            }
        }

        Self {
            totals,
            total_weight,
            enchanted_count,
            lowest_durability,
            canonical,
            extras,
        }
    }
}

pub(super) fn durability_pct(item: &GearItem) -> f32 {
    if item.max_durability > 0 {
        (item.durability as f32 / item.max_durability as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    }
}

/// Strip trailing `" [{item_level}]"` from `base` without allocating.
pub(super) fn display_name_str(base: &str, item_level: i32) -> &str {
    if item_level <= 0 {
        return base;
    }
    if let Some(without_close) = base.strip_suffix(']') {
        if let Some(open) = without_close.rfind(" [") {
            let num_str = &without_close[open + 2..];
            if num_str.parse::<i32>().ok() == Some(item_level) {
                return &base[..open];
            }
        }
    }
    base
}

/// Strip trailing `" [{item_level}]"` from `item.base_name` without allocating.
pub(super) fn display_name(item: &GearItem) -> &str {
    display_name_str(&item.base_name, item.item_level)
}

/// Split strings like `"of Vampire +72 of Soaking +14"` into `(name, tier)` slices without allocating Strings.
pub(super) fn parse_imbues(raw: &str) -> Vec<(&str, &str)> {
    let s = raw.trim();
    if s.is_empty() {
        return Vec::new();
    }
    let stripped = s.strip_prefix("of ").unwrap_or(s);
    stripped
        .split(" of ")
        .filter_map(|chunk| {
            let entry = chunk.trim();
            if entry.is_empty() {
                return None;
            }
            if let Some(pos) = entry.rfind(' ') {
                let tail = entry[pos + 1..].trim();
                if (tail.starts_with('+') || tail.starts_with('-'))
                    && tail.len() > 1
                    && tail[1..].bytes().all(|b| b.is_ascii_digit())
                {
                    return Some((entry[..pos].trim(), tail));
                }
            }
            Some((entry, ""))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(order: u8, slot: &str, name: &str, lvl: i32) -> GearItem {
        GearItem {
            slot_order: order,
            slot: slot.to_string(),
            base_name: name.to_string(),
            item_level: lvl,
            ..Default::default()
        }
    }

    #[test]
    fn display_name_strips_matching_level_suffix() {
        let item = sample_item(0, "Head", "Helm of Fighting 0.75 [300]", 300);
        assert_eq!(display_name(&item), "Helm of Fighting 0.75");

        let mismatch = sample_item(0, "Head", "Helm [280]", 300);
        assert_eq!(display_name(&mismatch), "Helm [280]");

        let no_lvl = sample_item(0, "Head", "Helm [300]", 0);
        assert_eq!(display_name(&no_lvl), "Helm [300]");
    }

    #[test]
    fn parse_imbues_borrows_slices() {
        assert_eq!(
            parse_imbues("of Vampire +72 of Soaking +14"),
            vec![("Vampire", "+72"), ("Soaking", "+14")]
        );
        assert_eq!(parse_imbues("of Gods +41"), vec![("Gods", "+41")]);
        assert_eq!(parse_imbues("of Mystery"), vec![("Mystery", "")]);
        assert!(parse_imbues("   ").is_empty());
    }

    #[test]
    fn summary_single_pass_aggregates_and_indexes() {
        let mut helm = sample_item(0, "Head", "Helm [300]", 300);
        helm.weight = 10;
        helm.enchants = "of Gods +41".into();
        helm.durability = 90;
        helm.max_durability = 100;
        helm.stats.bonus_dam = 74;
        helm.stats.reflection = 7;

        let mut dagger = sample_item(8, "Main Hand", "Dagger [280]", 280);
        dagger.weight = 5;
        dagger.durability = 50;
        dagger.max_durability = 100;
        dagger.stats.base_min_dam = 58;
        dagger.stats.base_max_dam = 90;
        dagger.stats.bonus_dam = 41;

        let extra = sample_item(99, "Slot (1, 2)", "Charm", 0);

        let items = vec![helm, dagger, extra];
        let summary = GearSummary::from_gear(&items);

        assert_eq!(summary.total_weight, 15);
        assert_eq!(summary.enchanted_count, 1);
        assert_eq!(summary.lowest_durability, Some(("Main Hand", 50.0)));
        assert!(summary.canonical[0].is_some());
        assert!(summary.canonical[8].is_some());
        assert!(summary.canonical[1].is_none());
        assert_eq!(summary.extras.len(), 1);
        assert_eq!(summary.totals.bonus_dam, 115);
        assert_eq!(summary.totals.base_min_dam, 58);
        assert_eq!(summary.totals.base_max_dam, 90);
        assert_eq!(summary.totals.reflection, 7);

        let entries = collect_stat_entries(&summary.totals);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].pill_text(), "Damage 58-90");
        assert_eq!(entries[1].pill_text(), "+115 Damage");
        assert_eq!(entries[2].pill_text(), "Reflection 7%");
    }
}
