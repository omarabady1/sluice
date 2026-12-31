//! Formatting, calendar, and parsing helpers for speeds, byte totals, dates,
//! and user limit/threshold inputs.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use protocol::{AlertPeriod, AppKey, SpeedUnit};

const KIB: f64 = 1024.0;
const MIB: f64 = KIB * 1024.0;
const GIB: f64 = MIB * 1024.0;

/// Milliseconds in one UTC hour.
pub const MS_PER_HOUR: u64 = 3_600_000;

/// Milliseconds in one UTC day.
pub const MS_PER_DAY: u64 = 86_400_000;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
    "Nov", "Dec",
];

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Returns the current Unix epoch time in milliseconds.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Floors a Unix millisecond timestamp to the start of its UTC day.
pub fn floor_utc_day_ms(ts_ms: u64) -> u64 {
    ts_ms - (ts_ms % MS_PER_DAY)
}

/// Floors a Unix millisecond timestamp to the start of its UTC hour.
pub fn floor_utc_hour_ms(ts_ms: u64) -> u64 {
    ts_ms - (ts_ms % MS_PER_HOUR)
}

/// Converts days since 1970-01-01 to `(year, month 1..=12, day 1..=31)` using
/// Howard Hinnant's civil-from-days algorithm.
pub fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

/// Formats a UTC day timestamp into a concise label such as `"Today"`,
/// `"Yesterday"`, or `"Dec 29"`.
pub fn format_day_short(day_ts_ms: u64, today_ts_ms: u64) -> String {
    let day_start = floor_utc_day_ms(day_ts_ms);
    let today_start = floor_utc_day_ms(today_ts_ms);
    if day_start == today_start {
        return "Today".to_string();
    }
    if day_start.saturating_add(MS_PER_DAY) == today_start {
        return "Yesterday".to_string();
    }
    let days = (day_start / MS_PER_DAY) as i64;
    let (_, m, d) = civil_from_days(days);
    let month = MONTHS.get((m.saturating_sub(1)) as usize).unwrap_or(&"");
    format!("{month} {d}")
}

/// Formats a UTC day timestamp into a detailed header such as
/// `"Thu, Dec 31, 2026"`.
pub fn format_day_full(day_ts_ms: u64) -> String {
    let days = (floor_utc_day_ms(day_ts_ms) / MS_PER_DAY) as i64;
    let (y, m, d) = civil_from_days(days);
    let wd_idx = (days + 3).rem_euclid(7) as usize;
    let wd = WEEKDAYS.get(wd_idx).copied().unwrap_or("Day");
    let month = MONTHS.get((m.saturating_sub(1)) as usize).unwrap_or(&"");
    format!("{wd}, {month} {d}, {y}")
}

/// Formats a UTC day timestamp as `"Mon · Dec 28"` for sub-labels.
pub fn format_day_weekday_date(day_ts_ms: u64) -> String {
    let days = (floor_utc_day_ms(day_ts_ms) / MS_PER_DAY) as i64;
    let (_, m, d) = civil_from_days(days);
    let wd_idx = (days + 3).rem_euclid(7) as usize;
    let wd = WEEKDAYS.get(wd_idx).copied().unwrap_or("Day");
    let month = MONTHS.get((m.saturating_sub(1)) as usize).unwrap_or(&"");
    format!("{wd}, {month} {d}")
}

/// Formats a UTC timestamp as `"HH:00"` for hourly bar chart labels.
pub fn format_utc_hour(ts_ms: u64) -> String {
    let hour = ((ts_ms / 1_000) % 86_400) / 3_600;
    format!("{hour:02}:00")
}

/// Formats a UTC timestamp as `"HH:MM"` for minute bar chart labels.
pub fn format_utc_hm(ts_ms: u64) -> String {
    let secs = (ts_ms / 1_000) % 86_400;
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    format!("{h:02}:{m:02}")
}

/// Computes local midnight (today 00:00 local time) as a Unix ms timestamp.
pub fn local_midnight_ms(now_ms: u64) -> u64 {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let local = unsafe { GetLocalTime() };
        let elapsed_secs = u64::from(local.wHour) * 3_600
            + u64::from(local.wMinute) * 60
            + u64::from(local.wSecond);
        let elapsed_ms = elapsed_secs * 1_000 + u64::from(local.wMilliseconds);
        now_ms.saturating_sub(elapsed_ms)
    }
    #[cfg(not(target_os = "windows"))]
    {
        floor_utc_day_ms(now_ms)
    }
}

/// Formats a byte rate using either Bytes/s (base 1024) or Bits/s (base 1000).
pub fn format_speed(bytes_per_sec: u64, unit: SpeedUnit) -> String {
    match unit {
        SpeedUnit::BitsPerSec => {
            let bits = (bytes_per_sec as f64) * 8.0;
            if bits >= 1_000_000_000.0 {
                format!("{:.2} Gbps", bits / 1_000_000_000.0)
            } else if bits >= 1_000_000.0 {
                format!("{:.2} Mbps", bits / 1_000_000.0)
            } else if bits >= 1_000.0 {
                format!("{:.1} Kbps", bits / 1_000.0)
            } else {
                format!("{} bps", bits.round() as u64)
            }
        }
        SpeedUnit::BytesPerSec => {
            let v = bytes_per_sec as f64;
            if v >= GIB {
                format!("{:.2} GB/s", v / GIB)
            } else if v >= MIB {
                format!("{:.2} MB/s", v / MIB)
            } else if v >= KIB {
                format!("{:.1} KB/s", v / KIB)
            } else {
                format!("{bytes_per_sec} B/s")
            }
        }
    }
}

/// Formats a byte rate compactly for the narrow Windows taskbar widget.
pub fn format_speed_compact(bytes_per_sec: u64, unit: SpeedUnit) -> String {
    match unit {
        SpeedUnit::BitsPerSec => {
            let bits = (bytes_per_sec as f64) * 8.0;
            if bits >= 1_000_000_000.0 {
                format!("{:.2} Gb/s", bits / 1_000_000_000.0)
            } else if bits >= 1_000_000.0 {
                format!("{:.1} Mb/s", bits / 1_000_000.0)
            } else if bits >= 10_000.0 {
                format!("{:.0} Kb/s", bits / 1_000.0)
            } else {
                format!("{:.1} Kb/s", bits / 1_000.0)
            }
        }
        SpeedUnit::BytesPerSec => {
            let v = bytes_per_sec as f64;
            if v >= 1000.0 * MIB {
                format!("{:.2} G/s", v / GIB)
            } else if v >= 1000.0 * KIB {
                format!("{:.1} M/s", v / MIB)
            } else if v >= 10.0 * KIB {
                format!("{:.0} K/s", v / KIB)
            } else {
                format!("{:.1} K/s", v / KIB)
            }
        }
    }
}

/// Formats cumulative byte totals using base-1024 units.
pub fn format_bytes(bytes: u64) -> String {
    engine::format::format_bytes(bytes)
}

/// Splits an optional bytes/s limit into `(value_text, unit_index)` where
/// `0 = KB/s` and `1 = MB/s`.
pub fn split_limit_for_input(bytes_per_sec: Option<u64>) -> (String, usize) {
    let Some(bps) = bytes_per_sec.filter(|&v| v > 0) else {
        return (String::new(), 0);
    };
    if (bps as f64) >= MIB {
        let mb = (bps as f64) / MIB;
        (trim_float(mb, 2), 1)
    } else {
        let kb = (bps as f64) / KIB;
        (trim_float(kb, 1), 0)
    }
}

/// Parses a numeric string and unit index (`0 = KB/s`, `1 = MB/s`) into
/// bytes/s. Empty or non-positive values return `None` (unlimited).
pub fn parse_limit_input(raw: &str, unit_index: usize) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: f64 = trimmed.parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    let factor = if unit_index == 1 { MIB } else { KIB };
    Some((val * factor).round() as u64)
}

/// Parses a numeric string and unit index (`0 = MB`, `1 = GB`) into bytes.
pub fn parse_bytes_threshold(raw: &str, unit_index: usize) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: f64 = trimmed.parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    let factor = if unit_index == 1 { GIB } else { MIB };
    Some((val * factor).round() as u64)
}

/// Human-readable label for an [`AlertPeriod`].
pub fn format_alert_period(period: AlertPeriod) -> &'static str {
    match period {
        AlertPeriod::Daily => "Daily",
        AlertPeriod::Weekly => "Weekly",
        AlertPeriod::Monthly => "Monthly",
    }
}

/// Formats a Unix millisecond timestamp as `HH:MM:SS UTC`.
pub fn format_utc_hms(ts_ms: u64) -> String {
    let secs_in_day = (ts_ms / 1_000) % 86_400;
    let h = secs_in_day / 3_600;
    let m = (secs_in_day % 3_600) / 60;
    let s = secs_in_day % 60;
    format!("{h:02}:{m:02}:{s:02} UTC")
}

/// Derives a readable fallback application name from a canonical [`AppKey`].
pub fn display_name_from_key(app_key: &str) -> String {
    if app_key == AppKey::SYSTEM {
        return "System".to_string();
    }
    if app_key == AppKey::UNKNOWN {
        return "Unknown".to_string();
    }
    let stripped = app_key.strip_prefix("name:").unwrap_or(app_key);
    Path::new(stripped)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(stripped)
        .to_string()
}

/// Rounds a bytes/sec peak up to a clean chart Y-axis ceiling aligned with
/// the displayed unit (base-1024 for Bytes/s, base-1000 for Bits/s) so tick
/// labels land on round numbers like `8 MB/s`, `16 MB/s`, or `24 MB/s`.
pub fn nice_ceil_bps(max_bps: u64, unit: SpeedUnit) -> u64 {
    match unit {
        SpeedUnit::BytesPerSec => nice_ceil_binary(max_bps.max(8 * 1024)),
        SpeedUnit::BitsPerSec => {
            let bits = max_bps.saturating_mul(8).max(10_000);
            let nice_bits = nice_ceil_decimal(bits);
            nice_bits.div_ceil(8)
        }
    }
}

/// Rounds a byte volume peak up to a clean binary (base-1024) Y-axis ceiling
/// so bar-chart ticks land on even values like `8 GB`, `16 GB`, or `512 MB`.
pub fn nice_ceil_bytes(max_bytes: u64) -> u64 {
    nice_ceil_binary(max_bytes.max(64 * 1024))
}

/// Formats a round chart Y-axis speed tick without trailing `.00` clutter.
pub fn format_speed_tick(bytes_per_sec: u64, unit: SpeedUnit) -> String {
    if bytes_per_sec == 0 {
        return "0".to_string();
    }
    match unit {
        SpeedUnit::BitsPerSec => {
            let bits = (bytes_per_sec as f64) * 8.0;
            if bits >= 1_000_000_000.0 {
                format!("{} Gbps", trim_float(bits / 1_000_000_000.0, 1))
            } else if bits >= 1_000_000.0 {
                format!("{} Mbps", trim_float(bits / 1_000_000.0, 1))
            } else if bits >= 1_000.0 {
                format!("{} Kbps", trim_float(bits / 1_000.0, 0))
            } else {
                format!("{} bps", bits.round() as u64)
            }
        }
        SpeedUnit::BytesPerSec => {
            let v = bytes_per_sec as f64;
            if v >= GIB {
                format!("{} GB/s", trim_float(v / GIB, 1))
            } else if v >= MIB {
                format!("{} MB/s", trim_float(v / MIB, 1))
            } else if v >= KIB {
                format!("{} KB/s", trim_float(v / KIB, 0))
            } else {
                format!("{bytes_per_sec} B/s")
            }
        }
    }
}

/// Formats a round chart Y-axis byte tick cleanly (e.g. `16 GB`, `512 MB`, `0`).
pub fn format_bytes_tick(bytes: u64) -> String {
    if bytes == 0 {
        return "0".to_string();
    }
    let v = bytes as f64;
    if v >= GIB {
        format!("{} GB", trim_float(v / GIB, 1))
    } else if v >= MIB {
        format!("{} MB", trim_float(v / MIB, 1))
    } else if v >= KIB {
        format!("{} KB", trim_float(v / KIB, 0))
    } else {
        format!("{bytes} B")
    }
}

fn nice_ceil_binary(val: u64) -> u64 {
    const STEPS: &[u64] = &[
        1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512,
        768, 1024,
    ];
    let mut base = 1u64;
    while val > base.saturating_mul(1024) && base <= (1u64 << 50) {
        base = base.saturating_mul(1024);
    }
    for &step in STEPS {
        let candidate = base.saturating_mul(step);
        if candidate >= val {
            return candidate;
        }
    }
    base.saturating_mul(1024)
}

fn nice_ceil_decimal(val: u64) -> u64 {
    let v = val.max(1) as f64;
    let exp = v.log10().floor();
    let mag = 10f64.powf(exp);
    let norm = v / mag;
    let step = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 4.0 {
        4.0
    } else if norm <= 5.0 {
        5.0
    } else if norm <= 8.0 {
        8.0
    } else {
        10.0
    };
    (step * mag).round() as u64
}

fn trim_float(value: f64, decimals: usize) -> String {
    let s = format!("{value:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_day_labels_and_full_dates() {
        // 2026-12-31 is Thursday (days_since_epoch = 20818)
        let dec31 = 20_818 * MS_PER_DAY;
        let dec30 = 20_817 * MS_PER_DAY;
        let dec28 = 20_815 * MS_PER_DAY;
        assert_eq!(format_day_short(dec31, dec31 + 12_345), "Today");
        assert_eq!(format_day_short(dec30, dec31 + 12_345), "Yesterday");
        assert_eq!(format_day_short(dec28, dec31 + 12_345), "Dec 28");
        assert_eq!(format_day_full(dec31), "Thu, Dec 31, 2026");
        assert_eq!(format_utc_hour(dec31 + 14 * MS_PER_HOUR), "14:00");
    }

    #[test]
    fn formats_speeds_and_parses_limits() {
        assert_eq!(format_speed(1024, SpeedUnit::BytesPerSec), "1.0 KB/s");
        assert_eq!(format_speed(125_000, SpeedUnit::BitsPerSec), "1.00 Mbps");
        assert_eq!(parse_limit_input("500", 0), Some(512_000));
        assert_eq!(parse_limit_input("1.5", 1), Some(1_572_864));
        assert_eq!(parse_bytes_threshold("2", 1), Some(2_147_483_648));
    }
}
