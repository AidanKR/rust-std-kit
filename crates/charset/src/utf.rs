//! BOMs, UTF-8 / UTF-16 / UTF-32, ASCII, and decoding.

use crate::validity::single_table;

/// An encoding certain from the bytes alone: BOM, UTF-16/32 zero pattern, ASCII, UTF-8.
pub(crate) fn sure(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Some("utf-8-sig");
    }
    if data.starts_with(&[0xFF, 0xFE, 0, 0]) || data.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return Some("utf-32");
    }
    if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) {
        return Some("utf-16");
    }
    if let Some(e) = zero_pattern(data) {
        return Some(e);
    }
    if data.is_ascii() {
        return Some("ascii");
    }
    if std::str::from_utf8(data).is_ok() {
        return Some("utf-8");
    }
    None
}

/// UTF-16 / UTF-32 without a BOM: most of the text is ASCII, so every second (fourth) byte is 0.
fn zero_pattern(data: &[u8]) -> Option<&'static str> {
    if data.len() < 8 {
        return None;
    }
    let zeros = |k: usize, m: usize| data.iter().skip(k).step_by(m).filter(|&&b| b == 0).count() as f64 / (data.len() / m).max(1) as f64;
    if data.len().is_multiple_of(4) {
        let z: Vec<f64> = (0..4).map(|k| zeros(k, 4)).collect();
        if z[1] > 0.9 && z[2] > 0.9 && z[3] > 0.9 && decode_with(data, "utf-32-le").is_some() {
            return Some("utf-32-le");
        }
        if z[0] > 0.9 && z[1] > 0.9 && z[2] > 0.9 && decode_with(data, "utf-32-be").is_some() {
            return Some("utf-32-be");
        }
    }
    if data.len().is_multiple_of(2) {
        let (even, odd) = (zeros(0, 2), zeros(1, 2));
        if odd > 0.4 && even < 0.05 && decode_with(data, "utf-16-le").is_some() {
            return Some("utf-16-le");
        }
        if even > 0.4 && odd < 0.05 && decode_with(data, "utf-16-be").is_some() {
            return Some("utf-16-be");
        }
    }
    None
}

fn utf16(data: &[u8], le: bool) -> Option<String> {
    if !data.len().is_multiple_of(2) {
        return None;
    }
    let units = data.as_chunks::<2>().0.iter().map(|&c| if le { u16::from_le_bytes(c) } else { u16::from_be_bytes(c) });
    char::decode_utf16(units).collect::<Result<String, _>>().ok()
}

fn utf32(data: &[u8], le: bool) -> Option<String> {
    if !data.len().is_multiple_of(4) {
        return None;
    }
    data.as_chunks::<4>().0.iter().map(|&c| char::from_u32(if le { u32::from_le_bytes(c) } else { u32::from_be_bytes(c) })).collect()
}

/// Encodes `text` as `cp949` or `euc_kr`, like Python's `str.encode` (strict): `None` if
/// a character has no code there, or for any other encoding name. EUC-KR writes Hangul
/// syllables outside KS X 1001 as 8-byte make-up sequences, as Python does.
///
/// ```
/// assert_eq!(stdkit_charset::encode_with("한글", "cp949").unwrap(), b"\xc7\xd1\xb1\xdb");
/// assert_eq!(stdkit_charset::encode_with("똠", "cp949").unwrap(), b"\x8c\x63");
/// assert_eq!(stdkit_charset::encode_with("똠", "euc_kr").unwrap(), b"\xa4\xd4\xa4\xa8\xa4\xc7\xa4\xb1");
/// assert!(stdkit_charset::encode_with("é", "cp949").is_none());
/// ```
pub fn encode_with(text: &str, encoding: &str) -> Option<Vec<u8>> {
    match encoding {
        "cp949" => crate::korean::encode_cp949(text),
        "euc_kr" => crate::korean::encode_euc_kr(text),
        _ => None,
    }
}

/// Decodes `data` as `encoding` (UTF-8 / 16 / 32 with or without BOM, ASCII, the
/// single-byte encodings, `cp949` and `euc_kr`); `None` if invalid or not one of those.
///
/// ```
/// assert_eq!(stdkit_charset::decode_with(b"\xff\xfeh\x00i\x00", "utf-16").unwrap(), "hi");
/// assert_eq!(stdkit_charset::decode_with(b"\xc0", "cp1251").unwrap(), "А");
/// assert!(stdkit_charset::decode_with(b"\x81", "cp1252").is_none());
/// assert_eq!(stdkit_charset::decode_with(b"\xc7\xd1\xb1\xdb", "cp949").unwrap(), "한글");
/// ```
pub fn decode_with(data: &[u8], encoding: &str) -> Option<String> {
    match encoding {
        "ascii" => data.is_ascii().then(|| String::from_utf8_lossy(data).into_owned()),
        "utf-8" => String::from_utf8(data.to_vec()).ok(),
        "utf-8-sig" => String::from_utf8(data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data).to_vec()).ok(),
        "utf-16-le" => utf16(data, true),
        "utf-16-be" => utf16(data, false),
        "utf-16" => match data {
            [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
            [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
            _ => utf16(data, true),
        },
        "utf-32-le" => utf32(data, true),
        "utf-32-be" => utf32(data, false),
        "utf-32" => match data {
            [0, 0, 0xFE, 0xFF, rest @ ..] => utf32(rest, false),
            [0xFF, 0xFE, 0, 0, rest @ ..] => utf32(rest, true),
            _ => utf32(data, true),
        },
        "cp949" => crate::korean::cp949(data),
        "euc_kr" => crate::korean::euc_kr(data),
        e => {
            let t = single_table(e)?;
            data.iter()
                .map(|&b| if b < 0x80 { Some(b as char) } else { char::from_u32(t[(b - 0x80) as usize] as u32).filter(|_| t[(b - 0x80) as usize] != 0) })
                .collect()
        }
    }
}
