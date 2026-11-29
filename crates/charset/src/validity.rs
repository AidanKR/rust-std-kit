//! Whether bytes can be in an encoding: single-byte encodings by their undefined bytes,
//! CJK encodings by lead/trail byte structure (unassigned codes in valid ranges pass).

use crate::tables::SINGLE;

pub(crate) fn single_table(encoding: &str) -> Option<&'static [u16; 128]> {
    SINGLE.iter().find(|(n, _)| *n == encoding).map(|(_, t)| t)
}

pub(crate) fn single_ok(t: &[u16; 128], data: &[u8]) -> bool {
    data.iter().all(|&b| b < 0x80 || t[(b - 0x80) as usize] != 0)
}

/// Two-byte structure; `Some(bytes in multi-byte characters)` if valid.
fn pairs(data: &[u8], single: impl Fn(u8) -> bool, lead: impl Fn(u8) -> bool, trail: impl Fn(u8) -> bool) -> Option<usize> {
    let (mut i, mut mb) = (0, 0);
    while i < data.len() {
        let b = data[i];
        if single(b) {
            i += 1;
        } else if lead(b) && data.get(i + 1).is_some_and(|&t| trail(t)) {
            i += 2;
            mb += 2;
        } else if lead(b) && i + 1 == data.len() {
            // a sample may end in the middle of a character
            i += 1;
        } else {
            return None;
        }
    }
    Some(mb)
}

/// Structural validity of a CJK encoding: `Some(coverage)`, the share of non-ASCII bytes
/// that are in multi-byte characters (chardet's `compute_multibyte_byte_coverage`).
pub(crate) fn cjk_coverage(encoding: &str, data: &[u8]) -> Option<f64> {
    let high = data.iter().filter(|&&b| b >= 0x80).count();
    let mb = cjk_mb_bytes(encoding, data)?;
    Some(if high == 0 { 0.0 } else { mb as f64 / high as f64 })
}

fn cjk_mb_bytes(encoding: &str, data: &[u8]) -> Option<usize> {
    let ascii = |b: u8| b < 0x80;
    match encoding {
        "cp932" => pairs(data, |b| ascii(b) || (0xA1..=0xDF).contains(&b), |b| (0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b), |t| (0x40..=0x7E).contains(&t) || (0x80..=0xFC).contains(&t)),
        "euc_jp" => {
            let (mut i, mut mb) = (0, 0);
            while i < data.len() {
                let b = data[i];
                let need = match b {
                    0x00..=0x7F => 1,
                    0x8E => 2,
                    0x8F => 3,
                    0xA1..=0xFE => 2,
                    _ => return None,
                };
                if i + need > data.len() {
                    return Some(mb);
                }
                let tail = &data[i + 1..i + need];
                let ok = match b {
                    0x8E => (0xA1..=0xDF).contains(&tail[0]),
                    _ => tail.iter().all(|t| (0xA1..=0xFE).contains(t)),
                };
                if need > 1 && !ok {
                    return None;
                }
                if need > 1 {
                    mb += need;
                }
                i += need;
            }
            Some(mb)
        }
        "gb18030" => {
            let (mut i, mut mb) = (0, 0);
            while i < data.len() {
                let b = data[i];
                if b < 0x80 {
                    i += 1;
                } else if (0x81..=0xFE).contains(&b) {
                    match data.get(i + 1) {
                        None => return Some(mb),
                        Some(&t) if (0x40..=0x7E).contains(&t) || (0x80..=0xFE).contains(&t) => {
                            i += 2;
                            mb += 2;
                        }
                        Some(&t) if (0x30..=0x39).contains(&t) => {
                            let (Some(&c), Some(&d)) = (data.get(i + 2), data.get(i + 3)) else { return Some(mb) };
                            if !((0x81..=0xFE).contains(&c) && (0x30..=0x39).contains(&d)) {
                                return None;
                            }
                            i += 4;
                            mb += 4;
                        }
                        _ => return None,
                    }
                } else {
                    return None;
                }
            }
            Some(mb)
        }
        "cp950" => pairs(data, ascii, |b| (0x81..=0xFE).contains(&b), |t| (0x40..=0x7E).contains(&t) || (0xA1..=0xFE).contains(&t)),
        "cp949" => pairs(data, ascii, |b| (0x81..=0xFE).contains(&b), |t| (0x41..=0x5A).contains(&t) || (0x61..=0x7A).contains(&t) || (0x81..=0xFE).contains(&t)),
        "euc_kr" => pairs(data, ascii, |b| (0xA1..=0xFE).contains(&b), |t| (0xA1..=0xFE).contains(&t)),
        _ => None,
    }
}
