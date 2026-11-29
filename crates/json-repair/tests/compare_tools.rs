//! Repairs the same broken inputs with Python `json-repair` 0.64.9 and npm
//! `jsonrepair` 3.15.0 (both run live from `<workspace>/.refs`) and compares.
//!
//! * Both tools give the same value → this crate must give it too.
//! * The tools disagree → this crate gives the answer listed in [`ON_DISAGREEMENT`],
//!   and the test checks the tools still disagree, so the table stays true.
//!
//! Set `STDKIT_SKIP_REPAIR_TOOLS=1` to skip; otherwise missing tools fail the test.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_json::Value;

const BS: &str = "\\";

fn corpus() -> Vec<String> {
    let mut c: Vec<String> = [
        r#"{"a": 1}"#, r#"{"a": 1,}"#, "[1, 2, 3,]", r#"{"a": 1 "b": 2}"#, "[1 2 3]", "{'a': 'b'}", r#"{a: 1, b: "x"}"#,
        r#"{"a": True, "b": False, "c": None}"#, r#"{"a": 1"#, "[1, 2", r#"{"a": "hel"#, r#"{"a": [1, {"b": 2"#, r#"{"a":"#,
        r#"{"a": 1, "b":"#, "```json\n{\"a\": 1}\n```", "Here is the JSON:\n```json\n{\"a\": 1}\n```\nHope it helps",
        r#"The answer is {"a": 1} ok"#, r#"{"a": 1} // comment"#, r#"{"a": /* c */ 1}"#, "{\n  // c\n  \"a\": 1\n}",
        "# c\n{\"a\": 1}", "{\"a\": \"line1\nline2\"}", "{\"a\": \"tab\there\"}", "{\"a\": \u{201c}x\u{201d}}",
        "{\u{201c}a\u{201d}: \u{201c}b\u{201d}}", r#"{"a": "x" + "y"}"#, r#"{"a": .5}"#, r#"{"a": 1.}"#, r#"{"a": +1}"#,
        r#"{"a": 01}"#, r#"{"a": 1e}"#, r#"{"a": -}"#, r#"{"a": NaN}"#, r#"{"a": Infinity}"#, r#"{"a": undefined}"#,
        r#"{"a": null,,"b": 2}"#, "[,1]", r#"{"a": "he said "hi" ok"}"#, r#"{"a": b c}"#, r#"{"a": hello world, "b": 2}"#,
        r#"{"a": "x's"}"#, r#"[1, 2] [3]"#, r#"{"a":1}{"b":2}"#, "hello", "123", "\"str", "true", "{", "[", "{}}",
        "[]]", r#"{"a": [1, 2}"#, r#"{"a": {"b": 1]}"#, "{\"key\": \"value\"\n\"key2\": \"v2\"}", r#"{"a": 1, "a": 2}"#,
        "{\"emoji\": \"\u{1F600}\"}", r#"{"num": 1_000}"#, r#"{"n": 0x1F}"#, r#"[{"a": 1}, {"a": 2},]"#,
        r#"{"nested": {"deep": [1, [2, [3"#, "{\"a\": 1}\n```", "```\n[1,2]\n```", r#"{'a': "b"}"#,
        r#"{"a": [true, false, null, True, None]}"#, "{\"a\": \"\u{e9}\"}", r#"{"a":1,"b":{"c":[1,2,{"d":"e"}]}}"#,
        r#"{"a": "unterminated}"#, r#"{"a": tru}"#, r#"{"a": nul}"#, r#"{"a": fals"#, "[1, 2, 3, ...]",
        r#"{"a": 1, ...}"#, "{\"a\": `x`}",
        // more LLM-style breakage
        "```json\n[\n  {\"id\": 1, \"name\": \"A\"},\n  {\"id\": 2, \"name\": \"B\"}\n]\n```",
        "{\n  \"thought\": \"I should call the tool\",\n  \"action\": \"search\",\n  \"args\": {\"q\": \"rust yaml\"",
        r#"{"items": ["a", "b", "c""#, "{\"text\": \"He wrote: \\\"hi\\\"\"}", r#"{"a": [1, 2, 3], "b": {"c": 4,}}"#,
        "{'single': 'quotes', 'nested': {'k': [1, 2]}}", r#"{"a": 1, "b": 2, }"#, r#"[{"a": 1} {"a": 2}]"#,
        "{\"multi\":\n\"line\"}", r#"{"a": -1.5e3, "b": 2E-2}"#, r#"{"k": "v", // trailing comment
}"#,
        r#"{"bool": false, "null": null}"#, r#"{"a": [], "b": {}}"#, "  \n {\"a\": 1}  \n",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    // escapes, assembled at runtime
    c.push(format!("{{\"a\": \"{BS}u00e9\"}}"));
    c.push(format!("{{\"a\": \"{BS}x41\"}}"));
    c.push(format!("{{\"a\": \"{BS}q\"}}"));
    c.push(format!("{{'a': 'it{BS}'s'}}"));
    c.push(format!("{{\"a\": \"{BS}ud83d{BS}ude00\"}}"));
    c
}

/// Inputs where the two tools disagree: (input, our answer as JSON, which tool we follow and why).
const ON_DISAGREEMENT: &[(&str, &str, &str)] = &[
    (r#"{"a":"#, r#"{"a":null}"#, "jsonrepair: a missing value is null (json-repair: \"\")"),
    (r#"{"a": 1, "b":"#, r#"{"a":1,"b":null}"#, "jsonrepair: missing value is null"),
    ("Here is the JSON:\n```json\n{\"a\": 1}\n```\nHope it helps", r#"{"a":1}"#, "json-repair: take the fenced JSON, drop prose"),
    (r#"The answer is {"a": 1} ok"#, r#"{"a":1}"#, "json-repair: skip prose around JSON (jsonrepair throws)"),
    ("# c\n{\"a\": 1}", r#"{"a":1}"#, "json-repair: '#' starts a comment"),
    (r#"{"a": "x" + "y"}"#, r#"{"a":"xy"}"#, "jsonrepair: join concatenated strings"),
    (r#"{"a": +1}"#, r#"{"a":1}"#, "json-repair: accept a leading '+' (jsonrepair throws)"),
    (r#"{"a": 01}"#, r#"{"a":"01"}"#, "jsonrepair: leading zeros stay text (often an ID)"),
    (r#"{"a": -}"#, r#"{"a":0}"#, "jsonrepair: a lone '-' is 0"),
    (r#"{"a": NaN}"#, r#"{"a":"NaN"}"#, "jsonrepair: NaN is not JSON, keep the word"),
    (r#"{"a": Infinity}"#, r#"{"a":"Infinity"}"#, "jsonrepair: Infinity is not JSON, keep the word"),
    (r#"{"a": undefined}"#, r#"{"a":null}"#, "jsonrepair: JavaScript undefined is null"),
    (r#"{"a": null,,"b": 2}"#, r#"{"a":null,"b":2}"#, "json-repair: skip doubled commas (jsonrepair throws)"),
    (r#"[1, 2] [3]"#, "[[1,2],[3]]", "json-repair: several values become an array (jsonrepair throws)"),
    (r#"{"a":1}{"b":2}"#, r#"[{"a":1},{"b":2}]"#, "json-repair: several values become an array"),
    ("hello", r#""hello""#, "jsonrepair: bare text is a string (json-repair: \"\")"),
    ("\"str", r#""str""#, "jsonrepair: unterminated string keeps its text"),
    (r#"{"num": 1_000}"#, r#"{"num":"1_000"}"#, "jsonrepair: not a JSON number, keep the text"),
    ("{\"a\": `x`}", r#"{"a":"x"}"#, "jsonrepair: backticks quote a string"),
];

/// Escape cases whose inputs are built at runtime: (input, our answer, reason).
fn on_disagreement_runtime() -> Vec<(String, String, &'static str)> {
    vec![
        (format!("{{\"a\": \"{BS}x41\"}}"), r#"{"a":"A"}"#.into(), "json-repair: \\x41 is 'A'"),
        (format!("{{\"a\": \"{BS}q\"}}"), format!("{{\"a\":\"{BS}{BS}q\"}}"), "json-repair: unknown escape keeps the backslash"),
    ]
}

/// Numbers compared by value; `-0`, `1` and `1.0` are equal.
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

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

const PY: &str = r#"
import sys, json, math, json_repair
def enc(v):
    if isinstance(v, float) and not math.isfinite(v): return {'$nonfinite': repr(v)}
    if isinstance(v, list): return [enc(x) for x in v]
    if isinstance(v, dict): return {k: enc(x) for k, x in v.items()}
    return v
out = []
for line in sys.stdin.read().split('\n'):
    if not line: continue
    try:
        out.append(json.dumps(enc(json_repair.repair_json(bytes.fromhex(line[1:]).decode(), return_objects=True))))
    except Exception as e:
        out.append('EXC')
sys.stdout.write('\n'.join(out))
"#;

const JS: &str = r#"
const { jsonrepair } = require(process.argv[1]);
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(l => l.length > 0);
process.stdout.write(lines.map(l => {
  try { return JSON.stringify(JSON.parse(jsonrepair(Buffer.from(l.slice(1), 'hex').toString('utf8')))); }
  catch (e) { return 'EXC'; }
}).join('\n'));
"#;

fn run(program: &Path, args: &[&str], inputs: &[String]) -> Vec<Option<Value>> {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let text = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<Option<Value>> = text.split('\n').map(|l| (l != "EXC").then(|| stdkit_json::from_str(l).unwrap())).collect();
    assert_eq!(rows.len(), inputs.len());
    rows
}

#[test]
fn matches_json_repair_and_jsonrepair() {
    if std::env::var_os("STDKIT_SKIP_REPAIR_TOOLS").is_some() {
        return;
    }
    let python = refs().join("json-repair-venv/bin/python");
    let module = refs().join("npm-jsonrepair/node_modules/jsonrepair");
    assert!(python.exists() && module.is_dir(), "repair tools not found under {:?}", refs());
    let inputs = corpus();
    let py = run(&python, &["-I", "-c", PY], &inputs);
    let js = run(Path::new("node"), &["-e", JS, module.to_str().unwrap()], &inputs);
    let runtime = on_disagreement_runtime();
    let (mut agreed, mut disagreed, mut bad) = (0, 0, Vec::new());
    for ((input, p), j) in inputs.iter().zip(&py).zip(&js) {
        let ours = stdkit_json_repair::repair_value(input).ok();
        let tools_agree = match (p, j) {
            (Some(a), Some(b)) => same(a, b),
            _ => false,
        };
        let listed = ON_DISAGREEMENT
            .iter()
            .map(|(i, w, _)| (i.to_string(), w.to_string()))
            .chain(runtime.iter().map(|(i, w, _)| (i.clone(), w.clone())))
            .find(|(i, _)| i == input);
        if tools_agree {
            agreed += 1;
            if listed.is_some() {
                bad.push(format!("{input:?}: listed as a disagreement but the tools now agree"));
            }
            if !ours.as_ref().is_some_and(|o| same(o, p.as_ref().unwrap())) {
                bad.push(format!("{input:?}: tools say {}, ours {:?}", p.as_ref().unwrap(), ours.map(|v| v.to_string())));
            }
        } else {
            disagreed += 1;
            let Some((_, want)) = listed else {
                bad.push(format!("{input:?}: tools disagree (py {p:?}, js {j:?}) and no answer is listed"));
                continue;
            };
            let want = stdkit_json::from_str(&want).unwrap();
            if !ours.as_ref().is_some_and(|o| same(o, &want)) {
                bad.push(format!("{input:?}: listed {want}, ours {:?}", ours.map(|v| v.to_string())));
            }
        }
    }
    eprintln!("tools agree on {agreed} inputs, disagree on {disagreed}; mismatches: {}", bad.len());
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}
