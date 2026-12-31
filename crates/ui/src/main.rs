#![windows_subsystem = "windows"]

//! Native GPU-rendered Windows desktop UI for Sluice built with Rune.
//!
//! Supports headless verification via `--snap`, `--tree`, `--script`, and
//! demo `--scene` presets (`live`, `rules`, `usage`, `usage-day`, `alerts`,
//! `settings`, `limit-dialog`).

mod charts;
mod format;
mod icons;
mod ipc;
mod platform;
mod state;
mod theme;
mod views;

use rune::{App, AppSpec, CloseResponse, Tx};
use tracing_subscriber::EnvFilter;

use crate::ipc::IpcClient;
use crate::platform::single_instance::SingleInstanceGuard;
use crate::platform::taskbar_widget::TaskbarWidgetHandle;
use crate::platform::tray::TrayHandle;
use crate::state::{AppState, Tab};
use crate::views::root_view;

fn is_headless_or_scene_invocation() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--snap" | "--tree" | "--script" | "--scene" | "--frames"
        )
    })
}

fn on_close_request(state: &mut AppState, tx: &mut Tx) -> CloseResponse {
    if state.settings.minimize_to_tray && !state.demo_mode {
        if let Some(handle) = &state.app_handle {
            handle.hide();
        }
        CloseResponse::Defer
    } else {
        state.quit_app(tx);
        CloseResponse::Close
    }
}

fn scene_live(s: &mut AppState) {
    s.populate_demo_data(Tab::Live);
    s.selected_app_key =
        Some(r"c:\program files\google\chrome\application\chrome.exe".into());
}

fn scene_rules(s: &mut AppState) {
    s.populate_demo_data(Tab::Rules);
}

fn scene_usage(s: &mut AppState) {
    s.populate_demo_data(Tab::Usage);
}

fn scene_usage_day(s: &mut AppState) {
    s.populate_demo_data(Tab::Usage);
    if let Some(first_day) = s.daily_days.first().map(|d| d.day_ts_ms) {
        s.tap_usage_day(first_day);
    }
}

fn scene_alerts(s: &mut AppState) {
    s.populate_demo_data(Tab::Alerts);
}

fn scene_settings(s: &mut AppState) {
    s.populate_demo_data(Tab::Settings);
}

fn scene_limit_dialog(s: &mut AppState) {
    s.populate_demo_data(Tab::Live);
    s.open_limit_dialog(r"c:\program files (x86)\steam\steam.exe");
}

fn main() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let headless_run = is_headless_or_scene_invocation();
    let start_minimized =
        std::env::args().any(|a| a.eq_ignore_ascii_case("--minimized"));

    let _instance_guard = if headless_run {
        None
    } else {
        match SingleInstanceGuard::acquire_or_activate_existing() {
            Some(guard) => Some(guard),
            None => return,
        }
    };

    let spec = AppSpec::<AppState> {
        min_size: Some((900.0, 600.0)),
        scenes: &[
            ("live", scene_live),
            ("rules", scene_rules),
            ("usage", scene_usage),
            ("usage-day", scene_usage_day),
            ("alerts", scene_alerts),
            ("settings", scene_settings),
            ("limit-dialog", scene_limit_dialog),
        ],
        ..AppSpec::new("Sluice", (1180.0, 760.0), AppState::new, root_view)
    };

    let mut app = App::new(spec)
        .keep_running()
        .on_close_request(on_close_request);

    if start_minimized && !headless_run {
        app = app.windowless();
    }

    let handle = app.handle();

    if !headless_run {
        let ipc_handle = handle.clone();
        let ipc = IpcClient::start(move |evt| {
            ipc_handle.update(move |state, tx| {
                state.handle_ipc_event(evt, tx);
            });
        });

        let tray_handle = handle.clone();
        let tray = TrayHandle::start(move |cmd| {
            tray_handle.update(move |state, tx| {
                state.handle_tray_command(cmd, tx);
            });
        });

        let tb_handle = handle.clone();
        let taskbar = TaskbarWidgetHandle::start(move |cmd| {
            tb_handle.update(move |state, tx| {
                state.handle_taskbar_command(cmd, tx);
            });
        });

        let state_handle = handle.clone();
        let icon_handle = handle.clone();
        app = app.init(move || {
            let mut s = AppState::new();
            s.icons.start_worker(move || {
                icon_handle.update(|state, _| {
                    state.icons.drain_ready();
                });
            });
            s.ipc = Some(ipc);
            s.tray = Some(tray);
            s.taskbar = Some(taskbar);
            s.app_handle = Some(state_handle);
            s
        });
    }

    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn demo_runtime(scene: fn(&mut AppState)) -> Runtime<AppState> {
        let mut s = AppState::new();
        scene(&mut s);
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(s, root_view, (1180.0, 760.0), env);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn nav_switches_tabs_and_usage_shows_daily_rows() {
        let mut rt = demo_runtime(scene_live);
        assert_eq!(rt.state.active_tab, Tab::Live);

        let (x, y) = rt.find("nav-usage").expect("nav-usage tab");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.active_tab, Tab::Usage);
        assert!(
            !rt.state.daily_days.is_empty(),
            "daily rows populated on Usage screen"
        );
        let first_day_ts = rt.state.daily_days[0].day_ts_ms;
        assert!(
            rt.find(&format!("usage-day-{first_day_ts}")).is_some(),
            "first day row should be laid out and clickable"
        );
    }

    #[test]
    fn tapping_usage_day_opens_and_closes_day_details() {
        let mut rt = demo_runtime(scene_usage);
        assert!(rt.state.selected_day.is_none());

        let first_day_ts = rt.state.daily_days[0].day_ts_ms;
        let key = format!("usage-day-{first_day_ts}");
        let (x, y) = rt.find(&key).expect("first daily usage row");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);

        let detail = rt
            .state
            .selected_day
            .as_ref()
            .expect("tapping a day opens its detail view");
        assert_eq!(detail.day_ts_ms, first_day_ts);
        assert_eq!(detail.hourly_buckets.len(), 24);
        assert!(!detail.apps.is_empty());
        assert!(
            rt.find(&format!("day-detail-{first_day_ts}")).is_some(),
            "expanded day detail panel should render"
        );

        // Tap again to collapse
        let (x2, y2) = rt.find(&key).expect("day row still present");
        rt.pointer_down(x2, y2);
        rt.pointer_up(x2, y2);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.selected_day.is_none());
    }

    #[test]
    fn limit_dialog_opens_from_live_row_and_saves_rule() {
        let mut rt = demo_runtime(scene_live);
        let chrome_key =
            r"c:\program files\google\chrome\application\chrome.exe";
        let (x, y) = rt
            .find(&format!("limit-{chrome_key}"))
            .expect("Chrome limit button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.limit_dialog.is_some());

        let (px, py) = rt.find("preset-1 MB/s").expect("1 MB/s preset");
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(1.0 / 60.0);

        let (sx, sy) = rt.find("dlg-save").expect("Save rule button");
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(1.0 / 60.0);

        assert!(rt.state.limit_dialog.is_none());
        let saved = rt.state.rules.get(chrome_key).expect("saved Chrome rule");
        assert_eq!(saved.down_limit_bps, Some(1_048_576));
        assert!(saved.enabled);
    }

    #[test]
    fn settings_auto_update_toggle_and_check_button_work() {
        let mut rt = demo_runtime(scene_settings);
        assert!(rt.state.settings.check_for_updates);

        let (tx, ty) =
            rt.find("settings-auto-update").expect("auto-update switch");
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.settings.check_for_updates);

        let (bx, by) = rt
            .find("check-updates-btn")
            .expect("check-for-updates button");
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(1.0 / 60.0);
        assert!(matches!(
            rt.state.update_status,
            crate::state::UpdateStatus::UpToDate
        ));
    }
}
