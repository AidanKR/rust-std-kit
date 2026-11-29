//! Compares core-schema scalar resolution with npm `yaml` 2.9.1 (YAML 1.2 core schema).
//!
//! Needs `node` and `<workspace>/.refs/npm-yaml/node_modules/yaml`. Missing either fails
//! the test unless `STDKIT_SKIP_NPM=1` is set.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use stdkit_yaml::Yaml;

const SCRIPT: &str = r#"
const YAML = require(process.argv[1]);
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(l => l.length > 0);
const out = lines.map(l => {
  const v = YAML.parse(Buffer.from(l.slice(1), 'hex').toString('utf8'));
  if (v === null) return 'null';
  if (typeof v === 'number') return 'number:' + (Number.isNaN(v) ? 'NaN' : String(v));
  return typeof v + ':' + String(v);
});
process.stdout.write(out.join('\n'));
"#;

fn describe(y: &Yaml) -> String {
    match y {
        Yaml::Null => "null".into(),
        Yaml::Bool(b) => format!("boolean:{b}"),
        Yaml::Int(i) => format!("number:{}", js_number(*i as f64)),
        Yaml::Float(f) => format!("number:{}", js_number(*f)),
        Yaml::String(s) => format!("string:{s}"),
        other => format!("other:{other:?}"),
    }
}

/// JavaScript `String(number)`: shortest round-trip digits, plain notation for 1e-7 <= |x| < 1e21.
fn js_number(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if f == 0.0 {
        return "0".into();
    }
    let sci = format!("{:e}", f.abs());
    let (m, e) = sci.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    let digits: String = m.chars().filter(|c| *c != '.').collect();
    let sign = if f < 0.0 { "-" } else { "" };
    let body = if (0..21).contains(&e) {
        let int_len = e as usize + 1;
        if digits.len() <= int_len {
            format!("{digits}{}", "0".repeat(int_len - digits.len()))
        } else {
            format!("{}.{}", &digits[..int_len], &digits[int_len..])
        }
    } else if (-7..0).contains(&e) {
        format!("0.{}{digits}", "0".repeat((-e - 1) as usize))
    } else {
        let mant = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
        format!("{mant}e{}{e}", if e > 0 { "+" } else { "" })
    };
    format!("{sign}{body}")
}

const CORPUS: &[&str] = &[
    "null", "Null", "NULL", "nULL", "~", "", "true", "True", "TRUE", "tRUE", "false", "False",
    "FALSE", "yes", "no", "on", "off", "y", "n", "Yes", "0", "-0", "+0", "007", "+12", "-12",
    "0o17", "0o8", "0o", "0x1F", "0x1f", "0X1F", "0xg", "0x", "1_000", "1e3", "1E3", "1e-3",
    "1.", "-1.5", "+.5", ".5", "1.e3", "0.", ".", "-.", "1e", "e3", "+", ".inf", ".Inf",
    ".INF", "-.inf", "+.inf", "-.Inf", ".NaN", ".nan", ".NAN", "nan", "inf", "Infinity",
    "9223372036854775807", "-9223372036854775808", "9223372036854775808",
    "99999999999999999999", "0x7fffffffffffffff", "0o777777777777777777777", "12:30",
    "2001-12-14", "0b101", "3.14", "6.8523015e+5", "685.230_15e+03", "1_0.5", "0.1",
    "123456789012345678", "1e400", "-1e400", "1.5e-400", "hello", "hello world",
];

#[test]
fn scalar_resolution_matches_npm_yaml() {
    let module = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs/npm-yaml/node_modules/yaml");
    if std::env::var_os("STDKIT_SKIP_NPM").is_some() {
        eprintln!("STDKIT_SKIP_NPM set: npm yaml comparison skipped");
        return;
    }
    assert!(module.is_dir(), "npm yaml not found at {module:?} (set STDKIT_SKIP_NPM=1 to skip)");
    let mut child = Command::new("node")
        .args(["-e", SCRIPT, module.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node not found (set STDKIT_SKIP_NPM=1 to skip)");
    let input: String = CORPUS.iter().map(|s| format!("x{}\n", s.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "node failed");
    let text = String::from_utf8(out.stdout).unwrap();
    let theirs: Vec<&str> = text.split('\n').collect();
    let corpus = CORPUS;
    assert_eq!(theirs.len(), corpus.len());
    let mut bad = Vec::new();
    for (s, want) in corpus.iter().zip(theirs) {
        let got = describe(&stdkit_yaml::load(s).unwrap());
        if got != want {
            bad.push(format!("{s:?}: ours {got}, npm {want}"));
        }
    }
    eprintln!("npm yaml scalar resolution: {} / {} same", corpus.len() - bad.len(), corpus.len());
    for b in &bad {
        eprintln!("DIFF {b}");
    }
    assert!(bad.is_empty());
}
