pub struct SkillMeta {
    pub category: &'static str,
    pub source: &'static str,
    pub short_desc: &'static str,
    pub description: &'static str,
    pub typical_max: i32,
}

/// Look up description, category, source guild, and typical max level for a DarkSwords skill or spell.
pub fn lookup_skill(name: &str) -> SkillMeta {
    let key = name.trim().to_lowercase();
    match key.as_str() {
        // --- Assassin / Rogue / Dagger / Stealth ---
        "backstab" => SkillMeta {
            category: "Combat",
            source: "Assassins Guild",
            short_desc: "Massive surprise dagger strike",
            description: "Delivers a devastating surprise strike with a dagger against an unwary target (or randomly during combat). Damage scales strongly with total weapon damage, DEX, and skill level.",
            typical_max: 20,
        },
        "dual weapon" | "dual wield" => SkillMeta {
            category: "Passive",
            source: "Assassins / Fencing",
            short_desc: "Wield two weapons simultaneously",
            description: "Allows equipping a second weapon in your off-hand instead of a shield. Higher levels increase off-hand hit chance, attack efficiency, and overall dual-wield damage.",
            typical_max: 40,
        },
        "stealth" => SkillMeta {
            category: "Utility",
            source: "Assassins / Thieves",
            short_desc: "Hide from enemies & enable ambushes",
            description: "Conceals you from monsters and players in the room. Allows initiating combat with Backstab and moving past aggressive mobs unseen. Higher levels reduce detection chance.",
            typical_max: 20,
        },
        "disarm" => SkillMeta {
            category: "Control",
            source: "Assassins / Fencing",
            short_desc: "Chance to knock away enemy weapon",
            description: "Chance during combat to disarm your opponent, temporarily removing their weapon and drastically reducing their physical damage output.",
            typical_max: 20,
        },
        "open wounds" => SkillMeta {
            category: "Combat",
            source: "Assassins Guild",
            short_desc: "Inflicts bleeding damage over time",
            description: "Chance on physical hit to inflict bleeding wounds on the target, dealing continuous HP loss over several combat ticks.",
            typical_max: 20,
        },
        "dagger mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus damage & accuracy with daggers",
            description: "Increases physical damage, hit chance (CHTH), and critical effectiveness when fighting with daggers/knives.",
            typical_max: 20,
        },
        "blade mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus damage & accuracy with blades",
            description: "Increases physical damage and hit chance (CHTH) when wielding swords and bladed weapons.",
            typical_max: 20,
        },
        "axe mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus damage & accuracy with axes",
            description: "Increases physical damage and hit chance (CHTH) when wielding axes.",
            typical_max: 20,
        },
        "mace mastery" | "club mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus damage & accuracy with maces",
            description: "Increases physical damage and hit chance (CHTH) when wielding maces, hammers, or clubs.",
            typical_max: 20,
        },
        "spear mastery" | "polearm mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus damage & accuracy with spears",
            description: "Increases physical damage and hit chance (CHTH) when wielding spears and polearms.",
            typical_max: 20,
        },
        "staff mastery" => SkillMeta {
            category: "Mastery",
            source: "Weapon Mastery",
            short_desc: "Bonus effectiveness with staves",
            description: "Increases combat effectiveness and spellcasting synergy when wielding staves.",
            typical_max: 20,
        },

        // --- Defense / Fencing / Warrior ---
        "defensive stance" => SkillMeta {
            category: "Defense",
            source: "Fencing / Guards",
            short_desc: "Passively boosts AC & damage mitigation",
            description: "Improves your defensive posture in combat, increasing Armor Class (AC) and reducing incoming physical hits as the skill levels up.",
            typical_max: 40,
        },
        "tumble" => SkillMeta {
            category: "Defense",
            source: "Acrobats / Assassins",
            short_desc: "Dodge incoming strikes & reduce damage",
            description: "Grants agility-based evasion in combat, increasing your chance to dodge incoming physical attacks and mitigate burst damage.",
            typical_max: 20,
        },
        "reflect shield" => SkillMeta {
            category: "Defense",
            source: "Defense / Guards",
            short_desc: "Reflects part of incoming damage back",
            description: "Creates a defensive counter-effect that reflects a portion of incoming damage back onto the attacker.",
            typical_max: 20,
        },
        "two-weapon defense" => SkillMeta {
            category: "Defense",
            source: "Fencing / Duelists",
            short_desc: "Parry & AC bonus while dual-wielding",
            description: "Grants bonus Armor Class (AC) and parry/deflection protection when fighting with weapons in both hands.",
            typical_max: 20,
        },
        "seeking blade" => SkillMeta {
            category: "Combat",
            source: "Fencing / Duelists",
            short_desc: "Missed attacks can still land a hit",
            description: "Gives your attacks a chance to strike true even when a swing would normally miss the target's Armor Class.",
            typical_max: 20,
        },
        "riposte" => SkillMeta {
            category: "Combat",
            source: "Fencing / Duelists",
            short_desc: "Counter-attack after parrying/dodging",
            description: "Automatically launches a swift counter-strike against an opponent after successfully deflecting or evading their blow.",
            typical_max: 20,
        },
        "focus attack" | "attack focus" => SkillMeta {
            category: "Combat",
            source: "Warriors / Duelists",
            short_desc: "Next strike deals maximum damage",
            description: "Active combat ability that focuses your strike, giving a high chance for your next physical hit to deal maximum possible damage.",
            typical_max: 10,
        },
        "berserk" | "rage" => SkillMeta {
            category: "Combat",
            source: "Barbarians",
            short_desc: "Boosts damage at the cost of defense",
            description: "Enters a battle frenzy that significantly increases physical damage output while lowering defensive Armor Class.",
            typical_max: 20,
        },
        "shield mastery" | "shield block" => SkillMeta {
            category: "Defense",
            source: "Knights / Guards",
            short_desc: "Improves shield AC and block chance",
            description: "Enhances the defensive value of equipped shields, boosting Armor Class and chance to block incoming blows.",
            typical_max: 20,
        },
        "critical strike" | "deadly strike" => SkillMeta {
            category: "Combat",
            source: "Warriors / Assassins",
            short_desc: "Increases critical hit chance",
            description: "Passively increases your chance to land devastating critical hits during physical combat.",
            typical_max: 20,
        },

        // --- Spells, Buffs & Healing ---
        "bears blood" | "bear's blood" => SkillMeta {
            category: "Buff",
            source: "Body Magic",
            short_desc: "Increases maximum HP",
            description: "Defensive enhancement spell that boosts the target's maximum Health (HP) for its duration. Scales with spell level and magic power.",
            typical_max: 10,
        },
        "cure wounds" => SkillMeta {
            category: "Heal",
            source: "Healers Guild",
            short_desc: "Restores health to a single target",
            description: "Restorative healing spell that immediately recovers HP for yourself or a targeted ally. Healing scales with spell level.",
            typical_max: 10,
        },
        "group heal" | "heal" => SkillMeta {
            category: "Heal",
            source: "Healers Guild",
            short_desc: "Heals multiple allies at once",
            description: "Mass restorative spell that heals yourself and nearby party members simultaneously without needing to drop your enemy target.",
            typical_max: 10,
        },
        "first aid" => SkillMeta {
            category: "Heal",
            source: "Universal",
            short_desc: "Basic self-healing & bandage recovery",
            description: "Quick emergency field recovery ability that restores a modest amount of HP outside or during combat.",
            typical_max: 10,
        },
        "steel body" => SkillMeta {
            category: "Buff",
            source: "Body Magic",
            short_desc: "Boosts CON and physical toughness",
            description: "Hardens the body, increasing Constitution (CON) and physical survivability for its duration.",
            typical_max: 10,
        },
        "feline grace" => SkillMeta {
            category: "Buff",
            source: "Agility Magic",
            short_desc: "Boosts DEX, accuracy, and evasion",
            description: "Enhances reflexes, increasing Dexterity (DEX), Chance to Hit (CHTH), and Armor Class (AC).",
            typical_max: 10,
        },
        "titans strength" | "titan's strength" => SkillMeta {
            category: "Buff",
            source: "Strength Magic",
            short_desc: "Boosts STR and melee damage",
            description: "Infuses the target with immense might, increasing Strength (STR) and melee physical damage.",
            typical_max: 10,
        },
        "shield of faith" | "magic shield" | "mana shield" => SkillMeta {
            category: "Buff",
            source: "Protection Magic",
            short_desc: "Absorbs incoming damage with shield",
            description: "Surrounds the caster with a protective barrier that absorbs or mitigates incoming damage.",
            typical_max: 10,
        },
        "sanctuary" | "invisibility" => SkillMeta {
            category: "Buff",
            source: "Utility Magic",
            short_desc: "Protection / stealth from monsters",
            description: "Shields the caster from monster aggression or conceals them from enemies in the area.",
            typical_max: 10,
        },

        // --- Familiars, Racial & Utility Abilities ---
        "call familiar" => SkillMeta {
            category: "Utility",
            source: "Universal",
            short_desc: "Summons your companion pet",
            description: "Summons your active familiar/pet to follow you in the world, assisting in combat or providing passive bonuses.",
            typical_max: 1,
        },
        "dismiss familiar" => SkillMeta {
            category: "Utility",
            source: "Universal",
            short_desc: "Sends your companion pet away",
            description: "Unsummons your currently active familiar/pet.",
            typical_max: 1,
        },
        "examine" => SkillMeta {
            category: "Utility",
            source: "Universal",
            short_desc: "Inspects target stats & details",
            description: "Inspects a monster, player, or object in the room to reveal detailed information about their condition and stats.",
            typical_max: 1,
        },
        "relax" => SkillMeta {
            category: "Utility",
            source: "Universal",
            short_desc: "Rest to regenerate HP & MP faster",
            description: "Puts your character into a resting state, accelerating natural Health (HP) and Mana (MP) regeneration while out of combat.",
            typical_max: 1,
        },
        "shadowdance" => SkillMeta {
            category: "Racial",
            source: "Elf Racial Ability",
            short_desc: "2x AC + stacking Backstab chance",
            description: "Active Elf racial ability: doubles your Armor Class (AC) while active. With a Dagger, progressively increases Backstab trigger chance each tick; with a Spear, doubles physical damage against knocked-down targets.",
            typical_max: 1,
        },
        "trigger: racial" => SkillMeta {
            category: "Racial",
            source: "Racial Passive",
            short_desc: "Toggles automatic racial ability trigger",
            description: "Toggles whether your character's racial combat ability activates automatically during battle.",
            typical_max: 1,
        },
        "teleport" | "portal" | "recall" => SkillMeta {
            category: "Utility",
            source: "Travel Magic",
            short_desc: "Fast travel across regions",
            description: "Teleports you to a saved destination, town, or portal point.",
            typical_max: 10,
        },

        // --- Fallback ---
        _ => {
            if key.starts_with("trigger:") {
                SkillMeta {
                    category: "Utility",
                    source: "Auto-Trigger",
                    short_desc: "Toggles automatic skill activation",
                    description: "Controls automatic activation of this combat ability during fights.",
                    typical_max: 1,
                }
            } else if key.contains("mastery") {
                SkillMeta {
                    category: "Mastery",
                    source: "Weapon / Class Mastery",
                    short_desc: "Increases proficiency & combat bonuses",
                    description: "Passively improves combat performance, accuracy, and damage with this weapon or fighting style.",
                    typical_max: 20,
                }
            } else {
                SkillMeta {
                    category: "Skill",
                    source: "Guild / Character",
                    short_desc: "Learned character skill or ability",
                    description: "Learned DarkSwords skill or spell. Higher levels increase its power, trigger chance, or duration.",
                    typical_max: 20,
                }
            }
        }
    }
}
