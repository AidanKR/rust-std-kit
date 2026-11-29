//! Differential tests on seeded random documents and queries, run live from
//! `<workspace>/.refs`:
//!
//! * JMESPath vs Python `jmespath` 1.1.0: same value or same error kind on every case where
//!   jmespath.py raises no internal Python error (those are counted separately).
//! * JSONPath vs Python `python-jsonpath` 2.2.2 in strict (RFC 9535) mode: same values and
//!   normalized paths in the same order, or both reject the query.
//! * JSONPath vs npm `jsonpath-plus` 11.3.0 (not RFC 9535: its own filter syntax) on queries
//!   without filters: agreement is counted, not asserted.
//!
//! Set `STDKIT_SKIP_JSONQUERY_TOOLS=1` to skip; otherwise missing tools fail the test.

mod common;

use common::*;
use stdkit_json::Value;
use stdkit_jsonquery::{JmesPath, JmesPathErrorKind as K, JsonPath};

fn eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| eq(v, w))),
        _ => a == b,
    }
}

const PY_JMES: &str = r#"
import sys, json, jmespath
from jmespath import exceptions as E
kinds = [(E.UnknownFunctionError, "unknown-function"), (E.ArityError, "invalid-arity"), (E.VariadictArityError, "invalid-arity"),
         (E.JMESPathTypeError, "invalid-type"), (E.LexerError, "syntax"), (E.IncompleteExpressionError, "syntax"),
         (E.EmptyExpressionError, "syntax"), (E.ParseError, "syntax")]
for l in sys.stdin.read().split("\n"):
    if not l: continue
    d, x = (bytes.fromhex(p).decode() for p in l.split("\t"))
    try:
        r = "OK " + json.dumps(jmespath.search(x, json.loads(d)))
    except Exception as e:
        k = next((k for t, k in kinds if isinstance(e, t)), None)
        if k is None and isinstance(e, ValueError): k = "invalid-value"
        r = "ERR " + (k or "python:" + type(e).__name__)
    print(r.encode().hex())
"#;

fn kind(k: K) -> &'static str {
    match k {
        K::Syntax => "syntax",
        K::InvalidType => "invalid-type",
        K::InvalidValue => "invalid-value",
        K::InvalidArity => "invalid-arity",
        K::UnknownFunction => "unknown-function",
    }
}

#[test]
fn jmespath_equals_jmespath_py() {
    if skip() {
        return;
    }
    let mut rng = Rng::new(3);
    let cases: Vec<(String, String)> = (0..4000).map(|_| (doc(&mut rng, 4), jmes(&mut rng, 3))).collect();
    let input: Vec<String> = cases.iter().map(|(d, x)| format!("{}\t{}", hex(d), hex(x))).collect();
    let theirs = batch(&python(), &["-I", "-c", PY_JMES], &input);
    let (mut same, mut values, mut errors, mut py_internal, mut bad) = (0, 0, 0, 0, Vec::new());
    for ((d, x), t) in cases.iter().zip(&theirs) {
        let t = unhex(t);
        if t.starts_with("ERR python:") {
            py_internal += 1;
            continue;
        }
        let doc = stdkit_json::from_str(d).unwrap();
        let ours = JmesPath::compile(x).and_then(|e| e.search(&doc));
        let ok = match (&ours, t.split_once(' ').unwrap()) {
            (Ok(v), ("OK", j)) => eq(v, &stdkit_json::from_str(j).unwrap()),
            (Err(e), ("ERR", k)) => kind(e.kind) == k,
            _ => false,
        };
        if ok {
            same += 1;
            if ours.is_ok() { values += 1 } else { errors += 1 }
        } else {
            bad.push(format!("{x:?} on {d}: ours {:?}, jmespath.py {t}", ours.map(|v| stdkit_json::to_string(&v))));
        }
    }
    eprintln!("jmespath: cases {}, same {same} ({values} values, {errors} errors), jmespath.py internal Python errors {py_internal}", cases.len());
    for b in bad.iter().take(20) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} differ", bad.len());
}

/// Whether the node at normalized path `p` is a char of a string (its parent is a string).
fn parent_is_string(doc: &Value, p: &str) -> bool {
    // Normalized paths from our own engine never step into strings; walk python-jsonpath's.
    let mut cur = doc;
    let mut rest = p.strip_prefix('$').unwrap();
    while !rest.is_empty() {
        if let Value::String(_) = cur {
            return true;
        }
        if let Some(r) = rest.strip_prefix("['") {
            let end = r.find("']").unwrap();
            cur = match cur.as_object().and_then(|m| m.get(&r[..end])) {
                Some(v) => v,
                None => return false,
            };
            rest = &r[end + 2..];
        } else {
            let r = rest.strip_prefix('[').unwrap();
            let end = r.find(']').unwrap();
            let i: usize = r[..end].parse().unwrap();
            cur = match cur.as_array().and_then(|a| a.get(i)) {
                Some(v) => v,
                None => return false,
            };
            rest = &r[end + 1..];
        }
    }
    false
}

const PY_JSONPATH: &str = r#"
import sys, json, jsonpath
env = jsonpath.JSONPathEnvironment(strict=True)
for l in sys.stdin.read().split("\n"):
    if not l: continue
    d, q = (bytes.fromhex(p).decode() for p in l.split("\t"))
    try:
        r = "OK " + json.dumps([[m.path, m.obj] for m in env.finditer(q, json.loads(d))])
    except Exception as e:
        r = "ERR " + type(e).__name__
    print(r.encode().hex())
"#;

#[test]
fn jsonpath_equals_python_jsonpath_strict() {
    if skip() {
        return;
    }
    let mut rng = Rng::new(5);
    let cases: Vec<(String, String)> = (0..4000).map(|_| (doc(&mut rng, 4), jsonpath(&mut rng, true))).collect();
    let input: Vec<String> = cases.iter().map(|(d, q)| format!("{}\t{}", hex(d), hex(q))).collect();
    let theirs = batch(&python(), &["-I", "-c", PY_JSONPATH], &input);
    let (mut same, mut nonempty, mut string_slices, mut bad) = (0, 0, 0, Vec::new());
    for ((d, q), t) in cases.iter().zip(&theirs) {
        let t = unhex(t);
        let doc = stdkit_json::from_str(d).unwrap();
        let ours = JsonPath::parse(q).map(|p| p.query_located(&doc));
        let matches = |r: &[(String, &Value)], want: &[&Value]| {
            r.len() == want.len()
                && r.iter().zip(want).all(|((p, v), w)| {
                    let w = w.as_array().unwrap();
                    w[0].as_str() == Some(p.as_str()) && eq(v, &w[1])
                })
        };
        let ok = match (&ours, t.split_once(' ').unwrap()) {
            (Ok(r), ("OK", j)) => {
                let want = stdkit_json::from_str(j).unwrap();
                let want: Vec<&Value> = want.as_array().unwrap().iter().collect();
                nonempty += !r.is_empty() as usize;
                if matches(r, &want) {
                    true
                } else {
                    // python-jsonpath also slices and indexes strings (RFC 9535 selects only
                    // array elements). Drop its nodes whose parent is a string and compare again.
                    let kept: Vec<&Value> = want.iter().copied().filter(|w| !parent_is_string(&doc, w.as_array().unwrap()[0].as_str().unwrap())).collect();
                    let explained = kept.len() < want.len() && matches(r, &kept);
                    string_slices += explained as usize;
                    explained
                }
            }
            (Err(_), ("ERR", _)) => true,
            _ => false,
        };
        if ok {
            same += 1;
        } else {
            bad.push(format!("{q:?} on {d}: ours {:?}, python-jsonpath {t}", ours.map(|r| r.iter().map(|x| x.0.clone()).collect::<Vec<_>>())));
        }
    }
    eprintln!(
        "jsonpath: cases {}, agree with python-jsonpath strict {same} (non-empty results {nonempty}; {string_slices} of them only after dropping its string slices)",
        cases.len()
    );
    for b in bad.iter().take(20) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} differ", bad.len());
}

const JS_PLUS: &str = r#"
const { JSONPath } = require(process.argv[1] + "/jsonpath-plus");
const fs = require("fs");
const out = [];
for (const l of fs.readFileSync(0, "utf8").split("\n").slice(0, -1)) {
  const [d, q] = l.split("\t").map(x => Buffer.from(x, "hex").toString("utf8"));
  let r;
  try { r = "OK " + JSON.stringify(JSONPath({ path: q, json: JSON.parse(d), wrap: true }) ?? []); } catch (e) { r = "ERR"; }
  out.push(Buffer.from(r, "utf8").toString("hex"));
}
process.stdout.write(out.join("\n") + "\n");
"#;

#[test]
fn jsonpath_vs_jsonpath_plus_without_filters() {
    if skip() {
        return;
    }
    let mut rng = Rng::new(9);
    let cases: Vec<(String, String)> = (0..2000).map(|_| (doc(&mut rng, 4), jsonpath(&mut rng, false))).collect();
    let input: Vec<String> = cases.iter().map(|(d, q)| format!("{}\t{}", hex(d), hex(q))).collect();
    let theirs = batch("node".as_ref(), &["-e", JS_PLUS, node_modules().to_str().unwrap()], &input);
    let mut same = 0;
    let mut first_diff = Vec::new();
    for ((d, q), t) in cases.iter().zip(&theirs) {
        let t = unhex(t);
        let doc = stdkit_json::from_str(d).unwrap();
        let ours = JsonPath::parse(q).unwrap_or_else(|e| panic!("{q:?}: {e}")).query(&doc);
        let agree = t.strip_prefix("OK ").is_some_and(|j| {
            let w = stdkit_json::from_str(j).unwrap();
            let w = w.as_array().unwrap();
            ours.len() == w.len() && ours.iter().zip(w).all(|(a, b)| eq(a, b))
        });
        if agree {
            same += 1;
        } else if first_diff.len() < 5 {
            first_diff.push(format!("{q:?} on {d}: ours {}, jsonpath-plus {t}", ours.len()));
        }
    }
    eprintln!("jsonpath-plus (no filters): cases {}, same values {same}", cases.len());
    for d in &first_diff {
        eprintln!("  differs: {d}");
    }
}
