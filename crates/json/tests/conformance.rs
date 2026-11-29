//! Behaviour tests that do not need Python.

use std::collections::{BTreeMap, HashMap};

use stdkit_json::*;

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let deep = "[".repeat(100_000);
    assert_eq!(from_str(&deep).unwrap_err().kind(), &ErrorKind::DepthLimitExceeded);
    let deep_obj = r#"{"a":"#.repeat(100_000);
    assert_eq!(from_str(&deep_obj).unwrap_err().kind(), &ErrorKind::DepthLimitExceeded);
    let ok = format!("{}{}", "[".repeat(512), "]".repeat(512));
    assert!(from_str(&ok).is_ok());
    let too_deep = format!("{}{}", "[".repeat(513), "]".repeat(513));
    assert!(from_str(&too_deep).is_err());
}

#[test]
fn error_positions() {
    let e = from_str("[1,\n 2,\n x]").unwrap_err();
    assert_eq!((e.line(), e.column()), (3, 2));
    assert_eq!(e.kind(), &ErrorKind::UnexpectedChar('x'));
    let e = from_str("\"abc").unwrap_err();
    assert_eq!((e.kind(), e.column()), (&ErrorKind::UnexpectedEof, 5));
    let e = from_str("[1] 2").unwrap_err();
    assert_eq!((e.kind(), e.column()), (&ErrorKind::TrailingCharacters, 5));
    let e = from_slice(b"[1,\n\"\xC3\x28\"]").unwrap_err();
    assert_eq!((e.kind(), e.line(), e.column()), (&ErrorKind::InvalidUtf8, 2, 2));
}

#[test]
fn integers_keep_their_kind() {
    let v = from_str("[0, -0, 9223372036854775807, 9223372036854775808, 18446744073709551615, 18446744073709551616]").unwrap();
    assert_eq!(v[0].as_i64(), Some(0));
    assert_eq!(v[1].as_i64(), Some(0));
    assert_eq!(v[2].as_i64(), Some(i64::MAX));
    assert_eq!(v[3].as_u64(), Some(1 << 63));
    assert_eq!(v[4].as_u64(), Some(u64::MAX));
    assert!(!v[5].as_number().unwrap().is_integer());
    assert_eq!(to_string(&v), "[0,0,9223372036854775807,9223372036854775808,18446744073709551615,1.8446744073709552e+19]");
}

#[test]
fn map_keeps_index_consistent() {
    let mut m = Map::new();
    for i in 0..100 {
        m.insert(format!("k{i}"), i);
    }
    for i in (0..100).step_by(3) {
        assert_eq!(m.remove(&format!("k{i}")), Some(Value::from(i)));
    }
    for (k, v) in &m {
        assert_eq!(k, format!("k{}", v.as_i64().unwrap()));
        assert_eq!(m.get(k), Some(v));
    }
    m.sort_keys();
    for (k, v) in &m {
        assert_eq!(m.get(k), Some(v));
    }
    assert_eq!(m.len(), 66);
}

#[test]
fn object_equality_ignores_order() {
    assert_eq!(from_str(r#"{"a":1,"b":2}"#).unwrap(), from_str(r#"{"b":2,"a":1}"#).unwrap());
    assert_ne!(from_str(r#"{"a":1}"#).unwrap(), from_str(r#"{"a":1.0}"#).unwrap());
}

#[test]
fn typed_round_trip() {
    let mut data: BTreeMap<String, Vec<Option<f64>>> = BTreeMap::new();
    data.insert("x".into(), vec![Some(1.5), None, Some(-0.0)]);
    let text = encode(&data);
    assert_eq!(text, r#"{"x":[1.5,null,-0.0]}"#);
    let back: BTreeMap<String, Vec<Option<f64>>> = decode(&text).unwrap();
    assert_eq!(back, data);

    let h: HashMap<String, String> = decode(r#"{"a":"b"}"#).unwrap();
    assert_eq!(h["a"], "b");
    let e = decode::<Vec<u8>>("[1, 2, -1]").unwrap_err();
    assert_eq!(e.to_string(), "index 2: -1 out of range for u8");
    let e = decode::<HashMap<String, bool>>(r#"{"a": 1}"#).unwrap_err();
    assert_eq!(e.to_string(), "field \"a\": expected bool, found number");
    assert!(decode::<i32>("1.0").is_err());
    assert_eq!(decode::<f64>("1").unwrap(), 1.0);
    assert_eq!(f64::NAN.to_json(), Value::Null);
}

#[test]
fn writer_and_display() {
    let v = from_str(r#"{"a":[1,{"b":null}]}"#).unwrap();
    let mut buf = Vec::new();
    to_writer_with(&mut buf, &v, &SerializeOptions::pretty(1)).unwrap();
    assert_eq!(String::from_utf8(buf).unwrap(), "{\n \"a\": [\n  1,\n  {\n   \"b\": null\n  }\n ]\n}");
    assert_eq!(v.to_string(), r#"{"a":[1,{"b":null}]}"#);
    assert_eq!(from_str(&to_string_pretty(&v)).unwrap(), v);
}

#[test]
fn large_document_round_trips() {
    let v: Value = (0..20_000)
        .map(|i| {
            let mut m = Map::new();
            m.insert("id", i);
            m.insert("name", format!("item-{i}-é"));
            m.insert("score", f64::from(i) / 7.0);
            Value::from(m)
        })
        .collect();
    let text = to_string(&v);
    assert_eq!(from_str(&text).unwrap(), v);
}
