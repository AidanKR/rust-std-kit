//! Distances with transpositions, in the algorithms rapidfuzz uses:
//! optimal string alignment with Hyyrö's bit vectors (2003, blocks of 64) and unrestricted
//! Damerau-Levenshtein with Zhao's row-by-row algorithm. Memory is linear in the input length.

use std::collections::HashMap;

use crate::bits::PatternBits;

/// One 64-char block of the OSA bit vectors after a row.
#[derive(Clone, Copy)]
struct Block {
    vp: u64,
    vn: u64,
    d0: u64,
    pm: u64,
}

const START: Block = Block { vp: !0, vn: 0, d0: 0, pm: 0 };

/// Optimal string alignment distance (Hyyrö 2003), the shorter string as the bit pattern.
pub(crate) fn osa(a: &[char], b: &[char]) -> usize {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if a.is_empty() {
        return b.len();
    }
    let pm = PatternBits::new(a);
    let words = a.len().div_ceil(64);
    let last = 1u64 << ((a.len() - 1) % 64);
    // index 0 is an all-zero block before the first word
    let mut old = vec![START; words + 1];
    let mut new = vec![START; words + 1];
    let mut dist = a.len();
    for &c in b {
        std::mem::swap(&mut old, &mut new);
        let m = pm.positions(c);
        let (mut hp_carry, mut hn_carry) = (1u64, 0u64);
        for w in 0..words {
            let Block { vp, vn, d0, pm: pm_old } = old[w + 1];
            let (d0_last, pm_last) = (old[w].d0, new[w].pm);
            let pm_j = m[w];
            let tr = ((((!d0) & pm_j) << 1) | (((!d0_last) & pm_last) >> 63)) & pm_old;
            let x = pm_j | hn_carry;
            let d0 = (((x & vp).wrapping_add(vp)) ^ vp) | x | vn | tr;
            let mut hp = vn | !(d0 | vp);
            let mut hn = d0 & vp;
            if w + 1 == words {
                dist = dist + (hp & last != 0) as usize - (hn & last != 0) as usize;
            }
            let (hp_in, hn_in) = (hp_carry, hn_carry);
            hp_carry = hp >> 63;
            hn_carry = hn >> 63;
            hp = (hp << 1) | hp_in;
            hn = (hn << 1) | hn_in;
            new[w + 1] = Block { vp: hn | !(d0 | hp), vn: hp & d0, d0, pm: pm_j };
        }
    }
    dist
}

/// Last row (1-based) where each char of `a` was seen; -1 if not yet.
struct LastRow {
    ascii: [isize; 128],
    other: HashMap<char, isize>,
}

impl LastRow {
    fn get(&self, c: char) -> isize {
        if (c as u32) < 128 { self.ascii[c as usize] } else { self.other.get(&c).copied().unwrap_or(-1) }
    }

    fn set(&mut self, c: char, row: isize) {
        if (c as u32) < 128 {
            self.ascii[c as usize] = row;
        } else {
            self.other.insert(c, row);
        }
    }
}

/// Unrestricted Damerau-Levenshtein distance (Zhao, Sahni 2019): O(n·m) time, three rows of
/// `b.len() + 2` and one entry per distinct char of `a`.
pub(crate) fn damerau_levenshtein(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len() as isize, b.len());
    let max = n.max(m as isize) + 1;
    let mut last_row = LastRow { ascii: [-1; 128], other: HashMap::new() };
    // index j + 1 holds column j; index 0 is column -1
    let mut fr = vec![max; m + 2];
    let mut r1 = vec![max; m + 2];
    let mut r: Vec<isize> = (0..m + 2).map(|k| k as isize - 1).collect();
    r[0] = max;
    for i in 1..=n {
        std::mem::swap(&mut r, &mut r1);
        let ai = a[i as usize - 1];
        let mut last_col: isize = -1;
        let mut last_i2l1 = r[1];
        r[1] = i;
        let mut t = max;
        // the row above and this row's left neighbour, carried in registers
        let (mut diag, mut left) = (r1[1], i);
        let (r, r1, fr) = (&mut r[2..m + 2], &r1[..m + 2], &mut fr[2..m + 2]);
        for (j, ((&bj, cell), fr_j)) in b.iter().zip(r.iter_mut()).zip(fr.iter_mut()).enumerate() {
            let ji = j as isize + 1;
            let up = r1[j + 2];
            let mut v = (diag + (ai != bj) as isize).min(left + 1).min(up + 1);
            if ai == bj {
                last_col = ji;
                *fr_j = r1[j];
                t = last_i2l1;
            } else {
                let k = last_row.get(bj);
                if ji - last_col == 1 {
                    v = v.min(*fr_j + (i - k));
                } else if i - k == 1 {
                    v = v.min(t + (ji - last_col));
                }
            }
            last_i2l1 = *cell;
            *cell = v;
            (diag, left) = (up, v);
        }
        last_row.set(ai, i);
    }
    r[m + 1] as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The full-matrix OSA recurrence.
    fn dp_osa(a: &[char], b: &[char]) -> usize {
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

    /// The full-matrix Lowrance-Wagner recurrence.
    fn dp_damerau(a: &[char], b: &[char]) -> usize {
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
                d[i + 1][j + 1] = (d[i][j] + cost).min(d[i + 1][j] + 1).min(d[i][j + 1] + 1).min(d[k][l] + (i - k - 1) + 1 + (j - l - 1));
            }
            last_row.insert(a[i - 1], i);
        }
        d[n + 1][m + 1]
    }

    #[test]
    fn linear_memory_versions_match_full_matrix() {
        let mut seed = 7u64;
        let mut rnd = |k: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % k
        };
        let alphabet = ['a', 'b', 'c', 'é', '가', '😀'];
        for round in 0..4000 {
            let (la, lb) = (rnd(200) as usize, rnd(200) as usize);
            let k = 2 + (round % 5) as u64;
            let a: Vec<char> = (0..la).map(|_| alphabet[rnd(k) as usize]).collect();
            let mut b: Vec<char> = if round % 2 == 0 { a.clone() } else { (0..lb).map(|_| alphabet[rnd(k) as usize]).collect() };
            for _ in 0..rnd(6) {
                if b.len() > 1 {
                    let i = rnd(b.len() as u64 - 1) as usize;
                    b.swap(i, i + 1);
                }
            }
            assert_eq!(osa(&a, &b), dp_osa(&a, &b), "osa {a:?} {b:?}");
            assert_eq!(damerau_levenshtein(&a, &b), dp_damerau(&a, &b), "damerau {a:?} {b:?}");
        }
    }
}
