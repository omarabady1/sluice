//! Application state, IPC event handling, sorting/filtering, per-day usage
//! drill-down logic, and headless demo scene fixtures.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};

use protocol::{
    AlertFiredEvent, AlertPeriod, AlertRule, AppKey, AppTraffic,
    AppUsageSummary, GlobalLimit, RequestPayload, Rule, ServiceStatus,
    Settings, Snapshot, SpeedUnit, TaskbarDisplayMode, ThemePreference,
    UsageGranularity, UsageReport,
};
use rune::{AppHandle, ColorScheme, LiveShape, TextEdit, Tx};

use crate::charts::{RateSample, UsageBucket, build_live_speed_shape};
use crate::format::{
    MS_PER_DAY, MS_PER_HOUR, display_name_from_key, floor_utc_day_ms,
    floor_utc_hour_ms, format_alert_period, format_bytes, format_day_full,
    format_day_short, format_speed, format_speed_compact, format_utc_hm,
    format_utc_hour, local_midnight_ms, now_unix_ms, parse_bytes_threshold,
    parse_limit_input, split_limit_for_input,
};
use crate::icons::IconCache;
use crate::ipc::{IpcClient, UiEvent, UsageTag};
use crate::platform::taskbar_widget::{
    TaskbarCommand, TaskbarWidgetHandle, TaskbarWidgetState,
};
use crate::platform::tray::{TrayCommand, TrayHandle};
use crate::platform::updater::{self, ReleaseInfo, UpdateEvent};
use crate::platform::{autostart, notify, single_instance};
use crate::theme::NetTheme;

const HISTORY_CAPACITY: usize = 300;
const MAX_RECENT_ALERTS: usize = 25;

/// Primary navigation tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Live,
    Rules,
    Usage,
    Alerts,
    Settings,
}

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Tab::Live => "Live traffic",
            Tab::Rules => "Rules & global limits",
            Tab::Usage => "Usage history",
            Tab::Alerts => "Alerts",
            Tab::Settings => "Settings",
        }
    }
}

/// Sortable columns on the Live applications table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortCol {
    App,
    #[default]
    Download,
    Upload,
    SessionDown,
    SessionUp,
}

/// Time range selector on the Usage page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsageRange {
    Hour1,
    #[default]
    Hours24,
    Days7,
    Days30,
}

impl UsageRange {
    pub fn index(self) -> usize {
        match self {
            UsageRange::Hour1 => 0,
            UsageRange::Hours24 => 1,
            UsageRange::Days7 => 2,
            UsageRange::Days30 => 3,
        }
    }

    pub fn granularity(self) -> UsageGranularity {
        match self {
            UsageRange::Hour1 => UsageGranularity::Minute,
            UsageRange::Hours24 => UsageGranularity::Hour,
            UsageRange::Days7 | UsageRange::Days30 => UsageGranularity::Day,
        }
    }

    pub fn bucket_count(self) -> usize {
        match self {
            UsageRange::Hour1 => 60,
            UsageRange::Hours24 => 24,
            UsageRange::Days7 => 7,
            UsageRange::Days30 => 30,
        }
    }

    pub fn daily_list_days(self) -> usize {
        match self {
            UsageRange::Days30 => 30,
            _ => 7,
        }
    }

    pub fn axis_labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            UsageRange::Hour1 => ("-60m", "-30m", "Now"),
            UsageRange::Hours24 => ("-24h", "-12h", "Now"),
            UsageRange::Days7 => ("7d ago", "3d ago", "Today"),
            UsageRange::Days30 => ("30d ago", "15d ago", "Today"),
        }
    }
}

/// One day's aggregated usage entry in the per-day list below the Usage chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySummary {
    pub day_ts_ms: u64,
    pub bytes_down: u64,
    pub bytes_up: u64,
}

impl DaySummary {
    pub fn total(&self) -> u64 {
        self.bytes_down.saturating_add(self.bytes_up)
    }
}

/// Detailed usage breakdown loaded when a user taps a specific day row.
#[derive(Debug, Clone)]
pub struct DayDetailState {
    pub day_ts_ms: u64,
    pub loading: bool,
    pub hourly_unavailable: bool,
    pub bytes_down: u64,
    pub bytes_up: u64,
    pub hourly_buckets: Vec<UsageBucket>,
    pub hourly_hovered: Option<usize>,
    pub apps: Vec<AppUsageSummary>,
}

/// Active modal dialog state for configuring a per-app limit or block rule.
pub struct LimitDialogState {
    pub app_key: String,
    pub display_name: String,
    pub exe_path: Option<String>,
    pub has_existing: bool,
    pub down_edit: TextEdit,
    pub down_unit: usize,
    pub up_edit: TextEdit,
    pub up_unit: usize,
    pub enabled: bool,
    pub blocked: bool,
}

/// Cached sorted/filtered indices into `AppState::apps` so `El::virtual_rows`
/// never re-sorts or allocates lowercased strings on hover/scroll frames.
#[derive(Default)]
struct LiveRowsCache {
    rev: u64,
    active_only: bool,
    sort_col: SortCol,
    sort_desc: bool,
    query: String,
    indices: Vec<usize>,
}

/// State machine for the built-in GitHub Releases updater.
#[derive(Debug, Clone, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate,
    Available(ReleaseInfo),
    Downloading {
        release: ReleaseInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    Launching {
        version: String,
    },
    Error(String),
}

/// Root state for the Sluice Rune application.
pub struct AppState {
    // Platform & IPC handles (None in headless/test mode)
    pub ipc: Option<IpcClient>,
    pub tray: Option<TrayHandle>,
    pub taskbar: Option<TaskbarWidgetHandle>,
    pub app_handle: Option<AppHandle<AppState>>,
    pub demo_mode: bool,
    pub now_override_ms: Option<u64>,

    // Navigation & global status
    pub active_tab: Tab,
    pub hovered_nav_tab: Option<Tab>,
    pub connected: bool,
    pub paused: bool,
    pub shaping_active: bool,
    pub service_version: String,
    pub error_message: Option<String>,
    pub alert_banner_message: Option<String>,
    pub open_select: Option<&'static str>,

    // Settings & updater
    pub settings: Settings,
    pub retention_minute_edit: TextEdit,
    pub retention_hour_edit: TextEdit,
    pub retention_saved_notice: Option<String>,
    pub update_status: UpdateStatus,
    pub update_banner_dismissed: bool,
    auto_update_checked: bool,

    // Live page
    pub total_down_bps: u64,
    pub total_up_bps: u64,
    pub total_history: VecDeque<RateSample>,
    pub app_history: HashMap<String, VecDeque<RateSample>>,
    pub apps: Vec<AppTraffic>,
    pub known_apps: HashMap<String, (String, Option<String>)>,
    pub search_edit: TextEdit,
    pub active_only: bool,
    pub sort_col: SortCol,
    pub sort_desc: bool,
    pub selected_app_key: Option<String>,
    pub icons: IconCache,

    // Retained live chart handles & revision tracking (avoids per-frame tessellation)
    pub total_chart_shape: LiveShape,
    pub total_chart_ceil: Cell<u64>,
    pub inspector_chart_shape: LiveShape,
    pub inspector_chart_ceil: Cell<u64>,
    chart_rev: u64,
    chart_rendered_rev: Cell<u64>,
    chart_rendered_dark: Cell<Option<bool>>,

    // Cached sorted/filtered live app indices for El::virtual_rows
    live_rows_rev: u64,
    live_rows_cache: RefCell<LiveRowsCache>,

    // Rules page
    pub rules: HashMap<String, Rule>,
    pub global_limit: GlobalLimit,
    pub global_down_edit: TextEdit,
    pub global_down_unit: usize,
    pub global_up_edit: TextEdit,
    pub global_up_unit: usize,

    // Limit modal dialog
    pub limit_dialog: Option<LimitDialogState>,

    // Usage page + per-day breakdown + tapped day details
    pub usage_range: UsageRange,
    pub usage_filter_app: Option<(String, String)>,
    pub usage_buckets: Vec<UsageBucket>,
    pub usage_hovered_bar: Option<usize>,
    pub usage_total_down: u64,
    pub usage_total_up: u64,
    pub usage_top_apps: Vec<AppUsageSummary>,
    pub daily_days: Vec<DaySummary>,
    pub selected_day: Option<DayDetailState>,

    // Alerts page
    pub alerts: Vec<AlertRule>,
    pub alert_draft_target_key: Option<String>,
    pub alert_draft_period: AlertPeriod,
    pub alert_draft_threshold_edit: TextEdit,
    pub alert_draft_threshold_unit: usize,
    pub recent_fired: Vec<AlertFiredEvent>,

    // Taskbar hover tip
    pub today_hover_text: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Creates an empty initial [`AppState`] suitable for live or headless runs.
    pub fn new() -> Self {
        let settings = Settings {
            start_with_windows: autostart::is_enabled(),
            ..Settings::default()
        };
        let mut total_history = VecDeque::with_capacity(HISTORY_CAPACITY);
        for _ in 0..HISTORY_CAPACITY {
            total_history.push_back(RateSample::default());
        }
        Self {
            ipc: None,
            tray: None,
            taskbar: None,
            app_handle: None,
            demo_mode: false,
            now_override_ms: None,
            active_tab: Tab::Live,
            hovered_nav_tab: None,
            connected: false,
            paused: false,
            shaping_active: false,
            service_version: "—".to_string(),
            error_message: None,
            alert_banner_message: None,
            open_select: None,
            retention_minute_edit: TextEdit::new(
                settings.retention_minute_days.to_string(),
            ),
            retention_hour_edit: TextEdit::new(
                settings.retention_hour_days.to_string(),
            ),
            retention_saved_notice: None,
            update_status: UpdateStatus::Idle,
            update_banner_dismissed: false,
            auto_update_checked: false,
            settings,
            total_down_bps: 0,
            total_up_bps: 0,
            total_history,
            app_history: HashMap::new(),
            apps: Vec::new(),
            known_apps: HashMap::new(),
            search_edit: TextEdit::new(""),
            active_only: false,
            sort_col: SortCol::Download,
            sort_desc: true,
            selected_app_key: None,
            icons: IconCache::new(),
            total_chart_shape: LiveShape::default(),
            total_chart_ceil: Cell::new(8 * 1024),
            inspector_chart_shape: LiveShape::default(),
            inspector_chart_ceil: Cell::new(8 * 1024),
            chart_rev: 1,
            chart_rendered_rev: Cell::new(0),
            chart_rendered_dark: Cell::new(None),
            live_rows_rev: 1,
            live_rows_cache: RefCell::new(LiveRowsCache::default()),
            rules: HashMap::new(),
            global_limit: GlobalLimit::default(),
            global_down_edit: TextEdit::new(""),
            global_down_unit: 1,
            global_up_edit: TextEdit::new(""),
            global_up_unit: 1,
            limit_dialog: None,
            usage_range: UsageRange::Hours24,
            usage_filter_app: None,
            usage_buckets: Vec::new(),
            usage_hovered_bar: None,
            usage_total_down: 0,
            usage_total_up: 0,
            usage_top_apps: Vec::new(),
            daily_days: Vec::new(),
            selected_day: None,
            alerts: Vec::new(),
            alert_draft_target_key: None,
            alert_draft_period: AlertPeriod::Daily,
            alert_draft_threshold_edit: TextEdit::new("1"),
            alert_draft_threshold_unit: 1,
            recent_fired: Vec::new(),
            today_hover_text: String::new(),
        }
    }

    /// Returns the effective current timestamp (mocked in demo scenes).
    pub fn now_ms(&self) -> u64 {
        self.now_override_ms.unwrap_or_else(now_unix_ms)
    }

    /// Resolves whether dark appearance should be drawn based on user setting
    /// and system theme.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        match self.settings.theme {
            ThemePreference::System => system_dark,
            ThemePreference::Dark => true,
            ThemePreference::Light => false,
        }
    }

    /// Number of currently enabled alerts (shown as badge on the Alerts tab).
    pub fn enabled_alerts_count(&self) -> usize {
        self.alerts.iter().filter(|a| a.enabled).count()
    }

    /// Display name lookup with fallback from `known_apps` or canonical key.
    pub fn display_name_for(&self, app_key: &str) -> String {
        if let Some((name, _)) = self.known_apps.get(app_key)
            && !name.is_empty()
        {
            return name.clone();
        }
        display_name_from_key(app_key)
    }

    /// Known executable path for an application key, if observed.
    pub fn exe_path_for(&self, app_key: &str) -> Option<&str> {
        self.known_apps
            .get(app_key)
            .and_then(|(_, path)| path.as_deref())
    }

    /// Handles an incoming event from `sluice-service`.
    pub fn handle_ipc_event(&mut self, event: UiEvent, tx: &mut Tx) {
        match event {
            UiEvent::Connected(is_conn) => {
                self.connected = is_conn;
                if is_conn {
                    self.error_message = None;
                    self.request_usage_refresh();
                }
                self.sync_shell_widgets();
            }
            UiEvent::Tick(snap) => {
                self.record_tick(snap);
                self.sync_shell_widgets();
            }
            UiEvent::RulesChanged {
                global,
                paused,
                rules,
            } => {
                self.paused = paused;
                self.global_limit = global;
                let (d_val, d_unit) =
                    split_limit_for_input(global.down_limit_bps);
                let (u_val, u_unit) =
                    split_limit_for_input(global.up_limit_bps);
                self.global_down_edit = TextEdit::new(d_val);
                self.global_down_unit = d_unit;
                self.global_up_edit = TextEdit::new(u_val);
                self.global_up_unit = u_unit;

                self.rules.clear();
                for r in rules {
                    let key = r.app_key.0.to_lowercase();
                    let exe = self.exe_path_for(&key).map(str::to_string);
                    self.icons.prefetch(exe.as_deref());
                    self.rules.insert(key, r);
                }
                self.live_rows_rev = self.live_rows_rev.wrapping_add(1);
                self.sync_shell_widgets();
            }
            UiEvent::Status(status) => {
                self.apply_status(status);
                self.sync_shell_widgets();
            }
            UiEvent::Settings(mut settings) => {
                settings.start_with_windows = autostart::is_enabled();
                self.retention_minute_edit =
                    TextEdit::new(settings.retention_minute_days.to_string());
                self.retention_hour_edit =
                    TextEdit::new(settings.retention_hour_days.to_string());
                let auto_check = settings.check_for_updates;
                self.settings = settings;
                self.chart_rev = self.chart_rev.wrapping_add(1);
                self.apply_native_color_scheme(tx);
                self.sync_shell_widgets();
                if !self.demo_mode && !self.auto_update_checked && auto_check {
                    self.auto_update_checked = true;
                    self.start_update_check(false);
                }
            }
            UiEvent::Usage { tag, report } => {
                self.handle_usage_report(tag, report);
            }
            UiEvent::Alerts(alerts) => {
                self.alerts = alerts;
            }
            UiEvent::AlertSaved(alert) => {
                if let Some(existing) =
                    self.alerts.iter_mut().find(|a| a.id == alert.id)
                {
                    *existing = alert;
                } else {
                    self.alerts.push(alert);
                }
            }
            UiEvent::AlertFired(evt) => {
                self.handle_alert_fired(evt);
            }
            UiEvent::Error(msg) => {
                self.error_message = Some(msg);
            }
        }
    }

    /// Handles a Win32 system tray command.
    pub fn handle_tray_command(&mut self, cmd: TrayCommand, tx: &mut Tx) {
        match cmd {
            TrayCommand::ShowWindow => {
                if let Some(h) = &self.app_handle {
                    h.open();
                }
                single_instance::focus_main_window();
            }
            TrayCommand::TogglePause => {
                self.set_paused(!self.paused);
            }
            TrayCommand::Quit => {
                self.quit_app(tx);
            }
        }
    }

    /// Handles a Win32 embedded taskbar speed meter command.
    pub fn handle_taskbar_command(&mut self, cmd: TaskbarCommand, tx: &mut Tx) {
        match cmd {
            TaskbarCommand::ShowWindow => {
                self.handle_tray_command(TrayCommand::ShowWindow, tx);
            }
            TaskbarCommand::Hovered => {
                self.request_today_usage();
            }
            TaskbarCommand::ToggleMode => {
                let next = match self.settings.taskbar_display_mode {
                    TaskbarDisplayMode::DownloadOnly => {
                        TaskbarDisplayMode::DownloadAndUpload
                    }
                    TaskbarDisplayMode::DownloadAndUpload => {
                        TaskbarDisplayMode::DownloadOnly
                    }
                };
                self.set_taskbar_display_mode(next);
            }
            TaskbarCommand::TogglePause => {
                self.set_paused(!self.paused);
            }
            TaskbarCommand::HideWidget => {
                self.set_show_taskbar_speed(false);
            }
            TaskbarCommand::Quit => {
                self.quit_app(tx);
            }
        }
    }

    /// Switches active navigation tab and triggers any required refreshes.
    pub fn select_tab(&mut self, tab: Tab) {
        self.active_tab = tab;
        self.open_select = None;
        match tab {
            Tab::Usage => self.request_usage_refresh(),
            Tab::Alerts => {
                if let Some(ipc) = &self.ipc {
                    ipc.send(RequestPayload::ListAlerts);
                }
            }
            _ => {}
        }
    }

    /// Updates sort column or flips direction when clicking the active column.
    pub fn click_sort(&mut self, col: SortCol) {
        if self.sort_col == col {
            self.sort_desc = !self.sort_desc;
        } else {
            self.sort_col = col;
            self.sort_desc = col != SortCol::App;
        }
    }

    /// Toggles the anchored Live app inspector for `app_key`.
    pub fn toggle_inspector(&mut self, app_key: &str) {
        if self.selected_app_key.as_deref() == Some(app_key) {
            self.selected_app_key = None;
        } else {
            self.selected_app_key = Some(app_key.to_string());
        }
        self.chart_rev = self.chart_rev.wrapping_add(1);
    }

    /// Toggles global shaping pause.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetPaused { paused });
        }
        self.sync_shell_widgets();
    }

    /// Toggles blocking for an application from the Live row quick action.
    pub fn toggle_block_app(&mut self, app_key: &str) {
        let existing = self.rules.get(app_key).cloned();
        let next = match existing {
            Some(mut rule) => {
                rule.blocked = !rule.blocked;
                rule.enabled = true;
                rule
            }
            None => Rule {
                app_key: AppKey(app_key.to_string()),
                down_limit_bps: None,
                up_limit_bps: None,
                blocked: true,
                enabled: true,
            },
        };
        self.apply_rule_mutation(next);
    }

    /// Opens the per-app Limit modal dialog prefilled with any existing rule.
    pub fn open_limit_dialog(&mut self, app_key: &str) {
        let existing = self.rules.get(app_key);
        let (down_val, down_unit) =
            split_limit_for_input(existing.and_then(|r| r.down_limit_bps));
        let (up_val, up_unit) =
            split_limit_for_input(existing.and_then(|r| r.up_limit_bps));
        self.open_select = None;
        self.limit_dialog = Some(LimitDialogState {
            app_key: app_key.to_string(),
            display_name: self.display_name_for(app_key),
            exe_path: self.exe_path_for(app_key).map(str::to_string),
            has_existing: existing.is_some(),
            down_edit: TextEdit::new(down_val),
            down_unit,
            up_edit: TextEdit::new(up_val),
            up_unit,
            enabled: existing.is_none_or(|r| r.enabled),
            blocked: existing.is_some_and(|r| r.blocked),
        });
    }

    /// Saves the currently open Limit dialog rule.
    pub fn save_limit_dialog(&mut self) {
        let Some(dlg) = self.limit_dialog.take() else {
            return;
        };
        let down_limit_bps = if dlg.blocked {
            None
        } else {
            parse_limit_input(&dlg.down_edit.text, dlg.down_unit)
        };
        let up_limit_bps = if dlg.blocked {
            None
        } else {
            parse_limit_input(&dlg.up_edit.text, dlg.up_unit)
        };

        if !dlg.blocked && down_limit_bps.is_none() && up_limit_bps.is_none() {
            self.remove_rule(&dlg.app_key);
            return;
        }
        let rule = Rule {
            app_key: AppKey(dlg.app_key),
            down_limit_bps,
            up_limit_bps,
            blocked: dlg.blocked,
            enabled: dlg.enabled,
        };
        self.apply_rule_mutation(rule);
    }

    /// Removes the rule for the currently open Limit dialog.
    pub fn remove_limit_dialog_rule(&mut self) {
        let Some(dlg) = self.limit_dialog.take() else {
            return;
        };
        self.remove_rule(&dlg.app_key);
    }

    /// Toggles `enabled` on an existing persisted rule.
    pub fn toggle_rule_enabled(&mut self, app_key: &str, enabled: bool) {
        if let Some(mut rule) = self.rules.get(app_key).cloned() {
            rule.enabled = enabled;
            self.apply_rule_mutation(rule);
        }
    }

    /// Deletes a persisted per-app rule.
    pub fn remove_rule(&mut self, app_key: &str) {
        self.rules.remove(app_key);
        self.live_rows_rev = self.live_rows_rev.wrapping_add(1);
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::RemoveRule {
                app_key: AppKey(app_key.to_string()),
            });
        }
    }

    /// Saves the global download/upload limits from the Rules page form.
    pub fn save_global_limit(&mut self) {
        let limit = GlobalLimit {
            down_limit_bps: parse_limit_input(
                &self.global_down_edit.text,
                self.global_down_unit,
            ),
            up_limit_bps: parse_limit_input(
                &self.global_up_edit.text,
                self.global_up_unit,
            ),
        };
        self.global_limit = limit;
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetGlobalLimit { limit });
        }
    }

    /// Clears the global download/upload limits.
    pub fn clear_global_limit(&mut self) {
        self.global_limit = GlobalLimit::default();
        self.global_down_edit = TextEdit::new("");
        self.global_up_edit = TextEdit::new("");
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetGlobalLimit {
                limit: GlobalLimit::default(),
            });
        }
    }

    /// Changes the Usage range, clears app filter, and refreshes main + daily list.
    pub fn set_usage_range(&mut self, range: UsageRange) {
        self.usage_range = range;
        self.usage_filter_app = None;
        self.usage_hovered_bar = None;
        if self.demo_mode {
            self.rebuild_demo_usage();
        } else {
            self.request_usage_refresh();
        }
    }

    /// Toggles per-app filtering on the Usage page.
    pub fn toggle_usage_app_filter(&mut self, app_key: &str, name: &str) {
        if self
            .usage_filter_app
            .as_ref()
            .is_some_and(|(k, _)| k == app_key)
        {
            self.usage_filter_app = None;
        } else {
            self.usage_filter_app =
                Some((app_key.to_string(), name.to_string()));
        }
        self.usage_hovered_bar = None;
        if self.demo_mode {
            self.rebuild_demo_usage();
        } else {
            self.request_usage_refresh();
        }
    }

    /// Clears the Usage page per-app filter.
    pub fn clear_usage_filter(&mut self) {
        if self.usage_filter_app.is_some() {
            self.usage_filter_app = None;
            self.usage_hovered_bar = None;
            if self.demo_mode {
                self.rebuild_demo_usage();
            } else {
                self.request_usage_refresh();
            }
        }
    }

    /// Toggles a day's detailed view when the user taps a day row (or bar).
    pub fn tap_usage_day(&mut self, day_ts_ms: u64) {
        let day_start = floor_utc_day_ms(day_ts_ms);
        if self
            .selected_day
            .as_ref()
            .is_some_and(|d| d.day_ts_ms == day_start)
        {
            self.selected_day = None;
            return;
        }

        let summary = self
            .daily_days
            .iter()
            .find(|d| d.day_ts_ms == day_start)
            .cloned();
        let (bytes_down, bytes_up) = summary
            .as_ref()
            .map_or((0, 0), |d| (d.bytes_down, d.bytes_up));

        if self.demo_mode {
            self.selected_day = Some(build_demo_day_detail(
                day_start,
                bytes_down,
                bytes_up,
                self.usage_filter_app.as_ref().map(|(k, _)| k.as_str()),
            ));
            return;
        }

        self.selected_day = Some(DayDetailState {
            day_ts_ms: day_start,
            loading: true,
            hourly_unavailable: false,
            bytes_down,
            bytes_up,
            hourly_buckets: empty_day_hour_buckets(day_start),
            hourly_hovered: None,
            apps: Vec::new(),
        });

        self.request_day_detail(day_start);
    }

    /// Refreshes the main Usage range chart, the per-day list below it, and
    /// any currently expanded day detail.
    pub fn request_usage_refresh(&mut self) {
        let Some(ipc) = self.ipc.clone() else { return };
        let now_ms = self.now_ms();
        let app_key = self
            .usage_filter_app
            .as_ref()
            .map(|(k, _)| AppKey(k.clone()));

        let from_ms = match self.usage_range {
            UsageRange::Hour1 => now_ms.saturating_sub(60 * 60_000),
            UsageRange::Hours24 => now_ms.saturating_sub(24 * MS_PER_HOUR),
            UsageRange::Days7 => {
                floor_utc_day_ms(now_ms).saturating_sub(6 * MS_PER_DAY)
            }
            UsageRange::Days30 => {
                floor_utc_day_ms(now_ms).saturating_sub(29 * MS_PER_DAY)
            }
        };
        let gran = self.usage_range.granularity();

        ipc.send_usage(
            UsageTag::Main,
            RequestPayload::GetUsage {
                app_key: app_key.clone(),
                from_ms,
                to_ms: now_ms,
                granularity: gran,
            },
        );

        // Always fetch the per-day breakdown list shown beneath the chart.
        let daily_days = self.usage_range.daily_list_days() as u64;
        let today = floor_utc_day_ms(now_ms);
        let daily_from =
            today.saturating_sub(daily_days.saturating_sub(1) * MS_PER_DAY);
        ipc.send_usage(
            UsageTag::DailyList,
            RequestPayload::GetUsage {
                app_key,
                from_ms: daily_from,
                to_ms: now_ms,
                granularity: UsageGranularity::Day,
            },
        );

        if let Some(day_ts) = self.selected_day.as_ref().map(|d| d.day_ts_ms) {
            self.request_day_detail(day_ts);
        }
    }

    fn request_day_detail(&self, day_start_ms: u64) {
        let Some(ipc) = &self.ipc else { return };
        let app_key = self
            .usage_filter_app
            .as_ref()
            .map(|(k, _)| AppKey(k.clone()));
        ipc.send_usage(
            UsageTag::DayDetailHourly(day_start_ms),
            RequestPayload::GetUsage {
                app_key,
                from_ms: day_start_ms,
                to_ms: day_start_ms.saturating_add(MS_PER_DAY - 1),
                granularity: UsageGranularity::Hour,
            },
        );
    }

    /// Creates a new usage alert from the Alerts page draft form.
    pub fn add_alert(&mut self) {
        let Some(threshold_bytes) = parse_bytes_threshold(
            &self.alert_draft_threshold_edit.text,
            self.alert_draft_threshold_unit,
        ) else {
            self.error_message = Some(
                "Enter a positive numeric threshold (e.g. 500 MB or 2 GB)."
                    .to_string(),
            );
            return;
        };
        self.error_message = None;
        let alert = AlertRule {
            id: 0,
            app_key: self.alert_draft_target_key.clone().map(AppKey),
            period: self.alert_draft_period,
            threshold_bytes,
            enabled: true,
        };
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetAlert { alert });
        } else {
            let next_id = self
                .alerts
                .iter()
                .map(|a| a.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            let mut local = alert;
            local.id = next_id;
            self.alerts.push(local);
        }
    }

    /// Enables or disables a configured alert rule.
    pub fn toggle_alert_enabled(&mut self, id: i64, enabled: bool) {
        let Some(alert) = self.alerts.iter_mut().find(|a| a.id == id) else {
            return;
        };
        alert.enabled = enabled;
        let updated = alert.clone();
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetAlert { alert: updated });
        }
    }

    /// Deletes a configured alert rule.
    pub fn delete_alert(&mut self, id: i64) {
        self.alerts.retain(|a| a.id != id);
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::DeleteAlert { id });
        }
    }

    /// Updates the theme preference and persists it.
    pub fn set_theme(&mut self, pref: ThemePreference, tx: &mut Tx) {
        self.settings.theme = pref;
        self.apply_native_color_scheme(tx);
        self.persist_settings();
    }

    /// Updates the speed display unit and persists it.
    pub fn set_speed_unit(&mut self, unit: SpeedUnit) {
        self.settings.speed_unit = unit;
        self.chart_rev = self.chart_rev.wrapping_add(1);
        self.sync_shell_widgets();
        self.persist_settings();
    }

    /// Updates Windows sign-in autostart registry key and persists setting.
    pub fn set_start_with_windows(&mut self, enabled: bool) {
        if !self.demo_mode
            && let Err(err) = autostart::set_enabled(enabled)
        {
            self.error_message =
                Some(format!("Autostart update failed: {err}"));
            return;
        }
        self.settings.start_with_windows = enabled;
        self.persist_settings();
    }

    /// Updates minimize-to-tray preference and persists it.
    pub fn set_minimize_to_tray(&mut self, enabled: bool) {
        self.settings.minimize_to_tray = enabled;
        self.persist_settings();
    }

    /// Updates embedded taskbar speed meter visibility and persists it.
    pub fn set_show_taskbar_speed(&mut self, enabled: bool) {
        self.settings.show_taskbar_speed = enabled;
        self.sync_shell_widgets();
        self.persist_settings();
    }

    /// Updates embedded taskbar speed meter layout and persists it.
    pub fn set_taskbar_display_mode(&mut self, mode: TaskbarDisplayMode) {
        self.settings.taskbar_display_mode = mode;
        self.sync_shell_widgets();
        self.persist_settings();
    }

    /// Toggles automatic GitHub Releases update checks on startup.
    pub fn set_check_for_updates(&mut self, enabled: bool) {
        self.settings.check_for_updates = enabled;
        self.persist_settings();
    }

    /// Triggers a manual check against GitHub Releases.
    pub fn check_for_updates_now(&mut self) {
        self.update_banner_dismissed = false;
        if self.demo_mode {
            self.update_status = UpdateStatus::UpToDate;
            return;
        }
        self.start_update_check(true);
    }

    /// Downloads, verifies (SHA-256), and launches the available update installer.
    pub fn download_and_install_update(&mut self) {
        let release = match &self.update_status {
            UpdateStatus::Available(rel) => rel.clone(),
            _ => return,
        };
        if self.demo_mode {
            self.update_status = UpdateStatus::Launching {
                version: release.version,
            };
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        self.update_banner_dismissed = false;
        self.update_status = UpdateStatus::Downloading {
            release: release.clone(),
            downloaded: 0,
            total: None,
        };
        updater::download_and_launch(release, move |evt| {
            handle.update(move |state, _| state.handle_update_event(evt));
        });
    }

    /// Opens the GitHub Release page for the discovered update (or all releases).
    pub fn open_update_release_page(&mut self) {
        let url = match &self.update_status {
            UpdateStatus::Available(rel)
            | UpdateStatus::Downloading { release: rel, .. } => {
                rel.html_url.as_str()
            }
            _ => updater::RELEASES_PAGE_URL,
        };
        if !self.demo_mode
            && let Err(err) = updater::open_url(url)
        {
            self.error_message = Some(format!("Failed to open browser: {err}"));
        }
    }

    fn start_update_check(&mut self, manual: bool) {
        if matches!(
            self.update_status,
            UpdateStatus::Checking { .. } | UpdateStatus::Downloading { .. }
        ) {
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        self.update_status = UpdateStatus::Checking { manual };
        updater::check_for_updates(manual, move |evt| {
            handle.update(move |state, _| state.handle_update_event(evt));
        });
    }

    fn handle_update_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::UpToDate => {
                if matches!(
                    self.update_status,
                    UpdateStatus::Checking { manual: true }
                ) {
                    self.update_status = UpdateStatus::UpToDate;
                } else {
                    self.update_status = UpdateStatus::Idle;
                }
            }
            UpdateEvent::Available(rel) => {
                self.update_banner_dismissed = false;
                self.update_status = UpdateStatus::Available(rel);
            }
            UpdateEvent::DownloadProgress { downloaded, total } => {
                if let UpdateStatus::Downloading { release, .. } =
                    &self.update_status
                {
                    let release = release.clone();
                    self.update_status = UpdateStatus::Downloading {
                        release,
                        downloaded,
                        total,
                    };
                }
            }
            UpdateEvent::Launched { version } => {
                self.update_status = UpdateStatus::Launching { version };
            }
            UpdateEvent::Failed { manual, message } => {
                if manual {
                    self.update_status = UpdateStatus::Error(message);
                } else {
                    self.update_status = UpdateStatus::Idle;
                }
            }
        }
    }

    /// Validates and saves usage history retention windows.
    pub fn save_retention(&mut self) {
        let min_days = self
            .retention_minute_edit
            .text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&d| (1..=365).contains(&d));
        let hour_days = self
            .retention_hour_edit
            .text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|&d| (1..=3650).contains(&d));

        let (Some(m), Some(h)) = (min_days, hour_days) else {
            self.error_message = Some(
                "Retention must be 1–365 days (minute) and 1–3650 days (hourly)."
                    .to_string(),
            );
            return;
        };
        self.error_message = None;
        self.settings.retention_minute_days = m;
        self.settings.retention_hour_days = h;
        self.retention_saved_notice =
            Some(format!("Saved ({m}d minute / {h}d hourly)"));
        self.persist_settings();
    }

    /// Cleanly tears down Win32 helpers and exits the Rune event loop.
    pub fn quit_app(&mut self, tx: &mut Tx) {
        if let Some(tb) = self.taskbar.take() {
            tb.shutdown();
        }
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
        tx.quit();
    }

    /// Rebuilds the retained [`LiveShape`] charts only when data, selection,
    /// unit, or theme has changed since the previous sync.
    pub fn sync_live_charts(&self, dark: bool, t: &NetTheme) {
        if self.chart_rendered_rev.get() == self.chart_rev
            && self.chart_rendered_dark.get() == Some(dark)
        {
            return;
        }
        let unit = self.settings.speed_unit;
        let (total_ceil, total_shape) =
            build_live_speed_shape(&self.total_history, unit, t);
        self.total_chart_ceil.set(total_ceil);
        self.total_chart_shape.set(total_shape);

        if let Some(sel_key) = self.selected_app_key.as_deref()
            && let Some(hist) = self.app_history.get(sel_key)
        {
            let (insp_ceil, insp_shape) = build_live_speed_shape(hist, unit, t);
            self.inspector_chart_ceil.set(insp_ceil);
            self.inspector_chart_shape.set(insp_shape);
        }

        self.chart_rendered_rev.set(self.chart_rev);
        self.chart_rendered_dark.set(Some(dark));
    }

    /// Ensures the sorted/filtered index list for `El::virtual_rows` is up to
    /// date and returns the visible row count.
    pub fn visible_live_app_count(&self) -> usize {
        self.ensure_live_rows_cache();
        self.live_rows_cache.borrow().indices.len()
    }

    /// Returns the `index`-th visible [`AppTraffic`] from the cached sorted list.
    pub fn visible_live_app_at(&self, index: usize) -> Option<&AppTraffic> {
        let app_idx = *self.live_rows_cache.borrow().indices.get(index)?;
        self.apps.get(app_idx)
    }

    fn ensure_live_rows_cache(&self) {
        let q_raw = self.search_edit.text.trim();
        {
            let cache = self.live_rows_cache.borrow();
            if cache.rev == self.live_rows_rev
                && cache.active_only == self.active_only
                && cache.sort_col == self.sort_col
                && cache.sort_desc == self.sort_desc
                && cache.query == q_raw
            {
                return;
            }
        }

        let q = q_raw.to_lowercase();
        let mut indices: Vec<usize> = self
            .apps
            .iter()
            .enumerate()
            .filter_map(|(idx, app)| {
                let key = app.app_key.0.as_str();
                let has_rule = self.rules.contains_key(key);
                if self.active_only
                    && app.down_bps == 0
                    && app.up_bps == 0
                    && !has_rule
                {
                    return None;
                }
                if !q.is_empty() {
                    let name_hit = app.display_name.to_lowercase().contains(&q);
                    let key_hit = key.to_lowercase().contains(&q);
                    if !name_hit && !key_hit {
                        return None;
                    }
                }
                Some(idx)
            })
            .collect();

        let sort_col = self.sort_col;
        let sort_desc = self.sort_desc;
        indices.sort_by(|&ia, &ib| {
            let a = &self.apps[ia];
            let b = &self.apps[ib];
            let rank_a = rule_pin_rank(self.rules.get(&a.app_key.0));
            let rank_b = rule_pin_rank(self.rules.get(&b.app_key.0));
            let by_rank = rank_a.cmp(&rank_b);
            if by_rank != Ordering::Equal {
                return by_rank;
            }
            let primary = match sort_col {
                SortCol::App => a
                    .display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase()),
                SortCol::Download => a
                    .down_bps
                    .cmp(&b.down_bps)
                    .then_with(|| a.up_bps.cmp(&b.up_bps)),
                SortCol::Upload => a
                    .up_bps
                    .cmp(&b.up_bps)
                    .then_with(|| a.down_bps.cmp(&b.down_bps)),
                SortCol::SessionDown => a.session_down.cmp(&b.session_down),
                SortCol::SessionUp => a.session_up.cmp(&b.session_up),
            };
            let ordered = if sort_desc {
                primary.reverse()
            } else {
                primary
            };
            ordered.then_with(|| a.app_key.0.cmp(&b.app_key.0))
        });

        let mut cache = self.live_rows_cache.borrow_mut();
        cache.rev = self.live_rows_rev;
        cache.active_only = self.active_only;
        cache.sort_col = self.sort_col;
        cache.sort_desc = self.sort_desc;
        cache.query.clear();
        cache.query.push_str(q_raw);
        cache.indices = indices;
    }

    /// Returns all known app targets sorted alphabetically for the Alert form.
    pub fn sorted_known_app_options(&self) -> Vec<(Option<String>, String)> {
        let mut items: Vec<(String, String)> = self
            .known_apps
            .iter()
            .map(|(k, (name, _))| (k.clone(), name.clone()))
            .collect();
        items.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut out = Vec::with_capacity(items.len() + 1);
        out.push((None, "All applications (Total)".to_string()));
        for (k, name) in items {
            out.push((Some(k), name));
        }
        out
    }

    /// Formats a short badge string summarizing an app's rule.
    pub fn summarize_rule(&self, rule: &Rule) -> (String, RuleBadgeKind) {
        if !rule.enabled {
            return ("Disabled".to_string(), RuleBadgeKind::Muted);
        }
        if rule.blocked {
            return ("Blocked".to_string(), RuleBadgeKind::Danger);
        }
        let u = self.settings.speed_unit;
        match (rule.down_limit_bps, rule.up_limit_bps) {
            (Some(d), Some(up)) => (
                format!("↓{} ↑{}", format_speed(d, u), format_speed(up, u)),
                RuleBadgeKind::Active,
            ),
            (Some(d), None) => {
                (format!("↓ {}", format_speed(d, u)), RuleBadgeKind::Active)
            }
            (None, Some(up)) => {
                (format!("↑ {}", format_speed(up, u)), RuleBadgeKind::Active)
            }
            (None, None) => ("—".to_string(), RuleBadgeKind::None),
        }
    }

    fn apply_rule_mutation(&mut self, rule: Rule) {
        let key = rule.app_key.0.to_lowercase();
        self.rules.insert(key, rule.clone());
        self.live_rows_rev = self.live_rows_rev.wrapping_add(1);
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::SetRule { rule });
        }
    }

    fn apply_status(&mut self, status: ServiceStatus) {
        self.paused = status.paused;
        self.shaping_active = status.shaping_active;
        self.service_version = status.version;
        self.global_limit = status.global_limit;
    }

    fn record_tick(&mut self, snap: Snapshot) {
        self.total_down_bps = snap.total_down_bps;
        self.total_up_bps = snap.total_up_bps;

        push_history(
            &mut self.total_history,
            RateSample {
                down_bps: snap.total_down_bps,
                up_bps: snap.total_up_bps,
            },
        );

        let mut seen = HashMap::with_capacity(snap.apps.len());
        for app in &snap.apps {
            let key = app.app_key.0.to_lowercase();
            seen.insert(key.clone(), (app.down_bps, app.up_bps));
            self.icons.prefetch(app.exe_path.as_deref());
            self.known_apps
                .insert(key, (app.display_name.clone(), app.exe_path.clone()));
        }

        // Advance per-app ring buffers (zero-filling absent apps so graphs scroll).
        for (key, hist) in &mut self.app_history {
            let (d, u) = seen.get(key).copied().unwrap_or((0, 0));
            push_history(
                hist,
                RateSample {
                    down_bps: d,
                    up_bps: u,
                },
            );
        }
        for (key, (d, u)) in seen {
            self.app_history.entry(key).or_insert_with(|| {
                let mut q = VecDeque::with_capacity(HISTORY_CAPACITY);
                for _ in 0..HISTORY_CAPACITY.saturating_sub(1) {
                    q.push_back(RateSample::default());
                }
                q.push_back(RateSample {
                    down_bps: d,
                    up_bps: u,
                });
                q
            });
        }

        self.apps = snap.apps;
        self.live_rows_rev = self.live_rows_rev.wrapping_add(1);
        self.chart_rev = self.chart_rev.wrapping_add(1);
    }

    fn handle_usage_report(&mut self, tag: UsageTag, report: UsageReport) {
        let now_ms = self.now_ms();
        match tag {
            UsageTag::Main => {
                for app in &report.top_apps {
                    self.icons.prefetch(app.exe_path.as_deref());
                    self.known_apps.insert(
                        app.app_key.0.to_lowercase(),
                        (app.display_name.clone(), app.exe_path.clone()),
                    );
                }
                let buckets =
                    build_range_buckets(&report, self.usage_range, now_ms);
                self.usage_total_down =
                    buckets.iter().map(|b| b.bytes_down).sum();
                self.usage_total_up = buckets.iter().map(|b| b.bytes_up).sum();
                self.usage_buckets = buckets;
                if self.usage_filter_app.is_none() {
                    self.usage_top_apps = report.top_apps;
                }
            }
            UsageTag::DailyList => {
                self.daily_days = build_daily_list(
                    &report,
                    self.usage_range.daily_list_days(),
                    now_ms,
                );
            }
            UsageTag::DayDetailHourly(day_ts_ms) => {
                for app in &report.top_apps {
                    self.icons.prefetch(app.exe_path.as_deref());
                    self.known_apps.insert(
                        app.app_key.0.to_lowercase(),
                        (app.display_name.clone(), app.exe_path.clone()),
                    );
                }
                if let Some(detail) = self.selected_day.as_mut()
                    && detail.day_ts_ms == day_ts_ms
                {
                    let buckets = build_day_hour_buckets(&report, day_ts_ms);
                    let sum_down: u64 =
                        buckets.iter().map(|b| b.bytes_down).sum();
                    let sum_up: u64 = buckets.iter().map(|b| b.bytes_up).sum();
                    let has_hourly = !report.series.is_empty()
                        || !report.top_apps.is_empty();
                    if has_hourly {
                        detail.loading = false;
                        detail.hourly_unavailable = false;
                        detail.hourly_buckets = buckets;
                        detail.bytes_down = sum_down.max(detail.bytes_down);
                        detail.bytes_up = sum_up.max(detail.bytes_up);
                        detail.apps = report.top_apps;
                    } else if detail.bytes_down > 0 || detail.bytes_up > 0 {
                        // Day is likely older than hourly retention; fall back
                        // to `usage_day` so per-app totals still load.
                        if let Some(ipc) = &self.ipc {
                            let app_key = self
                                .usage_filter_app
                                .as_ref()
                                .map(|(k, _)| AppKey(k.clone()));
                            ipc.send_usage(
                                UsageTag::DayDetailDailyFallback(day_ts_ms),
                                RequestPayload::GetUsage {
                                    app_key,
                                    from_ms: day_ts_ms,
                                    to_ms: day_ts_ms,
                                    granularity: UsageGranularity::Day,
                                },
                            );
                        } else {
                            detail.loading = false;
                            detail.hourly_unavailable = true;
                        }
                    } else {
                        detail.loading = false;
                        detail.hourly_unavailable = false;
                        detail.hourly_buckets = buckets;
                        detail.apps = Vec::new();
                    }
                }
            }
            UsageTag::DayDetailDailyFallback(day_ts_ms) => {
                for app in &report.top_apps {
                    self.icons.prefetch(app.exe_path.as_deref());
                }
                if let Some(detail) = self.selected_day.as_mut()
                    && detail.day_ts_ms == day_ts_ms
                {
                    detail.loading = false;
                    detail.hourly_unavailable = true;
                    detail.apps = report.top_apps;
                }
            }
            UsageTag::Today => {
                let down: u64 =
                    report.series.iter().map(|p| p.bytes_down).sum();
                let up: u64 = report.series.iter().map(|p| p.bytes_up).sum();
                self.today_hover_text = format!(
                    "Today: ↓ {}  ↑ {}",
                    format_bytes(down),
                    format_bytes(up)
                );
                self.sync_shell_widgets();
            }
        }
    }

    fn handle_alert_fired(&mut self, evt: AlertFiredEvent) {
        let msg = format!(
            "{} ({}) reached {} (limit: {})",
            evt.display_name,
            format_alert_period(evt.period),
            format_bytes(evt.used_bytes),
            format_bytes(evt.threshold_bytes),
        );
        self.alert_banner_message = Some(msg.clone());
        if !self.demo_mode {
            notify::show_toast("Sluice usage alert".to_string(), msg);
        }
        self.recent_fired.insert(0, evt);
        self.recent_fired.truncate(MAX_RECENT_ALERTS);
    }

    fn request_today_usage(&self) {
        let Some(ipc) = &self.ipc else { return };
        let now_ms = self.now_ms();
        let from_ms = local_midnight_ms(now_ms);
        ipc.send_usage(
            UsageTag::Today,
            RequestPayload::GetUsage {
                app_key: None,
                from_ms,
                to_ms: now_ms,
                granularity: UsageGranularity::Hour,
            },
        );
    }

    fn persist_settings(&self) {
        if let Some(ipc) = &self.ipc {
            ipc.send(RequestPayload::UpdateSettings {
                settings: self.settings.clone(),
            });
        }
    }

    fn apply_native_color_scheme(&self, tx: &mut Tx) {
        let scheme = match self.settings.theme {
            ThemePreference::System => ColorScheme::System,
            ThemePreference::Dark => ColorScheme::Dark,
            ThemePreference::Light => ColorScheme::Light,
        };
        tx.set_color_scheme(scheme);
        if let Some(handle) = &self.app_handle {
            handle.set_color_scheme(scheme);
        }
    }

    fn sync_shell_widgets(&self) {
        let unit = self.settings.speed_unit;
        let down_str = format_speed(self.total_down_bps, unit);
        let up_str = format_speed(self.total_up_bps, unit);
        if let Some(tray) = &self.tray {
            let status = if !self.connected {
                "Disconnected"
            } else if self.paused {
                "Paused"
            } else {
                "Active"
            };
            let tip = format!("Sluice ({status})\n↓ {down_str}  ↑ {up_str}");
            tray.update_state(tip, self.paused, self.connected);
        }
        if let Some(tb) = &self.taskbar {
            tb.update(TaskbarWidgetState {
                visible: self.settings.show_taskbar_speed,
                mode: self.settings.taskbar_display_mode,
                down_text: format_speed_compact(self.total_down_bps, unit),
                up_text: format_speed_compact(self.total_up_bps, unit),
                paused: self.paused,
                connected: self.connected,
                hover_text: self.today_hover_text.clone(),
            });
        }
    }

    /// Populates realistic fixture data for headless `--snap` visual inspection
    /// and interactive demo runs.
    pub fn populate_demo_data(&mut self, tab: Tab) {
        self.demo_mode = true;
        // Anchor demo time at Thu Dec 31, 2026 15:30 UTC (day 20818).
        let now_ms = 20_818 * MS_PER_DAY + 15 * MS_PER_HOUR + 30 * 60_000;
        self.now_override_ms = Some(now_ms);
        self.connected = true;
        self.shaping_active = true;
        self.service_version = "0.2.0".to_string();
        self.active_tab = tab;

        // Populate total speed history wave
        self.total_history.clear();
        for i in 0..HISTORY_CAPACITY {
            let phase = i as f64 * 0.08;
            let down = ((phase.sin() * 0.35 + 0.55) * 18_500_000.0) as u64
                + ((i % 19) as u64) * 120_000;
            let up = ((phase.cos() * 0.3 + 0.45) * 3_400_000.0) as u64
                + ((i % 11) as u64) * 35_000;
            self.total_history.push_back(RateSample {
                down_bps: down,
                up_bps: up,
            });
        }
        self.total_down_bps = 14_820_000;
        self.total_up_bps = 2_640_000;

        let demo_apps = vec![
            AppTraffic {
                app_key: AppKey::from_exe_path(
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                ),
                display_name: "Google Chrome".to_string(),
                exe_path: Some(
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe"
                        .to_string(),
                ),
                down_bps: 8_940_000,
                up_bps: 640_000,
                session_down: 1_840_000_000,
                session_up: 142_000_000,
                pids: vec![4210, 4812, 5104],
            },
            AppTraffic {
                app_key: AppKey::from_exe_path(
                    r"C:\Program Files (x86)\Steam\steam.exe",
                ),
                display_name: "Steam".to_string(),
                exe_path: Some(
                    r"C:\Program Files (x86)\Steam\steam.exe".to_string(),
                ),
                down_bps: 4_850_000,
                up_bps: 280_000,
                session_down: 6_420_000_000,
                session_up: 94_000_000,
                pids: vec![7812],
            },
            AppTraffic {
                app_key: AppKey::from_exe_path(
                    r"C:\Users\dev\AppData\Local\Discord\Discord.exe",
                ),
                display_name: "Discord".to_string(),
                exe_path: Some(
                    r"C:\Users\dev\AppData\Local\Discord\Discord.exe"
                        .to_string(),
                ),
                down_bps: 420_000,
                up_bps: 1_240_000,
                session_down: 318_000_000,
                session_up: 412_000_000,
                pids: vec![9102, 9144],
            },
            AppTraffic {
                app_key: AppKey::from_exe_path(
                    r"C:\Program Files\OneDrive\OneDrive.exe",
                ),
                display_name: "OneDrive".to_string(),
                exe_path: Some(
                    r"C:\Program Files\OneDrive\OneDrive.exe".to_string(),
                ),
                down_bps: 0,
                up_bps: 0,
                session_down: 22_000_000,
                session_up: 185_000_000,
                pids: vec![3120],
            },
            AppTraffic {
                app_key: AppKey::from_exe_path(
                    r"C:\Users\dev\.cargo\bin\cargo.exe",
                ),
                display_name: "cargo".to_string(),
                exe_path: Some(
                    r"C:\Users\dev\.cargo\bin\cargo.exe".to_string(),
                ),
                down_bps: 560_000,
                up_bps: 450_000,
                session_down: 412_000_000,
                session_up: 64_000_000,
                pids: vec![12480],
            },
            AppTraffic {
                app_key: AppKey::system(),
                display_name: "System".to_string(),
                exe_path: None,
                down_bps: 50_000,
                up_bps: 30_000,
                session_down: 54_000_000,
                session_up: 19_000_000,
                pids: vec![4],
            },
        ];

        for app in &demo_apps {
            let key = app.app_key.0.clone();
            self.known_apps.insert(
                key.clone(),
                (app.display_name.clone(), app.exe_path.clone()),
            );
            let mut q = VecDeque::with_capacity(HISTORY_CAPACITY);
            for i in 0..HISTORY_CAPACITY {
                let factor = 0.5 + 0.5 * ((i as f64 * 0.11).sin());
                q.push_back(RateSample {
                    down_bps: (app.down_bps as f64 * factor) as u64,
                    up_bps: (app.up_bps as f64 * factor) as u64,
                });
            }
            self.app_history.insert(key, q);
        }
        self.apps = demo_apps;

        // Rules
        let steam_key = r"c:\program files (x86)\steam\steam.exe".to_string();
        let onedrive_key =
            r"c:\program files\onedrive\onedrive.exe".to_string();
        self.rules.insert(
            steam_key.clone(),
            Rule {
                app_key: AppKey(steam_key),
                down_limit_bps: Some(5 * 1024 * 1024),
                up_limit_bps: Some(512 * 1024),
                blocked: false,
                enabled: true,
            },
        );
        self.rules.insert(
            onedrive_key.clone(),
            Rule {
                app_key: AppKey(onedrive_key),
                down_limit_bps: None,
                up_limit_bps: None,
                blocked: true,
                enabled: true,
            },
        );
        self.global_limit = GlobalLimit {
            down_limit_bps: Some(25 * 1024 * 1024),
            up_limit_bps: Some(5 * 1024 * 1024),
        };
        self.global_down_edit = TextEdit::new("25");
        self.global_down_unit = 1;
        self.global_up_edit = TextEdit::new("5");
        self.global_up_unit = 1;

        // Alerts
        self.alerts = vec![
            AlertRule {
                id: 1,
                app_key: None,
                period: AlertPeriod::Daily,
                threshold_bytes: 25 * 1024 * 1024 * 1024,
                enabled: true,
            },
            AlertRule {
                id: 2,
                app_key: Some(AppKey(
                    r"c:\program files (x86)\steam\steam.exe".to_string(),
                )),
                period: AlertPeriod::Weekly,
                threshold_bytes: 50 * 1024 * 1024 * 1024,
                enabled: true,
            },
        ];
        self.recent_fired = vec![AlertFiredEvent {
            alert_id: 2,
            app_key: Some(AppKey(
                r"c:\program files (x86)\steam\steam.exe".to_string(),
            )),
            display_name: "Steam".to_string(),
            period: AlertPeriod::Weekly,
            used_bytes: 54 * 1024 * 1024 * 1024,
            threshold_bytes: 50 * 1024 * 1024 * 1024,
            timestamp_ms: now_ms - 18 * 60_000,
        }];

        self.usage_range = UsageRange::Days7;
        self.rebuild_demo_usage();
        self.live_rows_rev = self.live_rows_rev.wrapping_add(1);
        self.chart_rev = self.chart_rev.wrapping_add(1);
    }

    fn rebuild_demo_usage(&mut self) {
        let now_ms = self.now_ms();
        let today = floor_utc_day_ms(now_ms);
        let scale = if self.usage_filter_app.is_some() {
            0.42
        } else {
            1.0
        };

        let daily_count = self.usage_range.daily_list_days();
        let mut days = Vec::with_capacity(daily_count);
        for offset in 0..daily_count {
            let day_ts = today.saturating_sub((offset as u64) * MS_PER_DAY);
            let wave = ((offset * 37 + 11) % 10) as f64 / 10.0;
            let down = ((2.4 + wave * 9.8) * 1_073_741_824.0 * scale) as u64;
            let up = ((0.35 + wave * 1.45) * 1_073_741_824.0 * scale) as u64;
            days.push(DaySummary {
                day_ts_ms: day_ts,
                bytes_down: down,
                bytes_up: up,
            });
        }
        self.daily_days = days;

        // Build range chart buckets
        let buckets: Vec<UsageBucket> = match self.usage_range {
            UsageRange::Days7 | UsageRange::Days30 => self
                .daily_days
                .iter()
                .rev()
                .map(|d| UsageBucket {
                    timestamp_ms: d.day_ts_ms,
                    label: format_day_short(d.day_ts_ms, now_ms),
                    bytes_down: d.bytes_down,
                    bytes_up: d.bytes_up,
                })
                .collect(),
            UsageRange::Hours24 => {
                let end_h = floor_utc_hour_ms(now_ms);
                (0..24)
                    .map(|i| {
                        let ts = end_h.saturating_sub((23 - i) * MS_PER_HOUR);
                        let w = ((i * 5 + 3) % 9) as f64 / 9.0;
                        UsageBucket {
                            timestamp_ms: ts,
                            label: format_utc_hour(ts),
                            bytes_down: ((180.0 + w * 620.0)
                                * 1_048_576.0
                                * scale)
                                as u64,
                            bytes_up: ((24.0 + w * 110.0) * 1_048_576.0 * scale)
                                as u64,
                        }
                    })
                    .collect()
            }
            UsageRange::Hour1 => (0..60)
                .map(|i| {
                    let ts = now_ms.saturating_sub((59 - i) * 60_000);
                    let w = ((i * 7 + 1) % 10) as f64 / 10.0;
                    UsageBucket {
                        timestamp_ms: ts,
                        label: format_utc_hm(ts),
                        bytes_down: ((12.0 + w * 48.0) * 1_048_576.0 * scale)
                            as u64,
                        bytes_up: ((2.0 + w * 9.0) * 1_048_576.0 * scale)
                            as u64,
                    }
                })
                .collect(),
        };

        self.usage_total_down = buckets.iter().map(|b| b.bytes_down).sum();
        self.usage_total_up = buckets.iter().map(|b| b.bytes_up).sum();
        self.usage_buckets = buckets;

        if self.usage_filter_app.is_none() {
            self.usage_top_apps = vec![
                AppUsageSummary {
                    app_key: AppKey::from_exe_path(
                        r"C:\Program Files (x86)\Steam\steam.exe",
                    ),
                    display_name: "Steam".to_string(),
                    exe_path: Some(
                        r"C:\Program Files (x86)\Steam\steam.exe".to_string(),
                    ),
                    bytes_down: 24_800_000_000,
                    bytes_up: 610_000_000,
                },
                AppUsageSummary {
                    app_key: AppKey::from_exe_path(
                        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                    ),
                    display_name: "Google Chrome".to_string(),
                    exe_path: Some(
                        r"C:\Program Files\Google\Chrome\Application\chrome.exe"
                            .to_string(),
                    ),
                    bytes_down: 14_200_000_000,
                    bytes_up: 1_940_000_000,
                },
                AppUsageSummary {
                    app_key: AppKey::from_exe_path(
                        r"C:\Users\dev\AppData\Local\Discord\Discord.exe",
                    ),
                    display_name: "Discord".to_string(),
                    exe_path: Some(
                        r"C:\Users\dev\AppData\Local\Discord\Discord.exe"
                            .to_string(),
                    ),
                    bytes_down: 3_120_000_000,
                    bytes_up: 2_480_000_000,
                },
                AppUsageSummary {
                    app_key: AppKey::from_exe_path(
                        r"C:\Users\dev\.cargo\bin\cargo.exe",
                    ),
                    display_name: "cargo".to_string(),
                    exe_path: Some(
                        r"C:\Users\dev\.cargo\bin\cargo.exe".to_string(),
                    ),
                    bytes_down: 1_950_000_000,
                    bytes_up: 320_000_000,
                },
            ];
        }

        if let Some(day_ts) = self.selected_day.as_ref().map(|d| d.day_ts_ms) {
            if let Some(summary) =
                self.daily_days.iter().find(|d| d.day_ts_ms == day_ts)
            {
                self.selected_day = Some(build_demo_day_detail(
                    day_ts,
                    summary.bytes_down,
                    summary.bytes_up,
                    self.usage_filter_app.as_ref().map(|(k, _)| k.as_str()),
                ));
            } else {
                self.selected_day = None;
            }
        }
    }
}

/// Visual tone for a Live table rule badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleBadgeKind {
    None,
    Active,
    Danger,
    Muted,
}

fn rule_pin_rank(rule: Option<&Rule>) -> u8 {
    match rule {
        Some(r) if r.enabled && r.blocked => 0,
        Some(r) if r.enabled => 1,
        Some(_) => 2,
        None => 3,
    }
}

fn push_history(buf: &mut VecDeque<RateSample>, sample: RateSample) {
    while buf.len() >= HISTORY_CAPACITY {
        buf.pop_front();
    }
    buf.push_back(sample);
}

fn build_range_buckets(
    report: &UsageReport,
    range: UsageRange,
    now_ms: u64,
) -> Vec<UsageBucket> {
    let mut by_ts: HashMap<u64, (u64, u64)> =
        HashMap::with_capacity(report.series.len());
    for pt in &report.series {
        let entry = by_ts.entry(pt.timestamp_ms).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(pt.bytes_down);
        entry.1 = entry.1.saturating_add(pt.bytes_up);
    }

    let count = range.bucket_count();
    let mut out = Vec::with_capacity(count);
    match range {
        UsageRange::Hour1 => {
            let end_min = now_ms - (now_ms % 60_000);
            for i in 0..count {
                let ts =
                    end_min.saturating_sub(((count - 1 - i) as u64) * 60_000);
                let (d, u) = by_ts.get(&ts).copied().unwrap_or((0, 0));
                out.push(UsageBucket {
                    timestamp_ms: ts,
                    label: format_utc_hm(ts),
                    bytes_down: d,
                    bytes_up: u,
                });
            }
        }
        UsageRange::Hours24 => {
            let end_h = floor_utc_hour_ms(now_ms);
            for i in 0..count {
                let ts = end_h
                    .saturating_sub(((count - 1 - i) as u64) * MS_PER_HOUR);
                let (d, u) = by_ts.get(&ts).copied().unwrap_or((0, 0));
                out.push(UsageBucket {
                    timestamp_ms: ts,
                    label: format_utc_hour(ts),
                    bytes_down: d,
                    bytes_up: u,
                });
            }
        }
        UsageRange::Days7 | UsageRange::Days30 => {
            let today = floor_utc_day_ms(now_ms);
            for i in 0..count {
                let ts =
                    today.saturating_sub(((count - 1 - i) as u64) * MS_PER_DAY);
                let (d, u) = by_ts.get(&ts).copied().unwrap_or((0, 0));
                out.push(UsageBucket {
                    timestamp_ms: ts,
                    label: format_day_short(ts, now_ms),
                    bytes_down: d,
                    bytes_up: u,
                });
            }
        }
    }
    out
}

fn build_daily_list(
    report: &UsageReport,
    day_count: usize,
    now_ms: u64,
) -> Vec<DaySummary> {
    let mut by_day: HashMap<u64, (u64, u64)> = HashMap::new();
    for pt in &report.series {
        let day_ts = floor_utc_day_ms(pt.timestamp_ms);
        let entry = by_day.entry(day_ts).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(pt.bytes_down);
        entry.1 = entry.1.saturating_add(pt.bytes_up);
    }

    let today = floor_utc_day_ms(now_ms);
    let mut days = Vec::with_capacity(day_count);
    for offset in 0..day_count {
        let day_ts = today.saturating_sub((offset as u64) * MS_PER_DAY);
        let (down, up) = by_day.get(&day_ts).copied().unwrap_or((0, 0));
        days.push(DaySummary {
            day_ts_ms: day_ts,
            bytes_down: down,
            bytes_up: up,
        });
    }
    days
}

fn empty_day_hour_buckets(day_start_ms: u64) -> Vec<UsageBucket> {
    (0..24)
        .map(|h| {
            let ts = day_start_ms.saturating_add(h * MS_PER_HOUR);
            UsageBucket {
                timestamp_ms: ts,
                label: format!("{h:02}:00 UTC"),
                bytes_down: 0,
                bytes_up: 0,
            }
        })
        .collect()
}

fn build_day_hour_buckets(
    report: &UsageReport,
    day_start_ms: u64,
) -> Vec<UsageBucket> {
    let mut by_hour: HashMap<u64, (u64, u64)> = HashMap::new();
    for pt in &report.series {
        let h_ts = floor_utc_hour_ms(pt.timestamp_ms);
        let entry = by_hour.entry(h_ts).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(pt.bytes_down);
        entry.1 = entry.1.saturating_add(pt.bytes_up);
    }
    (0..24)
        .map(|h| {
            let ts = day_start_ms.saturating_add(h * MS_PER_HOUR);
            let (d, u) = by_hour.get(&ts).copied().unwrap_or((0, 0));
            UsageBucket {
                timestamp_ms: ts,
                label: format!("{h:02}:00 UTC"),
                bytes_down: d,
                bytes_up: u,
            }
        })
        .collect()
}

fn build_demo_day_detail(
    day_start_ms: u64,
    total_down: u64,
    total_up: u64,
    filter_key: Option<&str>,
) -> DayDetailState {
    let weights: [f64; 24] = [
        0.01, 0.01, 0.005, 0.005, 0.01, 0.015, 0.02, 0.035, 0.055, 0.075,
        0.085, 0.07, 0.06, 0.065, 0.08, 0.07, 0.065, 0.055, 0.06, 0.055, 0.045,
        0.03, 0.02, 0.015,
    ];
    let w_sum: f64 = weights.iter().sum();
    let hourly_buckets = (0..24)
        .map(|h| {
            let ts = day_start_ms.saturating_add(h as u64 * MS_PER_HOUR);
            let frac = weights[h] / w_sum;
            UsageBucket {
                timestamp_ms: ts,
                label: format!("{h:02}:00 UTC"),
                bytes_down: (total_down as f64 * frac) as u64,
                bytes_up: (total_up as f64 * frac) as u64,
            }
        })
        .collect();

    let mut apps = vec![
        AppUsageSummary {
            app_key: AppKey::from_exe_path(
                r"C:\Program Files (x86)\Steam\steam.exe",
            ),
            display_name: "Steam".to_string(),
            exe_path: Some(
                r"C:\Program Files (x86)\Steam\steam.exe".to_string(),
            ),
            bytes_down: (total_down as f64 * 0.48) as u64,
            bytes_up: (total_up as f64 * 0.14) as u64,
        },
        AppUsageSummary {
            app_key: AppKey::from_exe_path(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            ),
            display_name: "Google Chrome".to_string(),
            exe_path: Some(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe"
                    .to_string(),
            ),
            bytes_down: (total_down as f64 * 0.31) as u64,
            bytes_up: (total_up as f64 * 0.38) as u64,
        },
        AppUsageSummary {
            app_key: AppKey::from_exe_path(
                r"C:\Users\dev\AppData\Local\Discord\Discord.exe",
            ),
            display_name: "Discord".to_string(),
            exe_path: Some(
                r"C:\Users\dev\AppData\Local\Discord\Discord.exe".to_string(),
            ),
            bytes_down: (total_down as f64 * 0.12) as u64,
            bytes_up: (total_up as f64 * 0.36) as u64,
        },
        AppUsageSummary {
            app_key: AppKey::from_exe_path(
                r"C:\Users\dev\.cargo\bin\cargo.exe",
            ),
            display_name: "cargo".to_string(),
            exe_path: Some(r"C:\Users\dev\.cargo\bin\cargo.exe".to_string()),
            bytes_down: (total_down as f64 * 0.09) as u64,
            bytes_up: (total_up as f64 * 0.12) as u64,
        },
    ];
    if let Some(fk) = filter_key {
        apps.retain(|a| a.app_key.0 == fk);
    }

    DayDetailState {
        day_ts_ms: day_start_ms,
        loading: false,
        hourly_unavailable: false,
        bytes_down: total_down,
        bytes_up: total_up,
        hourly_buckets,
        hourly_hovered: None,
        apps,
    }
}

/// Formats up to 6 PIDs cleanly for the Live app inspector.
pub fn format_pids(pids: &[u32]) -> String {
    if pids.is_empty() {
        return "None in last tick".to_string();
    }
    let shown: Vec<String> = pids.iter().take(6).map(u32::to_string).collect();
    if pids.len() > 6 {
        format!("{}, +{}", shown.join(", "), pids.len() - 6)
    } else {
        shown.join(", ")
    }
}

/// Formats a day detail header string such as `"Thu, Dec 31, 2026"`.
pub fn format_selected_day_title(day_ts_ms: u64, now_ms: u64) -> String {
    let short = format_day_short(day_ts_ms, now_ms);
    let full = format_day_full(day_ts_ms);
    if short == "Today" || short == "Yesterday" {
        format!("{short} — {full}")
    } else {
        full
    }
}
