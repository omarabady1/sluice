//! Usage Alerts screen (Signal Scope): byte-threshold rules, configured list,
//! and recent session triggers.

use protocol::{AlertPeriod, AlertRule, AppKey};
use rune::{El, SurfaceFit, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, SegmentedControl, Select, Switch,
    TextInput,
};

use crate::format::{format_alert_period, format_bytes, format_utc_hms};
use crate::state::AppState;
use crate::theme::NetTheme;

/// Renders the Signal Scope Usage Alerts page.
pub fn alerts_page(s: &AppState, t: &NetTheme, layer: &mut Vec<El>) -> El {
    let mut content = col()
        .key("alerts-content")
        .w_full()
        .gap(12.0)
        .pb(12.0)
        .child(create_alert_card(s, t, layer))
        .child(configured_alerts_card(s, t));

    if !s.recent_fired.is_empty() {
        content = content.child(recent_fired_card(s, t));
    }

    t.kit.scroll_bar(
        col()
            .key("alerts-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .child(content),
    )
}

fn create_alert_card(s: &AppState, t: &NetTheme, layer: &mut Vec<El>) -> El {
    let targets = s.sorted_known_app_options();
    let labels: Vec<String> =
        targets.iter().map(|(_, name)| name.clone()).collect();
    let current_label = targets
        .iter()
        .find(|(k, _)| *k == s.alert_draft_target_key)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| "All applications (Total)".to_string());

    let targets_for_pick = targets.clone();
    let scope_select = Select::new("alert-scope", &labels)
        .current(Some(current_label.as_str()))
        .open(s.open_select == Some("alert-scope"))
        .on_toggle(|state: &mut AppState| {
            state.open_select = if state.open_select == Some("alert-scope") {
                None
            } else {
                Some("alert-scope")
            };
        })
        .on_close(|state: &mut AppState| {
            if state.open_select == Some("alert-scope") {
                state.open_select = None;
            }
        })
        .on_choose(move |state: &mut AppState, chosen: &str, _| {
            state.open_select = None;
            if let Some((key, _)) =
                targets_for_pick.iter().find(|(_, name)| name == chosen)
            {
                state.alert_draft_target_key = key.clone();
            }
        })
        .build(&t.kit, layer);

    let period_idx = match s.alert_draft_period {
        AlertPeriod::Daily => 0,
        AlertPeriod::Weekly => 1,
        AlertPeriod::Monthly => 2,
    };

    let form_row = row()
        .w_full()
        .gap(12.0)
        .items_end()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text("Scope")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(scope_select),
        )
        .child(
            col()
                .gap(6.0)
                .child(
                    text("Period")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    SegmentedControl::new(
                        &["Daily", "Weekly", "Monthly"],
                        Some(period_idx),
                    )
                    .key("alert-period-seg")
                    .fit()
                    .on_pick(|state: &mut AppState, idx, _| {
                        state.alert_draft_period = match idx {
                            0 => AlertPeriod::Daily,
                            1 => AlertPeriod::Weekly,
                            _ => AlertPeriod::Monthly,
                        };
                    })
                    .build(&t.kit),
                ),
        )
        .child(
            col()
                .gap(6.0)
                .child(
                    text("Threshold")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.alert_draft_threshold_edit)
                                .label("Threshold")
                                .placeholder("e.g. 5")
                                .on_edit(|state: &mut AppState| {
                                    &mut state.alert_draft_threshold_edit
                                })
                                .build(&t.kit)
                                .key("alert-threshold-input")
                                .w(88.0),
                        )
                        .child(
                            SegmentedControl::new(
                                &["MB", "GB"],
                                Some(s.alert_draft_threshold_unit),
                            )
                            .key("alert-unit-seg")
                            .fit()
                            .on_pick(|state: &mut AppState, idx, _| {
                                state.alert_draft_threshold_unit = idx;
                            })
                            .build(&t.kit),
                        ),
                ),
        )
        .child(
            Button::new("Add alert")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .disabled(!s.connected && !s.demo_mode)
                .on_press(|state: &mut AppState| state.add_alert())
                .build(&t.kit)
                .key("add-alert-btn"),
        );

    col()
        .key("create-alert-card")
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
                    text("Create data-usage alert")
                        .font(t.ty_section)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text("Sends a native Windows notification once per period when combined download + upload exceeds threshold.")
                        .font(t.kit.ty.small)
                        .color(t.text_muted),
                ),
        )
        .child(form_row)
}

fn configured_alerts_card(s: &AppState, t: &NetTheme) -> El {
    let header = row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Configured alerts")
                .font(t.ty_section)
                .color(t.text_primary)
                .single_line(),
        )
        .child(
            text(format!("{} total", s.alerts.len()))
                .font(t.ty_num_small)
                .color(t.text_muted)
                .single_line(),
        );

    let cols_hdr = row()
        .w_full()
        .h(28.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text("Target")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            el().w(76.0).child(
                text("Period")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        )
        .child(
            row().w(90.0).justify_end().child(
                text("Threshold")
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
            row().w(68.0).justify_end().child(
                text("Actions")
                    .font(t.kit.ty.small)
                    .color(t.text_muted)
                    .single_line(),
            ),
        );

    let mut body = col().w_full();
    if s.alerts.is_empty() {
        body = body.child(
            col().w_full().center().padding(24.0).child(
                text("No usage alerts configured yet.")
                    .font(t.kit.ty.ui)
                    .color(t.text_muted),
            ),
        );
    } else {
        for alert in &s.alerts {
            body = body.child(alert_row(s, alert, t));
        }
    }

    col()
        .key("configured-alerts-card")
        .w_full()
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(header)
        .child(cols_hdr)
        .child(body)
}

fn alert_row(s: &AppState, alert: &AlertRule, t: &NetTheme) -> El {
    let (target_name, subtitle, icon_key, exe_path) = match &alert.app_key {
        Some(key) => {
            let exe = s.exe_path_for(&key.0);
            (
                s.display_name_for(&key.0),
                exe.unwrap_or(key.0.as_str()).to_string(),
                key.0.as_str(),
                exe,
            )
        }
        None => (
            "All applications (Total)".to_string(),
            "Combined machine download + upload".to_string(),
            AppKey::SYSTEM,
            None,
        ),
    };
    let px = s.icons.get(icon_key, exe_path);
    let id = alert.id;
    let next_en = !alert.enabled;

    row()
        .key(format!("alert-row-{id}"))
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
                            text(target_name)
                                .font(t.kit.ty.ui_medium)
                                .color(t.text_primary)
                                .single_line(),
                        )
                        .child(
                            text(subtitle)
                                .font(t.ty_mono_path)
                                .color(t.text_muted)
                                .truncate(),
                        ),
                ),
        )
        .child(
            row().w(76.0).center_y().child(
                el().px(7.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(t.pill_neutral_bg)
                    .child(
                        text(format_alert_period(alert.period))
                            .font(t.kit.ty.small_medium)
                            .color(t.pill_neutral_fg)
                            .single_line(),
                    ),
            ),
        )
        .child(
            row().w(90.0).justify_end().child(
                text(format_bytes(alert.threshold_bytes))
                    .font(t.ty_num)
                    .color(t.text_primary)
                    .single_line(),
            ),
        )
        .child(
            row().w(54.0).justify_end().child(
                Switch::new(alert.enabled)
                    .key(format!("alert-en-{id}"))
                    .label("Enable alert")
                    .hide_label()
                    .disabled(!s.connected && !s.demo_mode)
                    .on_toggle(move |state: &mut AppState| {
                        state.toggle_alert_enabled(id, next_en);
                    })
                    .build(&t.kit),
            ),
        )
        .child(
            row().w(68.0).justify_end().child(
                Button::new("Delete")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Small)
                    .disabled(!s.connected && !s.demo_mode)
                    .on_press(move |state: &mut AppState| {
                        state.delete_alert(id);
                    })
                    .build(&t.kit)
                    .key(format!("alert-del-{id}")),
            ),
        )
}

fn recent_fired_card(s: &AppState, t: &NetTheme) -> El {
    let header = row()
        .w_full()
        .px(16.0)
        .py(9.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Triggered in this session")
                .font(t.kit.ty.ui_medium)
                .color(t.accent_warn)
                .single_line(),
        )
        .child(
            Button::new("Clear")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|state: &mut AppState| state.recent_fired.clear())
                .build(&t.kit)
                .key("clear-recent-fired"),
        );

    let mut list = col().w_full();
    for (idx, evt) in s.recent_fired.iter().enumerate() {
        list = list.child(
            row()
                .key(format!("fired-{idx}"))
                .w_full()
                .h(40.0)
                .px(16.0)
                .gap(10.0)
                .center_y()
                .justify_between()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            el().px(6.0)
                                .py(2.0)
                                .radius(4.0)
                                .fill(t.accent_warn_bg)
                                .child(
                                    text(format_alert_period(evt.period))
                                        .font(t.kit.ty.small_medium)
                                        .color(t.accent_warn)
                                        .single_line(),
                                ),
                        )
                        .child(
                            text(evt.display_name.clone())
                                .font(t.kit.ty.ui_medium)
                                .color(t.text_primary)
                                .single_line(),
                        )
                        .child(
                            text(format!(
                                "used {} (threshold {})",
                                format_bytes(evt.used_bytes),
                                format_bytes(evt.threshold_bytes)
                            ))
                            .font(t.ty_num_small)
                            .color(t.text_secondary)
                            .single_line(),
                        ),
                )
                .child(
                    text(format_utc_hms(evt.timestamp_ms))
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        );
    }

    col()
        .key("recent-fired-card")
        .w_full()
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
        .clip_rounded(4.0)
        .child(header)
        .child(list)
}
