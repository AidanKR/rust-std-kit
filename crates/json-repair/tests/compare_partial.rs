//! Partial parsing against Python `partial-json-parser` 0.2.1.1.post7 and npm
//! `partial-json` 0.1.7, run live from `<workspace>/.refs`, in two modes:
//!
//! * default — everything unfinished allowed (both tools' default `Allow.ALL`);
//! * stable  — only arrays/objects may be unfinished (`Allow.ARR | Allow.OBJ`),
//!   compared with `PartialOptions` strings/numbers/literals all off.
//!
//! Rules: tools agree on a value → ours equal. Both tools raise → ours returns
//! no value (`Ok(None)`) or an error. Tools disagree → the answer in [`ON_DISAGREEMENT`].
//! Set `STDKIT_SKIP_PARTIAL_TOOLS=1` to skip; otherwise missing tools fail the test.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_json::Value;
use stdkit_json_repair::{parse_partial, PartialOptions};

const BS: &str = "\\";

fn corpus() -> Vec<String> {
    let mut c: Vec<String> = [
        "", " ", "{", "{\"", "{\"a", "{\"a\"", "{\"a\":", "{\"a\": ", "{\"a\": 1", "{\"a\": 1,", "{\"a\": 1, \"b",
        "{\"a\": 1.", "{\"a\": 1.5", "{\"a\": -", "{\"a\": 1e", "{\"a\": 1e-", "{\"a\": 1e5", "{\"a\": t", "{\"a\": tr",
        "{\"a\": true", "{\"a\": n", "{\"a\": f", "[", "[1", "[1,", "[1, 2", "[1, 2]", "\"", "\"ab", "1", "12", "-", "-1",
        "0", "t", "nul", "null", "[nu", "[[", "[[1", "[{\"a\": [1, {\"b\"", "{\"a\": {\"b\": {\"c\": \"d",
        "{\"a\": [], \"b\": {}", "{\"x\": \"1\"}", "[1, 2, 3, 4, 5, 6", "{\"a\": \"x\", \"b\": [\"y\", \"z\"",
        "[true, fa", "{\"k\": null", "{\"k\": nu", "[-", "[1.", "[1.2e",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    c.push(format!("\"a{BS}"));
    c.push(format!("\"a{BS}u00"));
    c.push(format!("\"a{BS}n"));
    c.push(format!("{{\"a\": \"{BS}ud83d{BS}ude00\""));
    c.push(format!("{{\"a\": \"{BS}ud83d"));
    for doc in [
        r#"{"name": "kit", "tags": ["a", "b"], "n": 12.5, "ok": true, "none": null, "nested": {"x": [1, {"y": "z"}]}}"#,
        r#"[{"id": 1, "text": "héllo 😀", "score": -0.25e-3}, {"id": 2, "text": "", "flags": [false, null]}]"#,
    ] {
        let chars: Vec<char> = doc.chars().collect();
        c.extend((0..=chars.len()).map(|i| chars[..i].iter().collect::<String>()));
    }
    c
}

/// (mode, input, our answer or "NONE") where the tools disagree.
const ON_DISAGREEMENT: &[(&str, &str, &str)] = &[
    // a number cut right after '.': partial-json-parser keeps the integer part, partial-json drops it
    ("default", "{\"a\": 1.", r#"{"a":1}"#),
    ("default", "[1.", "[1]"),
    ("default", r#"{"name": "kit", "tags": ["a", "b"], "n": 12."#, r#"{"name":"kit","tags":["a","b"],"n":12}"#),
    ("default", "[{\"id\": 1, \"text\": \"h\u{e9}llo \u{1F600}\", \"score\": -0.", "[{\"id\":1,\"text\":\"h\u{e9}llo \u{1F600}\",\"score\":0}]"),
];

/// (mode, input, our answer, why) where both tools agree with each other but this crate
/// deliberately differs. The test checks the tools still give a different answer.
const DELIBERATE: &[(&str, &str, &str, &str)] = &[
    ("default", "[{\"id\": 1, \"text\": \"h\u{e9}llo ", "[{\"id\":1,\"text\":\"h\u{e9}llo \"}]",
        "both tools trim the input first, losing the trailing space of an unfinished string"),
    ("stable", "1", "NONE", "a bare top-level number may still grow (1 -> 12); both tools return it"),
    ("stable", "12", "NONE", "same"),
    ("stable", "-1", "NONE", "same"),
    ("stable", "0", "NONE", "same (0 could become 0.5)"),
];

/// Our answer when the input ends in a lone high surrogate: Rust strings cannot hold one,
/// so the unfinished half is dropped (both tools keep "\ud83d").
fn surrogate_cases() -> Vec<(String, String)> {
    vec![(format!("{{\"a\": \"{BS}ud83d"), r#"{"a":""}"#.to_string())]
}

const PY: &str = r#"
import sys, json, partial_json_parser as p
from partial_json_parser import Allow
mode = Allow.ALL if sys.argv[1] == 'default' else (Allow.ARR | Allow.OBJ)
out = []
for line in sys.stdin.read().split('\n'):
    if not line: continue
    try: out.append(json.dumps(p.loads(bytes.fromhex(line[1:]).decode('utf-8', 'surrogatepass'), mode)))
    except Exception: out.append('EXC')
sys.stdout.write('\n'.join(out))
"#;

const JS: &str = r#"
const { parse, Allow } = require(process.argv[1]);
const mode = process.argv[2] === 'default' ? Allow.ALL : (Allow.ARR | Allow.OBJ);
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(l => l.length > 0);
process.stdout.write(lines.map(l => {
  try { const v = parse(Buffer.from(l.slice(1), 'hex').toString('utf8'), mode); return v === undefined ? 'EXC' : JSON.stringify(v); }
  catch (e) { return 'EXC'; }
}).join('\n'));
"#;

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

/// `None` when the tool raised. A tool's lone surrogate becomes the "SURROGATE" marker.
fn run(program: &Path, args: &[&str], inputs: &[String]) -> Vec<Option<Result<Value, String>>> {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let rows: Vec<_> = String::from_utf8(out.stdout).unwrap().split('\n')
        .map(|l| (l != "EXC").then(|| stdkit_json::from_str(l).map_err(|_| l.to_string())))
        .collect();
    assert_eq!(rows.len(), inputs.len());
    rows
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|((k1, v1), (k2, v2))| k1 == k2 && same(v1, v2))
        }
        _ => a == b,
    }
}

fn compare(mode: &str, opts: PartialOptions) {
    let python = refs().join("json-repair-venv/bin/python");
    let module = refs().join("npm-partial-json/node_modules/partial-json");
    assert!(python.exists() && module.is_dir(), "partial-json tools not found under {:?}", refs());
    let inputs = corpus();
    let py = run(&python, &["-I", "-c", PY, mode], &inputs);
    let js = run(Path::new("node"), &["-e", JS, module.to_str().unwrap(), mode], &inputs);
    let surrogates = surrogate_cases();
    let (mut agree, mut both_raise, mut listed_n, mut deliberate, mut surrogate, mut bad) = (0, 0, 0, 0, 0, Vec::new());
    for ((input, p), j) in inputs.iter().zip(&py).zip(&js) {
        let ours = parse_partial(input, &opts);
        let ours_txt = match &ours {
            Ok(Some(v)) => v.to_string(),
            Ok(None) => "NONE".into(),
            Err(e) => format!("ERR {e}"),
        };
        if let Some((_, want)) = surrogates.iter().find(|(i, _)| i == input).filter(|_| mode == "default") {
            // both tools keep a lone surrogate, which Rust cannot represent
            surrogate += 1;
            if &ours_txt != want {
                bad.push(format!("{input:?}: ours {ours_txt}, want {want}"));
            }
            continue;
        }
        if let Some((_, _, want, _)) = DELIBERATE.iter().find(|(m, i, _, _)| *m == mode && i == input) {
            deliberate += 1;
            let tools_same_as_ours = matches!(p, Some(Ok(a)) if stdkit_json::to_string(a) == ours_txt);
            if ours_txt != *want || tools_same_as_ours {
                bad.push(format!("{input:?}: deliberate {want}, ours {ours_txt}, py {p:?}"));
            }
            continue;
        }
        let listed = ON_DISAGREEMENT.iter().find(|(m, i, _)| *m == mode && i == input).map(|(_, _, w)| *w);
        match (p, j) {
            (Some(Ok(a)), Some(Ok(b))) if same(a, b) => {
                agree += 1;
                if listed.is_some() {
                    bad.push(format!("{input:?}: listed as a disagreement but tools agree"));
                }
                if !matches!(&ours, Ok(Some(v)) if same(v, a)) {
                    bad.push(format!("{input:?}: tools {a}, ours {ours_txt}"));
                }
            }
            (None, None) => {
                both_raise += 1;
                if matches!(ours, Ok(Some(_))) {
                    bad.push(format!("{input:?}: tools raise, ours {ours_txt}"));
                }
            }
            _ => {
                listed_n += 1;
                match listed {
                    Some(want) if want == ours_txt => {}
                    Some(want) => bad.push(format!("{input:?}: listed {want}, ours {ours_txt}")),
                    None => bad.push(format!("{input:?}: tools disagree (py {p:?}, js {j:?}), ours {ours_txt}, not listed")),
                }
            }
        }
    }
    eprintln!("{mode}: {} inputs — tools agree {agree} (ours all same), both raise {both_raise}, disagree {listed_n}, deliberate {deliberate}, lone surrogate {surrogate}; problems {}",
        inputs.len(), bad.len());
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}

#[test]
fn default_mode_matches_tools() {
    if std::env::var_os("STDKIT_SKIP_PARTIAL_TOOLS").is_none() {
        compare("default", PartialOptions::default());
    }
}

#[test]
fn stable_mode_matches_tools() {
    if std::env::var_os("STDKIT_SKIP_PARTIAL_TOOLS").is_none() {
        compare("stable", PartialOptions::default().with_strings(false).with_numbers(false).with_literals(false));
    }
}
