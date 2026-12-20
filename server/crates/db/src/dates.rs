//! Calendar dates as `YYYY-MM-DD` text (what `reads.started_on` / `finished_on` store). No time
//! zone: a read happened on the reader's own day. Plain text compares in date order.

/// Is `text` exactly `YYYY-MM-DD`, a real day of the proleptic Gregorian calendar, with a year
/// from 1000 to 9999? (`2024-02-29` yes, `2023-02-29`, `2024-2-3`, `2024-02-03T10:00` no.)
pub fn is_valid_date(text: &str) -> bool {
    parse(text).is_some()
}

/// `(year, month, day)` of a valid `YYYY-MM-DD`, else `None`.
pub fn parse(text: &str) -> Option<(i32, u32, u32)> {
    let b = text.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = &b[range];
        if part.iter().all(u8::is_ascii_digit) {
            part.iter()
                .try_fold(0u32, |n, d| Some(n * 10 + u32::from(d - b'0')))
        } else {
            None
        }
    };
    let year = i32::try_from(digits(0..4)?).ok()?;
    let month = digits(5..7)?;
    let day = digits(8..10)?;
    if !(1000..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    (day >= 1 && day <= days_in_month(year, month)).then_some((year, month, day))
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in a month (`month` 1 to 12).
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The calendar day (UTC) of a unix timestamp, as `YYYY-MM-DD`. This is the server's "today"
/// when a client did not say which day it is.
pub fn date_of_unix(seconds: i64) -> String {
    let (y, m, d) = civil_from_days(seconds.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// The year (UTC) of a unix timestamp.
pub fn year_of_unix(seconds: i64) -> i32 {
    civil_from_days(seconds.div_euclid(86_400)).0
}

/// Days since 1970-01-01 to `(year, month, day)` (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    let y = i32::try_from(yoe + era * 400 + i64::from(m <= 2)).unwrap_or(1970);
    (y, m, d)
}

/// `[from, to)` as dates: the first day of `year` and of the next one. For comparing with
/// `finished_on` as text.
pub fn year_bounds(year: i32) -> (String, String) {
    (format!("{year:04}-01-01"), format!("{:04}-01-01", year + 1))
}
