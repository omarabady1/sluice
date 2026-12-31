//! Live traffic screen (Signal Scope): compact dual-trace oscilloscope hero,
//! virtualized per-app table with right-aligned mono digits, and anchored
//! per-app trace inspector.

use std::borrow::Cow;

use protocol::AppTraffic;
use rune::{Cursor, El, SurfaceFit, col, el, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, Checkbox, ControlSize, Switch, TextInput,
};

use crate::charts::live_speed_chart;
use crate::format::{format_bytes, format_speed};
use crate::state::{AppState, RuleBadgeKind, SortCol, format_pids};
use crate::theme::{NetTheme, icons};

const ROW_HEIGHT: f32 = 40.0;

/// Renders the Signal Scope Live Traffic page.
pub fn live_page(s: &AppState, t: &'static NetTheme) -> El {
    let mut root = col()
        .key("live-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(hero_card(s, t))
        .child(apps_table_card(s, t));

    if let Some(sel_key) = s.selected_app_key.as_deref() {
        root = root.child(inspector_card(s, sel_key, t));
    }

    root
}

fn hero_card(s: &AppState, t: &NetTheme) -> El {
    let unit = s.settings.speed_unit;
    let (down_val, down_unit) = split_speed_parts(s.total_down_bps, unit);
    let (up_val, up_unit) = split_speed_parts(s.total_up_bps, unit);

    let header = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(
            row()
                .gap(28.0)
                .center_y()
                .child(inline_rate_readout(
                    "Download", &down_val, &down_unit, t,
                ))
                .child(inline_rate_readout("Upload", &up_val, &up_unit, t)),
        )
        .child(
            row()
                .gap(14.0)
                .center_y()
                .child(legend_item("Down", t.accent_down, t))
                .child(legend_item("Up", t.accent_up, t))
                .child(
                    text("5m window · 1 Hz")
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        );

    col()
        .key("live-hero")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(header)
        .child(live_speed_chart(
            "total-speed-chart",
            &s.total_chart_shape,
            s.total_chart_ceil.get(),
            unit,
            126.0,
            false,
            t,
        ))
}

fn inline_rate_readout(
    label: &str,
    value: &str,
    unit: &str,
    t: &NetTheme,
) -> El {
    row()
        .gap(8.0)
        .items_baseline()
        .child(
            text(label.to_string())
                .font(t.kit.ty.small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text(value.to_string())
                .font(t.ty_kpi)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text(unit.to_string())
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        )
}

fn legend_item(label: &str, color: rune::Color, t: &NetTheme) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(
            text(label.to_string())
                .font(t.kit.ty.small)
                .color(t.text_secondary)
                .single_line(),
        )
}

fn split_speed_parts(bps: u64, unit: protocol::SpeedUnit) -> (String, String) {
    let formatted = format_speed(bps, unit);
    if let Some((num, suffix)) = formatted.split_once(' ') {
        (num.to_string(), suffix.to_string())
    } else {
        (formatted, String::new())
    }
}

fn apps_table_card(s: &AppState, t: &'static NetTheme) -> El {
    let visible_count = s.visible_live_app_count();
    let count_label = if visible_count == 1 {
        "1 process".to_string()
    } else {
        format!("{visible_count} processes")
    };

    let toolbar = row()
        .w_full()
        .px(14.0)
        .py(9.0)
        .gap(12.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    row()
                        .w(232.0)
                        .h(30.0)
                        .px(8.0)
                        .gap(6.0)
                        .center_y()
                        .radius(4.0)
                        .fill(t.bg_well)
                        .border(1.0, t.border_control)
                        .child(icon(&icons::SEARCH, 13.0).color(t.text_muted))
                        .child(
                            TextInput::new(&s.search_edit)
                                .label("Filter applications")
                                .placeholder("Filter applications")
                                .plain()
                                .on_edit(|state: &mut AppState| {
                                    &mut state.search_edit
                                })
                                .build(&t.kit)
                                .key("live-search")
                                .grow(1.0)
                                .min_w(0.0),
                        ),
                )
                .child(
                    Checkbox::new(s.active_only)
                        .label("Active only")
                        .on_toggle(|state: &mut AppState| {
                            state.active_only = !state.active_only;
                        })
                        .build(&t.kit),
                )
                .child(
                    text(count_label)
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        )
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(
                    text("Pause all limits")
                        .font(t.kit.ty.small_medium)
                        .color(if s.paused {
                            t.accent_warn
                        } else {
                            t.text_secondary
                        })
                        .single_line(),
                )
                .child(
                    Switch::new(s.paused)
                        .key("pause-all-switch")
                        .label("Pause all limits")
                        .hide_label()
                        .disabled(!s.connected)
                        .on_toggle(|state: &mut AppState| {
                            let next = !state.paused;
                            state.set_paused(next);
                        })
                        .build(&t.kit),
                ),
        );

    let header_row = row()
        .w_full()
        .h(32.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(sort_header(s, SortCol::App, "Application", None, false, t))
        .child(sort_header(
            s,
            SortCol::Download,
            "Download",
            Some(96.0),
            true,
            t,
        ))
        .child(sort_header(
            s,
            SortCol::Upload,
            "Upload",
            Some(92.0),
            true,
            t,
        ))
        .child(sort_header(
            s,
            SortCol::SessionDown,
            "Session down",
            Some(92.0),
            true,
            t,
        ))
        .child(sort_header(
            s,
            SortCol::SessionUp,
            "Session up",
            Some(84.0),
            true,
            t,
        ))
        .child(
            el().w(188.0).pl(6.0).child(
                text("Rule")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(136.0).justify_end().child(
                text("Actions")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        );

    let list_body = if visible_count == 0 {
        let msg = if !s.connected {
            "Waiting for Sluice service..."
        } else if !s.search_edit.text.trim().is_empty() || s.active_only {
            "No applications match the current filter."
        } else {
            "No network traffic observed yet."
        };
        col().w_full().grow(1.0).center().padding(24.0).child(
            text(msg)
                .font(t.kit.ty.ui)
                .color(t.text_muted)
                .single_line(),
        )
    } else {
        t.kit.scroll_bar(
            col()
                .key("live-apps-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(col().w_full().virtual_rows(
                    visible_count,
                    ROW_HEIGHT,
                    |state: &AppState, idx| -> Cow<'_, str> {
                        state
                            .visible_live_app_at(idx)
                            .map(|a| Cow::Borrowed(a.app_key.0.as_str()))
                            .unwrap_or(Cow::Borrowed(""))
                    },
                    move |state: &AppState, idx| {
                        state
                            .visible_live_app_at(idx)
                            .map(|app| app_row(state, app, t))
                            .unwrap_or_else(|| el().h(ROW_HEIGHT))
                    },
                )),
        )
    };

    col()
        .key("live-table-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(toolbar)
        .child(header_row)
        .child(list_body)
}

fn sort_header(
    s: &AppState,
    col_id: SortCol,
    title: &str,
    width: Option<f32>,
    align_right: bool,
    t: &NetTheme,
) -> El {
    let active = s.sort_col == col_id;
    let label = if active {
        format!("{title} {}", if s.sort_desc { "↓" } else { "↑" })
    } else {
        title.to_string()
    };
    let mut r = row()
        .key(format!("sort-{col_id:?}"))
        .cursor(Cursor::Pointer)
        .center_y()
        .on_press(move |state: &mut AppState| state.click_sort(col_id))
        .child(
            text(label)
                .font(if active {
                    t.kit.ty.small_medium
                } else {
                    t.kit.ty.small
                })
                .color(if active { t.text_primary } else { t.text_muted })
                .single_line(),
        );
    if align_right {
        r = r.justify_end();
    }
    match width {
        Some(w) => r.w(w),
        None => r.grow(1.0).min_w(0.0),
    }
}

fn app_row(s: &AppState, app: &AppTraffic, t: &NetTheme) -> El {
    let key = app.app_key.0.clone();
    let selected = s.selected_app_key.as_deref() == Some(key.as_str());
    let rule = s.rules.get(&key);
    let is_blocked = rule.is_some_and(|r| r.blocked && r.enabled);
    let (rule_label, badge_kind) = match rule {
        Some(r) => s.summarize_rule(r),
        None => ("—".to_string(), RuleBadgeKind::None),
    };
    let unit = s.settings.speed_unit;
    let px = s.icons.get(&key, app.exe_path.as_deref());

    let badge = match badge_kind {
        RuleBadgeKind::None => el().w(188.0).pl(6.0).child(
            text("—")
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        ),
        RuleBadgeKind::Active
        | RuleBadgeKind::Danger
        | RuleBadgeKind::Muted => {
            let (bg, fg) = match badge_kind {
                RuleBadgeKind::Danger => (t.accent_danger_bg, t.accent_danger),
                RuleBadgeKind::Active => {
                    (t.accent_positive_bg, t.accent_positive)
                }
                _ => (t.pill_neutral_bg, t.pill_neutral_fg),
            };
            row().w(188.0).pl(6.0).center_y().child(
                el().px(7.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(bg)
                    .max_w(180.0)
                    .child(
                        text(rule_label)
                            .font(t.ty_num_small)
                            .color(fg)
                            .truncate(),
                    ),
            )
        }
    };

    let key_select = key.clone();
    let key_block = key.clone();
    let key_limit = key.clone();

    let sel_bar = el().w(2.0).h_full().fill(if selected {
        t.accent_down
    } else {
        rune::Color::TRANSPARENT
    });

    row()
        .key(format!("live-row-{key}"))
        .cursor(Cursor::Pointer)
        .w_full()
        .h(ROW_HEIGHT)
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
        .on_press(move |state: &mut AppState| {
            state.toggle_inspector(&key_select)
        })
        .child(sel_bar)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pl(12.0)
                .gap(10.0)
                .center_y()
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(9.0)
                        .center_y()
                        .child(
                            el().size(20.0, 20.0)
                                .radius(4.0)
                                .pixels_fit(px, SurfaceFit::Fit),
                        )
                        .child(
                            text(app.display_name.clone())
                                .font(t.kit.ty.ui_medium)
                                .color(t.text_primary)
                                .truncate()
                                .grow(1.0)
                                .min_w(0.0),
                        ),
                )
                .child(
                    row().w(96.0).justify_end().child(
                        text(format_speed(app.down_bps, unit))
                            .font(t.ty_num)
                            .color(if app.down_bps > 0 {
                                t.text_primary
                            } else {
                                t.text_muted
                            })
                            .single_line(),
                    ),
                )
                .child(
                    row().w(92.0).justify_end().child(
                        text(format_speed(app.up_bps, unit))
                            .font(t.ty_num_small)
                            .color(if app.up_bps > 0 {
                                t.text_secondary
                            } else {
                                t.text_muted
                            })
                            .single_line(),
                    ),
                )
                .child(
                    row().w(92.0).justify_end().child(
                        text(format_bytes(app.session_down))
                            .font(t.ty_num_small)
                            .color(t.text_secondary)
                            .single_line(),
                    ),
                )
                .child(
                    row().w(84.0).justify_end().child(
                        text(format_bytes(app.session_up))
                            .font(t.ty_num_small)
                            .color(t.text_secondary)
                            .single_line(),
                    ),
                )
                .child(badge)
                .child(
                    row()
                        .w(136.0)
                        .gap(6.0)
                        .justify_end()
                        .center_y()
                        .child(
                            Button::new(if is_blocked {
                                "Unblock"
                            } else {
                                "Block"
                            })
                            .variant(if is_blocked {
                                ButtonVariant::Danger
                            } else {
                                ButtonVariant::Outline
                            })
                            .control_size(ControlSize::Small)
                            .disabled(!s.connected)
                            .on_press(move |state: &mut AppState| {
                                state.toggle_block_app(&key_block);
                            })
                            .build(&t.kit)
                            .key(format!("block-{key}")),
                        )
                        .child(
                            Button::new("Limit")
                                .variant(ButtonVariant::Outline)
                                .control_size(ControlSize::Small)
                                .disabled(!s.connected)
                                .on_press(move |state: &mut AppState| {
                                    state.open_limit_dialog(&key_limit);
                                })
                                .build(&t.kit)
                                .key(format!("limit-{key}")),
                        ),
                ),
        )
}

fn inspector_card(s: &AppState, app_key: &str, t: &NetTheme) -> El {
    let app = s.apps.iter().find(|a| a.app_key.0 == app_key);
    let name = app
        .map(|a| a.display_name.clone())
        .unwrap_or_else(|| s.display_name_for(app_key));
    let exe_path = app
        .and_then(|a| a.exe_path.as_deref())
        .or_else(|| s.exe_path_for(app_key));
    let path_str = exe_path.unwrap_or(app_key).to_string();
    let pids = app
        .map(|a| format_pids(&a.pids))
        .unwrap_or_else(|| "—".into());
    let px = s.icons.get(app_key, exe_path);

    col()
        .key("live-inspector")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(6.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .gap(10.0)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(9.0)
                        .center_y()
                        .child(
                            el().size(18.0, 18.0)
                                .radius(4.0)
                                .pixels_fit(px, SurfaceFit::Fit),
                        )
                        .child(
                            text(name)
                                .font(t.kit.ty.ui_medium)
                                .color(t.text_primary)
                                .single_line(),
                        )
                        .child(
                            text(path_str)
                                .font(t.ty_mono_path)
                                .color(t.text_muted)
                                .truncate()
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(
                            el().px(7.0)
                                .py(2.0)
                                .radius(4.0)
                                .fill(t.pill_neutral_bg)
                                .child(
                                    text(format!("PID {pids}"))
                                        .font(t.ty_num_small)
                                        .color(t.pill_neutral_fg)
                                        .single_line(),
                                ),
                        ),
                )
                .child(
                    Button::new("Close")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .leading(icon(&icons::CLOSE, 12.0).color(t.text_muted))
                        .on_press(|state: &mut AppState| {
                            state.selected_app_key = None;
                        })
                        .build(&t.kit)
                        .key("close-inspector"),
                ),
        )
        .child(live_speed_chart(
            "inspector-speed-chart",
            &s.inspector_chart_shape,
            s.inspector_chart_ceil.get(),
            s.settings.speed_unit,
            78.0,
            true,
            t,
        ))
}
