//! `DS_TRACKER_DEMO=1` sample data so the UI can be previewed without the game.
//! Never touches the game process; polling is disabled in demo mode.

use crate::reader::{
    ActiveAffect, BagItem, FullStatEntry, GameSnapshot, GearItem, GearStats, GuildInfo, GuildKind,
    GuildTreeNode, InventoryItem, LocationInfo, QuestInfo, QuestStatus, QuestType, ShopItem,
    ShopSnapshot, SkillInfo, StatRow, StatsInfo, TargetInfo, VitalsInfo,
};
use crate::web_market::WebListing;

use super::TrackerApp;

fn row(base: i32, guild: i32, eq: i32, magic: i32, presents: i32) -> StatRow {
    StatRow {
        base,
        guild,
        eq,
        magic,
        presents,
        total: base + guild + eq + magic + presents,
    }
}

fn gear(
    order: u8,
    slot: &str,
    name: &str,
    ench: &str,
    lvl: i32,
    dur: (i32, i32),
    stats: GearStats,
) -> GearItem {
    GearItem {
        slot_order: order,
        slot: slot.into(),
        item_id: 1000 + order as i32,
        unique_id: 0,
        item_type: 0,
        full_name: if ench.is_empty() {
            name.into()
        } else {
            format!("{name} {ench}")
        },
        base_name: name.into(),
        enchants: ench.into(),
        is_artifact: !ench.is_empty(),
        item_level: lvl,
        durability: dur.0,
        max_durability: dur.1,
        weight: 3 + order as i32 % 4,
        stats,
    }
}

pub fn install(app: &mut TrackerApp) {
    let stats = StatsInfo {
        con: row(18, 4, 6, 2, 0),
        str_stat: row(14, 2, 3, 0, 0),
        dex: row(26, 6, 11, 4, 2),
        int_stat: row(9, 0, 1, 0, 0),
        hp_total: 412,
        mp_total: 96,
        table: vec![
            FullStatEntry { name: "CON", group: 0, row: row(18, 4, 6, 2, 0) },
            FullStatEntry { name: "STR", group: 0, row: row(14, 2, 3, 0, 0) },
            FullStatEntry { name: "DEX", group: 0, row: row(26, 6, 11, 4, 2) },
            FullStatEntry { name: "INT", group: 0, row: row(9, 0, 1, 0, 0) },
            FullStatEntry { name: "MIN.DAM", group: 1, row: row(12, 3, 8, 0, 0) },
            FullStatEntry { name: "MAX.DAM", group: 1, row: row(19, 3, 14, 0, 0) },
            FullStatEntry { name: "CHTH", group: 1, row: row(41, 8, 6, 3, 0) },
            FullStatEntry { name: "AC", group: 1, row: row(22, 4, 31, 0, 0) },
            FullStatEntry { name: "ABS", group: 1, row: row(0, 0, 7, 0, 0) },
            FullStatEntry { name: "HP", group: 2, row: row(320, 40, 52, 0, 0) },
            FullStatEntry { name: "MP", group: 2, row: row(80, 0, 16, 0, 0) },
            FullStatEntry { name: "HP REGEN", group: 2, row: row(3, 1, 2, 0, 0) },
            FullStatEntry { name: "Fire resist", group: 3, row: row(0, 0, 12, 0, 0) },
            FullStatEntry { name: "Cold resist", group: 3, row: row(0, 0, 5, 0, 0) },
            FullStatEntry { name: "Lightning resist", group: 3, row: row(0, 0, 0, -4, 0) },
        ],
        ..Default::default()
    };

    let g = |f: fn(&mut GearStats)| {
        let mut s = GearStats::default();
        f(&mut s);
        s
    };

    let snap = GameSnapshot {
        name: "Elaril Nightbloom".into(),
        level: 37,
        experience: 1_284_530,
        gold: 9_455_696,
        bank_gold: 86_826_384,
        currencies: vec![
            ("Achievement".into(), 175),
            ("Emerald".into(), 420),
            ("Mogash Mark".into(), 30),
            ("Roulette Ticket".into(), 2),
            ("Ruby".into(), 420),
            ("Sapphire".into(), 1_000),
        ],
        active_path: Vec::new(),
        location: LocationInfo {
            location_id: 2417,
            location_name: "Whispering Glade".into(),
            x: 41,
            y: 17,
            z: 0,
            region_id: 12,
            region: "Elderwood Forest".into(),
            kingdom: "Sylvaran".into(),
            world: "Arkadia".into(),
            marker: 0,
            ..Default::default()
        },
        stats,
        vitals: VitalsInfo {
            cur_hp: 388,
            max_hp: 412,
            cur_mp: 84,
            max_mp: 96,
            exp_cur: 1_284_530,
            exp_max: 1_500_000,
        },
        affects: vec![
            ActiveAffect {
                affect_id: 1001,
                name: "Frenzy".into(),
                description: "Boosts physical combat damage".into(),
                value: None,
                time_str: Some("00:04:12".into()),
                remaining_secs: 252,
                is_toggle: false,
                is_timed: true,
            },
            ActiveAffect {
                affect_id: 1055,
                name: "Awareness".into(),
                description: "Awareness".into(),
                value: None,
                time_str: Some("03:58:10".into()),
                remaining_secs: 14_290,
                is_toggle: false,
                is_timed: true,
            },
            ActiveAffect {
                affect_id: 49,
                name: "Trigger: Racial".into(),
                description: "Automatic racial ability trigger".into(),
                value: None,
                time_str: None,
                remaining_secs: -1,
                is_toggle: true,
                is_timed: false,
            },
            ActiveAffect {
                affect_id: 1020,
                name: "Superpower: Porphyry".into(),
                description: "Superpower: Porphyry".into(),
                value: None,
                time_str: None,
                remaining_secs: -1,
                is_toggle: false,
                is_timed: false,
            },
            ActiveAffect {
                affect_id: 1141,
                name: "Heroic Shield".into(),
                description: "Heroic Shield".into(),
                value: Some("950".into()),
                time_str: None,
                remaining_secs: -1,
                is_toggle: false,
                is_timed: false,
            },
        ],
        guilds: vec![
            GuildInfo { name: "School of Power".into(), level: 15 },
            GuildInfo { name: "Middle School of Power".into(), level: 15 },
            GuildInfo { name: "Elite School of Power".into(), level: 11 },
            GuildInfo { name: "School of Quickness".into(), level: 15 },
        ],
        guild_tree: vec![
            GuildTreeNode {
                id: 1,
                name: "School of Power".into(),
                level: 15,
                parent_id: None,
                sort_order: 0,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: vec![
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 4 HP".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 4 HP".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 4 HP".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 1 STR  + 1 DAM".into(),
                    "+ 2 STR  + 1 DAM".into(),
                ],
            },
            GuildTreeNode {
                id: 10,
                name: "Middle School of Power".into(),
                level: 15,
                parent_id: Some(1),
                sort_order: 1,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: Vec::new(),
            },
            GuildTreeNode {
                id: 28,
                name: "Elite School of Power".into(),
                level: 11,
                parent_id: Some(10),
                sort_order: 2,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: Vec::new(),
            },
            GuildTreeNode {
                id: 49,
                name: "High School of Power".into(),
                level: 0,
                parent_id: Some(28),
                sort_order: 3,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: Vec::new(),
            },
            GuildTreeNode {
                id: 65,
                name: "Academy of Butchers".into(),
                level: 0,
                parent_id: Some(49),
                sort_order: 4,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: Vec::new(),
            },
            GuildTreeNode {
                id: 3,
                name: "School of Quickness".into(),
                level: 15,
                parent_id: None,
                sort_order: 13,
                kind: GuildKind::Regular,
                htreeitem: 0,
                level_descs: Vec::new(),
            },
        ],
        skills: vec![
            SkillInfo { name: "Defensive Stance".into(), level: 40 },
            SkillInfo { name: "Dual Weapon".into(), level: 40 },
            SkillInfo { name: "Stealth".into(), level: 20 },
            SkillInfo { name: "Tumble".into(), level: 20 },
            SkillInfo { name: "Backstab".into(), level: 17 },
            SkillInfo { name: "Dagger Mastery".into(), level: 14 },
            SkillInfo { name: "Blade Mastery".into(), level: 3 },
            SkillInfo { name: "Two-Weapon Defense".into(), level: 6 },
        ],
        spells: vec![
            SkillInfo { name: "Stealth".into(), level: 20 },
            SkillInfo { name: "Cure Wounds".into(), level: 10 },
            SkillInfo { name: "Bears Blood".into(), level: 5 },
            SkillInfo { name: "Focus Attack".into(), level: 5 },
            SkillInfo { name: "Shadowdance".into(), level: 1 },
            SkillInfo { name: "Trigger: Racial".into(), level: 1 },
        ],
        gear: vec![
            gear(0, "Head", "Shadow Hood", "", 32, (88, 100), g(|s| { s.ac = 6; s.dex = 2; })),
            gear(1, "Neck", "Amulet of Vigor", "[*] of the Bear", 30, (0, 0), g(|s| { s.con = 3; s.hp = 25; })),
            gear(3, "Armor", "Nightstalker Leather", "", 35, (61, 120), g(|s| { s.ac = 14; s.abs = 4; s.dex = 3; })),
            gear(4, "Gloves", "Viper Grips", "", 28, (19, 60), g(|s| { s.chth = 4; s.dex = 2; })),
            gear(6, "Legs", "Ranger Leggings", "", 30, (70, 80), g(|s| { s.ac = 7; s.fire_res = 12; })),
            gear(7, "Boots", "Silent Treads", "", 29, (44, 60), g(|s| { s.ac = 4; s.dex = 2; })),
            gear(8, "Main Hand", "Fang of Ishtar", "[*] Venomous +3", 36, (142, 150), g(|s| { s.base_min_dam = 5; s.base_max_dam = 9; s.bonus_dam = 3; s.vampire = 2; })),
            gear(9, "Off Hand", "Duskblade", "", 34, (97, 150), g(|s| { s.base_min_dam = 3; s.base_max_dam = 5; s.chth = 2; })),
            gear(10, "Left Ring", "Ring of Cunning", "", 25, (0, 0), g(|s| { s.dex = 2; s.int_stat = 1; })),
        ],
        quests: vec![
            QuestInfo {
                quest_id: 780350196,
                is_active: true,
                details_loaded: true,
                quest_type: QuestType::Kill,
                name: "!Mission: Heras Crab".into(),
                description: "Hunter Sean will gladly give you an order to shoot Heras Crab [365] in the region Ocean Shore.".into(),
                display_text: "!Mission: Heras Crab".into(),
                current_count: 12,
                required_count: 12,
                target_name: "Heras Crab".into(),
                reward: "24192 experience".into(),
                status: QuestStatus::ReadyToTurnIn,
                tracked: false,
                target_loc_or_region: 525,
            },
            QuestInfo {
                quest_id: 1487746928,
                is_active: true,
                details_loaded: true,
                quest_type: QuestType::DropHunt,
                name: "!Mission: Forest Wolf".into(),
                description: "Hunt Forest Wolf in Whispering Woods and bring back 6 pelts.".into(),
                display_text: "!Mission: Forest Wolf\nCollected 3 of 6".into(),
                current_count: 3,
                required_count: 6,
                target_name: "Forest Wolf".into(),
                reward: "18500 experience".into(),
                status: QuestStatus::InProgress,
                tracked: true,
                target_loc_or_region: 501,
            },
            QuestInfo {
                quest_id: 356,
                is_active: true,
                details_loaded: true,
                quest_type: QuestType::Collect,
                name: "Spirit of Five Spheres (Black)".into(),
                description: "*[Morter looks at you]*\nYou want to get the Spirit of the Five Realms? Collect five spheres from each kingdom in the Sealed Bottle.".into(),
                display_text: "Spirit of Five Spheres (Black)\nCollected 0 of 1".into(),
                current_count: 0,
                required_count: 1,
                target_name: "Sealed Bottle".into(),
                reward: "1 Sphere Spirit Bottle".into(),
                status: QuestStatus::InProgress,
                tracked: true,
                target_loc_or_region: 0,
            },
        ],
        target_hwnd: 0,
        targets: vec![
            TargetInfo { index: 1, entity_id: -101, is_mob: true, level: 36, label: "Forest Wolf".into(), click_x: 0, click_y: 0 },
            TargetInfo { index: 2, entity_id: -102, is_mob: true, level: 38, label: "Elder Treant".into(), click_x: 0, click_y: 0 },
            TargetInfo { index: 3, entity_id: -103, is_mob: true, level: 35, label: "Wild Boar".into(), click_x: 0, click_y: 0 },
            TargetInfo { index: 4, entity_id: 42, is_mob: false, level: 0, label: "pers Thoran".into(), click_x: 0, click_y: 0 },
        ],
        ground_items: Vec::new(),
        selected_entity_id: 0,
        dblclick_attack_blocked: false,
    };

    app.snapshot = Some(snap);
    app.region_id_map.insert(
        501,
        super::tabs::quests::RegionEntry {
            region: "Whispering Woods".into(),
            kingdom: "Midgard".into(),
            entry_loc_id: 1420,
        },
    );
    app.region_id_map.insert(
        525,
        super::tabs::quests::RegionEntry {
            region: "Ocean Shore".into(),
            kingdom: "Mythical World".into(),
            entry_loc_id: 23681,
        },
    );
    app.status = "Demo mode (sample data)".into();
    app.bag_items = vec![
        BagItem { item_id: 501, name: "Wolf Pelt".into(), count: 14 },
        BagItem { item_id: 502, name: "Dog Fang".into(), count: 32 },
        BagItem { item_id: 503, name: "Treant Heartwood".into(), count: 2 },
        BagItem { item_id: 504, name: "Healing Potion".into(), count: 9 },
        BagItem { item_id: 505, name: "Boar Tusk".into(), count: 6 },
    ];
    app.inventory_items = vec![
        InventoryItem {
            grid_x: 0, grid_y: 0, item_id: 601, unique_id: 1, item_type: 1, qty: 1,
            base_name: "Elven Hood of Shadow [36]".into(),
            enchants: "of Quickness +65 of Vampire +30".into(),
            is_artifact: true, item_level: 36, durability: 2500, max_durability: 2500, weight: 8,
            stats: GearStats { dex: 12, bonus_dam: 8, vampire: 3, ..Default::default() },
        },
        InventoryItem {
            grid_x: 1, grid_y: 0, item_id: 602, unique_id: 2, item_type: 6, qty: 1,
            base_name: "Shadowfang Dagger [45]".into(),
            enchants: "of Gods +70 of Quickness +50".into(),
            is_artifact: true, item_level: 45, durability: 3000, max_durability: 3000, weight: 6,
            stats: GearStats { base_min_dam: 9, base_max_dam: 15, bonus_dam: 6, dex: 5, chth: 16, ..Default::default() },
        },
        InventoryItem {
            grid_x: 2, grid_y: 0, item_id: 604, unique_id: 9, item_type: 6, qty: 1,
            base_name: "Fenix Axe [36]".into(),
            enchants: "of Precision +25 of Understanding +54".into(),
            is_artifact: true, item_level: 36, durability: 3000, max_durability: 3000, weight: 10,
            stats: GearStats { base_min_dam: 12, base_max_dam: 20, chth: 25, mana_steal: 3, ..Default::default() },
        },
        InventoryItem {
            grid_x: 2, grid_y: 0, item_id: 504, unique_id: 3, qty: 9,
            base_name: "Healing Potion".into(),
            ..Default::default()
        },
        InventoryItem {
            grid_x: 3, grid_y: 0, item_id: 501, unique_id: 4, qty: 14,
            base_name: "Wolf Pelt".into(),
            ..Default::default()
        },
        InventoryItem {
            grid_x: 4, grid_y: 0, item_id: 502, unique_id: 5, qty: 32,
            base_name: "Dog Fang".into(),
            ..Default::default()
        },
        InventoryItem {
            grid_x: 0, grid_y: 1, item_id: 603, unique_id: 6, qty: 1,
            base_name: "Rusty Iron Boots [120]".into(),
            item_level: 120, durability: 400, max_durability: 800, weight: 12,
            stats: GearStats { str_stat: 8, ac: 15, ..Default::default() },
            ..Default::default()
        },
        InventoryItem {
            grid_x: 1, grid_y: 1, item_id: 503, unique_id: 7, qty: 2,
            base_name: "Treant Heartwood".into(),
            ..Default::default()
        },
        InventoryItem {
            grid_x: 2, grid_y: 1, item_id: 505, unique_id: 8, qty: 6,
            base_name: "Boar Tusk".into(),
            ..Default::default()
        },
    ];
    app.inventory_gen = 1;
    app.current_shop = Some(ShopSnapshot {
        shop_id: "demo".into(),
        shop_name: "Glade Outfitters".into(),
        items: vec![
            ShopItem { item_id: 504, name: "Healing Potion".into(), price: 120, buy_price: 60, qty: 40, ..Default::default() },
            ShopItem { item_id: 506, name: "Mana Potion".into(), price: 150, buy_price: 0, qty: 25, ..Default::default() },
            ShopItem { item_id: 501, name: "Wolf Pelt".into(), price: 0, buy_price: 85, qty: 100, ..Default::default() },
            ShopItem { item_id: 507, name: "Hunter's Arrows (x50)".into(), price: 340, buy_price: 0, qty: 12, ..Default::default() },
        ],
    });
    let wl = |shop: &str, town: &str, loc: &str, item: &str, sell: u64, buy: u64, qty: u64| WebListing {
        shop_name: shop.into(),
        town: town.into(),
        loc_code: loc.into(),
        branches: Vec::new(),
        item_name: item.into(),
        item_details: String::new(),
        item_code: String::new(),
        sell_price: sell,
        buy_price: buy,
        qty,
    };
    app.web_query = "Dog Fang".into();
    app.web_results = vec![
        wl("Fangs & Furs", "Seastone", "#1204", "Dog Fang", 95, 0, 120),
        wl("Old Mira's Goods", "Seastone", "#1188", "Dog Fang", 110, 70, 40),
        wl("Northgate Trading", "Frostmere", "#3310", "Dog Fang", 0, 82, 300),
        wl("Twin Moons Bazaar", "Elderwood", "#2402", "Dog Fang", 102, 0, 18),
        wl("Ironhand Supply", "Dun Karak", "#4021", "Dog Fang", 0, 76, 75),
    ];
    app.web_status = "Found 5 listings for \"Dog Fang\" (demo)".into();
    app.web_recent = vec!["Dog Fang".into(), "Wolf Pelt".into(), "Healing Potion".into()];

    // Seed PriceDb in-memory for demo (not saved to disk)
    app.price_db.ingest_web_listing(502, "Dog Fang", "Fangs & Furs", "Seastone", 1204, 95, 120, "Sell");
    app.price_db.ingest_web_listing(502, "Dog Fang", "Old Mira's Goods", "Seastone", 1188, 110, 40, "Sell");
    app.price_db.ingest_web_listing(502, "Dog Fang", "Northgate Trading", "Frostmere", 3310, 82, 300, "Buy");
    app.price_db.ingest_web_listing(502, "Dog Fang", "Ironhand Supply", "Dun Karak", 4021, 76, 75, "Buy");
    app.price_db.ingest_web_listing(501, "Wolf Pelt", "Northgate Trading", "Frostmere", 3310, 92, 50, "Buy");
    app.price_db.ingest_web_listing(501, "Wolf Pelt", "Glade Outfitters", "Elderwood", 2417, 85, 100, "Buy");
    app.price_db.ingest_web_listing(501, "Wolf Pelt", "Twin Moons Bazaar", "Elderwood", 2402, 80, 20, "Sell"); // Flip!
    app.price_db.ingest_web_listing(504, "Healing Potion", "Seastone Apothecary", "Seastone", 1210, 140, 80, "Sell");
    app.price_db.ingest_web_listing(504, "Healing Potion", "Old Mira's Goods", "Seastone", 1188, 55, 40, "Buy");
    app.price_db.ingest_web_listing(503, "Treant Heartwood", "Ironhand Supply", "Dun Karak", 4021, 450, 10, "Buy");

    app.last_drop_note = "Drop: Forest Wolf -> Wolf Pelt (+1)".into();
    app.notify(super::state::EventKind::Drop, "Drop: Forest Wolf -> Wolf Pelt (+1)");

    // Seed Bestiary with real DarkSwords avatar IDs & item IDs for visual demo
    app.bestiary_db.merge_batch(vec![
        crate::bestiary::BestiaryMob {
            name: "Alchemist".into(),
            avatar_id: 238,
            level: 17,
            temperament: crate::bestiary::MobTemperament::Passive,
            regions: vec!["New Arkijah Town".into()],
            drops: vec![
                crate::bestiary::BestiaryDrop {
                    item_id: 530,
                    item_name: "Hooligans Chain".into(),
                    stats_summary: "Armor: 3 · Min level: 15".into(),
                    npc_price: 460,
                },
                crate::bestiary::BestiaryDrop {
                    item_id: 441,
                    item_name: "Hooligans Staff".into(),
                    stats_summary: "Damage: 8/10 · Hit chance: 7 · Min level: 15".into(),
                    npc_price: 900,
                },
            ],
        },
        crate::bestiary::BestiaryMob {
            name: "Angry Beaver".into(),
            avatar_id: 149,
            level: 170,
            temperament: crate::bestiary::MobTemperament::Hostile,
            regions: vec!["Lake of Sorrow".into()],
            drops: vec![crate::bestiary::BestiaryDrop {
                item_id: 209,
                item_name: "Beaver Skull".into(),
                stats_summary: "Craft Component".into(),
                npc_price: 2280,
            }],
        },
        crate::bestiary::BestiaryMob {
            name: "Alley Cat".into(),
            avatar_id: 26,
            level: 1,
            temperament: crate::bestiary::MobTemperament::Passive,
            regions: vec!["New Arkijah Town".into()],
            drops: vec![crate::bestiary::BestiaryDrop {
                item_id: 98,
                item_name: "Collar".into(),
                stats_summary: "Armor: 1".into(),
                npc_price: 110,
            }],
        },
        crate::bestiary::BestiaryMob {
            name: "Fierce Dog".into(),
            avatar_id: 29,
            level: 5,
            temperament: crate::bestiary::MobTemperament::Aggressive,
            regions: vec!["New Arkijah Town".into()],
            drops: vec![crate::bestiary::BestiaryDrop {
                item_id: 198,
                item_name: "Dog Fang".into(),
                stats_summary: "Craft Component".into(),
                npc_price: 11880,
            }],
        },
    ]);

    if let Some(ref s) = app.snapshot {
        app.session.seed_demo(s);
    }

    if let Ok(v) = std::env::var("DS_TRACKER_DEMO") {
        app.active_tab = match v.to_lowercase().as_str() {
            "gear" => super::state::ActiveTab::Gear,
            "skills" => super::state::ActiveTab::Skills,
            "prices" => super::state::ActiveTab::Prices,
            "world" => super::state::ActiveTab::World,
            _ => super::state::ActiveTab::Overview,
        };
    }
}
