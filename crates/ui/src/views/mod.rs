//! Root Rune view assembling the 56px Signal Scope icon rail, top instrument
//! header, active page content, and overlay layer (tooltips, selects, modal).

mod alerts_page;
mod limit_dialog;
mod live_page;
mod nav_rail;
mod rules_page;
mod settings_page;
mod usage_page;

use rune::{Cx, El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::format::format_bytes;
use crate::platform::updater::CURRENT_VERSION;
use crate::state::{AppState, Tab, UpdateStatus};
use crate::theme::NetTheme;

/// Top-level Rune view function for Sluice (Signal Scope).
pub fn root_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let dark = s.is_dark(cx.system_dark());
    let t = NetTheme::resolve(dark);
    s.sync_live_charts(dark, t);
    let mut layer = Vec::new();

    let header = top_header(s, t);

    let mut page_area = col()
        .key("main-content")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(20.0)
        .py(14.0)
        .gap(12.0);

    if !s.connected {
        page_area = page_area.child(disconnected_banner(t));
    }
    if let Some(err) = &s.error_message {
        page_area = page_area.child(error_banner(err, t));
    }
    if let Some(alert_msg) = &s.alert_banner_message {
        page_area = page_area.child(alert_banner(alert_msg, t));
    }
    if let Some(banner) = update_banner(s, t) {
        page_area = page_area.child(banner);
    }

    let page = match s.active_tab {
        Tab::Live => live_page::live_page(s, t),
        Tab::Rules => rules_page::rules_page(s, t),
        Tab::Usage => usage_page::usage_page(s, t),
        Tab::Alerts => alerts_page::alerts_page(s, t, &mut layer),
        Tab::Settings => settings_page::settings_page(s, t),
    };
    page_area = page_area.child(page);

    limit_dialog::limit_dialog(s, t, &mut layer);

    let main_col = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(header)
        .child(page_area);

    let shell = row()
        .key("sluice-root")
        .w_full()
        .h_full()
        .fill(t.bg_canvas)
        .child(nav_rail::nav_rail(s, t, &mut layer))
        .child(main_col);

    rune_kit::root(shell, layer)
}

fn top_header(s: &AppState, t: &NetTheme) -> El {
    let (status_dot, status_text) = if !s.connected {
        (t.accent_danger, "Disconnected")
    } else if s.paused {
        (t.accent_warn, "Connected · Limits paused")
    } else if s.shaping_active {
        (t.accent_positive, "Connected · Shaper active")
    } else {
        (t.accent_positive, "Connected · Shaper idle")
    };

    row()
        .key("signal-header")
        .w_full()
        .h(46.0)
        .px(20.0)
        .justify_between()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    text(s.active_tab.title())
                        .font(t.ty_title)
                        .color(t.text_primary)
                        .single_line(),
                )
                .child(
                    text("localhost · WinDivert")
                        .font(t.ty_num_small)
                        .color(t.text_muted)
                        .single_line(),
                ),
        )
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(3.0).fill(status_dot))
                .child(
                    text(status_text)
                        .font(t.kit.ty.small)
                        .color(t.text_secondary)
                        .single_line(),
                ),
        )
}

fn disconnected_banner(t: &NetTheme) -> El {
    row()
        .key("banner-disconnected")
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(10.0)
        .center_y()
        .radius(4.0)
        .fill(t.accent_warn_bg)
        .border(1.0, t.accent_warn.alpha(0.45))
        .child(
            text("Sluice background service is not running. Start it in an Administrator terminal with `sluice-service install` — reconnects automatically.")
                .font(t.kit.ty.small)
                .color(t.text_primary)
                .grow(1.0),
        )
}

fn error_banner(msg: &str, t: &NetTheme) -> El {
    row()
        .key("banner-error")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .justify_between()
        .radius(4.0)
        .fill(t.accent_danger_bg)
        .border(1.0, t.accent_danger.alpha(0.45))
        .child(
            text(msg.to_string())
                .font(t.kit.ty.small_medium)
                .color(t.accent_danger)
                .grow(1.0),
        )
        .child(
            Button::new("Dismiss")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(|state: &mut AppState| state.error_message = None)
                .build(&t.kit)
                .key("dismiss-error"),
        )
}

fn alert_banner(msg: &str, t: &NetTheme) -> El {
    row()
        .key("banner-alert")
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .justify_between()
        .radius(4.0)
        .fill(t.accent_warn_bg)
        .border(1.0, t.accent_warn.alpha(0.5))
        .child(
            text(msg.to_string())
                .font(t.kit.ty.small_medium)
                .color(t.text_primary)
                .grow(1.0),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    Button::new("View alerts")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Small)
                        .on_press(|state: &mut AppState| {
                            state.alert_banner_message = None;
                            state.select_tab(Tab::Alerts);
                        })
                        .build(&t.kit)
                        .key("banner-view-alerts"),
                )
                .child(
                    Button::new("Dismiss")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(|state: &mut AppState| {
                            state.alert_banner_message = None;
                        })
                        .build(&t.kit)
                        .key("dismiss-alert-banner"),
                ),
        )
}

fn update_banner(s: &AppState, t: &NetTheme) -> Option<El> {
    if s.update_banner_dismissed {
        return None;
    }
    match &s.update_status {
        UpdateStatus::Available(rel) => Some(
            row()
                .key("banner-update")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .justify_between()
                .radius(4.0)
                .fill(t.accent_down_bg)
                .border(1.0, t.accent_down.alpha(0.5))
                .child(
                    text(format!(
                        "Sluice v{} is available (current: v{CURRENT_VERSION})",
                        rel.version
                    ))
                    .font(t.kit.ty.small_medium)
                    .color(t.text_primary)
                    .grow(1.0),
                )
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(
                            Button::new("Download & Install")
                                .variant(ButtonVariant::Contrast)
                                .control_size(ControlSize::Small)
                                .on_press(|state: &mut AppState| {
                                    state.download_and_install_update();
                                })
                                .build(&t.kit)
                                .key("banner-update-install"),
                        )
                        .child(
                            Button::new("Release notes")
                                .variant(ButtonVariant::Outline)
                                .control_size(ControlSize::Small)
                                .on_press(|state: &mut AppState| {
                                    state.open_update_release_page();
                                })
                                .build(&t.kit)
                                .key("banner-update-notes"),
                        )
                        .child(
                            Button::new("Dismiss")
                                .variant(ButtonVariant::Ghost)
                                .control_size(ControlSize::Small)
                                .on_press(|state: &mut AppState| {
                                    state.update_banner_dismissed = true;
                                })
                                .build(&t.kit)
                                .key("banner-update-dismiss"),
                        ),
                ),
        ),
        UpdateStatus::Downloading {
            release,
            downloaded,
            total,
        } => {
            let msg = match total {
                Some(tot) if *tot > 0 => {
                    let pct = ((*downloaded as f64 / *tot as f64) * 100.0)
                        .clamp(0.0, 100.0);
                    format!(
                        "Downloading Sluice v{}… {:.0}% ({} / {})",
                        release.version,
                        pct,
                        format_bytes(*downloaded),
                        format_bytes(*tot)
                    )
                }
                _ => format!(
                    "Downloading Sluice v{}… {}",
                    release.version,
                    format_bytes(*downloaded)
                ),
            };
            Some(
                row()
                    .key("banner-update-downloading")
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(4.0)
                    .fill(t.accent_down_bg)
                    .border(1.0, t.accent_down.alpha(0.45))
                    .child(
                        text(msg)
                            .font(t.kit.ty.small_medium)
                            .color(t.text_primary)
                            .grow(1.0),
                    ),
            )
        }
        UpdateStatus::Launching { version } => Some(
            row()
                .key("banner-update-launched")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .justify_between()
                .radius(4.0)
                .fill(t.accent_positive_bg)
                .border(1.0, t.accent_positive.alpha(0.45))
                .child(
                    text(format!(
                        "Verified Sluice v{version} installer launched — follow the setup prompt to complete the update."
                    ))
                    .font(t.kit.ty.small_medium)
                    .color(t.text_primary)
                    .grow(1.0),
                )
                .child(
                    Button::new("Dismiss")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Small)
                        .on_press(|state: &mut AppState| {
                            state.update_banner_dismissed = true;
                        })
                        .build(&t.kit)
                        .key("banner-update-launched-dismiss"),
                ),
        ),
        _ => None,
    }
}
