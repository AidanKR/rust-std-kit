//! CP949 / EUC-KR decoding and encoding against Python 3.12's `cp949` and `euc_kr` codecs (strict), on
//! every 1- and 2-byte sequence, every EUC-KR make-up sequence (`A4D4 A4xx A4yy A4zz`, xx,
//! yy, zz in 0xA1..=0xFE), and Korean text (macOS localization strings) encoded both ways.
//!
//! Set `STDKIT_SKIP_CHARSET_TOOLS=1` to skip; otherwise a missing Python fails the test.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The cases in a fixed order (Python builds the same list).
fn cases() -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = (0..=255u8).map(|b| vec![b]).collect();
    for a in 0x80..=0xFFu8 {
        for b in 0..=0xFFu8 {
            v.push(vec![a, b]);
        }
    }
    for x in 0xA1..=0xFEu8 {
        for y in 0xA1..=0xFEu8 {
            for z in 0xA1..=0xFEu8 {
                v.push(vec![0xA4, 0xD4, 0xA4, x, 0xA4, y, 0xA4, z]);
            }
        }
    }
    v.push(vec![0xA4, 0xD4, 0xA4, 0xA1, 0xA4, 0xBF]);
    v.push(vec![0xA4, 0xD4, 0xA3, 0xA1, 0xA4, 0xBF, 0xA4, 0xD4]);
    v
}

const PY: &str = r#"
import sys
cases = [bytes([b]) for b in range(256)]
cases += [bytes([a, b]) for a in range(0x80, 0x100) for b in range(256)]
cases += [bytes([0xA4, 0xD4, 0xA4, x, 0xA4, y, 0xA4, z]) for x in range(0xA1, 0xFF) for y in range(0xA1, 0xFF) for z in range(0xA1, 0xFF)]
cases += [bytes.fromhex("a4d4a4a1a4bf"), bytes.fromhex("a4d4a3a1a4bfa4d4")]
out = []
for codec in ("cp949", "euc_kr"):
    for c in cases:
        try:
            out.append(c.decode(codec).encode("utf-8").hex())
        except UnicodeDecodeError:
            out.append("-")
sys.stdout.write("\n".join(out) + "\n")
"#;

const PY_TEXT: &str = r#"
import glob, plistlib, sys
text = []
for f in sorted(glob.glob("/System/Library/CoreServices/*.app/Contents/Resources/*.loctable") + glob.glob("/System/Applications/*.app/Contents/Resources/*.loctable")):
    try:
        d = plistlib.load(open(f, "rb"))
    except Exception:
        continue
    kv = d.get("ko")
    if isinstance(kv, dict):
        text += [v for k, v in sorted(kv.items()) if isinstance(v, str)]
for codec in ("cp949", "euc_kr"):
    n = 0
    for s in text:
        try:
            b = s.encode(codec)
        except UnicodeEncodeError:
            continue
        n += 1
        print(codec, b.hex(), s.encode("utf-8").hex())
"#;

fn run(script: &str) -> String {
    let py = root().join(".refs/json-repair-venv/bin/python");
    let child = Command::new(&py).args(["-I", "-B", "-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap_or_else(|e| panic!("{py:?}: {e}"));
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_short_sequence_and_make_up_equals_python() {
    if std::env::var_os("STDKIT_SKIP_CHARSET_TOOLS").is_some() {
        return;
    }
    let cases = cases();
    let theirs = run(PY);
    let theirs: Vec<&str> = theirs.lines().collect();
    assert_eq!(theirs.len(), cases.len() * 2);
    let mut bad = Vec::new();
    let (mut decoded, mut rejected) = (0, 0);
    for (k, codec) in ["cp949", "euc_kr"].iter().enumerate() {
        for (i, c) in cases.iter().enumerate() {
            let ours = stdkit_charset::decode_with(c, codec).map_or("-".to_string(), |s| hex(&s));
            let want = theirs[k * cases.len() + i];
            if ours == "-" { rejected += 1 } else { decoded += 1 }
            if ours != want && bad.len() < 20 {
                bad.push(format!("{codec} {:02x?}: ours {ours}, python {want}", c));
            }
        }
    }
    eprintln!("sequences {} per codec, both codecs: decoded {decoded}, rejected {rejected}, differ {}", cases.len(), bad.len());
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}

#[test]
fn korean_text_equals_python() {
    if std::env::var_os("STDKIT_SKIP_CHARSET_TOOLS").is_some() {
        return;
    }
    let out = run(PY_TEXT);
    let (mut n, mut bad) = (0, 0);
    for l in out.lines() {
        let mut p = l.split(' ');
        let (codec, b, want) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
        let bytes: Vec<u8> = (0..b.len()).step_by(2).map(|i| u8::from_str_radix(&b[i..i + 2], 16).unwrap()).collect();
        n += 1;
        if stdkit_charset::decode_with(&bytes, codec).map(|s| hex(&s)).as_deref() != Some(want) {
            bad += 1;
        }
    }
    eprintln!("korean strings decoded: {n}, differ {bad}");
    assert!(n > 1000 && bad == 0);
    let _ = std::io::stdout().flush();
}

/// Every scalar value up to U+FFFF and every 97th above, then the Korean strings (and the
/// ones Python cannot encode), encoded with both codecs.
const PY_ENCODE: &str = r#"
import glob, plistlib, sys
cases = [chr(c) for c in range(0x110000) if not 0xD800 <= c < 0xE000 and (c <= 0xFFFF or c % 97 == 0)]
for f in sorted(glob.glob("/System/Library/CoreServices/*.app/Contents/Resources/*.loctable") + glob.glob("/System/Applications/*.app/Contents/Resources/*.loctable")):
    try:
        d = plistlib.load(open(f, "rb"))
    except Exception:
        continue
    kv = d.get("ko")
    if isinstance(kv, dict):
        cases += [v for k, v in sorted(kv.items()) if isinstance(v, str)]
out = []
for codec in ("cp949", "euc_kr"):
    for s in cases:
        try:
            b = s.encode(codec).hex()
        except UnicodeEncodeError:
            b = "-"
        out.append(codec + " " + s.encode("utf-8").hex() + " " + b)
sys.stdout.write("\n".join(out) + "\n")
"#;

#[test]
fn encoding_equals_python_and_round_trips() {
    if std::env::var_os("STDKIT_SKIP_CHARSET_TOOLS").is_some() {
        return;
    }
    let out = run(PY_ENCODE);
    let unhex = |s: &str| -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() };
    let (mut n, mut encoded, mut rejected, mut bad, mut trip) = (0, 0, 0, Vec::new(), 0);
    for l in out.lines() {
        let mut p = l.split(' ');
        let (codec, text, want) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
        let text = String::from_utf8(unhex(text)).unwrap();
        let ours = stdkit_charset::encode_with(&text, codec);
        let got = ours.as_ref().map_or("-".to_string(), |b| b.iter().map(|x| format!("{x:02x}")).collect());
        n += 1;
        if got == "-" { rejected += 1 } else { encoded += 1 }
        if got != want && bad.len() < 20 {
            bad.push(format!("{codec} {text:?}: ours {got}, python {want}"));
        }
        if let Some(b) = ours {
            // U+3164 HANGUL FILLER is A4D4 in EUC-KR, which Python (and we) read only as the
            // start of a make-up sequence: Python does not round-trip it either.
            let filler = codec == "euc_kr" && text == "\u{3164}";
            if !filler && stdkit_charset::decode_with(&b, codec).as_deref() != Some(text.as_str()) {
                trip += 1;
                eprintln!("TRIP {codec} {text:?} {b:02x?}");
            }
        }
    }
    eprintln!("encode cases {n} (both codecs): encoded {encoded}, rejected {rejected}, differ {}, round trip failed {trip}", bad.len());
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(n > 100_000 && bad.is_empty() && trip == 0);
}
