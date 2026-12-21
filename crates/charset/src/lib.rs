//! # stdkit-charset
//!
//! Guesses the character encoding of bytes, with only the Rust standard library (Python
//! `chardet`, `charset-normalizer`; npm `jschardet`), and decodes the UTF and single-byte ones.
//!
//! Order: byte-order mark, UTF-16 / UTF-32 by zero-byte pattern, ASCII, valid UTF-8; then every
//! legacy encoding the bytes are valid in is scored with chardet 7.7.0's byte-bigram language
//! models and the best is returned. Names are Python codec names.
//!
//! ```
//! let bytes = b"Za\xbf\xf3\xb3\xe6 g\xea\xb6l\xb1 ja\xbc\xf1, za\xbf\xf3\xb3\xe6 g\xea\xb6l\xb1 ja\xbc\xf1"; // Polish, ISO-8859-2
//! let d = stdkit_charset::detect(bytes);
//! assert_eq!(d.encoding, "iso8859-2");
//! assert_eq!(stdkit_charset::decode(bytes).unwrap().0, "Zażółć gęślą jaźń, zażółć gęślą jaźń");
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod korean;
mod models;
mod tables;
mod utf;
mod validity;

pub use utf::{decode_with, encode_with};

use models::{models, Profile};
use validity::{cjk_coverage, single_ok, single_table};

/// A guess.
///
/// ```
/// let d = stdkit_charset::detect("plain text".as_bytes());
/// assert_eq!((d.encoding, d.language), ("ascii", None));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    /// Python codec name (`utf-8`, `cp1252`, `koi8-r`, `cp932`, `euc_jp`, `gb18030`, `big5`, `cp949`, ...).
    pub encoding: &'static str,
    /// 1.0 for BOM / ASCII / valid UTF-8; otherwise the model's cosine score (0–1).
    pub confidence: f64,
    /// Language of the best model, when one was scored (`ru`, `ja`, ...).
    pub language: Option<&'static str>,
}

/// Encodings scored, in tie-break order (earlier wins an equal score).
pub(crate) const CANDIDATES: &[&str] = &[
    "cp1252", "iso8859-1", "iso8859-15", "cp1250", "iso8859-2", "cp1251", "koi8-r", "koi8-u", "iso8859-5", "cp866", "mac-cyrillic", "cp1253",
    "iso8859-7", "cp1254", "iso8859-9", "cp1255", "iso8859-8", "cp1256", "iso8859-6", "cp874", "tis-620", "cp1257", "iso8859-13", "mac-roman",
    "cp932", "euc_jp", "gb18030", "cp950", "cp949", "euc_kr",
];

/// Legacy desktop encodings: chosen only when they beat every other candidate by
/// [`RARE_MARGIN`] (otherwise their models win short, lower-case-only samples by chance).
const RARE: &[&str] = &["mac-cyrillic", "mac-roman", "cp866"];
const RARE_MARGIN: f64 = 1.1;

/// The chardet model name for each CJK encoding (the others use their own name).
fn model_name(enc: &str) -> &str {
    match enc {
        "euc_jp" => "euc_jis_2004",
        "cp950" => "big5hkscs",
        e => e,
    }
}

/// Encodings for the same script that differ in a few bytes.
const SIBLINGS: &[(&str, &str)] = &[
    ("koi8-r", "koi8-u"),
    ("cp1253", "iso8859-7"),
    ("cp1252", "iso8859-15"),
    ("iso8859-1", "iso8859-15"),
    ("cp1250", "iso8859-2"),
    ("cp1257", "iso8859-13"),
    ("cp1254", "iso8859-9"),
    ("cp1255", "iso8859-8"),
    ("cp1256", "iso8859-6"),
    ("cp874", "tis-620"),
];

/// Between the best and its sibling encoding (if that scored at least half as well), the
/// bytes in `data` they read differently decide: the one reading fewer of them as C1
/// control chars, then more of them as letters, wins (KOI8-U `і` is a box-drawing char in
/// KOI8-R; Windows-1250 `„` is a control char in ISO-8859-2).
fn prefer_letters(data: &[u8], best: (&'static str, f64, &'static str), scored: &[(&'static str, f64, &'static str)]) -> (&'static str, f64, &'static str) {
    let Some(tb) = single_table(best.0) else { return best };
    // (C1 control chars, letters) among the bytes the two tables read differently
    let reading = |t: &[u16; 128], other: &[u16; 128]| {
        let differ = data.iter().filter(|&&b| b >= 0x80 && t[(b - 0x80) as usize] != other[(b - 0x80) as usize]).map(|&b| t[(b - 0x80) as usize]);
        differ.fold((0usize, 0usize), |(c1, l), u| {
            let ch = char::from_u32(u as u32);
            ((0x80..=0x9F).contains(&u) as usize + c1, ch.is_some_and(char::is_alphabetic) as usize + l)
        })
    };
    let mut pick = best;
    let mut pick_table = tb;
    for &c in scored {
        let Some(tc) = single_table(c.0) else { continue };
        let sibling = SIBLINGS.iter().any(|&(a, b)| (a, b) == (best.0, c.0) || (b, a) == (best.0, c.0));
        if !sibling || c.1 < best.1 * 0.5 {
            continue;
        }
        // fewer C1 controls first (text rarely has them), then more letters
        let (c_new, l_new) = reading(tc, pick_table);
        let (c_old, l_old) = reading(pick_table, tc);
        if c_new < c_old || (c_new == c_old && l_new > l_old) {
            pick = c;
            pick_table = tc;
        }
    }
    pick
}

/// Every lead byte in Big5's own range (0xA1..=0xF9): then the answer is `big5` (it decoded
/// 160 of 160 measured Traditional Chinese samples back, `cp950` 159), else `cp950`.
fn big5_leads(data: &[u8]) -> bool {
    let mut i = 0;
    while i < data.len() {
        if data[i] < 0x80 {
            i += 1;
            continue;
        }
        if !(0xA1..=0xF9).contains(&data[i]) {
            return false;
        }
        i += 2;
    }
    true
}

/// Bytes scored at most (as chardet).
const MAX_SCORED: usize = 16384;

/// Guesses the encoding of `data`.
///
/// ```
/// let utf8 = "한글 텍스트".as_bytes();
/// assert_eq!(stdkit_charset::detect(utf8).encoding, "utf-8");
/// let koi8 = b"\xf0\xd2\xc9\xd7\xc5\xd4, \xcb\xc1\xcb \xc4\xc5\xcc\xc1? \xfc\xd4\xcf \xd0\xd2\xcf\xd7\xc5\xd2\xcb\xc1."; // "Привет, как дела? Это проверка."
/// assert_eq!(stdkit_charset::detect(koi8).encoding, "koi8-r");
/// ```
pub fn detect(data: &[u8]) -> Detection {
    if let Some(e) = utf::sure(data) {
        return Detection { encoding: e, confidence: 1.0, language: None };
    }
    let sample = &data[..data.len().min(MAX_SCORED)];
    let profile = Profile::new(sample);
    // (encoding, score, language) per candidate: its best language model
    let mut scored: Vec<(&'static str, f64, &'static str)> = Vec::new();
    if !profile.is_empty() {
        for &enc in CANDIDATES {
            // CJK: chardet's boost when nearly all high bytes form multi-byte characters
            let factor = match single_table(enc) {
                Some(t) if single_ok(t, data) => 1.0,
                Some(_) => continue,
                None => match cjk_coverage(enc, data) {
                    Some(c) if c >= 0.95 => 1.0 + c,
                    Some(c) if c >= 0.35 => 1.0,
                    _ => continue,
                },
            };
            let name = model_name(enc);
            let best = models().iter().filter(|m| m.encoding == name).map(|m| (profile.score(m) * factor, m.language)).fold(None, |b: Option<(f64, &str)>, x| if b.is_none_or(|b| x.0 > b.0) { Some(x) } else { b });
            if let Some((s, lang)) = best {
                scored.push((enc, s, lang));
            }
        }
    }
    let top_common = scored.iter().filter(|c| !RARE.contains(&c.0)).fold(None, |b: Option<(&str, f64, &str)>, x| if b.is_none_or(|b| x.1 > b.1) { Some(*x) } else { b });
    let top_rare = scored.iter().filter(|c| RARE.contains(&c.0)).fold(None, |b: Option<(&str, f64, &str)>, x| if b.is_none_or(|b| x.1 > b.1) { Some(*x) } else { b });
    let mut best = match (top_common, top_rare) {
        (Some(c), Some(r)) => Some(if r.1 > c.1 * RARE_MARGIN { r } else { c }),
        (c, r) => c.or(r),
    };
    if let Some(b) = best {
        best = Some(prefer_letters(data, b, &scored));
    }
    match best {
        Some((encoding, confidence, language)) if confidence > 0.0 => {
            let encoding = if encoding == "cp950" && big5_leads(data) { "big5" } else { encoding };
            Detection { encoding, confidence: confidence.min(1.0), language: Some(language) }
        }
        // nothing fits: bytes as Latin-1 keep every value
        _ => Detection { encoding: "iso8859-1", confidence: 0.0, language: None },
    }
}

/// Detects and decodes: the text and the encoding, when it is one this crate decodes (UTF,
/// single-byte, CP949 / EUC-KR); `None` for the other CJK encodings (use the name with
/// another decoder).
///
/// ```
/// let bytes = b"Le caf\xe9 cr\xe8me est tr\xe8s appr\xe9ci\xe9 \xe0 Paris, m\xeame en \xe9t\xe9.";
/// let (text, enc) = stdkit_charset::decode(bytes).unwrap();
/// assert_eq!((text.as_str(), enc), ("Le café crème est très apprécié à Paris, même en été.", "cp1252"));
/// // very short inputs are a guess: 10 bytes of this give Windows-1253 here and in chardet
/// assert_eq!(stdkit_charset::detect(b"caf\xe9 cr\xe8me").encoding, "cp1253");
/// ```
pub fn decode(data: &[u8]) -> Option<(String, &'static str)> {
    let d = detect(data);
    decode_with(data, d.encoding).map(|t| (t, d.encoding))
}
