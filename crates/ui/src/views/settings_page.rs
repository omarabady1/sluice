//! Settings screen (Signal Scope): clean two-column layout with label/context
//! on the left and recessed control panel on the right, separated by 1px rules.

use protocol::{SpeedUnit, TaskbarDisplayMode, ThemePreference};
use rune::{El, col, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, SegmentedControl, Switch, TextInput,
};

use crate::format::format_bytes;
use crate::platform::updater::CURRENT_VERSION;
use crate::state::{AppState, UpdateStatus};
use crate::theme::NetTheme;

/// Renders the scrollable two-column Signal Scope Settings page.
pub fn settings_page(s: &AppState, t: &NetTheme) -> El {
    let body = col()
        .key("settings-content")
        .w_full()
        .max_w(1060.0)
        .pb(16.0)
        .child(appearance_section(s, t))
        .child(startup_tray_section(s, t))
        .child(retention_section(s, t))
        .child(updates_section(s, t))
        .child(service_section(s, t));

    t.kit.scroll_bar(
        col()
            .key("settings-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .child(body),
    )
}

fn appearance_section(s: &AppState, t: &NetTheme) -> El {
    let theme_idx = match s.settings.theme {
        ThemePreference::System => 0,
        ThemePreference::Dark => 1,
        ThemePreference::Light => 2,
    };
    let unit_idx = match s.settings.speed_unit {
        SpeedUnit::BytesPerSec => 0,
        SpeedUnit::BitsPerSec => 1,
    };

    let panel = settings_panel(t)
        .child(setting_row(
            "Theme",
            "Follow Windows system theme or lock Dark / Light mode",
            SegmentedControl::new(
                &["Follow Windows", "Dark", "Light"],
                Some(theme_idx),
            )
            .key("settings-theme-seg")
            .fit()
            .on_pick(|state: &mut AppState, idx, tx| {
                let pref = match idx {
                    1 => ThemePreference::Dark,
                    2 => ThemePreference::Light,
                    _ => ThemePreference::System,
                };
                state.set_theme(pref, tx);
            })
            .build(&t.kit),
            t,
        ))
        .child(setting_row(
            "Speed unit",
            "Switch between Bytes/s (base 1024) and Bits/s (base 1000)",
            SegmentedControl::new(&["Bytes/s", "Bits/s"], Some(unit_idx))
                .key("settings-unit-seg")
                .fit()
                .on_pick(|state: &mut AppState, idx, _| {
                    let unit = if idx == 1 {
                        SpeedUnit::BitsPerSec
                    } else {
                        SpeedUnit::BytesPerSec
                    };
                    state.set_speed_unit(unit);
                })
                .build(&t.kit),
            t,
        ));

    settings_section(
        "Appearance & units",
        "Controls theme mode and speed formatting across the window, tray tooltip, and taskbar speed readout.",
        panel,
        true,
        t,
    )
}

fn startup_tray_section(s: &AppState, t: &NetTheme) -> El {
    let mode_idx = match s.settings.taskbar_display_mode {
        TaskbarDisplayMode::DownloadOnly => 0,
        TaskbarDisplayMode::DownloadAndUpload => 1,
    };

    let mut panel = settings_panel(t)
        .child(setting_row(
            "Start with Windows",
            "Launch Sluice minimized to the system tray at sign-in",
            Switch::new(s.settings.start_with_windows)
                .key("settings-autostart")
                .label("Start with Windows")
                .hide_label()
                .on_toggle(|state: &mut AppState| {
                    let next = !state.settings.start_with_windows;
                    state.set_start_with_windows(next);
                })
                .build(&t.kit),
            t,
        ))
        .child(setting_row(
            "Minimize to tray on close",
            "Keep Sluice running in the tray when closing the window",
            Switch::new(s.settings.minimize_to_tray)
                .key("settings-minimize-tray")
                .label("Minimize to tray on close")
                .hide_label()
                .on_toggle(|state: &mut AppState| {
                    let next = !state.settings.minimize_to_tray;
                    state.set_minimize_to_tray(next);
                })
                .build(&t.kit),
            t,
        ))
        .child(setting_row(
            "Show speed in Windows taskbar",
            "Embed a compact live ClearType speed meter beside the tray or dock",
            Switch::new(s.settings.show_taskbar_speed)
                .key("settings-taskbar-speed")
                .label("Show speed in Windows taskbar")
                .hide_label()
                .on_toggle(|state: &mut AppState| {
                    let next = !state.settings.show_taskbar_speed;
                    state.set_show_taskbar_speed(next);
                })
                .build(&t.kit),
            t,
        ));

    if s.settings.show_taskbar_speed {
        panel = panel.child(setting_row(
            "Taskbar readout layout",
            "Single-line download speed or two-line download & upload readout",
            SegmentedControl::new(
                &["Download only", "Download & Upload"],
                Some(mode_idx),
            )
            .key("settings-taskbar-mode")
            .fit()
            .on_pick(|state: &mut AppState, idx, _| {
                let mode = if idx == 1 {
                    TaskbarDisplayMode::DownloadAndUpload
                } else {
                    TaskbarDisplayMode::DownloadOnly
                };
                state.set_taskbar_display_mode(mode);
            })
            .build(&t.kit),
            t,
        ));
    }

    settings_section(
        "Startup, tray & taskbar meter",
        "Control sign-in behavior, tray minimization, and the native Win32 taskbar readout.",
        panel,
        true,
        t,
    )
}

fn retention_section(s: &AppState, t: &NetTheme) -> El {
    let inputs = row()
        .w_full()
        .gap(14.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text("Per-minute detail (days, 1–365)")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    TextInput::new(&s.retention_minute_edit)
                        .label("Per-minute retention days")
                        .placeholder("7")
                        .on_edit(|state: &mut AppState| {
                            &mut state.retention_minute_edit
                        })
                        .build(&t.kit)
                        .key("settings-ret-min"),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    text("Per-hour detail (days, 1–3650)")
                        .font(t.kit.ty.small_medium)
                        .color(t.text_secondary)
                        .single_line(),
                )
                .child(
                    TextInput::new(&s.retention_hour_edit)
                        .label("Per-hour retention days")
                        .placeholder("90")
                        .on_edit(|state: &mut AppState| {
                            &mut state.retention_hour_edit
                        })
                        .build(&t.kit)
                        .key("settings-ret-hour"),
                ),
        );

    let footer = row()
        .w_full()
        .justify_between()
        .center_y()
        .child(
            text(s.retention_saved_notice.clone().unwrap_or_else(|| {
                "Daily rollups are kept indefinitely.".into()
            }))
            .font(t.kit.ty.small)
            .color(if s.retention_saved_notice.is_some() {
                t.accent_positive
            } else {
                t.text_muted
            })
            .single_line(),
        )
        .child(
            Button::new("Save retention")
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .disabled(!s.connected && !s.demo_mode)
                .on_press(|state: &mut AppState| state.save_retention())
                .build(&t.kit)
                .key("save-retention-btn"),
        );

    let panel = settings_panel(t).child(inputs).child(footer);

    settings_section(
        "Usage history retention",
        "SQLite stores daily rollups permanently. Fine-grained minute and hourly buckets expire after these windows.",
        panel,
        true,
        t,
    )
}

fn updates_section(s: &AppState, t: &NetTheme) -> El {
    let (status_text, status_color) = match &s.update_status {
        UpdateStatus::Idle => {
            (format!("Current version: v{CURRENT_VERSION}"), t.text_muted)
        }
        UpdateStatus::Checking { .. } => {
            ("Checking GitHub Releases…".to_string(), t.text_secondary)
        }
        UpdateStatus::UpToDate => (
            format!("You're up to date (v{CURRENT_VERSION})"),
            t.accent_positive,
        ),
        UpdateStatus::Available(rel) => (
            format!(
                "Sluice v{} is available (current: v{CURRENT_VERSION})",
                rel.version
            ),
            t.accent_down,
        ),
        UpdateStatus::Downloading {
            release,
            downloaded,
            total,
        } => {
            let progress = match total {
                Some(tot) if *tot > 0 => {
                    let pct = ((*downloaded as f64 / *tot as f64) * 100.0)
                        .clamp(0.0, 100.0);
                    format!(
                        "Downloading v{}… {:.0}% ({} / {})",
                        release.version,
                        pct,
                        format_bytes(*downloaded),
                        format_bytes(*tot)
                    )
                }
                _ => format!(
                    "Downloading v{}… {}",
                    release.version,
                    format_bytes(*downloaded)
                ),
            };
            (progress, t.accent_down)
        }
        UpdateStatus::Launching { version } => (
            format!(
                "Verified v{version} installer launched. Follow the prompt to finish updating."
            ),
            t.accent_positive,
        ),
        UpdateStatus::Error(msg) => {
            (format!("Update check failed: {msg}"), t.accent_danger)
        }
    };

    let busy = matches!(
        s.update_status,
        UpdateStatus::Checking { .. } | UpdateStatus::Downloading { .. }
    );

    let mut actions = row().gap(8.0).center_y();
    if matches!(s.update_status, UpdateStatus::Available(_)) {
        actions = actions
            .child(
                Button::new("Release notes")
                    .variant(ButtonVariant::Ghost)
                    .control_size(ControlSize::Regular)
                    .on_press(|state: &mut AppState| {
                        state.open_update_release_page();
                    })
                    .build(&t.kit)
                    .key("update-release-notes-btn"),
            )
            .child(
                Button::new("Download & Install")
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Regular)
                    .on_press(|state: &mut AppState| {
                        state.download_and_install_update();
                    })
                    .build(&t.kit)
                    .key("update-install-btn"),
            );
    } else {
        actions = actions.child(
            Button::new(if busy {
                "Checking…"
            } else {
                "Check for updates"
            })
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Regular)
            .disabled(busy)
            .on_press(|state: &mut AppState| state.check_for_updates_now())
            .build(&t.kit)
            .key("check-updates-btn"),
        );
    }

    let check_row = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Application updates")
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(status_text)
                        .font(t.kit.ty.small)
                        .color(status_color)
                        .wrap(),
                ),
        )
        .child(actions);

    let panel = settings_panel(t)
        .child(setting_row(
            "Check for updates automatically",
            "Check GitHub Releases quietly when Sluice starts",
            Switch::new(s.settings.check_for_updates)
                .key("settings-auto-update")
                .label("Check for updates automatically")
                .hide_label()
                .on_toggle(|state: &mut AppState| {
                    let next = !state.settings.check_for_updates;
                    state.set_check_for_updates(next);
                })
                .build(&t.kit),
            t,
        ))
        .child(check_row);

    settings_section(
        "Updates",
        "Verify and install newer Sluice releases directly from GitHub Releases with SHA-256 verification.",
        panel,
        true,
        t,
    )
}

fn service_section(s: &AppState, t: &NetTheme) -> El {
    let conn_val = if s.connected {
        r"Connected (\\.\pipe\sluice)"
    } else {
        "Disconnected"
    };
    let shaper_val = if s.shaping_active {
        "Active (priority +1000)"
    } else {
        "Idle (handle closed)"
    };
    let ver_val = if s.service_version == "—" {
        "—".to_string()
    } else {
        format!("v{}", s.service_version)
    };

    let diag = col()
        .w_full()
        .gap(6.0)
        .pb(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(kv_line(
            "IPC pipe",
            conn_val,
            if s.connected {
                t.accent_positive
            } else {
                t.accent_danger
            },
            t,
        ))
        .child(kv_line("WinDivert shaper", shaper_val, t.text_secondary, t))
        .child(kv_line("Service version", &ver_val, t.text_primary, t));

    let quit_row = row()
        .w_full()
        .justify_between()
        .center_y()
        .gap(16.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Quit Sluice")
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text("Closes the UI, tray icon, and taskbar meter. The background service keeps running.")
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .wrap(),
                ),
        )
        .child(
            Button::new("Quit Sluice")
                .variant(ButtonVariant::Danger)
                .control_size(ControlSize::Regular)
                .on_press(|state: &mut AppState, tx: &mut rune::Tx| {
                    state.quit_app(tx)
                })
                .build(&t.kit)
                .key("quit-sluice-btn"),
        );

    let panel = settings_panel(t).child(diag).child(quit_row);

    settings_section(
        "Background service",
        "Diagnostics for the elevated Sluice Windows service and desktop UI process.",
        panel,
        false,
        t,
    )
}

fn settings_section(
    title: &str,
    desc: &str,
    panel: El,
    bottom_rule: bool,
    t: &NetTheme,
) -> El {
    let mut r = row()
        .w_full()
        .py(16.0)
        .gap(24.0)
        .items_start()
        .child(
            col()
                .w(248.0)
                .min_w(0.0)
                .pt(4.0)
                .gap(4.0)
                .child(
                    text(title.to_string())
                        .font(t.ty_section)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(desc.to_string())
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .wrap(),
                ),
        )
        .child(panel.grow(1.0).min_w(0.0));

    if bottom_rule {
        r = r.border_sides([0.0, 0.0, 1.0, 0.0], t.border);
    }
    r
}

fn settings_panel(t: &NetTheme) -> El {
    col()
        .padding(16.0)
        .gap(12.0)
        .radius(4.0)
        .fill(t.bg_card)
        .border(1.0, t.border)
}

fn setting_row(title: &str, desc: &str, control: El, t: &NetTheme) -> El {
    row()
        .w_full()
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(title.to_string())
                        .font(t.kit.ty.ui_medium)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text(desc.to_string())
                        .font(t.kit.ty.small)
                        .color(t.text_muted)
                        .wrap(),
                ),
        )
        .child(control)
}

fn kv_line(
    label: &str,
    value: &str,
    value_color: rune::Color,
    t: &NetTheme,
) -> El {
    row()
        .w_full()
        .justify_between()
        .center_y()
        .child(
            text(label.to_string())
                .font(t.kit.ty.small)
                .color(t.text_muted)
                .single_line(),
        )
        .child(
            text(value.to_string())
                .font(t.ty_num_small)
                .color(value_color)
                .single_line(),
        )
}
