//! Emitter checks: dump → load gives the same value, in this crate and in
//! npm `yaml` 2.9.1 (YAML 1.2) and PyYAML 6.0.3 (YAML 1.1).
//!
//! External tools live in `<workspace>/.refs` (`npm-yaml`, `pyyaml-venv`, `yaml-test-suite`).
//! A missing tool fails the test unless `STDKIT_SKIP_NPM=1` / `STDKIT_SKIP_PYYAML=1` /
//! `STDKIT_SKIP_SUITE=1` is set.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use stdkit_json::{Map as JMap, Number, Value as Json};
use stdkit_yaml::{dump, dump_all, load, load_all, Yaml};

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

/// Equality that treats NaN as equal to NaN.
fn same(a: &Yaml, b: &Yaml) -> bool {
    match (a, b) {
        (Yaml::Float(x), Yaml::Float(y)) => x == y || (x.is_nan() && y.is_nan()),
        (Yaml::Seq(x), Yaml::Seq(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Yaml::Map(x), Yaml::Map(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|((k1, v1), (k2, v2))| same(k1, k2) && same(v1, v2))
        }
        (Yaml::Tagged(t1, x), Yaml::Tagged(t2, y)) => t1 == t2 && same(x, y),
        _ => a == b,
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn string(&mut self) -> String {
        const WHOLE: &[&str] = &[
            "", " ", "yes", "No", "on", "OFF", "y", "n", "null", "~", "true", "1", "-1", "0o7", "0x1F", "1e3", ".inf",
            ".nan", "-", "- a", "? x", ": x", "a: b", "a #b", "#c", "[x]", "{x}", "'", "\"", "&a", "*a", "!t", "|",
            ">", "%", "@", "`", "---", "...", "a\nb", "a\n", "\n", " lead", "trail ", "tab\there", "\t", "12:30",
            "2001-12-14", "1_000", "+1", ".5", "1.", "=", "<<", "a,b", "a:", "key: value # c", "plain text",
        ];
        const CHARS: &[char] = &[
            'a', 'Z', '0', ' ', ':', '#', '-', '\'', '"', '\\', '\n', '\t', '\r', '\u{0}', '\u{7}', '\u{1b}',
            '\u{7f}', '\u{85}', '\u{a0}', '\u{2028}', '\u{feff}', 'é', '한', '😀', '\u{fffd}', '\u{10ffff}',
        ];
        if self.below(3) == 0 {
            return WHOLE[self.below(WHOLE.len())].to_string();
        }
        (0..self.below(10)).map(|_| CHARS[self.below(CHARS.len())]).collect()
    }
    fn float(&mut self) -> f64 {
        match self.below(6) {
            0 => f64::INFINITY,
            1 => f64::NEG_INFINITY,
            2 => {
                let f = f64::from_bits(self.next());
                if f.is_nan() { 0.5 } else { f.clamp(-1e300, 1e300) }
            }
            3 => (self.next() as i64 as f64) / 1e6,
            _ => (self.below(2000) as f64 - 1000.0) / 8.0,
        }
    }
    /// `portable`: string keys only and no NaN, so external tools can represent it as JSON.
    fn value(&mut self, depth: u32, portable: bool) -> Yaml {
        match self.below(if depth == 0 { 6 } else { 9 }) {
            0 => Yaml::Null,
            1 => Yaml::Bool(self.below(2) == 1),
            2 => Yaml::Int(self.next() as i64 >> self.below(64)),
            3 => Yaml::Float(if !portable && self.below(10) == 0 { f64::NAN } else { self.float() }),
            4 | 5 => Yaml::String(self.string()),
            6 => Yaml::Seq((0..self.below(4)).map(|_| self.value(depth - 1, portable)).collect()),
            7 if !portable && self.below(3) == 0 => {
                let tag = ["!local", "!!binary", "tag:example.com,2000:x", "!with%20space"][self.below(4)];
                // A non-core tag on a scalar always loads as a string, so only strings go inside.
                let inner = match self.value(depth - 1, portable) {
                    c @ (Yaml::Seq(_) | Yaml::Map(_)) => c,
                    _ => Yaml::String(self.string()),
                };
                Yaml::Tagged(tag.to_string(), Box::new(inner))
            }
            _ => {
                let mut entries: Vec<(Yaml, Yaml)> = Vec::new();
                for _ in 0..self.below(4) {
                    let k = if portable || self.below(3) > 0 { Yaml::String(self.string()) } else { self.value(depth - 1, true) };
                    if matches!(k, Yaml::Float(_)) || entries.iter().any(|(e, _)| *e == k) {
                        continue;
                    }
                    entries.push((k, self.value(depth - 1, portable)));
                }
                Yaml::Map(entries)
            }
        }
    }
}

#[test]
fn suite_documents_round_trip() {
    let root = refs().join("yaml-test-suite");
    if !root.is_dir() {
        assert!(std::env::var_os("STDKIT_SKIP_SUITE").is_some(), "yaml-test-suite not found at {root:?}");
        return;
    }
    let mut checked = 0;
    let mut dirs: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(&root).unwrap() {
        let p = e.unwrap().path();
        if p.join("in.yaml").exists() {
            dirs.push(p);
        } else if p.is_dir() {
            dirs.extend(std::fs::read_dir(&p).unwrap().map(|s| s.unwrap().path()).filter(|s| s.join("in.yaml").exists()));
        }
    }
    for d in dirs {
        if d.join("error").exists() {
            continue;
        }
        let Ok(docs) = load_all(&std::fs::read_to_string(d.join("in.yaml")).unwrap()) else { continue };
        let text = dump_all(&docs);
        let back = load_all(&text).unwrap_or_else(|e| panic!("{d:?}: reload failed: {e}\n{text}"));
        assert!(docs.len() == back.len() && docs.iter().zip(&back).all(|(a, b)| same(a, b)), "{d:?}\n{text}");
        checked += 1;
    }
    eprintln!("suite documents round-tripped: {checked}");
    assert!(checked > 250);
}

#[test]
fn random_values_round_trip() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for i in 0..3000 {
        let y = rng.value(3, false);
        let text = dump(&y);
        let back = load(&text).unwrap_or_else(|e| panic!("case {i}: {e}\n{text}\n{y:?}"));
        assert!(same(&y, &back), "case {i}:\n{text}\nwant {y:?}\ngot  {back:?}");
    }
}

/// JSON form shared with the external scripts: non-finite floats become {"$f": "..."}.
fn to_json(y: &Yaml, keep_int_kind: bool) -> Json {
    match y {
        Yaml::Null => Json::Null,
        Yaml::Bool(b) => Json::Bool(*b),
        Yaml::Int(i) if keep_int_kind => Json::Number(Number::from_i64(*i)),
        Yaml::Int(i) => Json::from(*i as f64),
        Yaml::Float(f) if f.is_finite() => Json::Number(Number::from_f64(*f).unwrap()),
        Yaml::Float(f) => {
            let name = if f.is_nan() { "NaN" } else if *f > 0.0 { "Infinity" } else { "-Infinity" };
            let mut m = JMap::new();
            m.insert("$f", name);
            Json::Object(m)
        }
        Yaml::String(s) => Json::String(s.clone()),
        Yaml::Seq(v) => v.iter().map(|x| to_json(x, keep_int_kind)).collect(),
        Yaml::Map(m) => Json::Object(m.iter().map(|(k, v)| (k.as_str().unwrap(), to_json(v, keep_int_kind))).collect()),
        Yaml::Tagged(..) => unreachable!("portable values have no tags"),
    }
}

/// Numbers compared by value (JS has one number type); everything else exactly.
fn json_same(a: &Json, b: &Json, by_value: bool) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) if by_value => x.as_f64() == y.as_f64(),
        (Json::Array(x), Json::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_same(p, q, by_value)),
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| json_same(v, w, by_value)))
        }
        _ => a == b,
    }
}

fn run_external(program: &Path, args: &[&str], docs: &[String]) -> Vec<Json> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let input: String = docs.iter().map(|d| format!("x{}\n", d.bytes().map(|b| format!("{b:02x}")).collect::<String>())).collect();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    String::from_utf8(out.stdout).unwrap().lines().map(|l| stdkit_json::from_str(l).unwrap()).collect()
}

fn external_compare(name: &str, program: &Path, args: &[&str], by_value: bool) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let values: Vec<Yaml> = (0..1500).map(|_| rng.value(3, true)).collect();
    let docs: Vec<String> = values.iter().map(dump).collect();
    let theirs = run_external(program, args, &docs);
    assert_eq!(theirs.len(), docs.len());
    let mut bad = 0;
    for ((y, text), t) in values.iter().zip(&docs).zip(&theirs) {
        let ours = to_json(y, !by_value);
        if !json_same(&ours, t, by_value) {
            bad += 1;
            if bad <= 10 {
                eprintln!("DIFF {name}:\n{text}ours   {ours}\ntheirs {t}");
            }
        }
    }
    eprintln!("{name}: {} / {} documents read back the same", docs.len() - bad, docs.len());
    assert_eq!(bad, 0);
}

const NODE_SCRIPT: &str = r#"
const YAML = require(process.argv[1]);
const lines = require('fs').readFileSync(0, 'utf8').split('\n').filter(l => l.length > 0);
const enc = (k, v) => (typeof v === 'number' && !Number.isFinite(v)) ? { '$f': String(v) } : v;
process.stdout.write(lines.map(l => JSON.stringify(YAML.parse(Buffer.from(l.slice(1), 'hex').toString('utf8')), enc)).join('\n'));
"#;

const PY_SCRIPT: &str = r#"
import sys, json, math, yaml
def enc(v):
    if isinstance(v, float) and not math.isfinite(v):
        return {'$f': 'NaN' if math.isnan(v) else ('Infinity' if v > 0 else '-Infinity')}
    if isinstance(v, list):
        return [enc(x) for x in v]
    if isinstance(v, dict):
        return {k: enc(x) for k, x in v.items()}
    if v is None or isinstance(v, (bool, int, float, str)):
        return v
    return {'$other': repr(v)}
out = []
for line in sys.stdin.read().split('\n'):
    if line:
        out.append(json.dumps(enc(yaml.safe_load(bytes.fromhex(line[1:]).decode('utf-8')))))
sys.stdout.write('\n'.join(out))
"#;

#[test]
fn npm_yaml_reads_our_output() {
    if std::env::var_os("STDKIT_SKIP_NPM").is_some() {
        return;
    }
    let module = refs().join("npm-yaml/node_modules/yaml");
    assert!(module.is_dir(), "npm yaml not found at {module:?} (set STDKIT_SKIP_NPM=1 to skip)");
    external_compare("npm yaml 2.9.1", Path::new("node"), &["-e", NODE_SCRIPT, module.to_str().unwrap()], true);
}

#[test]
fn pyyaml_reads_our_output() {
    if std::env::var_os("STDKIT_SKIP_PYYAML").is_some() {
        return;
    }
    let python = refs().join("pyyaml-venv/bin/python");
    assert!(python.exists(), "PyYAML venv not found at {python:?} (set STDKIT_SKIP_PYYAML=1 to skip)");
    external_compare("PyYAML 6.0.3", &python, &["-I", "-c", PY_SCRIPT], false);
}
