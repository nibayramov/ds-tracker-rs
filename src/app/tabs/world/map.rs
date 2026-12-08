//! Architectural Dark-Fantasy Territory Map renderer (`draw_territory_map`):
//! - 7-layer vector floorplan: obsidian canvas + subtle vignette, pitch-aligned cartographic grid,
//!   two-pass stone wall casing & carved chamber/corridor floors (open doorways vs solid walls),
//!   directional cross-region gateway chevrons, tactical mob diamonds & framed POI plaques,
//!   glowing shortest-path route preview, luminous multi-ring player beacon, and floating glass HUD.
//! - Shared across Overview live map, World -> Territories (inspector + thumbnails),
//!   and World -> Bestiary Spawn Radar.

use std::collections::{HashMap, HashSet, VecDeque};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::ui::icons;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::world_db::TrackedLocation;

use super::cache::UnifiedTerritory;

// ── Architectural Dark-Fantasy Map Palette ──────────────────────────────────

const MAP_VOID: Color32 = Color32::from_rgb(0x09, 0x0B, 0x10);
const MAP_GRID: Color32 = Color32::from_rgba_premultiplied(0x14, 0x19, 0x26, 0x90);
const MAP_SHADOW: Color32 = Color32::from_rgba_premultiplied(0x03, 0x04, 0x07, 0xC8);

const WALL_VISITED: Color32 = Color32::from_rgb(0x55, 0x62, 0x7A);
const WALL_UNVISITED: Color32 = Color32::from_rgb(0x28, 0x30, 0x42);

const CORRIDOR_VISITED: Color32 = Color32::from_rgb(0x23, 0x2B, 0x3C);
const CORRIDOR_UNVISITED: Color32 = Color32::from_rgb(0x16, 0x1B, 0x27);

/// Primary chamber floor swatch (also exported for legend dots).
pub const MAP_CHAMBER_SWATCH: Color32 = Color32::from_rgb(0x36, 0x42, 0x5B);
const CHAMBER_VISITED: Color32 = Color32::from_rgb(0x31, 0x3B, 0x52);
const CHAMBER_UNVISITED: Color32 = Color32::from_rgb(0x1D, 0x24, 0x34);

const HUD_GLASS: Color32 = Color32::from_rgba_premultiplied(0x0C, 0x0F, 0x16, 0xE0);

// ── Tile Markers ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum TileMarker {
    Shop,
    PlayerShop,
    Alchemist,
    Bank,
    Guild,
    Inn,
    Tavern,
    Library,
    Respawn,
    Quest,
    Dock,
    Altar,
    Arena,
    Board,
    Dump,
    StairsUp,
    StairsDown,
    StairsBoth,
}

impl TileMarker {
    pub fn classify(tile: &TrackedLocation, has_scanned_shop: bool) -> Option<Self> {
        let from_id = match tile.marker {
            5 | 23 => Some(Self::Shop),
            11 | 12 => Some(Self::Alchemist),
            13 => Some(Self::Bank),
            3 | 27 | 30 => Some(Self::Guild),
            15 => Some(Self::Inn),
            14 => Some(Self::Tavern),
            8 => Some(Self::Library),
            1 => Some(Self::Respawn),
            31 => Some(Self::Quest),
            16 | 29 => Some(Self::Dock),
            18 | 19 | 33 | 34 => Some(Self::Altar),
            26 => Some(Self::Arena),
            37 => Some(Self::Board),
            10 => Some(Self::Dump),
            _ => None,
        };
        if from_id.is_some() {
            return from_id;
        }
        if has_scanned_shop {
            return Some(Self::PlayerShop);
        }
        let lower = tile.location_name.trim().to_lowercase();
        if !lower.is_empty() {
            if lower == "bank" || lower.ends_with(" bank") {
                return Some(Self::Bank);
            } else if lower.contains("alchemist") || lower.contains("laboratory") {
                return Some(Self::Alchemist);
            } else if lower == "tavern" || lower.ends_with(" tavern") || lower.ends_with(" bar") {
                return Some(Self::Tavern);
            } else if lower == "inn" || lower.ends_with(" inn") || lower.ends_with(" hotel") {
                return Some(Self::Inn);
            } else if lower == "guild" || lower.ends_with(" guild") {
                return Some(Self::Guild);
            } else if lower == "library" || lower.contains("scribe") {
                return Some(Self::Library);
            } else if lower.contains("shop") || lower.contains("store") {
                return Some(Self::Shop);
            } else if lower == "dump" || lower.ends_with(" dump") || lower.contains("trash") {
                return Some(Self::Dump);
            } else if lower.contains("stairway to heaven") || lower.contains("stairways to heaven")
            {
                return Some(Self::Respawn);
            } else if lower.starts_with("dock") {
                return Some(Self::Dock);
            } else if lower == "arena" {
                return Some(Self::Arena);
            }
        }
        if tile.exit_up > 0 && tile.exit_down > 0 {
            Some(Self::StairsBoth)
        } else if tile.exit_up > 0 {
            Some(Self::StairsUp)
        } else if tile.exit_down > 0 {
            Some(Self::StairsDown)
        } else {
            None
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Shop => icons::STOREFRONT,
            Self::PlayerShop => icons::COINS,
            Self::Alchemist => icons::FLASK,
            Self::Bank => icons::BANK,
            Self::Guild => icons::SHIELD,
            Self::Inn => icons::HOUSE,
            Self::Tavern => icons::BEER_STEIN,
            Self::Library => icons::SCROLL,
            Self::Respawn => icons::SKULL,
            Self::Quest => icons::QUESTION,
            Self::Dock => icons::ANCHOR,
            Self::Altar => icons::SPARKLE,
            Self::Arena => icons::SWORD,
            Self::Board => icons::SIGNPOST,
            Self::Dump => icons::TRASH,
            Self::StairsUp => icons::ARROW_UP,
            Self::StairsDown => icons::ARROW_DOWN,
            Self::StairsBoth => icons::ARROWS_DOWN_UP,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Shop => "Shop",
            Self::PlayerShop => "Player Shop",
            Self::Alchemist => "Alchemist",
            Self::Bank => "Bank",
            Self::Guild => "Guild",
            Self::Inn => "Inn",
            Self::Tavern => "Tavern",
            Self::Library => "Library",
            Self::Respawn => "Respawn",
            Self::Quest => "Quest / NPC",
            Self::Dock => "Dock",
            Self::Altar => "Altar",
            Self::Arena => "Arena",
            Self::Board => "Notice / Hall",
            Self::Dump => "Dump",
            Self::StairsUp => "Stairs Up",
            Self::StairsDown => "Stairs Down",
            Self::StairsBoth => "Stairs Up/Down",
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            Self::Shop => GOLD,
            Self::PlayerShop => Color32::from_rgb(0xFC, 0xD3, 0x4D),
            Self::Alchemist => GREEN,
            Self::Bank => Color32::from_rgb(0xFB, 0xBF, 0x24),
            Self::Guild => VIOLET,
            Self::Inn => Color32::from_rgb(0xFB, 0x92, 0x3C),
            Self::Tavern => Color32::from_rgb(0xF9, 0x73, 0x16),
            Self::Library => Color32::from_rgb(0x38, 0xBD, 0xF8),
            Self::Respawn => Color32::from_rgb(0xE2, 0xE8, 0xF0),
            Self::Quest => Color32::from_rgb(0x84, 0xCC, 0x16),
            Self::Dock => BLUE,
            Self::Altar => Color32::from_rgb(0xC0, 0x84, 0xFC),
            Self::Arena => RED,
            Self::Board => Color32::from_rgb(0xD6, 0xB4, 0x83),
            Self::Dump => TEXT_DIM,
            Self::StairsUp => GREEN,
            Self::StairsDown => Color32::from_rgb(0x4A, 0xDE, 0x80),
            Self::StairsBoth => GREEN,
        }
    }
}

// ── Multi-level Floor Selector ──────────────────────────────────────────────

/// Compact floor/level selector bar for multi-level territories (e.g. dungeons, towers, castles).
/// Returns `Some(new_z)` when the user selects a level.
pub fn draw_territory_level_bar(
    ui: &mut Ui,
    levels: &[i32],
    selected_z: i32,
    player_z: Option<i32>,
) -> Option<i32> {
    if levels.len() <= 1 {
        return None;
    }
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        label_nowrap(ui, small("Floor", TEXT_FAINT));
        for &z in levels {
            let is_sel = z == selected_z;
            let is_player = player_z == Some(z);
            let accent = if is_sel {
                GOLD
            } else if is_player {
                TEAL
            } else {
                TEXT_DIM
            };
            let fill = if is_sel {
                SURFACE_SEL
            } else if is_player {
                tint(TEAL, 0.14)
            } else {
                SURFACE_HI
            };
            let stroke_col = if is_sel {
                mix(BORDER, GOLD, 0.70)
            } else if is_player {
                tint(TEAL, 0.55)
            } else {
                BORDER
            };
            let label = format!("L{z}");
            let rt = RichText::new(label).size(11.0).color(accent);
            let rt = if is_sel || is_player { rt.strong() } else { rt };
            let btn = egui::Button::new(rt)
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, stroke_col))
                .corner_radius(CornerRadius::same(5))
                .min_size(Vec2::new(28.0, 20.0));
            let tip = if is_player {
                format!("Level {z} (your current floor)")
            } else {
                format!("Switch map to level {z}")
            };
            let resp = ui
                .add(btn)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip);
            if is_player {
                let dpos = Pos2::new(resp.rect.right() - 4.5, resp.rect.top() + 4.5);
                ui.painter().circle_filled(dpos, 2.4, TEAL);
            }
            if resp.clicked() && !is_sel {
                picked = Some(z);
            }
        }
    });
    picked
}

// ── Graph & Pathfinding Helpers ─────────────────────────────────────────────

/// Collect unique index pairs `(i, j)` of tiles on the same floor that are connected
/// by an explicit cardinal exit (`exit_n`, `exit_s`, `exit_w`, `exit_e`).
pub fn collect_corridor_pairs(tiles: &[&TrackedLocation]) -> Vec<(usize, usize)> {
    let id_to_idx: HashMap<i32, usize> = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| (t.location_id, i))
        .collect();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut pairs = Vec::new();
    for (i, t) in tiles.iter().enumerate() {
        for nb_id in [t.exit_n, t.exit_s, t.exit_w, t.exit_e] {
            if nb_id <= 0 {
                continue;
            }
            if let Some(&j) = id_to_idx.get(&nb_id) {
                if i == j {
                    continue;
                }
                let key = if i < j { (i, j) } else { (j, i) };
                if seen.insert(key) {
                    pairs.push(key);
                }
            }
        }
    }
    pairs
}

pub(crate) fn format_exit_dest(territory: &UnifiedTerritory, target_id: i32) -> String {
    if let Some(et) = territory.exit_targets.get(&target_id) {
        if !et.region.eq_ignore_ascii_case(&territory.name) && !et.region.is_empty() {
            if et.location_name.is_empty() {
                format!("{} (#{target_id})", et.region)
            } else {
                format!("{} - {} (#{target_id})", et.location_name, et.region)
            }
        } else if !et.location_name.is_empty() {
            format!("{} (L{}, #{target_id})", et.location_name, et.z)
        } else {
            format!("L{} (#{target_id})", et.z)
        }
    } else {
        format!("#{target_id}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StairClickResult {
    /// Navigate directly through a single-stair exit (`exit_up` or `exit_down`).
    GoThrough(i32),
    /// Walk to the tile itself without taking stairs.
    WalkToTile(i32),
    /// Tile has both Up and Down stairs and player is standing on it (open choice menu).
    ChooseDual,
}

/// Resolve what left-clicking a map tile should do.
/// - Single-stair tile (`exit_up > 0` XOR `exit_down > 0`):
///   - Default click (or clicking while already standing on the tile) travels straight through
///     the stairs to `exit_up` / `exit_down`.
///   - `Shift+Click` on a remote stair tile stops *on* the tile itself.
/// - Dual-stair tile (`exit_up > 0 && exit_down > 0`):
///   - Clicking while standing on it requests the Up/Down choice menu.
///   - Clicking from another tile walks to the tile.
/// - Normal tile: walks to the tile.
pub(crate) fn resolve_stair_click(
    tile: &TrackedLocation,
    current_loc_id: i32,
    shift_held: bool,
) -> StairClickResult {
    let has_up = tile.exit_up > 0;
    let has_down = tile.exit_down > 0;
    let on_tile = tile.location_id == current_loc_id;
    match (has_up, has_down) {
        (true, false) => {
            if !shift_held || on_tile {
                StairClickResult::GoThrough(tile.exit_up)
            } else {
                StairClickResult::WalkToTile(tile.location_id)
            }
        }
        (false, true) => {
            if !shift_held || on_tile {
                StairClickResult::GoThrough(tile.exit_down)
            } else {
                StairClickResult::WalkToTile(tile.location_id)
            }
        }
        (true, true) => {
            if on_tile {
                StairClickResult::ChooseDual
            } else {
                StairClickResult::WalkToTile(tile.location_id)
            }
        }
        (false, false) => StairClickResult::WalkToTile(tile.location_id),
    }
}

/// Compute shortest walkable path (as indices into `tiles`) between `start_idx` and `goal_idx`
/// using explicit cardinal exits (`exit_n`, `exit_s`, `exit_w`, `exit_e`).
pub fn find_shortest_path(
    tiles: &[&TrackedLocation],
    start_idx: usize,
    goal_idx: usize,
) -> Option<Vec<usize>> {
    if start_idx == goal_idx {
        return Some(vec![start_idx]);
    }
    let id_to_idx: HashMap<i32, usize> = tiles
        .iter()
        .enumerate()
        .map(|(i, t)| (t.location_id, i))
        .collect();
    let mut prev: HashMap<usize, usize> = HashMap::new();
    let mut q = VecDeque::new();
    prev.insert(start_idx, start_idx);
    q.push_back(start_idx);

    while let Some(u) = q.pop_front() {
        let t = tiles[u];
        for nb_id in [t.exit_n, t.exit_s, t.exit_w, t.exit_e] {
            if nb_id <= 0 {
                continue;
            }
            if let Some(&v) = id_to_idx.get(&nb_id) {
                if !prev.contains_key(&v) {
                    prev.insert(v, u);
                    if v == goal_idx {
                        let mut path = vec![goal_idx];
                        let mut cur = goal_idx;
                        while cur != start_idx {
                            cur = prev[&cur];
                            path.push(cur);
                        }
                        path.reverse();
                        return Some(path);
                    }
                    q.push_back(v);
                }
            }
        }
    }
    None
}

// ── View & Geometry Helpers ─────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
struct MapViewState {
    zoom: f32,
    pan: Vec2,
}

impl Default for MapViewState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

impl MapViewState {
    /// Center the viewport on a specific tile `(tx, ty)` at a comfortable zoom level.
    fn center_on_tile(
        &mut self,
        tx: i32,
        ty: i32,
        min_x: i32,
        min_y: i32,
        span_x: f32,
        span_y: f32,
        base_cell: f32,
    ) {
        let target_zoom = self.zoom.max(1.35).clamp(0.8, 4.5);
        self.zoom = target_zoom;
        let cell = base_cell * self.zoom;
        let map_w = span_x * cell;
        let map_h = span_y * cell;
        let tile_rel_x = (tx - min_x) as f32 * cell - map_w * 0.5;
        let tile_rel_y = (ty - min_y) as f32 * cell - map_h * 0.5;
        self.pan = Vec2::new(-tile_rel_x, -tile_rel_y);
    }
}

fn compute_tile_metrics(pitch: f32, interactive: bool) -> (f32, f32, f32) {
    if interactive {
        let min_gap = if pitch >= 14.0 {
            4.5
        } else if pitch >= 8.0 {
            2.8
        } else {
            1.4
        };
        let tile_sz = (pitch * 0.68)
            .min((pitch - min_gap).max(2.6))
            .clamp(3.2, 34.0);
        let wall_w = (tile_sz * 0.13).clamp(1.1, 2.2);
        let bridge_w = (tile_sz * 0.52).clamp(2.2, 18.0);
        (tile_sz, wall_w, bridge_w)
    } else {
        let tile_sz = (pitch * 0.62)
            .min((pitch - 1.2).max(1.6))
            .clamp(2.0, 5.6);
        let wall_w = (tile_sz * 0.22).clamp(0.7, 1.2);
        let bridge_w = (tile_sz * 0.50).clamp(1.1, 3.0);
        (tile_sz, wall_w, bridge_w)
    }
}

fn paint_diamond(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - radius, center.y),
    ];
    painter.add(Shape::convex_polygon(pts, fill, stroke));
}

fn corridor_rect(pa: Pos2, pb: Pos2, half_w: f32, horizontal: bool) -> Rect {
    if horizontal {
        Rect::from_min_max(
            Pos2::new(pa.x.min(pb.x), pa.y - half_w),
            Pos2::new(pa.x.max(pb.x), pa.y + half_w),
        )
    } else {
        Rect::from_min_max(
            Pos2::new(pa.x - half_w, pa.y.min(pb.y)),
            Pos2::new(pa.x + half_w, pa.y.max(pb.y)),
        )
    }
}

// ── Layered Painters ────────────────────────────────────────────────────────

fn paint_canvas_backdrop(p: &egui::Painter, rect: Rect, cr: CornerRadius, interactive: bool) {
    p.rect_filled(rect, cr, MAP_VOID);

    if interactive {
        // Subtle architectural edge vignette strips
        let edge_h = (rect.height() * 0.14).clamp(10.0, 26.0);
        let edge_col = Color32::from_rgba_unmultiplied(0x03, 0x04, 0x07, 115);
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + edge_h)),
            cr,
            edge_col,
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - edge_h), rect.max),
            cr,
            edge_col,
        );
        // Subtle warm-bronze inner hairline inside the outer border
        p.rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(cr.nw.saturating_sub(1)),
            Stroke::new(1.0_f32, mix(BORDER, GOLD, 0.14)),
            StrokeKind::Inside,
        );
    }
    p.rect_stroke(rect, cr, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
}

fn paint_cartographic_grid(
    cp: &egui::Painter,
    rect: Rect,
    origin_x: f32,
    origin_y: f32,
    pitch: f32,
) {
    if pitch < 10.0 {
        return;
    }
    let stroke = Stroke::new(1.0_f32, MAP_GRID);
    let mut x = origin_x - ((origin_x - rect.left()) / pitch).floor() * pitch;
    while x <= rect.right() {
        cp.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], stroke);
        x += pitch;
    }
    let mut y = origin_y - ((origin_y - rect.top()) / pitch).floor() * pitch;
    while y <= rect.bottom() {
        cp.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], stroke);
        y += pitch;
    }
}

fn paint_compass_mark(p: &egui::Painter, rect: Rect) {
    if rect.width() < 150.0 || rect.height() < 120.0 {
        return;
    }
    let c = Pos2::new(rect.left() + 16.0, rect.bottom() - 16.0);
    let col_dim = Color32::from_rgba_unmultiplied(TEXT_FAINT.r(), TEXT_FAINT.g(), TEXT_FAINT.b(), 130);
    let col_hi = Color32::from_rgba_unmultiplied(GOLD.r(), GOLD.g(), GOLD.b(), 155);
    let s = Stroke::new(1.0_f32, col_dim);
    p.line_segment([Pos2::new(c.x - 6.0, c.y), Pos2::new(c.x + 6.0, c.y)], s);
    p.line_segment([Pos2::new(c.x, c.y - 6.0), Pos2::new(c.x, c.y + 6.0)], s);
    // North needle triangle
    let needle = vec![
        Pos2::new(c.x, c.y - 8.5),
        Pos2::new(c.x + 2.4, c.y - 2.0),
        Pos2::new(c.x - 2.4, c.y - 2.0),
    ];
    p.add(Shape::convex_polygon(needle, col_hi, Stroke::NONE));
    p.text(
        Pos2::new(c.x, c.y - 13.0),
        Align2::CENTER_CENTER,
        "N",
        FontId::monospace(8.5),
        col_hi,
    );
}

// ── Main Interactive Territory Map ──────────────────────────────────────────

/// Interactive `(x, y)` Territory Coordinate Map painted directly from `TrackedLocation` coordinates.
/// When `selected_z` is `Some(z)` and the territory has multiple floors, only tiles on floor `z`
/// are displayed. Returns `Some((location_id, location_name))` when a tile is clicked in interactive mode.
pub fn draw_territory_map(
    ui: &mut Ui,
    rect: Rect,
    territory: &UnifiedTerritory,
    current_loc_id: i32,
    selected_z: Option<i32>,
    highlight_mob_name: Option<&str>,
    active_path: &[i32],
    interactive: bool,
) -> Option<(i32, String)> {
    let p = ui.painter();
    let cr = CornerRadius::same(if interactive { 8 } else { 6 });
    paint_canvas_backdrop(p, rect, cr, interactive);

    let multi_level = territory.levels.len() > 1;
    let active_z = if multi_level {
        selected_z.or_else(|| Some(territory.default_level(current_loc_id)))
    } else {
        None
    };

    let visible_tiles: Vec<&TrackedLocation> = match active_z {
        Some(z) => territory.tiles.iter().filter(|t| t.z == z).collect(),
        None => territory.tiles.iter().collect(),
    };

    if visible_tiles.is_empty() {
        if interactive {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No visited tile coordinates recorded for this zone yet",
                FontId::proportional(11.5),
                TEXT_FAINT,
            );
        } else {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "MAP",
                FontId::monospace(9.5),
                TEXT_FAINT,
            );
        }
        return None;
    }

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for t in &visible_tiles {
        min_x = min_x.min(t.x);
        max_x = max_x.max(t.x);
        min_y = min_y.min(t.y);
        max_y = max_y.max(t.y);
    }

    let pad = if interactive { 24.0 } else { 6.0 };
    let inner = rect.shrink(pad);
    let span_x = (max_x - min_x).max(0) as f32;
    let span_y = (max_y - min_y).max(0) as f32;

    // Base 1:1 square scale centered inside `inner` so the map never squishes or stretches
    let base_cell = if span_x == 0.0 && span_y == 0.0 {
        inner.width().min(inner.height()) * 0.4
    } else {
        let sx = if span_x > 0.0 {
            inner.width() / span_x
        } else {
            inner.width()
        };
        let sy = if span_y > 0.0 {
            inner.height() / span_y
        } else {
            inner.height()
        };
        sx.min(sy)
    };

    let cur_idx = (current_loc_id > 0)
        .then(|| {
            visible_tiles
                .iter()
                .position(|t| t.location_id == current_loc_id)
        })
        .flatten();

    // Per-map zoom & pan state (interactive maps only)
    let map_id = ui.id().with(("territory_map", &territory.name, active_z));
    let mut view = if interactive {
        ui.ctx()
            .data_mut(|d| d.get_temp::<MapViewState>(map_id))
            .unwrap_or_default()
    } else {
        MapViewState::default()
    };

    // Floating HUD control bar in top-right: [Center?] [-] [Fit/%] [+]
    let has_center_btn = interactive && cur_idx.is_some();
    let btn_w = 24.0_f32;
    let fit_w = 34.0_f32;
    let ctrl_h = 22.0_f32;
    let ctrl_w = (if has_center_btn { btn_w + 4.0 } else { 0.0 }) + btn_w * 2.0 + fit_w;
    let ctrl_rect = Rect::from_min_size(
        Pos2::new(rect.right() - ctrl_w - 7.0, rect.top() + 7.0),
        Vec2::new(ctrl_w, ctrl_h),
    );

    let resp = if interactive {
        Some(ui.interact(rect, map_id, Sense::click_and_drag()))
    } else {
        None
    };

    let mut ctrl_clicked = false;
    if let Some(ref r) = resp {
        // Mouse-wheel zoom centered on cursor (consume scroll delta so parent ScrollArea doesn't scroll)
        if r.hovered() {
            let scroll_y = ui.input_mut(|i| {
                let sy = if i.raw_scroll_delta.y.abs() > 0.0 {
                    i.raw_scroll_delta.y
                } else {
                    i.smooth_scroll_delta.y
                };
                if sy.abs() > 0.0 {
                    i.raw_scroll_delta = Vec2::ZERO;
                    i.smooth_scroll_delta = Vec2::ZERO;
                }
                sy
            });
            if scroll_y.abs() > 0.0 {
                let old_zoom = view.zoom;
                let factor = (scroll_y * 0.0018).clamp(-0.25, 0.25).exp();
                let new_zoom = (old_zoom * factor).clamp(0.8, 4.5);
                if (new_zoom - old_zoom).abs() > 1e-4 {
                    if let Some(hp) = r.hover_pos() {
                        let rel = hp - inner.center() - view.pan;
                        view.pan -= rel * (new_zoom / old_zoom - 1.0);
                    }
                    view.zoom = new_zoom;
                    if (view.zoom - 1.0).abs() < 0.02 {
                        view.zoom = 1.0;
                    }
                }
            }
        }
        // Drag to pan
        if r.dragged() {
            view.pan += r.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        // Handle clicks on floating HUD buttons
        if r.clicked() {
            if let Some(pos) = r.interact_pointer_pos() {
                if ctrl_rect.contains(pos) {
                    ctrl_clicked = true;
                    let mut x = ctrl_rect.left();
                    if has_center_btn {
                        let center_r =
                            Rect::from_min_size(Pos2::new(x, ctrl_rect.top()), Vec2::new(btn_w, ctrl_h));
                        if center_r.contains(pos) {
                            if let Some(ci) = cur_idx {
                                let ct = visible_tiles[ci];
                                view.center_on_tile(
                                    ct.x, ct.y, min_x, min_y, span_x, span_y, base_cell,
                                );
                            }
                        }
                        x += btn_w + 4.0;
                    }
                    let minus_r = Rect::from_min_size(Pos2::new(x, ctrl_rect.top()), Vec2::new(btn_w, ctrl_h));
                    let fit_r = Rect::from_min_size(
                        Pos2::new(x + btn_w, ctrl_rect.top()),
                        Vec2::new(fit_w, ctrl_h),
                    );
                    let plus_r = Rect::from_min_size(
                        Pos2::new(x + btn_w + fit_w, ctrl_rect.top()),
                        Vec2::new(btn_w, ctrl_h),
                    );
                    if minus_r.contains(pos) {
                        view.zoom = (view.zoom / 1.25).clamp(0.8, 4.5);
                    } else if fit_r.contains(pos) {
                        view = MapViewState::default();
                    } else if plus_r.contains(pos) {
                        view.zoom = (view.zoom * 1.25).clamp(0.8, 4.5);
                    }
                }
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(map_id, view));
    }

    let cell = base_cell * view.zoom;
    let map_w = span_x * cell;
    let map_h = span_y * cell;
    let origin_x = inner.center().x - map_w * 0.5 + view.pan.x;
    let origin_y = inner.center().y - map_h * 0.5 + view.pan.y;

    let to_screen = |x: i32, y: i32| -> Pos2 {
        Pos2::new(
            origin_x + (x - min_x) as f32 * cell,
            origin_y + (y - min_y) as f32 * cell,
        )
    };

    let highlight_tiles: HashSet<i32> = if let Some(mob_name) = highlight_mob_name {
        territory
            .tile_mobs
            .iter()
            .filter(|(_, mobs)| mobs.iter().any(|m| m.eq_ignore_ascii_case(mob_name)))
            .map(|(&tid, _)| tid)
            .collect()
    } else {
        HashSet::new()
    };

    // Detect native orthogonal grid step (1 for towns/dungeons, 2 for road zones)
    let mut step = 2i32;
    'detect: for i in 0..visible_tiles.len() {
        let a = visible_tiles[i];
        for &b in visible_tiles.iter().skip(i + 1) {
            let dx = (a.x - b.x).abs();
            let dy = (a.y - b.y).abs();
            if (dx == 1 && dy == 0) || (dy == 1 && dx == 0) {
                step = 1;
                break 'detect;
            }
        }
    }

    let pitch = cell * (step as f32);
    let (tile_sz, wall_w, bridge_w) = compute_tile_metrics(pitch, interactive);
    let tile_cr = CornerRadius::same(if interactive { 3 } else { 1 });
    let wall_cr = CornerRadius::same(if interactive { 4 } else { 2 });

    // Clipped painter for zoomed/panned map content
    let cp = ui.painter_at(rect.shrink(1.5));

    // Layer 1: Subtle pitch-aligned cartographic grid (interactive only)
    if interactive {
        paint_cartographic_grid(&cp, rect.shrink(1.5), origin_x, origin_y, pitch);
    }

    let has_exit_data = visible_tiles.iter().any(|t| t.has_any_exit());
    let corridor_pairs = if has_exit_data {
        collect_corridor_pairs(&visible_tiles)
    } else {
        Vec::new()
    };
    let max_ortho_dist = step * 2;
    let half_b = bridge_w * 0.5;
    let half_bw = half_b + wall_w;

    // ── Layer 2A: Drop Shadow + Architectural Wall Casing ───────────────────
    let shadow_off = Vec2::new(0.0, if interactive { 1.8 } else { 0.8 });

    if interactive {
        // Soft drop shadow under corridors & rooms
        for &(i, j) in &corridor_pairs {
            let a = visible_tiles[i];
            let b = visible_tiles[j];
            let pa = to_screen(a.x, a.y) + shadow_off;
            let pb = to_screen(b.x, b.y) + shadow_off;
            let dx = (a.x - b.x).abs();
            let dy = (a.y - b.y).abs();
            if dx <= max_ortho_dist && dy == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_bw, true), CornerRadius::ZERO, MAP_SHADOW);
            } else if dy <= max_ortho_dist && dx == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_bw, false), CornerRadius::ZERO, MAP_SHADOW);
            }
        }
        for &t in &visible_tiles {
            let pos = to_screen(t.x, t.y) + shadow_off;
            let wr = Rect::from_center_size(pos, Vec2::splat(tile_sz + wall_w * 2.0));
            cp.rect_filled(wr, wall_cr, MAP_SHADOW);
        }
    }

    // Outer stone wall casing for corridors
    if has_exit_data {
        for &(i, j) in &corridor_pairs {
            let a = visible_tiles[i];
            let b = visible_tiles[j];
            let pa = to_screen(a.x, a.y);
            let pb = to_screen(b.x, b.y);
            let both_visited = a.visits > 0 && b.visits > 0;
            let wcol = if both_visited || !interactive {
                WALL_VISITED
            } else {
                WALL_UNVISITED
            };
            let dx = (a.x - b.x).abs();
            let dy = (a.y - b.y).abs();
            if dx <= max_ortho_dist && dy == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_bw, true), CornerRadius::ZERO, wcol);
            } else if dy <= max_ortho_dist && dx == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_bw, false), CornerRadius::ZERO, wcol);
            } else if dx <= max_ortho_dist && dy <= max_ortho_dist {
                cp.line_segment([pa, pb], Stroke::new((bridge_w * 0.65 + wall_w * 2.0).max(2.0), wcol));
            }
        }
    } else if visible_tiles.len() <= 300 {
        // Offline fallback before first attach populates exits
        let link_col = Color32::from_rgba_unmultiplied(0x47, 0x52, 0x6A, if interactive { 125 } else { 90 });
        for i in 0..visible_tiles.len() {
            let a = visible_tiles[i];
            let pa = to_screen(a.x, a.y);
            for &b in visible_tiles.iter().skip(i + 1) {
                let dx = (a.x - b.x).abs();
                let dy = (a.y - b.y).abs();
                if (dx == step && dy == 0) || (dy == step && dx == 0) {
                    let pb = to_screen(b.x, b.y);
                    cp.line_segment(
                        [pa, pb],
                        Stroke::new(if interactive { 1.8_f32 } else { 1.0_f32 }, link_col),
                    );
                }
            }
        }
    }

    // Outer stone wall casing for rooms
    for &t in &visible_tiles {
        let pos = to_screen(t.x, t.y);
        let wcol = if t.visits > 0 || !interactive {
            WALL_VISITED
        } else {
            WALL_UNVISITED
        };
        let wr = Rect::from_center_size(pos, Vec2::splat(tile_sz + wall_w * 2.0));
        cp.rect_filled(wr, wall_cr, wcol);
    }

    // ── Layer 2B: Carved Corridor Floors (opens doorways through walls) ─────
    if has_exit_data {
        for &(i, j) in &corridor_pairs {
            let a = visible_tiles[i];
            let b = visible_tiles[j];
            let pa = to_screen(a.x, a.y);
            let pb = to_screen(b.x, b.y);
            let both_visited = a.visits > 0 && b.visits > 0;
            let fcol = if both_visited {
                CORRIDOR_VISITED
            } else {
                CORRIDOR_UNVISITED
            };
            let dx = (a.x - b.x).abs();
            let dy = (a.y - b.y).abs();
            if dx <= max_ortho_dist && dy == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_b, true), CornerRadius::ZERO, fcol);
            } else if dy <= max_ortho_dist && dx == 0 {
                cp.rect_filled(corridor_rect(pa, pb, half_b, false), CornerRadius::ZERO, fcol);
            } else if dx <= max_ortho_dist && dy <= max_ortho_dist {
                cp.line_segment([pa, pb], Stroke::new((bridge_w * 0.6).max(1.2), fcol));
            }
        }

        // Layer 3: Cross-region / border gateway chevrons (interactive mode)
        if interactive {
            let id_to_idx: HashMap<i32, usize> = visible_tiles
                .iter()
                .enumerate()
                .map(|(i, t)| (t.location_id, i))
                .collect();
            let stub_dist = tile_sz * 0.5 + wall_w + (pitch - tile_sz).clamp(4.0, 12.0) * 0.42;
            let chev_sz = (tile_sz * 0.22).clamp(2.4, 4.6);
            for t in &visible_tiles {
                let pa = to_screen(t.x, t.y);
                for (nb_id, ddx, ddy) in [
                    (t.exit_n, 0.0_f32, -1.0_f32),
                    (t.exit_s, 0.0_f32, 1.0_f32),
                    (t.exit_w, -1.0_f32, 0.0_f32),
                    (t.exit_e, 1.0_f32, 0.0_f32),
                ] {
                    if nb_id > 0 && !id_to_idx.contains_key(&nb_id) {
                        let tip = Pos2::new(pa.x + ddx * stub_dist, pa.y + ddy * stub_dist);
                        let base_c = Pos2::new(
                            tip.x - ddx * chev_sz * 1.15,
                            tip.y - ddy * chev_sz * 1.15,
                        );
                        let perp = Vec2::new(-ddy, ddx) * chev_sz;
                        let tri = vec![tip, base_c + perp, base_c - perp];
                        cp.add(Shape::convex_polygon(
                            tri,
                            TEAL.gamma_multiply(0.85),
                            Stroke::NONE,
                        ));
                    }
                }
            }
        }
    }

    // Hit-test hovered tile (ignoring HUD control bar)
    let hover_pos = resp
        .as_ref()
        .and_then(|r| r.hover_pos())
        .filter(|hp| !ctrl_rect.contains(*hp));
    let mut hovered_idx: Option<usize> = None;

    if let Some(hp) = hover_pos {
        let hit_r = (tile_sz * 0.65 + 4.5).powi(2);
        let mut best_dist = hit_r;
        for (idx, &t) in visible_tiles.iter().enumerate() {
            let pos = to_screen(t.x, t.y);
            let d2 = pos.distance_sq(hp);
            if d2 <= best_dist {
                best_dist = d2;
                hovered_idx = Some(idx);
            }
        }
    }

    // ── Layer 4: Chamber Floors, Bevels, Mob Diamonds & POI Plaques ─────────
    for (idx, &t) in visible_tiles.iter().enumerate() {
        let pos = to_screen(t.x, t.y);
        let is_cur = cur_idx == Some(idx);
        let is_hl = highlight_tiles.contains(&t.location_id);
        let has_mobs = territory.tile_mobs.contains_key(&t.location_id);
        let has_shop = territory.tile_shops.contains_key(&t.location_id);
        let marker = TileMarker::classify(t, has_shop);
        let is_hov = hovered_idx == Some(idx);
        let visited = t.visits > 0;

        let sz = if is_cur || is_hl || is_hov {
            tile_sz + 1.0
        } else {
            tile_sz
        };
        let tr = Rect::from_center_size(pos, Vec2::splat(sz));

        let base_fill = if is_cur {
            mix(CHAMBER_VISITED, TEAL, 0.38)
        } else if is_hl {
            mix(CHAMBER_VISITED, GOLD, 0.48)
        } else if visited {
            CHAMBER_VISITED
        } else {
            CHAMBER_UNVISITED
        };

        // Soft outer aura for player, hovered mob spawn, or hovered tile
        if is_hl {
            cp.rect_filled(tr.expand(3.0), CornerRadius::same(5), GOLD.gamma_multiply(0.24));
        } else if is_cur {
            cp.rect_filled(tr.expand(3.5), CornerRadius::same(5), TEAL.gamma_multiply(0.24));
        }

        if let Some(mk) = marker {
            let mcol = mk.color();
            if interactive && sz >= 11.0 {
                // Framed architectural POI plaque
                let bg = if is_cur {
                    mix(Color32::from_rgb(0x0D, 0x11, 0x1A), TEAL, 0.30)
                } else {
                    mix(Color32::from_rgb(0x10, 0x14, 0x1F), mcol, 0.14)
                };
                cp.rect_filled(tr, tile_cr, bg);
                // Subtle top-edge sheen
                cp.line_segment(
                    [
                        Pos2::new(tr.left() + 2.0, tr.top() + 1.0),
                        Pos2::new(tr.right() - 2.0, tr.top() + 1.0),
                    ],
                    Stroke::new(1.0_f32, mcol.gamma_multiply(0.35)),
                );
                cp.rect_stroke(
                    tr,
                    tile_cr,
                    Stroke::new(
                        if is_cur { 1.6_f32 } else { 1.2_f32 },
                        if is_cur { TEAL } else { mcol.gamma_multiply(0.85) },
                    ),
                    StrokeKind::Inside,
                );
                let icon_sz = (sz * 0.68).clamp(8.5, 17.5);
                cp.text(
                    pos,
                    Align2::CENTER_CENTER,
                    mk.icon(),
                    FontId::proportional(icon_sz),
                    mcol,
                );
            } else {
                cp.rect_filled(tr, tile_cr, if is_cur { TEAL } else { mcol });
            }
        } else {
            cp.rect_filled(tr, tile_cr, base_fill);

            if is_hl {
                cp.rect_stroke(tr, tile_cr, Stroke::new(1.4_f32, GOLD), StrokeKind::Inside);
            } else if has_mobs && !is_cur {
                if interactive && sz >= 7.5 {
                    let r = (sz * 0.24).clamp(2.2, 4.8);
                    paint_diamond(
                        &cp,
                        pos,
                        r,
                        AMBER,
                        Stroke::new(1.0_f32, Color32::from_rgb(0x18, 0x12, 0x0C)),
                    );
                } else {
                    cp.rect_filled(tr, tile_cr, mix(base_fill, AMBER, 0.55));
                }
            }
        }

        if is_hov {
            cp.rect_stroke(
                tr.expand(1.2),
                CornerRadius::same(4),
                Stroke::new(1.5_f32, TEXT),
                StrokeKind::Outside,
            );
        }
    }

    // ── Layer 5: Active Game Auto-Walk Path & Hover Route Preview ───────────
    let mut path_intersects = false;
    if active_path.len() >= 2 {
        let vis_pos: HashMap<i32, Pos2> = visible_tiles
            .iter()
            .map(|t| (t.location_id, to_screen(t.x, t.y)))
            .collect();
        path_intersects = active_path.iter().any(|lid| vis_pos.contains_key(lid));
        let goal_id = *active_path.last().unwrap();

        // Connecting segments for consecutive path tiles on this floor
        let glow_w = if interactive { 5.5_f32 } else { 2.4_f32 };
        let line_w = if interactive { 2.2_f32 } else { 1.2_f32 };
        for w in active_path.windows(2) {
            if let (Some(&a), Some(&b)) = (vis_pos.get(&w[0]), vis_pos.get(&w[1])) {
                cp.line_segment([a, b], Stroke::new(glow_w, RED.gamma_multiply(0.28)));
                cp.line_segment([a, b], Stroke::new(line_w, RED.gamma_multiply(0.92)));
            }
        }

        // Red path beads on remaining tiles (skipping index 0, the player's current tile)
        let bead_r = if interactive {
            (tile_sz * 0.23).clamp(2.6, 5.4)
        } else {
            (tile_sz * 0.34).clamp(1.3, 2.4)
        };
        for &lid in active_path.iter().skip(1) {
            let Some(&pt) = vis_pos.get(&lid) else {
                continue;
            };
            if lid == goal_id && interactive {
                let ring_r = (tile_sz * 0.38).clamp(4.4, 8.8);
                cp.circle_stroke(pt, ring_r, Stroke::new(1.8_f32, GOLD));
                cp.circle_filled(pt, bead_r + 0.6, RED);
                cp.circle_filled(
                    Pos2::new(pt.x - bead_r * 0.3, pt.y - bead_r * 0.3),
                    (bead_r * 0.32).max(0.9),
                    Color32::from_rgba_premultiplied(255, 220, 220, 210),
                );
            } else if interactive {
                cp.circle_filled(pt, bead_r + 1.0, Color32::from_rgba_premultiplied(12, 6, 8, 200));
                cp.circle_filled(pt, bead_r, RED);
                cp.circle_filled(
                    Pos2::new(pt.x - bead_r * 0.3, pt.y - bead_r * 0.3),
                    (bead_r * 0.3).max(0.8),
                    Color32::from_rgba_premultiplied(255, 210, 210, 190),
                );
            } else {
                cp.circle_filled(pt, bead_r, RED);
            }
        }
    }

    let hover_path = if interactive && has_exit_data {
        match (cur_idx, hovered_idx) {
            (Some(s), Some(g)) if s != g => find_shortest_path(&visible_tiles, s, g),
            _ => None,
        }
    } else {
        None
    };
    if let Some(ref path) = hover_path {
        let pts: Vec<Pos2> = path
            .iter()
            .map(|&i| to_screen(visible_tiles[i].x, visible_tiles[i].y))
            .collect();
        for w in pts.windows(2) {
            cp.line_segment([w[0], w[1]], Stroke::new(5.5_f32, TEAL.gamma_multiply(0.22)));
            cp.line_segment([w[0], w[1]], Stroke::new(2.2_f32, TEAL));
        }
        // Subtle waypoint dots along intermediate steps
        for pt in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
            cp.circle_filled(*pt, 1.8, Color32::WHITE);
        }
        if let Some(&last) = pts.last() {
            cp.circle_stroke(last, (tile_sz * 0.34).clamp(4.0, 8.0), Stroke::new(1.6_f32, GOLD));
            cp.circle_filled(last, 2.8, TEAL);
        }
    }

    // ── Layer 6: Luminous Player Beacon ─────────────────────────────────────
    if let Some(ci) = cur_idx {
        let pt = visible_tiles[ci];
        let pos = to_screen(pt.x, pt.y);
        let tr = Rect::from_center_size(pos, Vec2::splat(tile_sz + 1.0));
        if interactive {
            cp.rect_stroke(tr, tile_cr, Stroke::new(1.7_f32, TEAL), StrokeKind::Inside);
            let ring_r = (tile_sz * 0.36).clamp(3.8, 9.0);
            cp.circle_stroke(pos, ring_r, Stroke::new(1.3_f32, TEAL.gamma_multiply(0.75)));
            let core_r = (tile_sz * 0.22).clamp(2.4, 5.2);
            paint_diamond(
                &cp,
                pos,
                core_r,
                Color32::WHITE,
                Stroke::new(1.0_f32, Color32::from_rgb(0x0B, 0x1A, 0x1C)),
            );
        } else {
            cp.circle_filled(pos, (tile_sz * 0.55).clamp(2.2, 3.6), TEAL);
        }
    }

    // ── Layer 7: Floating Glass HUD & Compass (Interactive Mode) ────────────
    if interactive {
        paint_compass_mark(p, rect);

        // Top-left live status pill (hovered tile or floor summary)
        let status_text = if let Some(idx) = hovered_idx {
            let t = visible_tiles[idx];
            if let Some(ref path) = hover_path {
                let steps = path.len().saturating_sub(1);
                format!(
                    "{}  #{}  -  {} {}",
                    t.location_name,
                    t.location_id,
                    steps,
                    if steps == 1 { "step" } else { "steps" }
                )
            } else {
                format!("{}  #{}", t.location_name, t.location_id)
            }
        } else if path_intersects {
            let rem = active_path.len() - 1;
            let dest_id = *active_path.last().unwrap();
            if let Some(z) = active_z {
                format!(
                    "L{}  -  Path: {} {} -> #{}",
                    z,
                    rem,
                    if rem == 1 { "step" } else { "steps" },
                    dest_id
                )
            } else {
                format!(
                    "Path: {} {} -> #{}",
                    rem,
                    if rem == 1 { "step" } else { "steps" },
                    dest_id
                )
            }
        } else if let Some(z) = active_z {
            format!("L{}  -  {} tiles", z, visible_tiles.len())
        } else {
            format!("{} tiles", visible_tiles.len())
        };
        let max_status_w = (ctrl_rect.left() - rect.left() - 18.0).max(0.0);
        if max_status_w >= 64.0 {
            let status_col = if hovered_idx.is_some() { TEXT } else { TEXT_DIM };
            let galley = p.layout_no_wrap(status_text, FontId::proportional(10.5), status_col);
            let pill_w = (galley.size().x + 14.0).min(max_status_w);
            let pill_r = Rect::from_min_size(
                Pos2::new(rect.left() + 7.0, rect.top() + 7.0),
                Vec2::new(pill_w, ctrl_h),
            );
            p.rect_filled(pill_r, CornerRadius::same(6), HUD_GLASS);
            p.rect_stroke(
                pill_r,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, BORDER_HI),
                StrokeKind::Inside,
            );
            let clipped = ui.painter_at(pill_r.shrink2(Vec2::new(6.0, 2.0)));
            clipped.galley(
                Pos2::new(
                    pill_r.left() + 7.0,
                    pill_r.center().y - galley.size().y * 0.5,
                ),
                galley,
                status_col,
            );
        }

        // Top-right glass control bar: [Center?] [-] [Fit/%] [+]
        p.rect_filled(ctrl_rect, CornerRadius::same(6), HUD_GLASS);
        p.rect_stroke(
            ctrl_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, BORDER_HI),
            StrokeKind::Inside,
        );

        let raw_hover = resp.as_ref().and_then(|r| r.hover_pos());
        let zoom_lbl = if (view.zoom - 1.0).abs() < 0.05 && view.pan.length_sq() < 4.0 {
            "Fit".to_string()
        } else {
            format!("{}%", (view.zoom * 100.0).round() as i32)
        };

        let mut x = ctrl_rect.left();
        if has_center_btn {
            let cr_btn = Rect::from_min_size(Pos2::new(x, ctrl_rect.top()), Vec2::new(btn_w, ctrl_h));
            let hov = raw_hover.map(|hp| cr_btn.contains(hp)).unwrap_or(false);
            if hov {
                p.rect_filled(cr_btn.shrink(1.5), CornerRadius::same(4), tint(TEAL, 0.22));
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            p.text(
                cr_btn.center(),
                Align2::CENTER_CENTER,
                icons::CROSSHAIR_SIMPLE,
                FontId::proportional(12.5),
                if hov { TEAL } else { mix(TEAL, TEXT_DIM, 0.45) },
            );
            // Subtle divider
            let div_x = x + btn_w + 1.5;
            p.line_segment(
                [
                    Pos2::new(div_x, ctrl_rect.top() + 4.0),
                    Pos2::new(div_x, ctrl_rect.bottom() - 4.0),
                ],
                Stroke::new(1.0_f32, BORDER),
            );
            x += btn_w + 4.0;
        }

        let btns: [(&str, f32, bool); 3] = [
            (icons::MINUS, btn_w, true),
            (zoom_lbl.as_str(), fit_w, false),
            (icons::PLUS, btn_w, true),
        ];
        for (lbl, bw, is_icon) in btns {
            let br = Rect::from_min_size(Pos2::new(x, ctrl_rect.top()), Vec2::new(bw, ctrl_h));
            let hov = raw_hover.map(|hp| br.contains(hp)).unwrap_or(false);
            if hov {
                p.rect_filled(br.shrink(1.5), CornerRadius::same(4), SURFACE_HI);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let font = if is_icon {
                FontId::proportional(11.5)
            } else {
                FontId::monospace(9.5)
            };
            p.text(
                br.center(),
                Align2::CENTER_CENTER,
                lbl,
                font,
                if hov { TEXT } else { TEXT_DIM },
            );
            x += bw;
        }
    }

    // Hover tooltip & click-to-travel
    if interactive {
        if let Some(ref r) = resp {
            if let Some(idx) = hovered_idx {
                let t = visible_tiles[idx];
                if !r.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let has_shop = territory.tile_shops.contains_key(&t.location_id);
                let marker = TileMarker::classify(t, has_shop);
                let mobs_here = territory
                    .tile_mobs
                    .get(&t.location_id)
                    .map(|v| v.join(", "))
                    .unwrap_or_default();
                let shops_here = territory
                    .tile_shops
                    .get(&t.location_id)
                    .map(|v| v.join(", "))
                    .unwrap_or_default();
                let coords = if multi_level {
                    format!("({}, {}, L{})", t.x, t.y, t.z)
                } else {
                    format!("({}, {})", t.x, t.y)
                };
                let mut tip = if let Some(mk) = marker {
                    format!(
                        "#{}  {}  [{}]\nCoords: {}  |  {} visits",
                        t.location_id,
                        t.location_name,
                        mk.label(),
                        coords,
                        t.visits
                    )
                } else {
                    format!(
                        "#{}  {}\nCoords: {}  |  {} visits",
                        t.location_id, t.location_name, coords, t.visits
                    )
                };
                if let Some(ref path) = hover_path {
                    let steps = path.len().saturating_sub(1);
                    tip.push_str(&format!(
                        "\nWalkable path: {} step{}",
                        steps,
                        if steps == 1 { "" } else { "s" }
                    ));
                }
                if !shops_here.is_empty() {
                    tip.push_str(&format!("\nScanned shops: {shops_here}"));
                }
                if !mobs_here.is_empty() {
                    tip.push_str(&format!("\nMobs: {mobs_here}"));
                }
                if t.has_any_exit() {
                    let mut dirs = Vec::new();
                    if t.exit_n > 0 {
                        dirs.push("N");
                    }
                    if t.exit_s > 0 {
                        dirs.push("S");
                    }
                    if t.exit_w > 0 {
                        dirs.push("W");
                    }
                    if t.exit_e > 0 {
                        dirs.push("E");
                    }
                    if t.exit_up > 0 {
                        dirs.push("Up");
                    }
                    if t.exit_down > 0 {
                        dirs.push("Down");
                    }
                    if !dirs.is_empty() {
                        tip.push_str(&format!("\nExits: {}", dirs.join(", ")));
                    }
                    if t.exit_up > 0 {
                        tip.push_str(&format!(
                            "\nUp: {}",
                            format_exit_dest(territory, t.exit_up)
                        ));
                    }
                    if t.exit_down > 0 {
                        tip.push_str(&format!(
                            "\nDown: {}",
                            format_exit_dest(territory, t.exit_down)
                        ));
                    }
                    for (lbl, nb_id) in [
                        ("North", t.exit_n),
                        ("South", t.exit_s),
                        ("West", t.exit_w),
                        ("East", t.exit_e),
                    ] {
                        if nb_id > 0 && territory.exit_targets.contains_key(&nb_id) {
                            tip.push_str(&format!(
                                "\n{lbl}: {}",
                                format_exit_dest(territory, nb_id)
                            ));
                        }
                    }
                }
                let has_up = t.exit_up > 0;
                let has_down = t.exit_down > 0;
                let on_tile = t.location_id == current_loc_id;
                if has_up && !has_down {
                    let dest = format_exit_dest(territory, t.exit_up);
                    if on_tile {
                        tip.push_str(&format!("\nClick to go Up -> {dest}"));
                    } else {
                        tip.push_str(&format!(
                            "\nClick to go Up -> {dest}  |  Shift+Click to stop on tile"
                        ));
                    }
                } else if has_down && !has_up {
                    let dest = format_exit_dest(territory, t.exit_down);
                    if on_tile {
                        tip.push_str(&format!("\nClick to go Down -> {dest}"));
                    } else {
                        tip.push_str(&format!(
                            "\nClick to go Down -> {dest}  |  Shift+Click to stop on tile"
                        ));
                    }
                } else if has_up && has_down {
                    if on_tile {
                        tip.push_str("\nClick or Right-click to choose Up / Down");
                    } else {
                        tip.push_str("\nClick to walk here  |  Right-click to go Up / Down");
                    }
                } else {
                    tip.push_str("\nClick to travel  |  Scroll to zoom  |  Drag to pan");
                }
                r.clone().on_hover_text(tip);

                if r.clicked() && !ctrl_clicked {
                    let shift = ui.input(|i| i.modifiers.shift);
                    match resolve_stair_click(t, current_loc_id, shift) {
                        StairClickResult::GoThrough(dest_id) => {
                            return Some((dest_id, format_exit_dest(territory, dest_id)));
                        }
                        StairClickResult::WalkToTile(tid) => {
                            return Some((tid, t.location_name.clone()));
                        }
                        StairClickResult::ChooseDual => {
                            // Store dual-stair popup target on this map's temp data
                            let popup_id = map_id.with("stair_menu");
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(popup_id, (t.location_id, t.exit_up, t.exit_down, r.interact_pointer_pos().unwrap_or(rect.center())));
                            });
                        }
                    }
                }
                if r.secondary_clicked() && (has_up || has_down) {
                    let popup_id = map_id.with("stair_menu");
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(popup_id, (t.location_id, t.exit_up, t.exit_down, r.interact_pointer_pos().unwrap_or(rect.center())));
                    });
                }
            }
        }

        // Inline stair choice popup (for dual-stair tiles or right-clicked stair tiles)
        let popup_id = map_id.with("stair_menu");
        if let Some((tile_id, exit_up, exit_down, anchor)) =
            ui.ctx().data(|d| d.get_temp::<(i32, i32, i32, Pos2)>(popup_id))
        {
            let mut chosen: Option<(i32, String)> = None;
            let mut close_menu = false;
            let area_resp = egui::Area::new(popup_id.with("area"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor + Vec2::new(4.0, 4.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(SURFACE_HI)
                        .stroke(Stroke::new(1.0_f32, BORDER_HI))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_min_width(140.0);
                            if exit_up > 0 {
                                let dest = format_exit_dest(territory, exit_up);
                                if ui
                                    .button(
                                        RichText::new(format!("{} Go Up -> {}", icons::ARROW_UP, dest))
                                            .size(11.5)
                                            .color(GREEN),
                                    )
                                    .clicked()
                                {
                                    chosen = Some((exit_up, dest));
                                    close_menu = true;
                                }
                            }
                            if exit_down > 0 {
                                let dest = format_exit_dest(territory, exit_down);
                                if ui
                                    .button(
                                        RichText::new(format!("{} Go Down -> {}", icons::ARROW_DOWN, dest))
                                            .size(11.5)
                                            .color(GREEN),
                                    )
                                    .clicked()
                                {
                                    chosen = Some((exit_down, dest));
                                    close_menu = true;
                                }
                            }
                            if tile_id != current_loc_id {
                                if ui
                                    .button(
                                        RichText::new(format!("Walk to tile #{tile_id}"))
                                            .size(11.5)
                                            .color(TEXT_DIM),
                                    )
                                    .clicked()
                                {
                                    let tname = visible_tiles
                                        .iter()
                                        .find(|t| t.location_id == tile_id)
                                        .map(|t| t.location_name.clone())
                                        .unwrap_or_else(|| format!("#{tile_id}"));
                                    chosen = Some((tile_id, tname));
                                    close_menu = true;
                                }
                            }
                        });
                });
            if ui.input(|i| i.key_pressed(egui::Key::Escape))
                || (ui.input(|i| i.pointer.any_pressed())
                    && !area_resp.response.contains_pointer()
                    && resp.as_ref().map(|r| !r.clicked() && !r.secondary_clicked()).unwrap_or(true))
            {
                close_menu = true;
            }
            if close_menu {
                ui.ctx().data_mut(|d| d.remove::<(i32, i32, i32, Pos2)>(popup_id));
            }
            if chosen.is_some() {
                return chosen;
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corridor_pairs_respect_walls_and_exits() {
        // 2x2 grid: A(0,0) connects East to B(1,0) and South to C(0,1).
        // D(1,1) is adjacent to both B and C, but has NO exit to B (wall between B and D)
        // and only connects West to C.
        let a = TrackedLocation {
            location_id: 1,
            x: 0,
            y: 0,
            exit_e: 2,
            exit_s: 3,
            ..Default::default()
        };
        let b = TrackedLocation {
            location_id: 2,
            x: 1,
            y: 0,
            exit_w: 1,
            ..Default::default()
        };
        let c = TrackedLocation {
            location_id: 3,
            x: 0,
            y: 1,
            exit_n: 1,
            exit_e: 4,
            ..Default::default()
        };
        let d = TrackedLocation {
            location_id: 4,
            x: 1,
            y: 1,
            exit_w: 3,
            exit_down: 99,
            ..Default::default()
        };
        let tiles = vec![&a, &b, &c, &d];
        let mut pairs = collect_corridor_pairs(&tiles);
        pairs.sort();
        // (0,1)=A-B, (0,2)=A-C, (2,3)=C-D; NO (1,3)=B-D because there is a wall!
        assert_eq!(pairs, vec![(0, 1), (0, 2), (2, 3)]);
        assert_eq!(TileMarker::classify(&d, false), Some(TileMarker::StairsDown));
        // Shortest path from B(1) to D(3) must go around the wall: B -> A -> C -> D
        assert_eq!(find_shortest_path(&tiles, 1, 3), Some(vec![1, 0, 2, 3]));
    }

    #[test]
    fn center_on_tile_places_target_at_viewport_center() {
        let mut view = MapViewState::default();
        view.center_on_tile(8, 2, 0, 0, 10.0, 10.0, 20.0);
        assert!(view.zoom >= 1.35);
        let cell = 20.0 * view.zoom;
        let map_w = 10.0 * cell;
        let map_h = 10.0 * cell;
        // Origin relative to inner.center():
        let tile_offset_x = (-map_w * 0.5 + view.pan.x) + 8.0 * cell;
        let tile_offset_y = (-map_h * 0.5 + view.pan.y) + 2.0 * cell;
        assert!(tile_offset_x.abs() < 1e-3);
        assert!(tile_offset_y.abs() < 1e-3);
    }

    #[test]
    fn tile_metrics_preserve_wall_gap_and_doorway_pinch() {
        let (tile_sz, wall_w, bridge_w) = compute_tile_metrics(24.0, true);
        assert!(tile_sz < 24.0 - 4.0);
        assert!(wall_w >= 1.1 && wall_w <= 2.2);
        assert!(bridge_w < tile_sz);
    }

    #[test]
    fn stair_click_resolution() {
        let up_only = TrackedLocation {
            location_id: 10,
            exit_up: 20,
            ..Default::default()
        };
        let down_only = TrackedLocation {
            location_id: 11,
            exit_down: 30,
            ..Default::default()
        };
        let both = TrackedLocation {
            location_id: 12,
            exit_up: 20,
            exit_down: 30,
            ..Default::default()
        };
        let plain = TrackedLocation {
            location_id: 13,
            ..Default::default()
        };

        assert_eq!(TileMarker::classify(&both, false), Some(TileMarker::StairsBoth));
        // Remote single-stair click goes straight through; Shift+Click stops on tile
        assert_eq!(resolve_stair_click(&up_only, 99, false), StairClickResult::GoThrough(20));
        assert_eq!(resolve_stair_click(&up_only, 99, true), StairClickResult::WalkToTile(10));
        assert_eq!(resolve_stair_click(&down_only, 99, false), StairClickResult::GoThrough(30));
        assert_eq!(resolve_stair_click(&down_only, 99, true), StairClickResult::WalkToTile(11));
        // Standing on single-stair tile always goes through
        assert_eq!(resolve_stair_click(&up_only, 10, true), StairClickResult::GoThrough(20));
        // Dual-stair tile walks when remote, opens menu when standing on it
        assert_eq!(resolve_stair_click(&both, 99, false), StairClickResult::WalkToTile(12));
        assert_eq!(resolve_stair_click(&both, 12, false), StairClickResult::ChooseDual);
        // Plain tile always walks to tile
        assert_eq!(resolve_stair_click(&plain, 99, false), StairClickResult::WalkToTile(13));
    }
}
