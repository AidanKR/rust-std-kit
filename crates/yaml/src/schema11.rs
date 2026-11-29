//! YAML 1.1 resolution, following PyYAML 6.0.3's SafeLoader implicit resolvers,
//! plus `<<` merge keys.

use crate::error::{Error, Mark, Result};
use crate::value::Yaml;

/// Tag given to a resolved `<<` while its mapping is still being built.
pub(crate) const MERGE_TAG: &str = "tag:yaml.org,2002:merge";
/// Tag given to YAML 1.1 timestamps (this crate has no date type; the text is kept).
pub(crate) const TIMESTAMP_TAG: &str = "tag:yaml.org,2002:timestamp";

fn all(s: &str, f: impl Fn(char) -> bool) -> bool {
    s.chars().all(f)
}

fn strip_sign(s: &str) -> (bool, &str) {
    match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    }
}

/// `[0-9][0-9_]*`
fn digits_us(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit()) && all(s, |c| c.is_ascii_digit() || c == '_')
}

/// `(:[0-5]?[0-9])+` — the part after the first group of a sexagesimal number.
fn base60_tail(s: &str) -> bool {
    let Some(rest) = s.strip_prefix(':') else { return false };
    rest.split(':').all(|p| match p.as_bytes() {
        [d] => d.is_ascii_digit(),
        [a, b] => (b'0'..=b'5').contains(a) && b.is_ascii_digit(),
        _ => false,
    })
}

fn is_int(s: &str) -> bool {
    let (_, u) = strip_sign(s);
    if let Some(b) = u.strip_prefix("0b") {
        return !b.is_empty() && all(b, |c| matches!(c, '0' | '1' | '_'));
    }
    if let Some(h) = u.strip_prefix("0x") {
        return !h.is_empty() && all(h, |c| c.is_ascii_hexdigit() || c == '_');
    }
    if let Some(o) = u.strip_prefix('0') {
        return o.is_empty() || all(o, |c| matches!(c, '0'..='7' | '_'));
    }
    if !u.starts_with(|c: char| matches!(c, '1'..='9')) {
        return false;
    }
    match u.find(':') {
        Some(i) => digits_us(&u[..i]) && base60_tail(&u[i..]),
        None => digits_us(u),
    }
}

/// `[eE][-+][0-9]+` (optional)
fn exp_ok(e: Option<&str>) -> bool {
    e.is_none_or(|e| {
        let e = e.strip_prefix(['-', '+']);
        e.is_some_and(|d| !d.is_empty() && all(d, |c| c.is_ascii_digit()))
    })
}

fn is_float(s: &str) -> bool {
    if matches!(s, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let (_, u) = strip_sign(s);
    if matches!(u, ".inf" | ".Inf" | ".INF") {
        return true;
    }
    let signed = u.len() != s.len();
    let (mant, exp) = match u.find(['e', 'E']) {
        Some(i) => (&u[..i], Some(&u[i + 1..])),
        None => (u, None),
    };
    if let Some(frac) = mant.strip_prefix('.') {
        // `\.[0-9][0-9_]*` takes no sign in PyYAML's pattern
        return !signed && digits_us(frac) && exp_ok(exp);
    }
    let Some(dot) = mant.find('.') else { return false };
    let (int, frac) = (&mant[..dot], &mant[dot + 1..]);
    if !all(frac, |c| c.is_ascii_digit() || c == '_') {
        return false;
    }
    match int.find(':') {
        Some(i) => exp.is_none() && digits_us(&int[..i]) && base60_tail(&int[i..]),
        None => digits_us(int) && exp_ok(exp),
    }
}

fn is_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if b.len() == 10 && (0..4).all(d) && b[4] == b'-' && d(5) && d(6) && b[7] == b'-' && d(8) && d(9) {
        return true;
    }
    // YYYY-M?M-D?D (T|t|[ \t]+) H?H:MM:SS (.frac)? ([ \t]* (Z | [-+]H?H(:MM)?))?
    let mut i = 0;
    let take_digits = |i: &mut usize, min: usize, max: usize| {
        let start = *i;
        while *i < b.len() && *i - start < max && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start >= min
    };
    let lit = |i: &mut usize, c: u8| {
        let ok = b.get(*i) == Some(&c);
        if ok {
            *i += 1;
        }
        ok
    };
    if !(take_digits(&mut i, 4, 4) && lit(&mut i, b'-') && take_digits(&mut i, 1, 2) && lit(&mut i, b'-') && take_digits(&mut i, 1, 2)) {
        return false;
    }
    if !(lit(&mut i, b'T') || lit(&mut i, b't')) {
        let start = i;
        while matches!(b.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if !(take_digits(&mut i, 1, 2) && lit(&mut i, b':') && take_digits(&mut i, 2, 2) && lit(&mut i, b':') && take_digits(&mut i, 2, 2)) {
        return false;
    }
    if lit(&mut i, b'.') {
        take_digits(&mut i, 0, usize::MAX);
    }
    while matches!(b.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    if i == b.len() {
        return !matches!(b.last(), Some(b' ' | b'\t'));
    }
    if lit(&mut i, b'Z') {
        return i == b.len();
    }
    if !(lit(&mut i, b'-') || lit(&mut i, b'+')) || !take_digits(&mut i, 1, 2) {
        return false;
    }
    if lit(&mut i, b':') && !take_digits(&mut i, 2, 2) {
        return false;
    }
    i == b.len()
}

/// Value of a base-60 number like `190:20:30` (parts already validated).
fn base60(s: &str) -> f64 {
    s.split(':').fold(0.0, |acc, p| acc * 60.0 + p.parse::<f64>().unwrap_or(0.0))
}

/// YAML 1.1 resolution of an untagged plain scalar, as PyYAML's SafeLoader does it.
pub(crate) fn resolve_plain_11(s: String, merge: bool) -> Yaml {
    match s.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => return Yaml::Null,
        "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON" => return Yaml::Bool(true),
        "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => return Yaml::Bool(false),
        "<<" if merge => return Yaml::Tagged(MERGE_TAG.into(), Box::new(Yaml::String(s))),
        _ => {}
    }
    if is_float(&s) {
        let t = s.replace('_', "").to_ascii_lowercase();
        let (neg, u) = strip_sign(&t);
        let v = match u {
            ".inf" => f64::INFINITY,
            ".nan" => f64::NAN,
            _ if u.contains(':') => base60(u),
            _ => u.parse::<f64>().unwrap_or(f64::NAN),
        };
        return Yaml::Float(if neg { -v } else { v });
    }
    if is_int(&s) {
        let t = s.replace('_', "");
        let (neg, u) = strip_sign(&t);
        let (digits, radix) = if let Some(b) = u.strip_prefix("0b") {
            (b, 2)
        } else if let Some(h) = u.strip_prefix("0x") {
            (h, 16)
        } else if u.len() > 1 && u.starts_with('0') {
            (&u[1..], 8)
        } else {
            (u, 10)
        };
        if digits.is_empty() && u != "0" {
            return Yaml::String(s); // e.g. "0b_" — PyYAML itself fails on these
        }
        if u.contains(':') {
            let v = base60(u);
            return if v.abs() < 9e15 { Yaml::Int(if neg { -(v as i64) } else { v as i64 }) } else { Yaml::Float(if neg { -v } else { v }) };
        }
        return match i128::from_str_radix(if digits.is_empty() { "0" } else { digits }, radix) {
            Ok(v) => {
                let v = if neg { -v } else { v };
                i64::try_from(v).map_or(Yaml::Float(v as f64), Yaml::Int)
            }
            Err(_) => Yaml::Float(if neg { f64::NEG_INFINITY } else { f64::INFINITY }),
        };
    }
    if is_timestamp(&s) {
        return Yaml::Tagged(TIMESTAMP_TAG.into(), Box::new(Yaml::String(s)));
    }
    Yaml::String(s)
}

fn is_merge_key(k: &Yaml) -> bool {
    matches!(k, Yaml::Tagged(t, _) if t == MERGE_TAG)
}

/// Applies `<<` merge keys the way PyYAML's `flatten_mapping` does: merged
/// entries come first (later sources first), then the mapping's own entries;
/// a key keeps its first position and takes its last value.
pub(crate) fn apply_merges(entries: Vec<(Yaml, Yaml)>, mark: Mark) -> Result<Vec<(Yaml, Yaml)>> {
    if !entries.iter().any(|(k, _)| is_merge_key(k)) {
        return Ok(entries);
    }
    let mut merged: Vec<(Yaml, Yaml)> = Vec::new();
    let mut own: Vec<(Yaml, Yaml)> = Vec::new();
    let bad = || Error::new("expected a mapping or list of mappings for merging", mark);
    for (k, v) in entries {
        if !is_merge_key(&k) {
            own.push((k, v));
            continue;
        }
        match v {
            Yaml::Map(m) => merged.extend(m),
            Yaml::Seq(items) => {
                let mut maps = Vec::new();
                for item in items {
                    match item {
                        Yaml::Map(m) => maps.push(m),
                        _ => return Err(bad()),
                    }
                }
                for m in maps.into_iter().rev() {
                    merged.extend(m);
                }
            }
            _ => return Err(bad()),
        }
    }
    let mut out: Vec<(Yaml, Yaml)> = Vec::new();
    for (k, v) in merged.into_iter().chain(own) {
        match out.iter_mut().find(|(e, _)| *e == k) {
            Some(slot) => slot.1 = v,
            None => out.push((k, v)),
        }
    }
    Ok(out)
}
