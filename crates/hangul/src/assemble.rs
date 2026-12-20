//! es-hangul `assemble` (`src/core/assemble` and `src/_internal/hangul.ts`), step for step.

use crate::core::*;
use crate::extract::is_js_whitespace;
use crate::tables::is_syllable;
use crate::InvalidHangul;

fn is_hangul_alphabet(c: char) -> bool {
    ('\u{3131}'..='\u{3163}').contains(&c)
}

fn s(c: char) -> String {
    c.to_string()
}

fn alphabets(source: &str, next: char) -> Result<String, InvalidHangul> {
    let pair = format!("{source}{next}");
    if can_be_jungseong(&pair) {
        return Ok(combine_vowels(source, &s(next)));
    }
    if !can_be_jungseong(source) && can_be_jungseong(&s(next)) {
        return Ok(s(combine_character(source, &s(next), "")?));
    }
    Ok(pair)
}

fn link(source: char, next: char) -> Result<String, InvalidHangul> {
    let mut parts = Vec::new();
    letter_parts(source, &mut parts);
    let last = parts.last().copied().map(s).unwrap_or_default();
    Ok(format!("{}{}", remove_last_character(&s(source)), combine_character(&last, &s(next), "")?))
}

fn characters(source: char, next: char) -> Result<String, InvalidHangul> {
    let mut jamos = Vec::new();
    letter_parts(source, &mut jamos);
    let jamos: Vec<String> = jamos.into_iter().map(s).collect();
    if jamos.len() == 1 {
        return alphabets(&jamos[0], next);
    }
    let (rest, last) = (&jamos[..jamos.len() - 1], &jamos[jamos.len() - 1]);
    let secondary_last = rest.last().map_or("", |x| x.as_str());
    let next_s = s(next);
    if can_be_choseong(last) && can_be_jungseong(&next_s) {
        return link(source, next);
    }
    let cho = &rest[0];
    let last_next = format!("{last}{next}");
    if can_be_jungseong(&last_next) {
        return Ok(s(combine_character(cho, &last_next, "")?));
    }
    let second_last = format!("{secondary_last}{last}");
    if can_be_jungseong(&second_last) && can_be_jongseong(&next_s) {
        return Ok(s(combine_character(cho, &second_last, &next_s)?));
    }
    if can_be_jungseong(last) && can_be_jongseong(&next_s) {
        return Ok(s(combine_character(cho, last, &next_s)?));
    }
    // es-hangul builds this vowel from `${rest[1]}${rest[2]}`; a missing part spells
    // "undefined", which is never a vowel.
    let vowel = match (rest.get(1), rest.get(2)) {
        (Some(a), Some(b)) if can_be_jungseong(&format!("{a}{b}")) => Some(format!("{a}{b}")),
        (a, _) => a.cloned(),
    };
    if has_batchim(&s(source), Batchim::Single) && can_be_jongseong(&last_next) {
        return match vowel {
            Some(v) => Ok(s(combine_character(cho, &v, &last_next)?)),
            None => Err(InvalidHangul::characters(cho, "undefined", &last_next)),
        };
    }
    Ok(format!("{source}{next}"))
}

fn binary(source: &mut String, next: char) -> Result<(), InvalidHangul> {
    let last = source.pop().expect("never empty");
    let join = is_js_whitespace(last)
        || is_js_whitespace(next)
        || !(is_syllable(last) || is_hangul_alphabet(last))
        || !is_hangul_alphabet(next);
    if join {
        source.push(last);
        source.push(next);
    } else {
        source.push_str(&characters(last, next)?);
    }
    Ok(())
}

/// es-hangul `assemble`: joins the fragments, splits them into basic letters and builds
/// syllables again, left to right (`["아버지가", " ", "방ㅇ", "ㅔ ", "들ㅇ", "ㅓ갑니다"]` →
/// `"아버지가 방에 들어갑니다"`).
///
/// Errors where es-hangul throws: on empty input (its `reduce` has no initial value) and
/// where a step builds an impossible syllable, such as `ㅗ ㅏ ㄱ`.
///
/// ```
/// assert_eq!(stdkit_hangul::assemble(&["안녕하", "ㅅ", "ㅔ요"]).unwrap(), "안녕하세요");
/// assert!(stdkit_hangul::assemble(&[]).is_err());
/// ```
pub fn assemble(fragments: &[&str]) -> Result<String, InvalidHangul> {
    let letters = disassemble(&fragments.concat());
    let mut it = letters.chars();
    let Some(first) = it.next() else { return Err(InvalidHangul::empty()) };
    let mut out = String::from(first);
    for c in it {
        binary(&mut out, c)?;
    }
    Ok(out)
}
