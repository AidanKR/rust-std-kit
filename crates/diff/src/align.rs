//! Last-resort hunk placement: align the hunk's old lines with the text (whitespace
//! collapsed) so that context lines may be missing, extra or different, while every deleted
//! line must be found in order. Rejects a hunk that fits two places equally well.

use crate::apply::{norm, Lines};
use crate::parse::LineKind;
use crate::Reject;

const NEG: i32 = i32::MIN / 4;

#[derive(Clone, Copy)]
enum Step {
    Start,
    Match,
    SkipOld,
    SkipFile,
}

struct Candidate {
    score: i32,
    /// Original lines the hunk leaves out sit next to inserted lines: their order is unknown.
    unclear: bool,
    align: Vec<Option<usize>>,
    /// First and last matched line and the deleted lines' positions: what "the same place" means.
    place: (usize, usize, Vec<usize>),
}

/// For each old line, the original line it is aligned with. `ins_before[k]`: inserted lines
/// right before old line `k`. With `strict_deletes`, deleted lines must equal the original
/// line up to trailing whitespace; context lines (and otherwise all lines) are compared with
/// whitespace collapsed.
///
/// Equally good fits are told apart by `expected` (where the hunk's first old line should be)
/// as for exact matches: the nearest must be at it or more than three times closer than the next.
pub(crate) fn align(t: &Lines, cursor: usize, expected: Option<usize>, old: &[(LineKind, &str)], ins_before: &[usize], strict_deletes: bool) -> Result<Vec<Option<usize>>, Reject> {
    let on: Vec<String> = old.iter().map(|l| norm(l.1)).collect();
    let same = |k: usize, f: usize| {
        if strict_deletes && old[k].0 == LineKind::Delete {
            t.lines[f].trim_end() == old[k].1.trim_end()
        } else {
            t.norm()[f] == on[k]
        }
    };
    let n = t.lines.len();
    let len = old.len();
    let dels = old.iter().filter(|l| l.0 == LineKind::Delete).count();
    let ctx = len - dels;
    let need_ctx = if dels == 0 { ctx.div_ceil(2).max(1) } else { ctx.div_ceil(2) };
    // Anchor: the rarest non-blank line, among deleted lines when there are any.
    let occurrences = |k: usize| (cursor..n).filter(|&f| same(k, f)).count();
    let anchor = (0..len)
        .filter(|&k| !on[k].is_empty() && (dels == 0 || old[k].0 == LineKind::Delete))
        .map(|k| (occurrences(k), k))
        .min();
    let Some((count, h0)) = anchor else { return Err(Reject::NotFound) };
    if count == 0 {
        return Err(Reject::NotFound);
    }
    let slack = len / 2 + 2;
    let mut cands: Vec<Candidate> = Vec::new();
    for f in (cursor..n).filter(|&f| same(h0, f)) {
        let lo = f.saturating_sub(h0 + slack).max(cursor);
        let hi = (f + (len - h0) + slack).min(n);
        let Some(c) = best_in(&on, old, lo, hi, &same) else { continue };
        let matched_ctx = (0..len).filter(|&k| old[k].0 == LineKind::Context && c.align[k].is_some()).count();
        let (first, last) = (c.place.0, c.place.1);
        let inside_unmatched = (last + 1 - first) - c.align.iter().flatten().count();
        if matched_ctx < need_ctx || inside_unmatched > slack {
            continue;
        }
        let mut c = c;
        c.unclear = !settle(t, old, ins_before, &mut c.align);
        if !cands.iter().any(|o| o.place == c.place) {
            cands.push(c);
        }
    }
    let best = cands.iter().map(|c| c.score).max().ok_or(Reject::NotFound)?;
    let mut top: Vec<Candidate> = cands.into_iter().filter(|c| c.score == best).collect();
    if top.len() > 1 {
        let Some(e) = expected else { return Err(Reject::Ambiguous) };
        // Distance from where each fit puts the hunk's first old line to the stated line.
        let dist = |c: &Candidate| {
            let k = c.align.iter().position(Option::is_some).expect("matched");
            (c.place.0 as isize - k as isize).abs_diff(e as isize)
        };
        top.sort_by_key(dist);
        let (d1, d2) = (dist(&top[0]), dist(&top[1]));
        if !(d1 == 0 || d2 > 3 * (d1 + 1)) {
            return Err(Reject::Ambiguous);
        }
    }
    let first = top.swap_remove(0);
    if first.unclear {
        return Err(Reject::Ambiguous);
    }
    Ok(first.align)
}

/// Semi-global alignment of all of `old` against original lines `lo..hi`.
fn best_in(on: &[String], old: &[(LineKind, &str)], lo: usize, hi: usize, same: &dyn Fn(usize, usize) -> bool) -> Option<Candidate> {
    let (l, w) = (on.len(), hi - lo);
    let mut dp = vec![NEG; (l + 1) * (w + 1)];
    let mut step = vec![Step::Start; (l + 1) * (w + 1)];
    let at = |i: usize, j: usize| i * (w + 1) + j;
    for j in 0..=w {
        dp[at(0, j)] = 0;
    }
    for i in 1..=l {
        let is_ctx = old[i - 1].0 == LineKind::Context;
        if is_ctx && dp[at(i - 1, 0)] > NEG {
            dp[at(i, 0)] = dp[at(i - 1, 0)] - 1;
            step[at(i, 0)] = Step::SkipOld;
        }
        for j in 1..=w {
            let mut best = NEG;
            let mut s = Step::Start;
            if same(i - 1, lo + j - 1) && dp[at(i - 1, j - 1)] > NEG {
                best = dp[at(i - 1, j - 1)] + if on[i - 1].is_empty() { 1 } else { 2 };
                s = Step::Match;
            }
            if is_ctx && dp[at(i - 1, j)] > NEG && dp[at(i - 1, j)] - 1 > best {
                best = dp[at(i - 1, j)] - 1;
                s = Step::SkipOld;
            }
            if dp[at(i, j - 1)] > NEG && dp[at(i, j - 1)] - 1 > best {
                best = dp[at(i, j - 1)] - 1;
                s = Step::SkipFile;
            }
            dp[at(i, j)] = best;
            step[at(i, j)] = s;
        }
    }
    let (mut j, score) = (0..=w).map(|j| (j, dp[at(l, j)])).fold((0, NEG), |b, c| if c.1 > b.1 { c } else { b });
    if score <= NEG / 2 {
        return None;
    }
    let mut align = vec![None; l];
    let mut i = l;
    while i > 0 {
        match step[at(i, j)] {
            Step::Match => {
                align[i - 1] = Some(lo + j - 1);
                i -= 1;
                j -= 1;
            }
            Step::SkipOld => i -= 1,
            Step::SkipFile => j -= 1,
            Step::Start => return None,
        }
    }
    let matched: Vec<usize> = align.iter().flatten().copied().collect();
    let (&first, &last) = (matched.first()?, matched.last()?);
    let dels = (0..l).filter(|&k| old[k].0 == LineKind::Delete).map(|k| align[k]).collect::<Option<Vec<usize>>>()?;
    Some(Candidate { score, unclear: false, align, place: (first, last, dels) })
}

/// Between two aligned old lines, original lines the hunk does not match are kept. When the
/// hunk has exactly as many unmatched context lines there, they are taken to be those lines
/// (changed context) and keep their place. Otherwise, if inserted lines are there too, where
/// the kept lines go relative to them is unknown: returns `false`.
fn fill_gaps(old: &[(LineKind, &str)], ins_before: &[usize], align: &mut [Option<usize>]) -> bool {
    let aligned: Vec<usize> = (0..old.len()).filter(|&k| align[k].is_some()).collect();
    for w in aligned.windows(2) {
        let (ka, kb) = (w[0], w[1]);
        let (fa, fb) = (align[ka].expect("aligned"), align[kb].expect("aligned"));
        let gap = fb - fa - 1;
        if gap == 0 {
            continue;
        }
        let ctx: Vec<usize> = (ka + 1..kb).filter(|&k| old[k].0 == LineKind::Context).collect();
        if ctx.len() == gap {
            for (i, &k) in ctx.iter().enumerate() {
                align[k] = Some(fa + 1 + i);
            }
        } else if ins_before[ka + 1..=kb].iter().any(|&n| n > 0) {
            return false;
        }
    }
    true
}


/// [`fill_gaps`], first as aligned, then with context lines moved onto an identical
/// neighbouring original line (all earlier, then all later): the text comes out the same, but
/// a gap may stop touching inserted lines.
fn settle(t: &Lines, old: &[(LineKind, &str)], ins_before: &[usize], align: &mut Vec<Option<usize>>) -> bool {
    for dir in [0isize, -1, 1] {
        let mut a = align.clone();
        if dir != 0 {
            slide(t, old, &mut a, dir);
        }
        if fill_gaps(old, ins_before, &mut a) {
            *align = a;
            return true;
        }
    }
    false
}

/// Moves each aligned context line by `dir` while the original line there is identical and
/// unaligned (keeps the alignment in order).
fn slide(t: &Lines, old: &[(LineKind, &str)], align: &mut [Option<usize>], dir: isize) {
    let order: Vec<usize> = if dir < 0 { (0..old.len()).collect() } else { (0..old.len()).rev().collect() };
    for k in order {
        let Some(mut f) = align[k] else { continue };
        if old[k].0 != LineKind::Context {
            continue;
        }
        loop {
            let g = f as isize + dir;
            if g < 0 || g as usize >= t.lines.len() || t.lines[g as usize] != t.lines[f] {
                break;
            }
            let g = g as usize;
            let free = if dir < 0 { align[..k].iter().flatten().all(|&x| x < g) } else { align[k + 1..].iter().flatten().all(|&x| x > g) };
            if !free {
                break;
            }
            f = g;
        }
        align[k] = Some(f);
    }
}
