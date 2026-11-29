//! Proleptic Gregorian calendar arithmetic on a naive (wall-clock) date and time.

use std::fmt;

/// A date and time without a time zone.
///
/// ```
/// let t = stdkit_date::DateTime::new(2026, 11, 30, 12, 0, 0).unwrap();
/// assert_eq!(t.to_string(), "2026-11-30 12:00:00");
/// assert_eq!(t.weekday(), 0); // Monday
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    /// Year (proleptic Gregorian, astronomical numbering).
    pub year: i32,
    /// Month, 1–12.
    pub month: u8,
    /// Day of the month, 1–31.
    pub day: u8,
    /// Hour, 0–23.
    pub hour: u8,
    /// Minute, 0–59.
    pub minute: u8,
    /// Second, 0–59.
    pub second: u8,
}

/// Whether `y` is a leap year.
pub(crate) fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// Days in month `m` of year `y`.
pub(crate) fn days_in_month(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => 28 + is_leap(y) as u8,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = y as i64 - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m, d)
}

impl DateTime {
    /// A checked date and time.
    ///
    /// ```
    /// assert!(stdkit_date::DateTime::new(2025, 2, 29, 0, 0, 0).is_none());
    /// ```
    pub fn new(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<DateTime> {
        let ok = (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month) && hour < 24 && minute < 60 && second < 60;
        ok.then_some(DateTime { year, month, day, hour, minute, second })
    }

    /// Day of the week, 0 = Monday … 6 = Sunday.
    ///
    /// ```
    /// assert_eq!(stdkit_date::DateTime::new(2024, 2, 29, 0, 0, 0).unwrap().weekday(), 3);
    /// ```
    pub fn weekday(&self) -> u8 {
        (days_from_civil(self.year, self.month, self.day) + 3).rem_euclid(7) as u8
    }

    /// Seconds since 1970-01-01 00:00:00 (as if UTC).
    ///
    /// ```
    /// assert_eq!(stdkit_date::DateTime::new(1970, 1, 2, 0, 0, 1).unwrap().timestamp(), 86401);
    /// ```
    pub fn timestamp(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day) * 86400 + self.hour as i64 * 3600 + self.minute as i64 * 60 + self.second as i64
    }

    /// The date and time `secs` seconds since 1970-01-01 00:00:00.
    ///
    /// ```
    /// let t = stdkit_date::DateTime::from_timestamp(86401);
    /// assert_eq!(t.to_string(), "1970-01-02 00:00:01");
    /// ```
    pub fn from_timestamp(secs: i64) -> DateTime {
        let (y, m, d) = civil_from_days(secs.div_euclid(86400));
        let s = secs.rem_euclid(86400);
        DateTime { year: y, month: m, day: d, hour: (s / 3600) as u8, minute: (s / 60 % 60) as u8, second: (s % 60) as u8 }
    }

    pub(crate) fn add_seconds(&self, n: i64) -> DateTime {
        DateTime::from_timestamp(self.timestamp() + n)
    }

    pub(crate) fn add_days(&self, n: i64) -> DateTime {
        self.add_seconds(n * 86400)
    }

    /// Adds calendar months, clamping the day to the month's length.
    pub(crate) fn add_months(&self, n: i64) -> DateTime {
        let total = self.year as i64 * 12 + (self.month as i64 - 1) + n;
        let year = total.div_euclid(12) as i32;
        let month = (total.rem_euclid(12) + 1) as u8;
        DateTime { year, month, day: self.day.min(days_in_month(year, month)), ..*self }
    }

    pub(crate) fn with_time(&self, hour: u8, minute: u8, second: u8) -> DateTime {
        DateTime { hour, minute, second, ..*self }
    }
}

impl fmt::Display for DateTime {
    /// `YYYY-MM-DD HH:MM:SS`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_days() {
        for z in -800_000..800_000i64 {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(DateTime::new(2024, 1, 31, 0, 0, 0).unwrap().add_months(1).to_string(), "2024-02-29 00:00:00");
    }
}
