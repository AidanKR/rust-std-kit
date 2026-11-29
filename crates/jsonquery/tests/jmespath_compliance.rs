//! The JMESPath compliance tests shipped with jmespath.py (MIT, commit 2812594), read from
//! `<workspace>/.refs/jmespath-compliance/*.json`: every case with a `result` must give an
//! equal value (numbers by value, as Python's `==`), every case with an `error` must fail
//! with that kind, and benchmark cases must run.
//!
//! Set `STDKIT_SKIP_JSONQUERY_SUITES=1` to skip; otherwise a missing suite fails the test.

use stdkit_json::Value;
use stdkit_jsonquery::{JmesPath, JmesPathErrorKind as K};

fn eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| eq(v, w))),
        _ => a == b,
    }
}

fn kind_name(k: K) -> &'static str {
    match k {
        K::Syntax => "syntax",
        K::InvalidType => "invalid-type",
        K::InvalidValue => "invalid-value",
        K::InvalidArity => "invalid-arity",
        K::UnknownFunction => "unknown-function",
    }
}

#[test]
fn compliance_tests() {
    if std::env::var_os("STDKIT_SKIP_JSONQUERY_SUITES").is_some() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/jmespath-compliance");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")).map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    let (mut total, mut fail) = (0, Vec::new());
    for f in &files {
        let groups = stdkit_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let file = f.file_name().unwrap().to_string_lossy().to_string();
        for g in groups.as_array().unwrap() {
            let g = g.as_object().unwrap();
            let given = g.get("given").unwrap();
            for c in g.get("cases").unwrap().as_array().unwrap() {
                let c = c.as_object().unwrap();
                total += 1;
                let expr = c.get("expression").unwrap().as_str().unwrap();
                let got = JmesPath::compile(expr).and_then(|e| e.search(given));
                let ok = if let Some(want) = c.get("result") {
                    matches!(&got, Ok(v) if eq(v, want))
                } else if let Some(want) = c.get("error") {
                    matches!(&got, Err(e) if kind_name(e.kind) == want.as_str().unwrap())
                } else {
                    got.is_ok()
                };
                if !ok {
                    let want = c.get("result").map(stdkit_json::to_string).or_else(|| c.get("error").map(stdkit_json::to_string)).unwrap_or_default();
                    let got = match &got {
                        Ok(v) => stdkit_json::to_string(v),
                        Err(e) => e.to_string(),
                    };
                    fail.push(format!("{file}: {expr:?}: got {got}, want {want}"));
                }
            }
        }
    }
    eprintln!("JMESPath compliance: {}/{total} pass", total - fail.len());
    for f in &fail {
        eprintln!("FAIL {f}");
    }
    assert!(fail.is_empty());
}
