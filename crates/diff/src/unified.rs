//! Unified diff output (`diff -u` / `git diff` format).

use crate::myers::changes;
use crate::split_lines;

/// Options for [`unified_diff`].
///
/// ```
/// let o = stdkit_diff::DiffOptions { context: 1, ..Default::default() };
/// assert_eq!((o.context, o.old_name, o.new_name), (1, "a", "b"));
/// ```
#[derive(Debug, Clone)]
pub struct DiffOptions<'a> {
    /// Unchanged lines shown around each change (default 3).
    pub context: usize,
    /// Name on the `---` line (default `a`).
    pub old_name: &'a str,
    /// Name on the `+++` line (default `b`).
    pub new_name: &'a str,
}

impl Default for DiffOptions<'_> {
    fn default() -> Self {
        DiffOptions { context: 3, old_name: "a", new_name: "b" }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Eq(usize, usize),
    Del(usize),
    Ins(usize),
}

/// Unified diff from `old` to `new` with 3 lines of context and names `a` / `b`;
/// empty when the texts are equal.
///
/// ```
/// let d = stdkit_diff::diff("a\nb\nc\n", "a\nB\nc\n");
/// assert_eq!(d, "--- a\n+++ b\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n");
/// ```
pub fn diff(old: &str, new: &str) -> String {
    unified_diff(old, new, &DiffOptions::default())
}

/// Unified diff from `old` to `new`; empty when the texts are equal. A last line without a
/// line break is followed by `\ No newline at end of file`.
///
/// ```
/// use stdkit_diff::{unified_diff, DiffOptions};
/// let o = DiffOptions { context: 0, old_name: "x.txt", new_name: "x.txt" };
/// assert_eq!(unified_diff("a\nb", "a\nb\n", &o), "--- x.txt\n+++ x.txt\n@@ -2 +2 @@\n-b\n\\ No newline at end of file\n+b\n");
/// ```
pub fn unified_diff(old: &str, new: &str, opts: &DiffOptions) -> String {
    let (a, a_nl) = split_lines(old);
    let (b, b_nl) = split_lines(new);
    let ka: Vec<(&str, bool)> = a.iter().enumerate().map(|(i, l)| (*l, i + 1 < a.len() || a_nl)).collect();
    let kb: Vec<(&str, bool)> = b.iter().enumerate().map(|(i, l)| (*l, i + 1 < b.len() || b_nl)).collect();
    let (ra, rb) = changes(&ka, &kb);
    let mut ops = Vec::with_capacity(a.len().max(b.len()));
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && ra[i] {
            ops.push(Op::Del(i));
            i += 1;
        } else if j < b.len() && rb[j] {
            ops.push(Op::Ins(j));
            j += 1;
        } else {
            ops.push(Op::Eq(i, j));
            i += 1;
            j += 1;
        }
    }
    let changed: Vec<usize> = (0..ops.len()).filter(|&k| !matches!(ops[k], Op::Eq(..))).collect();
    if changed.is_empty() {
        return String::new();
    }
    let ctx = opts.context;
    let mut out = format!("--- {}\n+++ {}\n", opts.old_name, opts.new_name);
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(ctx);
        let mut last = changed[k];
        while k + 1 < changed.len() && changed[k + 1] - last <= 2 * ctx + 1 {
            k += 1;
            last = changed[k];
        }
        k += 1;
        let end = (last + 1 + ctx).min(ops.len());
        let (ai, bj) = before(&ops[..start]);
        hunk(&mut out, &ops[start..end], (ai, bj), (&a, a_nl), (&b, b_nl));
    }
    out
}

fn range(start: usize, count: usize) -> String {
    match count {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{count}", start + 1),
    }
}

/// Old and new lines consumed by `ops`.
fn before(ops: &[Op]) -> (usize, usize) {
    (i_after(ops), j_after(ops))
}

fn i_after(ops: &[Op]) -> usize {
    ops.iter().rev().find_map(|o| match *o {
        Op::Eq(i, _) | Op::Del(i) => Some(i + 1),
        Op::Ins(_) => None,
    }).unwrap_or(0)
}

fn j_after(ops: &[Op]) -> usize {
    ops.iter().rev().find_map(|o| match *o {
        Op::Eq(_, j) | Op::Ins(j) => Some(j + 1),
        Op::Del(_) => None,
    }).unwrap_or(0)
}

fn hunk(out: &mut String, ops: &[Op], (ai, bj): (usize, usize), (a, a_nl): (&[&str], bool), (b, b_nl): (&[&str], bool)) {
    let old_count = ops.iter().filter(|o| !matches!(o, Op::Ins(_))).count();
    let new_count = ops.iter().filter(|o| !matches!(o, Op::Del(_))).count();
    out.push_str(&format!("@@ -{} +{} @@\n", range(ai, old_count), range(bj, new_count)));
    const NO_NL: &str = "\\ No newline at end of file\n";
    for op in ops {
        let (c, text, marker) = match *op {
            Op::Eq(i, j) => (' ', a[i], (i + 1 == a.len() && !a_nl) || (j + 1 == b.len() && !b_nl)),
            Op::Del(i) => ('-', a[i], i + 1 == a.len() && !a_nl),
            Op::Ins(j) => ('+', b[j], j + 1 == b.len() && !b_nl),
        };
        out.push(c);
        out.push_str(text);
        out.push('\n');
        if marker {
            out.push_str(NO_NL);
        }
    }
}
