//! The clock.
//!
//! The clock. The browser host asks `Date`; the command line formats the
//! operating system's time itself. Written out rather than pulled in as a
//! dependency: this is the only place in the kernel that needs a calendar, and
//! a date-time crate would be a large dependency for `date` and `uptime`.

/// The full timestamp, as `motd` and `uptime` show it.
pub fn now_string() -> String {
    crate::host::host().now_string()
}

/// The command line's short form, "Thu Oct 01 2026".
pub fn date_string() -> String {
    crate::host::host().date_string()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_now_string() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_epoch(secs)
}

/// The command line's short form, "Thu Oct 01 2026".
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn native_date_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    date_string_from_epoch(secs)
}

pub fn date_string_from_epoch(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday = WEEKDAYS[days.rem_euclid(7) as usize];
    format!(
        "{} {} {:02} {}",
        weekday,
        MONTHS[(month - 1) as usize],
        day,
        year
    )
}

const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

/// The abbreviated month names, shared with `ls` rather than duplicated: two
/// copies is two places to forget a month.
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The month for a 1-based month number.
pub fn month_abbr(number: usize) -> &'static str {
    MONTHS.get(number.wrapping_sub(1)).copied().unwrap_or("")
}

/// Format seconds since the Unix epoch the way `Date.toString` does.
///
/// "Wed Oct 01 2026 19:30:00 GMT+0000 (Coordinated Universal Time)"
pub fn format_epoch(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    let (year, month, day) = civil_from_days(days);
    // 1970-01-01 was a Thursday, which is why WEEKDAYS starts there.
    let weekday = WEEKDAYS[days.rem_euclid(7) as usize];

    format!(
        "{} {} {:02} {} {:02}:{:02}:{:02} GMT+0000 (Coordinated Universal Time)",
        weekday,
        MONTHS[(month - 1) as usize],
        day,
        year,
        hour,
        minute,
        second
    )
}

/// Days since the Unix epoch to a civil (y, m, d) date.
///
/// This is Howard Hinnant's `civil_from_days`, which puts the year/month/day
/// conversion in a few integer operations and needs no lookup tables. Days are
/// counted from 1970-01-01, and the era is chosen so the arithmetic stays exact
/// for negative days, which is what pre-1970 timestamps produce.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i64, month: i64, date: i64) -> i64 {
        // Inverse of civil_from_days, by asking civil_from_days for the days
        // that produce the date we want.
        for candidate in -800_000..400_000 {
            if civil_from_days(candidate) == (year, month as u32, date as u32) {
                return candidate;
            }
        }
        panic!("no day found for {}-{}-{}", year, month, date);
    }

    #[test]
    fn the_epoch_itself() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn a_leap_day() {
        // 2024 is a leap year, so 29 Feb exists and 30 Feb does not.
        assert_eq!(civil_from_days(day(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn a_century_that_is_not_a_leap_year() {
        assert_eq!(civil_from_days(day(1900, 2, 28)), (1900, 2, 28));
    }

    #[test]
    fn dates_before_the_epoch_stay_ordered() {
        // Negative days are the case a naive implementation gets wrong.
        let before = civil_from_days(-1);
        assert_eq!(before, (1969, 12, 31));
    }

    #[test]
    fn round_trips_a_spread_of_dates() {
        for (y, m, d) in [
            (1970, 1, 1),
            (1999, 12, 31),
            (2000, 2, 29),
            (2026, 10, 1),
            (2038, 1, 19),
        ] {
            assert_eq!(civil_from_days(day(y, m, d)), (y, m as u32, d as u32));
        }
    }

    #[test]
    fn formats_the_epoch_as_a_date() {
        assert!(format_epoch(0).starts_with("Thu Jan 01 1970 00:00:00"));
    }

    #[test]
    fn the_short_form_is_the_shape_the_browser_shows() {
        // "Thu Jan 01 1970" — the epoch, which is also the case that pins the
        // weekday, since 1970-01-01 was a Thursday.
        assert_eq!(date_string_from_epoch(0), "Thu Jan 01 1970");
        assert_eq!(date_string_from_epoch(1_789_000_000), "Thu Sep 10 2026");
    }

    #[test]
    fn formats_a_known_moment() {
        // 2026-10-01 19:30:00 UTC
        let secs = day(2026, 10, 1) * 86_400 + 19 * 3600 + 30 * 60;
        assert!(format_epoch(secs).starts_with("Thu Oct 01 2026 19:30:00"));
    }
}
