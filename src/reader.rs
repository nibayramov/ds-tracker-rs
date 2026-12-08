use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_IMAGE, PAGE_EXECUTE_READWRITE,
    PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
   
    PostMessageW, SendMessageW, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_SETTEXT,
};

#[derive(Clone, Debug, Default)]
pub struct LocationInfo {
    pub location_id: i32,
    pub location_name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub region_id: i32,
    pub region: String,
    pub kingdom: String,
    pub world: String,
    pub marker: i32,
    pub exit_up: i32,
    pub exit_down: i32,
    pub exit_n: i32,
    pub exit_s: i32,
    pub exit_w: i32,
    pub exit_e: i32,
}

#[derive(Clone, Debug, Default)]
pub struct StatRow {
    pub base: i32,
    pub guild: i32,
    pub eq: i32,
    pub magic: i32,
    pub presents: i32,
    pub total: i32,
}

impl StatRow {
    pub fn computed_total(&self) -> i32 {
        if self.total != 0 {
            self.total
        } else {
            self.base + self.guild + self.eq + self.magic + self.presents
        }
    }
}

#[derive(Clone, Debug)]
pub struct FullStatEntry {
    pub name: &'static str,
    pub group: u8,
    pub row: StatRow,
}

#[derive(Clone, Debug, Default)]
pub struct StatsInfo {
    pub con: StatRow,
    pub str_stat: StatRow,
    pub dex: StatRow,
    pub int_stat: StatRow,
    pub hp_total: i32,
    pub mp_total: i32,
    pub dam_guild: i32,
    pub chth_guild: i32,
    pub ac_guild: i32,
    pub table: Vec<FullStatEntry>,
}

#[derive(Clone, Debug, Default)]
pub struct GearStats {
    pub con: i32,
    pub str_stat: i32,
    pub dex: i32,
    pub int_stat: i32,
    pub base_min_dam: i32,
    pub base_max_dam: i32,
    pub bonus_dam: i32,
    pub abs: i32,
    pub chth: i32,
    pub ac: i32,
    pub chtc: i32,
    pub mag_dam: i32,
    pub hp: i32,
    pub mp: i32,
    pub hp_regen: i32,
    pub mp_regen: i32,
    pub fire_res: i32,
    pub cold_res: i32,
    pub light_res: i32,
    pub vampire: i32,
    pub reflection: i32,
    pub soaking: i32,
    pub mana_steal: i32,
    pub suppression: i32,
    pub carry_weight: i32,
}

impl GearStats {
    /// Zero-allocation check for whether any stat field is non-zero.
    #[inline]
    pub fn has_any_stats(&self) -> bool {
        self.base_min_dam > 0
            || self.base_max_dam > 0
            || (self.con
                | self.str_stat
                | self.dex
                | self.int_stat
                | self.bonus_dam
                | self.abs
                | self.chth
                | self.ac
                | self.chtc
                | self.mag_dam
                | self.hp
                | self.mp
                | self.hp_regen
                | self.mp_regen
                | self.fire_res
                | self.cold_res
                | self.light_res
                | self.vampire
                | self.reflection
                | self.soaking
                | self.mana_steal
                | self.suppression
                | self.carry_weight)
                != 0
    }
}

impl std::ops::AddAssign<&GearStats> for GearStats {
    fn add_assign(&mut self, rhs: &GearStats) {
        self.con += rhs.con;
        self.str_stat += rhs.str_stat;
        self.dex += rhs.dex;
        self.int_stat += rhs.int_stat;
        self.base_min_dam += rhs.base_min_dam;
        self.base_max_dam += rhs.base_max_dam;
        self.bonus_dam += rhs.bonus_dam;
        self.abs += rhs.abs;
        self.chth += rhs.chth;
        self.ac += rhs.ac;
        self.chtc += rhs.chtc;
        self.mag_dam += rhs.mag_dam;
        self.hp += rhs.hp;
        self.mp += rhs.mp;
        self.hp_regen += rhs.hp_regen;
        self.mp_regen += rhs.mp_regen;
        self.fire_res += rhs.fire_res;
        self.cold_res += rhs.cold_res;
        self.light_res += rhs.light_res;
        self.vampire += rhs.vampire;
        self.reflection += rhs.reflection;
        self.soaking += rhs.soaking;
        self.mana_steal += rhs.mana_steal;
        self.suppression += rhs.suppression;
        self.carry_weight += rhs.carry_weight;
    }
}

#[derive(Clone, Debug, Default)]
pub struct GearItem {
    pub slot_order: u8,
    pub slot: String,
    pub item_id: i32,
    pub unique_id: i32,
    pub item_type: u8,
    pub base_name: String,
    pub enchants: String,
    pub is_artifact: bool,
    pub item_level: i32,
    pub durability: i32,
    pub max_durability: i32,
    pub weight: i32,
    pub stats: GearStats,
}

#[derive(Clone, Debug, Default)]
struct CachedGearMeta {
    item_type: u8,
    base_name: String,
    enchants: String,
    is_artifact: bool,
    item_level: i32,
    max_durability: i32,
    weight: i32,
    stats: GearStats,
}

#[derive(Clone, Debug, Default)]
pub struct GuildInfo {
    pub name: String,
    pub level: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GuildKind {
    #[default]
    Regular,
    Cult,
    Order,
}

impl GuildKind {
    pub fn as_u8(self) -> u8 {
        match self {
            GuildKind::Regular => 0,
            GuildKind::Cult => 1,
            GuildKind::Order => 3,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => GuildKind::Cult,
            3 => GuildKind::Order,
            _ => GuildKind::Regular,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GuildKind::Regular => "Guild",
            GuildKind::Cult => "Cult",
            GuildKind::Order => "Order",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GuildTreeNode {
    pub id: i32,
    pub name: String,
    pub level: i32,
    pub parent_id: Option<i32>,
    pub sort_order: i32,
    pub kind: GuildKind,
    pub htreeitem: u32,
    /// 15 per-level bonus descriptions (Lv 1..15) if loaded in memory by the client.
    pub level_descs: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SkillInfo {
    pub name: String,
    pub level: i32,
}

#[derive(Clone, Debug, Default)]
pub struct TargetInfo {
    pub index: usize,
    pub entity_id: i32,
    pub is_mob: bool,
    pub level: i32,
    pub label: String,
}

#[derive(Clone, Debug, Default)]
pub struct KnownDrop {
    pub item_id: i32,
    pub item_name: String,
    pub craft_use: String,
    pub mob_name: String,
    pub region_hint: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShopItem {
    pub item_id: i32,
    pub name: String,
    pub description: String,
    pub level: i32,
    pub price: u64,     // Sell price (what shop sells for, +0x18)
    pub buy_price: u64, // Buy order price (what shop pays you, +0x20)
    pub qty: i32,       // Stock quantity (+0x0C)
    pub side: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShopSnapshot {
    pub shop_id: String,
    pub shop_name: String,
    pub items: Vec<ShopItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLootEvent {
    pub mob_name: String,
    pub base_name: String,
    pub raw_name: String,
    pub qty: u32,
}

/// Parse a DarkSwords chat log line for corpse-loot item drops:
/// `"You loot the corpse of <Mob> and pick <Item>[ (N)| xN]."`
///
/// Ignores currency pickups (`"13524 gold"`, `"2 platinum"`, etc.), ground pickups
/// (`"You pick up Mandrake Root."`), crop gathering (`"You gather some crops of ..."`),
/// and other players' corpse loots (`"<Player> loots the corpse of ..."`).
pub fn parse_corpse_loot_line(line: &str) -> Option<ChatLootEvent> {
    let s = line.trim();
    let rest = s.strip_prefix("You loot the corpse of ")?;
    let (mob_raw, item_part) = rest.split_once(" and pick ")?;
    let mob_name = mob_raw.trim();
    if mob_name.is_empty() {
        return None;
    }
    let item_clean = item_part.trim().trim_end_matches('.').trim();
    if item_clean.is_empty() {
        return None;
    }

    // Ignore currency drops like "13524 gold", "2 platinum", "5 palladium"
    if let Some((first, tail)) = item_clean.split_once(' ') {
        if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            let unit = tail.trim().to_ascii_lowercase();
            if matches!(
                unit.as_str(),
                "gold" | "platinum" | "palladium" | "silver" | "copper" | "coins"
            ) {
                return None;
            }
        }
    }

    // Parse optional trailing stack count: " (3)", " (x3)", " x3"
    // (Never strip "[340]" which is an item-level tag on scaled gear.)
    let (raw_without_qty, qty) = split_loot_qty(item_clean);
    let raw_name = raw_without_qty.trim();
    if raw_name.is_empty() {
        return None;
    }
    let (base_name, _, _) = split_gear_name(raw_name);
    if base_name.is_empty() {
        return None;
    }
    Some(ChatLootEvent {
        mob_name: mob_name.to_string(),
        base_name,
        raw_name: raw_name.to_string(),
        qty,
    })
}

fn split_loot_qty(s: &str) -> (&str, u32) {
    // Pattern 1: "... (3)" or "... (x3)" or "... (X3)"
    if let Some(open) = s.rfind(" (") {
        if s.ends_with(')') {
            let inner = &s[open + 2..s.len() - 1];
            let num_str = inner.strip_prefix(['x', 'X']).unwrap_or(inner);
            if !num_str.is_empty() && num_str.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = num_str.parse::<u32>() {
                    if n > 0 {
                        return (&s[..open], n);
                    }
                }
            }
        }
    }
    // Pattern 2: "... x3" or "... X3"
    if let Some(pos) = s.rfind(' ') {
        let tok = &s[pos + 1..];
        if let Some(num_str) = tok.strip_prefix(['x', 'X']) {
            if !num_str.is_empty() && num_str.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(n) = num_str.parse::<u32>() {
                    if n > 0 {
                        return (&s[..pos], n);
                    }
                }
            }
        }
    }
    (s, 1)
}

#[derive(Clone, Debug, Default)]
pub struct BagItem {
    pub item_id: i32,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct InventoryItem {
    /// Live `TdsInventoryItem` pointer in `DarkSwords.exe` (0 for demo/test data).
    pub slot_ptr: u32,
    pub grid_x: i32,
    pub grid_y: i32,
    pub item_id: i32,
    pub unique_id: i32,
    pub item_type: u8,
    pub qty: usize,
    pub base_name: String,
    pub enchants: String,
    pub is_artifact: bool,
    pub item_level: i32,
    pub durability: i32,
    pub max_durability: i32,
    pub weight: i32,
    pub stats: GearStats,
}

/// Aggregate rich `InventoryItem` slots into deduplicated `BagItem` counts for drop tracking & bag valuation.
pub fn aggregate_bag_items(inv: &[InventoryItem]) -> Vec<BagItem> {
    let mut counts: HashMap<i32, (String, usize)> = HashMap::new();
    for item in inv {
        if item.item_id <= 0 {
            continue;
        }
        let entry = counts
            .entry(item.item_id)
            .or_insert_with(|| (item.base_name.clone(), 0));
        entry.1 += item.qty.max(1);
    }
    let mut out: Vec<BagItem> = counts
        .into_iter()
        .map(|(item_id, (name, count))| BagItem {
            item_id,
            name,
            count,
        })
        .collect();
    out.sort_by(|a, b| crate::ui::widgets::cmp_ci(&a.name, &b.name));
    out
}

#[derive(Clone, Debug, Default)]
pub struct ActiveAffect {
    pub name: String,
    pub value: Option<String>,
    pub remaining_secs: i32,
    pub is_toggle: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VitalsInfo {
    pub cur_hp: i32,
    pub max_hp: i32,
    pub cur_mp: i32,
    pub max_mp: i32,
    pub exp_cur: u64,
    pub exp_max: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QuestType {
    #[default]
    Unknown,
    Kill,     // 1
    Collect,  // 2
    DropHunt, // 3
    Talk,     // 4
}

impl QuestType {
    pub fn from_raw(v: i32) -> Self {
        match v {
            1 => Self::Kill,
            2 => Self::Collect,
            3 => Self::DropHunt,
            4 => Self::Talk,
            _ => Self::Unknown,
        }
    }

    pub fn to_raw(self) -> i32 {
        match self {
            Self::Kill => 1,
            Self::Collect => 2,
            Self::DropHunt => 3,
            Self::Talk => 4,
            Self::Unknown => 0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Kill => "Kill",
            Self::Collect => "Collect",
            Self::DropHunt => "Drop-Hunt",
            Self::Talk => "Talk / Story",
            Self::Unknown => "Quest",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum QuestStatus {
    #[default]
    Story,         // 0
    InProgress,    // 1
    ReadyToTurnIn, // 2
    Failed,        // 4
}

impl QuestStatus {
    pub fn from_raw(v: i32) -> Self {
        match v {
            1 => Self::InProgress,
            2 => Self::ReadyToTurnIn,
            4 => Self::Failed,
            _ => Self::Story,
        }
    }

    pub fn to_raw(self) -> i32 {
        match self {
            Self::Story => 0,
            Self::InProgress => 1,
            Self::ReadyToTurnIn => 2,
            Self::Failed => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InProgress => "In Progress",
            Self::ReadyToTurnIn => "Ready to Turn In",
            Self::Failed => "Failed / Expired",
            Self::Story => "Story",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct QuestInfo {
    pub quest_id: i32,
    pub quest_type: QuestType,
    pub name: String,
    pub description: String,
    pub display_text: String,
    pub current_count: i32,
    pub required_count: i32,
    pub target_name: String,
    pub reward: String,
    pub status: QuestStatus,
    pub tracked: bool,
    /// `< 0` = `-location_id`, `> 0` = `region_id`, `0` = none.
    pub target_loc_or_region: i32,
}

#[derive(Clone, Debug, Default)]
pub struct GroundItemInfo {
    pub index: usize,
    pub entity_id: i32,
    pub amount: i32,
    pub label: String,
    pub image_key: String,
}

#[derive(Clone, Debug, Default)]
pub struct GameSnapshot {
    pub name: String,
    pub level: i32,
    pub experience: i32,
    pub gold: u64,
    pub bank_gold: u64,
    pub currencies: Vec<(String, u64)>,
    pub location: LocationInfo,
    /// Remaining location IDs along the game's active map path (starting at current tile),
    /// matching `TDSLoc.IsOnActivePath` (`TDSMap + 0x55` active flag, `+0x5C` generation,
    /// `+0x64` current step, `+0x68` total steps; `TDSLoc + 0xC8` in-path byte,
    /// `+0xCC` increasing step index, `+0xD0` visited generation, `+0x48..+0x5F` 6 neighbors).
    pub active_path: Vec<i32>,
    pub stats: StatsInfo,
    pub vitals: VitalsInfo,
    pub affects: Vec<ActiveAffect>,
    /// Grindstone / Catalyst PvE toggle (`[[TMainForm + 0x744] + 0x22A] != 0`, the `E` toggle button); not listed in the affect list.
    pub grindstone_active: bool,
    pub guilds: std::sync::Arc<Vec<GuildInfo>>,
    pub guild_tree: std::sync::Arc<Vec<GuildTreeNode>>,
    pub skills: std::sync::Arc<Vec<SkillInfo>>,
    pub spells: std::sync::Arc<Vec<SkillInfo>>,
    /// Bumps whenever the slow-read data (guilds/skills/spells) is re-read.
    pub slow_gen: u64,
    /// Monotonic snapshot counter, stamped by the app when a snapshot is accepted.
    pub seq: u64,
    /// Lazily computed per-snapshot build detection (see `gear::build::detect_build`).
    pub build_cache: std::cell::OnceCell<crate::app::tabs::gear::build::BuildContext>,
    pub gear: Vec<GearItem>,
    pub quests: Vec<QuestInfo>,
    pub targets: Vec<TargetInfo>,
    pub ground_items: Vec<GroundItemInfo>,
    pub dblclick_attack_blocked: bool,
}

fn slot_name_and_order(x: i32, y: i32) -> (u8, String) {
    match (x, y) {
        (85, 9) => (0, "Head".to_string()),
        (10, 84) => (1, "Neck".to_string()),
        (160, 84) => (2, "Cloak".to_string()),
        (160, 159) => (3, "Armor".to_string()),
        (10, 159) => (4, "Gloves".to_string()),
        (10, 384) => (5, "Belt".to_string()),
        (160, 384) => (6, "Legs".to_string()),
        (85, 459) => (7, "Boots".to_string()),
        (10, 309) => (8, "Main Hand".to_string()),
        (160, 309) => (9, "Off Hand".to_string()),
        (10, 234) => (10, "Left Ring".to_string()),
        (160, 234) => (11, "Right Ring".to_string()),
        _ => (99, format!("Slot ({x}, {y})")),
    }
}

fn split_gear_name(raw: &str) -> (String, String, bool) {
    let trimmed = raw.trim();
    let (clean, is_artifact) = if let Some(stripped) = trimmed.strip_suffix("[*]") {
        (stripped.trim(), true)
    } else {
        (trimmed, false)
    };
    if let Some(pos) = clean.find("] of ") {
        return (
            clean[..pos + 1].trim().to_string(),
            clean[pos + 2..].trim().to_string(),
            is_artifact,
        );
    }
    // Look for first " of <Word> +<digits>" enchant suffix
    let bytes = clean.as_bytes();
    let mut search_from = 0usize;
    while let Some(rel) = clean[search_from..].find(" of ") {
        let idx = search_from + rel;
        let after = &clean[idx + 4..];
        let mut parts = after.split_whitespace();
        let _word = parts.next();
        if let Some(tok) = parts.next() {
            if tok.starts_with('+') && tok[1..].chars().all(|c| c.is_ascii_digit()) && tok.len() > 1 {
                return (
                    clean[..idx].trim().to_string(),
                    clean[idx + 1..].trim().to_string(),
                    is_artifact,
                );
            }
        }
        search_from = idx + 4;
        if search_from >= bytes.len() {
            break;
        }
    }
    (clean.to_string(), String::new(), is_artifact)
}

/// `TMainForm` player-data offsets as of DarkSwords.exe 4.1.0.3. Always add them to the
/// calibrated base from `DarkSwordsReader::player_data_base`, never to `main_form` directly.
const MF_NAME: u32 = 0x15E8;
const MF_LEVEL: u32 = 0x163B;
const MF_PLAYER_ITEM: u32 = 0x1788;

/// Delphi `ShortString` holding a character name: length 2..=30, no control bytes.
fn shortstr_plausible(raw: &[u8]) -> bool {
    let Some(&len) = raw.first() else {
        return false;
    };
    let len = len as usize;
    (2..=30).contains(&len)
        && raw.len() > len
        && raw[1..=len].iter().all(|&b| b >= 0x20 && b != 0x7F)
        && raw[1..=len].iter().any(|b| b.is_ascii_alphanumeric() || *b >= 0x80)
}

pub fn find_darkswords_pid() -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if exe.eq_ignore_ascii_case("darkswords.exe") {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

/// Returns true while the given Windows virtual key code is currently held down.
pub fn is_vk_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

struct CachedSlotImage {
    size: usize,
    version: u64,
    /// `TMemoryStream.FMemory` addresses already confirmed to hold `bytes`,
    /// avoiding repeated full-buffer reads when multiple slots share the same `item_id`.
    known_ptrs: Vec<u32>,
    bytes: Vec<u8>,
}

pub struct DarkSwordsReader {
    pid: u32,
    handle: HANDLE,
    globals: HashMap<String, u32>,
    gear_cache: RefCell<HashMap<(i32, i32), CachedGearMeta>>,
    gear_image_cache: RefCell<HashMap<i32, CachedSlotImage>>,
    mob_image_cache: RefCell<HashMap<String, CachedSlotImage>>,
    ground_image_cache: RefCell<HashMap<String, CachedSlotImage>>,
    last_inv_sig: RefCell<u64>,
    chat_seeded: Cell<bool>,
    last_chat_run_ptr: Cell<u32>,
    slow_cache: RefCell<Option<(std::time::Instant, SlowData)>>,
    missing_attempts: RefCell<HashMap<(i32, i32), std::time::Instant>>,
    stats_cache: RefCell<Option<(std::time::Instant, Vec<FullStatEntry>)>>,
    slow_gen_counter: Cell<u64>,
    quest_cache: RefCell<HashMap<u32, (std::time::Instant, [u8; 0x5C], QuestInfo)>>,
    /// Shift of the `TMainForm` player-data block vs. the `MF_*` baseline offsets,
    /// found at runtime by `player_data_base` (survives game updates that add fields).
    mf_delta: Cell<Option<i32>>,
}

#[derive(Clone, Default)]
struct SlowData {
    guilds: std::sync::Arc<Vec<GuildInfo>>,
    guild_tree: std::sync::Arc<Vec<GuildTreeNode>>,
    skills: std::sync::Arc<Vec<SkillInfo>>,
    spells: std::sync::Arc<Vec<SkillInfo>>,
    gen: u64,
}

impl Drop for DarkSwordsReader {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDirection {
    Forward,
    Back,
    Left,
    Right,
    Up,
    Down,
}

impl DarkSwordsReader {
    pub fn attach(pid: u32) -> Result<Self, String> {
        let handle = unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, 0, pid) };
        if handle.is_null() {
            return Err(format!(
                "Failed to open DarkSwords.exe (PID {pid}). Run as Administrator if needed."
            ));
        }
        let mut reader = Self {
            pid,
            handle,
            globals: HashMap::new(),
            gear_cache: RefCell::new(HashMap::new()),
            gear_image_cache: RefCell::new(HashMap::new()),
            mob_image_cache: RefCell::new(HashMap::new()),
            ground_image_cache: RefCell::new(HashMap::new()),
            last_inv_sig: RefCell::new(0),
            chat_seeded: Cell::new(false),
            last_chat_run_ptr: Cell::new(0),
            slow_cache: RefCell::new(None),
            missing_attempts: RefCell::new(HashMap::new()),
            stats_cache: RefCell::new(None),
            slow_gen_counter: Cell::new(0),
            quest_cache: RefCell::new(HashMap::new()),
            mf_delta: Cell::new(None),
        };
        reader.discover_globals();
        if !reader.globals.contains_key("TMainForm") {
            return Err("Attached to DarkSwords.exe, but TMainForm not found yet (game still loading?).".into());
        }
        // Seed chat log cursor to current tail so pre-existing history is not replayed as new drops
        let _ = reader.poll_new_chat_lines();
        Ok(reader)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// True while the attached process is still running.
    pub fn is_alive(&self) -> bool {
        let mut code: u32 = 0;
        let ok = unsafe { windows_sys::Win32::System::Threading::GetExitCodeProcess(self.handle, &mut code) };
        ok != 0 && code == 259 // STILL_ACTIVE
    }

    /// Trigger DarkSwords' built-in Map navigator ("Travel to specified point") without
    /// requiring game focus or cursor movement.
    ///
    /// If map auto-walk is currently active (`[TMapForm + 0x445] != 0`), stop it synchronously
    /// via `TMapForm.OnKeyUp(VK_SPACE)` -> `TDSMap.StopMoving` without requiring focus.
    /// Returns `true` if auto-walk was active and stopped.
    pub fn stop_moving(&self) -> bool {
        let Some(&map_form) = self.globals.get("TMapForm") else {
            return false;
        };
        let is_moving = self
            .read_mem(map_form + 0x445, 1)
            .first()
            .copied()
            .unwrap_or(0)
            != 0;
        if !is_moving {
            return false;
        }
        let map_hwnd = self.read_u32(map_form + 0x180) as usize as HWND;
        if map_hwnd.is_null() {
            return false;
        }
        const VK_SPACE: usize = 0x20;
        let lparam_space_up: isize = 1 | (0x39 << 16) | (1 << 30) | (1 << 31);
        unsafe {
            SendMessageW(map_hwnd, WM_KEYUP, VK_SPACE, lparam_space_up);
        }
        true
    }

    /// Trigger in-game map auto-walk to `loc_id` without stealing focus or opening any menu.
    /// Sets `TMapForm.Edit1` text via `WM_SETTEXT`, then dispatches `WM_COMMAND` with the
    /// `FCommand` ID of `[TMapForm + 0x414]` (`TTntMenuItem`) to `TTntPopupList.FWindow`,
    /// which directly invokes `TTntMenuItem.Click` -> `TMapForm.MoveToLocation(loc_id, True)`.
    pub fn move_to_location(&self, loc_id: i32) -> bool {
        if loc_id <= 0 {
            return false;
        }
        let Some(&map_form) = self.globals.get("TMapForm") else {
            return false;
        };
        let Some(&popup_list) = self.globals.get("TTntPopupList") else {
            return false;
        };
        let edit_ctrl = self.read_u32(map_form + 0x324);
        let menu_item = self.read_u32(map_form + 0x414);
        if edit_ctrl == 0 || menu_item == 0 {
            return false;
        }
        let edit_hwnd = self.read_u32(edit_ctrl + 0x180) as usize as HWND;
        let popup_hwnd = self.read_u32(popup_list + 0x10) as usize as HWND;
        let menu_cmd = self.read_u16(menu_item + 0x50) as usize;
        if edit_hwnd.is_null() || popup_hwnd.is_null() || menu_cmd == 0 {
            return false;
        }

        let wide: Vec<u16> = loc_id
            .to_string()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        const WM_COMMAND: u32 = 0x0111;
        // 0. If already auto-walking ([TMapForm + 0x445] != 0), stop the current route first.
        self.stop_moving();
        unsafe {
            // 1. Put location ID into TMapForm.Edit1 (synchronous so `wide` stays valid)
            SendMessageW(edit_hwnd, WM_SETTEXT, 0, wide.as_ptr() as isize);
            // 2. Post WM_COMMAND asynchronously to TTntPopupList.FWindow -> TTntMenuItem.Click ->
            //    MoveToLocation. Must use PostMessageW (not SendMessageW) because an unreachable
            //    destination opens a modal "Cannot find the path." dialog that would otherwise
            //    block ds-tracker-rs's UI thread until dismissed.
            PostMessageW(popup_hwnd, WM_COMMAND, menu_cmd, 0) != 0
        }
    }

    /// Silently select a guild node in `TGuildTreeForm`'s `TTntTreeView` via `TVM_SELECTITEM`
    /// so `DarkSwords.exe` fetches its 15 per-level descriptions from the server into
    /// `TGuildInfo + 0x10..+0x48` without stealing window focus or beeping.
    pub fn select_guild_tree_item(&self, htreeitem: u32) -> bool {
        if htreeitem == 0 {
            return false;
        }
        let guild_form = match self.globals.get("TGuildTreeForm").copied() {
            Some(p) if p != 0 => p,
            _ => return false,
        };
        let tree_view = self.read_u32(guild_form + 0x2FC);
        if tree_view == 0 {
            return false;
        }
        let tree_hwnd = self.read_u32(tree_view + 0x180) as HWND;
        if tree_hwnd.is_null() {
            return false;
        }
        const TVM_SELECTITEM: u32 = 0x110B;
        const TVGN_CARET: usize = 9;
        unsafe {
            PostMessageW(tree_hwnd, TVM_SELECTITEM, TVGN_CARET, htreeitem as isize);
        }
        true
    }

    /// Select (and, when in-game AGR / `dsButton18` is off, immediately attack) the
    /// `target_index`-th entry in `TargetPanel` without requiring game focus or cursor movement.
    ///
    /// Unlike `TdsContainerPanel.MouseDown` (`WM_LBUTTONDOWN`), `WMLButtonDblClk` (`0x0203`)
    /// does not check `GetCursorPos()`: it reads `(x, y)` directly from `lParam`, resolves the
    /// item via `ItemAtPos` against `[TdsPlayerItem + 0x1C..+0x2C]`, calls `SetSelected(item)`,
    /// and invokes `TMainForm.TargetPanelDblClick` -> `AttackAction.Execute()` for mobs when
    /// `[dsButton18 + 0x22A] == 0`.
    pub fn signal_target(&self, target_index: usize) -> bool {
        let Some(&main_form) = self.globals.get("TMainForm") else {
            return false;
        };
        let target_panel = self.read_u32(main_form + 0x5D8);
        if target_panel == 0 {
            return false;
        }
        let target_hwnd = self.read_u32(target_panel + 0x180) as usize as HWND;
        let tlist = self.read_u32(target_panel + 0x228);
        if target_hwnd.is_null() || tlist == 0 {
            return false;
        }
        let flist = self.read_u32(tlist + 4);
        let fcount = self.read_u32(tlist + 8) as usize;
        if target_index >= fcount || fcount > 50 || flist == 0 {
            return false;
        }
        let item_ptr = self.read_u32(flist + (target_index as u32) * 4);
        if item_ptr == 0 {
            return false;
        }
        let (cx, cy) = self.read_target_hit_center(item_ptr);
        let lparam = ((cy as u32 & 0xFFFF) << 16 | (cx as u32 & 0xFFFF)) as isize;
        unsafe {
            PostMessageW(target_hwnd, WM_LBUTTONDBLCLK, 0, lparam) != 0
        }
    }

    /// Open a quest in-game by posting `WM_LBUTTONDBLCLK` to `TQuestListForm.dsTextBox1`
    /// (`+0x2F8`) at the matching `TdsTextItem`'s hit-test rect (`+0x20..+0x2C`), where
    /// `[item + 0x40]` points to the `TQuest` object (`+0x04 = quest_id`).
    /// This triggers the game client to fetch full description/target/reward from the server.
    pub fn open_quest_in_game(&self, quest_id: i32) -> Result<(), String> {
        let Some(&quest_form) = self.globals.get("TQuestListForm") else {
            return Err("TQuestListForm not found in DarkSwords.exe".into());
        };
        let text_box = self.read_u32(quest_form + 0x2F8);
        if text_box == 0 {
            return Err("Quest list control not initialized".into());
        }
        let hwnd = self.read_u32(text_box + 0x180) as usize as HWND;
        let tlist = self.read_u32(text_box + 0x228);
        if hwnd.is_null() || tlist == 0 {
            return Err("Quest list window handle unavailable".into());
        }
        let flist = self.read_u32(tlist + 4);
        let fcount = self.read_u32(tlist + 8) as usize;
        if flist == 0 || fcount == 0 || fcount > 500 {
            return Err("Quest list is empty in-game".into());
        }
        let raw = self.read_mem(flist, fcount * 4);
        for chunk in raw.chunks_exact(4) {
            let item_ptr = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if item_ptr < 0x10000 {
                continue;
            }
            let quest_ptr = self.read_u32(item_ptr + 0x40);
            if quest_ptr < 0x10000 {
                continue;
            }
            if self.read_i32(quest_ptr + 0x04) == quest_id {
                let left = self.read_i32(item_ptr + 0x20);
                let top = self.read_i32(item_ptr + 0x24);
                let right = self.read_i32(item_ptr + 0x28);
                let bottom = self.read_i32(item_ptr + 0x2C);
                let cx = if right > left { (left + right) / 2 } else { 80 };
                let cy = if bottom > top { (top + bottom) / 2 } else { 56 };
                let lparam = ((cy as u32 & 0xFFFF) << 16 | (cx as u32 & 0xFFFF)) as isize;
                unsafe {
                    PostMessageW(hwnd, WM_LBUTTONDBLCLK, 0, lparam);
                }
                return Ok(());
            }
        }
        Err("Quest is not currently listed in the in-game quest panel".into())
    }

    /// Forward a virtual key (`WM_KEYDOWN` + `WM_KEYUP`) directly to `TMainForm`'s `HWND`
    /// (`[TMainForm + 0x180]`) without stealing focus.
    ///
    /// Intended to be called while the user is physically pressing the key in `ds-tracker-rs`
    /// so `TMainForm.FormKeyDown`'s key-state check succeeds.
    fn signal_main_key(&self, vk: usize, scan: isize, extended: bool) -> bool {
        let Some(&main_form) = self.globals.get("TMainForm") else {
            return false;
        };
        let main_hwnd = self.read_u32(main_form + 0x180) as usize as HWND;
        if main_hwnd.is_null() {
            return false;
        }
        let ext: isize = if extended { 1 << 24 } else { 0 };
        let lparam_down: isize = 1 | (scan << 16) | ext;
        let lparam_up: isize = 1 | (scan << 16) | ext | (1 << 30) | (1 << 31);
        unsafe {
            let down = PostMessageW(main_hwnd, WM_KEYDOWN, vk, lparam_down) != 0;
            let up = PostMessageW(main_hwnd, WM_KEYUP, vk, lparam_up) != 0;
            down && up
        }
    }

    /// Forward a directional movement key (`ArrowUp/Down/Left/Right`, `PageUp/PageDown`)
    /// directly to `TMainForm`'s `HWND` without stealing focus.
    pub fn signal_move(&self, dir: MoveDirection) -> bool {
        let (vk, scan): (usize, isize) = match dir {
            MoveDirection::Forward => (0x26, 0x48), // VK_UP
            MoveDirection::Back => (0x28, 0x50),    // VK_DOWN
            MoveDirection::Left => (0x25, 0x4B),    // VK_LEFT
            MoveDirection::Right => (0x27, 0x4D),   // VK_RIGHT
            MoveDirection::Up => (0x21, 0x49),      // VK_PRIOR (PageUp)
            MoveDirection::Down => (0x22, 0x51),    // VK_NEXT  (PageDown)
        };
        self.signal_main_key(vk, scan, true)
    }

    /// Forward `Enter` (`VK_RETURN`) to `TMainForm`'s `HWND` to trigger `EnterAction`
    /// (open shops, portals, NPC dialogs, etc.) without stealing focus.
    pub fn signal_enter(&self) -> bool {
        self.signal_main_key(0x0D, 0x1C, false)
    }

    /// Forward `G` (`0x47`) to `TMainForm`'s `HWND` to trigger `GetAllAction` (`"gta"`)
    /// while the user is physically pressing `G` in `ds-tracker-rs`, without stealing focus.
    pub fn signal_collect(&self) -> bool {
        self.signal_main_key(0x47, 0x22, false)
    }

    /// Pick up the `ground_index`-th item in `GroundPanel` (`[TMainForm + 0x6E4]`) without
    /// requiring game focus, cursor movement, or physical key hold.
    ///
    /// Posts `WM_LBUTTONDBLCLK` to `GroundPanel.FHandle` (`+0x180`) at the item's hit-test
    /// center (`+0x1C..+0x28`), which invokes `GroundPanelDblClick` -> `GetAction.Execute()`.
    pub fn signal_collect_ground_item(&self, ground_index: usize) -> bool {
        let Some(&main_form) = self.globals.get("TMainForm") else {
            return false;
        };
        let ground_panel = self.read_u32(main_form + 0x6E4);
        if ground_panel == 0 {
            return false;
        }
        let ground_hwnd = self.read_u32(ground_panel + 0x180) as usize as HWND;
        let tlist = self.read_u32(ground_panel + 0x228);
        if ground_hwnd.is_null() || tlist == 0 {
            return false;
        }
        let flist = self.read_u32(tlist + 4);
        let fcount = self.read_u32(tlist + 8) as usize;
        if ground_index >= fcount || fcount > 50 || flist == 0 {
            return false;
        }
        let item_ptr = self.read_u32(flist + (ground_index as u32) * 4);
        if item_ptr == 0 {
            return false;
        }
        let (cx, cy) = self.read_target_hit_center(item_ptr);
        let lparam = ((cy as u32 & 0xFFFF) << 16 | (cx as u32 & 0xFFFF)) as isize;
        unsafe {
            PostMessageW(ground_hwnd, WM_LBUTTONDBLCLK, 0, lparam) != 0
        }
    }

    /// Read the hit-test center of a `TdsPlayerItem` using `[item + 0x1C..+0x2C]` (`TRect` checked
    /// by `TdsContainerPanel.ItemAtPos`), falling back to `(x + w/2, y + h/2)` at `+0x0C..+0x18`.
    fn read_target_hit_center(&self, item_ptr: u32) -> (i32, i32) {
        let left = self.read_i32(item_ptr + 0x1C);
        let top = self.read_i32(item_ptr + 0x20);
        let right = self.read_i32(item_ptr + 0x24);
        let bottom = self.read_i32(item_ptr + 0x28);
        if right > left && bottom > top {
            ((left + right) / 2, (top + bottom) / 2)
        } else {
            let x = self.read_i32(item_ptr + 0x0C);
            let y = self.read_i32(item_ptr + 0x10);
            let w = self.read_i32(item_ptr + 0x14).max(20);
            let h = self.read_i32(item_ptr + 0x18).max(20);
            (x + w / 2, y + h / 2)
        }
    }

    fn read_mem(&self, addr: u32, size: usize) -> Vec<u8> {
        if addr == 0 || size == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; size];
        let mut read_bytes: usize = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                addr as usize as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                size,
                &mut read_bytes,
            )
        };
        if ok != 0 {
            buf.truncate(read_bytes);
            buf
        } else {
            Vec::new()
        }
    }

    fn read_into(&self, addr: u32, buf: &mut [u8]) -> bool {
        if addr == 0 || buf.is_empty() {
            return false;
        }
        let mut read_bytes: usize = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                addr as usize as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                &mut read_bytes,
            )
        };
        ok != 0 && read_bytes == buf.len()
    }

    fn read_array<const N: usize>(&self, addr: u32) -> Option<[u8; N]> {
        let mut b = [0u8; N];
        self.read_into(addr, &mut b).then_some(b)
    }

    fn read_u16(&self, addr: u32) -> u16 {
        self.read_array::<2>(addr).map_or(0, u16::from_le_bytes)
    }

    fn read_u8(&self, addr: u32) -> u8 {
        self.read_array::<1>(addr).map_or(0, |b| b[0])
    }

    fn read_u32(&self, addr: u32) -> u32 {
        self.read_array::<4>(addr).map_or(0, u32::from_le_bytes)
    }

    fn read_i32(&self, addr: u32) -> i32 {
        self.read_u32(addr) as i32
    }

    fn read_u64(&self, addr: u32) -> u64 {
        self.read_array::<8>(addr).map_or(0, u64::from_le_bytes)
    }

    fn read_f64(&self, addr: u32) -> f64 {
        self.read_array::<8>(addr).map_or(0.0, f64::from_le_bytes)
    }

    /// Base address of the `TMainForm` player-data block (name, stats, gold,
    /// `TdsMainPlayerItem`), i.e. `main_form + delta` so that `base + MF_NAME` is the name.
    ///
    /// Game updates that add `TMainForm` fields shift this whole block (4.1.0.3 moved it
    /// +0x14). Instead of hardcoding, the cached delta is re-checked every call and, when
    /// the name slot no longer validates, the object is re-scanned for the block signature:
    /// a printable name shortstring, a sane level at `MF_LEVEL`, and a `TdsMainPlayerItem`
    /// pointer at `MF_PLAYER_ITEM` (same relative layout). Returns `None` when no character
    /// is logged in (the delta is then found on a later poll).
    fn player_data_base(&self, main_form: u32) -> Option<u32> {
        if let Some(d) = self.mf_delta.get() {
            let base = main_form.wrapping_add_signed(d);
            if self.player_block_valid(base, false) {
                return Some(base);
            }
        }
        let vmt = self.read_u32(main_form);
        let inst_size = self.read_u32(vmt.wrapping_sub(0x28)) as usize;
        if !(0x800..=0x4000).contains(&inst_size) {
            return None;
        }
        let blob = self.read_mem(main_form, inst_size);
        if blob.len() < inst_size {
            return None;
        }
        // Strong match (name + level + player item) first, then name + level only.
        for strict in [true, false] {
            for name_off in 0x400..inst_size.saturating_sub(MF_PLAYER_ITEM as usize - MF_NAME as usize + 4) {
                if !shortstr_plausible(&blob[name_off..]) {
                    continue;
                }
                let lvl_off = name_off + (MF_LEVEL - MF_NAME) as usize;
                let Some(lvl) = blob.get(lvl_off..lvl_off + 4) else {
                    continue;
                };
                if !(1..=5000).contains(&i32::from_le_bytes([lvl[0], lvl[1], lvl[2], lvl[3]])) {
                    continue;
                }
                let d = name_off as i32 - MF_NAME as i32;
                let base = main_form.wrapping_add_signed(d);
                if self.player_block_valid(base, strict) {
                    self.mf_delta.set(Some(d));
                    return Some(base);
                }
            }
        }
        None
    }

    fn player_block_valid(&self, base: u32, require_item: bool) -> bool {
        let name = self.read_mem(base + MF_NAME, 32);
        if !shortstr_plausible(&name) {
            return false;
        }
        let level = self.read_i32(base + MF_LEVEL);
        if !(1..=5000).contains(&level) {
            return false;
        }
        !require_item
            || self.get_delphi_class(self.read_u32(base + MF_PLAYER_ITEM)).as_deref()
                == Some("TdsMainPlayerItem")
    }

    /// Read live active affects/buffs/potions/shields/triggers from
    /// `TMainForm + 0x1788 (TdsMainPlayerItem) -> +0xF4 (TdsPlayerAffectList)`.
    /// `pd` is the calibrated player-data base from `player_data_base`.
    fn read_affects(&self, pd: u32) -> Vec<ActiveAffect> {
        let mut out = Vec::new();
        let mpi = self.read_u32(pd + MF_PLAYER_ITEM);
        if mpi < 0x10000 {
            return out;
        }
        let pal = self.read_u32(mpi + 0xF4);
        if pal < 0x10000 {
            return out;
        }
        let flist = self.read_u32(pal + 4);
        let fcount = self.read_u32(pal + 8) as usize;
        if flist < 0x10000 || fcount == 0 || fcount > 128 {
            return out;
        }
        let raw = self.read_mem(flist, fcount * 4);
        for chunk in raw.chunks_exact(4) {
            let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if p < 0x10000 {
                continue;
            }
            let def_ptr = self.read_u32(p + 0x0C);
            if def_ptr < 0x10000 {
                continue;
            }
            let def = self.read_mem(def_ptr, 25);
            if def.len() < 25 {
                continue;
            }
            let name_ptr = u32::from_le_bytes([def[4], def[5], def[6], def[7]]);
            let is_toggle = def[9] != 0;

            let name = self
                .read_wstr(name_ptr)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let value = self
                .read_wstr(self.read_u32(p + 0x10))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let remaining_secs = self.read_i32(p + 0x18);

            out.push(ActiveAffect {
                name,
                value,
                remaining_secs,
                is_toggle,
            });
        }
        out
    }

    /// Read live current/max HP, MP, and EXP from `TMainForm` progress bars.
    fn read_vitals(&self, main_form: u32, fallback_hp: i32, fallback_mp: i32) -> VitalsInfo {
        let read_bar = |off: u32| -> (f64, f64) {
            let bar = self.read_u32(main_form + off);
            if bar < 0x10000 {
                return (0.0, 0.0);
            }
            let max_v = self.read_f64(bar + 0x210);
            let cur_v = self.read_f64(bar + 0x218);
            let valid = |v: f64| v.is_finite() && (0.0..1e12).contains(&v);
            (
                if valid(cur_v) { cur_v } else { 0.0 },
                if valid(max_v) { max_v } else { 0.0 },
            )
        };
        let (hp_cur_f, hp_max_f) = read_bar(0x0BB4);
        let (mp_cur_f, mp_max_f) = read_bar(0x0BB0);
        let (exp_cur_f, mut exp_max_f) = read_bar(0x0BAC);
        // EXP bar's `+0x210` max is clamped to the bar's visual range (e.g. 69997/69997
        // while the caption shows 69997/806850). The real level-up target lives at `+0x248`.
        let exp_bar = self.read_u32(main_form + 0x0BAC);
        if exp_bar >= 0x10000 {
            let real_max = self.read_f64(exp_bar + 0x248);
            if real_max.is_finite() && real_max >= 1.0 && real_max < 1e12 && real_max >= exp_cur_f {
                exp_max_f = real_max;
            }
        }

        let max_hp = if hp_max_f >= 1.0 {
            hp_max_f.round() as i32
        } else {
            fallback_hp.max(0)
        };
        let cur_hp = if hp_max_f >= 1.0 {
            (hp_cur_f.round() as i32).clamp(0, max_hp.max(1))
        } else {
            max_hp
        };
        let max_mp = if mp_max_f >= 1.0 {
            mp_max_f.round() as i32
        } else {
            fallback_mp.max(0)
        };
        let cur_mp = if mp_max_f >= 1.0 {
            (mp_cur_f.round() as i32).clamp(0, max_mp.max(1))
        } else {
            max_mp
        };

        VitalsInfo {
            cur_hp,
            max_hp,
            cur_mp,
            max_mp,
            exp_cur: exp_cur_f.max(0.0).round() as u64,
            exp_max: exp_max_f.max(0.0).round() as u64,
        }
    }

    fn read_shortstr(&self, addr: u32, max_len: usize) -> String {
        let raw = self.read_mem(addr, max_len);
        if raw.len() < 2 {
            return String::new();
        }
        let slen = (raw[0] as usize).min(raw.len() - 1);
        String::from_utf8_lossy(&raw[1..1 + slen]).into_owned()
    }

    fn read_wstr(&self, ptr: u32) -> Option<String> {
        if !(0x0100_0000..=0x7000_0000).contains(&ptr) {
            return None;
        }
        let blen = self.read_u32(ptr.wrapping_sub(4)) as usize;
        if blen >= 2 && blen <= 1000 && blen % 2 == 0 {
            let raw = self.read_mem(ptr, blen);
            if raw.len() == blen {
                let u16s: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                return Some(String::from_utf16_lossy(&u16s));
            }
        }
        None
    }

    fn get_delphi_class(&self, obj_ptr: u32) -> Option<String> {
        if !(0x0100_0000..=0x7000_0000).contains(&obj_ptr) || (obj_ptr % 4 != 0) {
            return None;
        }
        let vmt = self.read_u32(obj_ptr);
        if !(0x0040_1000..=0x0080_0000).contains(&vmt) || (vmt % 4 != 0) {
            return None;
        }
        let name_ptr = self.read_u32(vmt.wrapping_sub(0x2C));
        if !(0x0040_1000..=0x0080_0000).contains(&name_ptr) {
            return None;
        }
        let raw = self.read_mem(name_ptr, 64);
        if raw.len() < 2 {
            return None;
        }
        let slen = raw[0] as usize;
        if (2..=50).contains(&slen)
            && slen < raw.len()
            && raw[1..1 + slen].iter().all(|&b| (32..127).contains(&b))
        {
            return String::from_utf8(raw[1..1 + slen].to_vec()).ok();
        }
        None
    }

    fn read_cstr(&self, ptr: u32) -> Option<String> {
        if !(0x0100_0000..=0x7000_0000).contains(&ptr) {
            return None;
        }
        let raw = self.read_mem(ptr, 48);
        if raw.is_empty() {
            return None;
        }
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let s = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn read_label_i32(&self, form_ptr: u32, field_off: u32) -> i32 {
        let lbl = self.read_u32(form_ptr + field_off);
        if lbl == 0 {
            return 0;
        }
        let Some(txt) = self.read_cstr(self.read_u32(lbl + 0x64)) else {
            return 0;
        };
        let t = txt.trim();
        if t.is_empty() || t == "-" {
            return 0;
        }
        t.trim_start_matches('+').parse::<i32>().unwrap_or(0)
    }

    fn read_stats_table(&self) -> Vec<FullStatEntry> {
        let Some(&sf) = self.globals.get("TStatsForm") else {
            return Vec::new();
        };
        // Exact TStatsForm label offsets: [BASE, GUILD, EQ, MAGIC, PRESENTS, TOTAL]
        const SPEC: &[(&str, u8, [u32; 6])] = &[
            ("CON", 0, [0x2FC, 0x300, 0x304, 0x308, 0x4B8, 0x30C]),
            ("STR", 0, [0x310, 0x314, 0x318, 0x31C, 0x4BC, 0x320]),
            ("DEX", 0, [0x324, 0x328, 0x32C, 0x330, 0x4C0, 0x334]),
            ("INT", 0, [0x338, 0x33C, 0x340, 0x344, 0x4C4, 0x348]),
            ("MIN.DAM", 1, [0x34C, 0x350, 0x354, 0x358, 0x4C8, 0x35C]),
            ("MAX.DAM", 1, [0x500, 0x504, 0x508, 0x50C, 0x514, 0x510]),
            ("ABS", 1, [0x360, 0x364, 0x368, 0x36C, 0x4CC, 0x370]),
            ("CHTH", 2, [0x374, 0x378, 0x37C, 0x380, 0x4D0, 0x384]),
            ("AC", 2, [0x388, 0x38C, 0x390, 0x394, 0x4D4, 0x398]),
            ("CHTC", 3, [0x39C, 0x3A0, 0x3A4, 0x3A8, 0x4D8, 0x3AC]),
            ("MIN.MAG.DAM", 3, [0x3B0, 0x3B4, 0x3B8, 0x3BC, 0x4DC, 0x3C0]),
            ("MAX.MAG.DAM", 3, [0x51C, 0x520, 0x524, 0x528, 0x530, 0x52C]),
            ("HP", 4, [0x3C4, 0x3C8, 0x3CC, 0x3D0, 0x4E0, 0x3D4]),
            ("MP", 4, [0x3D8, 0x3DC, 0x3E0, 0x3E4, 0x4E4, 0x3E8]),
            ("HP REGEN", 5, [0x3EC, 0x3F0, 0x3F4, 0x3F8, 0x4E8, 0x3FC]),
            ("MP REGEN", 5, [0x400, 0x404, 0x408, 0x40C, 0x4EC, 0x410]),
            ("Fire resist", 6, [0x414, 0x418, 0x41C, 0x420, 0x4F0, 0x424]),
            ("Cold resist", 6, [0x428, 0x42C, 0x430, 0x434, 0x4F4, 0x438]),
            ("Lightning resist", 6, [0x43C, 0x440, 0x444, 0x448, 0x4F8, 0x44C]),
        ];
        let mut out = Vec::with_capacity(SPEC.len());
        let mut any_nonzero = false;
        for &(name, group, offs) in SPEC {
            let base = self.read_label_i32(sf, offs[0]);
            let guild = self.read_label_i32(sf, offs[1]);
            let eq = self.read_label_i32(sf, offs[2]);
            let magic = self.read_label_i32(sf, offs[3]);
            let presents = self.read_label_i32(sf, offs[4]);
            let total = self.read_label_i32(sf, offs[5]);
            if total != 0 || base != 0 {
                any_nonzero = true;
            }
            out.push(FullStatEntry {
                name,
                group,
                row: StatRow {
                    base,
                    guild,
                    eq,
                    magic,
                    presents,
                    total,
                },
            });
        }
        if any_nonzero { out } else { Vec::new() }
    }

    fn discover_globals(&mut self) {
        let targets = [
            "TMainForm",
            "TDSMap",
            "TMapForm",
            "TTntPopupList",
            "TInventoryForm",
            "TCurrencyList",
            "TGuildTreeForm",
            "TSkillsForm",
            "TSpellsForm",
            "TShopForm",
            "TItemList",
            "TStatsForm",
            "TQuestListForm",
        ];
        let mut addr: usize = 0x0040_0000;
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { zeroed() };

        while addr < 0x0200_0000 {
            let res = unsafe {
                VirtualQueryEx(
                    self.handle,
                    addr as *const c_void,
                    &mut mbi,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if res == 0 {
                break;
            }
            if mbi.State == MEM_COMMIT
                && mbi.Type == MEM_IMAGE
                && (mbi.Protect == PAGE_READWRITE || mbi.Protect == PAGE_EXECUTE_READWRITE)
                && mbi.RegionSize <= 0x10_0000
            {
                let base = mbi.BaseAddress as usize as u32;
                let data = self.read_mem(base, mbi.RegionSize);
                for chunk in data.chunks_exact(4) {
                    let ptr = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    if let Some(cls) = self.get_delphi_class(ptr) {
                        if targets.contains(&cls.as_str()) && !self.globals.contains_key(&cls) {
                            self.globals.insert(cls, ptr);
                        }
                    }
                }
            }
            addr = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        }
    }

    fn read_textbox_skills(&self, form_ptr: u32) -> Vec<SkillInfo> {
        let mut out = Vec::new();
        let text_box = self.read_u32(form_ptr + 0x2F8);
        if text_box == 0 {
            return out;
        }
        let text_list = self.read_u32(text_box + 0x228);
        if text_list == 0 {
            return out;
        }
        let flist = self.read_u32(text_list + 4);
        let fcount = self.read_u32(text_list + 8) as usize;
        if fcount == 0 || fcount > 300 {
            return out;
        }
        let raw = self.read_mem(flist, fcount * 4);
        for chunk in raw.chunks_exact(4) {
            let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if let Some(line) = self.read_wstr(self.read_u32(p + 0x04)) {
                let mut parts = line.splitn(2, '\t');
                let name = parts.next().unwrap_or("").trim().to_string();
                let level = parts
                    .next()
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .unwrap_or(0);
                if !name.is_empty() {
                    out.push(SkillInfo { name, level });
                }
            }
        }
        out
    }

    /// Read all active/journal quests from `[TQuestListForm + 0x358]` (`TQuestList`),
    /// where each element is a `TQuest` (`InstanceSize = 0x5C`).
    fn read_quests(&self) -> Vec<QuestInfo> {
        let mut out = Vec::new();
        let Some(&quest_form) = self.globals.get("TQuestListForm") else {
            return out;
        };
        let qlist = self.read_u32(quest_form + 0x358);
        if qlist == 0 {
            return out;
        }
        let flist = self.read_u32(qlist + 4);
        let fcount = self.read_u32(qlist + 8) as usize;
        if flist == 0 || fcount == 0 || fcount > 500 {
            return out;
        }
        let raw_ptrs = self.read_mem(flist, fcount * 4);
        let mut seen_ptrs: Vec<u32> = Vec::with_capacity(fcount);
        for chunk in raw_ptrs.chunks_exact(4) {
            let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if p < 0x10000 {
                continue;
            }
            let Some(buf) = self.read_array::<0x5C>(p) else {
                continue;
            };
            // Unchanged block (string pointers included) and fresh enough: reuse parsed quest.
            {
                let cache = self.quest_cache.borrow();
                if let Some((t, old_buf, q)) = cache.get(&p) {
                    if *old_buf == buf && t.elapsed() < std::time::Duration::from_secs(2) {
                        out.push(q.clone());
                        seen_ptrs.push(p);
                        continue;
                    }
                }
            }
            let quest_id = i32::from_le_bytes([buf[0x04], buf[0x05], buf[0x06], buf[0x07]]);
            if quest_id == 0 {
                continue;
            }
            let quest_type = QuestType::from_raw(i32::from_le_bytes([
                buf[0x10], buf[0x11], buf[0x12], buf[0x13],
            ]));
            let name_ptr = u32::from_le_bytes([buf[0x14], buf[0x15], buf[0x16], buf[0x17]]);
            let desc_ptr = u32::from_le_bytes([buf[0x18], buf[0x19], buf[0x1A], buf[0x1B]]);
            let disp_ptr = u32::from_le_bytes([buf[0x20], buf[0x21], buf[0x22], buf[0x23]]);
            let current_count = i32::from_le_bytes([buf[0x24], buf[0x25], buf[0x26], buf[0x27]]);
            let required_count = i32::from_le_bytes([buf[0x28], buf[0x29], buf[0x2A], buf[0x2B]]);
            let target_ptr = u32::from_le_bytes([buf[0x2C], buf[0x2D], buf[0x2E], buf[0x2F]]);
            let reward_ptr = u32::from_le_bytes([buf[0x34], buf[0x35], buf[0x36], buf[0x37]]);
            let status = QuestStatus::from_raw(i32::from_le_bytes([
                buf[0x44], buf[0x45], buf[0x46], buf[0x47],
            ]));
            let tracked = i32::from_le_bytes([buf[0x4C], buf[0x4D], buf[0x4E], buf[0x4F]]) != 0;
            let target_loc_or_region =
                i32::from_le_bytes([buf[0x58], buf[0x59], buf[0x5A], buf[0x5B]]);

            let name = self.read_wstr(name_ptr).unwrap_or_default().trim().to_string();
            if name.is_empty() {
                continue;
            }
            let description = self.read_wstr(desc_ptr).unwrap_or_default().trim().to_string();
            let display_text = self.read_wstr(disp_ptr).unwrap_or_default().trim().to_string();
            let target_name = self
                .read_wstr(target_ptr)
                .unwrap_or_default()
                .trim()
                .to_string();
            let reward = self
                .read_wstr(reward_ptr)
                .unwrap_or_default()
                .trim()
                .to_string();

            let info = QuestInfo {
                quest_id,
                quest_type,
                name,
                description,
                display_text,
                current_count,
                required_count,
                target_name,
                reward,
                status,
                tracked,
                target_loc_or_region,
            };
            self.quest_cache
                .borrow_mut()
                .insert(p, (std::time::Instant::now(), buf, info.clone()));
            seen_ptrs.push(p);
            out.push(info);
        }
        {
            let keep: std::collections::HashSet<u32> = seen_ptrs.into_iter().collect();
            self.quest_cache.borrow_mut().retain(|k, _| keep.contains(k));
        }
        out
    }

    fn split_item_text(raw: &str) -> (String, String) {
        let mut lines = raw.lines();
        let name = lines.next().unwrap_or("").trim().to_string();
        let desc = lines
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" • ");
        (name, desc)
    }

    fn read_shop_list(&self, list_ptr: u32, side: &str) -> Vec<ShopItem> {
        let mut out = Vec::new();
        if list_ptr == 0 {
            return out;
        }
        let flist = self.read_u32(list_ptr + 4);
        let fcount = self.read_u32(list_ptr + 8) as usize;
        if fcount == 0 || fcount > 5000 {
            return out;
        }
        let raw = self.read_mem(flist, fcount * 4);
        for chunk in raw.chunks_exact(4) {
            let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if p == 0 {
                continue;
            }
            let item_id = self.read_i32(p + 0x04);
            let level = self.read_i32(p + 0x08);
            let qty = self.read_i32(p + 0x0C);
            let price = self.read_u64(p + 0x18);
            let buy_price = self.read_u64(p + 0x20);
            let base_item = self.read_u32(p + 0x34);
            let raw_text = if base_item != 0 {
                self.read_wstr(self.read_u32(base_item + 0x08))
            } else {
                None
            };
            let (name, description) = match raw_text {
                Some(t) => Self::split_item_text(&t),
                None => (format!("Item #{item_id}"), String::new()),
            };
            if !name.is_empty() && (price > 0 || buy_price > 0) {
                out.push(ShopItem {
                    item_id,
                    name,
                    description,
                    level,
                    price,
                    buy_price,
                    qty,
                    side: side.to_string(),
                });
            }
        }
        out
    }

    pub fn read_shop(&self) -> Option<ShopSnapshot> {
        let shop_form = *self.globals.get("TShopForm")?;
        let shop_id = self
            .read_wstr(self.read_u32(shop_form + 0x39C))
            .unwrap_or_default()
            .trim()
            .to_string();
        let shop_name = self
            .read_wstr(self.read_u32(shop_form + 0x3B4))
            .unwrap_or_default()
            .trim()
            .to_string();

        let mut items = self.read_shop_list(self.read_u32(shop_form + 0x390), "Sell");
        let alt = self.read_shop_list(self.read_u32(shop_form + 0x394), "Buy");
        items.extend(alt);

        if items.is_empty() && shop_name.is_empty() {
            return None;
        }
        let final_name = if shop_name.is_empty() {
            format!("Shop #{shop_id}")
        } else {
            shop_name.clone()
        };
        let final_id = if shop_id.is_empty() {
            shop_name
        } else {
            shop_id
        };
        Some(ShopSnapshot {
            shop_id: final_id,
            shop_name: final_name,
            items,
        })
    }

    /// Read all inventory slots in exact in-game grid order `(grid_y, grid_x)`,
    /// returning `None` if the raw inventory slots have not changed since the last call.
    /// Coalesces all 6 slot fields (`+0x0C..+0x4C`) into a single 64-byte `ReadProcessMemory` per slot.
    pub fn read_inventory_if_changed(&self) -> Option<Vec<InventoryItem>> {
        self.read_inventory_inner(true)
    }

    /// Read all inventory slots in exact in-game grid order `(grid_y, grid_x)`,
    /// with full item stats, enchants, durability, stack count, and embedded sprite bytes.
    #[allow(dead_code)]
    pub fn read_inventory(&self) -> Vec<InventoryItem> {
        self.read_inventory_inner(false).unwrap_or_default()
    }

    fn read_inventory_inner(&self, skip_if_unchanged: bool) -> Option<Vec<InventoryItem>> {
        let Some(&inv_form) = self.globals.get("TInventoryForm") else {
            return if skip_if_unchanged { None } else { Some(Vec::new()) };
        };
        let inv_panel = self.read_u32(inv_form + 0x2F8);
        if inv_panel == 0 {
            return if skip_if_unchanged { None } else { Some(Vec::new()) };
        }
        let plist = self.read_u32(inv_panel + 0x228);
        if plist == 0 {
            return if skip_if_unchanged { None } else { Some(Vec::new()) };
        }
        let flist = self.read_u32(plist + 4);
        let fcount = self.read_u32(plist + 8) as usize;
        if fcount == 0 || fcount > 1000 {
            if skip_if_unchanged {
                let mut prev = self.last_inv_sig.borrow_mut();
                if *prev == 0 {
                    return None;
                }
                *prev = 0;
            }
            return Some(Vec::new());
        }

        let raw = self.read_mem(flist, fcount * 4);
        let mut raw_slots: Vec<(u32, i32, i32, i32, i32, i32, usize)> = Vec::with_capacity(fcount);
        let mut missing: HashSet<(i32, i32)> = HashSet::new();
        let mut sig: u64 = 0xcbf29ce484222325;
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100000001b3);
        };

        {
            let cache = self.gear_cache.borrow();
            let mut img_cache = self.gear_image_cache.borrow_mut();
            for chunk in raw.chunks_exact(4) {
                let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                if p == 0 {
                    continue;
                }
                // Single contiguous 64-byte ReadProcessMemory covering +0x0C..+0x4C (6x fewer syscalls)
                let buf = self.read_mem(p + 0x0C, 0x40);
                if buf.len() < 0x40 {
                    continue;
                }
                let x = i32::from_le_bytes([buf[0x00], buf[0x01], buf[0x02], buf[0x03]]);
                let y = i32::from_le_bytes([buf[0x04], buf[0x05], buf[0x06], buf[0x07]]);
                let info_ptr = u32::from_le_bytes([buf[0x20], buf[0x21], buf[0x22], buf[0x23]]);
                let mut item_id = i32::from_le_bytes([buf[0x28], buf[0x29], buf[0x2A], buf[0x2B]]);
                let durability = i32::from_le_bytes([buf[0x38], buf[0x39], buf[0x3A], buf[0x3B]]);
                let qty = i32::from_le_bytes([buf[0x3C], buf[0x3D], buf[0x3E], buf[0x3F]]).max(1)
                    as usize;
                let mut unique_id = 0i32;
                if let Some(info) = self.read_wstr(info_ptr) {
                    let mut parts = info.split_whitespace();
                    let _cmd = parts.next();
                    if let Some(s_iid) = parts.next() {
                        if let Ok(v) = s_iid.parse::<i32>() {
                            item_id = v;
                        }
                    }
                    if let Some(s_uid) = parts.next() {
                        if let Ok(v) = s_uid.parse::<i32>() {
                            unique_id = v;
                        }
                    }
                }
                if item_id <= 0 {
                    continue;
                }
                if !cache.contains_key(&(item_id, unique_id)) {
                    missing.insert((item_id, unique_id));
                }
                self.refresh_slot_image(&mut img_cache, item_id, p);
                mix(&mut sig, ((x as u32 as u64) << 32) | (y as u32 as u64));
                mix(
                    &mut sig,
                    ((item_id as u32 as u64) << 32) | (unique_id as u32 as u64),
                );
                mix(&mut sig, ((durability as u32 as u64) << 32) | (qty as u64));
                raw_slots.push((p, x, y, item_id, unique_id, durability, qty));
            }
        }

        // Keys we already tried (and failed) to resolve recently must not defeat the unchanged check.
        let unresolved_new = {
            let tried = self.missing_attempts.borrow();
            missing.iter().any(|k| !tried.contains_key(k))
        };
        if skip_if_unchanged && !unresolved_new {
            let mut prev = self.last_inv_sig.borrow_mut();
            if *prev == sig && sig != 0 {
                return None;
            }
            *prev = sig;
        } else {
            *self.last_inv_sig.borrow_mut() = sig;
        }

        if !missing.is_empty() {
            self.populate_missing_gear_meta(&missing);
        }

        let cache = self.gear_cache.borrow();
        let mut inv: Vec<InventoryItem> = raw_slots
            .into_iter()
            .map(|(slot_ptr, grid_x, grid_y, item_id, unique_id, durability, qty)| {
                if let Some(meta) = cache.get(&(item_id, unique_id)) {
                    InventoryItem {
                        slot_ptr,
                        grid_x,
                        grid_y,
                        item_id,
                        unique_id,
                        item_type: meta.item_type,
                        qty,
                        base_name: meta.base_name.clone(),
                        enchants: meta.enchants.clone(),
                        is_artifact: meta.is_artifact,
                        item_level: meta.item_level,
                        durability,
                        max_durability: meta.max_durability,
                        weight: meta.weight,
                        stats: meta.stats.clone(),
                    }
                } else {
                    InventoryItem {
                        slot_ptr,
                        grid_x,
                        grid_y,
                        item_id,
                        unique_id,
                        item_type: 0,
                        qty,
                        base_name: format!("Item #{item_id}"),
                        enchants: String::new(),
                        is_artifact: false,
                        item_level: 0,
                        durability,
                        max_durability: 0,
                        weight: 0,
                        stats: GearStats::default(),
                    }
                }
            })
            .collect();
        inv.sort_by_key(|it| (it.grid_y, it.grid_x));
        Some(inv)
    }

    /// Read newly appended `TdsChatRun` entries from `TMainForm + 0x0888 (TdsChatView)`
    /// -> `+0x218 (TList)` -> `run + 0x14 (WideString)` and return parsed corpse-loot drops.
    ///
    /// On the first call after attach, seeds `last_chat_run_ptr` to the current tail and
    /// returns an empty list so old chat history is never replayed.
    /// Each run is one whole message without the timestamp (e.g. "You hit Hydra for 24736 HP.").
    pub fn poll_new_chat_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let Some(&main_form) = self.globals.get("TMainForm") else {
            return out;
        };
        let chat_view = self.read_u32(main_form + 0x0888);
        if chat_view < 0x10000 {
            return out;
        }
        let runs_list = self.read_u32(chat_view + 0x218);
        if runs_list < 0x10000 {
            return out;
        }
        let flist = self.read_u32(runs_list + 4);
        let fcount = self.read_u32(runs_list + 8) as usize;
        if flist < 0x10000 || fcount == 0 || fcount > 4096 {
            if !self.chat_seeded.get() {
                self.chat_seeded.set(true);
            }
            return out;
        }

        // Cheap unchanged check: only the tail pointer matters once seeded.
        if self.chat_seeded.get() {
            let tail = self.read_u32(flist + ((fcount - 1) * 4) as u32);
            if tail != 0 && tail == self.last_chat_run_ptr.get() {
                return out;
            }
        }

        let raw = self.read_mem(flist, fcount * 4);
        let actual_count = raw.len() / 4;
        if actual_count == 0 {
            return out;
        }
        let ptr_at = |i: usize| -> u32 {
            let o = i * 4;
            u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]])
        };
        let tail_ptr = ptr_at(actual_count - 1);

        if !self.chat_seeded.get() {
            self.chat_seeded.set(true);
            self.last_chat_run_ptr.set(tail_ptr);
            return out;
        }

        let prev_ptr = self.last_chat_run_ptr.get();
        if tail_ptr == prev_ptr {
            return out;
        }

        let start_idx = if prev_ptr == 0 {
            0
        } else {
            // Scan backwards since prev_ptr is almost always near the tail
            let mut found = None;
            for i in (0..actual_count).rev() {
                if ptr_at(i) == prev_ptr {
                    found = Some(i + 1);
                    break;
                }
            }
            // If chat rolled over completely (>500 runs between polls), only inspect the
            // most recent tail window rather than replaying the whole buffer.
            found.unwrap_or_else(|| actual_count.saturating_sub(20))
        };

        self.last_chat_run_ptr.set(tail_ptr);

        for i in start_idx..actual_count {
            let run_ptr = ptr_at(i);
            if run_ptr < 0x10000 {
                continue;
            }
            let text_ptr = self.read_u32(run_ptr + 0x14);
            if text_ptr < 0x10000 {
                continue;
            }
            if let Some(line) = self.read_wstr(text_ptr) {
                out.push(line);
            }
        }
        out
    }

    /// Dev probe: dump the last `n` `TdsChatRun` entries of `TdsChatView` with their raw header
    /// dwords (`+0x00..+0x20`), to learn the combat line format. Read-only.
    pub fn chat_tail_debug(&self, n: usize) -> Vec<String> {
        let mut out = Vec::new();
        let Some(&main_form) = self.globals.get("TMainForm") else {
            out.push("TMainForm not found".into());
            return out;
        };
        let chat_view = self.read_u32(main_form + 0x0888);
        let runs_list = self.read_u32(chat_view + 0x218);
        let flist = self.read_u32(runs_list + 4);
        let fcount = self.read_u32(runs_list + 8) as usize;
        if chat_view < 0x10000 || runs_list < 0x10000 || flist < 0x10000 || fcount > 4096 {
            out.push(format!("chat view unavailable (view {chat_view:#x}, list {runs_list:#x}, count {fcount})"));
            return out;
        }
        let raw = self.read_mem(flist, fcount * 4);
        let count = raw.len() / 4;
        for i in count.saturating_sub(n)..count {
            let o = i * 4;
            let p = u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
            let hdr: Vec<String> = (0..9u32).map(|k| format!("{:08x}", self.read_u32(p + k * 4))).collect();
            let text = self.read_wstr(self.read_u32(p + 0x14)).unwrap_or_default();
            out.push(format!("[{i}] {p:#010x} {} | {text}", hdr.join(" ")));
        }
        out
    }

    /// Parse built-in "Dropped by: Mob (Region), ..." lines from TItemList.
    pub fn read_known_drops(&self) -> Vec<KnownDrop> {
        let mut out = Vec::new();
        let Some(&item_list) = self.globals.get("TItemList") else {
            return out;
        };
        let il_flist = self.read_u32(item_list + 4);
        let il_count = self.read_u32(item_list + 8) as usize;
        if il_count == 0 || il_count >= 20000 {
            return out;
        }
        let il_raw = self.read_mem(il_flist, il_count * 4);
        for chunk in il_raw.chunks_exact(4) {
            let ip = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if ip == 0 {
                continue;
            }
            let iid = self.read_i32(ip);
            let Some(raw_text) = self.read_wstr(self.read_u32(ip + 0x08)) else {
                continue;
            };
            let (item_name, desc) = Self::split_item_text(&raw_text);
            if item_name.is_empty() || !desc.contains("Dropped by:") {
                continue;
            }

            let craft_use = desc
                .split("Used to craft:")
                .nth(1)
                .map(|s| s.split("Dropped by:").next().unwrap_or(s).trim().trim_end_matches(['•', '.', ' ']).to_string())
                .unwrap_or_default();

            if let Some(after) = desc.split("Dropped by:").nth(1) {
                let cleaned = after.trim().trim_end_matches('.');
                // Split entries like "Guard Dog (North, South and East Outposts), Fierce Dog (New Arkijah Town)"
                // Split on "), " so commas inside parentheses stay intact
                for part in cleaned.split("),") {
                    let part = part.trim().trim_end_matches(')').trim();
                    if part.is_empty() {
                        continue;
                    }
                    let (mob_name, region_hint) = if let Some(lp) = part.find('(') {
                        (
                            part[..lp].trim().to_string(),
                            part[lp + 1..].trim().to_string(),
                        )
                    } else {
                        (part.to_string(), String::new())
                    };
                    if !mob_name.is_empty() {
                        out.push(KnownDrop {
                            item_id: iid,
                            item_name: item_name.clone(),
                            craft_use: craft_use.clone(),
                            mob_name,
                            region_hint,
                        });
                    }
                }
            }
        }
        out
    }

    /// Read all map locations and their built-in marker IDs (`TDSLoc + 0x78`) from `TDSMap + 0x0C`.
    pub fn read_map_tiles(&self) -> Vec<LocationInfo> {
        let mut out = Vec::new();
        let Some(&ds_map) = self.globals.get("TDSMap") else {
            return out;
        };
        let loc_list = self.read_u32(ds_map + 0x0C);
        if loc_list == 0 {
            return out;
        }
        let flist = self.read_u32(loc_list + 4);
        let fcount = self.read_u32(loc_list + 8) as usize;
        if flist == 0 || fcount == 0 || fcount > 40_000 {
            return out;
        }
        let raw_ptrs = self.read_mem(flist, fcount * 4);
        let mut region_cache: HashMap<u32, (i32, String, String, String)> = HashMap::new();

        for chunk in raw_ptrs.chunks_exact(4) {
            let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if p < 0x10000 {
                continue;
            }
            let buf = self.read_mem(p, 0x7C);
            if buf.len() < 0x7C {
                continue;
            }
            let location_id = i32::from_le_bytes([buf[0x04], buf[0x05], buf[0x06], buf[0x07]]);
            if location_id <= 0 {
                continue;
            }
            let name_ptr = u32::from_le_bytes([buf[0x10], buf[0x11], buf[0x12], buf[0x13]]);
            let ds_reg = u32::from_le_bytes([buf[0x1C], buf[0x1D], buf[0x1E], buf[0x1F]]);
            let x = i32::from_le_bytes([buf[0x24], buf[0x25], buf[0x26], buf[0x27]]);
            let y = i32::from_le_bytes([buf[0x28], buf[0x29], buf[0x2A], buf[0x2B]]);
            let z = i32::from_le_bytes([buf[0x2C], buf[0x2D], buf[0x2E], buf[0x2F]]);
            let exit_up = i32::from_le_bytes([buf[0x30], buf[0x31], buf[0x32], buf[0x33]]);
            let exit_down = i32::from_le_bytes([buf[0x34], buf[0x35], buf[0x36], buf[0x37]]);
            let exit_n = i32::from_le_bytes([buf[0x38], buf[0x39], buf[0x3A], buf[0x3B]]);
            let exit_s = i32::from_le_bytes([buf[0x3C], buf[0x3D], buf[0x3E], buf[0x3F]]);
            let exit_w = i32::from_le_bytes([buf[0x40], buf[0x41], buf[0x42], buf[0x43]]);
            let exit_e = i32::from_le_bytes([buf[0x44], buf[0x45], buf[0x46], buf[0x47]]);
            let marker = i32::from_le_bytes([buf[0x78], buf[0x79], buf[0x7A], buf[0x7B]]);

            let location_name = self.read_wstr(name_ptr).unwrap_or_default();
            let (region_id, region, kingdom, world) = if ds_reg > 0x10000 {
                region_cache
                    .entry(ds_reg)
                    .or_insert_with(|| {
                        let rid = self.read_i32(ds_reg + 0x04);
                        let reg = self
                            .read_wstr(self.read_u32(ds_reg + 0x10))
                            .unwrap_or_default();
                        let kng = self
                            .read_wstr(self.read_u32(ds_reg + 0x18))
                            .unwrap_or_default();
                        let wld = self
                            .read_wstr(self.read_u32(ds_reg + 0x20))
                            .unwrap_or_default();
                        (rid, reg, kng, wld)
                    })
                    .clone()
            } else {
                (0, String::new(), String::new(), String::new())
            };

            if region.is_empty() && location_name.is_empty() {
                continue;
            }
            out.push(LocationInfo {
                location_id,
                location_name,
                x,
                y,
                z,
                region_id,
                region,
                kingdom,
                world,
                marker,
                exit_up,
                exit_down,
                exit_n,
                exit_s,
                exit_w,
                exit_e,
            });
        }
        out
    }

    fn parse_item_entry(&self, ip: u32) -> CachedGearMeta {
        let raw_text = self
            .read_wstr(self.read_u32(ip + 0x08))
            .unwrap_or_default();
        let (clean_first, _) = Self::split_item_text(&raw_text);
        let (base_name, enchants, is_artifact) = split_gear_name(&clean_first);
        let item_type = self.read_mem(ip + 0x10, 1).first().copied().unwrap_or(0);
        let item_level = self.read_u16(ip + 0x11) as i32;
        let max_durability = self.read_u16(ip + 0x22) as i32;
        let weight = self.read_i32(ip + 0x26).clamp(0, 9999);

        let clamp_stat = |v: i32| if v.abs() < 100_000 { v } else { 0 };
        let base_min_dam = clamp_stat(self.read_i32(ip + 0x2A));
        let base_max_dam = clamp_stat(self.read_i32(ip + 0x2E));
        let base_abs = clamp_stat(self.read_i32(ip + 0x32));
        let base_ac = clamp_stat(self.read_i32(ip + 0x36));
        let base_chth = clamp_stat(self.read_i32(ip + 0x3A));

        let con = clamp_stat(self.read_i32(ip + 0x3E));
        let str_stat = clamp_stat(self.read_i32(ip + 0x42));
        let dex = clamp_stat(self.read_i32(ip + 0x46));
        let int_stat = clamp_stat(self.read_i32(ip + 0x4A));
        let bonus_dam = clamp_stat(self.read_i32(ip + 0x4E));
        let bonus_abs = clamp_stat(self.read_i32(ip + 0x52));
        let bonus_chth = clamp_stat(self.read_i32(ip + 0x56));
        let bonus_ac = clamp_stat(self.read_i32(ip + 0x5A));
        let chtc = clamp_stat(self.read_i32(ip + 0x5E));
        let mag_dam = clamp_stat(self.read_i32(ip + 0x62));
        let hp = clamp_stat(self.read_i32(ip + 0x66));
        let mp = clamp_stat(self.read_i32(ip + 0x6A));
        let hp_regen = clamp_stat(self.read_i32(ip + 0x6E));
        let mp_regen = clamp_stat(self.read_i32(ip + 0x72));
        let fire_res = clamp_stat(self.read_i32(ip + 0x76));
        let cold_res = clamp_stat(self.read_i32(ip + 0x7A));
        let light_res = clamp_stat(self.read_i32(ip + 0x7E));
        let vampire = clamp_stat(self.read_i32(ip + 0x92));
        let reflection = clamp_stat(self.read_i32(ip + 0x96));
        let soaking = clamp_stat(self.read_i32(ip + 0x9A));
        let mana_steal = clamp_stat(self.read_i32(ip + 0x9E));
        let suppression = clamp_stat(self.read_i32(ip + 0xA2));
        let carry_weight = clamp_stat(self.read_i32(ip + 0xA6));

        CachedGearMeta {
            item_type,
            base_name,
            enchants,
            is_artifact,
            item_level,
            max_durability,
            weight,
            stats: GearStats {
                con,
                str_stat,
                dex,
                int_stat,
                base_min_dam,
                base_max_dam,
                bonus_dam,
                abs: base_abs + bonus_abs,
                chth: base_chth + bonus_chth,
                ac: base_ac + bonus_ac,
                chtc,
                mag_dam,
                hp,
                mp,
                hp_regen,
                mp_regen,
                fire_res,
                cold_res,
                light_res,
                vampire,
                reflection,
                soaking,
                mana_steal,
                suppression,
                carry_weight,
            },
        }
    }

    fn populate_missing_gear_meta(&self, missing_all: &HashSet<(i32, i32)>) {
        // Negative cache: do not re-scan the whole TItemList for keys we recently failed to resolve.
        let now = std::time::Instant::now();
        let ttl = std::time::Duration::from_secs(60);
        let missing: HashSet<(i32, i32)> = {
            let mut tried = self.missing_attempts.borrow_mut();
            tried.retain(|_, t| now.duration_since(*t) < ttl);
            let fresh: HashSet<(i32, i32)> = missing_all
                .iter()
                .copied()
                .filter(|k| !tried.contains_key(k))
                .collect();
            for k in &fresh {
                tried.insert(*k, now);
            }
            fresh
        };
        let missing = &missing;
        if missing.is_empty() {
            return;
        }
        let Some(&item_list) = self.globals.get("TItemList") else {
            return;
        };
        let il_flist = self.read_u32(item_list + 4);
        let il_count = self.read_u32(item_list + 8) as usize;
        if il_count == 0 || il_count >= 25000 {
            return;
        }
        let needed_iids: HashSet<i32> = missing.iter().map(|&(iid, _)| iid).collect();
        let il_raw = self.read_mem(il_flist, il_count * 4);
        let mut cache = self.gear_cache.borrow_mut();
        let mut fallback_by_iid: HashMap<i32, CachedGearMeta> = HashMap::new();
        let mut found_exact = 0usize;

        for chunk in il_raw.chunks_exact(4) {
            let ip = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if ip == 0 {
                continue;
            }
            let Some(hdr) = self.read_array::<8>(ip) else {
                continue;
            };
            let iid = i32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
            if !needed_iids.contains(&iid) {
                continue;
            }
            let uid = i32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            if missing.contains(&(iid, uid)) {
                let meta = self.parse_item_entry(ip);
                cache.insert((iid, uid), meta);
                found_exact += 1;
                if found_exact >= missing.len() {
                    break;
                }
            } else if !fallback_by_iid.contains_key(&iid) {
                fallback_by_iid.insert(iid, self.parse_item_entry(ip));
            }
        }

        // Fill any unmatched (iid, uid) with a same-iid fallback so we don't re-scan every tick
        for &(iid, uid) in missing {
            if !cache.contains_key(&(iid, uid)) {
                if let Some(fb) = fallback_by_iid.get(&iid) {
                    cache.insert((iid, uid), fb.clone());
                }
            }
        }
    }

    /// Cheaply read `(mem_ptr, byte_len)` of a `TdsInventoryItem`'s embedded `TJPEGImage`.
    /// Chain: `slot + 0x08 -> TJPEGImage + 0x28 -> TJPEGData + 0x08 -> TMemoryStream (+0x04 mem, +0x08 size)`.
    fn read_slot_image_meta(&self, slot_ptr: u32) -> Option<(u32, usize)> {
        let jpg = self.read_u32(slot_ptr + 0x08);
        if jpg < 0x10000 {
            return None;
        }
        let data = self.read_u32(jpg + 0x28);
        if data < 0x10000 {
            return None;
        }
        let stream = self.read_u32(data + 0x08);
        if stream < 0x10000 {
            return None;
        }
        let mem = self.read_u32(stream + 0x04);
        let sz = self.read_u32(stream + 0x08) as usize;
        if mem < 0x10000 || !(16..=262_144).contains(&sz) {
            return None;
        }
        Some((mem, sz))
    }

    fn read_valid_image_bytes(&self, mem: u32, sz: usize) -> Option<Vec<u8>> {
        let bytes = self.read_mem(mem, sz);
        let valid = bytes.starts_with(&[0xFF, 0xD8, 0xFF])
            || bytes.starts_with(b"GIF8")
            || bytes.starts_with(&[0x89, b'P', b'N', b'G']);
        if valid { Some(bytes) } else { None }
    }

    /// Capture or refresh an embedded slot image in `cache`.
    /// Detects when DarkSwords.exe swaps a temporary placeholder (e.g. grey sack)
    /// for the real sprite by watching `(mem_ptr, size)` and bumping `version`.
    fn refresh_slot_image<K: Eq + std::hash::Hash>(
        &self,
        cache: &mut HashMap<K, CachedSlotImage>,
        key: K,
        slot_ptr: u32,
    ) {
        let Some((mem, sz)) = self.read_slot_image_meta(slot_ptr) else {
            return;
        };
        if let Some(entry) = cache.get_mut(&key) {
            if entry.size == sz && entry.known_ptrs.contains(&mem) {
                return;
            }
            let Some(bytes) = self.read_valid_image_bytes(mem, sz) else {
                return;
            };
            if bytes == entry.bytes {
                if entry.known_ptrs.len() < 256 {
                    entry.known_ptrs.push(mem);
                }
                return;
            }
            entry.size = sz;
            entry.version += 1;
            entry.known_ptrs.clear();
            entry.known_ptrs.push(mem);
            entry.bytes = bytes;
        } else if let Some(bytes) = self.read_valid_image_bytes(mem, sz) {
            cache.insert(
                key,
                CachedSlotImage {
                    size: sz,
                    version: 1,
                    known_ptrs: vec![mem],
                    bytes,
                },
            );
        }
    }

    /// Fast-path check for the current memory-image version of `item_id` (0 if none).
    pub fn cached_item_image_version(&self, item_id: i32) -> u64 {
        self.gear_image_cache
            .borrow()
            .get(&item_id)
            .map(|e| e.version)
            .unwrap_or(0)
    }

    /// Borrow cached raw item image `(version, bytes)` captured from DarkSwords.exe memory (zero clone).
    pub fn with_cached_item_image<R>(
        &self,
        item_id: i32,
        f: impl FnOnce(u64, &[u8]) -> R,
    ) -> Option<R> {
        let cache = self.gear_image_cache.borrow();
        cache.get(&item_id).map(|e| f(e.version, &e.bytes))
    }

    /// Fast-path check for the current memory-portrait version of `mob_name` (0 if none).
    pub fn cached_mob_image_version(&self, mob_name: &str) -> u64 {
        let key = crate::bestiary::normalize_mob_key(mob_name);
        self.mob_image_cache
            .borrow()
            .get(&key)
            .map(|e| e.version)
            .unwrap_or(0)
    }

    /// Borrow cached raw mob portrait `(version, bytes)` captured from DarkSwords.exe `TargetPanel` memory.
    pub fn with_cached_mob_image<R>(
        &self,
        mob_name: &str,
        f: impl FnOnce(u64, &[u8]) -> R,
    ) -> Option<R> {
        let key = crate::bestiary::normalize_mob_key(mob_name);
        let cache = self.mob_image_cache.borrow();
        cache.get(&key).map(|e| f(e.version, &e.bytes))
    }

    /// Borrow cached raw ground-item sprite `(version, bytes)` captured from `GroundPanel` memory.
    pub fn with_cached_ground_image<R>(
        &self,
        image_key: &str,
        f: impl FnOnce(u64, &[u8]) -> R,
    ) -> Option<R> {
        let cache = self.ground_image_cache.borrow();
        cache.get(image_key).map(|e| f(e.version, &e.bytes))
    }

    /// Bound long-session growth. Entries are re-captured from game memory on demand,
    /// so dropping everything past a generous cap is safe.
    fn trim_caches(&self) {
        if self.gear_cache.borrow().len() > 4000 {
            self.gear_cache.borrow_mut().clear();
        }
        if self.gear_image_cache.borrow().len() > 512 {
            self.gear_image_cache.borrow_mut().clear();
        }
        if self.mob_image_cache.borrow().len() > 512 {
            self.mob_image_cache.borrow_mut().clear();
        }
    }

    pub fn read_gear(&self) -> Vec<GearItem> {
        let mut raw_slots: Vec<(u8, String, i32, i32, i32)> = Vec::new();
        let Some(&inv_form) = self.globals.get("TInventoryForm") else {
            return Vec::new();
        };
        self.trim_caches();
        let eq_panel = self.read_u32(inv_form + 0x3AC);
        if eq_panel == 0 {
            return Vec::new();
        }
        let eq_list = self.read_u32(eq_panel + 0x228);
        if eq_list == 0 {
            return Vec::new();
        }
        let flist = self.read_u32(eq_list + 4);
        let fcount = self.read_u32(eq_list + 8) as usize;
        if fcount == 0 || fcount > 30 {
            return Vec::new();
        }
        let raw = self.read_mem(flist, fcount * 4);
        let mut missing: HashSet<(i32, i32)> = HashSet::new();
        {
            let cache = self.gear_cache.borrow();
            for chunk in raw.chunks_exact(4) {
                let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                if p == 0 {
                    continue;
                }
                let x = self.read_i32(p + 0x0C);
                let y = self.read_i32(p + 0x10);
                let mut item_id = self.read_i32(p + 0x34);
                let durability = self.read_i32(p + 0x44);
                let mut unique_id = 0i32;
                if let Some(info) = self.read_wstr(self.read_u32(p + 0x2C)) {
                    let mut parts = info.split_whitespace();
                    let _cmd = parts.next();
                    if let Some(s_iid) = parts.next() {
                        if let Ok(v) = s_iid.parse::<i32>() {
                            item_id = v;
                        }
                    }
                    if let Some(s_uid) = parts.next() {
                        if let Ok(v) = s_uid.parse::<i32>() {
                            unique_id = v;
                        }
                    }
                }
                let (slot_order, slot) = slot_name_and_order(x, y);
                if item_id > 0 && !cache.contains_key(&(item_id, unique_id)) {
                    missing.insert((item_id, unique_id));
                }
                if item_id > 0 {
                    let mut img_cache = self.gear_image_cache.borrow_mut();
                    self.refresh_slot_image(&mut img_cache, item_id, p);
                }
                raw_slots.push((slot_order, slot, item_id, unique_id, durability));
            }
        }

        if !missing.is_empty() {
            self.populate_missing_gear_meta(&missing);
        }

        let cache = self.gear_cache.borrow();
        let mut gear: Vec<GearItem> = raw_slots
            .into_iter()
            .map(|(slot_order, slot, item_id, unique_id, durability)| {
                if let Some(meta) = cache.get(&(item_id, unique_id)) {
                    GearItem {
                        slot_order,
                        slot,
                        item_id,
                        unique_id,
                        item_type: meta.item_type,
                        base_name: meta.base_name.clone(),
                        enchants: meta.enchants.clone(),
                        is_artifact: meta.is_artifact,
                        item_level: meta.item_level,
                        durability,
                        max_durability: meta.max_durability,
                        weight: meta.weight,
                        stats: meta.stats.clone(),
                    }
                } else {
                    GearItem {
                        slot_order,
                        slot,
                        item_id,
                        unique_id,
                        item_type: 0,
                        base_name: format!("Item #{item_id}"),
                        enchants: String::new(),
                        is_artifact: false,
                        item_level: 0,
                        durability,
                        max_durability: 0,
                        weight: 0,
                        stats: GearStats::default(),
                    }
                }
            })
            .collect();
        gear.sort_by_key(|g| g.slot_order);
        gear
    }

    /// Rarely-changing data (guild tree, skills, spells). Re-read at most every 2 s.
    fn read_slow(&self) -> SlowData {
        if let Some((t, d)) = &*self.slow_cache.borrow() {
            if t.elapsed() < std::time::Duration::from_secs(2) {
                return d.clone();
            }
        }
        // Learned Guilds + full TGuildTreeForm hierarchy
        let mut guilds = Vec::new();
        let mut guild_tree = Vec::new();
        if let Some(&guild_form) = self.globals.get("TGuildTreeForm") {
            let id_list = self.read_u32(guild_form + 0x330);
            if id_list != 0 {
                let flist = self.read_u32(id_list + 4);
                let fcount = self.read_u32(id_list + 8) as usize;
                if fcount > 0 && fcount < 250 {
                    let raw = self.read_mem(flist, fcount * 4);
                    let mut ptrs = Vec::with_capacity(fcount);
                    let mut ptr_to_id: HashMap<u32, i32> = HashMap::with_capacity(fcount);
                    for chunk in raw.chunks_exact(4) {
                        let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        if p != 0 {
                            let gid = self.read_i32(p + 0x04);
                            ptrs.push((p, gid));
                            ptr_to_id.insert(p, gid);
                        }
                    }

                    for (p, gid) in ptrs {
                        let glvl = self.read_i32(p + 0x4C);
                        let gname = match self.read_wstr(self.read_u32(p + 0x54)) {
                            Some(n) if !n.trim().is_empty() => n,
                            _ => continue,
                        };
                        if glvl > 0 && glvl <= 30 {
                            guilds.push(GuildInfo {
                                name: gname.clone(),
                                level: glvl,
                            });
                        }
                        if gname.eq_ignore_ascii_case("DISABLED") {
                            continue;
                        }
                        let flags = self.read_u32(p + 0x0C);
                        let descs_loaded = (flags & 0xFF) == 0;
                        let kind = GuildKind::from_u8(((flags >> 8) & 0xFF) as u8);
                        let parent_ptr = self.read_u32(p + 0x58);
                        let parent_id = if parent_ptr != 0 {
                            ptr_to_id.get(&parent_ptr).copied()
                        } else {
                            None
                        };
                        let sort_order = self.read_i32(p + 0x5C);
                        let tree_node = self.read_u32(p + 0x50);
                        let htreeitem = if tree_node != 0 {
                            self.read_u32(tree_node + 0x10)
                        } else {
                            0
                        };

                        let mut level_descs = Vec::new();
                        if descs_loaded {
                            level_descs.reserve(15);
                            for lv in 0..15u32 {
                                let d = self
                                    .read_wstr(self.read_u32(p + 0x10 + lv * 4))
                                    .unwrap_or_default();
                                level_descs.push(d);
                            }
                            if level_descs.iter().all(|s| s.trim().is_empty()) {
                                level_descs.clear();
                            }
                        }

                        guild_tree.push(GuildTreeNode {
                            id: gid,
                            name: gname,
                            level: glvl.clamp(0, 30),
                            parent_id,
                            sort_order,
                            kind,
                            htreeitem,
                            level_descs,
                        });
                    }
                    guild_tree.sort_by_key(|g| (g.sort_order, g.id));
                }
            }
        }

        // Learned Skills & Spells
        let skills = self
            .globals
            .get("TSkillsForm")
            .map(|&p| self.read_textbox_skills(p))
            .unwrap_or_default();
        let spells = self
            .globals
            .get("TSpellsForm")
            .map(|&p| self.read_textbox_skills(p))
            .unwrap_or_default();

        let gen = self.slow_gen_counter.get().wrapping_add(1);
        self.slow_gen_counter.set(gen);
        let data = SlowData {
            guilds: guilds.into(),
            guild_tree: guild_tree.into(),
            skills: skills.into(),
            spells: spells.into(),
            gen,
        };
        *self.slow_cache.borrow_mut() = Some((std::time::Instant::now(), data.clone()));
        data
    }

    pub fn snapshot(&self) -> Option<GameSnapshot> {
        let main_form = *self.globals.get("TMainForm")?;
        // Player-data block base, re-located at runtime (see `player_data_base`).
        // `pd + MF_NAME` etc. equal the 4.1.0.3 offsets when the layout is unchanged.
        let pd = self.player_data_base(main_form)?;
        let name = self.read_shortstr(pd + MF_NAME, 52);
        if name.is_empty() {
            return None;
        }

        let experience = self.read_i32(pd + 0x161F);
        let hp_total = self.read_i32(pd + 0x1623);
        let mp_total = self.read_i32(pd + 0x1627);

        // Base stats
        let con_base = self.read_i32(pd + 0x162B);
        let str_base = self.read_i32(pd + 0x162F);
        let int_base = self.read_i32(pd + 0x1633);
        let dex_base = self.read_i32(pd + 0x1637);

        let level = self.read_i32(pd + 0x163B);

        // Guild bonuses
        let con_guild = self.read_i32(pd + 0x1657);
        let str_guild = self.read_i32(pd + 0x165B);
        let dex_guild = self.read_i32(pd + 0x165F);
        let int_guild = self.read_i32(pd + 0x1663);
        let dam_guild = self.read_i32(pd + 0x1667);
        let chth_guild = self.read_i32(pd + 0x166F);
        let ac_guild = self.read_i32(pd + 0x1673);

        // Magic bonuses
        let con_magic = self.read_i32(pd + 0x172B);
        let str_magic = self.read_i32(pd + 0x172F);
        let dex_magic = self.read_i32(pd + 0x1733);
        let int_magic = self.read_i32(pd + 0x1737);
        let mut gold = self.read_u64(pd + 0x16B3);
        let mut bank_gold = self.read_u64(pd + 0x16BB);

        // Currencies
        let mut currencies = Vec::new();
        if let Some(&cur_list) = self.globals.get("TCurrencyList") {
            let flist = self.read_u32(cur_list + 4);
            let fcount = self.read_u32(cur_list + 8) as usize;
            if fcount > 0 && fcount < 100 {
                let raw = self.read_mem(flist, fcount * 4);
                for chunk in raw.chunks_exact(4) {
                    let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    if let Some(cname) = self.read_wstr(self.read_u32(p + 0x0C)) {
                        let val = self.read_u64(p + 0x20);
                        if cname == "Gold" {
                            gold = val;
                        } else if cname == "Bank Gold" {
                            bank_gold = val;
                        } else if val > 0 && cname != "NOT USED" && cname != "test" {
                            currencies.push((cname, val));
                        }
                    }
                }
            }
        }

        // Location + active auto-walk path
        let mut location = LocationInfo::default();
        let mut active_path = Vec::new();
        if let Some(&ds_map) = self.globals.get("TDSMap") {
            let cur_loc = self.read_u32(ds_map + 0x18);
            if cur_loc != 0 {
                let ds_loc = self.read_u32(cur_loc + 0x04);
                let ds_reg = self.read_u32(cur_loc + 0x08);
                if ds_loc != 0 {
                    location.location_id = self.read_i32(ds_loc + 0x04);
                    location.location_name =
                        self.read_wstr(self.read_u32(ds_loc + 0x10)).unwrap_or_default();
                    location.x = self.read_i32(ds_loc + 0x24);
                    location.y = self.read_i32(ds_loc + 0x28);
                    location.z = self.read_i32(ds_loc + 0x2C);
                    location.exit_up = self.read_i32(ds_loc + 0x30);
                    location.exit_down = self.read_i32(ds_loc + 0x34);
                    location.exit_n = self.read_i32(ds_loc + 0x38);
                    location.exit_s = self.read_i32(ds_loc + 0x3C);
                    location.exit_w = self.read_i32(ds_loc + 0x40);
                    location.exit_e = self.read_i32(ds_loc + 0x44);
                    location.marker = self.read_i32(ds_loc + 0x78);

                    // Read the game's active red-dot map path using the exact predicate from
                    // `TDSLoc.IsOnActivePath` (`0x0074FE2C`):
                    //   byte[TDSMap + 0x55] != 0
                    //   && byte[loc + 0xC8] != 0
                    //   && i32[loc + 0xD0] == i32[TDSMap + 0x5C] (path generation)
                    //   && i32[loc + 0xCC] > i32[TDSMap + 0x64]  (increasing step index)
                    let path_active = self.read_u8(ds_map + 0x55) != 0;
                    if path_active {
                        let path_gen = self.read_i32(ds_map + 0x5C);
                        let map_cur_step = self.read_i32(ds_map + 0x64);
                        let total_steps = self.read_i32(ds_map + 0x68);
                        active_path = trace_active_path(
                            ds_loc,
                            path_active,
                            path_gen,
                            map_cur_step,
                            total_steps,
                            |ptr| {
                                let lid = self.read_i32(ptr + 0x04);
                                let in_path = self.read_u8(ptr + 0xC8) != 0;
                                let step_index = self.read_i32(ptr + 0xCC);
                                let visited_gen = self.read_i32(ptr + 0xD0);
                                let raw_nbrs = self.read_mem(ptr + 0x48, 24);
                                let mut neighbors = [0u32; 6];
                                if raw_nbrs.len() == 24 {
                                    for (i, chunk) in raw_nbrs.chunks_exact(4).enumerate() {
                                        neighbors[i] = u32::from_le_bytes([
                                            chunk[0], chunk[1], chunk[2], chunk[3],
                                        ]);
                                    }
                                }
                                Some(PathNode {
                                    location_id: lid,
                                    in_path,
                                    step_index,
                                    visited_gen,
                                    neighbors,
                                })
                            },
                        );
                    }
                }
                if ds_reg != 0 {
                    location.region_id = self.read_i32(ds_reg + 0x04);
                    location.region =
                        self.read_wstr(self.read_u32(ds_reg + 0x10)).unwrap_or_default();
                    location.kingdom =
                        self.read_wstr(self.read_u32(ds_reg + 0x18)).unwrap_or_default();
                    location.world =
                        self.read_wstr(self.read_u32(ds_reg + 0x20)).unwrap_or_default();
                }
            }
        }

        let SlowData { guilds, guild_tree, skills, spells, gen: slow_gen } = self.read_slow();

        // Equipped Gear
        let gear = self.read_gear();

        // Targets in current room (TMainForm + 0x5D8 -> TargetPanel)
        let mut targets = Vec::new();
        let target_panel = self.read_u32(main_form + 0x5D8);
        if target_panel != 0 {
            let tlist = self.read_u32(target_panel + 0x228);
            if tlist != 0 {
                let flist = self.read_u32(tlist + 4);
                let fcount = self.read_u32(tlist + 8) as usize;
                if fcount > 0 && fcount <= 50 {
                    let raw = self.read_mem(flist, fcount * 4);
                    for (idx, chunk) in raw.chunks_exact(4).enumerate() {
                        let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        let entity_id = self.read_i32(p + 0x34);
                        let is_mob = entity_id < 0;
                        let level = self.read_i32(p + 0x80).max(0);
                        let lbl = self
                            .read_wstr(self.read_u32(p + 0x70))
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                self.read_wstr(self.read_u32(p + 0x2C))
                                    .filter(|s| !s.is_empty())
                            })
                            .unwrap_or_else(|| format!("Target #{}", idx + 1));
                        if is_mob && !lbl.starts_with("pers ") && !lbl.starts_with("Target #") {
                            let key = crate::bestiary::normalize_mob_key(&lbl);
                            if !key.is_empty() {
                                let mut mob_cache = self.mob_image_cache.borrow_mut();
                                self.refresh_slot_image(&mut mob_cache, key, p);
                            }
                        }
                        targets.push(TargetInfo {
                            index: idx + 1,
                            entity_id,
                            is_mob,
                            level,
                            label: lbl,
                        });
                    }
                }
            }
        }
        // Items / corpses on the ground (TMainForm + 0x6E4 -> GroundPanel, TdsTrupItem list)
        let mut ground_items = Vec::new();
        let ground_panel = self.read_u32(main_form + 0x6E4);
        if ground_panel != 0 {
            let tlist = self.read_u32(ground_panel + 0x228);
            if tlist != 0 {
                let flist = self.read_u32(tlist + 4);
                let fcount = self.read_u32(tlist + 8) as usize;
                if fcount > 0 && fcount <= 50 && flist != 0 {
                    let raw = self.read_mem(flist, fcount * 4);
                    let mut ground_cache = self.ground_image_cache.borrow_mut();
                    for (idx, chunk) in raw.chunks_exact(4).enumerate() {
                        let p = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        if p < 0x10000 {
                            continue;
                        }
                        let entity_id = self.read_i32(p + 0x34);
                        let amount = self.read_i32(p + 0x40);
                        let extra_id = self.read_u32(p + 0x44);
                        let label = self
                            .read_wstr(self.read_u32(p + 0x70))
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                self.read_wstr(self.read_u32(p + 0x2C))
                                    .filter(|s| !s.is_empty())
                            })
                            .unwrap_or_else(|| format!("Ground #{}", idx + 1));
                        let image_key = format!("g:{entity_id}:{extra_id}:{label}");
                        self.refresh_slot_image(&mut ground_cache, image_key.clone(), p);
                        ground_items.push(GroundItemInfo {
                            index: idx + 1,
                            entity_id,
                            amount,
                            label,
                            image_key,
                        });
                    }
                    // Evict images of ground items that are gone (keys embed entity ids).
                    ground_cache.retain(|k, _| ground_items.iter().any(|g| g.image_key == *k));
                }
            }
        }
        if ground_items.is_empty() {
            self.ground_image_cache.borrow_mut().clear();
        }

        // TMainForm + 0x73C -> dsButton18 (AGRAction toggle); +0x22A != 0 blocks double-click attack
        let agr_btn = self.read_u32(main_form + 0x73C);
        let dblclick_attack_blocked = agr_btn != 0
            && self.read_u8(agr_btn + 0x22A) != 0;

        let stats_table = {
            let cached = self.stats_cache.borrow();
            match &*cached {
                Some((t, v)) if t.elapsed() < std::time::Duration::from_millis(400) => Some(v.clone()),
                _ => None,
            }
        }
        .unwrap_or_else(|| {
            let v = self.read_stats_table();
            *self.stats_cache.borrow_mut() = Some((std::time::Instant::now(), v.clone()));
            v
        });
        let find_row = |n: &str, fallback: StatRow| -> StatRow {
            stats_table
                .iter()
                .find(|e| e.name == n)
                .map(|e| e.row.clone())
                .unwrap_or(fallback)
        };
        let con_row = find_row(
            "CON",
            StatRow {
                base: con_base,
                guild: con_guild,
                eq: 0,
                magic: con_magic,
                presents: 0,
                total: con_base + con_guild + con_magic,
            },
        );
        let str_row = find_row(
            "STR",
            StatRow {
                base: str_base,
                guild: str_guild,
                eq: 0,
                magic: str_magic,
                presents: 0,
                total: str_base + str_guild + str_magic,
            },
        );
        let dex_row = find_row(
            "DEX",
            StatRow {
                base: dex_base,
                guild: dex_guild,
                eq: 0,
                magic: dex_magic,
                presents: 0,
                total: dex_base + dex_guild + dex_magic,
            },
        );
        let int_row = find_row(
            "INT",
            StatRow {
                base: int_base,
                guild: int_guild,
                eq: 0,
                magic: int_magic,
                presents: 0,
                total: int_base + int_guild + int_magic,
            },
        );

        let affects = self.read_affects(pd);
        // Grindstone toggle button (`E`) on TMainForm: TdsButton at [TMainForm + 0x744], down-state byte at +0x22A
        // (same layout as the AGR `W` toggle `dsButton18` at [TMainForm + 0x73C]).
        let grindstone_active = {
            let btn = self.read_u32(main_form + 0x744);
            btn >= 0x10000 && self.read_mem(btn + 0x22A, 1).first().is_some_and(|&b| b != 0)
        };
        let vitals = self.read_vitals(main_form, hp_total, mp_total);
        let quests = self.read_quests();

        Some(GameSnapshot {
            name,
            level,
            experience,
            gold,
            bank_gold,
            currencies,
            location,
            active_path,
            stats: StatsInfo {
                con: con_row,
                str_stat: str_row,
                dex: dex_row,
                int_stat: int_row,
                hp_total,
                mp_total,
                dam_guild,
                chth_guild,
                ac_guild,
                table: stats_table,
            },
            vitals,
            affects,
            grindstone_active,
            guilds,
            guild_tree,
            skills,
            spells,
            slow_gen,
            seq: 0,
            build_cache: Default::default(),
            gear,
            quests,
            targets,
            ground_items,
            dblclick_attack_blocked,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct PathNode {
    location_id: i32,
    in_path: bool,
    step_index: i32,
    visited_gen: i32,
    neighbors: [u32; 6],
}

/// Trace the remaining active map path starting at `start_ptr` using the exact
/// `DarkSwords.exe` `TDSLoc.IsOnActivePath` semantics (`step_index` increases
/// from `cur_step + 1` up to `total_steps`, gated by `path_active` and `path_gen`).
fn trace_active_path<F>(
    start_ptr: u32,
    path_active: bool,
    path_gen: i32,
    map_cur_step: i32,
    total_steps: i32,
    mut read_node: F,
) -> Vec<i32>
where
    F: FnMut(u32) -> Option<PathNode>,
{
    if !path_active || start_ptr <= 0x10000 || total_steps <= 0 {
        return Vec::new();
    }
    let Some(start) = read_node(start_ptr) else {
        return Vec::new();
    };
    if start.location_id <= 0 {
        return Vec::new();
    }

    // Handle the brief race where cur_loc has already stepped forward before TDSMap+0x64 updates.
    let mut cur_step = if start.visited_gen == path_gen {
        start.step_index.max(map_cur_step)
    } else {
        map_cur_step
    };
    if cur_step >= total_steps {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(start_ptr);
    out.push(start.location_id);

    let mut cur_neighbors = start.neighbors;
    const MAX_PATH_STEPS: usize = 2048;

    while cur_step < total_steps && out.len() < MAX_PATH_STEPS {
        let next_step = cur_step + 1;
        let mut found: Option<(u32, PathNode)> = None;
        for &np in &cur_neighbors {
            if np <= 0x10000 || seen.contains(&np) {
                continue;
            }
            if let Some(node) = read_node(np) {
                if node.in_path
                    && node.visited_gen == path_gen
                    && node.step_index == next_step
                    && node.location_id > 0
                {
                    found = Some((np, node));
                    break;
                }
            }
        }
        match found {
            Some((np, node)) => {
                seen.insert(np);
                out.push(node.location_id);
                cur_neighbors = node.neighbors;
                cur_step = next_step;
            }
            None => break,
        }
    }

    if out.len() < 2 {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_corpse_loot_enchanted_and_scaled_items() {
        let ev = parse_corpse_loot_line(
            "You loot the corpse of Centaur and pick Fenix Mantle of Mind +1 of Gods +14 [*].",
        )
        .expect("should parse enchanted drop");
        assert_eq!(ev.mob_name, "Centaur");
        assert_eq!(ev.base_name, "Fenix Mantle");
        assert_eq!(ev.qty, 1);

        let ev2 = parse_corpse_loot_line(
            "You loot the corpse of Centaur and pick Helm of Mind 0.4 [340] of Vampire +22 of Understanding +59 [*].",
        )
        .expect("should parse scaled enchanted drop");
        assert_eq!(ev2.mob_name, "Centaur");
        assert_eq!(ev2.base_name, "Helm of Mind 0.4 [340]");
        assert_eq!(ev2.qty, 1);

        let ev3 = parse_corpse_loot_line(
            "You loot the corpse of Centaur and pick Shield of Mana 0.4 [340].",
        )
        .expect("should parse plain scaled drop");
        assert_eq!(ev3.mob_name, "Centaur");
        assert_eq!(ev3.base_name, "Shield of Mana 0.4 [340]");
        assert_eq!(ev3.qty, 1);
    }

    #[test]
    fn parse_corpse_loot_stacked_items() {
        let ev = parse_corpse_loot_line(
            "You loot the corpse of Giant Boar and pick Boar Skin (3).",
        )
        .expect("should parse parenthesized qty");
        assert_eq!(ev.mob_name, "Giant Boar");
        assert_eq!(ev.base_name, "Boar Skin");
        assert_eq!(ev.qty, 3);

        let ev2 = parse_corpse_loot_line(
            "You loot the corpse of Giant Boar and pick Boar Skin x2.",
        )
        .expect("should parse xN qty");
        assert_eq!(ev2.base_name, "Boar Skin");
        assert_eq!(ev2.qty, 2);
    }

    #[test]
    fn parse_corpse_loot_ignores_plants_currency_and_other_players() {
        assert!(parse_corpse_loot_line("You pick up Mandrake Root.").is_none());
        assert!(parse_corpse_loot_line("You pick up Garlic.").is_none());
        assert!(parse_corpse_loot_line("You notice some Mandrake Root on the ground.").is_none());
        assert!(parse_corpse_loot_line("You gather some crops of Garlic.").is_none());
        assert!(parse_corpse_loot_line(
            "You loot the corpse of Onocentaur and pick 13524 gold."
        )
        .is_none());
        assert!(parse_corpse_loot_line(
            "You loot the corpse of Centaur and pick 2 platinum."
        )
        .is_none());
        assert!(parse_corpse_loot_line(
            "PlayerX loots the corpse of Centaur and picks Fenix Mantle."
        )
        .is_none());
    }

    #[test]
    fn trace_active_path_follows_increasing_steps_and_respects_gen() {
        let mut nodes: HashMap<u32, PathNode> = HashMap::new();
        // Path: 0x20000 (id=10, step=0, in_path=false) -> 0x20001 (id=11, step=1)
        //    -> 0x20002 (id=12, step=2) -> 0x20003 (id=13, step=3)
        // Stale neighbor 0x20009 (id=99, step=1, in_path=true, gen=2) should be ignored.
        nodes.insert(
            0x20000,
            PathNode {
                location_id: 10,
                in_path: false,
                step_index: 0,
                visited_gen: 4,
                neighbors: [0, 0, 0x20009, 0x20001, 0, 0],
            },
        );
        nodes.insert(
            0x20009,
            PathNode {
                location_id: 99,
                in_path: true,
                step_index: 1,
                visited_gen: 2, // stale generation
                neighbors: [0; 6],
            },
        );
        nodes.insert(
            0x20001,
            PathNode {
                location_id: 11,
                in_path: true,
                step_index: 1,
                visited_gen: 4,
                neighbors: [0, 0, 0x20000, 0x20002, 0, 0],
            },
        );
        nodes.insert(
            0x20002,
            PathNode {
                location_id: 12,
                in_path: true,
                step_index: 2,
                visited_gen: 4,
                neighbors: [0, 0, 0x20001, 0x20003, 0, 0],
            },
        );
        nodes.insert(
            0x20003,
            PathNode {
                location_id: 13,
                in_path: true,
                step_index: 3,
                visited_gen: 4,
                neighbors: [0, 0, 0x20002, 0, 0, 0],
            },
        );

        let read = |p: u32| nodes.get(&p).copied();

        // Full path from start
        assert_eq!(
            trace_active_path(0x20000, true, 4, 0, 3, read),
            vec![10, 11, 12, 13]
        );
        // Mid-walk (at step 1)
        assert_eq!(
            trace_active_path(0x20001, true, 4, 1, 3, read),
            vec![11, 12, 13]
        );
        // Arrived at destination (step 3 of 3)
        assert!(trace_active_path(0x20003, true, 4, 3, 3, read).is_empty());
        // Inactive path flag clears everything
        assert!(trace_active_path(0x20000, false, 4, 0, 3, read).is_empty());
    }
}


// ─────────────────────────────────────────────────────────────────────────────
// Inventory move / equip signals (TInventoryForm bag + equipment panels)
// ─────────────────────────────────────────────────────────────────────────────

/// Which `TInventoryForm` container panel to address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvPanel {
    /// Bag grid `[TInventoryForm + 0x2F8]`.
    Bag,
    /// Equipment / paperdoll panel `[TInventoryForm + 0x3AC]`.
    Equip,
}

/// Equipment-panel slot origin `(x, y)` by canonical slot index (see `slot_name_and_order`).
pub const EQUIP_SLOT_XY: [(i32, i32); 12] = [
    (85, 9),    // Head
    (10, 84),   // Neck
    (160, 84),  // Cloak
    (160, 159), // Armor
    (10, 159),  // Gloves
    (10, 384),  // Belt
    (160, 384), // Legs
    (85, 459),  // Boots
    (10, 309),  // Main Hand
    (160, 309), // Off Hand
    (10, 234),  // Left Ring
    (160, 234), // Right Ring
];

/// Bag grid geometry: cells are 75 px with a 6 px gap, first column at x = 14.
pub const BAG_X0: i32 = 14;
pub const BAG_STEP: i32 = 81;
const SLOT_HALF: i32 = 37;

const MK_LBUTTON: usize = 0x0001;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;

/// Pack client coordinates into a mouse-message `lParam` (low word x, high word y).
pub(crate) fn make_lparam(x: i32, y: i32) -> isize {
    (((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF)) as isize
}

impl DarkSwordsReader {
    /// `(FHandle, panel_ptr)` of a `TInventoryForm` container panel.
    fn inv_panel(&self, which: InvPanel) -> Option<(HWND, u32)> {
        let inv_form = *self.globals.get("TInventoryForm")?;
        let off = match which {
            InvPanel::Bag => 0x2F8,
            InvPanel::Equip => 0x3AC,
        };
        let panel = self.read_u32(inv_form + off);
        if panel == 0 {
            return None;
        }
        let hwnd = self.read_u32(panel + 0x180) as usize as HWND;
        if hwnd.is_null() {
            return None;
        }
        Some((hwnd, panel))
    }

    /// All slot pointers of a panel's `TdsList` (`+0x228`), in list order.
    /// Both panels keep one fixed `TdsInventoryItem` per cell, empty cells included.
    pub fn inv_panel_slots(&self, which: InvPanel) -> Vec<u32> {
        let Some((_, panel)) = self.inv_panel(which) else {
            return Vec::new();
        };
        let plist = self.read_u32(panel + 0x228);
        if plist == 0 {
            return Vec::new();
        }
        let flist = self.read_u32(plist + 4);
        let fcount = self.read_u32(plist + 8) as usize;
        if flist == 0 || fcount == 0 || fcount > 1000 {
            return Vec::new();
        }
        self.read_mem(flist, fcount * 4)
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .filter(|&p| p != 0)
            .collect()
    }

    /// Debug dump of a `TdsInventoryItem` geometry block (`+0x0C..+0x28`).
    pub fn inv_slot_debug(&self, slot_ptr: u32) -> String {
        let r = |o: u32| self.read_i32(slot_ptr + o);
        format!(
            "ptr={slot_ptr:#X} id={} info={:?} xywh=({},{},{},{}) rect=({},{},{},{})",
            r(0x34),
            self.read_wstr(self.read_u32(slot_ptr + 0x2C)).unwrap_or_default(),
            r(0x0C),
            r(0x10),
            r(0x14),
            r(0x18),
            r(0x1C),
            r(0x20),
            r(0x24),
            r(0x28),
        )
    }

    /// Move a bag item to the bag cell whose center is `to` (bag-panel client pixels).
    /// The game only moves into an empty cell; an occupied target is ignored in-game.
    pub fn signal_move_bag_item(&self, slot_ptr: u32, to: (i32, i32)) -> Result<(), String> {
        self.inv_drag(InvPanel::Bag, slot_ptr, InvPanel::Bag, to)
    }

    /// Equip a bag item by dropping it on canonical equipment slot `equip_idx` (0..12).
    pub fn signal_equip_item(&self, slot_ptr: u32, equip_idx: usize) -> Result<(), String> {
        let (x, y) = *EQUIP_SLOT_XY.get(equip_idx).ok_or("Unknown equipment slot")?;
        self.inv_drag(InvPanel::Bag, slot_ptr, InvPanel::Equip, (x + SLOT_HALF, y + SLOT_HALF))
    }

    /// Unequip canonical equipment slot `equip_idx` by double-clicking it
    /// (`WMLButtonDblClk` has no `GetCursorPos()` check). The item goes to the first free bag cell.
    pub fn signal_unequip_item(&self, equip_idx: usize) -> Result<(), String> {
        let (x, y) = *EQUIP_SLOT_XY.get(equip_idx).ok_or("Unknown equipment slot")?;
        let (hwnd, _) = self.inv_panel(InvPanel::Equip).ok_or("Inventory not loaded in game")?;
        let ok = unsafe {
            PostMessageW(hwnd, WM_LBUTTONDBLCLK, 0, make_lparam(x + SLOT_HALF, y + SLOT_HALF))
        };
        if ok != 0 {
            Ok(())
        } else {
            Err("PostMessageW failed".into())
        }
    }

    /// Drive the game's own VCL drag & drop for one inventory slot.
    ///
    /// - `TdsContainerPanel.MouseDown` requires `GetCursorPos() == lParam`, so the real cursor
    ///   is parked on the source cell only for the synchronous `WM_LBUTTONDOWN`, then restored.
    /// - Once the drag starts, VCL moves mouse capture to its hidden drag window; that window
    ///   (found via `GetGUIThreadInfo().hwndCapture`) gets the `WM_MOUSEMOVE` / `WM_LBUTTONUP`
    ///   steps, which take the position from `lParam` only (no cursor needed).
    /// - The drop target is resolved from screen coordinates, so the in-game inventory window
    ///   must be open and the drop point must not be covered by another window.
    fn inv_drag(
        &self,
        from_panel: InvPanel,
        slot_ptr: u32,
        to_panel: InvPanel,
        to: (i32, i32),
    ) -> Result<(), String> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetAncestor, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
            GetWindowThreadProcessId, SendMessageTimeoutW, SetCursorPos, SetForegroundWindow,
            WindowFromPoint, GA_ROOT, GUITHREADINFO, SMTO_ABORTIFHUNG,
        };

        let (hwnd, _) = self.inv_panel(from_panel).ok_or("Inventory not loaded in game")?;
        if !self.inv_panel_slots(from_panel).contains(&slot_ptr) {
            return Err("Item slot no longer exists in game".into());
        }
        let (to_hwnd, _) = self.inv_panel(to_panel).ok_or("Inventory not loaded in game")?;
        let from = self.read_target_hit_center(slot_ptr);

        unsafe {
            // Drop point in source-panel client coordinates.
            let mut dst = POINT { x: to.0, y: to.1 };
            ClientToScreen(to_hwnd, &mut dst);
            ScreenToClient(hwnd, &mut dst);
            let to_src = (dst.x, dst.y);

            // Synchronous with a timeout, so a modal game dialog cannot freeze the tracker.
            let send = |target: HWND, msg: u32, wparam: usize, x: i32, y: i32| {
                let mut pt = POINT { x, y };
                ClientToScreen(hwnd, &mut pt);
                ScreenToClient(target, &mut pt);
                let mut res: usize = 0;
                SendMessageTimeoutW(
                    target,
                    msg,
                    wparam,
                    make_lparam(pt.x, pt.y),
                    SMTO_ABORTIFHUNG,
                    250,
                    &mut res,
                );
            };
            let capture = || -> HWND {
                let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
                let mut gti: GUITHREADINFO = zeroed();
                gti.cbSize = size_of::<GUITHREADINFO>() as u32;
                if GetGUIThreadInfo(tid, &mut gti) != 0 && !gti.hwndCapture.is_null() {
                    gti.hwndCapture
                } else {
                    hwnd
                }
            };

            let mut saved = POINT { x: 0, y: 0 };
            GetCursorPos(&mut saved);

            // VCL finds the drop target by screen position. If another window (the tracker)
            // covers the source or drop point, raise the game's inventory window for the drag;
            // otherwise leave focus alone.
            let prev_fg = GetForegroundWindow();
            let game_root = GetAncestor(hwnd, GA_ROOT);
            let visible = |x: i32, y: i32| {
                let mut pt = POINT { x, y };
                ClientToScreen(hwnd, &mut pt);
                GetAncestor(WindowFromPoint(pt), GA_ROOT) == game_root
            };
            let covered = !visible(from.0, from.1) || !visible(to_src.0, to_src.1);
            let restore_fg = covered && prev_fg != game_root;
            if restore_fg {
                SetForegroundWindow(game_root);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            let finish = |ok: bool| -> Result<(), String> {
                SetCursorPos(saved.x, saved.y);
                if restore_fg && !prev_fg.is_null() {
                    SetForegroundWindow(prev_fg);
                }
                if ok {
                    Ok(())
                } else {
                    Err("Game did not start the drag (is the in-game Inventory window open?)".into())
                }
            };
            let mut down = POINT { x: from.0, y: from.1 };
            ClientToScreen(hwnd, &mut down);
            let mut drop = POINT { x: to_src.0, y: to_src.1 };
            ClientToScreen(hwnd, &mut drop);
            let path = drag_path(from, to_src);

            // The first press on an inactive game window is sometimes swallowed, so retry
            // until VCL's drag window takes mouse capture (capture leaves the source panel).
            for _attempt in 0..3 {
                SetCursorPos(down.x, down.y);
                send(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, from.0, from.1);
                // Park the real cursor on the drop point until release: any real WM_MOUSEMOVE
                // Windows queues for the capture window then agrees with our drop target.
                SetCursorPos(drop.x, drop.y);

                let mut dragging = false;
                for &(x, y) in &path {
                    send(capture(), WM_MOUSEMOVE, MK_LBUTTON, x, y);
                    if capture() != hwnd {
                        dragging = true;
                    }
                }
                if dragging {
                    send(capture(), WM_LBUTTONUP, 0, to_src.0, to_src.1);
                    return finish(true);
                }
                // Release on the source so the panel is not left in a pressed state.
                send(capture(), WM_LBUTTONUP, 0, from.0, from.1);
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            finish(false)
        }
    }
}

/// Bag-panel client-pixel center of grid cell `(col, row)`; `y0` is the top of row 0.
pub fn bag_cell_center(y0: i32, col: i32, row: i32) -> (i32, i32) {
    (BAG_X0 + col * BAG_STEP + SLOT_HALF, y0 + row * BAG_STEP + SLOT_HALF)
}

/// Intermediate mouse-move points from `a` to `b` (exceeds VCL's 5 px drag threshold).
fn drag_path(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    const STEPS: i32 = 8;
    let mut out = Vec::with_capacity(STEPS as usize + 1);
    out.push((a.0 + 6, a.1 + 6));
    for i in 1..=STEPS {
        out.push((a.0 + (b.0 - a.0) * i / STEPS, a.1 + (b.1 - a.1) * i / STEPS));
    }
    out
}

#[cfg(test)]
mod inv_signal_tests {
    use super::*;

    #[test]
    fn lparam_packs_negative_coords() {
        assert_eq!(make_lparam(10, 20), (20 << 16 | 10) as isize);
        assert_eq!(make_lparam(-1, 0) & 0xFFFF, 0xFFFF);
    }

    #[test]
    fn drag_path_ends_at_target() {
        let p = drag_path((10, 10), (200, 90));
        assert_eq!(*p.last().unwrap(), (200, 90));
    }

    #[test]
    fn equip_slot_table_matches_slot_names() {
        for (i, &(x, y)) in EQUIP_SLOT_XY.iter().enumerate() {
            assert_eq!(slot_name_and_order(x, y).0 as usize, i);
        }
    }

    #[test]
    fn bag_cell_center_hits_measured_slots() {
        // Measured live: bag[12] rect (176,188)-(251,263), first row top y = 26.
        assert_eq!(bag_cell_center(26, 2, 2), (213, 225));
    }
}
