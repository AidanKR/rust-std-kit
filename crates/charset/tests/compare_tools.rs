//! Compares with Python `chardet` 7.7.0, `charset-normalizer` 3.5.3 and npm `jschardet`
//! 4.1.0 on cases built at test time by `gen_cases.py` (text from macOS's localization tables,
//! Readability's test pages and CPython's CJK test texts, encoded in each language's
//! encodings). A guess is right when decoding the bytes with it gives the text back.
//!
//! * Where all three tools are right, ours is right.
//! * Our right count stays at or above [`MIN_RIGHT`].
//!
//! Set `STDKIT_SKIP_CHARSET_TOOLS=1` to skip; otherwise missing tools or data fail the test.
//! `STDKIT_CHARSET_PER=<n>` sets samples per (language, encoding, size) (default 10),
//! `STDKIT_CHARSET_SEED=<n>` the sampling seed (default 7).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MIN_RIGHT: usize = 2152;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn run(program: &Path, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let mut w = child.stdin.take().unwrap();
    let text = stdin.to_string();
    let t = std::thread::spawn(move || w.write_all(text.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    t.join().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    String::from_utf8(out.stdout).unwrap()
}

const JS: &str = r#"
const j = require(process.argv[1] + "/jschardet"); const fs = require("fs");
const out = fs.readFileSync(0, "utf8").split("\n").filter(x => x).map(l => { const c = JSON.parse(l); c.js = j.detect(Buffer.from(c.bytes, "hex")).encoding; return JSON.stringify(c); });
process.stdout.write(out.join("\n") + "\n");
"#;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn guesses_vs_chardet_charset_normalizer_jschardet() {
    if std::env::var_os("STDKIT_SKIP_CHARSET_TOOLS").is_some() {
        return;
    }
    let py = root().join(".refs/json-repair-venv/bin/python");
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let per = std::env::var("STDKIT_CHARSET_PER").unwrap_or_else(|_| "10".into());
    let pages = root().join(".refs/readability/test/test-pages");
    let seed = std::env::var("STDKIT_CHARSET_SEED").unwrap_or_else(|_| "7".into());
    let cases = run(&py, &["-I", "-B", here.join("gen_cases.py").to_str().unwrap(), pages.to_str().unwrap(), &per, &seed], "");
    let cases = run("node".as_ref(), &["-e", JS, root().join(".refs/npm-charset/node_modules").to_str().unwrap()], &cases);
    let tools = run(&py, &["-I", "-B", here.join("tools.py").to_str().unwrap()], &cases);
    let mut table: BTreeMap<(String, String), [usize; 6]> = BTreeMap::new();
    let mut bad = Vec::new();
    let mut dump = Vec::new();
    for (c, t) in cases.lines().zip(tools.lines()) {
        let c = stdkit_json::from_str(c).unwrap();
        let t = stdkit_json::from_str(t).unwrap();
        let c = c.as_object().unwrap();
        let (lang, enc) = (c.get("lang").unwrap().as_str().unwrap(), c.get("enc").unwrap().as_str().unwrap());
        let bytes = unhex(c.get("bytes").unwrap().as_str().unwrap());
        let ok: Vec<&str> = c.get("ok").unwrap().as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        let right = |tool: &str| t.as_object().unwrap().get(tool).unwrap().as_array().unwrap()[1].as_bool().unwrap();
        let ours = stdkit_charset::detect(&bytes);
        let ours_right = ok.contains(&ours.encoding);
        let all = right("chardet") && right("charset_normalizer") && right("jschardet");
        let row = table.entry((lang.to_string(), enc.to_string())).or_default();
        row[0] += 1;
        row[1] += right("chardet") as usize;
        row[2] += right("charset_normalizer") as usize;
        row[3] += right("jschardet") as usize;
        row[4] += ours_right as usize;
        row[5] += all as usize;
        if !ours_right {
            dump.push(format!("{lang} {enc} {}B: ours {} ({:.3}, {:?}); chardet {}", bytes.len(), ours.encoding, ours.confidence, ours.language, t.as_object().unwrap().get("chardet").unwrap().as_array().unwrap()[0].as_str().unwrap_or("-")));
            if all {
                bad.push(dump.last().unwrap().clone());
            }
        }
    }
    eprintln!("{:<6} {:<11} {:>5} {:>8} {:>8} {:>9} {:>6} {:>9}", "lang", "encoding", "cases", "chardet", "c-norm", "jschardet", "ours", "all 3 ok");
    let mut total = [0usize; 6];
    for ((l, e), r) in &table {
        eprintln!("{l:<6} {e:<11} {:>5} {:>8} {:>8} {:>9} {:>6} {:>9}", r[0], r[1], r[2], r[3], r[4], r[5]);
        for k in 0..6 {
            total[k] += r[k];
        }
    }
    eprintln!("{:<6} {:<11} {:>5} {:>8} {:>8} {:>9} {:>6} {:>9}", "all", "", total[0], total[1], total[2], total[3], total[4], total[5]);
    if std::env::var_os("STDKIT_CHARSET_DUMP").is_some() {
        for d in &dump {
            eprintln!("WRONG {d}");
        }
    }
    for b in bad.iter().take(30) {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty(), "{} cases all tools get right and ours not", bad.len());
    assert!(total[4] >= MIN_RIGHT);
}
