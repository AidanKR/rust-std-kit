//! The constants of es-hangul 2.4.0 (`src/_internal/constants.ts`), in its order.

pub(crate) const SYLLABLE_START: u32 = 0xAC00;
pub(crate) const SYLLABLE_END: u32 = 0xD7A3;

/// Initial consonants, in Unicode order.
pub(crate) const CHOSEONGS: [&str; 19] =
    ["ㄱ", "ㄲ", "ㄴ", "ㄷ", "ㄸ", "ㄹ", "ㅁ", "ㅂ", "ㅃ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅉ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ"];

/// Vowels as one letter (`DISASSEMBLED_VOWELS_BY_VOWEL` keys).
pub(crate) const JUNGSEONG_KEYS: [&str; 21] = [
    "ㅏ", "ㅐ", "ㅑ", "ㅒ", "ㅓ", "ㅔ", "ㅕ", "ㅖ", "ㅗ", "ㅘ", "ㅙ", "ㅚ", "ㅛ", "ㅜ", "ㅝ", "ㅞ", "ㅟ", "ㅠ", "ㅡ", "ㅢ", "ㅣ",
];

/// Vowels split into basic letters (`JUNGSEONGS`, the same map's values).
pub(crate) const JUNGSEONGS: [&str; 21] = [
    "ㅏ", "ㅐ", "ㅑ", "ㅒ", "ㅓ", "ㅔ", "ㅕ", "ㅖ", "ㅗ", "ㅗㅏ", "ㅗㅐ", "ㅗㅣ", "ㅛ", "ㅜ", "ㅜㅓ", "ㅜㅔ", "ㅜㅣ", "ㅠ",
    "ㅡ", "ㅡㅣ", "ㅣ",
];

/// Final consonants split into basic letters, index 0 = none (`JONGSEONGS`).
pub(crate) const JONGSEONGS: [&str; 28] = [
    "", "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ", "ㅁ",
    "ㅂ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ",
];

/// Final consonants as one letter (`JONGSEONGS_COMPOSITE`).
pub(crate) const JONGSEONG_KEYS: [&str; 27] = [
    "ㄱ", "ㄲ", "ㄳ", "ㄴ", "ㄵ", "ㄶ", "ㄷ", "ㄹ", "ㄺ", "ㄻ", "ㄼ", "ㄽ", "ㄾ", "ㄿ", "ㅀ", "ㅁ", "ㅂ", "ㅄ", "ㅅ", "ㅆ",
    "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ",
];

/// `DISASSEMBLED_CONSONANTS_BY_CONSONANT` for U+3131 ㄱ ..= U+314E ㅎ.
pub(crate) const CONSONANT_PARTS: [&str; 30] = [
    "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄸ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ", "ㅁ",
    "ㅂ", "ㅃ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅉ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ",
];

/// Large-number units, one per four digits (`HANGUL_DIGITS`).
pub(crate) const HANGUL_DIGITS: [&str; 20] = [
    "", "만", "억", "조", "경", "해", "자", "양", "구", "간", "정", "재", "극", "항하사", "아승기", "나유타", "불가사의",
    "무량대수", "겁", "업",
];
pub(crate) const HANGUL_NUMBERS: [&str; 10] = ["", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"];
pub(crate) const HANGUL_NUMBERS_FOR_DECIMAL: [&str; 10] = ["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"];
pub(crate) const HANGUL_CARDINAL: [&str; 4] = ["", "십", "백", "천"];

/// Korean names of A..=Z (`ALPHABET_TO_KOREAN`).
pub(crate) const ALPHABET_TO_KOREAN: [&str; 26] = [
    "에이", "비", "씨", "디", "이", "에프", "지", "에이치", "아이", "제이", "케이", "엘", "엠", "엔", "오", "피", "큐", "알",
    "에스", "티", "유", "브이", "더블유", "엑스", "와이", "지",
];

pub(crate) fn is_syllable(c: char) -> bool {
    (SYLLABLE_START..=SYLLABLE_END).contains(&(c as u32))
}
