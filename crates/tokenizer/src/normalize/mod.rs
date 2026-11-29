//! Unicode NFC (canonical decomposition, canonical ordering, canonical composition).

mod decomp;
mod hf_compat;
mod tables;

use std::cmp::Ordering;

const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

fn ccc(c: char, hf: bool) -> u8 {
    let cp = c as u32;
    if cp < 0x300 || (hf && hf_compat::HF_CLASS_ZERO.binary_search(&cp).is_ok()) {
        return 0;
    }
    let r = tables::CCC;
    match r.binary_search_by(|&(lo, hi, _)| {
        if hi < cp {
            Ordering::Less
        } else if lo > cp {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }) {
        Ok(i) => r[i].2,
        Err(_) => 0,
    }
}

fn decompose_into(c: char, out: &mut Vec<char>) {
    let cp = c as u32;
    if (S_BASE..S_BASE + S_COUNT).contains(&cp) {
        let s = cp - S_BASE;
        out.push(char::from_u32(L_BASE + s / N_COUNT).expect("Hangul L"));
        out.push(char::from_u32(V_BASE + (s % N_COUNT) / T_COUNT).expect("Hangul V"));
        if !s.is_multiple_of(T_COUNT) {
            out.push(char::from_u32(T_BASE + s % T_COUNT).expect("Hangul T"));
        }
        return;
    }
    match decomp::DECOMP.binary_search_by_key(&cp, |&(k, _, _)| k) {
        Ok(i) => {
            let (_, a, b) = decomp::DECOMP[i];
            decompose_into(char::from_u32(a).expect("table holds scalars"), out);
            if b != 0 {
                decompose_into(char::from_u32(b).expect("table holds scalars"), out);
            }
        }
        Err(_) => out.push(c),
    }
}

fn compose_pair(a: char, b: char) -> Option<char> {
    let (a, b) = (a as u32, b as u32);
    // Hangul LV and LVT
    if (L_BASE..L_BASE + L_COUNT).contains(&a) && (V_BASE..V_BASE + V_COUNT).contains(&b) {
        return char::from_u32(S_BASE + ((a - L_BASE) * V_COUNT + (b - V_BASE)) * T_COUNT);
    }
    if (S_BASE..S_BASE + S_COUNT).contains(&a) && (a - S_BASE).is_multiple_of(T_COUNT) && (T_BASE + 1..T_BASE + T_COUNT).contains(&b) {
        return char::from_u32(a + (b - T_BASE));
    }
    tables::COMP
        .binary_search_by(|&(x, y, _)| (x, y).cmp(&(a, b)))
        .ok()
        .and_then(|i| char::from_u32(tables::COMP[i].2))
}

/// Unicode Normalization Form C. With `hf`, the marks Hugging Face `tokenizers`
/// does not know as combining are given class 0, to match its output exactly.
pub(crate) fn nfc(s: &str, hf: bool) -> String {
    // Nothing below U+0300 changes under NFC (no decompositions, no combining marks).
    if s.chars().all(|c| (c as u32) < 0x300) {
        return s.to_string();
    }
    let mut d = Vec::with_capacity(s.len());
    for c in s.chars() {
        decompose_into(c, &mut d);
    }
    // canonical ordering: stable sort of each run of non-starters by class
    let mut i = 0;
    while i < d.len() {
        if ccc(d[i], hf) == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < d.len() && ccc(d[i], hf) != 0 {
            i += 1;
        }
        d[start..i].sort_by_key(|&c| ccc(c, hf));
    }
    // canonical composition
    let mut out: Vec<char> = Vec::with_capacity(d.len());
    let mut starter: Option<usize> = None;
    // class of the last char appended after the starter; None when adjacent to it
    let mut last_cc: Option<u8> = None;
    for c in d {
        let cc = ccc(c, hf);
        if let Some(si) = starter {
            let unblocked = match last_cc {
                None => true,
                Some(l) => l != 0 && l < cc,
            };
            if unblocked && let Some(p) = compose_pair(out[si], c) {
                out[si] = p;
                continue;
            }
        }
        if cc == 0 {
            starter = Some(out.len());
            last_cc = None;
        } else {
            last_cc = Some(cc);
        }
        out.push(c);
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::nfc;

    #[test]
    fn basics() {
        assert_eq!(nfc("e\u{301}", false), "\u{e9}");
        assert_eq!(nfc("\u{1100}\u{1161}\u{11a8}", false), "\u{ac01}");
        assert_eq!(nfc("A\u{30a}\u{323}", false), "\u{1ea0}\u{30a}");
        assert_eq!(nfc("\u{212b}", false), "\u{c5}"); // ANGSTROM SIGN -> singleton decomposition
        assert_eq!(nfc("plain ascii", false), "plain ascii");
    }
}
