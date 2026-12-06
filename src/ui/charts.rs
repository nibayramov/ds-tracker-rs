//! Custom zero-dependency vector charts built directly on `egui::Painter`,
//! styled with the app's `theme.rs` tokens.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

use super::theme::*;
use super::widgets::{label_nowrap, label_trunc, mono, progress, small};

/// A single data series for `area_chart`: `(elapsed_secs, value)`.
pub struct ChartSeries<'a> {
    pub label: &'a str,
    pub color: Color32,
    pub points: &'a [(f32, f64)],
    pub unit_suffix: &'a str,
}

#[derive(Clone, Copy)]
pub struct ChartOptions {
    pub height: f32,
    pub fixed_y: Option<(f64, f64)>,
    pub y_suffix: &'static str,
    pub show_area_fill: bool,
    pub now_secs: f32,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            height: 156.0,
            fixed_y: None,
            y_suffix: "",
            show_area_fill: true,
            now_secs: 0.0,
        }
    }
}

fn format_y_tick(v: f64, suffix: &str) -> String {
    let sign = if v < 0.0 { "-" } else { "" };
    let a = v.abs();
    let core = if a >= 1_000_000.0 {
        format!("{sign}{:.1}M", a / 1_000_000.0)
    } else if a >= 10_000.0 {
        format!("{sign}{:.0}k", a / 1_000.0)
    } else if a >= 1_000.0 {
        format!("{sign}{:.1}k", a / 1_000.0)
    } else {
        format!("{sign}{:.0}", a)
    };
    if suffix.is_empty() {
        core
    } else {
        format!("{core}{suffix}")
    }
}

fn format_rel_time(secs_ago: f32) -> String {
    let s = secs_ago.max(0.0).round() as u64;
    if s < 5 {
        "Now".into()
    } else if s < 60 {
        format!("-{s}s")
    } else {
        let m = s / 60;
        let rem = s % 60;
        if rem == 0 || m >= 5 {
            format!("-{m}m")
        } else {
            format!("-{m}m{rem:02}s")
        }
    }
}

/// Interactive single- or multi-series area/line chart with gridlines,
/// compact Y-axis ticks, X-axis relative time labels, and hover crosshair tooltip.
pub fn area_chart(ui: &mut Ui, id_salt: &str, series: &[ChartSeries<'_>], opts: ChartOptions) {
    let avail_w = ui.available_width().max(180.0);
    let (outer_rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, opts.height), Sense::hover());
    let p = ui.painter();

    // Subtle chart well background
    p.rect_filled(
        outer_rect,
        CornerRadius::same(7),
        Color32::from_rgb(0x11, 0x14, 0x1B),
    );
    p.rect_stroke(
        outer_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, BORDER),
        StrokeKind::Inside,
    );

    // Check if we have enough data to plot
    let has_data = series.iter().any(|s| s.points.len() >= 2);
    if !has_data {
        p.text(
            outer_rect.center(),
            Align2::CENTER_CENTER,
            "Collecting live samples...",
            FontId::proportional(12.0),
            TEXT_FAINT,
        );
        return;
    }

    let pad_left = 46.0;
    let pad_right = 12.0;
    let pad_top = 12.0;
    let pad_bottom = 22.0;
    let plot = Rect::from_min_max(
        Pos2::new(outer_rect.left() + pad_left, outer_rect.top() + pad_top),
        Pos2::new(outer_rect.right() - pad_right, outer_rect.bottom() - pad_bottom),
    );
    if plot.width() < 20.0 || plot.height() < 20.0 {
        return;
    }

    // Compute X & Y bounds
    let mut x_min = f32::INFINITY;
    let mut x_max = f32::NEG_INFINITY;
    let mut y_min = f64::INFINITY;
    let mut y_max = f64::NEG_INFINITY;

    for s in series {
        for &(x, y) in s.points {
            if x < x_min {
                x_min = x;
            }
            if x > x_max {
                x_max = x;
            }
            if y < y_min {
                y_min = y;
            }
            if y > y_max {
                y_max = y;
            }
        }
    }

    if (x_max - x_min).abs() < 1e-3 {
        x_max = x_min + 1.0;
    }

    let (y_lo, y_hi) = if let Some((lo, hi)) = opts.fixed_y {
        (lo, hi)
    } else {
        let lo = y_min.min(0.0);
        let hi = y_max.max(0.0);
        let span = (hi - lo).abs();
        if span < 1e-6 {
            (lo, lo + 10.0)
        } else {
            let pad = span * 0.12;
            (
                if lo < 0.0 { lo - pad } else { 0.0 },
                hi + pad,
            )
        }
    };

    let map_x = |x: f32| -> f32 {
        let t = ((x - x_min) / (x_max - x_min)).clamp(0.0, 1.0);
        plot.left() + t * plot.width()
    };
    let map_y = |y: f64| -> f32 {
        let t = ((y - y_lo) / (y_hi - y_lo)).clamp(0.0, 1.0) as f32;
        plot.bottom() - t * plot.height()
    };

    // Horizontal gridlines & Y ticks (4 steps)
    let grid_steps = 3usize;
    let grid_col = Color32::from_rgb(0x1E, 0x23, 0x30);
    for i in 0..=grid_steps {
        let frac = i as f64 / grid_steps as f64;
        let val = y_lo + (y_hi - y_lo) * frac;
        let y = map_y(val);
        p.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
        p.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format_y_tick(val, opts.y_suffix),
            FontId::monospace(10.0),
            TEXT_FAINT,
        );
    }

    // Zero baseline if range spans negative and positive
    if y_lo < 0.0 && y_hi > 0.0 {
        let y0 = map_y(0.0);
        p.line_segment(
            [Pos2::new(plot.left(), y0), Pos2::new(plot.right(), y0)],
            Stroke::new(1.0_f32, BORDER_HI),
        );
    }

    // X-axis relative time labels (left, mid, right)
    let ref_now = opts.now_secs.max(x_max);
    let x_ticks = [x_min, (x_min + x_max) * 0.5, x_max];
    let x_anchors = [Align2::LEFT_TOP, Align2::CENTER_TOP, Align2::RIGHT_TOP];
    for (tx, anchor) in x_ticks.iter().zip(x_anchors.iter()) {
        p.text(
            Pos2::new(map_x(*tx), plot.bottom() + 4.0),
            *anchor,
            format_rel_time(ref_now - *tx),
            FontId::monospace(10.0),
            TEXT_FAINT,
        );
    }

    // Draw each series (area fill + crisp line)
    let base_y = map_y(0.0_f64.clamp(y_lo, y_hi));
    for s in series {
        if s.points.len() < 2 {
            continue;
        }
        let pts: Vec<Pos2> = s
            .points
            .iter()
            .map(|&(x, y)| Pos2::new(map_x(x), map_y(y)))
            .collect();

        if opts.show_area_fill {
            // Single GPU mesh for the entire translucent area fill (zero per-segment allocations)
            let fill_col = Color32::from_rgba_unmultiplied(s.color.r(), s.color.g(), s.color.b(), 26);
            let mut mesh = Mesh::default();
            mesh.vertices.reserve(pts.len() * 2);
            mesh.indices.reserve((pts.len() - 1) * 6);
            for &pt in &pts {
                mesh.colored_vertex(pt, fill_col);
                mesh.colored_vertex(Pos2::new(pt.x, base_y), fill_col);
            }
            for i in 0..(pts.len() - 1) as u32 {
                let top_l = i * 2;
                let bot_l = top_l + 1;
                let top_r = top_l + 2;
                let bot_r = top_l + 3;
                mesh.add_triangle(top_l, top_r, bot_r);
                mesh.add_triangle(top_l, bot_r, bot_l);
            }
            p.add(Shape::mesh(mesh));
        }

        p.add(Shape::line(pts, Stroke::new(1.8_f32, s.color)));
    }

    // Interactive hover crosshair & tooltip
    if let Some(hover_pos) = resp.hover_pos() {
        if plot.contains(hover_pos) {
            let norm_x = ((hover_pos.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
            let target_x = x_min + norm_x * (x_max - x_min);

            let mut snap_x: Option<f32> = None;
            let mut tooltip_lines: Vec<(String, Color32)> = Vec::new();

            for s in series {
                if s.points.is_empty() {
                    continue;
                }
                let best = s
                    .points
                    .iter()
                    .min_by(|a, b| (a.0 - target_x).abs().total_cmp(&(b.0 - target_x).abs()));
                if let Some(&(bx, by)) = best {
                    let sx = map_x(bx);
                    let sy = map_y(by);
                    if snap_x.is_none() {
                        snap_x = Some(sx);
                        p.line_segment(
                            [Pos2::new(sx, plot.top()), Pos2::new(sx, plot.bottom())],
                            Stroke::new(1.0_f32, BORDER_HI),
                        );
                    }
                    p.circle_filled(Pos2::new(sx, sy), 3.8, s.color);
                    p.circle_stroke(Pos2::new(sx, sy), 4.5, Stroke::new(1.2_f32, BG));
                    let val_str = format!(
                        "{}: {}{}",
                        s.label,
                        format_y_tick(by, ""),
                        s.unit_suffix
                    );
                    tooltip_lines.push((val_str, s.color));
                }
            }

            if !tooltip_lines.is_empty() {
                let time_label = format_rel_time(ref_now - target_x);
                egui::show_tooltip_at_pointer(
                    ui.ctx(),
                    ui.layer_id(),
                    egui::Id::new(("chart_tip", id_salt)),
                    |ui| {
                        label_nowrap(ui, mono(time_label, TEXT_DIM).size(11.0));
                        for (line, col) in &tooltip_lines {
                            label_nowrap(ui, mono(line, *col).strong().size(11.5));
                        }
                    },
                );
            }
        }
    }
}

/// Compact inline sparkline for KPI tiles.
pub fn mini_sparkline(ui: &mut Ui, values: &[f64], color: Color32, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    if values.len() < 2 {
        // Subtle flat baseline when waiting for data
        let y = rect.center().y;
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, BORDER),
        );
        return;
    }

    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in values {
        if v < lo {
            lo = v;
        }
        if v > hi {
            hi = v;
        }
    }
    let span = (hi - lo).abs().max(1e-6);
    let n = (values.len() - 1) as f32;

    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = rect.left() + (i as f32 / n) * rect.width();
            let norm = ((v - lo) / span).clamp(0.0, 1.0) as f32;
            let y = rect.bottom() - 2.0 - norm * (rect.height() - 4.0);
            Pos2::new(x, y)
        })
        .collect();

    let fill_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28);
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(pts.len() * 2);
    mesh.indices.reserve((pts.len() - 1) * 6);
    for &pt in &pts {
        mesh.colored_vertex(pt, fill_col);
        mesh.colored_vertex(Pos2::new(pt.x, rect.bottom()), fill_col);
    }
    for i in 0..(pts.len() - 1) as u32 {
        let top_l = i * 2;
        let bot_l = top_l + 1;
        let top_r = top_l + 2;
        let bot_r = top_l + 3;
        mesh.add_triangle(top_l, top_r, bot_r);
        mesh.add_triangle(top_l, bot_r, bot_l);
    }
    p.add(Shape::mesh(mesh));
    p.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}

/// Labeled horizontal bar row (used for Zone XP/time & Wealth breakdowns).
pub fn horizontal_bar_row(
    ui: &mut Ui,
    label: &str,
    value_text: &str,
    sub_text: &str,
    ratio: f32,
    color: Color32,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            label_trunc(ui, egui::RichText::new(label).color(TEXT).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !sub_text.is_empty() {
                    label_nowrap(ui, small(sub_text, TEXT_DIM));
                }
                label_nowrap(ui, mono(value_text, color).strong());
            });
        });
        let w = ui.available_width().max(40.0);
        progress(ui, ratio.clamp(0.02, 1.0), color, w, 6.0);
    });
}

/// Multi-segment proportional bar (e.g. Pocket Gold vs Bank Gold vs Est. Bag Value).
pub fn stacked_wealth_bar(ui: &mut Ui, segments: &[(&str, u64, Color32)], height: f32) {
    let total: u64 = segments.iter().map(|(_, v, _)| *v).sum();
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let p = ui.painter();
    let r = CornerRadius::same((height / 2.0).round() as u8);
    p.rect_filled(rect, r, SURFACE_HI);

    if total == 0 {
        return;
    }

    let mut cur_x = rect.left();
    for (i, &(_, val, col)) in segments.iter().enumerate() {
        if val == 0 {
            continue;
        }
        let frac = val as f32 / total as f32;
        let seg_w = if i == segments.len() - 1 {
            (rect.right() - cur_x).max(0.0)
        } else {
            (w * frac).max(2.0).min(rect.right() - cur_x)
        };
        if seg_w > 0.5 {
            let seg_rect = Rect::from_min_size(Pos2::new(cur_x, rect.top()), Vec2::new(seg_w, height));
            let seg_r = if i == 0 || i == segments.len() - 1 {
                r
            } else {
                CornerRadius::ZERO
            };
            p.rect_filled(seg_rect, seg_r, col);
            cur_x += seg_w;
        }
    }

    if resp.hovered() {
        resp.on_hover_ui(|ui| {
            for &(name, val, col) in segments {
                let pct = val as f64 / total as f64 * 100.0;
                label_nowrap(
                    ui,
                    mono(
                        format!("{name}: {} g ({pct:.1}%)", super::widgets::format_num(val)),
                        col,
                    ),
                );
            }
        });
    }
}
