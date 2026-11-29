//! The JSONPath Compliance Test Suite (jsonpath-standard/jsonpath-compliance-test-suite at
//! 20ebdcc, BSD-2-Clause), read from `<workspace>/.refs/jsonpath-cts/cts.json`: every case
//! must pass: invalid selectors rejected, results and normalized paths equal (where the
//! suite lists several acceptable orders, one of them).
//!
//! Set `STDKIT_SKIP_JSONQUERY_SUITES=1` to skip; otherwise a missing suite fails the test.

use stdkit_json::Value;
use stdkit_jsonquery::JsonPath;

fn eq_list(got: &[&Value], want: &Value) -> bool {
    let Value::Array(w) = want else { return false };
    got.len() == w.len() && got.iter().zip(w).all(|(g, w)| stdkit_json::to_string(g) == stdkit_json::to_string(w) || json_eq(g, w))
}

fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w))),
        _ => a == b,
    }
}

#[test]
fn compliance_test_suite() {
    if std::env::var_os("STDKIT_SKIP_JSONQUERY_SUITES").is_some() {
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/jsonpath-cts/cts.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let suite = stdkit_json::from_str(&text).unwrap();
    let tests = suite.as_object().unwrap().get("tests").unwrap().as_array().unwrap();
    let (mut pass, mut fail) = (0, Vec::new());
    for t in tests {
        let t = t.as_object().unwrap();
        let name = t.get("name").unwrap().as_str().unwrap();
        let sel = t.get("selector").unwrap().as_str().unwrap();
        let parsed = JsonPath::parse(sel);
        let ok = if t.get("invalid_selector").is_some() {
            parsed.is_err()
        } else {
            match parsed {
                Err(e) => {
                    fail.push(format!("{name}: {sel:?} rejected: {e}"));
                    continue;
                }
                Ok(p) => {
                    let doc = t.get("document").unwrap();
                    let located = p.query_located(doc);
                    let values: Vec<&Value> = located.iter().map(|x| x.1).collect();
                    let paths: Vec<Value> = located.iter().map(|x| Value::String(x.0.clone())).collect();
                    let paths: Vec<&Value> = paths.iter().collect();
                    let one = |vk: &str, pk: &str| -> bool {
                        t.get(vk).is_some_and(|w| eq_list(&values, w)) && t.get(pk).is_none_or(|w| eq_list(&paths, w))
                    };
                    if t.get("result").is_some() {
                        one("result", "result_paths")
                    } else {
                        let rs = t.get("results").unwrap().as_array().unwrap();
                        let ps = t.get("results_paths").and_then(Value::as_array);
                        rs.iter().enumerate().any(|(k, r)| eq_list(&values, r) && ps.is_none_or(|ps| eq_list(&paths, &ps[k])))
                    }
                }
            }
        };
        if ok {
            pass += 1;
        } else {
            fail.push(format!("{name}: {sel:?}"));
        }
    }
    eprintln!("JSONPath CTS: {pass}/{} pass", tests.len());
    for f in &fail {
        eprintln!("FAIL {f}");
    }
    assert!(fail.is_empty());
}
