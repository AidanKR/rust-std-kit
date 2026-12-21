//! CP949 (Unified Hangul Code) and EUC-KR decoding with the WHATWG Encoding Standard's
//! EUC-KR index (BSD 3-Clause where incorporated in source code), which equals Python's
//! `cp949` on all 17,048 mapped byte pairs (measured).

static TABLE: &[u8] = include_bytes!("../data/euc-kr.bin");

/// The character for a lead / trail byte pair, if any.
fn pair(lead: u8, trail: u8) -> Option<char> {
    if !(0x81..=0xFE).contains(&lead) || !(0x41..=0xFE).contains(&trail) {
        return None;
    }
    let p = ((lead - 0x81) as usize * 190 + (trail - 0x41) as usize) * 2;
    let cp = u16::from_be_bytes([TABLE[p], TABLE[p + 1]]);
    if cp == 0 { None } else { char::from_u32(cp as u32) }
}

/// Python `bytes.decode("cp949")` (strict): `None` on any invalid or incomplete sequence.
pub(crate) fn cp949(data: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            out.push(pair(b, *data.get(i + 1)?)?);
            i += 2;
        }
    }
    Some(out)
}

const CHOSEONG: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const JONGSEONG: &str = "ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";

/// KS X 1001 compatibility jamo at `0xA4 c` (U+3131 + c - 0xA1).
fn jamo(c: u8) -> Option<char> {
    (0xA1..=0xD3).contains(&c).then(|| char::from_u32(0x3131 + (c - 0xA1) as u32)).flatten()
}

/// KS X 1001:1998 Annex 3 make-up sequence `A4D4 A4xx A4yy A4zz` (initial, vowel, final
/// or `D4` for none) as one Hangul syllable.
fn make_up(s: &[u8]) -> Option<char> {
    if s.len() < 8 || s[2] != 0xA4 || s[4] != 0xA4 || s[6] != 0xA4 {
        return None;
    }
    let cho = CHOSEONG.chars().position(|c| Some(c) == jamo(s[3]).filter(|_| s[3] <= 0xBE))?;
    let jung = (0xBF..=0xD3).contains(&s[5]).then(|| (s[5] - 0xBF) as usize)?;
    let jong = if s[7] == 0xD4 { 0 } else { JONGSEONG.chars().position(|c| Some(c) == jamo(s[7]).filter(|_| s[7] <= 0xBE))? + 1 };
    char::from_u32(0xAC00 + (cho * 588 + jung * 28 + jong) as u32)
}

/// Python `bytes.decode("euc_kr")` (strict): KS X 1001 pairs (both bytes 0xA1..=0xFE) and
/// the 8-byte make-up sequences; `None` otherwise.
pub(crate) fn euc_kr(data: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b < 0x80 {
            out.push(b as char);
            i += 1;
            continue;
        }
        let t = *data.get(i + 1)?;
        if !(0xA1..=0xFE).contains(&b) || !(0xA1..=0xFE).contains(&t) {
            return None;
        }
        if (b, t) == (0xA4, 0xD4) {
            out.push(make_up(&data[i..])?);
            i += 8;
        } else {
            out.push(pair(b, t)?);
            i += 2;
        }
    }
    Some(out)
}

/// Every mapped character and its byte pair, sorted by character (the table's inverse:
/// the 17,048 mapped pairs have 17,048 distinct characters, measured).
fn inverse() -> &'static [(u16, [u8; 2])] {
    static INV: std::sync::OnceLock<Vec<(u16, [u8; 2])>> = std::sync::OnceLock::new();
    INV.get_or_init(|| {
        let mut v = Vec::with_capacity(17_048);
        for lead in 0x81..=0xFEu8 {
            for trail in 0x41..=0xFEu8 {
                if let Some(c) = pair(lead, trail) {
                    v.push((c as u32 as u16, [lead, trail]));
                }
            }
        }
        v.sort_unstable();
        v
    })
}

fn bytes_of(c: char) -> Option<[u8; 2]> {
    let cp = u16::try_from(c as u32).ok()?;
    let inv = inverse();
    inv.binary_search_by_key(&cp, |e| e.0).ok().map(|i| inv[i].1)
}

/// Python `str.encode("cp949")` (strict): `None` if any character has no code.
pub(crate) fn encode_cp949(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c as u8);
        } else {
            out.extend(bytes_of(c)?);
        }
    }
    Some(out)
}

/// The make-up sequence for a syllable: `A4D4`, then the initial, vowel and final as
/// KS X 1001 compatibility jamo (`A4D4` again for no final).
fn make_up_bytes(c: char, out: &mut Vec<u8>) -> Option<()> {
    let code = (c as u32).checked_sub(0xAC00).filter(|&x| x < 11_172)?;
    let (cho, jung, jong) = (code / 588, code % 588 / 28, code % 28);
    let at = |j: char| [0xA4, 0xA1 + (j as u32 - 0x3131) as u8];
    out.extend([0xA4, 0xD4]);
    out.extend(at(CHOSEONG.chars().nth(cho as usize)?));
    out.extend([0xA4, 0xBF + jung as u8]);
    if jong == 0 {
        out.extend([0xA4, 0xD4]);
    } else {
        out.extend(at(JONGSEONG.chars().nth(jong as usize - 1)?));
    }
    Some(())
}

/// Python `str.encode("euc_kr")` (strict): KS X 1001 pairs, and for the other Hangul
/// syllables the 8-byte make-up sequence; `None` if any character has neither.
pub(crate) fn encode_euc_kr(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c as u8);
            continue;
        }
        match bytes_of(c) {
            Some([l, t]) if l >= 0xA1 && t >= 0xA1 => out.extend([l, t]),
            _ => make_up_bytes(c, &mut out)?,
        }
    }
    Some(out)
}
