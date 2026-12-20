//! es-hangul `josa` and `josa.pick`.

use crate::core::{disassemble_complete_character, has_batchim, Batchim};
use crate::tables::ALPHABET_TO_KOREAN;

/// The 14 particle pairs es-hangul supports (its `JosaOption`), written after a final
/// consonant / after a vowel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Josa {
    /// 이/가
    IGa,
    /// 을/를
    EulReul,
    /// 은/는
    EunNeun,
    /// 으로/로
    EuroRo,
    /// 와/과 (와 after a vowel, 과 after a consonant)
    WaGwa,
    /// 이나/나
    INaNa,
    /// 이란/란
    IranRan,
    /// 아/야
    AYa,
    /// 이랑/랑
    IrangRang,
    /// 이에요/예요
    IeyoYeyo,
    /// 으로서/로서
    EuroseoRoseo,
    /// 으로써/로써
    EurosseoRosseo,
    /// 으로부터/로부터
    EurobuteoRobuteo,
    /// 이라/라
    IraRa,
}

impl Josa {
    /// Every pair, in es-hangul's order.
    pub const ALL: [Josa; 14] = [
        Josa::IGa,
        Josa::EulReul,
        Josa::EunNeun,
        Josa::EuroRo,
        Josa::WaGwa,
        Josa::INaNa,
        Josa::IranRan,
        Josa::AYa,
        Josa::IrangRang,
        Josa::IeyoYeyo,
        Josa::EuroseoRoseo,
        Josa::EurosseoRosseo,
        Josa::EurobuteoRobuteo,
        Josa::IraRa,
    ];

    /// The option as es-hangul writes it, such as `"이/가"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Josa::IGa => "이/가",
            Josa::EulReul => "을/를",
            Josa::EunNeun => "은/는",
            Josa::EuroRo => "으로/로",
            Josa::WaGwa => "와/과",
            Josa::INaNa => "이나/나",
            Josa::IranRan => "이란/란",
            Josa::AYa => "아/야",
            Josa::IrangRang => "이랑/랑",
            Josa::IeyoYeyo => "이에요/예요",
            Josa::EuroseoRoseo => "으로서/로서",
            Josa::EurosseoRosseo => "으로써/로써",
            Josa::EurobuteoRobuteo => "으로부터/로부터",
            Josa::IraRa => "이라/라",
        }
    }

    /// The pair for an es-hangul option string, such as `"을/를"`.
    pub fn from_option(s: &str) -> Option<Josa> {
        Josa::ALL.into_iter().find(|j| j.as_str() == s)
    }

    fn parts(self) -> (&'static str, &'static str) {
        self.as_str().split_once('/').expect("every option has a slash")
    }

    fn is_ro(self) -> bool {
        matches!(self, Josa::EuroRo | Josa::EuroseoRoseo | Josa::EurosseoRosseo | Josa::EurobuteoRobuteo)
    }
}

/// es-hangul `josa.pick`: the particle that fits after `word`. After a final ㄹ the 으로
/// family takes the short form (`"길"` → `"로"`), and `와/과` is the other way round.
///
/// ```
/// use stdkit_hangul::{josa_pick, Josa};
/// assert_eq!(josa_pick("사과", Josa::EulReul), "를");
/// assert_eq!(josa_pick("길", Josa::EuroRo), "로");
/// assert_eq!(josa_pick("책", Josa::WaGwa), "과");
/// ```
pub fn josa_pick(word: &str, josa: Josa) -> &'static str {
    let (after_consonant, after_vowel) = josa.parts();
    if word.is_empty() {
        return after_consonant;
    }
    let has = has_batchim(word, Batchim::Any);
    let mut consonant = has;
    let rieul = has
        && word.chars().next_back().and_then(disassemble_complete_character).is_some_and(|s| s.jongseong == "ㄹ");
    if josa == Josa::WaGwa || (has && rieul && josa.is_ro()) {
        consonant = !consonant;
    }
    if consonant { after_consonant } else { after_vowel }
}

/// es-hangul `josa`: `word` followed by the particle that fits. A word of capital letters
/// A–Z is read by its last letter's Korean name (`"URL"` → 엘 → `"URL을"`).
///
/// ```
/// use stdkit_hangul::{josa, Josa};
/// assert_eq!(josa("샴푸", Josa::IGa), "샴푸가");
/// assert_eq!(josa("URL", Josa::EulReul), "URL을");
/// ```
pub fn josa(word: &str, josa: Josa) -> String {
    if word.is_empty() {
        return String::new();
    }
    if word.bytes().all(|b| b.is_ascii_uppercase()) {
        let last = word.as_bytes()[word.len() - 1];
        return format!("{word}{}", josa_pick(ALPHABET_TO_KOREAN[(last - b'A') as usize], josa));
    }
    format!("{word}{}", josa_pick(word, josa))
}
