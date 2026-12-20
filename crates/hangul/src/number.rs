//! es-hangul `src/number`: numbers and amounts in words, native numbers and days.

use crate::tables::*;

/// JavaScript's `Number.prototype.toString()` for a finite non-negative number, where it is
/// plain decimal. `None` where JavaScript switches to exponent form (from 1e21, and below
/// 1e-6), on which es-hangul's digit-splitting gives meaningless text.
fn js_plain(x: f64) -> Option<String> {
    if x >= 1e21 || (x != 0.0 && x < 1e-6) {
        return None;
    }
    // Rust and JavaScript both print the shortest digits that round-trip.
    Some(format!("{x}"))
}

/// es-hangul writes each nonzero digit with its unit and then drops the 일 of 일천, 일백
/// and 일십. Below 10,000 each of these can only come from a 1 in that place, so a 1 with a
/// unit is written as the unit alone.
fn up_to_thousand(n: u32, out: &mut String) {
    for (place, unit) in [(1000, "천"), (100, "백"), (10, "십"), (1, "")] {
        let d = n / place % 10;
        if d != 0 && !(d == 1 && !unit.is_empty()) {
            out.push_str(HANGUL_NUMBERS[d as usize]);
        }
        if d != 0 {
            out.push_str(unit);
        }
    }
}

/// Groups of four digits from the right, lowest first.
fn groups(int: &str) -> Vec<u32> {
    let b = int.as_bytes();
    let mut out = Vec::new();
    let mut end = b.len();
    while end > 0 {
        let start = end.saturating_sub(4);
        out.push(int[start..end].parse().expect("digits"));
        end = start;
    }
    out
}

/// es-hangul `numberToHangul`: a number in Sino-Korean words (`12345` → `"일만이천삼백사십오"`,
/// `-3.14` → `"마이너스삼점일사"`). `spacing` puts a space between the four-digit groups.
///
/// `None` for NaN (es-hangul throws) and where JavaScript prints the number in exponent
/// form, at 1e21 and above or below 1e-6 (es-hangul returns meaningless text there).
///
/// ```
/// assert_eq!(stdkit_hangul::number_to_hangul(12345.0, false).unwrap(), "일만이천삼백사십오");
/// assert_eq!(stdkit_hangul::number_to_hangul(120_000_000.0, true).unwrap(), "일억 이천만");
/// ```
pub fn number_to_hangul(input: f64, spacing: bool) -> Option<String> {
    if input.is_nan() {
        return None;
    }
    if input == f64::INFINITY {
        return Some("무한대".into());
    }
    if input == f64::NEG_INFINITY {
        return Some(if spacing { "마이너스 무한대" } else { "마이너스무한대" }.into());
    }
    if input == 0.0 {
        return Some("영".into());
    }
    let text = js_plain(input.abs())?;
    let (int, dec) = text.split_once('.').map_or((text.as_str(), None), |(a, b)| (a, Some(b)));
    let mut parts: Vec<String> = Vec::new();
    for (place, n) in groups(int).into_iter().enumerate() {
        if n != 0 {
            let mut k = String::with_capacity(32);
            up_to_thousand(n, &mut k);
            k.push_str(HANGUL_DIGITS[place]);
            parts.push(k);
        }
    }
    parts.reverse();
    let mut result = parts.join(if spacing { " " } else { "" });
    if int == "0" {
        result = "영".into();
    }
    if let Some(dec) = dec {
        result.push_str(if spacing { "점 " } else { "점" });
        for b in dec.bytes() {
            result.push_str(HANGUL_NUMBERS_FOR_DECIMAL[(b - b'0') as usize]);
        }
    }
    if input < 0.0 {
        result = format!("{}{result}", if spacing { "마이너스 " } else { "마이너스" });
    }
    Some(result)
}

/// `toLocaleString()` in Node's default locale (en-US) for 1..=9999.
fn grouped(n: u32) -> String {
    if n >= 1000 { format!("{},{:03}", n / 1000, n % 1000) } else { n.to_string() }
}

/// es-hangul `numberToHangulMixed`: digits with Korean units (`123456789` →
/// `"1억2,345만6,789"`). Four-digit groups use Node's default locale, en-US.
///
/// `None` for NaN and exponent-form numbers, as in [`number_to_hangul`].
///
/// ```
/// assert_eq!(stdkit_hangul::number_to_hangul_mixed(123_456_789.0, false).unwrap(), "1억2,345만6,789");
/// ```
pub fn number_to_hangul_mixed(input: f64, spacing: bool) -> Option<String> {
    if input.is_nan() {
        return None;
    }
    if input == f64::INFINITY {
        return Some("무한대".into());
    }
    if input == f64::NEG_INFINITY {
        return Some("-무한대".into());
    }
    if input == 0.0 {
        return Some("0".into());
    }
    let text = js_plain(input.abs())?;
    let (int, dec) = text.split_once('.').map_or((text.as_str(), None), |(a, b)| (a, Some(b)));
    let mut parts: Vec<String> = Vec::new();
    for (place, n) in groups(int).into_iter().enumerate() {
        if n > 0 {
            parts.push(format!("{}{}", grouped(n), HANGUL_DIGITS[place]));
        }
    }
    parts.reverse();
    let mut result = if int == "0" { "0".to_string() } else { parts.join(if spacing { " " } else { "" }) };
    if let Some(dec) = dec {
        result = format!("{result}.{dec}");
    }
    Some(if input < 0.0 { format!("-{result}") } else { result })
}

/// es-hangul `amountToHangul`: an amount in words, as written on cheques (`"15,000"` →
/// `"일만오천"`). Characters other than ASCII digits and `.` are ignored.
///
/// es-hangul also takes a JavaScript number; format it first. `None` past 80 integer
/// digits, where es-hangul throws.
///
/// ```
/// assert_eq!(stdkit_hangul::amount_to_hangul("15,000원").unwrap(), "일만오천");
/// assert_eq!(stdkit_hangul::amount_to_hangul("392.12").unwrap(), "삼백구십이점일이");
/// ```
pub fn amount_to_hangul(amount: &str) -> Option<String> {
    let cleaned: String = amount.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut split = cleaned.split('.');
    let raw_int = split.next().unwrap_or("");
    let raw_dec = split.next();
    let int = if raw_int != "0" { raw_int.trim_start_matches('0') } else { raw_int };
    if int.len() > HANGUL_DIGITS.len() * 4 {
        return None;
    }
    let dec = raw_dec.map(|d| d.trim_end_matches('0'));
    let b = int.as_bytes();
    let mut out = String::new();
    if int == "0" || (int.is_empty() && raw_dec.is_some_and(|d| !d.is_empty())) {
        out.push_str(HANGUL_NUMBERS_FOR_DECIMAL[0]);
    } else if !b.is_empty() {
        let mut pronounce_unit = true;
        for i in 0..b.len() - 1 {
            let place = b.len() - i - 1;
            let d = (b[i] - b'0') as usize;
            if b[i] > b'1' || place % 4 == 0 || i == 0 {
                let n = HANGUL_NUMBERS[d];
                if !n.is_empty() {
                    out.push_str(n);
                    pronounce_unit = true;
                }
            }
            if pronounce_unit && place % 4 == 0 {
                out.push_str(HANGUL_DIGITS[place / 4]);
                pronounce_unit = false;
            }
            if b[i] != b'0' {
                out.push_str(HANGUL_CARDINAL[place % 4]);
            }
        }
        out.push_str(HANGUL_NUMBERS[(b[b.len() - 1] - b'0') as usize]);
    }
    if let Some(dec) = dec.filter(|d| !d.is_empty()) {
        out.push('점');
        for c in dec.bytes() {
            out.push_str(HANGUL_NUMBERS_FOR_DECIMAL[(c - b'0') as usize]);
        }
    }
    Some(out)
}

fn native(n: u32, tens_map: &[(u32, &'static str)], ones_map: &[(u32, &'static str)]) -> String {
    let look = |m: &[(u32, &'static str)], k| m.iter().find(|(x, _)| *x == k).map_or("", |(_, w)| *w);
    format!("{}{}", look(tens_map, n / 10 * 10), look(ones_map, n % 10))
}

const SUSA: [(u32, &str); 19] = [
    (1, "하나"), (2, "둘"), (3, "셋"), (4, "넷"), (5, "다섯"), (6, "여섯"), (7, "일곱"), (8, "여덟"), (9, "아홉"),
    (10, "열"), (20, "스물"), (30, "서른"), (40, "마흔"), (50, "쉰"), (60, "예순"), (70, "일흔"), (80, "여든"),
    (90, "아흔"), (100, "백"),
];

/// es-hangul `susa`: a native Korean number, 1 to 100 (`21` → `"스물하나"`). With
/// `classifier`, the form before a counter word (`21` → `"스물한"`, as in 스물한 살).
/// `None` outside 1..=100, where es-hangul throws.
///
/// ```
/// assert_eq!(stdkit_hangul::susa(21, false).unwrap(), "스물하나");
/// assert_eq!(stdkit_hangul::susa(20, true).unwrap(), "스무");
/// ```
pub fn susa(num: u32, classifier: bool) -> Option<String> {
    if !(1..=100).contains(&num) {
        return None;
    }
    if classifier {
        if num == 20 {
            return Some("스무".into());
        }
        let ones = num % 10;
        let mut s = native(num, &SUSA, &[]);
        if ones != 0 {
            let w = [(1, "한"), (2, "두"), (3, "세"), (4, "네")].iter().find(|(k, _)| *k == ones).map(|(_, w)| *w);
            s.push_str(w.unwrap_or_else(|| SUSA.iter().find(|(k, _)| *k == ones).unwrap().1));
        }
        return Some(s);
    }
    if num == 100 {
        return Some("백".into());
    }
    Some(native(num, &SUSA, &SUSA))
}

/// es-hangul `seosusa`: an ordinal (`1` → `"첫째"`, `21` → `"스물한째"`, `100` → `"백째"`).
/// `None` for 0, where es-hangul throws. From 100 it is [`number_to_hangul`] + 째.
///
/// ```
/// assert_eq!(stdkit_hangul::seosusa(2).unwrap(), "둘째");
/// assert_eq!(stdkit_hangul::seosusa(12).unwrap(), "열두째");
/// ```
pub fn seosusa(num: u64) -> Option<String> {
    if num == 0 {
        return None;
    }
    if num <= 99 {
        let n = num as u32;
        let word = match n {
            1 => "첫".to_string(),
            2 => "둘".to_string(),
            20 => "스무".to_string(),
            _ => {
                let map: [(u32, &str); 19] = [
                    (1, "한"), (2, "두"), (3, "셋"), (4, "넷"), (5, "다섯"), (6, "여섯"), (7, "일곱"), (8, "여덟"),
                    (9, "아홉"), (10, "열"), (20, "스물"), (30, "서른"), (40, "마흔"), (50, "쉰"), (60, "예순"),
                    (70, "일흔"), (80, "여든"), (90, "아흔"), (100, "백"),
                ];
                native(n, &map, &map)
            }
        };
        return Some(format!("{word}째"));
    }
    Some(format!("{}째", number_to_hangul(num as f64, false)?))
}

/// es-hangul `days`: a number of days in native Korean, 1 to 30 (`3` → `"사흘"`, `15` →
/// `"열닷새"`). `None` outside 1..=30, where es-hangul throws.
///
/// ```
/// assert_eq!(stdkit_hangul::days(3).unwrap(), "사흘");
/// assert_eq!(stdkit_hangul::days(20).unwrap(), "스무날");
/// ```
pub fn days(num: u32) -> Option<String> {
    if !(1..=30).contains(&num) {
        return None;
    }
    const DAYS: [(u32, &str); 11] = [
        (1, "하루"), (2, "이틀"), (3, "사흘"), (4, "나흘"), (5, "닷새"), (6, "엿새"), (7, "이레"), (8, "여드레"),
        (9, "아흐레"), (10, "열"), (20, "스무"),
    ];
    match num {
        10 => Some("열흘".into()),
        20 => Some("스무날".into()),
        30 => Some("서른날".into()),
        _ => Some(native(num, &DAYS, &DAYS)),
    }
}
