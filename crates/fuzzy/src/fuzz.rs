//! Scores in `0.0..=100.0`, ported from rapidfuzz's `fuzz` (same windows, same float order,
//! so the values are equal).

use crate::bits::{self, PatternBits};

/// The word separators of rapidfuzz's compiled module (measured): Python `str.isspace()`
/// without U+0085 and U+00A0.
pub(crate) fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | '\u{1c}'..='\u{1f}' | ' ' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

fn tokens(s: &[char]) -> Vec<Vec<char>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for &c in s {
        if is_space(c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn join<'a>(parts: impl IntoIterator<Item = &'a Vec<char>>) -> Vec<char> {
    let mut out = Vec::new();
    for (i, p) in parts.into_iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.extend_from_slice(p);
    }
    out
}

fn norm_sim(dist: usize, max: usize) -> f64 {
    let norm = if max == 0 { 0.0 } else { dist as f64 / max as f64 };
    1.0 - norm
}

fn indel_dist(a: &[char], b: &[char]) -> usize {
    a.len() + b.len() - 2 * bits::lcs(a, b)
}

fn ratio_c(a: &[char], b: &[char]) -> f64 {
    norm_sim(indel_dist(a, b), a.len() + b.len()) * 100.0
}

/// rapidfuzz `_norm_distance`: `100 - 100 * dist / lensum`.
fn norm_distance(dist: usize, lensum: usize) -> f64 {
    if lensum == 0 { 100.0 } else { 100.0 - (100 * dist) as f64 / lensum as f64 }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// Indel similarity: `100 * (1 - indel / (len(a) + len(b)))` (Python difflib `ratio` with LCS).
///
/// ```
/// assert_eq!(stdkit_fuzzy::ratio("this is a test", "this is a test!"), 96.55172413793103);
/// ```
pub fn ratio(a: &str, b: &str) -> f64 {
    ratio_c(&chars(a), &chars(b))
}

/// Best [`ratio`] of the shorter string against windows of the longer one: prefixes shorter
/// than it, every window of its length, and suffixes (rapidfuzz's window set, including which
/// windows it skips). Prefix and suffix LCS lengths come from one pass each.
fn partial_impl(s1: &[char], s2: &[char]) -> f64 {
    let (len1, len2) = (s1.len(), s2.len());
    if len1 == 0 {
        // every window is skipped: no char of s2 is in the empty s1
        return 0.0;
    }
    let pm = PatternBits::new(s1);
    let ratio_of = |lcs: usize, wlen: usize| norm_sim(len1 + wlen - 2 * lcs, len1 + wlen);
    let mut best = 0.0f64;
    let prefix = bits::lcs_prefixes(&pm, len1, &s2[..(len1 - 1).min(len2)]);
    for i in 1..len1.min(len2 + 1) {
        if pm.contains(s2[i - 1]) {
            best = best.max(ratio_of(prefix[i], i));
        }
    }
    for i in 0..len2.saturating_sub(len1) {
        if pm.contains(s2[i + len1 - 1]) {
            best = best.max(ratio_of(bits::lcs_with(&pm, len1, &s2[i..i + len1]), len1));
        }
    }
    let start = len2.saturating_sub(len1);
    if start < len2 {
        let r1: Vec<char> = s1.iter().rev().copied().collect();
        let r2: Vec<char> = s2[start..].iter().rev().copied().collect();
        let rpm = PatternBits::new(&r1);
        // suffix s2[i..] reversed is r2[..len2 - i]
        let suffix = bits::lcs_prefixes(&rpm, len1, &r2);
        for i in start..len2 {
            if pm.contains(s2[i]) {
                best = best.max(ratio_of(suffix[len2 - i], len2 - i));
            }
        }
    }
    if best == 1.0 { 100.0 } else { best * 100.0 }
}

fn partial_c(s1: &[char], s2: &[char]) -> f64 {
    if s1.is_empty() && s2.is_empty() {
        return 100.0;
    }
    let (short, long) = if s1.len() <= s2.len() { (s1, s2) } else { (s2, s1) };
    let mut score = partial_impl(short, long);
    if score != 100.0 && s1.len() == s2.len() {
        score = score.max(partial_impl(long, short));
    }
    score
}

/// Best [`ratio`] of the shorter string against any equally long part of the longer one.
///
/// ```
/// assert_eq!(stdkit_fuzzy::partial_ratio("this is a test", "this is a test!"), 100.0);
/// ```
pub fn partial_ratio(a: &str, b: &str) -> f64 {
    partial_c(&chars(a), &chars(b))
}

/// A string split once for the token scorers: chars, all words sorted, distinct words sorted.
pub(crate) struct Prepared {
    pub(crate) chars: Vec<char>,
    sorted: Vec<Vec<char>>,
    set: Vec<Vec<char>>,
    sorted_joined: Vec<char>,
}

impl Prepared {
    pub(crate) fn new(s: &str) -> Prepared {
        let chars: Vec<char> = s.chars().collect();
        let mut sorted = tokens(&chars);
        sorted.sort();
        let mut set = sorted.clone();
        set.dedup();
        let sorted_joined = join(&sorted);
        Prepared { chars, sorted, set, sorted_joined }
    }
}

/// Sorted, distinct `a ∩ b`, `a − b`, `b − a`.
type Words<'a> = Vec<&'a Vec<char>>;

fn split_sets<'a>(a: &'a [Vec<char>], b: &'a [Vec<char>]) -> (Words<'a>, Words<'a>, Words<'a>) {
    let (mut i, mut j) = (0, 0);
    let (mut both, mut only_a, mut only_b) = (Vec::new(), Vec::new(), Vec::new());
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x == y => {
                both.push(x);
                i += 1;
                j += 1;
            }
            (Some(x), Some(y)) if x < y => {
                only_a.push(x);
                i += 1;
            }
            (Some(_), Some(y)) => {
                only_b.push(y);
                j += 1;
            }
            (Some(x), None) => {
                only_a.push(x);
                i += 1;
            }
            (None, Some(y)) => {
                only_b.push(y);
                j += 1;
            }
            (None, None) => unreachable!(),
        }
    }
    (both, only_a, only_b)
}

fn token_sort_p(a: &Prepared, b: &Prepared) -> f64 {
    ratio_c(&a.sorted_joined, &b.sorted_joined)
}

fn token_set_p(a: &Prepared, b: &Prepared) -> f64 {
    if a.set.is_empty() || b.set.is_empty() {
        return 0.0;
    }
    let (inter, ab, ba) = split_sets(&a.set, &b.set);
    if !inter.is_empty() && (ab.is_empty() || ba.is_empty()) {
        return 100.0;
    }
    let (ab_j, ba_j) = (join(ab), join(ba));
    let sect_len = join(inter).len();
    let sep = (sect_len != 0) as usize;
    let sect_ab_len = sect_len + sep + ab_j.len();
    let sect_ba_len = sect_len + sep + ba_j.len();
    let result = norm_distance(indel_dist(&ab_j, &ba_j), sect_ab_len + sect_ba_len);
    if sect_len == 0 {
        return result;
    }
    let ab_ratio = norm_distance(sep + ab_j.len(), sect_len + sect_ab_len);
    let ba_ratio = norm_distance(sep + ba_j.len(), sect_len + sect_ba_len);
    result.max(ab_ratio).max(ba_ratio)
}

fn partial_token_p(a: &Prepared, b: &Prepared) -> f64 {
    let (inter, ab, ba) = split_sets(&a.set, &b.set);
    if !inter.is_empty() {
        return 100.0;
    }
    let result = partial_c(&a.sorted_joined, &b.sorted_joined);
    if a.sorted.len() == ab.len() && b.sorted.len() == ba.len() {
        return result;
    }
    result.max(partial_c(&join(ab), &join(ba)))
}

/// rapidfuzz `WRatio` on prepared strings.
pub(crate) fn wratio_p(a: &Prepared, b: &Prepared) -> f64 {
    let (ac, bc) = (&a.chars, &b.chars);
    if ac.is_empty() || bc.is_empty() {
        return 0.0;
    }
    const UNBASE: f64 = 0.95;
    let (l1, l2) = (ac.len() as f64, bc.len() as f64);
    let len_ratio = if l1 > l2 { l1 / l2 } else { l2 / l1 };
    let mut end = ratio_c(ac, bc);
    if len_ratio < 1.5 {
        return end.max(token_set_p(a, b).max(token_sort_p(a, b)) * UNBASE);
    }
    let partial_scale = if len_ratio <= 8.0 { 0.9 } else { 0.6 };
    end = end.max(partial_c(ac, bc) * partial_scale);
    end.max(partial_token_p(a, b) * UNBASE * partial_scale)
}

/// [`ratio`] after sorting the whitespace-separated words.
///
/// ```
/// assert_eq!(stdkit_fuzzy::token_sort_ratio("fuzzy wuzzy was a bear", "wuzzy fuzzy was a bear"), 100.0);
/// ```
pub fn token_sort_ratio(a: &str, b: &str) -> f64 {
    token_sort_p(&Prepared::new(a), &Prepared::new(b))
}

/// Compares the common words plus each side's remaining words (sorted).
///
/// ```
/// assert_eq!(stdkit_fuzzy::token_set_ratio("fuzzy was a bear", "fuzzy fuzzy was a bear"), 100.0);
/// ```
pub fn token_set_ratio(a: &str, b: &str) -> f64 {
    token_set_p(&Prepared::new(a), &Prepared::new(b))
}

/// The larger of [`token_set_ratio`] and [`token_sort_ratio`].
///
/// ```
/// assert_eq!(stdkit_fuzzy::token_ratio("fuzzy was a bear", "wuzzy fuzzy was a bear"), 100.0);
/// ```
pub fn token_ratio(a: &str, b: &str) -> f64 {
    let (a, b) = (Prepared::new(a), Prepared::new(b));
    token_set_p(&a, &b).max(token_sort_p(&a, &b))
}

/// [`partial_ratio`] after sorting the words.
///
/// ```
/// assert_eq!(stdkit_fuzzy::partial_token_sort_ratio("bear fuzzy", "fuzzy was a bear"), 100.0);
/// ```
pub fn partial_token_sort_ratio(a: &str, b: &str) -> f64 {
    partial_c(&Prepared::new(a).sorted_joined, &Prepared::new(b).sorted_joined)
}

/// 100 if any word is shared, else [`partial_ratio`] of the sorted remaining words.
///
/// ```
/// assert_eq!(stdkit_fuzzy::partial_token_set_ratio("fuzzy was a bear", "a"), 100.0);
/// ```
pub fn partial_token_set_ratio(a: &str, b: &str) -> f64 {
    let (a, b) = (Prepared::new(a), Prepared::new(b));
    if a.set.is_empty() || b.set.is_empty() {
        return 0.0;
    }
    let (inter, ab, ba) = split_sets(&a.set, &b.set);
    if !inter.is_empty() {
        return 100.0;
    }
    partial_c(&join(ab), &join(ba))
}

/// The larger of the partial token set and partial token sort ratios.
///
/// ```
/// assert_eq!(stdkit_fuzzy::partial_token_ratio("fuzzy was a bear", "a"), 100.0);
/// ```
pub fn partial_token_ratio(a: &str, b: &str) -> f64 {
    partial_token_p(&Prepared::new(a), &Prepared::new(b))
}

/// rapidfuzz `WRatio`: ratio, then token and partial variants weighted by the length ratio.
///
/// ```
/// assert_eq!(stdkit_fuzzy::wratio("this is a test", "this is a new test!!!"), 85.5);
/// ```
pub fn wratio(a: &str, b: &str) -> f64 {
    wratio_p(&Prepared::new(a), &Prepared::new(b))
}

/// [`ratio`], but 0 when either string is empty.
///
/// ```
/// assert_eq!(stdkit_fuzzy::qratio("", ""), 0.0);
/// ```
pub fn qratio(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() { 0.0 } else { ratio(a, b) }
}
