//! Loader behaviour that does not need external references.

use stdkit_yaml::{load, load_all, load_all_with, LoadOptions, Yaml};

#[test]
fn aliases_copy_the_anchored_node() {
    let y = load("base: &b {x: 1, y: [2]}\ncopy: *b\n").unwrap();
    assert_eq!(y["copy"], y["base"]);
    assert_eq!(y["copy"]["y"][0].as_i64(), Some(2));
    assert!(load("a: *nope").is_err());
    // anchors do not cross documents
    assert!(load_all("--- &a 1\n--- *a\n").is_err());
}

#[test]
fn alias_bomb_is_stopped() {
    let mut text = String::from("l0: &l0 [x, x, x, x, x, x, x, x, x, x]\n");
    for i in 1..9 {
        text.push_str(&format!("l{i}: &l{i} [*l{p}, *l{p}, *l{p}, *l{p}, *l{p}, *l{p}, *l{p}, *l{p}, *l{p}, *l{p}]\n", p = i - 1));
    }
    let err = load(&text).unwrap_err();
    assert!(err.message().contains("max_alias_nodes"), "{err}");
    assert!(load_all_with("a: &a [1]\nb: *a\n", &LoadOptions::default().with_max_alias_nodes(2)).is_ok());
}

#[test]
fn duplicate_keys() {
    assert!(load("a: 1\nb: 2\na: 3").is_err());
    assert!(load("{1: a, 1: b}").is_err());
    let y = load_all_with("a: 1\na: 3", &LoadOptions::default().with_allow_duplicate_keys(true)).unwrap();
    assert_eq!(y[0]["a"].as_i64(), Some(3));
}

#[test]
fn tags() {
    let y = load("a: !!str 12\nb: !!float 3\nc: !custom [1]\nd: ! 12\ne: !!int '7'\n").unwrap();
    assert_eq!(y["a"].as_str(), Some("12"));
    assert_eq!(y["b"], Yaml::Float(3.0));
    assert_eq!(y["c"].tag(), Some("!custom"));
    assert_eq!(y["c"][0].as_i64(), Some(1));
    assert_eq!(y["d"].as_str(), Some("12"));
    assert_eq!(y["e"].as_i64(), Some(7));
    assert!(load("!!int abc").is_err());
    assert!(load("!!map [1]").is_err());
    assert!(load("!!seq x").is_err());
    let y = load("%TAG !e! tag:example.com,2000:\n---\n!e!thing x\n").unwrap();
    assert_eq!(y.tag(), Some("tag:example.com,2000:thing"));
}

#[test]
fn complex_keys_and_styles() {
    let y = load("? [a, b]\n: c\n'q': 1\n\"d\": |\n  line\n").unwrap();
    let m = y.as_map().unwrap();
    assert_eq!(m[0].0, Yaml::Seq(vec![Yaml::String("a".into()), Yaml::String("b".into())]));
    assert_eq!(y["q"].as_i64(), Some(1));
    assert_eq!(y["d"].as_str(), Some("line\n"));
    // quoted scalars are never resolved
    assert_eq!(load("'true'").unwrap(), Yaml::String("true".into()));
}

#[test]
fn documents() {
    assert_eq!(load("").unwrap(), Yaml::Null);
    assert_eq!(load_all("").unwrap().len(), 0);
    assert_eq!(load_all("---\n---\n").unwrap(), vec![Yaml::Null, Yaml::Null]);
    assert!(load("--- 1\n--- 2").is_err());
}

#[test]
fn nesting_is_limited_to_512() {
    let ok = format!("{}{}", "[".repeat(512), "]".repeat(512));
    assert!(matches!(load(&ok).unwrap(), Yaml::Seq(_)));
    let deep = "[".repeat(100_000);
    assert!(load(&deep).unwrap_err().message().contains("nested too deeply"));
    let block: String = (0..600).map(|i| format!("{}- \n", "  ".repeat(i))).collect();
    assert!(load(&block).unwrap_err().message().contains("nested too deeply"));
}

#[test]
fn duplicate_keys_by_value_equality() {
    use stdkit_yaml::load;
    for dup in ["a: 1\na: 2", "1: x\n1: y", "0.0: x\n-0.0: y", "[1, 2]: x\n[1, 2]: y", "{a: 1}: x\n{a: 1}: y", "~: x\nnull: y"] {
        assert!(load(dup).is_err(), "{dup:?} should be a duplicate");
    }
    for ok in ["1: x\n'1': y", "1: x\n1.0: y", ".nan: x\n.nan: y", "[1]: x\n[2]: y", "true: x\n'true': y"] {
        assert!(load(ok).is_ok(), "{ok:?} should load");
    }
    let many: String = (0..50_000).map(|i| format!("k{i}: {i}\n")).collect();
    assert_eq!(load(&many).unwrap().as_map().unwrap().len(), 50_000);
}
