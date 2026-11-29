//! Approximate search over a list of strings, ported from fuse.js 7.5.0 (Bitap with its
//! location / distance / threshold scoring, field-length norm, and sort). Like JavaScript,
//! positions are UTF-16 code units and bit masks are 32-bit.

/// Settings, with fuse.js's defaults.
///
/// ```
/// let o = stdkit_fuzzy::FuseOptions::default();
/// assert_eq!((o.threshold, o.location, o.distance), (0.6, 0, 100));
/// ```
#[derive(Debug, Clone)]
pub struct FuseOptions {
    /// Match when the score is at most this (0 exact … 1 anything). Default 0.6.
    pub threshold: f64,
    /// Where in the text the match is expected (UTF-16 units). Default 0.
    pub location: i64,
    /// How far from `location` a match may be before it costs a full error. Default 100.
    pub distance: i64,
    /// Score errors only, not the distance from `location`. Default false.
    pub ignore_location: bool,
    /// Keep scanning after a good match. Default false.
    pub find_all_matches: bool,
    /// Compare case-sensitively. Default false.
    pub case_sensitive: bool,
    /// Skip the per-item `1/sqrt(words)` exponent. Default false.
    pub ignore_field_norm: bool,
}

impl Default for FuseOptions {
    fn default() -> Self {
        FuseOptions {
            threshold: 0.6,
            location: 0,
            distance: 100,
            ignore_location: false,
            find_all_matches: false,
            case_sensitive: false,
            ignore_field_norm: false,
        }
    }
}

/// A search hit: the item's index and score (0 best, 1 worst).
///
/// ```
/// let hits = stdkit_fuzzy::fuse_search(&["apple", "banana"], "appel", &Default::default());
/// assert_eq!(hits[0].index, 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuseHit {
    /// Index into the list.
    pub index: usize,
    /// fuse.js score (lower is better).
    pub score: f64,
}

/// JavaScript `Math.round`.
fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// fuse.js field-length norm: `round(1000 / sqrt(words)) / 1000`.
fn field_norm(text: &str) -> f64 {
    let mut n = 0;
    let mut in_word = false;
    for u in text.encode_utf16() {
        let sep = (9..=13).contains(&u) || u == 32 || u == 160;
        if !sep && !in_word {
            n += 1;
        }
        in_word = !sep;
    }
    let n = n.max(1) as f64;
    js_round(1000.0 / n.powf(0.5)) / 1000.0
}

/// Only JavaScript `String.prototype.trim` whitespace (WhiteSpace and LineTerminator).
fn js_blank(s: &str) -> bool {
    s.chars().all(|c| {
        matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
    })
}

struct Chunk {
    pattern: Vec<u16>,
    alphabet: Vec<(u16, i32)>,
    start: i64,
}

impl Chunk {
    fn new(pattern: &[u16], start: i64) -> Chunk {
        let len = pattern.len();
        let mut alphabet: Vec<(u16, i32)> = Vec::new();
        for (i, &c) in pattern.iter().enumerate() {
            let bit = 1i32.wrapping_shl((len - i - 1) as u32);
            match alphabet.iter_mut().find(|e| e.0 == c) {
                Some(e) => e.1 |= bit,
                None => alphabet.push((c, bit)),
            }
        }
        Chunk { pattern: pattern.to_vec(), alphabet, start }
    }

    fn mask(&self, text: &[u16], at: i64) -> i32 {
        if at < 0 || at as usize >= text.len() {
            return 0;
        }
        let c = text[at as usize];
        self.alphabet.iter().find(|e| e.0 == c).map_or(0, |e| e.1)
    }
}

fn index_of(text: &[u16], pat: &[u16], from: i64) -> i64 {
    let from = from.max(0) as usize;
    if pat.len() > text.len() || from > text.len() - pat.len() {
        return -1;
    }
    (from..=text.len() - pat.len()).find(|&i| &text[i..i + pat.len()] == pat).map_or(-1, |i| i as i64)
}

/// fuse.js `search` (bitap): (is match, score).
fn bitap(text: &[u16], ch: &Chunk, o: &FuseOptions) -> (bool, f64) {
    let plen = ch.pattern.len() as i64;
    let tlen = text.len() as i64;
    let location = o.location + ch.start;
    let expected = location.min(tlen).max(0);
    let mut threshold = o.threshold;
    let mut best_loc = expected;
    let calc = |errors: i64, cur: i64| -> f64 {
        let accuracy = errors as f64 / plen as f64;
        if o.ignore_location {
            return accuracy;
        }
        let proximity = (expected - cur).abs();
        if o.distance == 0 {
            return if proximity != 0 { 1.0 } else { accuracy };
        }
        accuracy + proximity as f64 / o.distance as f64
    };
    loop {
        let index = index_of(text, &ch.pattern, best_loc);
        if index < 0 {
            break;
        }
        threshold = threshold.min(calc(0, index));
        best_loc = index + plen;
    }
    best_loc = -1;
    let mut last: Vec<i32> = Vec::new();
    let mut final_score = 1.0;
    let mut bin_max = plen + tlen;
    let top = 1i32.wrapping_shl((plen - 1) as u32);
    let at = |v: &Vec<i32>, k: i64| if k >= 0 && (k as usize) < v.len() { v[k as usize] } else { 0 };
    for i in 0..plen {
        let (mut bin_min, mut bin_mid) = (0i64, bin_max);
        while bin_min < bin_mid {
            if calc(i, expected + bin_mid) <= threshold {
                bin_min = bin_mid;
            } else {
                bin_max = bin_mid;
            }
            bin_mid = ((bin_max - bin_min) as f64 / 2.0 + bin_min as f64).floor() as i64;
        }
        bin_max = bin_mid;
        let mut start = (expected - bin_mid + 1).max(1);
        let finish = if o.find_all_matches { tlen } else { (expected + bin_mid).min(tlen) + plen };
        let mut bits = vec![0i32; (finish + 2) as usize];
        bits[(finish + 1) as usize] = 1i32.wrapping_shl(i as u32).wrapping_sub(1);
        let mut j = finish;
        while j >= start {
            let cur = j - 1;
            let m = ch.mask(text, cur);
            let ju = j as usize;
            bits[ju] = ((bits[ju + 1].wrapping_shl(1)) | 1) & m;
            if i > 0 {
                let (l1, l0) = (at(&last, j + 1), at(&last, j));
                bits[ju] |= ((l1 | l0).wrapping_shl(1)) | 1 | l1;
            }
            if bits[ju] & top != 0 {
                final_score = calc(i, cur);
                if final_score <= threshold {
                    threshold = final_score;
                    best_loc = cur;
                    if best_loc <= expected {
                        break;
                    }
                    start = (2 * expected - best_loc).max(1);
                }
            }
            j -= 1;
        }
        if calc(i + 1, expected) > threshold {
            break;
        }
        last = bits;
    }
    (best_loc >= 0, final_score.max(0.001))
}

fn prepare(s: &str, case_sensitive: bool) -> Vec<u16> {
    if case_sensitive { s.encode_utf16().collect() } else { s.to_lowercase().encode_utf16().collect() }
}

/// fuse.js `BitapSearch.searchIn`: (is match, score) for one text.
fn search_in(pattern: &[u16], chunks: &[Chunk], text: &str, o: &FuseOptions) -> (bool, f64) {
    let text = prepare(text, o.case_sensitive);
    if pattern == text.as_slice() {
        return (true, 0.0);
    }
    let (mut any, mut total) = (false, 0.0);
    for c in chunks {
        let (m, s) = bitap(&text, c, o);
        any |= m;
        total += s;
    }
    (any, if any { total / chunks.len() as f64 } else { 1.0 })
}

/// Searches `items` for `pattern` like `new Fuse(items, options).search(pattern)` with
/// `includeScore`: matches sorted by score, then index. A blank pattern matches nothing here
/// (fuse.js returns every item, unscored).
///
/// ```
/// let books = ["Old Man's War", "The Lock Artist", "HTML5", "Right Ho Jeeves"];
/// let hits = stdkit_fuzzy::fuse_search(&books, "lock", &Default::default());
/// assert_eq!(hits.iter().map(|h| h.index).collect::<Vec<_>>(), [1]);
/// ```
pub fn fuse_search<S: AsRef<str>>(items: &[S], pattern: &str, o: &FuseOptions) -> Vec<FuseHit> {
    if js_blank(pattern) {
        return Vec::new();
    }
    let p = prepare(pattern, o.case_sensitive);
    let chunks: Vec<Chunk> = if p.len() > 32 {
        let mut v: Vec<Chunk> = (0..p.len() / 32).map(|k| Chunk::new(&p[k * 32..k * 32 + 32], (k * 32) as i64)).collect();
        if !p.len().is_multiple_of(32) {
            v.push(Chunk::new(&p[p.len() - 32..], (p.len() - 32) as i64));
        }
        v
    } else {
        vec![Chunk::new(&p, 0)]
    };
    let mut hits: Vec<FuseHit> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let item = item.as_ref();
        if js_blank(item) {
            continue;
        }
        let (m, score) = search_in(&p, &chunks, item, o);
        if m {
            let exp = if o.ignore_field_norm { 1.0 } else { field_norm(item) };
            hits.push(FuseHit { index, score: score.powf(exp) });
        }
    }
    hits.sort_by(|a, b| a.score.total_cmp(&b.score).then(a.index.cmp(&b.index)));
    hits
}
