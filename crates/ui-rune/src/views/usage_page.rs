//! Usage History screen (Signal Scope): underline range tabs, single
//! hairline-divided KPI strip, interactive stacked volume bar chart, and
//! split master-detail per-day usage view (days list left, tapped day's
//! 24-hour chart + per-app breakdown pinned right).

use protocol::AppUsageSummary;
use rune::{Cursor, El, SurfaceFit, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::charts::stacked_usage_chart;
use crate::format::{format_bytes, format_day_short, format_day_weekday_date};
use crate::state::{
    AppState, DayDetailState, DaySummary, UsageRange, format_selected_day_title,
};
use crate::theme::{NetTheme, icons};

/// Renders the Signal Scope Usage History page.
pub fn usage_page(s: &AppState, t: &NetTheme) -> El {
    let content = col()
        .key("usage-content")
        .w_full()
        .gap(12.0)
        .pb(12.0)
        .child(range_toolbar(s, t))
        .child(kpi_strip(s, t))
        .child(main_chart_card(s, t))
        .child(daily_master_detail(s, t))
        .child(top_apps_card(s, t));

    t.kit.scroll_bar(
        col()
            .key("usage-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .child(content),
    )
}

fn range_toolbar(s: &AppState, t: &NetTheme) -> El {
    let tabs = row()
        .key("usage-range-seg")
        .gap(18.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(range_tab(s, UsageRange::Hour1, "1 Hour", t))
        .child(range_tab(s, UsageRange::Hours24, "24 Hours", t))
        .child(range_tab(s, UsageRange::Days7, "7 Days", t))
        .child(range_tab(s, UsageRange::Days30, "30 Days", t));

    let mut right = row().gap(10.0).center_y();
    if let Some((_, name)) = &s.usage_filter_app {
        right = right.child(
            row()
                .key("usage-filter-chip")
                .h(26.0)
                .pl(9.0)
                .pr(5.0)
                .gap(6.0)
                .center_y()
                .radius(4.0)
                .fill(t.accent_down_bg)
                .border(1.0, t.accent_down.alpha(0.45))
                .child(
                    text(format!("Filtered: {name}"))
                        .font(t.kit.ty.small_medium)
                        .color(t.accent_down)
                        .single_line(),
                )
                .child(
                    el().key("usage-clear-filter")
                        .role("button")
                        .label("Clear app filter")
                        .focusable(true)
                        .cursor(Cursor::Pointer)
                        .size(18.0, 18.0)
                        .radius(3.0)
                        .center()
                        .hover_fill(t.accent_down.alpha(0.18))
                        .on_press(|state: &mut AppState| {
                            state.clear_usage_filter();
                        })
                        .child(icon(&icons::CLOSE, 11.0).color(t.accent_down)),
                ),
        );
    } else {
        right = right.child(
            text("Tap any day for hourly & per-app breakdown")
                .font(t.kit.ty.small)
                .color(t.text_muted)
                .single_line(),
        );
    }

    right = right.child(
        Button::new("Refresh")
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Small)
            .leading(icon(&icons::REFRESH, 12.0).color(t.text_secondary))
            .disabled(!s.connected && !s.demo_mode)
            .on_press(|state: &mut AppState| {
                if !state.demo_mode {
                    state.request_usage_refresh();
                }
            })
            .build(&t.kit)
            .key("usage-refresh"),
    );

    row()
        .w_full()
        .justify_between()
        .items_end()
        .gap(12.0)
        .child(tabs)
        .child(right)
}

fn range_tab(
    s: &AppState,
    range: UsageRange,
    label: &str,
    t: &NetTheme,
) -> El {
    let active = s.usage_range == range;
    col()
        .key(format!("usage-range-{}", range.index()))
        .role("tab")
        .label(label.to_string())
        .checked(active)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .pb(6.0)
        .pt(2.0)
        .border_sides(
            [0.0, 0.0, if active { 2.0 } else { 0.0 }, 0.0],
            t.accent_down,
        )
        .on_press(move |state: &mut AppState| state.set_usage_range(range))
        .child(
            text(label.to_string())
                .font(if active {
                    t.kit.ty.small_medium
                } else {
                    t.kit.ty.small
                })
                .color(if active { t.text_primary } else { t.text_muted })
                .single_line(),
        )
}

/// Single hairline-divided 3-column KPI strip (no repeated floating cards).
fn kpi_strip(s: &AppState, t: &NetTheme) -> El {
    let total = s.usage_total_down.saturating_add(s.usage_total_up);
    let total_title = match &s.usage_filter_app {
        Some((_, name)) => format!("{name} total"),
        None => match s.usage_range {
            UsageRange::Hour1 => "1-hour total".to_string(),
            UsageRange::Hours24 => "24-hour total".to_string(),
            UsageRange::Days7 => "7-day total".to_string(),
            UsageRange::Days30 => "30-day total".to_string(),
        },
    };

    row()
        .key("usage-kpi-strip")
        .w_full()
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(kpi_cell(&total_title, total, None, false, t))
        .child(kpi_cell("Downloaded", s.usage_total_down, Some(t.accent_down), true, t))
        .child(kpi_cell("Uploaded", s.usage_total_up, Some(t.accent_up), true, t))
}

fn kpi_cell(
    title: &str,
    bytes: u64,
    dot: Option<rune::Color>,
    left_divider: bool,
    t: &NetTheme,
) -> El {
    let formatted = format_bytes(bytes);
    let (num, unit) = formatted
        .split_once(' ')
        .map_or((formatted.as_str(), ""), |(a, b)| (a, b));

    let mut label_row = row().gap(6.0).center_y();
    if let Some(c) = dot {
        label_row = label_row.child(el().size(6.0, 6.0).radius(3.0).fill(c));
    }
    label_row = label_row.child(
        text(title.to_string())
            .font(t.kit.ty.small)
            .color(t.text_muted)
            .single_line(),
    );

    let mut cell = col()
        .grow(1.0)
        .min_w(0.0)
        .px(16.0)
        .py(12.0)
        .gap(3.0)
        .child(label_row)
        .child(
            row()
                .gap(4.0)
                .items_baseline()
                .child(
                    text(num.to_string())
                        .font(t.ty_kpi)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(unit.to_string())
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        );

    if left_divider {
        cell = cell.border_sides([0.0, 0.0, 0.0, 1.0], t.border_subtle);
    }
    cell
}

fn main_chart_card(s: &AppState, t: &NetTheme) -> El {
    let title = match &s.usage_filter_app {
        Some((_, name)) => format!("Volume over time — {name}"),
        None => "Volume over time".to_string(),
    };
    let is_daily_range =
        matches!(s.usage_range, UsageRange::Days7 | UsageRange::Days30);
    let selected_ts = if is_daily_range {
        s.selected_day.as_ref().map(|d| d.day_ts_ms)
    } else {
        None
    };

    let chart = if is_daily_range {
        let bucket_ts: Vec<u64> =
            s.usage_buckets.iter().map(|b| b.timestamp_ms).collect();
        stacked_usage_chart(
            "usage-main-chart",
            &s.usage_buckets,
            136.0,
            s.usage_range.axis_labels(),
            s.usage_hovered_bar,
            selected_ts,
            |state: &mut AppState, idx| state.usage_hovered_bar = idx,
            Some(move |state: &mut AppState, idx| {
                if let Some(&ts) = bucket_ts.get(idx) {
                    state.tap_usage_day(ts);
                }
            }),
            t,
        )
    } else {
        stacked_usage_chart::<AppState>(
            "usage-main-chart",
            &s.usage_buckets,
            136.0,
            s.usage_range.axis_labels(),
            s.usage_hovered_bar,
            None,
            |state: &mut AppState, idx| state.usage_hovered_bar = idx,
            None::<fn(&mut AppState, usize)>,
            t,
        )
    };

    col()
        .key("usage-chart-card")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(6.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text(title)
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(if is_daily_range {
                        "Click a bar or day below to inspect"
                    } else {
                        "Hover bars to inspect totals"
                    })
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
                ),
        )
        .child(chart)
}

/// Split master-detail: compact per-day table on the left (42%) and the tapped
/// day's 24-hour chart + per-app breakdown pinned cleanly on the right (58%).
fn daily_master_detail(s: &AppState, t: &NetTheme) -> El {
    let now_ms = s.now_ms();
    let max_day_total = s
        .daily_days
        .iter()
        .map(DaySummary::total)
        .max()
        .unwrap_or(1)
        .max(1);

    let left_header = row()
        .w_full()
        .px(14.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Usage per day")
                .font(t.ty_section)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text(format!("{} days", s.daily_days.len()))
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    let left_cols = row()
        .w_full()
        .h(28.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text("Day")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(74.0).justify_end().child(
                text("Down")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(78.0).justify_end().child(
                text("Total")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        );

    let mut left_body = col().w_full();
    if s.daily_days.is_empty() {
        left_body = left_body.child(
            col().w_full().center().padding(22.0).child(
                text("No daily usage recorded yet.")
                    .font(t.kit.ty.small)
                    .color(t.text_muted),
            ),
        );
    } else {
        for day in &s.daily_days {
            let selected = s
                .selected_day
                .as_ref()
                .is_some_and(|d| d.day_ts_ms == day.day_ts_ms);
            left_body = left_body.child(day_list_row(
                day,
                max_day_total,
                now_ms,
                selected,
                t,
            ));
        }
    }

    let left_card = col()
        .key("usage-daily-card")
        .grow(42.0)
        .min_w(0.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(left_header)
        .child(left_cols)
        .child(left_body);

    let right_card = match s.selected_day.as_ref() {
        Some(detail) => day_detail_pane(s, detail, now_ms, t),
        None => day_detail_placeholder(t),
    };

    row()
        .key("usage-split")
        .w_full()
        .gap(12.0)
        .items_start()
        .child(left_card)
        .child(right_card)
}

fn day_list_row(
    day: &DaySummary,
    max_total: u64,
    now_ms: u64,
    selected: bool,
    t: &NetTheme,
) -> El {
    let day_ts = day.day_ts_ms;
    let short_label = format_day_short(day_ts, now_ms);
    let sub_label = format_day_weekday_date(day_ts);
    let total = day.total();
    let frac = (total as f32 / max_total as f32).clamp(0.0, 1.0);
    let rest = (1.0 - frac).max(0.0);

    let mut bar = row().w_full().h(2.0).fill(t.border_subtle);
    if frac > 0.0 {
        bar = bar.child(el().grow(frac.max(0.02)).h_full().fill(if selected {
            t.accent_down
        } else {
            t.text_muted
        }));
    }
    if rest > 0.0 {
        bar = bar.child(el().grow(rest).h_full());
    }

    let edge = el().w(2.0).h_full().fill(if selected {
        t.accent_down
    } else {
        rune::Color::TRANSPARENT
    });

    row()
        .key(format!("usage-day-{day_ts}"))
        .role("button")
        .label(format!(
            "{short_label} ({sub_label}): {}",
            format_bytes(total)
        ))
        .expanded(selected)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w_full()
        .h(48.0)
        .pr(14.0)
        .center_y()
        .fill(if selected {
            t.bg_card_selected
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(if selected {
            t.bg_card_selected
        } else {
            t.bg_card_hover
        })
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .on_press(move |state: &mut AppState| state.tap_usage_day(day_ts))
        .child(edge)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pl(12.0)
                .gap(8.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(short_label)
                                .font(t.kit.ty.ui_medium)
                                .color(t.text_primary)
                                .single_line(),
                        )
                        .child(
                            text(sub_label)
                                .font(t.kit.ty.small)
                                .color(t.text_muted)
                                .single_line(),
                        )
                        .child(bar),
                )
                .child(
                    row().w(74.0).justify_end().child(
                        text(format_bytes(day.bytes_down))
                            .font(t.ty_num_small)
                            .color(t.text_secondary)
                            .single_line(),
                    ),
                )
                .child(
                    row().w(78.0).justify_end().child(
                        text(format_bytes(total))
                            .font(t.ty_num)
                            .color(t.text_primary)
                            .single_line(),
                    ),
                ),
        )
}

fn day_detail_placeholder(t: &NetTheme) -> El {
    col()
        .key("day-detail-empty")
        .grow(58.0)
        .min_w(0.0)
        .padding(24.0)
        .gap(6.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(
            text("Day inspector")
                .font(t.ty_section)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text("Select any day on the left or click a bar above to inspect its 24-hour volume and per-application breakdown.")
                .font(t.kit.ty.small)
                .color(t.text_muted),
        )
}

fn day_detail_pane(
    s: &AppState,
    detail: &DayDetailState,
    now_ms: u64,
    t: &NetTheme,
) -> El {
    let day_title = format_selected_day_title(detail.day_ts_ms, now_ms);
    let total = detail.bytes_down.saturating_add(detail.bytes_up);

    let header = row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(12.0)
        .child(
            col()
                .gap(2.0)
                .child(
                    text(day_title)
                        .font(t.ty_section)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(format!(
                        "Total {} · Down {} · Up {}",
                        format_bytes(total),
                        format_bytes(detail.bytes_down),
                        format_bytes(detail.bytes_up),
                    ))
                    .font(t.ty_num_small)
                    .color(t.text_secondary)
                    .single_line(),
                ),
        )
        .child(
            Button::new("Close")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .leading(icon(&icons::CLOSE, 12.0).color(t.text_muted))
                .on_press(|state: &mut AppState| state.selected_day = None)
                .build(&t.kit)
                .key("close-day-detail"),
        );

    let mut pane = col()
        .key(format!("day-detail-{}", detail.day_ts_ms))
        .grow(58.0)
        .min_w(0.0)
        .padding(16.0)
        .gap(12.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(header);

    if detail.loading {
        return pane.child(
            text("Loading hourly activity and application breakdown...")
                .font(t.kit.ty.small)
                .color(t.text_muted),
        );
    }

    if detail.hourly_unavailable {
        pane = pane.child(
            el()
                .w_full()
                .padding(10.0)
                .radius(4.0)
                .fill(t.bg_well)
                .border(1.0, t.border_subtle)
                .child(
                    text("Hourly breakdown is outside your configured hourly retention window. Per-app totals are shown below.")
                        .font(t.kit.ty.small)
                        .color(t.text_muted),
                ),
        );
    } else {
        pane = pane.child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text("Hourly volume (UTC)")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                )
                .child(stacked_usage_chart::<AppState>(
                    "day-detail-hourly-chart",
                    &detail.hourly_buckets,
                    112.0,
                    ("00:00", "12:00", "23:00"),
                    detail.hourly_hovered,
                    None,
                    |state: &mut AppState, idx| {
                        if let Some(d) = state.selected_day.as_mut() {
                            d.hourly_hovered = idx;
                        }
                    },
                    None::<fn(&mut AppState, usize)>,
                    t,
                )),
        );
    }

    // Per-app table for the selected day
    let mut apps_block = col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Applications on this day")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                )
                .child(
                    text("Click an app to filter")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        );

    if detail.apps.is_empty() {
        apps_block = apps_block.child(
            el().w_full().py(12.0).child(
                text("No recorded application traffic on this day.")
                    .font(t.kit.ty.small)
                    .color(t.text_muted),
            ),
        );
    } else {
        let day_sum: u64 = detail
            .apps
            .iter()
            .map(|a| a.bytes_down.saturating_add(a.bytes_up))
            .sum::<u64>()
            .max(1);
        let cols_hdr = row()
            .w_full()
            .h(26.0)
            .gap(8.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .child(
                el().grow(1.0).min_w(0.0).child(
                    text("Application")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
            )
            .child(
                row().w(44.0).justify_end().child(
                    text("Share")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
            )
            .child(
                row().w(72.0).justify_end().child(
                    text("Down")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
            )
            .child(
                row().w(68.0).justify_end().child(
                    text("Up")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
            )
            .child(
                row().w(74.0).justify_end().child(
                    text("Total")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
            );
        apps_block = apps_block.child(cols_hdr);
        for app in &detail.apps {
            apps_block = apps_block.child(compact_day_app_row(s, app, day_sum, t));
        }
    }

    pane.child(apps_block)
}

fn compact_day_app_row(
    s: &AppState,
    app: &AppUsageSummary,
    grand_total: u64,
    t: &NetTheme,
) -> El {
    let key = app.app_key.0.clone();
    let name = app.display_name.clone();
    let total = app.bytes_down.saturating_add(app.bytes_up);
    let pct = ((total as f64 / grand_total as f64) * 100.0).clamp(0.0, 100.0);
    let filtered = s.usage_filter_app.as_ref().is_some_and(|(k, _)| k == &key);
    let px = s.icons.get(&key, app.exe_path.as_deref());
    let click_key = key.clone();
    let click_name = name.clone();

    row()
        .key(format!("day-app-{key}"))
        .cursor(Cursor::Pointer)
        .w_full()
        .h(36.0)
        .gap(8.0)
        .center_y()
        .fill(if filtered {
            t.bg_card_selected
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.bg_card_hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .on_press(move |state: &mut AppState| {
            state.toggle_usage_app_filter(&click_key, &click_name);
        })
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(
                    el().size(18.0, 18.0)
                        .radius(3.0)
                        .pixels_fit(px, SurfaceFit::Fit),
                )
                .child(
                    text(name)
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        )
        .child(
            row().w(44.0).justify_end().child(
                text(format!("{pct:.0}%"))
                    .font(t.ty_num_small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(72.0).justify_end().child(
                text(format_bytes(app.bytes_down))
                    .font(t.ty_num_small)
                    .color(t.text_secondary)
                    .single_line(),
            ),
        )
        .child(
            row().w(68.0).justify_end().child(
                text(format_bytes(app.bytes_up))
                    .font(t.ty_num_small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(74.0).justify_end().child(
                text(format_bytes(total))
                    .font(t.ty_num)
                    .color(t.text_primary)
                    .single_line(),
            ),
        )
}

fn top_apps_card(s: &AppState, t: &NetTheme) -> El {
    let header = row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Top applications (selected range)")
                .font(t.ty_section)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text("Click row to filter chart & daily list")
                .font(t.kit.ty.small)
                .color(t.text_muted)
                .single_line(),
        );

    let mut body = col().w_full();
    if s.usage_top_apps.is_empty() {
        body = body.child(
            col().w_full().center().padding(22.0).child(
                text("No recorded usage for this range.")
                    .font(t.kit.ty.ui)
                    .color(t.text_muted),
            ),
        );
    } else {
        let sum: u64 = s
            .usage_top_apps
            .iter()
            .map(|a| a.bytes_down.saturating_add(a.bytes_up))
            .sum::<u64>()
            .max(1);
        for app in &s.usage_top_apps {
            body = body.child(top_app_row(s, app, sum, t));
        }
    }

    col()
        .key("usage-top-apps-card")
        .w_full()
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(header)
        .child(body)
}

fn top_app_row(
    s: &AppState,
    app: &AppUsageSummary,
    grand_total: u64,
    t: &NetTheme,
) -> El {
    let key = app.app_key.0.clone();
    let name = app.display_name.clone();
    let total = app.bytes_down.saturating_add(app.bytes_up);
    let pct = ((total as f64 / grand_total as f64) * 100.0).clamp(0.0, 100.0);
    let filtered = s.usage_filter_app.as_ref().is_some_and(|(k, _)| k == &key);
    let px = s.icons.get(&key, app.exe_path.as_deref());

    let click_key = key.clone();
    let click_name = name.clone();

    row()
        .key(format!("top-app-{key}"))
        .cursor(Cursor::Pointer)
        .w_full()
        .h(42.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .fill(if filtered {
            t.bg_card_selected
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(if filtered {
            t.bg_card_selected
        } else {
            t.bg_card_hover
        })
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .on_press(move |state: &mut AppState| {
            state.toggle_usage_app_filter(&click_key, &click_name);
        })
        .child(
            el().size(20.0, 20.0)
                .radius(4.0)
                .pixels_fit(px, SurfaceFit::Fit),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(name)
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .truncate(),
                )
                .child(
                    text(
                        app.exe_path
                            .as_deref()
                            .unwrap_or(app.app_key.0.as_str())
                            .to_string(),
                    )
                    .font(t.ty_mono_path)
                    .color(t.text_muted)
                    .truncate(),
                ),
        )
        .child(
            row()
                .w(124.0)
                .gap(8.0)
                .center_y()
                .child(
                    row()
                        .w(80.0)
                        .h(3.0)
                        .fill(t.border_subtle)
                        .child(
                            el().w((80.0 * (pct as f32 / 100.0)).clamp(2.0, 80.0))
                                .h_full()
                                .fill(t.accent_down),
                        ),
                )
                .child(
                    text(format!("{pct:.0}%"))
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .w(34.0)
                        .single_line(),
                ),
        )
        .child(
            row().w(84.0).justify_end().child(
                text(format_bytes(app.bytes_down))
                    .font(t.ty_num_small)
                    .color(t.text_secondary)
                    .single_line(),
            ),
        )
        .child(
            row().w(80.0).justify_end().child(
                text(format_bytes(app.bytes_up))
                    .font(t.ty_num_small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(86.0).justify_end().child(
                text(format_bytes(total))
                    .font(t.ty_num)
                    .color(t.text_primary)
                    .single_line(),
            ),
        )
}
