//! es-hangul `standardizePronunciation` and `romanize` (2.4.0, src/pronunciation), step for
//! step. The rules run in es-hangul's order and keep its quirks: the vowel lists compare
//! against split vowels, so `ㅟ` (split `"ㅜㅣ"`) never matches, and rule 16 looks at the
//! phrase by syllable index in UTF-16 units.

use crate::tables::is_syllable;
use crate::{combine_character, disassemble_complete_character, InvalidHangul};

const SILENT: &str = "ㅇ";

const JAMO_NAMES: [&str; 7] = ["기역", "니은", "리을", "미음", "비읍", "시옷", "이응"];
const SPECIAL_JAMO_NAMES: [&str; 7] = ["디귿", "지읒", "치읓", "키읔", "티읕", "피읖", "히읗"];
const NL_VOWELS: [&str; 7] = ["ㅏ", "ㅐ", "ㅓ", "ㅔ", "ㅗ", "ㅜ", "ㅟ"];
const NL_NEXT_VOWELS: [&str; 7] = ["ㅑ", "ㅕ", "ㅛ", "ㅠ", "ㅣ", "ㅒ", "ㅖ"];
const NL_TO_N: [&str; 6] = ["ㄱ", "ㄴ", "ㄷ", "ㅁ", "ㅂ", "ㅇ"];
const NL_TO_L: [&str; 1] = ["ㄹ"];
const ASSIM_TO_N: [&str; 4] = ["ㅁ", "ㅇ", "ㄱ", "ㅂ"];
const NASAL_TO_NG: [&str; 5] = ["ㄱ", "ㄲ", "ㅋ", "ㄱㅅ", "ㄹㄱ"];
const NASAL_TO_N: [&str; 7] = ["ㄷ", "ㅅ", "ㅆ", "ㅈ", "ㅊ", "ㅌ", "ㅎ"];
const NASAL_TO_M: [&str; 5] = ["ㅂ", "ㅍ", "ㄹㅂ", "ㄹㅍ", "ㅂㅅ"];
const FINAL_H: [&str; 3] = ["ㅎ", "ㄴㅎ", "ㄹㅎ"];
const INITIAL_H: [&str; 7] = ["ㄱ", "ㄹㄱ", "ㄷ", "ㅂ", "ㄹㅂ", "ㅈ", "ㄴㅈ"];
const INITIAL_H_T: [&str; 4] = ["ㅅ", "ㅆ", "ㅊ", "ㅌ"];
const TENSE_FINALS: [&str; 16] =
    ["ㄱ", "ㄲ", "ㅋ", "ㄱㅅ", "ㄹㄱ", "ㄷ", "ㅅ", "ㅆ", "ㅈ", "ㅊ", "ㅌ", "ㅂ", "ㅍ", "ㄹㅂ", "ㄹㅍ", "ㅂㅅ"];
const STEM_FINALS: [&str; 6] = ["ㄴ", "ㄴㅈ", "ㅁ", "ㄹㅁ", "ㄹㅂ", "ㄹㅌ"];
const CLUSTERS: [&str; 11] = ["ㄹㅁ", "ㄱㅅ", "ㄹㄱ", "ㄹㅂ", "ㄹㅅ", "ㅂㅅ", "ㄴㅈ", "ㄴㅎ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ"];

fn special_jamo_sound(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄷ" | "ㅈ" | "ㅊ" | "ㅌ" | "ㅎ" => "ㅅ",
        "ㅋ" => "ㄱ",
        "ㅍ" => "ㅂ",
        _ => return None,
    })
}

fn palatal(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄷ" => "ㅈ",
        "ㅌ" | "ㄹㅌ" => "ㅊ",
        _ => return None,
    })
}

fn after_final_h(s: &str) -> &'static str {
    match s {
        "ㄱ" => "ㅋ",
        "ㄷ" => "ㅌ",
        "ㅈ" => "ㅊ",
        _ => "ㅆ", // ㅅ, the only other key the caller lets through
    }
}

fn before_initial_h(s: &str) -> &'static str {
    match s {
        "ㄱ" | "ㄹㄱ" => "ㅋ",
        "ㄷ" => "ㅌ",
        "ㅂ" | "ㄹㅂ" => "ㅍ",
        _ => "ㅊ", // ㅈ, ㄴㅈ
    }
}

fn representative(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄲ" | "ㅋ" | "ㄱㅅ" | "ㄹㄱ" => "ㄱ",
        "ㅅ" | "ㅆ" | "ㅈ" | "ㅊ" | "ㅌ" => "ㄷ",
        "ㅍ" | "ㅂㅅ" | "ㄹㅍ" => "ㅂ",
        "ㄴㅈ" => "ㄴ",
        "ㄹㅂ" | "ㄹㅅ" | "ㄹㅌ" => "ㄹ",
        "ㄹㅁ" => "ㅁ",
        _ => return None,
    })
}

fn tense(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄱ" => "ㄲ",
        "ㄷ" => "ㄸ",
        "ㅂ" => "ㅃ",
        "ㅅ" => "ㅆ",
        "ㅈ" => "ㅉ",
        _ => return None,
    })
}

fn cluster_simplified(s: &str) -> &'static str {
    match s {
        "ㄱㅅ" | "ㄹㄱ" => "ㄱ",
        "ㄴㅈ" | "ㄴㅎ" => "ㄴ",
        "ㄹㅁ" => "ㅁ",
        "ㅂㅅ" => "ㅂ",
        _ => "ㄹ", // ㄹㅂ, ㄹㅅ, ㄹㅌ, ㄹㅍ, ㄹㅎ
    }
}

fn exception(s: &str) -> Option<&'static str> {
    Some(match s {
        "베갯잇" => "베갠닏",
        "깻잎" => "깬닙",
        "나뭇잎" => "나문닙",
        "도리깻열" => "도리깬녈",
        "뒷윷" => "뒨뉻",
        "전역" => "저녁",
        _ => return None,
    })
}

fn has(list: &[&str], s: &str) -> bool {
    list.contains(&s)
}

/// One syllable while the rules run. The vowel never changes.
#[derive(Clone)]
struct Syl {
    cho: String,
    jung: &'static str,
    jong: String,
}

/// JavaScript `s.replace(x, "")`: drops the first `x`.
fn drop_first(s: &str, x: &str) -> String {
    s.replacen(x, "", 1)
}

fn hard_conversion(cur: &Syl, mut next: Syl) -> Syl {
    if let Some(t) = tense(&next.cho) {
        if has(&CLUSTERS, &next.jong) {
            return next;
        }
        let rule23 = has(&TENSE_FINALS, &cur.jong);
        let rule24_25 = has(&STEM_FINALS, &cur.jong) && next.cho != "ㅂ";
        if rule23 || rule24_25 {
            next.cho = t.to_string();
        }
    }
    next
}

/// Rule 16, the names of the letters. `units` is the phrase in UTF-16, `index` the
/// syllable's place among the syllables only (es-hangul indexes the phrase with it).
fn rule16(cur: &mut Syl, next: &mut Syl, units: &[u16], index: usize) {
    if cur.jong.is_empty() || next.cho != SILENT {
        return;
    }
    let combined: Option<[u16; 2]> = (index >= 1 && index < units.len()).then(|| [units[index - 1], units[index]]);
    let is = |list: &[&str]| {
        combined.is_some_and(|c| list.iter().any(|w| w.encode_utf16().eq(c.iter().copied())))
    };
    if is(&SPECIAL_JAMO_NAMES) {
        next.cho = special_jamo_sound(&cur.jong).unwrap_or("undefined").to_string();
        cur.jong.clear();
    }
    if is(&JAMO_NAMES) {
        next.cho = cur.jong.clone();
        if cur.jong != "ㅇ" {
            cur.jong.clear();
        }
    }
}

fn rule17(cur: &mut Syl, next: &mut Syl) {
    if next.jung != "ㅣ" {
        return;
    }
    if next.cho == "ㅇ"
        && let Some(p) = palatal(&cur.jong)
    {
        next.cho = p.to_string();
        cur.jong = if cur.jong == "ㄹㅌ" { "ㄹ".into() } else { String::new() };
    }
    if next.cho == "ㅎ" && cur.jong == "ㄷ" {
        next.cho = "ㅊ".into();
        cur.jong.clear();
    }
}

fn rule18(cur: &mut Syl, next: &Syl) {
    if cur.jong.is_empty() || !has(&["ㄴ", "ㅁ"], &next.cho) {
        return;
    }
    if has(&NASAL_TO_NG, &cur.jong) {
        cur.jong = "ㅇ".into();
    }
    if has(&NASAL_TO_N, &cur.jong) {
        cur.jong = "ㄴ".into();
    }
    if has(&NASAL_TO_M, &cur.jong) {
        cur.jong = "ㅁ".into();
    }
}

fn rule19(cur: &Syl, next: &mut Syl) {
    if has(&ASSIM_TO_N, &cur.jong) && next.cho == "ㄹ" {
        next.cho = "ㄴ".into();
    }
}

fn rule20(cur: &mut Syl, next: &mut Syl) {
    if cur.jong == "ㄴ" && next.cho == "ㄹ" {
        cur.jong = "ㄹ".into();
    }
    if next.cho == "ㄴ" && (cur.jong == "ㄹ" || has(&["ㄹㅎ", "ㄹㅌ"], &cur.jong)) {
        next.cho = "ㄹ".into();
    }
}

/// ㄴ/ㄹ insertion (rule 29).
fn nl_insertion(cur: &mut Syl, next: &mut Syl) {
    let applies = !cur.jong.is_empty() && next.cho == "ㅇ" && has(&NL_NEXT_VOWELS, next.jung);
    let is_i = next.cho == SILENT && next.jung == "ㅣ" && next.jong.is_empty() && !has(&CLUSTERS, &cur.jong);
    if !applies || is_i {
        return;
    }
    if has(&NL_VOWELS, cur.jung) {
        if has(&NL_TO_N, &cur.jong) {
            if cur.jong == "ㄱ" {
                cur.jong = "ㅇ".into();
            }
            next.cho = "ㄴ".into();
        }
        if has(&NL_TO_L, &cur.jong) {
            next.cho = "ㄹ".into();
        }
    } else if has(&CLUSTERS, &cur.jong) {
        cur.jong = cluster_simplified(&cur.jong).into();
    } else {
        next.cho = cur.jong.clone();
    }
}

/// Rule 12, finals with ㅎ.
fn rule12(cur: &mut Syl, next: Option<&mut Syl>) {
    if cur.jong.is_empty() {
        return;
    }
    let mut next = next;
    if has(&FINAL_H, &cur.jong) {
        match next.as_deref_mut() {
            Some(n) => {
                if has(&["ㄱ", "ㄷ", "ㅈ", "ㅅ"], &n.cho) {
                    n.cho = after_final_h(&n.cho).into();
                    cur.jong = drop_first(&cur.jong, "ㅎ");
                }
                if n.cho == "ㄴ" && has(&["ㄴㅎ", "ㄹㅎ"], &cur.jong) {
                    cur.jong = drop_first(&cur.jong, "ㅎ");
                }
                if n.cho == SILENT {
                    if has(&["ㄴㅎ", "ㄹㅎ"], &cur.jong) {
                        cur.jong = drop_first(&cur.jong, "ㅎ");
                    } else {
                        cur.jong.clear();
                    }
                } else {
                    cur.jong = drop_first(&cur.jong, "ㅎ");
                }
            }
            None => cur.jong = drop_first(&cur.jong, "ㅎ"),
        }
    }
    if let Some(n) = next
        && n.cho == "ㅎ"
    {
        if has(&INITIAL_H, &cur.jong) {
            n.cho = before_initial_h(&cur.jong).into();
            cur.jong = if cur.jong.encode_utf16().count() == 1 {
                String::new()
            } else {
                cur.jong.chars().next().map(String::from).unwrap_or_default()
            };
        } else if has(&INITIAL_H_T, &cur.jong) {
            n.cho = "ㅌ".into();
            cur.jong.clear();
        }
    }
}

/// Rules 13 and 14, a final carried over to a silent initial.
fn rule13_14(cur: &mut Syl, next: &mut Syl) {
    if cur.jong.is_empty() || next.cho != SILENT {
        return;
    }
    let units: Vec<u16> = cur.jong.encode_utf16().collect();
    let single = units.len() == 1;
    let double = units.len() == 2 && units[0] == units[1];
    if !has(&["ㅇ", ""], &cur.jong) && (single || double) {
        next.cho = std::mem::take(&mut cur.jong);
    }
    let units: Vec<u16> = cur.jong.encode_utf16().collect();
    if units.len() == 2 && units[0] != units[1] {
        let second = String::from_utf16_lossy(&units[1..2]);
        next.cho = if second == "ㅅ" { "ㅆ".into() } else { second.clone() };
        cur.jong = drop_first(&cur.jong, &second);
    }
}

/// Rules 9, 10 and 11, the representative sound of a final.
fn rule9_10_11(cur: &mut Syl, next: Option<&Syl>) {
    let at_end = !cur.jong.is_empty() && next.is_none();
    let before_sound = !cur.jong.is_empty() && next.map(|n| n.cho.as_str()) != Some(SILENT);
    if (at_end || before_sound)
        && let Some(r) = representative(&cur.jong)
    {
        cur.jong = r.into();
    }
}

fn apply_rules(cur: &Syl, next: Option<&Syl>, units: &[u16], index: usize, hard: bool) -> (Syl, Option<Syl>) {
    let mut cur = cur.clone();
    let mut next = next.cloned();
    if let Some(n) = next.take() {
        let mut n = if hard { hard_conversion(&cur, n) } else { n };
        rule16(&mut cur, &mut n, units, index);
        rule17(&mut cur, &mut n);
        rule19(&cur, &mut n);
        nl_insertion(&mut cur, &mut n);
        rule18(&mut cur, &n);
        rule20(&mut cur, &mut n);
        next = Some(n);
    }
    rule12(&mut cur, next.as_mut());
    if let Some(n) = next.as_mut() {
        rule13_14(&mut cur, n);
    }
    rule9_10_11(&mut cur, next.as_ref());
    (cur, next)
}

fn phrase(phrase: &str, hard: bool) -> Result<String, InvalidHangul> {
    let mut others: Vec<(usize, char)> = Vec::new();
    let mut syllables: Vec<Syl> = Vec::new();
    for (i, c) in phrase.chars().enumerate() {
        match disassemble_complete_character(c) {
            Some(s) => syllables.push(Syl { cho: s.choseong.into(), jung: s.jungseong, jong: s.jongseong.into() }),
            None => others.push((i, c)),
        }
    }
    let units: Vec<u16> = phrase.encode_utf16().collect();
    let mut done: Vec<Syl> = Vec::with_capacity(syllables.len());
    for i in 0..syllables.len() {
        let (cur, next) = apply_rules(&syllables[i], syllables.get(i + 1), &units, i, hard);
        if let Some(n) = next {
            syllables[i + 1] = n;
        }
        done.push(cur);
    }
    let mut out: Vec<char> = Vec::with_capacity(done.len() + others.len());
    for s in &done {
        out.push(combine_character(&s.cho, s.jung, &s.jong)?);
    }
    for (i, c) in others {
        out.insert(i.min(out.len()), c);
    }
    Ok(out.into_iter().collect())
}

/// es-hangul `standardizePronunciation`: how the text is said under the standard
/// pronunciation rules (표준 발음법) that es-hangul implements, phrase by phrase between
/// spaces. `hard_conversion` turns on tensing (된소리되기); es-hangul's default is on.
///
/// The output is es-hangul's, also where it is not the dictionary's.
/// Errors where es-hangul throws (a rule leaves letters that make no syllable).
///
/// ```
/// use stdkit_hangul::standardize_pronunciation as sp;
/// assert_eq!(sp("국물", true).unwrap(), "궁물");
/// assert_eq!(sp("같이", true).unwrap(), "가치");
/// assert_eq!(sp("맛있다", true).unwrap(), "마싣따");
/// assert_eq!(sp("맛있다", false).unwrap(), "마싣다");
/// ```
pub fn standardize_pronunciation(hangul: &str, hard_conversion: bool) -> Result<String, InvalidHangul> {
    if hangul.is_empty() {
        return Ok(String::new());
    }
    if let Some(e) = exception(hangul) {
        return Ok(e.to_string());
    }
    let parts: Result<Vec<String>, InvalidHangul> = hangul.split(' ').map(|p| phrase(p, hard_conversion)).collect();
    Ok(parts?.join(" "))
}

fn initial_roman(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄱ" => "g",
        "ㄲ" => "kk",
        "ㅋ" => "k",
        "ㄷ" => "d",
        "ㄸ" => "tt",
        "ㅌ" => "t",
        "ㅂ" => "b",
        "ㅃ" => "pp",
        "ㅍ" => "p",
        "ㅈ" => "j",
        "ㅉ" => "jj",
        "ㅊ" => "ch",
        "ㅅ" => "s",
        "ㅆ" => "ss",
        "ㅎ" => "h",
        "ㄴ" => "n",
        "ㅁ" => "m",
        "ㅇ" => "",
        "ㄹ" => "r",
        _ => return None,
    })
}

/// Romanized vowel, keyed by the split form es-hangul's syllables carry.
fn vowel_roman(split: &str) -> Option<&'static str> {
    Some(match split {
        "ㅏ" => "a",
        "ㅓ" => "eo",
        "ㅗ" => "o",
        "ㅜ" => "u",
        "ㅡ" => "eu",
        "ㅣ" => "i",
        "ㅐ" => "ae",
        "ㅔ" => "e",
        "ㅗㅣ" | "ㅚ" => "oe",
        "ㅜㅣ" | "ㅟ" => "wi",
        "ㅑ" => "ya",
        "ㅕ" => "yeo",
        "ㅛ" => "yo",
        "ㅠ" => "yu",
        "ㅒ" => "yae",
        "ㅖ" => "ye",
        "ㅗㅏ" | "ㅘ" => "wa",
        "ㅗㅐ" | "ㅙ" => "wae",
        "ㅜㅓ" | "ㅝ" => "wo",
        "ㅜㅔ" | "ㅞ" => "we",
        "ㅡㅣ" | "ㅢ" => "ui",
        _ => return None,
    })
}

fn final_roman(s: &str) -> Option<&'static str> {
    Some(match s {
        "ㄱ" => "k",
        "ㄴ" => "n",
        "ㄷ" => "t",
        "ㄹ" => "l",
        "ㅁ" => "m",
        "ㅂ" => "p",
        "ㅇ" => "ng",
        "" => "",
        _ => return None,
    })
}

/// es-hangul `romanize`: the Revised Romanization of Korean (국어의 로마자 표기법) of the
/// text's standard pronunciation without tensing. Anything that is not Hangul stays.
///
/// A final that es-hangul has no letters for comes out as `undefined`, as in es-hangul.
/// Errors where [`standardize_pronunciation`] does.
///
/// ```
/// use stdkit_hangul::romanize;
/// assert_eq!(romanize("신라").unwrap(), "silla");
/// assert_eq!(romanize("국물").unwrap(), "gungmul");
/// assert_eq!(romanize("1월").unwrap(), "1wol");
/// ```
pub fn romanize(hangul: &str) -> Result<String, InvalidHangul> {
    let changed = standardize_pronunciation(hangul, false)?;
    let chars: Vec<char> = changed.chars().collect();
    let mut out = String::with_capacity(changed.len() * 2);
    let mut buf = [0u8; 4];
    for (i, &c) in chars.iter().enumerate() {
        if let Some(s) = disassemble_complete_character(c) {
            let mut cho = initial_roman(s.choseong).unwrap_or("undefined");
            if s.choseong == "ㄹ"
                && i > 0
                && is_syllable(chars[i - 1])
                && disassemble_complete_character(chars[i - 1]).map(|p| p.jongseong) == Some("ㄹ")
            {
                cho = "l";
            }
            out.push_str(cho);
            out.push_str(vowel_roman(s.jungseong).unwrap_or("undefined"));
            out.push_str(final_roman(s.jongseong).unwrap_or("undefined"));
            continue;
        }
        let one = c.encode_utf8(&mut buf);
        if ('\u{314F}'..='\u{3163}').contains(&c)
            && let Some(v) = vowel_roman(one)
        {
            out.push_str(v);
            continue;
        }
        match initial_roman(one) {
            Some(r) if crate::can_be_choseong(one) => out.push_str(r),
            _ => out.push(c),
        }
    }
    Ok(out)
}
