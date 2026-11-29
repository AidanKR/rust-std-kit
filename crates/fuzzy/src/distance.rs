//! Edit distances and similarities on Unicode chars (rapidfuzz `distance`).

use std::collections::HashMap;

use crate::bits::{self, PatternBits};

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// Insertions, deletions and substitutions to turn `a` into `b`.
///
/// ```
/// assert_eq!(stdkit_fuzzy::levenshtein("kitten", "sitting"), 3);
/// ```
pub fn levenshtein(a: &str, b: &str) -> usize {
    bits::levenshtein(&chars(a), &chars(b))
}

/// Levenshtein distance with costs `(insert, delete, replace)`.
///
/// ```
/// // a substitution costs as much as a delete plus an insert
/// assert_eq!(stdkit_fuzzy::levenshtein_weighted("kitten", "sitting", (1, 1, 2)), 5);
/// ```
pub fn levenshtein_weighted(a: &str, b: &str, weights: (usize, usize, usize)) -> usize {
    bits::levenshtein_weighted(&chars(a), &chars(b), weights)
}

/// Insertions and deletions only: `len(a) + len(b) - 2 * lcs`.
///
/// ```
/// assert_eq!(stdkit_fuzzy::indel("kitten", "sitting"), 5);
/// ```
pub fn indel(a: &str, b: &str) -> usize {
    let (a, b) = (chars(a), chars(b));
    a.len() + b.len() - 2 * bits::lcs(&a, &b)
}

/// Length of the longest common subsequence.
///
/// ```
/// assert_eq!(stdkit_fuzzy::lcs_seq("kitten", "sitting"), 4);
/// ```
pub fn lcs_seq(a: &str, b: &str) -> usize {
    bits::lcs(&chars(a), &chars(b))
}

/// Positions that differ, plus the length difference.
///
/// ```
/// assert_eq!(stdkit_fuzzy::hamming("karolin", "kathrin"), 3);
/// assert_eq!(stdkit_fuzzy::hamming("abc", "abcde"), 2);
/// ```
pub fn hamming(a: &str, b: &str) -> usize {
    let (a, b) = (chars(a), chars(b));
    a.iter().zip(&b).filter(|(x, y)| x != y).count() + a.len().abs_diff(b.len())
}

/// Optimal string alignment: Levenshtein plus adjacent transpositions, no substring edited twice.
///
/// ```
/// assert_eq!(stdkit_fuzzy::osa("ca", "abc"), 3);
/// ```
pub fn osa(a: &str, b: &str) -> usize {
    let (a, b) = (chars(a), chars(b));
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = (a[i - 1] != b[j - 1]) as usize;
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[n][m]
}

/// Damerau-Levenshtein distance (unrestricted transpositions).
///
/// ```
/// assert_eq!(stdkit_fuzzy::damerau_levenshtein("ca", "abc"), 2);
/// ```
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let (a, b) = (chars(a), chars(b));
    let (n, m) = (a.len(), b.len());
    let max = n + m;
    let mut d = vec![vec![0usize; m + 2]; n + 2];
    d[0][0] = max;
    for i in 0..=n {
        d[i + 1][0] = max;
        d[i + 1][1] = i;
    }
    for j in 0..=m {
        d[0][j + 1] = max;
        d[1][j + 1] = j;
    }
    let mut last_row: HashMap<char, usize> = HashMap::new();
    for i in 1..=n {
        let mut last_col = 0;
        for j in 1..=m {
            let k = *last_row.get(&b[j - 1]).unwrap_or(&0);
            let l = last_col;
            let cost = if a[i - 1] == b[j - 1] {
                last_col = j;
                0
            } else {
                1
            };
            d[i + 1][j + 1] = (d[i][j] + cost)
                .min(d[i + 1][j] + 1)
                .min(d[i][j + 1] + 1)
                .min(d[k][l] + (i - k - 1) + 1 + (j - l - 1));
        }
        last_row.insert(a[i - 1], i);
    }
    d[n + 1][m + 1]
}

/// Jaro similarity in `0.0..=1.0` (rapidfuzz's bounds and float order).
///
/// ```
/// assert!((stdkit_fuzzy::jaro("MARTHA", "MARHTA") - 0.9444444444444445).abs() < 1e-15);
/// ```
pub fn jaro(a: &str, b: &str) -> f64 {
    jaro_chars(&chars(a), &chars(b))
}

fn jaro_sim(p: usize, t: usize, common: usize, trans: usize) -> f64 {
    let trans = trans / 2;
    let mut sim = 0.0;
    sim += common as f64 / p as f64;
    sim += common as f64 / t as f64;
    sim += (common - trans) as f64 / common as f64;
    sim / 3.0
}

fn jaro_chars(s1: &[char], s2: &[char]) -> f64 {
    let (p, t) = (s1.len(), s2.len());
    if p == 0 && t == 0 {
        return 1.0;
    }
    if p == 0 || t == 0 {
        return 0.0;
    }
    if p == 1 && t == 1 {
        return (s1[0] == s2[0]) as u8 as f64;
    }
    let (mut s1, mut s2) = (s1, s2);
    let bound = if t > p {
        let b = t / 2 - 1;
        if t > p + b {
            s2 = &s2[..p + b];
        }
        b
    } else {
        let b = p / 2 - 1;
        if p > t + b {
            s1 = &s1[..t + b];
        }
        b
    };
    // Flag the first unflagged equal char of s2 inside the window of each s1 char, with s2's
    // positions as bit sets (the same choice as the char-by-char scan).
    let pm2 = PatternBits::new(s2);
    let mut taken = vec![0u64; s2.len().div_ceil(64).max(1)];
    let mut f1 = vec![false; p];
    let mut common = 0;
    for (i, &c) in s1.iter().enumerate() {
        let lo = i.saturating_sub(bound);
        let hi = (i + bound).min(t - 1).min(s2.len().saturating_sub(1));
        if lo > hi || s2.is_empty() {
            continue;
        }
        let m = pm2.positions(c);
        for w in lo / 64..=hi / 64 {
            let mut bits = m[w] & !taken[w];
            if w == lo / 64 {
                bits &= !0u64 << (lo % 64);
            }
            if w == hi / 64 && hi % 64 != 63 {
                bits &= (1u64 << (hi % 64 + 1)) - 1;
            }
            if bits != 0 {
                taken[w] |= bits.isolate_lowest_one();
                f1[i] = true;
                common += 1;
                break;
            }
        }
    }
    let f2: Vec<bool> = (0..t).map(|j| j < s2.len() && taken[j / 64] >> (j % 64) & 1 == 1).collect();
    if common == 0 {
        return 0.0;
    }
    let (mut k, mut trans) = (0, 0);
    for (i, &f) in f1.iter().enumerate() {
        if f {
            let mut j = k;
            while j < t {
                if f2[j] {
                    k = j + 1;
                    break;
                }
                j += 1;
            }
            if s1[i] != s2[j] {
                trans += 1;
            }
        }
    }
    jaro_sim(p, t, common, trans)
}

/// Jaro-Winkler similarity with prefix weight 0.1 (up to 4 prefix chars, only above 0.7).
///
/// ```
/// assert!((stdkit_fuzzy::jaro_winkler("MARTHA", "MARHTA") - 0.9611111111111111).abs() < 1e-15);
/// ```
pub fn jaro_winkler(a: &str, b: &str) -> f64 {
    let (a, b) = (chars(a), chars(b));
    let prefix = a.iter().zip(&b).take(4).take_while(|(x, y)| x == y).count();
    let mut sim = jaro_chars(&a, &b);
    if sim > 0.7 {
        // fused multiply-add, as the compiled rapidfuzz computes it (measured: 8405/8405 equal)
        sim = (prefix as f64 * 0.1).mul_add(1.0 - sim, sim);
        sim = sim.min(1.0);
    }
    sim
}

/// A distance for [`normalized_similarity`].
///
/// ```
/// assert_eq!(stdkit_fuzzy::normalized_similarity(stdkit_fuzzy::Metric::Hamming, "abcd", "abce"), 0.75);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    /// [`levenshtein`]
    Levenshtein,
    /// [`indel`]
    Indel,
    /// [`lcs_seq`]
    LcsSeq,
    /// [`hamming`]
    Hamming,
    /// [`osa`]
    Osa,
    /// [`damerau_levenshtein`]
    DamerauLevenshtein,
    /// [`jaro`]
    Jaro,
    /// [`jaro_winkler`]
    JaroWinkler,
}

/// `1 - distance / maximum` in `0.0..=1.0` (rapidfuzz `normalized_similarity`); 1.0 for two empty strings.
///
/// ```
/// use stdkit_fuzzy::{normalized_similarity, Metric};
/// assert_eq!(normalized_similarity(Metric::Indel, "kitten", "sitting"), 1.0 - 5.0 / 13.0);
/// ```
pub fn normalized_similarity(metric: Metric, a: &str, b: &str) -> f64 {
    let (la, lb) = (a.chars().count(), b.chars().count());
    let (dist, max) = match metric {
        // rapidfuzz: 1 - normalized_distance, where the distance is 1 - similarity
        Metric::Jaro => return 1.0 - (1.0 - jaro(a, b)),
        Metric::JaroWinkler => return 1.0 - (1.0 - jaro_winkler(a, b)),
        Metric::Levenshtein => (levenshtein(a, b), la.max(lb)),
        Metric::Indel => (indel(a, b), la + lb),
        Metric::LcsSeq => (la.max(lb) - lcs_seq(a, b), la.max(lb)),
        Metric::Hamming => (hamming(a, b), la.max(lb)),
        Metric::Osa => (osa(a, b), la.max(lb)),
        Metric::DamerauLevenshtein => (damerau_levenshtein(a, b), la.max(lb)),
    };
    let norm = if max == 0 { 0.0 } else { dist as f64 / max as f64 };
    1.0 - norm
}
