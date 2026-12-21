//! Keyboard conversion: es-hangul `convertQwertyToAlphabet`, `convertQwertyToHangul`,
//! `convertHangulToQwerty` (2.4.0, src/keyboard).

use crate::{assemble, disassemble, InvalidHangul};

/// The Korean 2-set (두벌식) letter under a QWERTY key. Shifted keys give the tense
/// consonants and ㅒ, ㅖ; other shifted letters give the same jamo as unshifted.
fn qwerty_to_jamo(c: char) -> Option<char> {
    Some(match c {
        'q' => 'ㅂ',
        'Q' => 'ㅃ',
        'w' => 'ㅈ',
        'W' => 'ㅉ',
        'e' => 'ㄷ',
        'E' => 'ㄸ',
        'r' => 'ㄱ',
        'R' => 'ㄲ',
        't' => 'ㅅ',
        'T' => 'ㅆ',
        'y' | 'Y' => 'ㅛ',
        'u' | 'U' => 'ㅕ',
        'i' | 'I' => 'ㅑ',
        'o' => 'ㅐ',
        'O' => 'ㅒ',
        'p' => 'ㅔ',
        'P' => 'ㅖ',
        'a' | 'A' => 'ㅁ',
        's' | 'S' => 'ㄴ',
        'd' | 'D' => 'ㅇ',
        'f' | 'F' => 'ㄹ',
        'g' | 'G' => 'ㅎ',
        'h' | 'H' => 'ㅗ',
        'j' | 'J' => 'ㅓ',
        'k' | 'K' => 'ㅏ',
        'l' | 'L' => 'ㅣ',
        'z' | 'Z' => 'ㅋ',
        'x' | 'X' => 'ㅌ',
        'c' | 'C' => 'ㅊ',
        'v' | 'V' => 'ㅍ',
        'b' | 'B' => 'ㅠ',
        'n' | 'N' => 'ㅜ',
        'm' | 'M' => 'ㅡ',
        _ => return None,
    })
}

/// The QWERTY key for a single jamo. Compound jamo are not keys: they are split first.
fn jamo_to_qwerty(c: char) -> Option<char> {
    Some(match c {
        'ㄱ' => 'r',
        'ㄲ' => 'R',
        'ㄴ' => 's',
        'ㄷ' => 'e',
        'ㄸ' => 'E',
        'ㄹ' => 'f',
        'ㅁ' => 'a',
        'ㅂ' => 'q',
        'ㅃ' => 'Q',
        'ㅅ' => 't',
        'ㅆ' => 'T',
        'ㅇ' => 'd',
        'ㅈ' => 'w',
        'ㅉ' => 'W',
        'ㅊ' => 'c',
        'ㅋ' => 'z',
        'ㅌ' => 'x',
        'ㅍ' => 'v',
        'ㅎ' => 'g',
        'ㅏ' => 'k',
        'ㅐ' => 'o',
        'ㅑ' => 'i',
        'ㅒ' => 'O',
        'ㅓ' => 'j',
        'ㅔ' => 'p',
        'ㅕ' => 'u',
        'ㅖ' => 'P',
        'ㅗ' => 'h',
        'ㅛ' => 'y',
        'ㅜ' => 'n',
        'ㅠ' => 'b',
        'ㅡ' => 'm',
        'ㅣ' => 'l',
        _ => return None,
    })
}

/// Replaces each QWERTY key with the jamo it types on a Korean 2-set keyboard.
/// Anything that is not an ASCII letter stays as it is.
///
/// ```
/// assert_eq!(stdkit_hangul::convert_qwerty_to_alphabet("RkT"), "ㄲㅏㅆ");
/// ```
pub fn convert_qwerty_to_alphabet(word: &str) -> String {
    word.chars().map(|c| qwerty_to_jamo(c).unwrap_or(c)).collect()
}

/// What the keys would have typed with the Korean layout on: the jamo assembled into syllables.
///
/// Errors where es-hangul throws (see [`assemble`]).
///
/// ```
/// assert_eq!(stdkit_hangul::convert_qwerty_to_hangul("dkssudgktpdy").unwrap(), "안녕하세요");
/// ```
pub fn convert_qwerty_to_hangul(word: &str) -> Result<String, InvalidHangul> {
    if word.is_empty() {
        return Ok(String::new());
    }
    let alphabet = convert_qwerty_to_alphabet(word);
    let mut buf = [0u8; 4];
    let owned: Vec<String> = alphabet.chars().map(|c| c.encode_utf8(&mut buf).to_owned()).collect();
    let parts: Vec<&str> = owned.iter().map(String::as_str).collect();
    assemble(&parts)
}

/// The QWERTY keys that type this Korean text: syllables are disassembled, then each
/// jamo becomes its key. Anything else stays as it is.
///
/// ```
/// assert_eq!(stdkit_hangul::convert_hangul_to_qwerty("안녕하세요"), "dkssudgktpdy");
/// ```
pub fn convert_hangul_to_qwerty(word: &str) -> String {
    disassemble(word).chars().map(|c| jamo_to_qwerty(c).unwrap_or(c)).collect()
}
