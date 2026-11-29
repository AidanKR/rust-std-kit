//! Bit-parallel longest common subsequence (Hyyrö) and Levenshtein distance (Myers 1999),
//! on chars.

use std::collections::HashMap;

/// For each char of a pattern, the bit set of its positions (64 per word).
pub(crate) struct PatternBits {
    words: usize,
    ascii: Vec<u64>,
    other: HashMap<char, Vec<u64>>,
    zero: Vec<u64>,
}

impl PatternBits {
    pub(crate) fn new(p: &[char]) -> PatternBits {
        let words = p.len().div_ceil(64).max(1);
        let mut ascii = vec![0u64; 128 * words];
        let mut other: HashMap<char, Vec<u64>> = HashMap::new();
        for (i, &c) in p.iter().enumerate() {
            let (w, bit) = (i / 64, 1u64 << (i % 64));
            if (c as u32) < 128 {
                ascii[c as usize * words + w] |= bit;
            } else {
                other.entry(c).or_insert_with(|| vec![0; words])[w] |= bit;
            }
        }
        PatternBits { words, ascii, other, zero: vec![0; words] }
    }

    /// Bit set of `c`'s positions, one word per 64 chars.
    pub(crate) fn positions(&self, c: char) -> &[u64] {
        self.get(c)
    }

    /// Whether `c` occurs in the pattern.
    pub(crate) fn contains(&self, c: char) -> bool {
        self.get(c).iter().any(|&w| w != 0)
    }

    fn get(&self, c: char) -> &[u64] {
        if (c as u32) < 128 {
            let at = c as usize * self.words;
            &self.ascii[at..at + self.words]
        } else {
            self.other.get(&c).map_or(&self.zero, Vec::as_slice)
        }
    }
}

/// Length of the longest common subsequence of the pattern `a` (as `pm`) and `b`.
pub(crate) fn lcs_with(pm: &PatternBits, a_len: usize, b: &[char]) -> usize {
    if a_len == 0 || b.is_empty() {
        return 0;
    }
    let w = pm.words;
    if w == 1 {
        let mut s = !0u64;
        for &c in b {
            let m = pm.get(c)[0];
            let u = s & m;
            s = s.wrapping_add(u) | (s & !m);
        }
        let mask = if a_len == 64 { !0 } else { (1u64 << a_len) - 1 };
        return a_len - (s & mask).count_ones() as usize;
    }
    let mut s = vec![!0u64; w];
    for &c in b {
        let m = pm.get(c);
        let mut carry = false;
        for k in 0..w {
            let u = s[k] & m[k];
            let (x, c1) = s[k].overflowing_add(u);
            let (x, c2) = x.overflowing_add(carry as u64);
            carry = c1 || c2;
            s[k] = x | (s[k] & !m[k]);
        }
    }
    let mut ones = 0;
    for (k, word) in s.iter().enumerate() {
        let bits = (a_len - k * 64).min(64);
        let mask = if bits == 64 { !0 } else { (1u64 << bits) - 1 };
        ones += (word & mask).count_ones() as usize;
    }
    a_len - ones
}

/// `out[i]` = LCS of the pattern and `b[..i]`, for every `i` in `0..=b.len()`, in one pass.
pub(crate) fn lcs_prefixes(pm: &PatternBits, a_len: usize, b: &[char]) -> Vec<usize> {
    let w = pm.words;
    let mut out = Vec::with_capacity(b.len() + 1);
    out.push(0);
    let mut s = vec![!0u64; w];
    for &c in b {
        let m = pm.get(c);
        let mut carry = false;
        for k in 0..w {
            let u = s[k] & m[k];
            let (x, c1) = s[k].overflowing_add(u);
            let (x, c2) = x.overflowing_add(carry as u64);
            carry = c1 || c2;
            s[k] = x | (s[k] & !m[k]);
        }
        let mut zeros = 0;
        for (k, word) in s.iter().enumerate() {
            let bits = (a_len - k * 64).min(64);
            let mask = if bits == 64 { !0 } else { (1u64 << bits) - 1 };
            zeros += bits - (word & mask).count_ones() as usize;
        }
        out.push(zeros);
    }
    out
}

pub(crate) fn lcs(a: &[char], b: &[char]) -> usize {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    lcs_with(&PatternBits::new(a), a.len(), b)
}

/// Unit-cost Levenshtein distance (Myers' bit vectors, blocks of 64 as in Hyyrö 2003).
pub(crate) fn levenshtein(a: &[char], b: &[char]) -> usize {
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if a.is_empty() {
        return b.len();
    }
    let pm = PatternBits::new(a);
    let words = pm.words;
    let last = 1u64 << ((a.len() - 1) % 64);
    let mut vp = vec![!0u64; words];
    let mut vn = vec![0u64; words];
    let mut dist = a.len();
    for &c in b {
        let m = pm.get(c);
        let (mut hp_carry, mut hn_carry) = (1u64, 0u64);
        for w in 0..words {
            let x = m[w] | hn_carry;
            let d0 = (((x & vp[w]).wrapping_add(vp[w])) ^ vp[w]) | x | vn[w];
            let mut hp = vn[w] | !(d0 | vp[w]);
            let mut hn = d0 & vp[w];
            let (hp_in, hn_in) = (hp_carry, hn_carry);
            if w + 1 < words {
                hp_carry = hp >> 63;
                hn_carry = hn >> 63;
            } else {
                hp_carry = (hp & last != 0) as u64;
                hn_carry = (hn & last != 0) as u64;
                dist = dist + hp_carry as usize - hn_carry as usize;
            }
            hp = (hp << 1) | hp_in;
            hn = (hn << 1) | hn_in;
            vp[w] = hn | !(d0 | hp);
            vn[w] = hp & d0;
        }
    }
    dist
}

/// Levenshtein distance with (insert, delete, replace) costs, `a` → `b`.
pub(crate) fn levenshtein_weighted(a: &[char], b: &[char], (ins, del, rep): (usize, usize, usize)) -> usize {
    let mut row: Vec<usize> = (0..=a.len()).map(|i| i * del).collect();
    for &c in b {
        let mut diag = row[0];
        row[0] += ins;
        for i in 0..a.len() {
            let next = if a[i] == c { diag } else { (row[i] + del).min(row[i + 1] + ins).min(diag + rep) };
            diag = row[i + 1];
            row[i + 1] = next;
        }
    }
    row[a.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dp_lcs(a: &[char], b: &[char]) -> usize {
        let mut t = vec![vec![0; b.len() + 1]; a.len() + 1];
        for i in 0..a.len() {
            for j in 0..b.len() {
                t[i + 1][j + 1] = if a[i] == b[j] { t[i][j] + 1 } else { t[i][j + 1].max(t[i + 1][j]) };
            }
        }
        t[a.len()][b.len()]
    }

    #[test]
    fn bit_parallel_matches_dp() {
        let mut seed = 99u64;
        let mut rnd = |k: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % k
        };
        for _ in 0..3000 {
            let (la, lb) = (rnd(150) as usize, rnd(150) as usize);
            let a: Vec<char> = (0..la).map(|_| ['a', 'b', 'c', 'é', '가'][rnd(5) as usize]).collect();
            let b: Vec<char> = (0..lb).map(|_| ['a', 'b', 'c', 'é', '가'][rnd(5) as usize]).collect();
            assert_eq!(lcs(&a, &b), dp_lcs(&a, &b));
            assert_eq!(levenshtein(&a, &b), levenshtein_weighted(&a, &b, (1, 1, 1)));
        }
    }
}
