//! Myers' O(ND) line diff in linear space (divide and conquer on the middle snake).
//!
//! Before the search, lines that occur on one side only are marked changed and left out
//! (they can never be matched, so the longest common subsequence is unchanged).

use std::collections::HashMap;

/// Above this many edits in one sub-problem the search stops looking for the shortest
/// script and splits at the furthest-reaching point instead.
const MAX_COST: usize = 1 << 14;

/// Marks which lines of `a` are removed and which lines of `b` are added, so that the
/// unmarked lines form a longest common subsequence (up to [`MAX_COST`] edits).
pub(crate) fn changes<T: Eq + std::hash::Hash>(a: &[T], b: &[T]) -> (Vec<bool>, Vec<bool>) {
    changes_within(a, b, MAX_COST)
}

fn changes_within<T: Eq + std::hash::Hash>(a: &[T], b: &[T], max_cost: usize) -> (Vec<bool>, Vec<bool>) {
    let mut ids: HashMap<&T, u32> = HashMap::new();
    let mut count: Vec<[u32; 2]> = Vec::new();
    let mut id_of = |x, side: usize| {
        let next = ids.len() as u32;
        let id = *ids.entry(x).or_insert(next);
        if id as usize == count.len() {
            count.push([0, 0]);
        }
        count[id as usize][side] += 1;
        id
    };
    let ia: Vec<u32> = a.iter().map(|x| id_of(x, 0)).collect();
    let ib: Vec<u32> = b.iter().map(|x| id_of(x, 1)).collect();
    let mut ra = vec![false; a.len()];
    let mut rb = vec![false; b.len()];
    // Keep only lines present on both sides; remember where each kept line came from.
    let (mut ka, mut pa) = (Vec::new(), Vec::new());
    for (i, &id) in ia.iter().enumerate() {
        if count[id as usize][1] == 0 {
            ra[i] = true;
        } else {
            ka.push(id);
            pa.push(i);
        }
    }
    let (mut kb, mut pb) = (Vec::new(), Vec::new());
    for (j, &id) in ib.iter().enumerate() {
        if count[id as usize][0] == 0 {
            rb[j] = true;
        } else {
            kb.push(id);
            pb.push(j);
        }
    }
    let mut ma = vec![false; ka.len()];
    let mut mb = vec![false; kb.len()];
    let mut v = Vec::new();
    rec(&ka, &kb, 0, 0, &mut ma, &mut mb, &mut v, max_cost);
    for (k, &m) in ma.iter().enumerate() {
        ra[pa[k]] |= m;
    }
    for (k, &m) in mb.iter().enumerate() {
        rb[pb[k]] |= m;
    }
    (ra, rb)
}

#[allow(clippy::too_many_arguments)]
fn rec(a: &[u32], b: &[u32], ao: usize, bo: usize, ra: &mut [bool], rb: &mut [bool], v: &mut Vec<isize>, max_cost: usize) {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b, ao, bo) = (&a[pre..], &b[pre..], ao + pre, bo + pre);
    let suf = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[..a.len() - suf], &b[..b.len() - suf]);
    if a.is_empty() {
        rb[bo..bo + b.len()].fill(true);
        return;
    }
    if b.is_empty() {
        ra[ao..ao + a.len()].fill(true);
        return;
    }
    let (x0, y0, x1, y1) = middle_snake(a, b, v, max_cost);
    rec(&a[..x0], &b[..y0], ao, bo, ra, rb, v, max_cost);
    rec(&a[x1..], &b[y1..], ao + x1, bo + y1, ra, rb, v, max_cost);
}

/// The middle snake `(x0, y0) → (x1, y1)` of a shortest edit script. `a` and `b` are
/// non-empty and differ in their first and last elements.
fn middle_snake(a: &[u32], b: &[u32], v: &mut Vec<isize>, max_cost: usize) -> (usize, usize, usize, usize) {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = ((n + m + 1) / 2) as usize;
    let off = max as isize + 1;
    let size = 2 * max + 3;
    v.clear();
    v.resize(2 * size, 0);
    let (vf, vb) = v.split_at_mut(size);
    let delta = n - m;
    let odd = delta & 1 != 0;
    let at = |k: isize| (k + off) as usize;
    for d in 0..=max as isize {
        if d as usize > max_cost {
            // Give up on minimality: split at the forward point that got furthest.
            let (mut bx, mut by) = (0, 0);
            for k in (-d + 1..d).step_by(2) {
                let x = vf[at(k)];
                let y = x - k;
                if x <= n && y <= m && y >= 0 && x + y > bx + by {
                    (bx, by) = (x, y);
                }
            }
            return (bx as usize, by as usize, bx as usize, by as usize);
        }
        for k in (-d..=d).step_by(2) {
            let mut x = if k == -d || (k != d && vf[at(k - 1)] < vf[at(k + 1)]) { vf[at(k + 1)] } else { vf[at(k - 1)] + 1 };
            let mut y = x - k;
            let (sx, sy) = (x, y);
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            vf[at(k)] = x;
            let kb = delta - k;
            if odd && kb > -d && kb < d && x + vb[at(kb)] >= n {
                return (sx as usize, sy as usize, x as usize, y as usize);
            }
        }
        for k in (-d..=d).step_by(2) {
            let mut x = if k == -d || (k != d && vb[at(k - 1)] < vb[at(k + 1)]) { vb[at(k + 1)] } else { vb[at(k - 1)] + 1 };
            let mut y = x - k;
            let (sx, sy) = (x, y);
            while x < n && y < m && a[(n - x - 1) as usize] == b[(m - y - 1) as usize] {
                x += 1;
                y += 1;
            }
            vb[at(k)] = x;
            let kf = delta - k;
            if !odd && kf >= -d && kf <= d && x + vf[at(kf)] >= n {
                return ((n - x) as usize, (m - y) as usize, (n - sx) as usize, (m - sy) as usize);
            }
        }
    }
    unreachable!("a shortest edit script has at most n + m edits")
}

#[cfg(test)]
mod tests {
    use super::{changes, changes_within};

    fn lcs_len(a: &[char], b: &[char]) -> usize {
        let mut t = vec![vec![0; b.len() + 1]; a.len() + 1];
        for i in 0..a.len() {
            for j in 0..b.len() {
                t[i + 1][j + 1] = if a[i] == b[j] { t[i][j] + 1 } else { t[i][j + 1].max(t[i + 1][j]) };
            }
        }
        t[a.len()][b.len()]
    }

    #[test]
    fn minimal_on_small_strings() {
        let mut seed = 12345u64;
        let mut rnd = |k: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % k
        };
        for _ in 0..3000 {
            let a: Vec<char> = (0..rnd(12)).map(|_| (b'a' + rnd(4) as u8) as char).collect();
            let b: Vec<char> = (0..rnd(12)).map(|_| (b'a' + rnd(4) as u8) as char).collect();
            let (ra, rb) = changes(&a, &b);
            let ka: Vec<char> = a.iter().zip(&ra).filter(|p| !p.1).map(|p| *p.0).collect();
            let kb: Vec<char> = b.iter().zip(&rb).filter(|p| !p.1).map(|p| *p.0).collect();
            assert_eq!(ka, kb, "{a:?} {b:?}");
            assert_eq!(ka.len(), lcs_len(&a, &b), "{a:?} {b:?}");
            // Over the cost limit the script is still valid, just not always shortest.
            let (ra, rb) = changes_within(&a, &b, 1);
            let ka: Vec<char> = a.iter().zip(&ra).filter(|p| !p.1).map(|p| *p.0).collect();
            let kb: Vec<char> = b.iter().zip(&rb).filter(|p| !p.1).map(|p| *p.0).collect();
            assert_eq!(ka, kb, "{a:?} {b:?}");
        }
    }
}
