//! Modal dialog (Signal Scope) for configuring per-application download/upload
//! bandwidth limits, blocking, and enable state.

use rune::{El, SurfaceFit, TextEdit, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, Dialog, SegmentedControl, Switch,
    TextInput,
};

use crate::state::AppState;
use crate::theme::NetTheme;

/// Mounts the per-app Limit modal dialog into `layer` when open.
pub fn limit_dialog(s: &AppState, t: &NetTheme, layer: &mut Vec<El>) {
    let Some(dlg) = s.limit_dialog.as_ref() else {
        return;
    };

    let px = s.icons.get(&dlg.app_key, dlg.exe_path.as_deref());
    let subtitle = dlg
        .exe_path
        .as_deref()
        .unwrap_or(dlg.app_key.as_str())
        .to_string();

    let app_header = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .padding(10.0)
        .radius(4.0)
        .fill(t.bg_well)
        .border(1.0, t.border)
        .child(
            el().size(28.0, 28.0)
                .radius(4.0)
                .pixels_fit(px, SurfaceFit::Fit),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(dlg.display_name.clone())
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
        );

    let presets = row()
        .w_full()
        .gap(6.0)
        .child(preset_btn("256 KB/s", "256", 0, dlg.blocked, t))
        .child(preset_btn("1 MB/s", "1", 1, dlg.blocked, t))
        .child(preset_btn("5 MB/s", "5", 1, dlg.blocked, t))
        .child(preset_btn("Unlimited", "", 0, dlg.blocked, t));

    let down_section = col()
        .w_full()
        .gap(6.0)
        .child(
            text("Download limit")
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
                    TextInput::new(&dlg.down_edit)
                        .label("Download limit")
                        .placeholder("Unlimited")
                        .disabled(dlg.blocked)
                        .on_edit(|state: &mut AppState| {
                            &mut state
                                .limit_dialog
                                .as_mut()
                                .expect("dialog open")
                                .down_edit
                        })
                        .build(&t.kit)
                        .key("dlg-down-input")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    SegmentedControl::new(
                        &["KB/s", "MB/s"],
                        Some(dlg.down_unit),
                    )
                    .key("dlg-down-unit")
                    .fit()
                    .aria_disabled(dlg.blocked)
                    .on_pick(|state: &mut AppState, idx, _| {
                        if let Some(d) = state.limit_dialog.as_mut() {
                            d.down_unit = idx;
                        }
                    })
                    .build(&t.kit),
                ),
        )
        .child(presets);

    let up_section = col()
        .w_full()
        .gap(6.0)
        .child(
            text("Upload limit")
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
                    TextInput::new(&dlg.up_edit)
                        .label("Upload limit")
                        .placeholder("Unlimited")
                        .disabled(dlg.blocked)
                        .on_edit(|state: &mut AppState| {
                            &mut state
                                .limit_dialog
                                .as_mut()
                                .expect("dialog open")
                                .up_edit
                        })
                        .build(&t.kit)
                        .key("dlg-up-input")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    SegmentedControl::new(&["KB/s", "MB/s"], Some(dlg.up_unit))
                        .key("dlg-up-unit")
                        .fit()
                        .aria_disabled(dlg.blocked)
                        .on_pick(|state: &mut AppState, idx, _| {
                            if let Some(d) = state.limit_dialog.as_mut() {
                                d.up_unit = idx;
                            }
                        })
                        .build(&t.kit),
                ),
        );

    let switches_card = col()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .radius(4.0)
        .fill(t.bg_well)
        .border(1.0, t.border)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Rule enabled")
                        .font(t.kit.ty.ui)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    Switch::new(dlg.enabled)
                        .key("dlg-enabled-switch")
                        .label("Rule enabled")
                        .hide_label()
                        .on_toggle(|state: &mut AppState| {
                            if let Some(d) = state.limit_dialog.as_mut() {
                                d.enabled = !d.enabled;
                            }
                        })
                        .build(&t.kit),
                ),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(
                    text("Block internet access")
                        .font(t.kit.ty.ui_medium)
                        .color(t.accent_danger)
                        .single_line(),
                )
                .child(
                    Switch::new(dlg.blocked)
                        .key("dlg-blocked-switch")
                        .label("Block internet access")
                        .hide_label()
                        .track_on_color(t.accent_danger)
                        .on_toggle(|state: &mut AppState| {
                            if let Some(d) = state.limit_dialog.as_mut() {
                                d.blocked = !d.blocked;
                            }
                        })
                        .build(&t.kit),
                ),
        );

    let body = col()
        .w_full()
        .px(18.0)
        .py(14.0)
        .gap(14.0)
        .child(app_header)
        .child(down_section)
        .child(up_section)
        .child(switches_card);

    let mut left_footer = row().gap(8.0).center_y();
    if dlg.has_existing {
        left_footer = left_footer.child(
            Button::new("Remove rule")
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(|state: &mut AppState| {
                    state.remove_limit_dialog_rule();
                })
                .build(&t.kit)
                .key("dlg-remove"),
        );
    }

    let footer = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(left_footer)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(|state: &mut AppState| {
                            state.limit_dialog = None;
                        })
                        .build(&t.kit)
                        .key("dlg-cancel"),
                )
                .child(
                    Button::new("Save rule")
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::Regular)
                        .on_press(|state: &mut AppState| {
                            state.save_limit_dialog();
                        })
                        .build(&t.kit)
                        .key("dlg-save"),
                ),
        );

    Dialog::new("limit-dialog", "Application bandwidth rule")
        .open(true)
        .width(468.0)
        .fit()
        .body_padded(false)
        .body_scrollable(false)
        .click_outside(true)
        .on_close(|state: &mut AppState| {
            state.limit_dialog = None;
        })
        .child(body)
        .footer(footer)
        .build(&t.kit, layer);
}

fn preset_btn(
    label: &str,
    value: &'static str,
    unit: usize,
    disabled: bool,
    t: &NetTheme,
) -> El {
    Button::new(label)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .disabled(disabled)
        .on_press(move |state: &mut AppState| {
            if let Some(d) = state.limit_dialog.as_mut() {
                d.down_edit = TextEdit::new(value);
                d.down_unit = unit;
            }
        })
        .build(&t.kit)
        .key(format!("preset-{label}"))
}
