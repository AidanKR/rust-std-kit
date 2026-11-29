//! Applying a parsed diff to a text: exact first, then whitespace-insensitive, then with
//! up to two outer context lines ignored, then by aligning the hunk with the text so that
//! missing or wrong context lines are tolerated. A hunk that matches in more than one place
//! equally well at the alignment step is rejected rather than guessed.

use std::borrow::Cow;
use std::fmt;

use crate::parse::{FilePatch, Hunk, LineKind};
use crate::split_lines;

/// How a hunk was located.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -1 +1 @@\n-a\n+b\n").unwrap()[0];
/// let r = stdkit_diff::apply_file("a\n", f, &Default::default()).unwrap();
/// assert_eq!(r.hunks[0].how, stdkit_diff::Match::Exact);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// Every old line equal, at the stated line or any offset.
    Exact,
    /// Equal after collapsing whitespace.
    Whitespace,
    /// Up to this many leading and trailing context lines ignored.
    Fuzz(usize),
    /// Aligned: all deleted lines found in order, some context lines missing or different.
    Aligned,
}

/// Where and how one hunk was applied.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -9 +9 @@\n-b\n+B\n").unwrap()[0];
/// let r = stdkit_diff::apply_file("a\nb\n", f, &Default::default()).unwrap();
/// assert_eq!((r.hunks[0].line, r.text.as_str()), (2, "a\nB\n"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkReport {
    /// 1-based line of the original where the hunk's first matched line is.
    pub line: usize,
    /// How it was located.
    pub how: Match,
}

/// The patched text and a report per hunk.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -1 +1 @@\n-a\n+b\n").unwrap()[0];
/// assert_eq!(stdkit_diff::apply_file("a\n", f, &Default::default()).unwrap().text, "b\n");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The patched text.
    pub text: String,
    /// One entry per hunk, in order.
    pub hunks: Vec<HunkReport>,
}

/// Apply settings.
///
/// ```
/// let strict = stdkit_diff::ApplyOptions { fuzzy: false };
/// assert!(stdkit_diff::ApplyOptions::default().fuzzy && !strict.fuzzy);
/// ```
#[derive(Debug, Clone)]
pub struct ApplyOptions {
    /// Allow whitespace differences, ignored outer context and alignment (default `true`).
    /// With `false` only exact matches are used, at any offset (like `git apply`).
    pub fuzzy: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        ApplyOptions { fuzzy: true }
    }
}

/// Why a hunk could not be applied.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -1 +1 @@\n-a\n+b\n").unwrap()[0];
/// let e = stdkit_diff::apply_file("b\n", f, &Default::default()).unwrap_err();
/// assert_eq!((e.hunk, e.reason), (1, stdkit_diff::Reject::AlreadyApplied));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// The old lines are not in the text.
    NotFound,
    /// The hunk fits more than one place equally well.
    Ambiguous,
    /// The old lines are missing but the new lines are there.
    AlreadyApplied,
    /// The hunk has neither old lines nor a line number to place it.
    NoPosition,
}

/// A hunk that could not be applied (1-based hunk number).
///
/// ```
/// let e = stdkit_diff::ApplyError { hunk: 2, reason: stdkit_diff::Reject::NotFound };
/// assert_eq!(e.to_string(), "hunk 2: old lines not found");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplyError {
    /// Which hunk, counting from 1.
    pub hunk: usize,
    /// Why.
    pub reason: Reject,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self.reason {
            Reject::NotFound => "old lines not found",
            Reject::Ambiguous => "fits more than one place",
            Reject::AlreadyApplied => "already applied",
            Reject::NoPosition => "no context and no line number",
        };
        write!(f, "hunk {}: {why}", self.hunk)
    }
}

impl std::error::Error for ApplyError {}

pub(crate) fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// A located hunk: for each old line, the original line it matched (if any).
struct Located {
    align: Vec<Option<usize>>,
    how: Match,
}

pub(crate) struct Lines<'a> {
    pub(crate) lines: Vec<&'a str>,
    normalized: std::cell::OnceCell<Vec<String>>,
}

impl Lines<'_> {
    /// The lines with whitespace collapsed, computed on first use.
    pub(crate) fn norm(&self) -> &[String] {
        self.normalized.get_or_init(|| self.lines.iter().map(|l| norm(l)).collect())
    }
}

/// Applies one file's hunks to `original`.
///
/// ```
/// let d = "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";
/// let f = &stdkit_diff::parse(d).unwrap()[0];
/// // context differs in whitespace, line number is wrong: still applies
/// let r = stdkit_diff::apply_file("x\na  \nb\nc\n", f, &Default::default()).unwrap();
/// assert_eq!(r.text, "x\na  \nB\nc\n");
/// ```
pub fn apply_file(original: &str, patch: &FilePatch, opts: &ApplyOptions) -> Result<Applied, ApplyError> {
    let (lines, orig_nl) = split_lines(original);
    let t = Lines { lines, normalized: std::cell::OnceCell::new() };
    let n = t.lines.len();
    let crlf = n > 0 && t.lines.iter().filter(|l| l.ends_with('\r')).count() * 2 > n;
    let mut out: Vec<Cow<str>> = Vec::with_capacity(n + 16);
    let mut reports = Vec::new();
    let (mut cursor, mut offset, mut final_nl) = (0usize, 0isize, orig_nl);
    for (hi, h) in patch.hunks.iter().enumerate() {
        let err = |reason| ApplyError { hunk: hi + 1, reason };
        let old: Vec<(LineKind, &str)> =
            h.lines.iter().filter(|l| l.kind != LineKind::Insert).map(|l| (l.kind, l.text.as_str())).collect();
        let stated = h.old_start.map(|s| if old.is_empty() { s } else { s.saturating_sub(1) });
        let expected = stated.map(|s| (s as isize + offset).clamp(cursor as isize, n as isize) as usize);
        let (start, end, located) = if old.is_empty() {
            let at = expected.ok_or(err(Reject::NoPosition))?;
            (at, at, Located { align: Vec::new(), how: Match::Exact })
        } else {
            let loc = locate(&t, cursor, expected, h, &old, opts).map_err(|r| {
                if r == Reject::NotFound && already_applied(&t, cursor, h, opts.fuzzy) { err(Reject::AlreadyApplied) } else { err(r) }
            })?;
            let first = loc.align.iter().flatten().next().copied().expect("at least one line matched");
            let last = loc.align.iter().flatten().last().copied().expect("at least one line matched");
            (first, last + 1, loc)
        };
        if let Some(s) = stated {
            offset = start as isize - s as isize;
        }
        out.extend(t.lines[cursor..start].iter().map(|l| Cow::Borrowed(*l)));
        emit(&t, h, &located.align, start, crlf, &mut out);
        if end == n && (h.old_missing_newline || h.new_missing_newline) {
            final_nl = !h.new_missing_newline;
        }
        reports.push(HunkReport { line: start + 1, how: located.how });
        cursor = end;
    }
    out.extend(t.lines[cursor..].iter().map(|l| Cow::Borrowed(*l)));
    let mut text = String::with_capacity(original.len() + 64);
    for (k, l) in out.iter().enumerate() {
        if k > 0 {
            text.push('\n');
        }
        text.push_str(l);
    }
    if final_nl && !out.is_empty() {
        text.push('\n');
    }
    Ok(Applied { text, hunks: reports })
}

/// Writes the hunk's result for the original span starting at `start`. Original lines inside
/// the span that the hunk does not mention are kept; context lines come from the original.
fn emit<'a>(t: &Lines<'a>, h: &'a Hunk, align: &[Option<usize>], start: usize, crlf: bool, out: &mut Vec<Cow<'a, str>>) {
    let mut fp = start;
    let mut oi = 0;
    for l in &h.lines {
        if l.kind == LineKind::Insert {
            out.push(if crlf && !l.text.ends_with('\r') { Cow::Owned(format!("{}\r", l.text)) } else { Cow::Borrowed(&l.text) });
            continue;
        }
        let a = align.get(oi).copied().flatten();
        oi += 1;
        let Some(fi) = a else { continue };
        out.extend(t.lines[fp..fi].iter().map(|l| Cow::Borrowed(*l)));
        if l.kind == LineKind::Context {
            out.push(Cow::Borrowed(t.lines[fi]));
        }
        fp = fi + 1;
    }
}

/// Start position in `cursor..` where `old` equals `file` line by line, nearest to `expected`.
/// When it matches more than once, the nearest is taken only if it is exactly at `expected`
/// or more than three times closer than the next (`Err(())` otherwise: the line numbers are
/// too far off to choose).
fn find_block<S: AsRef<str>>(file: &[S], cursor: usize, expected: Option<usize>, old: &[&str]) -> Result<Option<usize>, ()> {
    let n = file.len();
    if old.is_empty() || old.len() > n.saturating_sub(cursor) {
        return Ok(None);
    }
    let last = n - old.len();
    let fits = |s: usize| old.iter().enumerate().all(|(k, o)| file[s + k].as_ref() == *o);
    if let Some(e) = expected.filter(|e| (cursor..=last).contains(e) && fits(*e)) {
        return Ok(Some(e));
    }
    let all: Vec<usize> = (cursor..=last).filter(|&s| fits(s)).collect();
    match (all.as_slice(), expected) {
        ([], _) => Ok(None),
        ([one], _) => Ok(Some(*one)),
        (_, None) => Err(()),
        (_, Some(e)) => {
            let mut by_distance: Vec<(usize, usize)> = all.iter().map(|&s| (s.abs_diff(e), s)).collect();
            by_distance.sort();
            let (d1, d2) = (by_distance[0].0, by_distance[1].0);
            if d1 == 0 || d2 > 3 * (d1 + 1) { Ok(Some(by_distance[0].1)) } else { Err(()) }
        }
    }
}

fn locate(t: &Lines, cursor: usize, expected: Option<usize>, h: &Hunk, old: &[(LineKind, &str)], opts: &ApplyOptions) -> Result<Located, Reject> {
    let straight = |s: usize, skip_front: usize, len: usize, how| Located {
        align: (0..old.len()).map(|k| (k >= skip_front && k < skip_front + len).then(|| s + k - skip_front)).collect(),
        how,
    };
    let ambiguous = |_| Reject::Ambiguous;
    let exact: Vec<&str> = old.iter().map(|l| l.1).collect();
    if let Some(s) = find_block(&t.lines, cursor, expected, &exact).map_err(ambiguous)? {
        return Ok(straight(s, 0, old.len(), Match::Exact));
    }
    if !opts.fuzzy {
        return Err(Reject::NotFound);
    }
    let normed: Vec<String> = old.iter().map(|l| norm(l.1)).collect();
    let normed: Vec<&str> = normed.iter().map(String::as_str).collect();
    let mut ins_before = vec![0; old.len() + 1];
    let mut k = 0;
    for l in &h.lines {
        match l.kind {
            LineKind::Insert => ins_before[k] += 1,
            _ => k += 1,
        }
    }
    // Ignoring up to two outer context lines; not when inserted lines are next to them
    // (where those go relative to the original's lines is for the alignment to decide).
    let fuzz = |normalized: bool| -> Result<Option<Located>, Reject> {
        let lead = old.iter().take_while(|l| l.0 == LineKind::Context).count();
        let trail = old.iter().rev().take_while(|l| l.0 == LineKind::Context).count();
        for f in 1..=2 {
            let (a, b) = (f.min(lead), f.min(trail));
            if a + b >= old.len() || (f > lead && f > trail) {
                continue;
            }
            if ins_before[..=a].iter().chain(&ins_before[old.len() - b..]).any(|&n| n > 0) {
                break;
            }
            let exp = expected.map(|e| e + a);
            let r = a..old.len() - b;
            let found = if normalized { find_block(t.norm(), cursor, exp, &normed[r.clone()]) } else { find_block(&t.lines, cursor, exp, &exact[r.clone()]) };
            if let Some(s) = found.map_err(ambiguous)? {
                return Ok(Some(straight(s, a, r.len(), Match::Fuzz(f))));
            }
        }
        Ok(None)
    };
    if let Some(l) = fuzz(false)? {
        return Ok(l);
    }
    let aligned = |strict| crate::align::align(t, cursor, expected, old, &ins_before, strict).map(|align| Located { align, how: Match::Aligned });
    // Deleted lines exactly, context with whitespace collapsed: a whitespace-only match must
    // not pick a deleted line that differs from the hunk's in indentation.
    match aligned(true) {
        Err(Reject::NotFound) => {}
        r => return r.map(|mut l| {
            let contiguous = l.align.iter().all(Option::is_some) && l.align.windows(2).all(|w| w[1] == w[0].map(|x| x + 1));
            if contiguous {
                l.how = Match::Whitespace;
            }
            l
        }),
    }
    if let Some(s) = find_block(t.norm(), cursor, expected, &normed).map_err(ambiguous)? {
        return Ok(straight(s, 0, old.len(), Match::Whitespace));
    }
    if let Some(l) = fuzz(true)? {
        return Ok(l);
    }
    aligned(false)
}

fn already_applied(t: &Lines, cursor: usize, h: &Hunk, fuzzy: bool) -> bool {
    if !h.lines.iter().any(|l| l.kind == LineKind::Insert) {
        return false;
    }
    let new: Vec<&str> = h.lines.iter().filter(|l| l.kind != LineKind::Delete).map(|l| l.text.as_str()).collect();
    if find_block(&t.lines, cursor, None, &new) != Ok(None) {
        return true;
    }
    let normed: Vec<String> = new.iter().map(|l| norm(l)).collect();
    let normed: Vec<&str> = normed.iter().map(String::as_str).collect();
    fuzzy && find_block(t.norm(), cursor, None, &normed) != Ok(None)
}
