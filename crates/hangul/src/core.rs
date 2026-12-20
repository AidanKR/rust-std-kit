//! es-hangul `src/core`: splitting, combining, batchim and the last-character edit.

use crate::tables::*;
use crate::InvalidHangul;

/// The three parts of a precomposed syllable. Vowels and finals are split into basic
/// letters, as es-hangul returns them (`ㅘ` is `"ㅗㅏ"`, `ㄳ` is `"ㄱㅅ"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syllable {
    /// Initial consonant, such as `"ㄱ"`.
    pub choseong: &'static str,
    /// Vowel, such as `"ㅏ"` or `"ㅗㅏ"`.
    pub jungseong: &'static str,
    /// Final consonant, `""` if there is none.
    pub jongseong: &'static str,
}

/// es-hangul `disassembleCompleteCharacter`: the parts of a syllable U+AC00 가 ..= U+D7A3 힣,
/// `None` for any other character.
///
/// ```
/// let s = stdkit_hangul::disassemble_complete_character('괜').unwrap();
/// assert_eq!((s.choseong, s.jungseong, s.jongseong), ("ㄱ", "ㅗㅐ", "ㄴ"));
/// ```
pub fn disassemble_complete_character(letter: char) -> Option<Syllable> {
    if !is_syllable(letter) {
        return None;
    }
    let code = letter as u32 - SYLLABLE_START;
    let jong = code % 28;
    Some(Syllable {
        choseong: CHOSEONGS[(code / 28 / 21) as usize],
        jungseong: JUNGSEONGS[((code / 28) % 21) as usize],
        jongseong: JONGSEONGS[jong as usize],
    })
}

/// The basic letters of one character, as es-hangul's `disassembleToGroups` lists them.
pub(crate) fn letter_parts(c: char, out: &mut Vec<char>) {
    if let Some(s) = disassemble_complete_character(c) {
        out.extend(s.choseong.chars().chain(s.jungseong.chars()).chain(s.jongseong.chars()));
    } else if ('\u{3131}'..='\u{314E}').contains(&c) {
        out.extend(CONSONANT_PARTS[c as usize - 0x3131].chars());
    } else if ('\u{314F}'..='\u{3163}').contains(&c) {
        out.extend(JUNGSEONGS[c as usize - 0x314F].chars());
    } else {
        out.push(c);
    }
}

/// es-hangul `disassembleToGroups`: each character's basic letters. Syllables and
/// compatibility jamo are split (`값` → `ㄱ ㅏ ㅂ ㅅ`, `ㅘ` → `ㅗ ㅏ`), any other character
/// is its own group.
///
/// ```
/// assert_eq!(stdkit_hangul::disassemble_to_groups("값a"), [vec!['ㄱ', 'ㅏ', 'ㅂ', 'ㅅ'], vec!['a']]);
/// ```
pub fn disassemble_to_groups(s: &str) -> Vec<Vec<char>> {
    s.chars()
        .map(|c| {
            let mut g = Vec::with_capacity(4);
            letter_parts(c, &mut g);
            g
        })
        .collect()
}

/// es-hangul `disassemble`: every syllable and compatibility jamo split into basic letters.
///
/// ```
/// assert_eq!(stdkit_hangul::disassemble("값이 비싸다"), "ㄱㅏㅂㅅㅇㅣ ㅂㅣㅆㅏㄷㅏ");
/// ```
pub fn disassemble(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        letter_parts(c, &mut out);
    }
    out.into_iter().collect()
}

/// es-hangul `canBeChoseong`: `s` is one of the 19 initial consonants.
pub fn can_be_choseong(s: &str) -> bool {
    CHOSEONGS.contains(&s)
}

/// es-hangul `canBeJungseong`: `s` is a vowel, as one letter (`"ㅘ"`) or split (`"ㅗㅏ"`).
pub fn can_be_jungseong(s: &str) -> bool {
    !s.is_empty() && (JUNGSEONG_KEYS.contains(&s) || JUNGSEONGS.contains(&s))
}

/// es-hangul `canBeJongseong`: `s` is a final consonant in split form, or `""` (none).
/// As in es-hangul, compound finals count only split: `"ㄱㅅ"` is true, `"ㄳ"` is false.
pub fn can_be_jongseong(s: &str) -> bool {
    JONGSEONGS.contains(&s)
}

/// es-hangul `combineVowels`: the one-letter vowel for `a` + `b` (`ㅗ` + `ㅏ` → `ㅘ`), or
/// the two side by side.
pub fn combine_vowels(a: &str, b: &str) -> String {
    let ab = format!("{a}{b}");
    match JUNGSEONGS.iter().position(|v| *v == ab) {
        Some(i) => JUNGSEONG_KEYS[i].to_string(),
        None => ab,
    }
}

fn index_of(list: &[&str], s: &str) -> i64 {
    list.iter().position(|x| *x == s).map_or(-1, |i| i as i64)
}

/// es-hangul `combineCharacter`: the syllable of an initial, a vowel and an optional final
/// (`""` for none). Errors where es-hangul throws, with the same message.
///
/// The vowel indexes es-hangul's split list, so a one-letter compound vowel such as `"ㅘ"`
/// passes the check but lands on another syllable, exactly as in es-hangul; pass `"ㅗㅏ"`.
///
/// ```
/// assert_eq!(stdkit_hangul::combine_character("ㄱ", "ㅗㅏ", "ㄱ").unwrap(), '곽');
/// assert!(stdkit_hangul::combine_character("ㅏ", "ㅏ", "").is_err());
/// ```
pub fn combine_character(choseong: &str, jungseong: &str, jongseong: &str) -> Result<char, InvalidHangul> {
    if !can_be_choseong(choseong) || !can_be_jungseong(jungseong) || !can_be_jongseong(jongseong) {
        return Err(InvalidHangul::characters(choseong, jungseong, jongseong));
    }
    let code = SYLLABLE_START as i64
        + index_of(&CHOSEONGS, choseong) * 21 * 28
        + index_of(&JUNGSEONGS, jungseong) * 28
        + index_of(&JONGSEONGS, jongseong);
    // Always within U+ABE4..=U+D7A3, so never a surrogate.
    Ok(char::from_u32(code as u32).expect("in the BMP, outside surrogates"))
}

/// Which finals [`has_batchim`] counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Batchim {
    /// Any final consonant.
    #[default]
    Any,
    /// A one-letter final (`ㄱ`, `ㄲ`, `ㅆ`, ...).
    Single,
    /// A compound final (`ㄳ`, `ㄺ`, `ㅄ`, ...).
    Double,
}

/// es-hangul `hasBatchim`: the last character is a syllable with a final consonant of the
/// given kind.
///
/// ```
/// use stdkit_hangul::{has_batchim, Batchim};
/// assert!(has_batchim("값", Batchim::Double));
/// assert!(!has_batchim("토", Batchim::Any));
/// ```
pub fn has_batchim(s: &str, only: Batchim) -> bool {
    let Some(last) = s.chars().next_back() else { return false };
    if !is_syllable(last) {
        return false;
    }
    let code = (last as u32 - SYLLABLE_START) % 28;
    let len = JONGSEONGS[code as usize].chars().count();
    match only {
        Batchim::Single => len == 1,
        Batchim::Double => len == 2,
        Batchim::Any => code > 0,
    }
}

/// es-hangul `removeLastCharacter`: drops the last basic letter of the last character
/// (`안녕` → `안녀`, `값` → `갑`, `과` → `고`).
///
/// ```
/// assert_eq!(stdkit_hangul::remove_last_character("전화날"), "전화나");
/// ```
pub fn remove_last_character(words: &str) -> String {
    let Some(last) = words.chars().next_back() else { return String::new() };
    let head = &words[..words.len() - last.len_utf8()];
    let mut parts = Vec::new();
    letter_parts(last, &mut parts);
    parts.pop();
    let p: Vec<String> = parts.iter().map(|c| c.to_string()).collect();
    let tail = if p.len() <= 3 {
        match (p.first(), p.get(1), p.get(2)) {
            (Some(first), Some(middle), last) => {
                let r = match last {
                    Some(l) if can_be_jungseong(l) => combine_character(first, &format!("{middle}{l}"), ""),
                    _ => combine_character(first, middle, last.map_or("", |s| s)),
                };
                r.expect("parts of a valid syllable").to_string()
            }
            (first, None, _) => first.cloned().unwrap_or_default(),
            (None, Some(_), _) => unreachable!(),
        }
    } else {
        combine_character(&p[0], &format!("{}{}", p[1], p[2]), &p[3]).expect("parts of a valid syllable").to_string()
    };
    format!("{head}{tail}")
}
