//! Hierarchical Guild Tree & Guild Rewards Viewer (Stats -> Guilds sub-tab).

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::state::UiAction;
use crate::db::CachedGuild;
use crate::reader::{GameSnapshot, GuildKind, GuildTreeNode};
use crate::skills_db::lookup_skill;
use crate::ui::icons;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum GuildCategoryFilter {
    #[default]
    Regular,
    Cult,
    Order,
}

impl GuildCategoryFilter {
    pub fn kind(self) -> GuildKind {
        match self {
            GuildCategoryFilter::Regular => GuildKind::Regular,
            GuildCategoryFilter::Cult => GuildKind::Cult,
            GuildCategoryFilter::Order => GuildKind::Order,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum GuildStatusFilter {
    #[default]
    All,
    Learned,
    Available,
    Locked,
}

impl GuildStatusFilter {
    pub const ALL: [GuildStatusFilter; 4] = [
        GuildStatusFilter::All,
        GuildStatusFilter::Learned,
        GuildStatusFilter::Available,
        GuildStatusFilter::Locked,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GuildStatusFilter::All => "All",
            GuildStatusFilter::Learned => "Learned",
            GuildStatusFilter::Available => "Available",
            GuildStatusFilter::Locked => "Locked",
        }
    }
}

#[derive(Default)]
pub struct GuildsUiState {
    pub category: GuildCategoryFilter,
    pub status_filter: GuildStatusFilter,
    pub search: String,
    pub selected_id: Option<i32>,
    /// Guild IDs explicitly collapsed by the user (nodes default to expanded).
    pub collapsed_ids: HashSet<i32>,
    /// Active paced sync of uncached Regular Guild descriptions from the live client.
    pub sync_active: bool,
    pub sync_last_sent: Option<Instant>,
    /// Last guild ID we requested live descriptions for.
    pub pending_fetch: Option<(i32, Instant)>,
}

/// Expand DarkSwords' short stat abbreviations (e.g. `STR`, `DAM`, `AC`) into full readable names.
/// Skill and spell names (e.g. `Sweeping Swing`, `Polearm Mastery`) are preserved as-is.
pub fn human_stat_name(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_uppercase().as_str() {
        "STR" => "Strength".into(),
        "DEX" => "Dexterity".into(),
        "CON" => "Constitution".into(),
        "INT" => "Intelligence".into(),
        "DAM" => "Damage".into(),
        "MIN.DAM" => "Min Damage".into(),
        "MAX.DAM" => "Max Damage".into(),
        "MDAM" | "MAGIC DAM" | "MAG.DAM" => "Magic Damage".into(),
        "HP" => "Health".into(),
        "MP" => "Mana".into(),
        "HP REGEN" => "Health Regen".into(),
        "MP REGEN" => "Mana Regen".into(),
        "AC" => "Armor Class".into(),
        "ABS" => "Absorption".into(),
        "CHTH" => "Hit Chance".into(),
        "CHTC" => "Cast Chance".into(),
        _ => trimmed.to_string(),
    }
}

/// Parse a single level description string (e.g. `"+ 1 STR  + 2 DAM"`) into
/// `(human_name, amount)` pairs.
pub fn parse_level_bonuses(line: &str) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return out;
    }
    for seg in trimmed.split('+') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let mut parts = seg.splitn(2, char::is_whitespace);
        let Some(num_str) = parts.next() else {
            continue;
        };
        let Ok(val) = num_str.trim().parse::<i32>() else {
            continue;
        };
        let Some(name_raw) = parts.next() else {
            continue;
        };
        let normalized = name_raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            continue;
        }
        out.push((human_stat_name(&normalized), val));
    }
    out
}

/// Parse DarkSwords guild level descriptions (e.g. `"+ 1 STR  + 1 DAM"`, `"+ 3 AC  + 1 Sweeping Swing"`)
/// into aggregated `(human_bonus_name, total_amount)` pairs in order of first appearance.
pub fn parse_guild_bonuses(descs: &[String]) -> Vec<(String, i32)> {
    let mut order: Vec<String> = Vec::new();
    let mut totals: HashMap<String, i32> = HashMap::new();

    for line in descs {
        for (name, val) in parse_level_bonuses(line) {
            if !totals.contains_key(&name) {
                order.push(name.clone());
            }
            *totals.entry(name).or_insert(0) += val;
        }
    }

    order
        .into_iter()
        .filter_map(|k| totals.get(&k).copied().map(|v| (k, v)))
        .collect()
}

/// Resolve the 15-level descriptions for a guild from live memory first, falling back to SQLite cache.
fn resolve_descs<'a>(
    node: &'a GuildTreeNode,
    catalog: &'a HashMap<i32, CachedGuild>,
) -> &'a [String] {
    if !node.level_descs.is_empty() {
        &node.level_descs
    } else if let Some(c) = catalog.get(&node.id) {
        &c.level_descs
    } else {
        &[]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodeStatus {
    Maxed,
    InProgress,
    Available,
    Locked,
}

fn node_status(node: &GuildTreeNode, by_id: &HashMap<i32, &GuildTreeNode>) -> NodeStatus {
    if node.level >= 15 {
        NodeStatus::Maxed
    } else if node.level > 0 {
        NodeStatus::InProgress
    } else {
        match node.parent_id.and_then(|pid| by_id.get(&pid)) {
            None => NodeStatus::Available,
            Some(parent) if parent.level >= 15 => NodeStatus::Available,
            Some(_) => NodeStatus::Locked,
        }
    }
}

fn matches_status(st: NodeStatus, filter: GuildStatusFilter) -> bool {
    match filter {
        GuildStatusFilter::All => true,
        GuildStatusFilter::Learned => matches!(st, NodeStatus::Maxed | NodeStatus::InProgress),
        GuildStatusFilter::Available => st == NodeStatus::Available,
        GuildStatusFilter::Locked => st == NodeStatus::Locked,
    }
}

/// Main entry point for the Stats -> Guilds sub-tab.
pub fn render_guilds_subtab(
    ui: &mut Ui,
    snap: &GameSnapshot,
    state: &mut GuildsUiState,
    catalog: &HashMap<i32, CachedGuild>,
    actions: &mut Vec<UiAction>,
    wide: bool,
) {
    let total_glvl: i32 = snap.guilds.iter().map(|g| g.level).sum();
    let maxed_count = snap.guilds.iter().filter(|g| g.level >= 15).count();

    // 1. Guild Progression & Stat Bonuses Summary Card
    card_titled(
        ui,
        "Guild Progression & Stat Bonuses",
        |ui| {
            pill(
                ui,
                format!("{total_glvl} / {} lv", snap.level.max(total_glvl)),
                GOLD,
            );
            pill(
                ui,
                format!("{maxed_count}/{} maxed", snap.guilds.len()),
                GREEN,
            );
        },
        |ui| {
            let s = &snap.stats;
            let find_guild_val = |name: &str, fallback: i32| -> i32 {
                s.table
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(name))
                    .map(|e| e.row.guild)
                    .unwrap_or(fallback)
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(18.0, 6.0);
                for (lbl, val, col) in [
                    ("CON", s.con.guild, theme::stat_color("CON")),
                    ("STR", s.str_stat.guild, theme::stat_color("STR")),
                    ("DEX", s.dex.guild, theme::stat_color("DEX")),
                    ("INT", s.int_stat.guild, theme::stat_color("INT")),
                    ("DAM", find_guild_val("MIN.DAM", s.dam_guild), GOLD),
                    ("CHTH", find_guild_val("CHTH", s.chth_guild), AMBER),
                    ("AC", find_guild_val("AC", s.ac_guild), GREEN),
                    ("HP", find_guild_val("HP", 0), RED),
                    ("MP", find_guild_val("MP", 0), BLUE),
                ] {
                    if val != 0 {
                        stat_tile(ui, lbl, format!("+{val}"), col);
                    }
                }
            });
        },
    );

    if snap.guild_tree.is_empty() {
        card(ui, |ui| {
            empty_state(
                ui,
                icons::BOOK_OPEN,
                "No guild tree loaded",
                "Guilds from DarkSwords' TGuildTreeForm will appear here automatically once connected.",
            );
        });
        return;
    }

    // Index all nodes by ID and group children by parent_id
    let by_id: HashMap<i32, &GuildTreeNode> = snap.guild_tree.iter().map(|g| (g.id, g)).collect();

    let reg_total = snap
        .guild_tree
        .iter()
        .filter(|g| g.kind == GuildKind::Regular)
        .count();
    let cult_total = snap
        .guild_tree
        .iter()
        .filter(|g| g.kind == GuildKind::Cult)
        .count();
    let order_total = snap
        .guild_tree
        .iter()
        .filter(|g| g.kind == GuildKind::Order)
        .count();

    let reg_cached = snap
        .guild_tree
        .iter()
        .filter(|g| g.kind == GuildKind::Regular && !resolve_descs(g, catalog).is_empty())
        .count();

    // 2. Category, Status Filter & Search Toolbar
    egui::Frame::NONE
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

                // Category pills
                let cat_btn = |ui: &mut Ui, label: String, selected: bool| -> bool {
                    let fill = if selected { SURFACE_SEL } else { SURFACE_HI };
                    let stroke = Stroke::new(1.0_f32, if selected { GOLD } else { BORDER });
                    let fg = if selected { GOLD } else { TEXT_DIM };
                    ui.add(
                        egui::Button::new(RichText::new(label).size(11.5).strong().color(fg))
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(0.0, 24.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                };

                if cat_btn(
                    ui,
                    format!("Guild Tree ({reg_total})"),
                    state.category == GuildCategoryFilter::Regular,
                ) {
                    state.category = GuildCategoryFilter::Regular;
                }
                if cult_total > 0
                    && cat_btn(
                        ui,
                        format!("Cults ({cult_total})"),
                        state.category == GuildCategoryFilter::Cult,
                    )
                {
                    state.category = GuildCategoryFilter::Cult;
                }
                if order_total > 0
                    && cat_btn(
                        ui,
                        format!("Orders ({order_total})"),
                        state.category == GuildCategoryFilter::Order,
                    )
                {
                    state.category = GuildCategoryFilter::Order;
                }

                ui.separator();

                // Status filter chips
                for st in GuildStatusFilter::ALL {
                    let sel = state.status_filter == st;
                    let fill = if sel { tint(BLUE, 0.22) } else { SURFACE_HI };
                    let stroke = Stroke::new(1.0_f32, if sel { BLUE } else { BORDER });
                    let fg = if sel { BLUE } else { TEXT_DIM };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(st.label()).size(11.0).strong().color(fg),
                            )
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(12))
                            .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.status_filter = st;
                    }
                }

                ui.separator();

                // Search box (matches guild name OR cached level bonus text)
                ui.add(
                    egui::TextEdit::singleline(&mut state.search)
                        .hint_text("Search guild or bonus (e.g. STR, AC, Polearm)...")
                        .desired_width(210.0),
                );
                if !state.search.is_empty() && ghost_button(ui, icons::X, TEXT_DIM).clicked() {
                    state.search.clear();
                }

                // Right-aligned tree controls & Sync All
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if state.category == GuildCategoryFilter::Regular && reg_total > 0 {
                        if state.sync_active {
                            if ghost_button(
                                ui,
                                format!("{} Stop ({reg_cached}/{reg_total})", icons::X),
                                AMBER,
                            )
                            .clicked()
                            {
                                state.sync_active = false;
                            }
                        } else if reg_cached < reg_total {
                            if ghost_button(
                                ui,
                                format!(
                                    "{} Sync All ({reg_cached}/{reg_total})",
                                    icons::ARROWS_CLOCKWISE
                                ),
                                TEAL,
                            )
                            .on_hover_text(
                                "Silently fetch 15-level descriptions for all uncached guilds from DarkSwords and save them locally.",
                            )
                            .clicked()
                            {
                                state.sync_active = true;
                                state.sync_last_sent = None;
                            }
                        } else {
                            pill(ui, format!("{} {reg_cached}/{reg_total} cached", icons::CHECK), GREEN);
                        }

                        if ghost_button(ui, "Collapse", TEXT_DIM).clicked() {
                            for g in snap.guild_tree.iter() {
                                if g.kind == GuildKind::Regular {
                                    state.collapsed_ids.insert(g.id);
                                }
                            }
                        }
                        if ghost_button(ui, "Expand", TEXT_DIM).clicked() {
                            state.collapsed_ids.clear();
                        }
                    }
                });
            });
        });

    // Filter nodes for the active category
    let active_kind = state.category.kind();
    let cat_nodes: Vec<&GuildTreeNode> = snap
        .guild_tree
        .iter()
        .filter(|g| g.kind == active_kind)
        .collect();

    // Build parent -> children map for this category
    let mut children_map: HashMap<Option<i32>, Vec<&GuildTreeNode>> = HashMap::new();
    for g in &cat_nodes {
        let pid = g
            .parent_id
            .filter(|id| by_id.get(id).is_some_and(|p| p.kind == active_kind));
        children_map.entry(pid).or_default().push(g);
    }

    // Compute which nodes match search + status filter, and keep their ancestors visible
    let q = state.search.trim().to_ascii_lowercase();
    let mut direct_match: HashSet<i32> = HashSet::new();
    let mut visible_ids: HashSet<i32> = HashSet::new();
    let mut force_expand: HashSet<i32> = HashSet::new();

    for g in &cat_nodes {
        let st = node_status(g, &by_id);
        if !matches_status(st, state.status_filter) {
            continue;
        }
        let text_ok = if q.is_empty() {
            true
        } else {
            g.name.to_ascii_lowercase().contains(&q)
                || resolve_descs(g, catalog).iter().any(|d| {
                    d.to_ascii_lowercase().contains(&q)
                        || parse_level_bonuses(d)
                            .iter()
                            .any(|(name, _)| name.to_ascii_lowercase().contains(&q))
                })
        };
        if text_ok {
            direct_match.insert(g.id);
            visible_ids.insert(g.id);
            // Walk up ancestors so the tree path to this match stays visible
            let mut cur = g.parent_id;
            let mut guard = 0;
            while let Some(pid) = cur {
                guard += 1;
                if guard > 16 {
                    break;
                }
                visible_ids.insert(pid);
                if !q.is_empty() || state.status_filter != GuildStatusFilter::All {
                    force_expand.insert(pid);
                }
                cur = by_id.get(&pid).and_then(|p| p.parent_id);
            }
        }
    }

    // Ensure a valid selection in the active category
    if state
        .selected_id
        .is_none_or(|id| !cat_nodes.iter().any(|g| g.id == id))
    {
        state.selected_id = cat_nodes.first().map(|g| g.id);
    }

    // 3. Split Master-Detail View — size from fixed viewport height (never cursor().top(),
    // which shifts inside the outer ScrollArea and would cause runaway height growth).
    let win_h = ui.ctx().screen_rect().height();
    let tree_scroll_h = if wide {
        (win_h - 370.0).clamp(300.0, 900.0)
    } else {
        420.0
    };

    let render_tree_pane = |ui: &mut Ui, state: &mut GuildsUiState, actions: &mut Vec<UiAction>| {
        card_titled(
            ui,
            match state.category {
                GuildCategoryFilter::Regular => "Guild Hierarchy",
                GuildCategoryFilter::Cult => "Religious Cults",
                GuildCategoryFilter::Order => "Orders",
            },
            |ui| {
                label_nowrap(ui, small(format!("{} shown", direct_match.len()), TEXT_FAINT));
            },
            |ui| {
                if direct_match.is_empty() {
                    empty_state(
                        ui,
                        icons::MAGNIFYING_GLASS,
                        "No matching guilds",
                        "Try clearing the search query or switching status filter.",
                    );
                    return;
                }

                egui::ScrollArea::vertical()
                    .id_salt("guild_tree_scroll")
                    .min_scrolled_height(tree_scroll_h)
                    .max_height(tree_scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let roots = children_map.get(&None).cloned().unwrap_or_default();
                        for root in roots {
                            if visible_ids.contains(&root.id) {
                                render_tree_node(
                                    ui,
                                    root,
                                    0,
                                    &children_map,
                                    &by_id,
                                    &visible_ids,
                                    &force_expand,
                                    catalog,
                                    state,
                                    actions,
                                );
                            }
                        }
                    });
            },
        );
    };

    let render_detail_pane = |ui: &mut Ui, state: &mut GuildsUiState, actions: &mut Vec<UiAction>| {
        let Some(sel_id) = state.selected_id else {
            card(ui, |ui| {
                empty_state(
                    ui,
                    icons::BOOK_OPEN,
                    "Select a guild",
                    "Click any guild in the tree to view its 15-level bonuses.",
                );
            });
            return;
        };
        let Some(&node) = by_id.get(&sel_id) else {
            return;
        };
        render_guild_detail(ui, node, &by_id, catalog, state, actions);
    };

    if wide && ui.available_width() >= 820.0 {
        let gap = 12.0;
        let left_w = ((ui.available_width() - gap) * 0.46).clamp(320.0, 480.0);
        let right_w = (ui.available_width() - gap - left_w).max(320.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(left_w);
                    render_tree_pane(ui, state, actions);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    render_detail_pane(ui, state, actions);
                },
            );
        });
    } else {
        render_tree_pane(ui, state, actions);
        render_detail_pane(ui, state, actions);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tree_node(
    ui: &mut Ui,
    node: &GuildTreeNode,
    depth: usize,
    children_map: &HashMap<Option<i32>, Vec<&GuildTreeNode>>,
    by_id: &HashMap<i32, &GuildTreeNode>,
    visible_ids: &HashSet<i32>,
    force_expand: &HashSet<i32>,
    catalog: &HashMap<i32, CachedGuild>,
    state: &mut GuildsUiState,
    actions: &mut Vec<UiAction>,
) {
    let children: Vec<&GuildTreeNode> = children_map
        .get(&Some(node.id))
        .map(|v| {
            v.iter()
                .copied()
                .filter(|c| visible_ids.contains(&c.id))
                .collect()
        })
        .unwrap_or_default();
    let has_children = !children.is_empty();
    let is_expanded = !state.collapsed_ids.contains(&node.id) || force_expand.contains(&node.id);
    let is_selected = state.selected_id == Some(node.id);
    let st = node_status(node, by_id);
    let has_descs = !resolve_descs(node, catalog).is_empty();

    let row_h = 26.0;
    let indent_step = 16.0;
    let indent_px = depth as f32 * indent_step;
    let avail_w = ui.available_width();

    let (row_rect, row_resp) =
        ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());

    // Paint row background & selection border
    let bg = if is_selected {
        SURFACE_SEL
    } else if row_resp.hovered() {
        SURFACE_HI
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(5), bg);
    }
    if is_selected {
        ui.painter().rect_stroke(
            row_rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, GOLD),
            StrokeKind::Inside,
        );
    }

    // Paint subtle tree guide lines for nested nodes
    if depth > 0 {
        let guide_col = Color32::from_rgba_unmultiplied(BORDER.r(), BORDER.g(), BORDER.b(), 150);
        for d in 0..depth {
            let gx = row_rect.left() + 8.0 + d as f32 * indent_step;
            ui.painter().line_segment(
                [Pos2::new(gx, row_rect.top()), Pos2::new(gx, row_rect.bottom())],
                Stroke::new(1.0_f32, guide_col),
            );
        }
        let branch_x = row_rect.left() + 8.0 + (depth - 1) as f32 * indent_step;
        let mid_y = row_rect.center().y;
        ui.painter().line_segment(
            [
                Pos2::new(branch_x, mid_y),
                Pos2::new(branch_x + 8.0, mid_y),
            ],
            Stroke::new(1.0_f32, guide_col),
        );
    }

    // Caret hit area
    let caret_x = row_rect.left() + 4.0 + indent_px;
    let caret_rect = Rect::from_min_size(
        Pos2::new(caret_x, row_rect.top() + 3.0),
        Vec2::new(18.0, row_h - 6.0),
    );
    let mut caret_clicked = false;
    if has_children {
        let caret_resp = ui.interact(
            caret_rect,
            ui.id().with(("guild_caret", node.id)),
            Sense::click(),
        );
        if caret_resp.clicked() {
            caret_clicked = true;
            if is_expanded {
                state.collapsed_ids.insert(node.id);
            } else {
                state.collapsed_ids.remove(&node.id);
            }
        }
        let caret_icon = if is_expanded {
            icons::CARET_DOWN
        } else {
            icons::CARET_RIGHT
        };
        ui.painter().text(
            caret_rect.center(),
            egui::Align2::CENTER_CENTER,
            caret_icon,
            egui::FontId::proportional(11.0),
            if caret_resp.hovered() { TEXT } else { TEXT_DIM },
        );
    }

    // Text color & status badge
    let (name_col, status_col) = match st {
        NodeStatus::Maxed => (GREEN, GREEN),
        NodeStatus::InProgress => (AMBER, AMBER),
        NodeStatus::Available => (TEXT, TEAL),
        NodeStatus::Locked => (TEXT_FAINT, TEXT_FAINT),
    };

    let text_x = caret_rect.right() + 3.0;
    let right_pad = 64.0;
    let text_rect = Rect::from_min_max(
        Pos2::new(text_x, row_rect.top()),
        Pos2::new((row_rect.right() - right_pad).max(text_x + 40.0), row_rect.bottom()),
    );
    let mut name_ui = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
    name_ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let mut rt = RichText::new(&node.name).size(12.5).color(name_col);
        if is_selected || depth == 0 || matches!(st, NodeStatus::Maxed | NodeStatus::InProgress) {
            rt = rt.strong();
        }
        label_trunc(ui, rt);
    });

    // Right-side level / status indicator
    let right_rect = Rect::from_min_max(
        Pos2::new(row_rect.right() - right_pad, row_rect.top()),
        Pos2::new(row_rect.right() - 6.0, row_rect.bottom()),
    );
    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
    right_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if node.level >= 15 {
            label_nowrap(ui, mono("15", GREEN).size(11.0).strong());
            label_nowrap(
                ui,
                RichText::new(icons::CHECK_CIRCLE).size(11.5).color(GREEN),
            );
        } else if node.level > 0 {
            label_nowrap(
                ui,
                mono(format!("{}/15", node.level), AMBER).size(11.0).strong(),
            );
        } else if st == NodeStatus::Locked {
            label_nowrap(ui, RichText::new(icons::LOCK).size(10.5).color(TEXT_FAINT));
        } else {
            label_nowrap(ui, mono("0/15", status_col).size(10.5));
        }
        if has_descs {
            dot(ui, tint(TEAL, 0.85));
        }
    });

    if row_resp.clicked() && !caret_clicked {
        state.selected_id = Some(node.id);
        if !has_descs && node.htreeitem != 0 {
            actions.push(UiAction::FetchGuildDesc(node.id, node.htreeitem));
            state.pending_fetch = Some((node.id, Instant::now()));
        }
    }
    if row_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    row_resp.on_hover_ui(|ui| {
        let tree_descs = resolve_descs(node, catalog);
        let tree_tip = if !tree_descs.is_empty() {
            let totals = parse_guild_bonuses(tree_descs);
            if totals.is_empty() {
                format!("{} (Lv. {}/15)", node.name, node.level)
            } else {
                let summary = totals
                    .iter()
                    .map(|(n, v)| format!("+{v} {n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} (Lv. {}/15)
Total (15 lv): {}", node.name, node.level, summary)
            }
        } else if node.htreeitem != 0 {
            format!("{} (Lv. {}/15)
Click to load 15-level bonuses from game", node.name, node.level)
        } else {
            format!("{} (Lv. {}/15)", node.name, node.level)
        };
        ui.label(tree_tip);
    });

    if has_children && is_expanded {
        for child in children {
            render_tree_node(
                ui,
                child,
                depth + 1,
                children_map,
                by_id,
                visible_ids,
                force_expand,
                catalog,
                state,
                actions,
            );
        }
    }
}

fn render_guild_detail(
    ui: &mut Ui,
    node: &GuildTreeNode,
    by_id: &HashMap<i32, &GuildTreeNode>,
    catalog: &HashMap<i32, CachedGuild>,
    state: &mut GuildsUiState,
    actions: &mut Vec<UiAction>,
) {
    let descs = resolve_descs(node, catalog);
    let st = node_status(node, by_id);
    let status_badge = match st {
        NodeStatus::Maxed => ("Maxed", GREEN),
        NodeStatus::InProgress => ("In Progress", AMBER),
        NodeStatus::Available => ("Available", TEAL),
        NodeStatus::Locked => ("Locked", TEXT_DIM),
    };

    // Build prerequisite breadcrumb chain
    let mut chain: Vec<&GuildTreeNode> = Vec::new();
    let mut cur = node.parent_id;
    let mut guard = 0;
    while let Some(pid) = cur {
        guard += 1;
        if guard > 12 {
            break;
        }
        if let Some(&p) = by_id.get(&pid) {
            chain.push(p);
            cur = p.parent_id;
        } else {
            break;
        }
    }
    chain.reverse();

    card_titled(
        ui,
        &node.name,
        |ui| {
            pill(ui, node.kind.label(), BLUE);
            pill(ui, status_badge.0, status_badge.1);
            pill(ui, format!("Lv. {}/15", node.level), GOLD);
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // Prerequisite breadcrumb
            if !chain.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
                    label_nowrap(ui, small("Path:", TEXT_FAINT));
                    for ancestor in &chain {
                        let col = if ancestor.level >= 15 { GREEN } else { TEXT_DIM };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{} ({})", ancestor.name, ancestor.level))
                                        .size(11.0)
                                        .color(col),
                                )
                                .frame(false),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.selected_id = Some(ancestor.id);
                        }
                        label_nowrap(ui, small(">", TEXT_FAINT));
                    }
                    label_nowrap(ui, small(&node.name, GOLD).strong());
                });
            }

            // Progress bar
            let frac = (node.level as f32 / 15.0).clamp(0.0, 1.0);
            progress(ui, frac.max(0.02), status_badge.1, ui.available_width(), 6.0);

            if descs.is_empty() {
                ui.add_space(6.0);
                let is_fetching = state
                    .pending_fetch
                    .is_some_and(|(id, at)| id == node.id && at.elapsed().as_secs() < 4);
                if is_fetching {
                    empty_state(
                        ui,
                        icons::ARROWS_CLOCKWISE,
                        "Loading level bonuses from DarkSwords...",
                        "Waiting for the game client to populate the 15-level table.",
                    );
                } else if node.htreeitem != 0 {
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        label_nowrap(
                            ui,
                            RichText::new("Level bonuses not cached yet").color(TEXT_DIM),
                        );
                        ui.add_space(6.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!(
                                        "{} Load from Game",
                                        icons::ARROWS_CLOCKWISE
                                    ))
                                    .strong()
                                    .color(TEAL),
                                )
                                .fill(tint(TEAL, 0.16))
                                .stroke(Stroke::new(1.0_f32, TEAL))
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            actions.push(UiAction::FetchGuildDesc(node.id, node.htreeitem));
                            state.pending_fetch = Some((node.id, Instant::now()));
                        }
                        ui.add_space(10.0);
                    });
                } else {
                    empty_state(
                        ui,
                        icons::INFO,
                        "Descriptions unavailable in TGuildTreeForm",
                        "Cults and Orders are not part of the in-game guild tree control; their bonuses appear here once loaded by the client.",
                    );
                }
                return;
            }

            // Aggregated Total Bonuses (Full 15-lv vs Earned so far)
            let full_totals = parse_guild_bonuses(descs);
            let earned_slice_len = (node.level.max(0) as usize).min(descs.len());
            let earned_totals: HashMap<String, i32> =
                parse_guild_bonuses(&descs[..earned_slice_len])
                    .into_iter()
                    .collect();

            if !full_totals.is_empty() {
                egui::Frame::NONE
                    .fill(SURFACE_HI)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        label_nowrap(
                            ui,
                            small("TOTAL GUILD BONUSES (15 LEVELS)", TEXT_DIM).strong(),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 5.0);
                            for (stat_name, total_val) in &full_totals {
                                let earned = earned_totals.get(stat_name).copied().unwrap_or(0);
                                let col = bonus_color(stat_name);
                                let text = if node.level > 0 && node.level < 15 {
                                    format!("+{earned}/+{total_val} {stat_name}")
                                } else {
                                    format!("+{total_val} {stat_name}")
                                };
                                let tip = if node.level > 0 && node.level < 15 {
                                    format!(
                                        "{stat_name}: +{earned} earned of +{total_val} total\n{}",
                                        bonus_tooltip(stat_name)
                                    )
                                } else {
                                    format!(
                                        "{stat_name}: +{total_val} total\n{}",
                                        bonus_tooltip(stat_name)
                                    )
                                };
                                pill(ui, text, col).on_hover_text(tip);
                            }
                        });
                    });
            }

            // 15-Level Breakdown Table — size from fixed viewport height to align with tree card
            let levels_h = (ui.ctx().screen_rect().height() - 485.0).clamp(240.0, 785.0);
            egui::ScrollArea::vertical()
                .id_salt(("guild_levels_scroll", node.id))
                .min_scrolled_height(levels_h)
                .max_height(levels_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    // Header row
                    ui.horizontal(|ui| {
                        ui.add_sized([40.0, 18.0], egui::Label::new(small("LV", TEXT_FAINT).strong()));
                        label_nowrap(ui, small("DESCRIPTION", TEXT_FAINT).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            label_nowrap(ui, small("STATUS", TEXT_FAINT).strong());
                        });
                    });
                    ui.separator();

                    for (idx, desc) in descs.iter().enumerate() {
                        let lv = (idx + 1) as i32;
                        let learned = lv <= node.level;
                        let is_next = lv == node.level + 1 && st != NodeStatus::Locked;

                        let row_fill = if learned {
                            tint(GREEN, 0.08)
                        } else if is_next {
                            tint(GOLD, 0.10)
                        } else if idx % 2 == 1 {
                            tint(SURFACE_HI, 0.45)
                        } else {
                            Color32::TRANSPARENT
                        };

                        let parsed = parse_level_bonuses(desc);
                        let row_resp = egui::Frame::NONE
                            .fill(row_fill)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(6, 4))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let lv_col = if learned {
                                        GREEN
                                    } else if is_next {
                                        GOLD
                                    } else {
                                        TEXT_DIM
                                    };
                                    ui.add_sized(
                                        [34.0, 16.0],
                                        egui::Label::new(
                                            mono(format!("{lv:>2}"), lv_col).strong(),
                                        ),
                                    );
                                    if !parsed.is_empty() {
                                        let formatted = parsed
                                            .iter()
                                            .map(|(name, val)| format!("+{val} {name}"))
                                            .collect::<Vec<_>>()
                                            .join("  •  ");
                                        label_trunc(
                                            ui,
                                            RichText::new(formatted)
                                                .size(12.0)
                                                .color(if learned || is_next { TEXT } else { TEXT_DIM }),
                                        );
                                    } else {
                                        let desc_text = if desc.trim().is_empty() {
                                            "—"
                                        } else {
                                            desc.trim()
                                        };
                                        label_trunc(
                                            ui,
                                            RichText::new(desc_text)
                                                .size(12.0)
                                                .color(if learned || is_next { TEXT } else { TEXT_DIM }),
                                        );
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if learned {
                                            label_nowrap(
                                                ui,
                                                small(format!("{} Learned", icons::CHECK), GREEN),
                                            );
                                        } else if is_next {
                                            label_nowrap(ui, small("Next", GOLD).strong());
                                        } else {
                                            label_nowrap(ui, small("Remaining", TEXT_FAINT));
                                        }
                                    });
                                });
                            })
                            .response;

                        if !parsed.is_empty() {
                            row_resp.on_hover_ui(|ui| {
                                let tip = parsed
                                    .iter()
                                    .map(|(name, val)| format!("+{val} {name}: {}", bonus_tooltip(name)))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                ui.label(format!("Level {lv}\n{tip}"));
                            });
                        }
                    }
                });
        },
    );
}

fn bonus_tooltip(stat_name: &str) -> String {
    match stat_name.to_ascii_uppercase().as_str() {
        "STR" | "STRENGTH" => {
            "Increases physical melee damage and maximum carry weight (+10 weight per STR).".into()
        }
        "DEX" | "DEXTERITY" => {
            "Improves hit chance (CHTH), armor class / evasion, and agility-based skills.".into()
        }
        "CON" | "CONSTITUTION" => {
            "Increases maximum Health (HP) and physical sturdiness.".into()
        }
        "INT" | "INTELLIGENCE" => {
            "Increases maximum Mana (MP), spell power, and cast chance (CHTC).".into()
        }
        "DAM" | "DAMAGE" | "MIN.DAM" | "MIN DAMAGE" | "MAX.DAM" | "MAX DAMAGE" => {
            "Adds flat physical weapon damage to every melee hit.".into()
        }
        "MDAM" | "MAGIC DAM" | "MAG.DAM" | "MAGIC DAMAGE" => {
            "Adds flat spell damage to offensive magic casts.".into()
        }
        "HP" | "HEALTH" => "Permanently increases maximum Hit Points (HP).".into(),
        "MP" | "MANA" => "Permanently increases maximum Mana Points (MP).".into(),
        "HP REGEN" | "HEALTH REGEN" => "Increases passive Health regeneration rate.".into(),
        "MP REGEN" | "MANA REGEN" => "Increases passive Mana regeneration rate.".into(),
        "AC" | "ARMOR CLASS" => {
            "Improves physical defense and evasion against incoming enemy attacks.".into()
        }
        "ABS" | "ABSORPTION" => {
            "Directly reduces incoming physical damage taken per hit.".into()
        }
        "CHTH" | "HIT CHANCE" => {
            "Chance To Hit — increases physical melee accuracy against enemies.".into()
        }
        "CHTC" | "CAST CHANCE" => {
            "Chance To Cast — increases spell accuracy and resistance penetration.".into()
        }
        _ => {
            let meta = lookup_skill(stat_name);
            if !meta.description.is_empty() {
                format!("{} — {}", meta.short_desc, meta.description)
            } else {
                format!("Grants +1 rank in {stat_name}.")
            }
        }
    }
}

fn bonus_color(stat_name: &str) -> Color32 {
    let upper = stat_name.to_ascii_uppercase();
    match upper.as_str() {
        "STR" | "STRENGTH" => theme::stat_color("STR"),
        "DEX" | "DEXTERITY" => theme::stat_color("DEX"),
        "CON" | "CONSTITUTION" => theme::stat_color("CON"),
        "INT" | "INTELLIGENCE" => theme::stat_color("INT"),
        "DAM" | "DAMAGE" | "MIN.DAM" | "MIN DAMAGE" | "MAX.DAM" | "MAX DAMAGE" => GOLD,
        "HP" | "HEALTH" | "HP REGEN" | "HEALTH REGEN" => RED,
        "MP" | "MANA" | "MP REGEN" | "MANA REGEN" => BLUE,
        "AC" | "ARMOR CLASS" | "ABS" | "ABSORPTION" => GREEN,
        "CHTH" | "HIT CHANCE" | "CHTC" | "CAST CHANCE" => AMBER,
        _ => VIOLET,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_aggregates_school_of_power_and_defense() {
        let power = vec![
            "+ 1 STR  + 1 DAM".to_string(),
            "+ 1 STR  + 1 DAM".to_string(),
            "+ 1 STR  + 4 HP".to_string(),
            "+ 2 STR  + 1 DAM".to_string(),
        ];
        let totals = parse_guild_bonuses(&power);
        assert_eq!(
            totals,
            vec![
                ("Strength".to_string(), 5),
                ("Damage".to_string(), 3),
                ("Health".to_string(), 4),
            ]
        );

        let defense = vec![
            "+ 3 AC".to_string(),
            "+ 3 AC  + 1 Sweeping Swing".to_string(),
            "+ 3 AC  + 1 ABS".to_string(),
            "+ 6 AC  + 1 Polearm Mastery".to_string(),
        ];
        let def_totals = parse_guild_bonuses(&defense);
        assert_eq!(
            def_totals,
            vec![
                ("Armor Class".to_string(), 15),
                ("Sweeping Swing".to_string(), 1),
                ("Absorption".to_string(), 1),
                ("Polearm Mastery".to_string(), 1),
            ]
        );
    }
}
