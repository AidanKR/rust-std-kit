//! Resolving parsed parts against the reference time (dateparser's rules, measured).

use crate::civil::{days_in_month, DateTime};
use crate::grammar::{tokenize, Comp, Tok, Unit, WdKind, P};

/// A resolved date and time.
///
/// ```
/// let now = stdkit_date::DateTime::new(2026, 11, 30, 9, 41, 0).unwrap();
/// let p = stdkit_date::parse("2026-01-05T10:30:00+09:00", now).unwrap();
/// assert_eq!((p.value.hour, p.offset_minutes, p.has_date, p.has_time), (10, Some(540), true, true));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parsed {
    /// The wall-clock date and time.
    pub value: DateTime,
    /// The text named a date (absolute, weekday or relative day).
    pub has_date: bool,
    /// The text named a time of day.
    pub has_time: bool,
    /// UTC offset written in the text (`Z`, `+09:00`), in minutes; the value is not converted.
    pub offset_minutes: Option<i32>,
}

fn shift(t: DateTime, n: i64, u: Unit) -> DateTime {
    match u {
        Unit::Second => t.add_seconds(n),
        Unit::Minute => t.add_seconds(n * 60),
        Unit::Hour => t.add_seconds(n * 3600),
        Unit::Day => t.add_days(n),
        Unit::Week => t.add_days(n * 7),
        Unit::Month => t.add_months(n),
        Unit::Year => t.add_months(n * 12),
    }
}

/// A date component's value: the day, and whether the reference's time is kept.
fn date_of(c: &Comp, r: DateTime) -> Option<(DateTime, bool)> {
    let midnight = |t: DateTime| t.with_time(0, 0, 0);
    Some(match *c {
        Comp::Now => (r, true),
        Comp::Days(n) => (r.add_days(n), true),
        Comp::Shift(n, u) => (shift(r, n, u), true),
        Comp::Weekday(kind, wd) => {
            let today = r.weekday() as i64;
            let back = (today - wd as i64).rem_euclid(7);
            let ahead = (wd as i64 - today).rem_euclid(7);
            let days = match kind {
                WdKind::Bare => -back,
                WdKind::Last => -(if back == 0 { 7 } else { back }),
                WdKind::Next => if ahead == 0 { 7 } else { ahead },
                WdKind::This => ahead,
            };
            (midnight(r.add_days(days)), false)
        }
        Comp::Abs { year, month, day } => {
            if !(1..=12).contains(&month) {
                return None;
            }
            let d = day.unwrap_or(1);
            let y = match year {
                Some(y) => y,
                // the reference year, or the latest earlier one where the day exists (Feb 29)
                None => (0..8).map(|k| r.year - k).find(|&y| d <= days_in_month(y, month))?,
            };
            (DateTime::new(y, month, d, 0, 0, 0)?, false)
        }
        Comp::Time { .. } => return None,
    })
}

/// Parts in tokens `t`, if they cover all of them (connectors allowed between parts).
pub(crate) fn parts(t: &[Tok]) -> Option<Vec<Comp>> {
    let p = P { t };
    let mut comps = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if p.connector(i) {
            i += 1;
            continue;
        }
        let (c, j) = p.part(i)?;
        comps.extend(c);
        i = j;
    }
    Some(comps)
}

pub(crate) fn resolve(comps: &[Comp], r: DateTime) -> Option<Parsed> {
    let times: Vec<&Comp> = comps.iter().filter(|c| matches!(c, Comp::Time { .. })).collect();
    let dates: Vec<&Comp> = comps.iter().filter(|c| !matches!(c, Comp::Time { .. })).collect();
    if times.len() > 1 || dates.is_empty() && times.is_empty() {
        return None;
    }
    // "Monday, Jan 5": an explicit date wins over the weekday name.
    let date = match dates.as_slice() {
        [] => None,
        [d] => Some(*d),
        [Comp::Weekday(WdKind::Bare, _), d @ Comp::Abs { .. }] | [d @ Comp::Abs { .. }, Comp::Weekday(WdKind::Bare, _)] => Some(*d),
        _ => return None,
    };
    let (mut value, keeps_time) = match date {
        Some(d) => date_of(d, r)?,
        None => (r, true),
    };
    let mut offset = None;
    if let Some(Comp::Time { hour, minute, second, offset: o }) = times.first() {
        value = value.with_time(*hour, *minute, *second);
        offset = *o;
    } else if !keeps_time {
        value = value.with_time(0, 0, 0);
    }
    Some(Parsed { value, has_date: date.is_some(), has_time: !times.is_empty(), offset_minutes: offset })
}

/// Parses `text` (all of it) as a date and/or time relative to `reference`.
///
/// A date alone is at 00:00; a relative day (`tomorrow`, `in 3 days`) keeps the reference's
/// time; a time alone is on the reference's day. Weekdays: `friday` is the latest Friday up to
/// today, `last friday` the one before today, `next friday` the first after today, `this
/// friday` today or the next one. A month and day without a year is in the reference's year.
///
/// ```
/// let now = stdkit_date::DateTime::new(2025, 1, 1, 9, 41, 17).unwrap(); // a Wednesday
/// let at = |s| stdkit_date::parse(s, now).unwrap().value.to_string();
/// assert_eq!(at("friday"), "2024-12-27 00:00:00");
/// assert_eq!(at("this friday"), "2025-01-03 00:00:00");
/// assert_eq!(at("noon"), "2025-01-01 12:00:00");
/// assert_eq!(at("in 1 month"), "2025-02-01 09:41:17");
/// assert!(stdkit_date::parse("someday", now).is_none());
/// ```
pub fn parse(text: &str, reference: DateTime) -> Option<Parsed> {
    let t = tokenize(text);
    if t.is_empty() {
        return None;
    }
    resolve(&parts(&t)?, reference)
}
