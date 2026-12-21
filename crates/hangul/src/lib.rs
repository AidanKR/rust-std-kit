//! Korean Hangul utilities, ported from es-hangul 2.4.0 (Toss, MIT) with the same results.
//!
//! * Splitting and building syllables: [`disassemble`], [`disassemble_to_groups`],
//!   [`disassemble_complete_character`], [`assemble`], [`combine_character`],
//!   [`combine_vowels`], [`remove_last_character`].
//! * Inspecting: [`get_choseong`] (초성 search), [`get_jungseong`], [`get_jongseong`],
//!   [`has_batchim`], [`can_be_choseong`], [`can_be_jungseong`], [`can_be_jongseong`].
//! * Particles: [`josa`], [`josa_pick`].
//! * Numbers in words: [`number_to_hangul`], [`number_to_hangul_mixed`],
//!   [`amount_to_hangul`], [`susa`], [`seosusa`], [`days`].
//!
//! Where es-hangul throws, these return `Err` or `None`.
//!
//! ```
//! use stdkit_hangul::*;
//! assert_eq!(disassemble("값"), "ㄱㅏㅂㅅ");
//! assert_eq!(assemble(&["ㄱ", "ㅏ", "ㅂ", "ㅅ"]).unwrap(), "값");
//! assert_eq!(get_choseong("프론트엔드", false), "ㅍㄹㅌㅇㄷ");
//! assert_eq!(josa("사과", Josa::EulReul), "사과를");
//! assert_eq!(amount_to_hangul("1,200,000").unwrap(), "일백이십만");
//! ```

mod assemble;
mod core;
mod extract;
mod josa;
mod keyboard;
mod nfd;
mod number;
mod pronunciation;
mod tables;

pub use assemble::assemble;
pub use core::{
    can_be_choseong, can_be_jongseong, can_be_jungseong, combine_character, combine_vowels,
    disassemble, disassemble_complete_character, disassemble_to_groups, has_batchim, remove_last_character,
    Batchim, Syllable,
};
pub use extract::{get_choseong, get_jongseong, get_jungseong};
pub use josa::{josa, josa_pick, Josa};
pub use keyboard::{convert_hangul_to_qwerty, convert_qwerty_to_alphabet, convert_qwerty_to_hangul};
pub use pronunciation::{romanize, standardize_pronunciation};
pub use number::{amount_to_hangul, days, number_to_hangul, number_to_hangul_mixed, seosusa, susa};

/// The Unicode version of the NFD tables behind [`get_choseong`] and its siblings.
pub const UNICODE_VERSION: &str = nfd::UNICODE_VERSION;

/// What es-hangul throws for: letters that make no syllable, or nothing to assemble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidHangul {
    message: String,
}

impl InvalidHangul {
    pub(crate) fn characters(choseong: &str, jungseong: &str, jongseong: &str) -> Self {
        InvalidHangul { message: format!("Invalid hangul Characters: {choseong}, {jungseong}, {jongseong}") }
    }

    pub(crate) fn empty() -> Self {
        InvalidHangul { message: "Reduce of empty array with no initial value".into() }
    }

    /// es-hangul's error message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for InvalidHangul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for InvalidHangul {}
