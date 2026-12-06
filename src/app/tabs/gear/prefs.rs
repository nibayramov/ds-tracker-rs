//! Customizable gear recommendation rules, per-stat priorities, content focus,
//! and zero-dependency persistence (`ds_gear_prefs.cfg` next to the executable).

use std::fs;
use std::path::PathBuf;

use crate::app::state::BuildArchetype;

use super::model::StatKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContentFocus {
    #[default]
    PvE,
    Balanced,
    PvP,
}

impl ContentFocus {
    pub const ALL: [ContentFocus; 3] = [
        ContentFocus::PvE,
        ContentFocus::Balanced,
        ContentFocus::PvP,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PvE => "PvE",
            Self::Balanced => "Balanced",
            Self::PvP => "PvP",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::PvE => "PvE",
            Self::Balanced => "Bal",
            Self::PvP => "PvP",
        }
    }

    fn as_code(self) -> &'static str {
        match self {
            Self::PvE => "pve",
            Self::Balanced => "balanced",
            Self::PvP => "pvp",
        }
    }

    fn from_code(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pve" => Some(Self::PvE),
            "balanced" | "bal" => Some(Self::Balanced),
            "pvp" => Some(Self::PvP),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WeaponKind {
    Dagger = 0,
    Sword = 1,
    Axe = 2,
    Spear = 3,
    Mace = 4,
    Staff = 5,
    Other = 6,
}

impl WeaponKind {
    pub const SELECTABLE: [WeaponKind; 6] = [
        WeaponKind::Dagger,
        WeaponKind::Sword,
        WeaponKind::Axe,
        WeaponKind::Spear,
        WeaponKind::Mace,
        WeaponKind::Staff,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dagger => "Daggers",
            Self::Sword => "Swords",
            Self::Axe => "Axes",
            Self::Spear => "Spears",
            Self::Mace => "Maces",
            Self::Staff => "Staves",
            Self::Other => "Other",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Self::Dagger => "Dagger",
            Self::Sword => "Sword",
            Self::Axe => "Axe",
            Self::Spear => "Spear",
            Self::Mace => "Mace",
            Self::Staff => "Staff",
            Self::Other => "Weapon",
        }
    }

    pub fn index(self) -> Option<usize> {
        let i = self as usize;
        (i < 6).then_some(i)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StatPriority {
    Off,
    #[default]
    Normal,
    Boost,
}

impl StatPriority {
    pub fn multiplier(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Normal => 1.0,
            Self::Boost => 2.0,
        }
    }

    fn as_code(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Normal => "normal",
            Self::Boost => "boost",
        }
    }

    fn from_code(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" | "0" => Some(Self::Off),
            "normal" | "1" => Some(Self::Normal),
            "boost" | "2" => Some(Self::Boost),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatGroup {
    Offense,
    Defense,
    SustainUtility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum StatWeightKey {
    WeaponDmg = 0,
    BonusDmg = 1,
    MagicDmg = 2,
    Strength = 3,
    Dexterity = 4,
    Intelligence = 5,
    ChanceToHit = 6,
    ChanceToCast = 7,
    Constitution = 8,
    Health = 9,
    ArmorClass = 10,
    Absorption = 11,
    Soaking = 12,
    FireResist = 13,
    ColdResist = 14,
    LightningResist = 15,
    Vampire = 16,
    Reflection = 17,
    ManaSteal = 18,
    Suppression = 19,
    HpRegen = 20,
    MpRegen = 21,
    Mana = 22,
    CarryWeight = 23,
}

impl StatWeightKey {
    pub const COUNT: usize = 24;

    pub const ALL: [StatWeightKey; Self::COUNT] = [
        Self::WeaponDmg,
        Self::BonusDmg,
        Self::MagicDmg,
        Self::Strength,
        Self::Dexterity,
        Self::Intelligence,
        Self::ChanceToHit,
        Self::ChanceToCast,
        Self::Constitution,
        Self::Health,
        Self::ArmorClass,
        Self::Absorption,
        Self::Soaking,
        Self::FireResist,
        Self::ColdResist,
        Self::LightningResist,
        Self::Vampire,
        Self::Reflection,
        Self::ManaSteal,
        Self::Suppression,
        Self::HpRegen,
        Self::MpRegen,
        Self::Mana,
        Self::CarryWeight,
    ];

    pub fn from_stat_kind(kind: StatKind) -> Self {
        match kind {
            StatKind::BaseDamage => Self::WeaponDmg,
            StatKind::BonusDamage => Self::BonusDmg,
            StatKind::MagicDamage => Self::MagicDmg,
            StatKind::Strength => Self::Strength,
            StatKind::Dexterity => Self::Dexterity,
            StatKind::Intelligence => Self::Intelligence,
            StatKind::ChanceToHit => Self::ChanceToHit,
            StatKind::ChanceToCast => Self::ChanceToCast,
            StatKind::Constitution => Self::Constitution,
            StatKind::Health => Self::Health,
            StatKind::ArmorClass => Self::ArmorClass,
            StatKind::Absorption => Self::Absorption,
            StatKind::Soaking => Self::Soaking,
            StatKind::FireResist => Self::FireResist,
            StatKind::ColdResist => Self::ColdResist,
            StatKind::LightningResist => Self::LightningResist,
            StatKind::Vampire => Self::Vampire,
            StatKind::Reflection => Self::Reflection,
            StatKind::ManaSteal => Self::ManaSteal,
            StatKind::Suppression => Self::Suppression,
            StatKind::HpRegen => Self::HpRegen,
            StatKind::MpRegen => Self::MpRegen,
            StatKind::Mana => Self::Mana,
            StatKind::CarryWeight => Self::CarryWeight,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::WeaponDmg => "Wep Dmg",
            Self::BonusDmg => "+Damage",
            Self::MagicDmg => "Mag Dmg",
            Self::Strength => "STR",
            Self::Dexterity => "DEX",
            Self::Intelligence => "INT",
            Self::ChanceToHit => "CHTH",
            Self::ChanceToCast => "CHTC",
            Self::Constitution => "CON",
            Self::Health => "HP",
            Self::ArmorClass => "AC",
            Self::Absorption => "ABS",
            Self::Soaking => "Soaking %",
            Self::FireResist => "Fire Res",
            Self::ColdResist => "Cold Res",
            Self::LightningResist => "Light Res",
            Self::Vampire => "Vampire %",
            Self::Reflection => "Reflect %",
            Self::ManaSteal => "MP Steal %",
            Self::Suppression => "Suppress %",
            Self::HpRegen => "HP Regen",
            Self::MpRegen => "MP Regen",
            Self::Mana => "MP",
            Self::CarryWeight => "Carry Wt",
        }
    }

    pub fn group(self) -> StatGroup {
        match self {
            Self::WeaponDmg
            | Self::BonusDmg
            | Self::MagicDmg
            | Self::Strength
            | Self::Dexterity
            | Self::Intelligence
            | Self::ChanceToHit
            | Self::ChanceToCast => StatGroup::Offense,
            Self::Constitution
            | Self::Health
            | Self::ArmorClass
            | Self::Absorption
            | Self::Soaking
            | Self::FireResist
            | Self::ColdResist
            | Self::LightningResist => StatGroup::Defense,
            Self::Vampire
            | Self::Reflection
            | Self::ManaSteal
            | Self::Suppression
            | Self::HpRegen
            | Self::MpRegen
            | Self::Mana
            | Self::CarryWeight => StatGroup::SustainUtility,
        }
    }

    pub fn to_stat_kind(self) -> StatKind {
        match self {
            Self::WeaponDmg => StatKind::BaseDamage,
            Self::BonusDmg => StatKind::BonusDamage,
            Self::MagicDmg => StatKind::MagicDamage,
            Self::Strength => StatKind::Strength,
            Self::Dexterity => StatKind::Dexterity,
            Self::Intelligence => StatKind::Intelligence,
            Self::ChanceToHit => StatKind::ChanceToHit,
            Self::ChanceToCast => StatKind::ChanceToCast,
            Self::Constitution => StatKind::Constitution,
            Self::Health => StatKind::Health,
            Self::ArmorClass => StatKind::ArmorClass,
            Self::Absorption => StatKind::Absorption,
            Self::Soaking => StatKind::Soaking,
            Self::FireResist => StatKind::FireResist,
            Self::ColdResist => StatKind::ColdResist,
            Self::LightningResist => StatKind::LightningResist,
            Self::Vampire => StatKind::Vampire,
            Self::Reflection => StatKind::Reflection,
            Self::ManaSteal => StatKind::ManaSteal,
            Self::Suppression => StatKind::Suppression,
            Self::HpRegen => StatKind::HpRegen,
            Self::MpRegen => StatKind::MpRegen,
            Self::Mana => StatKind::Mana,
            Self::CarryWeight => StatKind::CarryWeight,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::WeaponDmg => "weapon_dmg",
            Self::BonusDmg => "bonus_dmg",
            Self::MagicDmg => "magic_dmg",
            Self::Strength => "str",
            Self::Dexterity => "dex",
            Self::Intelligence => "int",
            Self::ChanceToHit => "chth",
            Self::ChanceToCast => "chtc",
            Self::Constitution => "con",
            Self::Health => "hp",
            Self::ArmorClass => "ac",
            Self::Absorption => "abs",
            Self::Soaking => "soaking",
            Self::FireResist => "fire_res",
            Self::ColdResist => "cold_res",
            Self::LightningResist => "light_res",
            Self::Vampire => "vampire",
            Self::Reflection => "reflection",
            Self::ManaSteal => "mana_steal",
            Self::Suppression => "suppression",
            Self::HpRegen => "hp_regen",
            Self::MpRegen => "mp_regen",
            Self::Mana => "mp",
            Self::CarryWeight => "carry_weight",
        }
    }

    fn from_code(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.code() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GearRecPrefs {
    pub build_override: Option<BuildArchetype>,
    pub content_focus: ContentFocus,
    /// Only recommend weapons matching your detected/selected weapon class(es).
    pub match_weapon_type: bool,
    /// Optional explicit weapon class checkmarks; `None` means auto-detect from build/gear/skills.
    pub custom_weapons: Option<[bool; 6]>,
    /// Don't recommend shields for dual-wielders or off-hand weapons for shield tanks.
    pub respect_offhand_style: bool,
    /// Show level-gated upgrades above current character level.
    pub include_future_upgrades: bool,
    /// Max levels above character level for future upgrades (`0` = no limit).
    pub max_level_ahead: u16,
    /// Only highlight the #1 best-in-bag upgrade per slot (top 2 for Rings & Dual Weapons).
    pub best_per_slot_only: bool,
    /// Highlight close trade-offs (within ±5% score) as teal Sidegrades.
    pub show_sidegrades: bool,
    /// Minimum percent score improvement required to flag an Upgrade (0, 3, 5, 10, 15).
    pub min_upgrade_pct: u8,
    /// Ignore plain unenchanted / non-artifact base drops.
    pub enchanted_only: bool,
    /// Ignore items below 10% durability.
    pub ignore_broken: bool,
    /// Flag/downgrade to Sidegrade if equipping would drop Vampire or Soaking significantly.
    pub protect_sustain: bool,
    /// Per-stat Off / Normal / ★ Boost multipliers.
    pub stat_priorities: [StatPriority; StatWeightKey::COUNT],
}

impl Default for GearRecPrefs {
    fn default() -> Self {
        Self {
            build_override: None,
            content_focus: ContentFocus::PvE,
            match_weapon_type: true,
            custom_weapons: None,
            respect_offhand_style: true,
            include_future_upgrades: true,
            max_level_ahead: 0,
            best_per_slot_only: false,
            show_sidegrades: true,
            min_upgrade_pct: 3,
            enchanted_only: false,
            ignore_broken: false,
            protect_sustain: false,
            stat_priorities: [StatPriority::Normal; StatWeightKey::COUNT],
        }
    }
}

impl GearRecPrefs {
    pub fn config_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("ds_gear_prefs.cfg")))
            .unwrap_or_else(|| PathBuf::from("ds_gear_prefs.cfg"))
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::deserialize(&text)
    }

    pub fn save(&self) {
        let path = Self::config_path();
        let _ = fs::write(path, self.serialize());
    }

    pub fn reset_to_defaults(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn priority(&self, key: StatWeightKey) -> StatPriority {
        self.stat_priorities[key as usize]
    }

    #[inline]
    pub fn set_priority(&mut self, key: StatWeightKey, prio: StatPriority) {
        self.stat_priorities[key as usize] = prio;
    }

    /// Number of non-default customizations active (for badge on `⚙ Options` button).
    pub fn active_customization_count(&self) -> usize {
        let def = Self::default();
        let mut n = 0usize;
        if self.content_focus != def.content_focus {
            n += 1;
        }
        if self.match_weapon_type != def.match_weapon_type || self.custom_weapons.is_some() {
            n += 1;
        }
        if self.respect_offhand_style != def.respect_offhand_style {
            n += 1;
        }
        if self.include_future_upgrades != def.include_future_upgrades
            || self.max_level_ahead != def.max_level_ahead
        {
            n += 1;
        }
        if self.best_per_slot_only != def.best_per_slot_only {
            n += 1;
        }
        if self.show_sidegrades != def.show_sidegrades {
            n += 1;
        }
        if self.min_upgrade_pct != def.min_upgrade_pct {
            n += 1;
        }
        if self.enchanted_only != def.enchanted_only {
            n += 1;
        }
        if self.ignore_broken != def.ignore_broken {
            n += 1;
        }
        if self.protect_sustain != def.protect_sustain {
            n += 1;
        }
        for p in self.stat_priorities {
            if p != StatPriority::Normal {
                n += 1;
            }
        }
        n
    }

    /// Fast deterministic FNV-1a fingerprint of all recommendation preferences.
    pub fn fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x100000001b3);
        };
        mix(match self.build_override {
            None => 0,
            Some(BuildArchetype::DexMelee) => 1,
            Some(BuildArchetype::StrMelee) => 2,
            Some(BuildArchetype::Mage) => 3,
            Some(BuildArchetype::Tank) => 4,
            Some(BuildArchetype::Hybrid) => 5,
        });
        mix(self.content_focus as u64);
        let flags = (self.match_weapon_type as u64)
            | ((self.respect_offhand_style as u64) << 1)
            | ((self.include_future_upgrades as u64) << 2)
            | ((self.best_per_slot_only as u64) << 3)
            | ((self.show_sidegrades as u64) << 4)
            | ((self.enchanted_only as u64) << 5)
            | ((self.ignore_broken as u64) << 6)
            | ((self.protect_sustain as u64) << 7);
        mix(flags);
        mix(((self.max_level_ahead as u64) << 8) | (self.min_upgrade_pct as u64));
        if let Some(w) = self.custom_weapons {
            let mut mask = 1u64 << 16;
            for (i, &on) in w.iter().enumerate() {
                if on {
                    mask |= 1u64 << i;
                }
            }
            mix(mask);
        } else {
            mix(0);
        }
        for p in self.stat_priorities {
            mix(p as u64);
        }
        h
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("# DarkSwords Tracker Gear Recommendation Preferences\n");
        let build_str = match self.build_override {
            None => "auto",
            Some(BuildArchetype::DexMelee) => "dex",
            Some(BuildArchetype::StrMelee) => "str",
            Some(BuildArchetype::Mage) => "mage",
            Some(BuildArchetype::Tank) => "tank",
            Some(BuildArchetype::Hybrid) => "hybrid",
        };
        out.push_str(&format!("build={build_str}\n"));
        out.push_str(&format!("focus={}\n", self.content_focus.as_code()));
        out.push_str(&format!("match_weapon_type={}\n", self.match_weapon_type));
        if let Some(w) = self.custom_weapons {
            let bits: String = w.iter().map(|&b| if b { '1' } else { '0' }).collect();
            out.push_str(&format!("custom_weapons={bits}\n"));
        } else {
            out.push_str("custom_weapons=auto\n");
        }
        out.push_str(&format!(
            "respect_offhand_style={}\n",
            self.respect_offhand_style
        ));
        out.push_str(&format!(
            "include_future_upgrades={}\n",
            self.include_future_upgrades
        ));
        out.push_str(&format!("max_level_ahead={}\n", self.max_level_ahead));
        out.push_str(&format!("best_per_slot_only={}\n", self.best_per_slot_only));
        out.push_str(&format!("show_sidegrades={}\n", self.show_sidegrades));
        out.push_str(&format!("min_upgrade_pct={}\n", self.min_upgrade_pct));
        out.push_str(&format!("enchanted_only={}\n", self.enchanted_only));
        out.push_str(&format!("ignore_broken={}\n", self.ignore_broken));
        out.push_str(&format!("protect_sustain={}\n", self.protect_sustain));
        for key in StatWeightKey::ALL {
            let prio = self.priority(key);
            if prio != StatPriority::Normal {
                out.push_str(&format!("stat.{}={}\n", key.code(), prio.as_code()));
            }
        }
        out
    }

    pub fn deserialize(text: &str) -> Self {
        let mut prefs = Self::default();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            let parse_bool = |s: &str| matches!(s, "true" | "1" | "yes");
            if let Some(stat_code) = k.strip_prefix("stat.") {
                if let (Some(sk), Some(sp)) = (
                    StatWeightKey::from_code(stat_code),
                    StatPriority::from_code(v),
                ) {
                    prefs.set_priority(sk, sp);
                }
                continue;
            }
            match k {
                "build" => {
                    prefs.build_override = match v {
                        "dex" => Some(BuildArchetype::DexMelee),
                        "str" => Some(BuildArchetype::StrMelee),
                        "mage" => Some(BuildArchetype::Mage),
                        "tank" => Some(BuildArchetype::Tank),
                        "hybrid" => Some(BuildArchetype::Hybrid),
                        _ => None,
                    };
                }
                "focus" => {
                    if let Some(f) = ContentFocus::from_code(v) {
                        prefs.content_focus = f;
                    }
                }
                "match_weapon_type" => prefs.match_weapon_type = parse_bool(v),
                "custom_weapons" => {
                    if v.eq_ignore_ascii_case("auto") {
                        prefs.custom_weapons = None;
                    } else if v.len() == 6 && v.bytes().all(|b| b == b'0' || b == b'1') {
                        let mut arr = [false; 6];
                        for (i, b) in v.bytes().enumerate() {
                            arr[i] = b == b'1';
                        }
                        prefs.custom_weapons = Some(arr);
                    }
                }
                "respect_offhand_style" => prefs.respect_offhand_style = parse_bool(v),
                "include_future_upgrades" => prefs.include_future_upgrades = parse_bool(v),
                "max_level_ahead" => {
                    if let Ok(n) = v.parse::<u16>() {
                        prefs.max_level_ahead = n;
                    }
                }
                "best_per_slot_only" => prefs.best_per_slot_only = parse_bool(v),
                "show_sidegrades" => prefs.show_sidegrades = parse_bool(v),
                "min_upgrade_pct" => {
                    if let Ok(n) = v.parse::<u8>() {
                        prefs.min_upgrade_pct = n.min(50);
                    }
                }
                "enchanted_only" => prefs.enchanted_only = parse_bool(v),
                "ignore_broken" => prefs.ignore_broken = parse_bool(v),
                "protect_sustain" => prefs.protect_sustain = parse_bool(v),
                _ => {}
            }
        }
        prefs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_serialization_and_fingerprint() {
        let mut p = GearRecPrefs::default();
        let fp0 = p.fingerprint();
        assert_eq!(p.active_customization_count(), 0);

        p.build_override = Some(BuildArchetype::DexMelee);
        p.content_focus = ContentFocus::PvP;
        p.best_per_slot_only = true;
        p.max_level_ahead = 40;
        p.min_upgrade_pct = 10;
        p.custom_weapons = Some([true, true, false, false, false, false]);
        p.set_priority(StatWeightKey::Dexterity, StatPriority::Boost);
        p.set_priority(StatWeightKey::FireResist, StatPriority::Off);

        assert_ne!(p.fingerprint(), fp0);
        assert!(p.active_customization_count() >= 6);

        let text = p.serialize();
        let decoded = GearRecPrefs::deserialize(&text);
        assert_eq!(decoded, p);
        assert_eq!(decoded.fingerprint(), p.fingerprint());
    }
}
