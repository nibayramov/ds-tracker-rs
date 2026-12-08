//! UI state enums shared across tabs.

use std::time::Instant;

use eframe::egui::Color32;

use crate::ui::{icons, theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Overview,
    Stats,
    Gear,
    Skills,
    Quests,
    Prices,
    World,
}

impl ActiveTab {
    pub const ALL: [ActiveTab; 7] = [
        ActiveTab::Overview,
        ActiveTab::Stats,
        ActiveTab::Gear,
        ActiveTab::Skills,
        ActiveTab::Quests,
        ActiveTab::Prices,
        ActiveTab::World,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            ActiveTab::Overview => icons::SWORD,
            ActiveTab::Stats => icons::CHART_BAR,
            ActiveTab::Gear => icons::BACKPACK,
            ActiveTab::Skills => icons::SPARKLE,
            ActiveTab::Quests => icons::SCROLL,
            ActiveTab::Prices => icons::COINS,
            ActiveTab::World => icons::MAP_TRIFOLD,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ActiveTab::Overview => "Overview",
            ActiveTab::Stats => "Stats",
            ActiveTab::Gear => "Inventory",
            ActiveTab::Skills => "Skills",
            ActiveTab::Quests => "Quests",
            ActiveTab::Prices => "Market",
            ActiveTab::World => "World",
        }
    }

    /// Tabs that need a live game connection to show anything.
    pub fn needs_game(self) -> bool {
        matches!(
            self,
            ActiveTab::Overview | ActiveTab::Stats | ActiveTab::Gear | ActiveTab::Skills
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestFilter {
    #[default]
    All,
    Active,
    Ready,
    Nearby,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestTypeFilter {
    #[default]
    All,
    Missions,
    Story,
    Kill,
    Collect,
    DropHunt,
    Talk,
    Tracked,
    Pinned,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestSort {
    #[default]
    Status,
    Progress,
    Region,
    Name,
    Reward,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum QuestGroupMode {
    #[default]
    ByRegion,
    ByStatus,
    Flat,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SkillFilter {
    All,
    Skills,
    Spells,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SkillSort {
    Level,
    Progress,
    Name,
    Category,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorldSubTab {
    Mobs,
    Locations,
    Drops,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorldViewMode {
    Cards,
    Compact,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MobFilter {
    All,
    Encountered,
    CurrentZone,
    NearLevel,
    Aggressive,
    HasDrops,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DropFilter {
    All,
    Live,
    Official,
    Craft,
    Priced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MobSort {
    Name,
    Level,
    Seen,
    Drops,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LocSort {
    Territory,
    Level,
    Mobs,
    Visits,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DropSort {
    Item,
    Mob,
    Region,
    Count,
    Price,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PriceSubTab {
    WebSearch,
    BagValue,
    CurrentShop,
    Search,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WebSort {
    Item,
    Sell,
    BuyOrder,
    Qty,
    Shop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShopFilter {
    All,
    ForSale,
    BuyOrders,
    InBag,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ShopSort {
    Item,
    Price,
    BuyOrder,
    Qty,
    VsMarket,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BagFilter {
    All,
    HasBuyer,
    NoBuyer,
    TradableOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BagViewMode {
    ByItem,
    SellRoute,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BagSort {
    Item,
    Qty,
    UnitPrice,
    MarketAsk,
    TotalValue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WebFilter {
    All,
    HasSell,
    HasBuy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LedgerFilter {
    All,
    HasSell,
    HasBuy,
    Flips,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PriceSort {
    Name,
    LowestAsk,
    BestBuy,
    Spread,
    MostShops,
    Updated,
}

/// Cross-tab actions requested by the UI, handled once per frame.
pub enum UiAction {
    /// Search an item on darkswords.net and switch to Prices › Market.
    WebSearch(String),
    /// Travel to an in-game location (falls back to copying `#id`).
    MoveTo(i32, String),
    /// Click (select) a target in the current room by index.
    ClickTarget(usize),
    /// Pick up an item/corpse on the ground by 0-based GroundPanel index.
    CollectGround(usize),
    /// Switch to another top-level tab.
    OpenTab(ActiveTab),
    /// Open a territory directly in World Codex -> Territories.
    OpenTerritory(String),
    /// Silently select a guild node in TGuildTreeForm to fetch its 15-level descriptions.
    FetchGuildDesc(i32, u32),
    /// Open a quest in-game via TQuestListForm.dsTextBox1 double-click to fetch full details.
    OpenQuestInGame(i32),
    /// Open a mob directly in World Codex -> Mobs.
    OpenMob(String),
    /// Drag a bag item to the empty bag cell centered at `to` (bag-panel client pixels).
    MoveBagItem { slot_ptr: u32, to: (i32, i32), name: String },
    /// Drag a bag item onto canonical paperdoll slot `equip_idx`.
    EquipItem { slot_ptr: u32, equip_idx: usize, name: String },
    /// Unequip canonical paperdoll slot `equip_idx` into the bag.
    UnequipItem { equip_idx: usize, name: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Info,
    Success,
    Drop,
    Travel,
    Warn,
}

impl EventKind {
    pub fn color(self) -> Color32 {
        match self {
            EventKind::Info => theme::BLUE,
            EventKind::Success => theme::GREEN,
            EventKind::Drop => theme::GOLD,
            EventKind::Travel => theme::TEAL,
            EventKind::Warn => theme::AMBER,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            EventKind::Info => icons::INFO,
            EventKind::Success => icons::CHECK_CIRCLE,
            EventKind::Drop => icons::STAR,
            EventKind::Travel => icons::ARROW_RIGHT,
            EventKind::Warn => icons::WARNING,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GearSubTab {
    Equipped,
    Inventory,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoverSlotKind {
    Upgrade,
    FutureUpgrade,
    Sidegrade,
    SameSlot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HoveredSlotHint {
    pub slot_idx: usize,
    pub kind: HoverSlotKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InvFilter {
    All,
    Equipment,
    Upgrades,
    Sellable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildArchetype {
    DexMelee,
    StrMelee,
    Mage,
    Tank,
    Hybrid,
}

impl BuildArchetype {
    pub const ALL: [BuildArchetype; 5] = [
        BuildArchetype::DexMelee,
        BuildArchetype::StrMelee,
        BuildArchetype::Mage,
        BuildArchetype::Tank,
        BuildArchetype::Hybrid,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BuildArchetype::DexMelee => "Agile / DEX",
            BuildArchetype::StrMelee => "Strength / STR",
            BuildArchetype::Mage => "Mage / INT",
            BuildArchetype::Tank => "Tank / CON",
            BuildArchetype::Hybrid => "Balanced",
        }
    }
}

/// Latest notable event, shown in the status bar.
pub struct AppEvent {
    pub kind: EventKind,
    pub text: String,
    pub at: Instant,
}
