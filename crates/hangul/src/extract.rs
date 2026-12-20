//! es-hangul `getChoseong`, `getJungseong` and `getJongseong`. They work on the string's
//! Unicode NFD, so this module carries Node's NFD tables (`nfd.rs`).

use crate::nfd::{DECOMP, JS_WHITESPACE, RANK};
use crate::tables::*;

/// JavaScript's `\s`.
pub(crate) fn is_js_whitespace(c: char) -> bool {
    JS_WHITESPACE.binary_search(&(c as u32)).is_ok()
}

fn rank(c: char) -> u16 {
    RANK.binary_search_by_key(&(c as u32), |&(cp, _)| cp).map_or(0, |i| RANK[i].1)
}

/// Unicode NFD, as `String.prototype.normalize("NFD")` in Node 26 (Unicode 17.0).
pub(crate) fn nfd(s: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        if is_syllable(c) {
            let i = c as u32 - SYLLABLE_START;
            out.push(char::from_u32(0x1100 + i / 588).unwrap());
            out.push(char::from_u32(0x1161 + i % 588 / 28).unwrap());
            if !i.is_multiple_of(28) {
                out.push(char::from_u32(0x11A7 + i % 28).unwrap());
            }
        } else if let Ok(i) = DECOMP.binary_search_by_key(&(c as u32), |&(cp, _)| cp) {
            out.extend(DECOMP[i].1.iter().map(|&u| char::from_u32(u).unwrap()));
        } else {
            out.push(c);
        }
    }
    // Canonical ordering: a stable sort of each run of combining marks by class.
    let mut i = 0;
    while i < out.len() {
        if rank(out[i]) == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < out.len() && rank(out[i]) != 0 {
            i += 1;
        }
        out[start..i].sort_by_key(|&c| rank(c));
    }
    out
}

fn in_range(c: char, lo: u32, hi: u32) -> bool {
    (lo..=hi).contains(&(c as u32))
}

/// es-hangul `getChoseong`: the initial consonant of every syllable (`"사과"` → `"ㅅㄱ"`).
///
/// Compatibility consonants and whitespace stay. Everything else is dropped, or with
/// `keep_non_hangul` kept in NFD form, as es-hangul does (`"네이버123"` → `"ㄴㅇㅂ123"`).
///
/// ```
/// assert_eq!(stdkit_hangul::get_choseong("띄어 쓰기", false), "ㄸㅇ ㅆㄱ");
/// assert_eq!(stdkit_hangul::get_choseong("네이버123", true), "ㄴㅇㅂ123");
/// ```
pub fn get_choseong(word: &str, keep_non_hangul: bool) -> String {
    nfd(word)
        .into_iter()
        .filter(|&c| {
            if keep_non_hangul {
                !(in_range(c, 0x1161, 0x1175) || in_range(c, 0x11A8, 0x11C2))
            } else {
                in_range(c, 0x1100, 0x1112) || in_range(c, 0x3131, 0x314E) || is_js_whitespace(c)
            }
        })
        .map(|c| if in_range(c, 0x1100, 0x1112) { CHOSEONGS[c as usize - 0x1100].to_string() } else { c.to_string() })
        .collect()
}

/// es-hangul `getJungseong`: the vowel of every syllable, as one letter (`"사과"` →
/// `"ㅏㅘ"`). Compatibility vowels and whitespace stay; everything else is dropped.
///
/// ```
/// assert_eq!(stdkit_hangul::get_jungseong("사과 배"), "ㅏㅘ ㅐ");
/// ```
pub fn get_jungseong(word: &str) -> String {
    nfd(word)
        .into_iter()
        .filter(|&c| in_range(c, 0x1161, 0x1175) || in_range(c, 0x314F, 0x3163) || is_js_whitespace(c))
        .map(|c| if in_range(c, 0x1161, 0x1175) { JUNGSEONG_KEYS[c as usize - 0x1161].to_string() } else { c.to_string() })
        .collect()
}

/// es-hangul `getJongseong`: the final consonant of every syllable that has one, as one
/// letter (`"값싼"` → `"ㅄㄴ"`). Whitespace stays; everything else is dropped.
///
/// ```
/// assert_eq!(stdkit_hangul::get_jongseong("값싼 옷"), "ㅄㄴ ㅅ");
/// ```
pub fn get_jongseong(word: &str) -> String {
    nfd(word)
        .into_iter()
        .filter(|&c| in_range(c, 0x11A8, 0x11C2) || is_js_whitespace(c))
        .map(|c| if in_range(c, 0x11A8, 0x11C2) { JONGSEONG_KEYS[c as usize - 0x11A8].to_string() } else { c.to_string() })
        .collect()
}
