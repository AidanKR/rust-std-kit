//! Hangul syllables to jamo, so that a one-jamo typo costs one character, not a whole syllable.

const INITIAL: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
const MEDIAL: [char; 21] = ['ㅏ', 'ㅐ', 'ㅑ', 'ㅒ', 'ㅓ', 'ㅔ', 'ㅕ', 'ㅖ', 'ㅗ', 'ㅘ', 'ㅙ', 'ㅚ', 'ㅛ', 'ㅜ', 'ㅝ', 'ㅞ', 'ㅟ', 'ㅠ', 'ㅡ', 'ㅢ', 'ㅣ'];
const FINAL: [char; 27] = [
    'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ', 'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

/// Splits each precomposed Hangul syllable (U+AC00–U+D7A3) into its initial, medial
/// and optional final jamo (Hangul Compatibility Jamo); every other character is kept.
///
/// Scores on the result treat a one-jamo typo as one edit. Call it on both strings
/// before any scorer; it is not part of rapidfuzz, so the scorers stay rapidfuzz-equal.
///
/// ```
/// assert_eq!(stdkit_fuzzy::jamo("세션"), "ㅅㅔㅅㅕㄴ");
/// assert_eq!(stdkit_fuzzy::jamo("값 ok"), "ㄱㅏㅄ ok");
/// let before = stdkit_fuzzy::partial_ratio("세숀", "세션");
/// let after = stdkit_fuzzy::partial_ratio(&stdkit_fuzzy::jamo("세숀"), &stdkit_fuzzy::jamo("세션"));
/// assert!(after > before);
/// ```
pub fn jamo(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for c in s.chars() {
        let code = c as u32;
        if (0xAC00..=0xD7A3).contains(&code) {
            let i = (code - 0xAC00) as usize;
            out.push(INITIAL[i / 588]);
            out.push(MEDIAL[i % 588 / 28]);
            if !i.is_multiple_of(28) {
                out.push(FINAL[i % 28 - 1]);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::jamo;

    #[test]
    fn every_syllable_round_trips_by_count() {
        // 11,172 syllables: 19 x 21 x 28; with a final consonant 3 jamo, without 2.
        let (mut two, mut three) = (0, 0);
        for code in 0xAC00u32..=0xD7A3 {
            let n = jamo(&char::from_u32(code).unwrap().to_string()).chars().count();
            if n == 2 { two += 1 } else if n == 3 { three += 1 }
        }
        assert_eq!((two, three), (19 * 21, 19 * 21 * 27));
        assert_eq!(jamo("힣"), "ㅎㅣㅎ");
        assert_eq!(jamo("가"), "ㄱㅏ");
        assert_eq!(jamo("ㄱa1"), "ㄱa1");
    }
}
