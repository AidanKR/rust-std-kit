//! The phrase grammar: date parts (absolute, weekday, relative) and time parts, with
//! connectors (`at`, `on`, `,`, `of`) between them.

pub(crate) use crate::tokens::{tokenize, Tok, K};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WdKind {
    Bare,
    Last,
    Next,
    This,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Comp {
    /// Month and day (and maybe year); `day: None` for "July 2020".
    Abs { year: Option<i32>, month: u8, day: Option<u8> },
    Weekday(WdKind, u8),
    /// Days from the reference, keeping its time (today, tomorrow, ...).
    Days(i64),
    /// Units from the reference, keeping its time.
    Shift(i64, Unit),
    /// The reference itself (now, this week).
    Now,
    Time { hour: u8, minute: u8, second: u8, offset: Option<i32> },
}

pub(crate) const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

pub(crate) fn month(w: &str) -> Option<u8> {
    let abbrev = |m: &str| w.len() >= 3 && m.starts_with(w) && (w.len() == 3 || w == m || (m == "september" && w == "sept"));
    MONTHS.iter().position(|m| *m == w || abbrev(m)).map(|i| i as u8 + 1)
}

pub(crate) fn weekday(w: &str) -> Option<u8> {
    let short = matches!(w, "tues" | "thur" | "thurs") || w.len() == 3;
    WEEKDAYS.iter().position(|d| *d == w || (short && d.starts_with(w))).map(|i| i as u8)
}

fn unit(w: &str) -> Option<Unit> {
    Some(match w {
        "second" | "seconds" | "sec" | "secs" => Unit::Second,
        "minute" | "minutes" | "min" | "mins" => Unit::Minute,
        "hour" | "hours" | "hr" | "hrs" => Unit::Hour,
        "day" | "days" => Unit::Day,
        "week" | "weeks" => Unit::Week,
        "month" | "months" => Unit::Month,
        "year" | "years" => Unit::Year,
        _ => return None,
    })
}

fn count_word(w: &str) -> Option<i64> {
    let words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen",
        "sixteen", "seventeen", "eighteen", "nineteen", "twenty",
    ];
    match w {
        "a" | "an" => Some(1),
        _ => words.iter().position(|x| *x == w).map(|i| i as i64 + 1),
    }
}

/// Hour dateparser gives a part of the day.
fn period(w: &str) -> Option<u8> {
    match w {
        "morning" => Some(9),
        "afternoon" => Some(15),
        "evening" => Some(18),
        _ => None,
    }
}

/// Fixed UTC offsets (minutes) dateparser 1.5.1 gives these abbreviations, in any season.
fn zone(w: &str) -> Option<i32> {
    Some(match w {
        "utc" | "gmt" | "z" => 0,
        "et" | "est" | "cdt" => -300,
        "edt" => -240,
        "cst" | "mdt" => -360,
        "mst" | "pdt" => -420,
        "pt" | "pst" => -480,
        "akst" => -540,
        "hst" => -600,
        "cet" | "bst" => 60,
        "cest" | "ist" => 120,
        "kst" | "jst" => 540,
        "aest" => 600,
        _ => return None,
    })
}

pub(crate) struct P<'a> {
    pub(crate) t: &'a [Tok],
}

impl P<'_> {
    fn word(&self, i: usize) -> Option<&str> {
        match self.t.get(i).map(|t| &t.k) {
            Some(K::Word(w)) => Some(w),
            _ => None,
        }
    }

    fn num(&self, i: usize) -> Option<&str> {
        match self.t.get(i).map(|t| &t.k) {
            Some(K::Num(n)) => Some(n),
            _ => None,
        }
    }

    fn sym(&self, i: usize, c: char) -> bool {
        matches!(self.t.get(i).map(|t| &t.k), Some(K::Sym(x)) if *x == c)
    }

    fn adjacent(&self, i: usize) -> bool {
        self.t.get(i).is_some_and(|t| !t.gap)
    }

    /// A `.` right after an abbreviated month name (`Jan.`, `Sept.`), not a sentence end.
    fn abbrev_dot(&self, i: usize) -> bool {
        self.word(i).is_some_and(|w| w.len() <= 4 && !matches!(w, "may" | "june" | "july")) && self.sym(i + 1, '.') && self.adjacent(i + 1)
    }

    fn is_word(&self, i: usize, w: &str) -> bool {
        self.word(i) == Some(w)
    }

    /// A day-of-month number with an optional ordinal suffix.
    fn day_at(&self, i: usize) -> Option<(u8, usize)> {
        let n = self.num(i).filter(|n| n.len() <= 2)?.parse::<u8>().ok().filter(|d| (1..=31).contains(d))?;
        if self.adjacent(i + 1) && matches!(self.word(i + 1), Some("st" | "nd" | "rd" | "th")) {
            return Some((n, i + 2));
        }
        Some((n, i + 1))
    }

    fn year_at(&self, i: usize) -> Option<(i32, usize)> {
        let n = self.num(i).filter(|n| n.len() == 4)?;
        Some((n.parse().ok()?, i + 1))
    }

    /// `[, ] YYYY`
    fn opt_year(&self, i: usize) -> (Option<i32>, usize) {
        let j = if self.sym(i, ',') { i + 1 } else { i };
        match self.year_at(j) {
            Some((y, k)) => (Some(y), k),
            None => (None, i),
        }
    }

    fn time_of(&self, i: usize) -> Option<(Comp, usize)> {
        let t = |h, m, s| Comp::Time { hour: h, minute: m, second: s, offset: None };
        match self.word(i) {
            Some("noon") => return Some((t(12, 0, 0), i + 1)),
            Some("midnight") => return Some((t(0, 0, 0), i + 1)),
            Some(w) if period(w).is_some() => return Some((t(period(w)?, 0, 0), i + 1)),
            Some("this") if self.word(i + 1).and_then(period).is_some() => return Some((t(period(self.word(i + 1)?)?, 0, 0), i + 2)),
            _ => {}
        }
        let h: u8 = self.num(i).filter(|n| n.len() <= 2)?.parse().ok()?;
        let (mut m, mut s, mut j) = (0u8, 0u8, i + 1);
        let mut colon = false;
        if self.sym(j, ':') && self.adjacent(j) && self.num(j + 1).is_some_and(|n| n.len() == 2) && self.adjacent(j + 1) {
            m = self.num(j + 1)?.parse().ok()?;
            j += 2;
            colon = true;
            if self.sym(j, ':') && self.adjacent(j) && self.num(j + 1).is_some_and(|n| n.len() == 2) {
                s = self.num(j + 1)?.parse().ok()?;
                j += 2;
            }
        }
        let meridiem = match self.word(j) {
            Some("am") => Some((false, j + 1)),
            Some("pm") => Some((true, j + 1)),
            Some("a" | "p") if self.sym(j + 1, '.') && self.is_word(j + 2, "m") => {
                let end = if self.sym(j + 3, '.') { j + 4 } else { j + 3 };
                Some((self.is_word(j, "p"), end))
            }
            _ => None,
        };
        if m > 59 || s > 59 {
            return None;
        }
        let with_zone = |c: Comp, end: usize| match (c, self.word(end).and_then(zone)) {
            (Comp::Time { hour, minute, second, .. }, Some(z)) => (Comp::Time { hour, minute, second, offset: Some(z) }, end + 1),
            (c, _) => (c, end),
        };
        let r = match meridiem {
            Some((pm, end)) => {
                if !(1..=12).contains(&h) {
                    return None;
                }
                let h24 = match (h, pm) {
                    (12, false) => 0,
                    (12, true) => 12,
                    (h, true) => h + 12,
                    (h, false) => h,
                };
                Some((t(h24, m, s), end))
            }
            None if colon && h < 24 => Some((t(h, m, s), j)),
            None => None,
        };
        r.map(|(c, end)| with_zone(c, end))
    }

    fn iso(&self, i: usize) -> Option<(Vec<Comp>, usize)> {
        let y: i32 = self.num(i).filter(|n| n.len() == 4)?.parse().ok()?;
        if !(self.sym(i + 1, '-') && self.adjacent(i + 1) && self.adjacent(i + 2) && self.sym(i + 3, '-') && self.adjacent(i + 3) && self.adjacent(i + 4)) {
            return None;
        }
        let mo: u8 = self.num(i + 2).filter(|n| n.len() <= 2)?.parse().ok()?;
        let d: u8 = self.num(i + 4).filter(|n| n.len() <= 2)?.parse().ok()?;
        let mut comps = vec![Comp::Abs { year: Some(y), month: mo, day: Some(d) }];
        let mut j = i + 5;
        // `T12:30:00`, the T glued to the hour
        let t_glued = self.is_word(j, "t") && self.adjacent(j) && self.adjacent(j + 1);
        if t_glued && let Some((Comp::Time { hour, minute, second, .. }, k)) = self.time_of(j + 1) {
            j = k;
            // fraction of a second
            if self.sym(j, '.') && self.adjacent(j) && self.num(j + 1).is_some() {
                j += 2;
            }
            let mut offset = None;
            if self.is_word(j, "z") && self.adjacent(j) {
                offset = Some(0);
                j += 1;
            } else if (self.sym(j, '+') || self.sym(j, '-')) && self.adjacent(j) {
                let sign = if self.sym(j, '-') { -1 } else { 1 };
                let hh: i32 = self.num(j + 1).filter(|n| n.len() == 2)?.parse().ok()?;
                let (mm, k) = if self.sym(j + 2, ':') { (self.num(j + 3)?.parse::<i32>().ok()?, j + 4) } else { (0, j + 2) };
                offset = Some(sign * (hh * 60 + mm));
                j = k;
            }
            comps.push(Comp::Time { hour, minute, second, offset });
        }
        Some((comps, j))
    }

    fn slash(&self, i: usize) -> Option<(Comp, usize)> {
        let a = self.num(i)?;
        if !(self.sym(i + 1, '/') && self.adjacent(i + 1) && self.adjacent(i + 2) && self.sym(i + 3, '/') && self.adjacent(i + 3) && self.adjacent(i + 4)) {
            return None;
        }
        let (b, c) = (self.num(i + 2)?, self.num(i + 4)?);
        let (y, m, d) = if a.len() == 4 { (a, b, c) } else if c.len() == 4 { (c, a, b) } else { return None };
        Some((Comp::Abs { year: Some(y.parse().ok()?), month: m.parse().ok()?, day: Some(d.parse().ok()?) }, i + 5))
    }

    fn count(&self, i: usize) -> Option<(i64, usize)> {
        if let Some(n) = self.num(i).filter(|n| n.len() <= 6) {
            return Some((n.parse().ok()?, i + 1));
        }
        Some((count_word(self.word(i)?)?, i + 1))
    }

    fn relative(&self, i: usize) -> Option<(Comp, usize)> {
        let shift = |n: i64, u: Unit| match u {
            Unit::Day => Comp::Days(n),
            u => Comp::Shift(n, u),
        };
        if self.is_word(i, "in") {
            let (n, j) = self.count(i + 1)?;
            let u = unit(self.word(j)?)?;
            return Some((shift(n, u), j + 1));
        }
        if let Some((n, j)) = self.count(i) {
            let u = unit(self.word(j)?)?;
            return match self.word(j + 1) {
                Some("ago" | "before") => Some((shift(-n, u), j + 2)),
                Some("later" | "hence" | "after") => Some((shift(n, u), j + 2)),
                Some("from") if self.is_word(j + 2, "now") => Some((shift(n, u), j + 3)),
                _ => None,
            };
        }
        let kind = match self.word(i)? {
            "next" => 1,
            "last" | "past" | "previous" => -1,
            "this" => 0,
            _ => return None,
        };
        let w = self.word(i + 1)?;
        if let Some(d) = weekday(w) {
            let k = [WdKind::Last, WdKind::This, WdKind::Next][(kind + 1) as usize];
            return Some((Comp::Weekday(k, d), i + 2));
        }
        let u = unit(w)?;
        Some((if kind == 0 { Comp::Now } else { shift(kind, u) }, i + 2))
    }

    fn day_word(&self, i: usize) -> Option<(Comp, usize)> {
        let start = if self.is_word(i, "the") { i + 1 } else { i };
        if self.is_word(start, "day") && self.word(start + 2).is_some() {
            match (self.word(start + 1), self.word(start + 2)) {
                (Some("after"), Some("tomorrow")) => return Some((Comp::Days(2), start + 3)),
                (Some("before"), Some("yesterday")) => return Some((Comp::Days(-2), start + 3)),
                _ => {}
            }
        }
        Some(match self.word(i)? {
            "today" => (Comp::Days(0), i + 1),
            "tomorrow" => (Comp::Days(1), i + 1),
            "yesterday" => (Comp::Days(-1), i + 1),
            "now" => (Comp::Now, i + 1),
            _ => return None,
        })
    }

    /// `tonight`: today at 20:00 (dateparser).
    fn tonight(&self, i: usize) -> Option<(Vec<Comp>, usize)> {
        self.is_word(i, "tonight").then(|| (vec![Comp::Days(0), Comp::Time { hour: 20, minute: 0, second: 0, offset: None }], i + 1))
    }

    fn named_date(&self, i: usize) -> Option<(Comp, usize)> {
        if let Some(m) = self.word(i).and_then(month) {
            let j = if self.abbrev_dot(i) { i + 2 } else { i + 1 };
            if let Some((d, k)) = self.day_at(j).filter(|(_, k)| !self.sym(*k, ':')) {
                let (year, k) = self.opt_year(k);
                return Some((Comp::Abs { year, month: m, day: Some(d) }, k));
            }
            if let Some((y, k)) = self.year_at(j) {
                return Some((Comp::Abs { year: Some(y), month: m, day: None }, k));
            }
            return Some((Comp::Abs { year: None, month: m, day: None }, i + 1));
        }
        let (d, j) = self.day_at(i)?;
        let j = if self.is_word(j, "of") { j + 1 } else { j };
        let m = self.word(j).and_then(month)?;
        let k = if self.abbrev_dot(j) { j + 2 } else { j + 1 };
        let (year, k) = self.opt_year(k);
        Some((Comp::Abs { year, month: m, day: Some(d) }, k))
    }

    /// The date or time parts starting at token `i`, and where they end.
    pub(crate) fn part(&self, i: usize) -> Option<(Vec<Comp>, usize)> {
        if let Some(r) = self.iso(i).or_else(|| self.tonight(i)) {
            return Some(r);
        }
        let single = self
            .slash(i)
            .or_else(|| self.day_word(i))
            .or_else(|| self.relative(i))
            .or_else(|| self.word(i).and_then(weekday).map(|d| (Comp::Weekday(WdKind::Bare, d), i + 1)))
            .or_else(|| self.named_date(i))
            .or_else(|| self.time_of(i));
        single.map(|(c, j)| (vec![c], j))
    }

    /// `at` or `on` (a phrase in running text may start with one).
    pub(crate) fn lead(&self, i: usize) -> bool {
        matches!(self.word(i), Some("at" | "on"))
    }

    /// Connector words and punctuation allowed between parts.
    pub(crate) fn connector(&self, i: usize) -> bool {
        matches!(self.word(i), Some("at" | "on" | "of")) || self.sym(i, ',')
    }
}
