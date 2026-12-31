//! Rules & Global Limits screen (Signal Scope): machine-wide caps and
//! persisted per-application rule table.

use protocol::Rule;
use rune::{El, SurfaceFit, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, SegmentedControl, Switch, TextInput,
};

use crate::format::format_speed;
use crate::state::AppState;
use crate::theme::NetTheme;

/// Renders the Signal Scope Rules & Global Limits page.
pub fn rules_page(s: &AppState, t: &NetTheme) -> El {
    col()
        .key("rules-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .child(global_limit_card(s, t))
        .child(saved_rules_card(s, t))
}

fn global_limit_card(s: &AppState, t: &NetTheme) -> El {
    let inputs = row()
        .w_full()
        .gap(16.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text("Total download limit")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.global_down_edit)
                                .label("Total download limit")
                                .placeholder("Unlimited")
                                .disabled(!s.connected)
                                .on_edit(|state: &mut AppState| {
                                    &mut state.global_down_edit
                                })
                                .build(&t.kit)
                                .key("global-down-input")
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(
                            SegmentedControl::new(
                                &["KB/s", "MB/s"],
                                Some(s.global_down_unit),
                            )
                            .key("global-down-unit")
                            .fit()
                            .aria_disabled(!s.connected)
                            .on_pick(|state: &mut AppState, idx, _| {
                                state.global_down_unit = idx;
                            })
                            .build(&t.kit),
                        ),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text("Total upload limit")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.global_up_edit)
                                .label("Total upload limit")
                                .placeholder("Unlimited")
                                .disabled(!s.connected)
                                .on_edit(|state: &mut AppState| {
                                    &mut state.global_up_edit
                                })
                                .build(&t.kit)
                                .key("global-up-input")
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .child(
                            SegmentedControl::new(
                                &["KB/s", "MB/s"],
                                Some(s.global_up_unit),
                            )
                            .key("global-up-unit")
                            .fit()
                            .aria_disabled(!s.connected)
                            .on_pick(|state: &mut AppState, idx, _| {
                                state.global_up_unit = idx;
                            })
                            .build(&t.kit),
                        ),
                ),
        );

    let actions = row()
        .w_full()
        .justify_end()
        .gap(8.0)
        .child(
            Button::new("Clear global limit")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Regular)
                .disabled(!s.connected)
                .on_press(|state: &mut AppState| state.clear_global_limit())
                .build(&t.kit)
                .key("clear-global-limit"),
        )
        .child(
            Button::new("Save global limit")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .disabled(!s.connected)
                .on_press(|state: &mut AppState| state.save_global_limit())
                .build(&t.kit)
                .key("save-global-limit"),
        );

    col()
        .key("global-limit-card")
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .child(
            col()
                .gap(2.0)
                .child(
                    text("Global bandwidth limits")
                        .font(t.ty_section)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text("Applies across all applications simultaneously. Leave empty for unlimited.")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        )
        .child(inputs)
        .child(actions)
}

fn saved_rules_card(s: &AppState, t: &NetTheme) -> El {
    let mut sorted: Vec<&Rule> = s.rules.values().collect();
    sorted.sort_by(|a, b| a.app_key.0.cmp(&b.app_key.0));

    let header = row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Saved application rules")
                .font(t.ty_section)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text(format!("{} saved", sorted.len()))
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    let cols_hdr = row()
        .w_full()
        .h(30.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text("Application")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            el().w(78.0).child(
                text("Mode")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(94.0).justify_end().child(
                text("Down limit")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(94.0).justify_end().child(
                text("Up limit")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(54.0).justify_end().child(
                text("Active")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(118.0).justify_end().child(
                text("Actions")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        );

    let body = if sorted.is_empty() {
        col().w_full().grow(1.0).center().padding(28.0).child(
            text("No saved rules yet. Click Limit or Block on any app from the Live view.")
                .font(t.kit.ty.ui)
                .color(t.text_muted),
        )
    } else {
        let mut list = col().w_full();
        for rule in sorted {
            list = list.child(rule_row(s, rule, t));
        }
        t.kit.scroll_bar(
            col()
                .key("rules-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(list),
        )
    };

    col()
        .key("saved-rules-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(header)
        .child(cols_hdr)
        .child(body)
}

fn rule_row(s: &AppState, rule: &Rule, t: &NetTheme) -> El {
    let key = rule.app_key.0.clone();
    let name = s.display_name_for(&key);
    let exe = s.exe_path_for(&key);
    let px = s.icons.get(&key, exe);
    let running = s.apps.iter().any(|a| a.app_key.0 == key);
    let unit = s.settings.speed_unit;

    let (mode_label, mode_bg, mode_fg) = if !rule.enabled {
        ("Disabled", t.pill_neutral_bg, t.pill_neutral_fg)
    } else if rule.blocked {
        ("Blocked", t.accent_danger_bg, t.accent_danger)
    } else {
        ("Limited", t.accent_positive_bg, t.accent_positive)
    };

    let down_text = if rule.blocked {
        "—".to_string()
    } else if let Some(bps) = rule.down_limit_bps {
        format_speed(bps, unit)
    } else {
        "Unlimited".to_string()
    };

    let up_text = if rule.blocked {
        "—".to_string()
    } else if let Some(bps) = rule.up_limit_bps {
        format_speed(bps, unit)
    } else {
        "Unlimited".to_string()
    };

    let key_toggle = key.clone();
    let key_edit = key.clone();
    let key_del = key.clone();
    let next_enabled = !rule.enabled;

    row()
        .key(format!("rule-row-{key}"))
        .w_full()
        .h(52.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .hover_fill(t.bg_card_hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .child(
                    el().size(22.0, 22.0)
                        .radius(4.0)
                        .pixels_fit(px, SurfaceFit::Fit),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            row()
                                .gap(8.0)
                                .center_y()
                                .child(
                                    text(name)
                                        .font(t.kit.ty.ui_medium)
                                        .color(t.text_primary)
                                        .single_line(),
                                )
                                .child(
                                    text(if running {
                                        "Running"
                                    } else {
                                        "Offline"
                                    })
                                    .font(t.kit.ty.small)
                                    .color(if running {
                                        t.accent_positive
                                    } else {
                                        t.text_muted
                                    })
                                    .single_line(),
                                ),
                        )
                        .child(
                            text(key.clone())
                                .font(t.ty_mono_path)
                                .color(t.text_muted)
                                .truncate(),
                        ),
                ),
        )
        .child(
            row().w(78.0).center_y().child(
                el().px(7.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(mode_bg)
                    .child(
                        text(mode_label)
                            .font(t.kit.ty.small_medium)
                            .color(mode_fg)
                            .single_line(),
                    ),
            ),
        )
        .child(
            row().w(94.0).justify_end().child(
                text(down_text)
                    .font(t.ty_num)
                    .color(if rule.down_limit_bps.is_some() && !rule.blocked {
                        t.text_primary
                    } else {
                        t.text_muted
                    })
                    .single_line(),
            ),
        )
        .child(
            row().w(94.0).justify_end().child(
                text(up_text)
                    .font(t.ty_num_small)
                    .color(if rule.up_limit_bps.is_some() && !rule.blocked {
                        t.text_secondary
                    } else {
                        t.text_muted
                    })
                    .single_line(),
            ),
        )
        .child(
            row().w(54.0).justify_end().child(
                Switch::new(rule.enabled)
                    .key(format!("rule-en-{key}"))
                    .label("Enable rule")
                    .hide_label()
                    .disabled(!s.connected)
                    .on_toggle(move |state: &mut AppState| {
                        state.toggle_rule_enabled(&key_toggle, next_enabled);
                    })
                    .build(&t.kit),
            ),
        )
        .child(
            row()
                .w(118.0)
                .gap(6.0)
                .justify_end()
                .center_y()
                .child(
                    Button::new("Edit")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .disabled(!s.connected)
                        .on_press(move |state: &mut AppState| {
                            state.open_limit_dialog(&key_edit);
                        })
                        .build(&t.kit)
                        .key(format!("rule-edit-{key}")),
                )
                .child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .disabled(!s.connected)
                        .on_press(move |state: &mut AppState| {
                            state.remove_rule(&key_del);
                        })
                        .build(&t.kit)
                        .key(format!("rule-del-{key}")),
                ),
        )
}
