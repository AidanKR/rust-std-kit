//! `Schema::Yaml11` against PyYAML 6.0.3 `safe_load` on the same inputs.
//!
//! Needs `<workspace>/.refs/pyyaml-venv`. Missing it fails the test unless `STDKIT_SKIP_PYYAML=1`.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use stdkit_yaml::{load_all_with, LoadOptions, Schema, Yaml};

/// Prints one canonical line per document, or `ERR` if PyYAML raises.
const PY_SCRIPT: &str = r#"
import sys, math, datetime, yaml
def canon(v):
    if v is None: return 'null'
    if isinstance(v, bool): return 'bool:' + str(v).lower()
    if isinstance(v, int): return 'int:' + str(v)
    if isinstance(v, float):
        if math.isnan(v): return 'float:nan'
        if math.isinf(v): return 'float:' + ('inf' if v > 0 else '-inf')
        return 'float:' + repr(v)
    if isinstance(v, (datetime.date, datetime.datetime)): return 'timestamp'
    if isinstance(v, str): return 'str:' + v.encode('unicode_escape').decode('ascii')
    if isinstance(v, list): return '[' + ','.join(canon(x) for x in v) + ']'
    if isinstance(v, dict): return '{' + ','.join(canon(k) + '=' + canon(x) for k, x in v.items()) + '}'
    return 'other:' + type(v).__name__
out = []
for line in sys.stdin.read().split('\n'):
    if not line: continue
    try:
        out.append(canon(yaml.safe_load(bytes.fromhex(line[1:]).decode('utf-8'))))
    except Exception as e:
        out.append('ERR')
sys.stdout.write('\n'.join(out))
"#;

/// Python's `repr(float)`, which `stdkit_json` already implements for floats.
fn py_float(f: f64) -> String {
    stdkit_json::Number::from_f64(f).unwrap().to_string()
}

fn canon(y: &Yaml) -> String {
    match y {
        Yaml::Null => "null".into(),
        Yaml::Bool(b) => format!("bool:{b}"),
        Yaml::Int(i) => format!("int:{i}"),
        Yaml::Float(f) if f.is_nan() => "float:nan".into(),
        Yaml::Float(f) if f.is_infinite() => format!("float:{}", if *f > 0.0 { "inf" } else { "-inf" }),
        Yaml::Float(f) => format!("float:{}", py_float(*f)),
        Yaml::Tagged(t, _) if t == "tag:yaml.org,2002:timestamp" => "timestamp".into(),
        Yaml::String(s) => format!("str:{}", s.escape_default()),
        Yaml::Seq(v) => format!("[{}]", v.iter().map(canon).collect::<Vec<_>>().join(",")),
        Yaml::Map(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}={}", canon(k), canon(v))).collect::<Vec<_>>().join(",")),
        Yaml::Tagged(t, _) => format!("other:{t}"),
    }
}

const SCALARS: &[&str] = &[
    "yes", "Yes", "YES", "yEs", "no", "No", "NO", "on", "On", "ON", "off", "Off", "OFF", "y", "Y", "n", "N",
    "true", "True", "TRUE", "false", "False", "FALSE", "null", "Null", "NULL", "~", "nULL",
    "0", "00", "0777", "-0777", "+0777", "08", "09", "0_7", "0o17", "0x1F", "0x1f", "-0x1F", "+0x_1F", "0X1F",
    "0b101", "-0b11", "0b1_0", "0B101", "1_000", "+12", "-12", "-0", "190:20:30", "-1:30", "1:60", "1:5", "0:30",
    "1.5", "1.", ".5", "+.5", "-.5", "1e3", "1.0e3", "1.0e+3", "1.0E-3", "1.e+3", "6.8523015e+5", "685.230_15e+03",
    "190:20:30.15", "-1:30.5", ".inf", "-.Inf", "+.INF", "inf", ".NaN", ".nan", "nan", "1_0.5", "1__0", "_1",
    "2001-12-14", "2001-12-14t21:59:43.10-05:00", "2001-12-14 21:59:43.10 -5", "2001-12-15T02:59:43.1Z",
    "2002-1-1", "2001-12-14 21:59", "=", "<<", "abc", "12:30", "1.2.3", "0.1", "123456789012345678",
    "9223372036854775807",
];

/// Inputs where PyYAML raises (it has no constructor for `=` or a `<<` outside a key)
/// and this crate deliberately loads the plain string instead.
const DOCUMENTED_DIFFS: &[&str] = &["=", "<<", "x: [<<, '<<']\n"];

const DOCS: &[&str] = &[
    "base: &b {x: 1, y: 2}\nitem:\n  <<: *b\n  y: 3\n",
    "a: &a {k: 1}\nb: &b {k: 2, m: 2}\nc:\n  <<: [*a, *b]\n  z: 0\n",
    "- &x {p: 1, q: 1}\n- <<: *x\n  q: 9\n",
    "a: {'<<': {x: 1}}\n",
    "x: [<<, '<<']\n",
    "a: &a {x: 1}\nb:\n  r: 0\n  <<: *a\n",
    "m:\n  <<: 1\n",
    "flags: [yes, no, on, off, Y, N]\nmode: 0644\nsize: 1_024\nratio: 1.5e+3\nwhen: 2001-12-14\n",
];

#[test]
fn yaml11_matches_pyyaml() {
    if std::env::var_os("STDKIT_SKIP_PYYAML").is_some() {
        return;
    }
    let python = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/pyyaml-venv/bin/python");
    assert!(python.exists(), "PyYAML venv not found at {python:?} (set STDKIT_SKIP_PYYAML=1 to skip)");
    let inputs: Vec<&str> = SCALARS.iter().chain(DOCS).copied().collect();
    let mut child = Command::new(&python).args(["-I", "-c", PY_SCRIPT]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let theirs: Vec<String> = String::from_utf8(out.stdout).unwrap().split('\n').map(str::to_string).collect();
    assert_eq!(theirs.len(), inputs.len());
    let opts = LoadOptions::default().with_schema(Schema::Yaml11);
    let mut bad = Vec::new();
    for (input, want) in inputs.iter().zip(&theirs) {
        let got = match load_all_with(input, &opts) {
            Ok(docs) if docs.len() == 1 => canon(&docs[0]),
            Ok(docs) => format!("{} documents", docs.len()),
            Err(_) => "ERR".into(),
        };
        if DOCUMENTED_DIFFS.contains(input) {
            assert_eq!(want, "ERR", "PyYAML no longer rejects {input:?}");
            assert!(got.starts_with('{') || got.starts_with("str:"), "{input:?}: {got}");
            continue;
        }
        if &got != want {
            bad.push(format!("{input:?}: ours {got}, PyYAML {want}"));
        }
    }
    let compared = inputs.len() - DOCUMENTED_DIFFS.len();
    eprintln!("YAML 1.1 vs PyYAML: {} / {compared} same ({} documented differences)", compared - bad.len(), DOCUMENTED_DIFFS.len());
    for b in &bad {
        eprintln!("DIFF {b}");
    }
    assert!(bad.is_empty());
}
