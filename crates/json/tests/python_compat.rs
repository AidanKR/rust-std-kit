//! Compares this crate against CPython's `json` module on the same inputs.
//!
//! Requires `python3` on PATH. Set `STDKIT_SKIP_PYTHON=1` to skip explicitly;
//! otherwise a missing interpreter fails the test (so a pass always means
//! the comparison really ran).

use std::io::Write;
use std::process::{Command, Stdio};

use stdkit_json::{from_str, to_string_with, Map, SerializeOptions, Value};

/// Backslash, kept separate so no escape sequence appears literally in this file.
const BS: &str = "\\";

/// For each input line Python prints `ERR` or the hex of 5 `json.dumps` variants.
const SCRIPT: &str = r#"
import sys, json
out = []
for line in sys.stdin.read().split('\n'):
    if not line:
        continue
    s = bytes.fromhex(line[1:]).decode('utf-8')
    try:
        v = json.loads(s)
    except ValueError:
        out.append('ERR')
        continue
    res = [
        json.dumps(v),
        json.dumps(v, separators=(',', ':'), ensure_ascii=False),
        json.dumps(v, indent=2, ensure_ascii=False),
        json.dumps(v, indent=4, sort_keys=True),
        json.dumps(v, indent=0, separators=(' ;', '=')),
    ]
    out.append(' '.join(r.encode('utf-8', 'surrogatepass').hex() for r in res))
sys.stdout.write('\n'.join(out))
"#;

fn our_variants() -> [SerializeOptions; 5] {
    [
        SerializeOptions::default(),
        SerializeOptions::compact(),
        SerializeOptions::pretty(2),
        SerializeOptions::pretty(4).with_ensure_ascii(true).with_sort_keys(true),
        SerializeOptions::default().with_indent(Some(0)).with_separators(" ;", "="),
    ]
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> String {
    let bytes: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Runs the Python script over `inputs`; `None` if skipping is requested.
fn python_results(inputs: &[String]) -> Option<Vec<Option<Vec<String>>>> {
    if std::env::var_os("STDKIT_SKIP_PYTHON").is_some() {
        eprintln!("STDKIT_SKIP_PYTHON set: Python comparison skipped");
        return None;
    }
    let mut child = Command::new("python3")
        .args(["-I", "-c", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python3 not found (set STDKIT_SKIP_PYTHON=1 to skip)");
    let stdin: String = inputs.iter().map(|s| format!("x{}\n", hex(s.as_bytes()))).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "python failed");
    let text = String::from_utf8(out.stdout).unwrap();
    let rows: Vec<_> = text
        .split('\n')
        .map(|line| (line != "ERR").then(|| line.split(' ').map(unhex).collect()))
        .collect();
    assert_eq!(rows.len(), inputs.len());
    Some(rows)
}

fn compare(inputs: &[String]) -> usize {
    let Some(rows) = python_results(inputs) else { return 0 };
    let mut checked = 0;
    for (input, py) in inputs.iter().zip(rows) {
        let ours = from_str(input);
        match py {
            None => assert!(ours.is_err(), "Python rejects but we accept: {input:?} -> {ours:?}"),
            Some(expected) => {
                let v = ours.unwrap_or_else(|e| panic!("we reject but Python accepts: {input:?}: {e}"));
                for (opts, want) in our_variants().iter().zip(&expected) {
                    assert_eq!(&to_string_with(&v, opts), want, "input {input:?}, options {opts:?}");
                }
                // Python's output must parse back to the same value.
                assert_eq!(from_str(&expected[0]).unwrap(), v);
            }
        }
        checked += 1;
    }
    checked
}

fn esc(hex4: &str) -> String {
    format!("{BS}u{hex4}")
}

fn corpus() -> Vec<String> {
    let mut c: Vec<String> = [
        // valid scalars
        "null", "true", "false", "0", "-0", "1", "-1", "123456789",
        "9223372036854775807", "-9223372036854775808", "9223372036854775808",
        "18446744073709551615", "0.0", "-0.0", "1.5", "1e2", "1E2", "1e-7", "1.5e+300",
        "2.2250738585072014e-308", "5e-324", "0.1", "123456789.123456789", "1e16", "1e15",
        "1e22", "3.14159", "-1.5E-10", "100e-2",
        r#""""#, r#""abc""#, "\"한글 😀\"",
        // structures
        "[]", "{}", "[[],{},[{}]]", "[1,[2,[3,[4]]]]",
        r#"{"a":1,"b":[true,false,null],"c":{"d":"e"}}"#,
        r#"{"a":1,"b":2,"a":3}"#,
        " \t\n\r[ 1 , 2 ]\n ",
        r#"{"z":1,"A":2,"é":3,"😀":4,"":5}"#,
        // invalid
        "", " ", "[1,]", r#"{"a":1,}"#, "[1 2]", r#"{"a" 1}"#, "{a:1}", "'a'", "01", "1.",
        ".5", "-", "+1", "1e", "1e+", "tru", "nul", "nulll", "truefalse", "[", "]", "{",
        "\"abc", "[1]x", "{}{}", "//c\n1", "[,1]", "{,}", r#"{"a":}"#, "[-]", "-01", "1.e3",
        "\u{feff}[]", "\"a\tb\"", "\"a\nb\"", "\"\u{0}\"",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    // escapes, built at runtime
    c.push(format!("\"{BS}\"{BS}{BS}{BS}/{BS}b{BS}f{BS}n{BS}r{BS}t\""));
    for h in ["00e9", "0000", "001f", "007f", "0041", "ffff", "FFFE", "2028"] {
        c.push(format!("\"{}\"", esc(h)));
    }
    c.push(format!("\"{}{}\"", esc("d83d"), esc("de00")));
    c.push(format!("\"{}{}\"", esc("DBFF"), esc("DFFF")));
    c.push(format!("{{\"k{BS}n\":\"v{}\"}}", esc("00e9")));
    c.push("\"\u{7f}\u{80}\u{ff}\u{10ffff}\"".into());
    for bad in [format!("\"{BS}x\""), format!("\"{BS}u12\""), format!("\"{BS}u12G4\""), format!("\"{BS}\"")] {
        c.push(bad);
    }
    c
}

#[test]
fn corpus_matches_python() {
    let n = compare(&corpus());
    eprintln!("compared {n} corpus inputs with Python");
}

/// Small xorshift PRNG so the test needs no external crate and is reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn string(&mut self) -> String {
        const POOL: &[char] = &[
            'a', 'Z', '0', ' ', '"', '\\', '/', '\n', '\t', '\u{0}', '\u{1f}', '\u{7f}', 'é', '한',
            '😀', '\u{2028}', '\u{fffd}', '\u{ffff}', '\u{10ffff}', '~',
        ];
        (0..self.below(8)).map(|_| POOL[self.below(POOL.len() as u64) as usize]).collect()
    }
    fn float(&mut self) -> f64 {
        loop {
            let f = match self.below(3) {
                0 => f64::from_bits(self.next()),
                1 => (self.next() as i64 as f64) / 1e6,
                _ => (self.below(2000) as f64 - 1000.0) / 8.0,
            };
            if f.is_finite() {
                return f;
            }
        }
    }
    fn value(&mut self, depth: u32) -> Value {
        let kinds = if depth == 0 { 6 } else { 8 };
        match self.below(kinds) {
            0 => Value::Null,
            1 => Value::Bool(self.below(2) == 1),
            2 => Value::from(self.next() as i64 >> self.below(64)),
            3 => Value::from(self.next() | (1 << 63)),
            4 => Value::from(self.float()),
            5 => Value::from(self.string()),
            6 => (0..self.below(5)).map(|_| self.value(depth - 1)).collect(),
            _ => {
                let mut m = Map::new();
                for _ in 0..self.below(5) {
                    let k = self.string();
                    m.insert(k, self.value(depth - 1));
                }
                m.into()
            }
        }
    }
}

#[test]
fn random_values_match_python() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let opts = [SerializeOptions::default(), SerializeOptions::compact(), SerializeOptions::pretty(2)];
    let inputs: Vec<String> =
        (0..600).map(|i| to_string_with(&rng.value(4), &opts[i % opts.len()])).collect();
    let n = compare(&inputs);
    eprintln!("compared {n} random documents with Python");
}

#[test]
fn random_floats_match_python_repr() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    let floats: Value = (0..50_000).map(|_| rng.float()).collect();
    let n = compare(&[stdkit_json::to_string(&floats)]);
    eprintln!("compared {} float arrays (50000 floats) with Python", n);
}

/// Inputs Python accepts but this crate deliberately rejects (see crate docs).
#[test]
fn documented_differences_are_real() {
    let inputs: Vec<String> = ["NaN", "Infinity", "-Infinity", "1e400", "[NaN]"]
        .iter()
        .map(|s| s.to_string())
        .chain([format!("\"{}\"", esc("d800")), format!("\"{}\"", esc("dc00"))])
        .collect();
    let Some(rows) = python_results(&inputs) else { return };
    for (input, py) in inputs.iter().zip(rows) {
        assert!(py.is_some(), "Python accepts {input:?}");
        assert!(from_str(input).is_err(), "we reject {input:?}");
    }
    // Big integers: Python keeps them exact, we fall back to f64.
    let big = "123456789012345678901234567890";
    let Some(rows) = python_results(&[big.to_string()]) else { return };
    assert_eq!(rows[0].as_ref().unwrap()[0], big);
    assert_eq!(stdkit_json::to_string(&from_str(big).unwrap()), "1.2345678901234568e+29");
}
