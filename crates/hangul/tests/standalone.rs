//! Checks that run without es-hangul. The full comparison is `tests/compare_tools.rs`
//! (left out of the published crate).

use stdkit_hangul::*;

#[test]
fn every_syllable_round_trips() {
    for c in '\u{AC00}'..='\u{D7A3}' {
        let s = c.to_string();
        let d = disassemble(&s);
        assert_eq!(assemble(&[&d]).unwrap(), s, "{s}");
        let p = disassemble_complete_character(c).unwrap();
        let composed = combine_character(p.choseong, p.jungseong, p.jongseong).unwrap();
        assert_eq!(composed, c);
        assert_eq!(get_choseong(&s, false), p.choseong);
    }
}

#[test]
fn examples_from_es_hangul_docs() {
    // Values measured on es-hangul 2.4.0 (Node 26), 2026-12-20.
    assert_eq!(disassemble("값이 비싸다"), "ㄱㅏㅂㅅㅇㅣ ㅂㅣㅆㅏㄷㅏ");
    assert_eq!(assemble(&["아버지가", " ", "방ㅇ", "ㅔ ", "들ㅇ", "ㅓ갑니다"]).unwrap(), "아버지가 방에 들어갑니다");
    assert_eq!(remove_last_character("전화날"), "전화나");
    assert_eq!(get_choseong("띄어 쓰기", false), "ㄸㅇ ㅆㄱ");
    assert_eq!(get_choseong("네이버123", true), "ㄴㅇㅂ123");
    assert_eq!(josa("URL", Josa::EulReul), "URL을");
    assert_eq!(josa_pick("길", Josa::EuroRo), "로");
    assert_eq!(number_to_hangul(12345.0, false).unwrap(), "일만이천삼백사십오");
    assert_eq!(number_to_hangul(120_000_000.0, true).unwrap(), "일억 이천만");
    assert_eq!(number_to_hangul_mixed(123_456_789.0, false).unwrap(), "1억2,345만6,789");
    assert_eq!(amount_to_hangul("1,200,000").unwrap(), "일백이십만");
    assert_eq!(seosusa(12).unwrap(), "열두째");
    assert_eq!(days(20).unwrap(), "스무날");
}

#[test]
fn errors_where_es_hangul_throws() {
    assert!(assemble(&[]).is_err());
    assert_eq!(assemble(&["ㅗ", "ㅏ", "ㄱ"]).unwrap_err().message(), "Invalid hangul Characters: ㅗ, ㅗㅏ, ㄱ");
    assert!(combine_character("ㅏ", "ㅏ", "").is_err());
    assert!(number_to_hangul(f64::NAN, false).is_none());
    assert!(number_to_hangul(1e21, false).is_none());
    assert!(susa(0, false).is_none() && susa(101, true).is_none());
    assert!(seosusa(0).is_none());
    assert!(days(31).is_none());
    assert!(amount_to_hangul(&"9".repeat(81)).is_none());
}

/// Keyboard and pronunciation, values measured from es-hangul 2.4.0 on 2026-12-21.
#[test]
fn keyboard_and_pronunciation_examples() {
    use stdkit_hangul::*;
    assert_eq!(convert_qwerty_to_hangul("dkssudgktpdy").unwrap(), "안녕하세요");
    assert_eq!(convert_hangul_to_qwerty("안녕하세요"), "dkssudgktpdy");
    assert_eq!(convert_qwerty_to_alphabet("RkT"), "ㄲㅏㅆ");
    for (w, said, roman) in [
        ("신라", "실라", "silla"),
        ("국물", "궁물", "gungmul"),
        ("같이", "가치", "gachi"),
        ("좋다", "조타", "jota"),
        ("홀이", "호리", "hori"),
        ("값어치", "갑써치", "gapsseochi"),
        ("밟다", "발따", "balda"),
        ("맛있다", "마싣따", "masitda"),
        ("솜이불", "소미불", "somibul"),
        ("옷 입다", "옫 입따", "ot ipda"),
        ("1월", "1월", "1wol"),
    ] {
        assert_eq!(standardize_pronunciation(w, true).unwrap(), said, "{w}");
        assert_eq!(romanize(w).unwrap(), roman, "{w}");
    }
    assert_eq!(standardize_pronunciation("깻잎", true).unwrap(), "깬닙");
    assert_eq!(standardize_pronunciation("", true).unwrap(), "");
}
