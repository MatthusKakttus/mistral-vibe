//! Wall-clock formatting for epoch-millisecond timestamps and elapsed durations.

/// `<1s`, `12s`, `1m 12s`, `1h 2m 3s`.
pub fn elapsed(ms: u64) -> String {
    let seconds = ms / 1_000;
    let (hours, minutes, seconds) = (seconds / 3_600, seconds % 3_600 / 60, seconds % 60);
    match (hours, minutes, seconds) {
        (0, 0, 0) => "<1s".to_owned(),
        (0, 0, _) => format!("{seconds}s"),
        (0, _, _) => format!("{minutes}m {seconds}s"),
        _ => format!("{hours}h {minutes}m {seconds}s"),
    }
}

/// Local `%Y-%m-%d %H:%M:%S %Z`, as the app-server formats scheduled runs.
pub fn format_local(ms: u64) -> String {
    format_local_pattern(ms, true)
}

/// How far `now` (Unix seconds) is between two RFC 3339 instants, in percent.
pub fn elapsed_percent(start: &str, end: &str, now: f64) -> Option<f64> {
    let start = parse_rfc3339(start)?.unix_timestamp() as f64;
    let end = parse_rfc3339(end)?.unix_timestamp() as f64;
    percent_between(start, end, now)
}

/// How far `now` (Unix seconds) is through `start`..`end` (Unix seconds), in percent.
pub fn percent_between(start: f64, end: f64, now: f64) -> Option<f64> {
    (end > start).then(|| ((now - start) / (end - start) * 100.0).clamp(0.0, 100.0))
}

pub(crate) fn parse_rfc3339(value: &str) -> Option<time::OffsetDateTime> {
    use time::format_description::well_known::Rfc3339;
    time::OffsetDateTime::parse(value, &Rfc3339).ok()
}

/// Local `%Y-%m-%d %H:%M:%S` (no zone), as the debug console stamps log entries.
pub fn format_local_seconds(ms: u64) -> String {
    format_local_pattern(ms, false)
}

#[cfg(unix)]
fn local_tm(ms: u64) -> Option<libc::tm> {
    extern "C" {
        fn tzset();
    }
    let seconds = (ms / 1_000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { tzset() };
    (!unsafe { libc::localtime_r(&seconds, &mut tm) }.is_null()).then_some(tm)
}

#[cfg(unix)]
fn format_local_pattern(ms: u64, with_zone: bool) -> String {
    let Some(tm) = local_tm(ms) else {
        return format_utc_pattern(ms, with_zone);
    };
    let pattern = if with_zone {
        c"%Y-%m-%d %H:%M:%S %Z"
    } else {
        c"%Y-%m-%d %H:%M:%S"
    };
    let mut buffer = [0u8; 64];
    let written = unsafe {
        libc::strftime(
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            pattern.as_ptr(),
            &tm,
        )
    };
    if written == 0 {
        return format_utc_pattern(ms, with_zone);
    }
    String::from_utf8_lossy(&buffer[..written]).into_owned()
}

#[cfg(unix)]
pub fn local_month_day(ms: u64) -> (u8, u8) {
    local_tm(ms).map_or_else(
        || utc_month_day(ms),
        |tm| ((tm.tm_mon + 1) as u8, tm.tm_mday as u8),
    )
}

#[cfg(not(unix))]
pub fn local_month_day(ms: u64) -> (u8, u8) {
    utc_month_day(ms)
}

fn utc_month_day(ms: u64) -> (u8, u8) {
    let (_, month, day) = civil_from_days((ms / 1_000 / 86_400) as i64);
    (month as u8, day as u8)
}

#[cfg(not(unix))]
fn format_local_pattern(ms: u64, with_zone: bool) -> String {
    format_utc_pattern(ms, with_zone)
}

/// `%Y-%m-%d %H:%M:%S`, with a ` UTC` suffix when `with_zone` (the fallback
/// can't render a zone name without libc).
fn format_utc_pattern(ms: u64, with_zone: bool) -> String {
    let seconds = ms / 1_000;
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    let time = seconds % 86_400;
    let zone = if with_zone { " UTC" } else { "" };
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}{zone}",
        time / 3_600,
        time % 3_600 / 60,
        time % 60
    )
}

/// `%Y-%m-%d %H:%M:%S UTC`.
pub fn format_utc(ms: u64) -> String {
    format_utc_pattern(ms, true)
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to a proleptic Gregorian date.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
