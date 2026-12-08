//! Application state and the per-frame update loop.

mod demo;
mod item_icons;
mod mob_avatars;
mod poll;
pub mod session;
mod shell;
pub mod state;
pub(crate) mod tabs;

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Margin};

use crate::bestiary::{BestiaryDb, BestiarySyncMsg};
use crate::db::{CachedGuild, CachedQuest, TrackerDb};
use crate::prices::PriceDb;
use crate::reader::{
    BagItem, DarkSwordsReader, GameSnapshot, InventoryItem, MoveDirection, ShopSnapshot,
};
use crate::ui::theme;
use crate::web_market::{self, WebListing};
use crate::world_db::WorldDb;
use state::*;

/// Below this window width the UI switches to the compact overlay layout.
pub const WIDE_BREAKPOINT: f32 = 720.0;

pub struct TrackerApp {
    db: TrackerDb,
    reader: Option<DarkSwordsReader>,
    snapshot: Option<GameSnapshot>,
    status: String,
    active_tab: ActiveTab,
    last_poll: Instant,
    poll_ms: u64,
    always_on_top: bool,
    last_read_us: u128,
    auto_collect: bool,
    auto_collect_ms: u64,
    last_collect: Instant,
    collect_sig: u64,
    stair_moves: Vec<Instant>,
    collect_stuck_tries: u32,
    last_shortcut_send: Instant,
    last_loc_id: i32,
    collect_count: u64,
    auto_num0: bool,
    auto_num0_ms: u64,
    last_num0: Instant,
    num0_count: u64,
    last_auto_attack_entity_id: i32,
    /// Per-territory manual auto-attack overrides: `territory_lower -> (canonical_mob_key -> enabled)`.
    /// Absent entries fall back to `true` for active tracked quest mobs and `false` otherwise.
    auto_attack_overrides: HashMap<String, HashMap<String, bool>>,
    auto_stairs: bool,
    resume_move_dest: Option<i32>,
    last_resume_attempt: Instant,
    numpad_enabled: bool,
    selected_target: usize,   // 0-based index
    num_was_down: [bool; 10], // Num 0..Num 9
    price_db: PriceDb,
    current_shop: Option<ShopSnapshot>,
    bag_items: Vec<BagItem>,
    inventory_items: Vec<InventoryItem>,
    inventory_gen: u64,
    inv_cache: tabs::gear::InventoryCache,
    tooltip_cache: tabs::gear::TooltipCache,
    gear_subtab: GearSubTab,
    selected_gear_slot: Option<usize>,
    hovered_inv_target: Option<HoveredSlotHint>,
    hovered_bonus_stat: Option<tabs::gear::StatKind>,
    gear_prefs: tabs::gear::GearRecPrefs,
    show_gear_options: bool,
    inv_filter: InvFilter,
    inv_search: String,
    last_shop_poll: Instant,
    last_tiles_try: Instant,
    last_slow_gen: u64,
    snap_seq: u64,
    last_mobs_sig: u64,
    last_mobs_at: Instant,
    last_shop_ingest: Instant,
    last_attach_try: Instant,
    price_subtab: PriceSubTab,
    prices_ui: tabs::prices::PricesUiState,
    web_query: String,
    web_results: Vec<WebListing>,
    web_status: String,
    web_loading: bool,
    web_rx: Option<Receiver<(String, Result<Vec<WebListing>, String>)>>,
    web_recent: Vec<String>,
    web_sort: WebSort,
    web_sort_asc: bool,
    web_filter: WebFilter,
    shop_sort: ShopSort,
    shop_sort_asc: bool,
    bag_sort: BagSort,
    bag_sort_asc: bool,
    world_db: WorldDb,
    bestiary_db: BestiaryDb,
    world_cache: tabs::world::WorldIndexCache,
    world_subtab: WorldSubTab,
    world_view_mode: WorldViewMode,
    world_mob_filter: MobFilter,
    world_drop_filter: DropFilter,
    world_region_filter: Option<String>,
    world_search: String,
    world_selected_mob: Option<String>,
    world_selected_territory: Option<String>,
    world_territory_z: HashMap<String, i32>,
    world_selected_drop: Option<(i32, String)>,
    world_hovered_territory_mob: Option<String>,
    world_compact_detail: bool,
    bestiary_sync_running: bool,
    bestiary_sync_done: usize,
    bestiary_sync_total: usize,
    bestiary_sync_rx: Option<Receiver<BestiarySyncMsg>>,
    mob_sort: MobSort,
    mob_sort_asc: bool,
    loc_sort: LocSort,
    loc_sort_asc: bool,
    drop_sort: DropSort,
    drop_sort_asc: bool,
    prev_bag_counts: Option<HashMap<i32, usize>>,
    prev_gear_counts: HashMap<i32, usize>,
    pending_chat_loots: Vec<poll::PendingChatLoot>,
    /// Fight stats measured from the live chat log (Stats page).
    pub(crate) combat_log: crate::combat_log::CombatLog,
    last_drop_note: String,
    bag_sync_running: bool,
    bag_sync_rx: Option<Receiver<(i32, String, Option<Vec<WebListing>>)>>,
    bag_sync_progress: String,
    bag_sync_total: usize,
    bag_sync_done: usize,
    bag_sync_found: usize,
    bag_market_idx: HashMap<i32, usize>,
    shop_map_rx: Option<Receiver<HashMap<String, Vec<(String, i32)>>>>,
    skill_filter: SkillFilter,
    skill_search: String,
    skill_sort: SkillSort,
    skill_sort_asc: bool,
    skill_category: Option<&'static str>,
    skill_selected: Option<String>,
    skill_group_by_category: bool,
    stats_ui: tabs::stats::StatsUiState,
    guild_catalog: HashMap<i32, CachedGuild>,
    quest_cache: HashMap<i32, CachedQuest>,
    region_id_map: HashMap<i32, tabs::quests::RegionEntry>,
    quests_ui: tabs::quests::QuestsUiState,
    overview_ui: tabs::overview::OverviewUiState,
    session: session::SessionTracker,

    // ── Redesign UI state ──
    /// Latest event, shown in the status bar.
    event: Option<AppEvent>,
    /// Compact layout: automation drawer open.
    show_automation: bool,
    /// Prices: "Clear DB" awaiting confirmation.
    confirm_clear_db: bool,
    /// Actions requested by tabs this frame.
    pending: Vec<UiAction>,
    /// `DS_TRACKER_DEMO=1`: show sample data without the game (for screenshots / UI work).
    demo: bool,
    /// Async in-game item sprite cache (`flow.darkswords.net/darkswords/items/{id}.gif`).
    item_icons: item_icons::ItemIconCache,
    /// Async in-game 75×100 mob portrait cache (`flow.darkswords.net/darkswords/avatars/{id}.jpg` + live memory).
    mob_avatars: mob_avatars::MobAvatarCache,
    /// Live memory-captured `GroundPanel` item/corpse sprites (`image_key -> (version, texture)`).
    pub(crate) ground_textures: HashMap<String, (u64, egui::TextureHandle)>,
    ground_decode_failed: HashMap<String, u64>,
}

impl TrackerApp {
    pub fn new() -> Self {
        let demo = std::env::var_os("DS_TRACKER_DEMO").is_some();
        let db = if demo {
            TrackerDb::open_in_memory()
        } else {
            TrackerDb::open_default()
        };
        let gear_prefs = tabs::gear::GearRecPrefs::load(&db);
        let auto_attack_overrides = db
            .get_setting(AUTO_ATTACK_OVERRIDES_KEY)
            .map(|s| decode_auto_attack_overrides(&s))
            .unwrap_or_default();
        let price_db = PriceDb::load(db.clone());
        let world_db = WorldDb::load(db.clone());
        let bestiary_db = BestiaryDb::load(db.clone());
        let guild_catalog = db.load_guild_catalog();
        let quest_cache = db.load_quests();
        let item_icons = item_icons::ItemIconCache::new(db.clone());
        let mob_avatars = mob_avatars::MobAvatarCache::new(db.clone());
        let mut app = Self {
            db,
            reader: None,
            snapshot: None,
            status: "Searching for DarkSwords.exe...".into(),
            active_tab: ActiveTab::Overview,
            last_poll: Instant::now() - Duration::from_secs(10),
            poll_ms: 80,
            always_on_top: false,
            last_read_us: 0,
            auto_collect: false,
            auto_collect_ms: 600,
            last_collect: Instant::now() - Duration::from_secs(10),
            collect_sig: 0,
            stair_moves: Vec::new(),
            collect_stuck_tries: 0,
            last_shortcut_send: Instant::now() - Duration::from_secs(10),
            last_loc_id: 0,
            collect_count: 0,
            auto_num0: false,
            auto_num0_ms: 600,
            last_num0: Instant::now() - Duration::from_secs(10),
            num0_count: 0,
            last_auto_attack_entity_id: 0,
            auto_attack_overrides,
            auto_stairs: false,
            resume_move_dest: None,
            last_resume_attempt: Instant::now() - Duration::from_secs(10),
            numpad_enabled: true,
            selected_target: 0,
            num_was_down: [false; 10],
            price_db,
            current_shop: None,
            bag_items: Vec::new(),
            inventory_items: Vec::new(),
            inventory_gen: 0,
            inv_cache: tabs::gear::InventoryCache::new(),
            tooltip_cache: tabs::gear::TooltipCache::default(),
            gear_subtab: GearSubTab::Equipped,
            selected_gear_slot: None,
            hovered_inv_target: None,
            hovered_bonus_stat: None,
            gear_prefs,
            show_gear_options: false,
            inv_filter: InvFilter::All,
            inv_search: String::new(),
            last_shop_poll: Instant::now() - Duration::from_secs(10),
            last_tiles_try: Instant::now() - Duration::from_secs(10),
            last_slow_gen: u64::MAX,
            snap_seq: 0,
            last_mobs_sig: 0,
            last_mobs_at: Instant::now(),
            last_shop_ingest: Instant::now() - Duration::from_secs(120),
            last_attach_try: Instant::now() - Duration::from_secs(10),
            price_subtab: PriceSubTab::WebSearch,
            prices_ui: tabs::prices::PricesUiState::default(),
            web_query: String::new(),
            web_results: Vec::new(),
            web_status: "Search live player shops on darkswords.net (For Sale & Buy Orders)".into(),
            web_loading: false,
            web_rx: None,
            web_recent: Vec::new(),
            web_sort: WebSort::Sell,
            web_sort_asc: true,
            web_filter: WebFilter::All,
            shop_sort: ShopSort::Price,
            shop_sort_asc: true,
            bag_sort: BagSort::TotalValue,
            bag_sort_asc: false,
            world_db,
            bestiary_db,
            world_cache: tabs::world::WorldIndexCache::new(),
            world_subtab: WorldSubTab::Mobs,
            world_view_mode: WorldViewMode::Cards,
            world_mob_filter: MobFilter::All,
            world_drop_filter: DropFilter::All,
            world_region_filter: None,
            world_search: String::new(),
            world_selected_mob: None,
            world_selected_territory: None,
            world_territory_z: HashMap::new(),
            world_selected_drop: None,
            world_hovered_territory_mob: None,
            world_compact_detail: false,
            bestiary_sync_running: false,
            bestiary_sync_done: 0,
            bestiary_sync_total: 0,
            bestiary_sync_rx: None,
            mob_sort: MobSort::Level,
            mob_sort_asc: true,
            loc_sort: LocSort::Mobs,
            loc_sort_asc: false,
            drop_sort: DropSort::Count,
            drop_sort_asc: false,
            prev_bag_counts: None,
            prev_gear_counts: HashMap::new(),
            pending_chat_loots: Vec::new(),
            combat_log: Default::default(),
            last_drop_note: String::new(),
            bag_sync_running: false,
            bag_sync_rx: None,
            bag_sync_progress: String::new(),
            bag_sync_total: 0,
            bag_sync_done: 0,
            bag_sync_found: 0,
            bag_market_idx: HashMap::new(),
            shop_map_rx: {
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    if let Ok(map) = web_market::fetch_shop_locations() {
                        let _ = tx.send(map);
                    }
                });
                Some(rx)
            },
            skill_filter: SkillFilter::All,
            skill_search: String::new(),
            skill_sort: SkillSort::Level,
            skill_sort_asc: false,
            skill_category: None,
            skill_selected: None,
            skill_group_by_category: false,
            stats_ui: tabs::stats::StatsUiState::default(),
            guild_catalog,
            quest_cache,
            region_id_map: HashMap::new(),
            quests_ui: tabs::quests::QuestsUiState::default(),
            overview_ui: tabs::overview::OverviewUiState::default(),
            session: session::SessionTracker::new(),
            event: None,
            show_automation: false,
            confirm_clear_db: false,
            pending: Vec::new(),
            demo,
            item_icons,
            mob_avatars,
            ground_textures: HashMap::new(),
            ground_decode_failed: HashMap::new(),
        };
        if demo {
            demo::install(&mut app);
        } else {
            app.poll();
            if app.bestiary_db.is_empty() {
                app.start_bestiary_sync();
            }
        }
        app
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
        ];
        let mut move_dirs: Vec<MoveDirection> = Vec::new();
        let mut stair_up = false;
        let mut stair_down = false;
        let mut send_enter = false;
        let mut send_collect = false;
        let wants_kb = ctx.wants_keyboard_input();
        // Held keys produce OS key-repeat events; forward them at most every 150 ms
        // so a held arrow / Enter / G cannot flood the game with packets.
        let throttle_ok = self.last_shortcut_send.elapsed() >= Duration::from_millis(150);
        ctx.input(|i| {
            let fresh = |k: Key| {
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if *key == k)
                })
            };
            let key_pressed = |k: Key| i.key_pressed(k) && (fresh(k) || throttle_ok);
            if i.modifiers.command {
                for (k, tab) in keys.iter().zip(ActiveTab::ALL) {
                    if i.key_pressed(*k) {
                        self.active_tab = tab;
                    }
                }
                return;
            }
            if !wants_kb && !i.modifiers.any() {
                let arrows = [
                    (Key::ArrowUp, MoveDirection::Forward),
                    (Key::ArrowDown, MoveDirection::Back),
                    (Key::ArrowLeft, MoveDirection::Left),
                    (Key::ArrowRight, MoveDirection::Right),
                ];
                for (k, dir) in arrows {
                    if key_pressed(k) {
                        move_dirs.push(dir);
                    }
                }
                if key_pressed(Key::PageUp) || key_pressed(Key::U) {
                    stair_up = true;
                }
                if key_pressed(Key::PageDown) || key_pressed(Key::D) {
                    stair_down = true;
                }
                if key_pressed(Key::Enter) {
                    send_enter = true;
                }
                if key_pressed(Key::G) {
                    send_collect = true;
                }
            }
        });
        if !move_dirs.is_empty() || stair_up || stair_down || send_enter || send_collect {
            self.last_shortcut_send = Instant::now();
            if let Some(reader) = &self.reader {
                for dir in move_dirs {
                    reader.signal_move(dir);
                }
                if stair_up {
                    let exit_up = self.snapshot.as_ref().map(|s| s.location.exit_up).unwrap_or(0);
                    if exit_up > 0 {
                        reader.move_to_location(exit_up);
                    } else {
                        reader.signal_move(MoveDirection::Up);
                    }
                }
                if stair_down {
                    let exit_down = self.snapshot.as_ref().map(|s| s.location.exit_down).unwrap_or(0);
                    if exit_down > 0 {
                        reader.move_to_location(exit_down);
                    } else {
                        reader.signal_move(MoveDirection::Down);
                    }
                }
                if send_enter {
                    reader.signal_enter();
                }
                if send_collect {
                    reader.signal_collect();
                }
            }
        }
    }

    /// Status-bar feedback for an inventory drag & drop signal.
    fn report_inv_signal(&mut self, res: Option<Result<(), String>>, ok_text: String) {
        match res {
            Some(Ok(())) => self.notify(EventKind::Info, ok_text),
            Some(Err(e)) => self.notify(EventKind::Warn, format!("Inventory: {e}")),
            None => self.notify(EventKind::Warn, "Inventory: game not attached"),
        }
    }

    fn process_actions(&mut self, ctx: &egui::Context) {
        for action in std::mem::take(&mut self.pending) {
            match action {
                UiAction::WebSearch(q) => {
                    self.active_tab = ActiveTab::Prices;
                    self.start_web_search(q);
                }
                UiAction::MoveTo(id, label) => self.navigate_to_location(ctx, id, &label),
                UiAction::ClickTarget(i) => {
                    if let Some(s) = &self.snapshot {
                        if s.targets.get(i).is_some() {
                            self.selected_target = i;
                            if let Some(reader) = &self.reader {
                                reader.signal_target(i);
                            }
                        }
                    }
                }
                UiAction::CollectGround(i) => {
                    if let Some(s) = &self.snapshot {
                        if s.ground_items.get(i).is_some() {
                            if let Some(reader) = &self.reader {
                                reader.signal_collect_ground_item(i);
                            }
                        }
                    }
                }
                UiAction::MoveBagItem { slot_ptr, to, name } => {
                    let res = self.reader.as_ref().map(|r| r.signal_move_bag_item(slot_ptr, to));
                    self.report_inv_signal(res, format!("Moved {name}"));
                }
                UiAction::EquipItem { slot_ptr, equip_idx, name } => {
                    let res = self.reader.as_ref().map(|r| r.signal_equip_item(slot_ptr, equip_idx));
                    self.report_inv_signal(res, format!("Equipping {name}"));
                }
                UiAction::UnequipItem { equip_idx, name } => {
                    let res = self.reader.as_ref().map(|r| r.signal_unequip_item(equip_idx));
                    self.report_inv_signal(res, format!("Unequipping {name}"));
                }
                UiAction::OpenTab(tab) => {
                    self.active_tab = tab;
                }
                UiAction::OpenTerritory(region) => {
                    self.active_tab = ActiveTab::World;
                    self.world_subtab = WorldSubTab::Locations;
                    self.world_selected_territory = Some(region);
                    self.world_search.clear();
                    self.world_compact_detail = ctx.screen_rect().width() < WIDE_BREAKPOINT;
                }
                UiAction::FetchGuildDesc(_gid, htreeitem) => {
                    if let Some(reader) = &self.reader {
                        reader.select_guild_tree_item(htreeitem);
                    }
                }
                UiAction::OpenQuestInGame(quest_id) => {
                    if let Some(reader) = &self.reader {
                        match reader.open_quest_in_game(quest_id) {
                            Ok(()) => self.notify(
                                EventKind::Info,
                                format!("Opened quest #{quest_id} in-game to load details"),
                            ),
                            Err(e) => self.notify(EventKind::Warn, e),
                        }
                    } else {
                        self.notify(EventKind::Warn, "Connect to DarkSwords.exe to load quest details");
                    }
                }
                UiAction::OpenMob(mob_name) => {
                    self.active_tab = ActiveTab::World;
                    self.world_subtab = WorldSubTab::Mobs;
                    self.world_selected_mob = Some(mob_name);
                    self.world_search.clear();
                    self.world_compact_detail = ctx.screen_rect().width() < WIDE_BREAKPOINT;
                }
            }
        }
    }
}

impl eframe::App for TrackerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let effective_poll_ms = if self.auto_num0 {
            self.poll_ms.min(40)
        } else {
            self.poll_ms
        };
        if !self.demo && self.last_poll.elapsed() >= Duration::from_millis(effective_poll_ms) {
            self.poll();
        }
        // Background jobs are collected every frame, regardless of the visible tab.
        self.poll_web_search();
        self.poll_bag_market_sync();
        self.poll_shop_map();
        self.poll_bestiary_sync();
        self.item_icons.poll(ctx);
        self.mob_avatars.poll(ctx);
        self.register_live_mob_portraits(ctx);
        self.register_live_ground_images(ctx);
        let idle = !ctx.input(|i| i.focused)
            && !self.auto_num0
            && !self.auto_collect
            && !self.numpad_enabled
            && !self.auto_stairs;
        let repaint_ms = if self.demo {
            1000
        } else if idle {
            effective_poll_ms.max(250)
        } else {
            effective_poll_ms
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));

        self.handle_shortcuts(ctx);

        let wide = ctx.screen_rect().width() >= WIDE_BREAKPOINT;

        // Order matters: full-width status bar first, then nav, then content.
        self.status_bar(ctx, wide);
        if wide {
            self.sidebar(ctx);
        } else {
            self.compact_header(ctx);
        }

        let margin = if wide {
            Margin::symmetric(22, 16)
        } else {
            Margin::symmetric(10, 10)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::BG).inner_margin(margin))
            .show(ctx, |ui| {
                let snap = self.snapshot.take();
                match (&snap, self.active_tab) {
                    (None, tab) if tab.needs_game() => self.render_waiting(ui),
                    (Some(s), ActiveTab::Overview) => self.render_overview_tab(ui, s, wide),
                    (Some(s), ActiveTab::Stats) => {
                        let mut actions = Vec::new();
                        self.render_stats_tab(ui, s, &mut actions, wide);
                        self.pending.extend(actions);
                    }
                    (Some(s), ActiveTab::Gear) => self.render_gear_tab(ui, s),
                    (Some(s), ActiveTab::Skills) => self.render_skills_tab(ui, s),
                    (_, ActiveTab::Quests) => self.render_quests_tab(ui, snap.as_ref(), wide),
                    (_, ActiveTab::Prices) => self.render_prices_tab(ui),
                    (_, ActiveTab::World) => self.render_world_tab(ui, snap.as_ref()),
                    _ => {}
                }
                self.snapshot = snap;
            });

        self.process_actions(ctx);
    }
}

const AUTO_ATTACK_OVERRIDES_KEY: &str = "auto_attack_overrides";

fn encode_auto_attack_overrides(overrides: &HashMap<String, HashMap<String, bool>>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (territory, mobs) in overrides {
        if territory.is_empty() {
            continue;
        }
        for (mob_key, &enabled) in mobs {
            if mob_key.is_empty() {
                continue;
            }
            lines.push(format!(
                "{}\t{}\t{}",
                territory.replace(['\t', '\n', '\r'], " "),
                mob_key.replace(['\t', '\n', '\r'], " "),
                if enabled { "1" } else { "0" }
            ));
        }
    }
    lines.sort();
    lines.join("\n")
}

fn decode_auto_attack_overrides(raw: &str) -> HashMap<String, HashMap<String, bool>> {
    let mut out: HashMap<String, HashMap<String, bool>> = HashMap::new();
    for line in raw.lines() {
        let mut parts = line.split('\t');
        let Some(territory) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(mob_key) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(flag) = parts.next().map(str::trim) else {
            continue;
        };
        let enabled = match flag {
            "1" | "true" => true,
            "0" | "false" => false,
            _ => continue,
        };
        out.entry(territory.to_lowercase())
            .or_default()
            .insert(mob_key.to_lowercase(), enabled);
    }
    out
}

impl TrackerApp {
    pub(crate) fn save_auto_attack_overrides(&self) {
        let encoded = encode_auto_attack_overrides(&self.auto_attack_overrides);
        self.db.set_setting(AUTO_ATTACK_OVERRIDES_KEY, &encoded);
    }

    pub(crate) fn set_auto_attack_override(
        &mut self,
        territory_key: &str,
        mob_key: &str,
        desired: bool,
        default_enabled: bool,
    ) {
        if territory_key.is_empty() || mob_key.is_empty() {
            return;
        }
        if desired == default_enabled {
            if let Some(mobs) = self.auto_attack_overrides.get_mut(territory_key) {
                mobs.remove(mob_key);
                if mobs.is_empty() {
                    self.auto_attack_overrides.remove(territory_key);
                }
            }
        } else {
            self.auto_attack_overrides
                .entry(territory_key.to_string())
                .or_default()
                .insert(mob_key.to_string(), desired);
        }
        self.save_auto_attack_overrides();
    }

    pub(crate) fn clear_auto_attack_overrides_for_territory(&mut self, territory_key: &str) {
        if self.auto_attack_overrides.remove(territory_key).is_some() {
            self.save_auto_attack_overrides();
        }
    }
}

#[cfg(test)]
mod auto_attack_override_tests {
    use super::*;

    #[test]
    fn auto_attack_override_serialization_roundtrip() {
        let mut map: HashMap<String, HashMap<String, bool>> = HashMap::new();
        let df = map.entry("dark forest".into()).or_default();
        df.insert("robber".into(), false);
        df.insert("robber archer".into(), true);
        let ant = map.entry("antica".into()).or_default();
        ant.insert("heras crab".into(), true);

        let encoded = encode_auto_attack_overrides(&map);
        let decoded = decode_auto_attack_overrides(&encoded);
        assert_eq!(decoded, map);
    }
}
