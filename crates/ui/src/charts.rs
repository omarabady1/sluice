//! Precision Signal Scope vector charts backed by Rune `LiveShape` (zero
//! per-frame tessellation on hover/scroll) and crisp square-cornered bars.

use std::collections::VecDeque;

use protocol::SpeedUnit;
use rune::{
    El, LineCap, LiveShape, Shape, canvas, canvas_live, col, el, row, text,
};

use crate::format::{
    format_bytes, format_bytes_tick, format_speed_tick, nice_ceil_bps,
    nice_ceil_bytes,
};
use crate::theme::NetTheme;

/// Single 1 Hz sample of download and upload rates in bytes/sec.
#[derive(Debug, Clone, Copy, Default)]
pub struct RateSample {
    pub down_bps: u64,
    pub up_bps: u64,
}

/// Single time bucket in a stacked historical usage bar chart.
#[derive(Debug, Clone)]
pub struct UsageBucket {
    pub timestamp_ms: u64,
    pub label: String,
    pub bytes_down: u64,
    pub bytes_up: u64,
}

const VIEW_W: f32 = 1000.0;
const VIEW_H: f32 = 220.0;

/// Computes the rounded Y-axis ceiling and builds a crisp, line-only Signal
/// Scope oscilloscope [`Shape`] from a ring buffer of 1 Hz samples.
///
/// Called only when a tick arrives, selection changes, or the theme flips —
/// never on hover or scroll frames.
pub fn build_live_speed_shape(
    samples: &VecDeque<RateSample>,
    unit: SpeedUnit,
    t: &NetTheme,
) -> (u64, Shape) {
    let peak = samples
        .iter()
        .map(|s| s.down_bps.max(s.up_bps))
        .max()
        .unwrap_or(0);
    let ceil = nice_ceil_bps(peak, unit);
    let ceil_f = (ceil.max(1)) as f32;

    let mut shape = Shape::new();
    let pad_top = 8.0;
    let pad_bot = 4.0;
    let plot_h = VIEW_H - pad_top - pad_bot;

    // 3 faint horizontal reticle lines + crisp baseline (no Y-axis spine).
    let grid = t.grid_line;
    for frac in [0.0f32, 1.0 / 3.0, 2.0 / 3.0] {
        let y = pad_top + plot_h * frac;
        shape = shape.line([0.0, y], [VIEW_W, y], 1.0, LineCap::Butt, grid);
    }
    shape = shape.line(
        [0.0, VIEW_H - pad_bot],
        [VIEW_W, VIEW_H - pad_bot],
        1.0,
        LineCap::Butt,
        t.border,
    );

    let n = samples.len();
    if n >= 2 {
        let denom = (n - 1) as f32;
        let x_of = |i: usize| (i as f32 / denom) * VIEW_W;
        let y_of = |bps: u64| {
            let norm = (bps as f32 / ceil_f).clamp(0.0, 1.0);
            pad_top + plot_h * (1.0 - norm)
        };

        // Upload trace (1.5px warm instrument amber, drawn beneath download).
        let mut up_pts = Vec::with_capacity(n);
        let mut down_pts = Vec::with_capacity(n);
        for (i, s) in samples.iter().enumerate() {
            let x = x_of(i);
            up_pts.push([x, y_of(s.up_bps)]);
            down_pts.push([x, y_of(s.down_bps)]);
        }

        shape = shape.stroke(up_pts, 1.6, t.accent_up);
        shape = shape.stroke(down_pts, 2.2, t.accent_down);
    }

    (ceil, shape.view_box(VIEW_W, VIEW_H))
}

/// Renders a retained [`LiveShape`] oscilloscope chart with clean binary Y ticks
/// and X-axis time anchors.
pub fn live_speed_chart(
    key: &str,
    live_shape: &LiveShape,
    ceil_bps: u64,
    unit: SpeedUnit,
    height: f32,
    compact_axis: bool,
    t: &NetTheme,
) -> El {
    let tick_top = format_speed_tick(ceil_bps, unit);
    let tick_two_thirds = format_speed_tick((ceil_bps * 2) / 3, unit);
    let tick_one_third = format_speed_tick(ceil_bps / 3, unit);

    let mut y_axis = col()
        .w(if compact_axis { 58.0 } else { 66.0 })
        .h(height)
        .justify_between()
        .items_end()
        .child(
            text(tick_top)
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );
    if !compact_axis {
        y_axis = y_axis
            .child(
                text(tick_two_thirds)
                    .font(t.ty_num_small)
                    .color(t.text_muted)
                    .single_line(),
            )
            .child(
                text(tick_one_third)
                    .font(t.ty_num_small)
                    .color(t.text_muted)
                    .single_line(),
            );
    }
    y_axis = y_axis.child(
        text("0")
            .font(t.ty_num_small)
            .color(t.text_muted)
            .single_line(),
    );

    let plot = el()
        .key(format!("{key}-plot"))
        .grow(1.0)
        .min_w(0.0)
        .h(height)
        .child(canvas_live(live_shape).w_full().h_full());

    let axis_pad = if compact_axis { 66.0 } else { 74.0 };
    let x_axis = row()
        .w_full()
        .pl(axis_pad)
        .justify_between()
        .child(
            text("-5m")
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text("-2m 30s")
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text("Now")
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    col()
        .key(key.to_string())
        .w_full()
        .gap(4.0)
        .child(row().w_full().gap(8.0).child(y_axis).child(plot))
        .child(x_axis)
}

/// Interactive square-cornered stacked Download (Signal Blue) + Upload (Amber)
/// bar chart with clean binary Y ticks and optional click-to-inspect day action.
#[allow(clippy::too_many_arguments)]
pub fn stacked_usage_chart<S: 'static>(
    key: &str,
    buckets: &[UsageBucket],
    height: f32,
    axis_labels: (&str, &str, &str),
    hovered: Option<usize>,
    selected_ts: Option<u64>,
    on_hover: impl Fn(&mut S, Option<usize>) + Clone + 'static,
    on_click: Option<impl Fn(&mut S, usize) + Clone + 'static>,
    t: &NetTheme,
) -> El {
    let peak = buckets
        .iter()
        .map(|b| b.bytes_down.saturating_add(b.bytes_up))
        .max()
        .unwrap_or(0);
    let ceil = nice_ceil_bytes(peak);
    let ceil_f = (ceil.max(1)) as f32;

    let n = buckets.len().max(1);
    let slot_w = VIEW_W / n as f32;
    let bar_w = (slot_w * 0.56).clamp(5.0, 34.0);

    let mut shape = Shape::new();
    let pad_top = 8.0;
    let pad_bot = 2.0;
    let plot_h = VIEW_H - pad_top - pad_bot;

    for frac in [0.0f32, 0.5] {
        let y = pad_top + plot_h * frac;
        shape =
            shape.line([0.0, y], [VIEW_W, y], 1.0, LineCap::Butt, t.grid_line);
    }
    shape = shape.line(
        [0.0, VIEW_H - pad_bot],
        [VIEW_W, VIEW_H - pad_bot],
        1.0,
        LineCap::Butt,
        t.border,
    );

    for (i, b) in buckets.iter().enumerate() {
        let total = b.bytes_down.saturating_add(b.bytes_up);
        let cx = (i as f32 + 0.5) * slot_w;
        let x0 = cx - bar_w * 0.5;
        let x1 = cx + bar_w * 0.5;

        let is_selected = selected_ts.is_some_and(|ts| ts == b.timestamp_ms);
        let is_hovered = hovered == Some(i);
        let dimmed = hovered.is_some_and(|h| h != i) && !is_selected;

        if is_selected || is_hovered {
            let band_fill = if is_selected {
                t.accent_down.alpha(0.11)
            } else {
                t.text_muted.alpha(0.07)
            };
            shape = shape.fill(
                vec![
                    [i as f32 * slot_w + 2.0, pad_top],
                    [(i + 1) as f32 * slot_w - 2.0, pad_top],
                    [(i + 1) as f32 * slot_w - 2.0, VIEW_H - pad_bot],
                    [i as f32 * slot_w + 2.0, VIEW_H - pad_bot],
                ],
                band_fill,
            );
        }

        if total == 0 {
            continue;
        }

        let down_h = if b.bytes_down > 0 {
            ((b.bytes_down as f32 / ceil_f) * plot_h).max(2.5)
        } else {
            0.0
        };
        let up_h = if b.bytes_up > 0 {
            ((b.bytes_up as f32 / ceil_f) * plot_h).max(2.5)
        } else {
            0.0
        };

        let alpha = if dimmed { 0.42 } else { 1.0 };
        let y_base = VIEW_H - pad_bot;
        if down_h > 0.0 {
            let y_top = (y_base - down_h).max(pad_top);
            shape = shape.fill(
                vec![[x0, y_base], [x1, y_base], [x1, y_top], [x0, y_top]],
                t.accent_down.alpha(alpha),
            );
        }
        if up_h > 0.0 {
            let seam = if down_h > 0.0 { 2.0 } else { 0.0 };
            let y_bot = (y_base - down_h - seam).max(pad_top);
            let y_top = (y_bot - up_h).max(pad_top);
            shape = shape.fill(
                vec![[x0, y_bot], [x1, y_bot], [x1, y_top], [x0, y_top]],
                t.accent_up.alpha(alpha),
            );
        }
    }

    // Fixed-height readout / legend strip so hovering never shifts layout.
    let readout = if let Some(b) = hovered.and_then(|i| buckets.get(i)) {
        let total = b.bytes_down.saturating_add(b.bytes_up);
        row()
            .h(18.0)
            .gap(12.0)
            .center_y()
            .child(
                text(b.label.clone())
                    .font(t.ty_num)
                    .color(t.text_primary)
                    .single_line(),
            )
            .child(
                text(format!("Down {}", format_bytes(b.bytes_down)))
                    .font(t.ty_num_small)
                    .color(t.accent_down)
                    .single_line(),
            )
            .child(
                text(format!("Up {}", format_bytes(b.bytes_up)))
                    .font(t.ty_num_small)
                    .color(t.accent_up)
                    .single_line(),
            )
            .child(
                text(format!("Total {}", format_bytes(total)))
                    .font(t.ty_num_small)
                    .color(t.text_secondary)
                    .single_line(),
            )
    } else {
        row()
            .h(18.0)
            .gap(14.0)
            .center_y()
            .child(legend_dot("Download", t.accent_down, t))
            .child(legend_dot("Upload", t.accent_up, t))
    };

    let mut hit_row = row().w_full().h_full().on_hover_change({
        let on_hover = on_hover.clone();
        move |s: &mut S, inside, _| {
            if !inside {
                on_hover(s, None);
            }
        }
    });
    for i in 0..buckets.len() {
        let on_hover_i = on_hover.clone();
        let mut band = el()
            .key(format!("{key}-band-{i}"))
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .on_hover(move |s: &mut S| on_hover_i(s, Some(i)));
        if let Some(ref click_cb) = on_click {
            let click_i = click_cb.clone();
            band = band
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut S| click_i(s, i));
        }
        hit_row = hit_row.child(band);
    }

    let y_axis = col()
        .w(58.0)
        .h(height)
        .justify_between()
        .items_end()
        .child(
            text(format_bytes_tick(ceil))
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text(format_bytes_tick(ceil / 2))
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text("0")
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    let plot = el()
        .key(format!("{key}-plot"))
        .grow(1.0)
        .min_w(0.0)
        .h(height)
        .child(canvas(shape.view_box(VIEW_W, VIEW_H)).w_full().h_full())
        .child(hit_row.absolute(0.0, 0.0).w_full().h_full());

    let x_axis = row()
        .w_full()
        .pl(66.0)
        .justify_between()
        .child(
            text(axis_labels.0.to_string())
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text(axis_labels.1.to_string())
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text(axis_labels.2.to_string())
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    col()
        .key(key.to_string())
        .w_full()
        .gap(5.0)
        .child(readout)
        .child(row().w_full().gap(8.0).child(y_axis).child(plot))
        .child(x_axis)
}

fn legend_dot(label: &str, color: rune::Color, t: &NetTheme) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(
            text(label.to_string())
                .font(t.kit.ty.small)
                .color(t.text_secondary)
                .single_line(),
        )
}
