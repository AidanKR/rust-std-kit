//! Byte-pair merge in O(n log n): a min-heap of adjacent pair ranks over a
//! linked list of parts, with stale heap entries skipped when popped.
//!
//! The order is the same as the plain loop "merge the lowest-rank adjacent pair,
//! leftmost on ties", so the output is identical; only the cost differs (the
//! plain loop is quadratic in the piece length).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Merges `n` units (bytes or symbols) and returns the part boundaries
/// (`0`, ..., `n`).
///
/// A part is the unit span `start..end`. `rank(state, a, m, b)` gives the rank of
/// merging the adjacent parts `a..m` and `m..b`, or `None` when they do not merge;
/// `apply(state, a, m, b)` is called when they do. The rank of a pair depends only
/// on the two spans, so a heap entry `(rank, a, b)` is still current exactly when
/// `a` starts a live part whose right neighbour ends at `b` (a part only grows to
/// the right, so ends never come back).
pub(crate) fn merge<S>(
    n: usize,
    state: &mut S,
    rank: impl Fn(&S, usize, usize, usize) -> Option<u32>,
    mut apply: impl FnMut(&mut S, usize, usize, usize),
) -> Vec<usize> {
    // end[a] = end of the part starting at a (valid while alive[a]); prev[a] = start of the part before it
    let mut end: Vec<usize> = (1..=n).collect();
    let mut prev: Vec<usize> = (0..n).map(|i| i.wrapping_sub(1)).collect();
    let mut alive = vec![true; n];
    let mut heap = BinaryHeap::with_capacity(n);
    for a in 0..n.saturating_sub(1) {
        if let Some(r) = rank(state, a, a + 1, a + 2) {
            heap.push(Reverse((r, a, a + 2)));
        }
    }
    while let Some(Reverse((_, a, b))) = heap.pop() {
        let m = end[a];
        if !alive[a] || m >= n || end[m] != b {
            continue; // stale: one of the two parts has changed since the push
        }
        apply(state, a, m, b);
        end[a] = b;
        alive[m] = false;
        if b < n {
            prev[b] = a;
            if let Some(r) = rank(state, a, b, end[b]) {
                heap.push(Reverse((r, a, end[b])));
            }
        }
        let p = prev[a];
        if p != usize::MAX
            && let Some(r) = rank(state, p, a, b)
        {
            heap.push(Reverse((r, p, b)));
        }
    }
    let mut bounds = Vec::new();
    let mut a = 0;
    while a < n {
        bounds.push(a);
        a = end[a];
    }
    bounds.push(n);
    bounds
}

#[cfg(test)]
mod tests {
    use super::merge;

    /// The plain quadratic loop, as reference.
    fn naive(bytes: &[u8], rank: &dyn Fn(&[u8]) -> Option<u32>) -> Vec<usize> {
        let mut b: Vec<usize> = (0..=bytes.len()).collect();
        loop {
            let best = (0..b.len().saturating_sub(2)).filter_map(|i| rank(&bytes[b[i]..b[i + 2]]).map(|r| (r, i))).min();
            let Some((_, i)) = best else { return b };
            b.remove(i + 1);
        }
    }

    #[test]
    fn same_as_naive_loop() {
        // ranks over the alphabet {a, b, c}: a few pairs and longer tokens, with equal ranks for ties
        let vocab: &[(&[u8], u32)] =
            &[(b"aa", 1), (b"ab", 2), (b"ba", 2), (b"aaaa", 3), (b"bc", 1), (b"abab", 0), (b"aab", 4), (b"cc", 5), (b"cccc", 5)];
        let rank = |s: &[u8]| vocab.iter().find(|(t, _)| *t == s).map(|&(_, r)| r);
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        for len in 0..200 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    b"abc"[(x % 3) as usize]
                })
                .collect();
            let got = merge(bytes.len(), &mut (), |_, a, _, b| rank(&bytes[a..b]), |_, _, _, _| {});
            assert_eq!(got, naive(&bytes, &rank), "{}", String::from_utf8_lossy(&bytes));
        }
        assert_eq!(merge(0, &mut (), |_, _, _, _| Some(0), |_, _, _, _| {}), [0]);
    }
}
