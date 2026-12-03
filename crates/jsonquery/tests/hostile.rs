//! Hostile inputs: deep nesting and oversized regexes are refused instead of
//! overflowing the stack or exhausting memory. Each check runs on a thread with
//! a 2 MiB stack (the std default for spawned threads).

use stdkit_json::Value;
use stdkit_jsonquery::{jmespath, jsonpath};

fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(2 << 20).spawn(f).unwrap().join().unwrap();
}

#[test]
fn jmespath_deep_nesting_is_an_error() {
    on_small_stack(|| {
        let n = 100_000;
        for e in [
            "(".repeat(n) + "a" + &")".repeat(n),
            "!".repeat(n) + "a",
            "a | ".repeat(n) + "a",
            "a.".repeat(n) + "a",
            "[".repeat(n) + "a" + &"]".repeat(n),
            "f(".repeat(n) + "a" + &")".repeat(n),
            "{a: ".repeat(n) + "a" + &"}".repeat(n),
            "[?".repeat(n) + "a" + &"]".repeat(n),
            "a[*].".repeat(n) + "a",
        ] {
            assert!(jmespath(&Value::Null, &e).is_err(), "{}", &e[..20]);
        }
    });
}

#[test]
fn jmespath_moderate_nesting_still_works() {
    on_small_stack(|| {
        let doc = stdkit_json::from_str(r#"{"a": 1}"#).unwrap();
        let e = "(".repeat(100) + "a" + &")".repeat(100);
        assert_eq!(jmespath(&doc, &e).unwrap(), Value::from(1));
        let e = "a | ".repeat(100) + "a";
        assert_eq!(jmespath(&Value::Null, &e).unwrap(), Value::Null);
    });
}

#[test]
fn jsonpath_deep_nesting_is_an_error() {
    on_small_stack(|| {
        let n = 100_000;
        for e in [
            format!("$[?{}@.a{}]", "(".repeat(n), ")".repeat(n)),
            format!("$[?{}1{}]", "length(".repeat(n), ")".repeat(n)),
            format!("$[?{}", "@[?".repeat(n)),
        ] {
            assert!(jsonpath(&Value::Null, &e).is_err());
        }
        let ok = format!("$[?{}@.a{}]", "(".repeat(50), ")".repeat(50));
        assert!(jsonpath(&Value::Null, &ok).is_ok());
    });
}

#[test]
fn jsonpath_regex_blowups_do_not_match_and_return_fast() {
    on_small_stack(|| {
        let doc = stdkit_json::from_str(&format!(r#"["{}b"]"#, "a".repeat(20_000))).unwrap();
        for re in [
            "((a{1000}){1000}){1000}",
            "(a{0,1000}){0,1000}",
            &("(".repeat(10_000) + "a" + &")".repeat(10_000)),
        ] {
            let q = format!("$[?match(@, '{re}')]");
            assert_eq!(jsonpath(&doc, &q).unwrap().len(), 0, "{}", &re[..re.len().min(20)]);
        }
        // backtracking-style pattern stays linear (Pike VM)
        let q = "$[?search(@, '(a*)*c')]";
        assert_eq!(jsonpath(&doc, q).unwrap().len(), 0);
    });
}
