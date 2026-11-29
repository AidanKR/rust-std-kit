//! Best matches of a query among choices (rapidfuzz `process.extract` / `extractOne`) and
//! rapidfuzz's `utils.default_process`.

use crate::alnum::is_alnum;
use crate::fuzz::{is_space, wratio_p, Prepared};

/// Lower-cases, turns every non-alphanumeric char into a space and trims (as rapidfuzz's
/// compiled `default_process`, where `_` is not alphanumeric).
///
/// ```
/// assert_eq!(stdkit_fuzzy::default_process("  Hello_World! "), "hello world");
/// ```
pub fn default_process(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| if is_alnum(c) { c.to_lowercase().next().unwrap_or(c) } else { ' ' })
        .collect();
    mapped.trim_matches(is_space).to_string()
}

/// One match: the choice's index and its score.
///
/// ```
/// let m = stdkit_fuzzy::extract_one("apple", &["banana", "appel"]).unwrap();
/// assert_eq!((m.index, m.score), (1, 80.0));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scored {
    /// Index into the choices.
    pub index: usize,
    /// Score from the scorer (higher is better).
    pub score: f64,
}

/// Which score [`extract_with`] ranks by.
///
/// ```
/// assert_eq!((stdkit_fuzzy::Scorer::RATIO.score)("a", "a"), 100.0);
/// ```
#[derive(Clone, Copy)]
pub struct Scorer {
    /// The scoring function, `0..=100`.
    pub score: fn(&str, &str) -> f64,
    is_wratio: bool,
}

impl Scorer {
    /// [`crate::wratio`] (the query is split into words once for all choices).
    pub const WRATIO: Scorer = Scorer { score: crate::wratio, is_wratio: true };
    /// [`crate::ratio`].
    pub const RATIO: Scorer = Scorer::custom(crate::ratio);
    /// [`crate::partial_ratio`].
    pub const PARTIAL_RATIO: Scorer = Scorer::custom(crate::partial_ratio);
    /// [`crate::token_sort_ratio`].
    pub const TOKEN_SORT_RATIO: Scorer = Scorer::custom(crate::token_sort_ratio);
    /// [`crate::token_set_ratio`].
    pub const TOKEN_SET_RATIO: Scorer = Scorer::custom(crate::token_set_ratio);

    /// Any function scoring `0..=100`, higher better.
    ///
    /// ```
    /// let s = stdkit_fuzzy::Scorer::custom(stdkit_fuzzy::qratio);
    /// assert_eq!((s.score)("", "x"), 0.0);
    /// ```
    pub const fn custom(score: fn(&str, &str) -> f64) -> Scorer {
        Scorer { score, is_wratio: false }
    }
}

/// Settings for [`extract_with`].
///
/// ```
/// let o = stdkit_fuzzy::ExtractOptions { limit: Some(2), ..Default::default() };
/// assert_eq!(o.score_cutoff, 0.0);
/// ```
#[derive(Clone)]
pub struct ExtractOptions {
    /// Score to rank by (default [`Scorer::WRATIO`]).
    pub scorer: Scorer,
    /// Applied to the query and every choice before scoring (default none).
    pub processor: Option<fn(&str) -> String>,
    /// At most this many results (default 5; `None` for all).
    pub limit: Option<usize>,
    /// Drop results scoring below this (default 0).
    pub score_cutoff: f64,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        ExtractOptions { scorer: Scorer::WRATIO, processor: None, limit: Some(5), score_cutoff: 0.0 }
    }
}

/// The best five choices by [`crate::wratio`], best first (ties: earlier choice first).
///
/// ```
/// let r = stdkit_fuzzy::extract("new york", &["New York Jets", "Dallas Cowboys", "new york giants"]);
/// assert_eq!(r[0].index, 2);
/// ```
pub fn extract<S: AsRef<str>>(query: &str, choices: &[S]) -> Vec<Scored> {
    extract_with(query, choices, &ExtractOptions::default())
}

/// [`extract`] with a chosen scorer, processor, limit and cutoff.
///
/// ```
/// use stdkit_fuzzy::{extract_with, default_process, ExtractOptions, Scorer};
/// let o = ExtractOptions { scorer: Scorer::RATIO, processor: Some(default_process), limit: None, score_cutoff: 50.0 };
/// let r = extract_with("NEW YORK", &["new york", "boston"], &o);
/// assert_eq!(r.len(), 1);
/// assert_eq!(r[0].score, 100.0);
/// ```
pub fn extract_with<S: AsRef<str>>(query: &str, choices: &[S], opts: &ExtractOptions) -> Vec<Scored> {
    let q = opts.processor.map(|p| p(query));
    let q = q.as_deref().unwrap_or(query);
    // WRatio without a processor: split the query once.
    let fast = opts.processor.is_none() && opts.scorer.is_wratio;
    let prepared = fast.then(|| Prepared::new(q));
    let mut out: Vec<Scored> = choices
        .iter()
        .enumerate()
        .filter_map(|(index, c)| {
            let c = c.as_ref();
            let score = match (&prepared, opts.processor) {
                (Some(pq), _) => wratio_p(pq, &Prepared::new(c)),
                (None, Some(p)) => (opts.scorer.score)(q, &p(c)),
                (None, None) => (opts.scorer.score)(q, c),
            };
            (score >= opts.score_cutoff).then_some(Scored { index, score })
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.index.cmp(&b.index)));
    if let Some(n) = opts.limit {
        out.truncate(n);
    }
    out
}

/// The single best choice by [`crate::wratio`] (first one on ties), if any choice is given.
///
/// ```
/// assert_eq!(stdkit_fuzzy::extract_one("x", &[] as &[&str]), None);
/// ```
pub fn extract_one<S: AsRef<str>>(query: &str, choices: &[S]) -> Option<Scored> {
    extract_with(query, choices, &ExtractOptions { limit: Some(1), ..Default::default() }).pop()
}
