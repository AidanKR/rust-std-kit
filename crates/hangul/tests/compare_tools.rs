//! Compares every function with npm `es-hangul` 2.4.0, run live in Node from
//! `<workspace>/.refs/npm-hangul`, on:
//!
//! * every Unicode scalar value in the Basic Multilingual Plane as a one-character string,
//!   and every 97th one above it;
//! * every syllable followed by every compatibility jamo, and every pair and triple of
//!   compatibility jamo (with a space, `a` and a sample of syllables), for `assemble`,
//!   `removeLastCharacter` and the particles;
//! * Korean sentences from macOS's own Korean localization strings, and the same with
//!   combining marks and other scripts mixed in;
//! * numbers: 0..=100,000, powers of ten and their neighbours up to 1e21, decimals,
//!   negatives and the infinities, and amounts as text.
//!
//! Results are compared as UTF-8 text; where es-hangul throws, we must return `Err`/`None`
//! (and for `InvalidHangul`, the same message).
//!
//! Left out on purpose: inputs whose last character is outside the BMP for
//! `removeLastCharacter` (es-hangul removes half of a UTF-16 surrogate pair, which a Rust
//! string cannot hold), and numbers where JavaScript prints exponent form (es-hangul returns
//! text with "undefined" and "NaN" in it there; we return `None`).
//!
//! Set `STDKIT_SKIP_HANGUL_TOOLS=1` to skip; otherwise a missing Node or es-hangul fails.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use stdkit_hangul as h;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

const NODE: &str = r#"
const h = require("es-hangul");
const dec = (x) => Buffer.from(x, "hex").toString("utf8");
const hex = (s) => Buffer.from(s, "utf8").toString("hex");
const num = (s) => s === "inf" ? Infinity : s === "-inf" ? -Infinity : s === "NaN" ? NaN : Number(s);
const run = (f, a) => {
  switch (f) {
    case "dis": return h.disassemble(a[0]);
    case "grp": return JSON.stringify(h.disassembleToGroups(a[0]));
    case "dcc": { const r = h.disassembleCompleteCharacter(a[0]); return r === undefined ? "undefined" : `${r.choseong}|${r.jungseong}|${r.jongseong}`; }
    case "cho?": return String(h.canBeChoseong(a[0]));
    case "jung?": return String(h.canBeJungseong(a[0]));
    case "jong?": return String(h.canBeJongseong(a[0]));
    case "cv": return h.combineVowels(a[0], a[1]);
    case "cc": return h.combineCharacter(a[0], a[1], a[2]);
    case "bat": return String(h.hasBatchim(a[0], a[1] === "any" ? undefined : { only: a[1] }));
    case "rlc": return h.removeLastCharacter(a[0]);
    case "asm": return h.assemble(a);
    case "gc": return h.getChoseong(a[0], { keepNonHangul: a[1] === "1" });
    case "gju": return h.getJungseong(a[0]);
    case "gjo": return h.getJongseong(a[0]);
    case "josa": return h.josa(a[0], a[1]);
    case "pick": return h.josa.pick(a[0], a[1]);
    case "n2h": return h.numberToHangul(num(a[0]), { spacing: a[1] === "1" });
    case "n2m": return h.numberToHangulMixed(num(a[0]), { spacing: a[1] === "1" });
    case "amt": return h.amountToHangul(a[0]);
    case "susa": return h.susa(Number(a[0]), a[1] === "1");
    case "seo": return h.seosusa(Number(a[0]));
    case "days": return h.days(Number(a[0]));
    case "qa": return h.convertQwertyToAlphabet(a[0]);
    case "qh": return h.convertQwertyToHangul(a[0]);
    case "hq": return h.convertHangulToQwerty(a[0]);
    case "sp": return h.standardizePronunciation(a[0], { hardConversion: a[1] === "1" });
    case "rom": return h.romanize(a[0]);
  }
  throw new Error("unknown " + f);
};
const out = [];
for (const line of require("fs").readFileSync(0, "utf8").split("\n")) {
  if (!line) continue;
  const [f, ...rest] = line.split("\t");
  const a = rest.map(dec);
  try { out.push(hex(String(run(f, a)))); } catch (e) { out.push("!" + hex(String(e.message))); }
}
process.stdout.write(out.join("\n") + "\n");
"#;

/// Our answer, in the same form: hex of the text, or `!` + hex of the error message
/// (`!` alone for `None`).
fn ours(f: &str, a: &[String]) -> String {
    let s = |r: String| hex(&r);
    let o = |r: Option<String>| r.map_or("!".to_string(), |r| hex(&r));
    let e = |r: Result<String, h::InvalidHangul>| r.map_or_else(|e| format!("!{}", hex(e.message())), |r| hex(&r));
    let flag = |i: usize| a[i] == "1";
    match f {
        "dis" => s(h::disassemble(&a[0])),
        "grp" => s(json_groups(&h::disassemble_to_groups(&a[0]))),
        "dcc" => s(a[0].chars().next().and_then(h::disassemble_complete_character).map_or("undefined".into(), |x| {
            format!("{}|{}|{}", x.choseong, x.jungseong, x.jongseong)
        })),
        "cho?" => s(h::can_be_choseong(&a[0]).to_string()),
        "jung?" => s(h::can_be_jungseong(&a[0]).to_string()),
        "jong?" => s(h::can_be_jongseong(&a[0]).to_string()),
        "cv" => s(h::combine_vowels(&a[0], &a[1])),
        "cc" => e(h::combine_character(&a[0], &a[1], &a[2]).map(String::from)),
        "bat" => {
            let only = match a[1].as_str() {
                "single" => h::Batchim::Single,
                "double" => h::Batchim::Double,
                _ => h::Batchim::Any,
            };
            s(h::has_batchim(&a[0], only).to_string())
        }
        "rlc" => s(h::remove_last_character(&a[0])),
        "asm" => e(h::assemble(&a.iter().map(String::as_str).collect::<Vec<_>>())),
        "gc" => s(h::get_choseong(&a[0], flag(1))),
        "gju" => s(h::get_jungseong(&a[0])),
        "gjo" => s(h::get_jongseong(&a[0])),
        "josa" => s(h::josa(&a[0], h::Josa::from_option(&a[1]).unwrap())),
        "pick" => s(h::josa_pick(&a[0], h::Josa::from_option(&a[1]).unwrap()).to_string()),
        "n2h" => o(h::number_to_hangul(num(&a[0]), flag(1))),
        "n2m" => o(h::number_to_hangul_mixed(num(&a[0]), flag(1))),
        "amt" => o(h::amount_to_hangul(&a[0])),
        "susa" => o(h::susa(a[0].parse().unwrap(), flag(1))),
        "seo" => o(h::seosusa(a[0].parse().unwrap())),
        "days" => o(h::days(a[0].parse().unwrap())),
        "qa" => s(h::convert_qwerty_to_alphabet(&a[0])),
        "qh" => e(h::convert_qwerty_to_hangul(&a[0])),
        "hq" => s(h::convert_hangul_to_qwerty(&a[0])),
        "sp" => e(h::standardize_pronunciation(&a[0], flag(1))),
        "rom" => e(h::romanize(&a[0])),
        _ => unreachable!("{f}"),
    }
}

fn num(s: &str) -> f64 {
    match s {
        "inf" => f64::INFINITY,
        "-inf" => f64::NEG_INFINITY,
        _ => s.parse().unwrap(),
    }
}

/// `JSON.stringify` of a list of lists of one-character strings.
fn json_groups(g: &[Vec<char>]) -> String {
    let esc = |c: char| match c {
        '"' => "\\\"".to_string(),
        '\\' => "\\\\".to_string(),
        '\u{8}' => "\\b".to_string(),
        '\u{c}' => "\\f".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        c if (c as u32) < 0x20 => format!("\\u{:04x}", c as u32),
        c => c.to_string(),
    };
    let inner: Vec<String> = g
        .iter()
        .map(|grp| format!("[{}]", grp.iter().map(|&c| format!("\"{}\"", esc(c))).collect::<Vec<_>>().join(",")))
        .collect();
    format!("[{}]", inner.join(","))
}

/// Korean strings from macOS's Korean localization tables.
fn korean_text() -> Vec<String> {
    let py = r#"
import glob, plistlib
seen = set()
for f in sorted(glob.glob("/System/Library/CoreServices/*.app/Contents/Resources/*.loctable") + glob.glob("/System/Applications/*.app/Contents/Resources/*.loctable")):
    try:
        d = plistlib.load(open(f, "rb"))
    except Exception:
        continue
    kv = d.get("ko")
    if isinstance(kv, dict):
        for k, v in sorted(kv.items()):
            if isinstance(v, str) and v not in seen and "\n" not in v and "\t" not in v:
                seen.add(v)
                print(v.encode("utf-8").hex())
"#;
    let out = Command::new("python3").args(["-I", "-c", py]).output().expect("python3");
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| String::from_utf8((0..l.len()).step_by(2).map(|i| u8::from_str_radix(&l[i..i + 2], 16).unwrap()).collect()).unwrap())
        .collect()
}

fn cases() -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |f: &str, a: &[&str]| v.push((f.to_string(), a.iter().map(|s| s.to_string()).collect()));
    let jamo: Vec<String> = ('\u{3131}'..='\u{3163}').map(String::from).collect();
    let syllables: Vec<String> = ('\u{AC00}'..='\u{D7A3}').map(String::from).collect();

    // One character: every BMP scalar value and every 97th above.
    let chars: Vec<String> = (0..=0x10FFFFu32)
        .filter(|&c| c <= 0xFFFF || c % 97 == 0)
        .filter_map(char::from_u32)
        .map(String::from)
        .collect();
    for c in &chars {
        for f in ["dis", "grp", "dcc", "cho?", "jung?", "jong?", "gju", "gjo"] {
            add(f, &[c]);
        }
        add("gc", &[c, "0"]);
        add("gc", &[c, "1"]);
        for only in ["any", "single", "double"] {
            add("bat", &[c, only]);
        }
        if c.chars().next().unwrap() as u32 <= 0xFFFF {
            add("rlc", &[c]);
            add("asm", &[c]);
        }
    }

    // Pairs: the split forms and the one-letter forms of every part, for the checks and
    // for combining.
    let mut parts: Vec<String> = jamo.clone();
    parts.extend(["ㅗㅏ", "ㅗㅐ", "ㅗㅣ", "ㅜㅓ", "ㅜㅔ", "ㅜㅣ", "ㅡㅣ", "ㄱㅅ", "ㄴㅈ", "ㄴㅎ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ", "ㅂㅅ", "", "a", "가", " "].map(String::from));
    for a in &parts {
        for f in ["cho?", "jung?", "jong?"] {
            add(f, &[a]);
        }
        for b in &parts {
            add("cv", &[a, b]);
            for c in ["", "ㄱ", "ㄳ", "ㄱㅅ", "ㄹㅎ", "ㅎ", "ㅏ"] {
                add("cc", &[a, b, c]);
            }
        }
    }

    // Assembly: syllable + jamo, jamo + jamo (+ jamo), and fragments.
    let mut small: Vec<String> = jamo.clone();
    small.extend([" ", "a", "1"].map(String::from));
    small.extend(syllables.iter().step_by(37).cloned());
    for s in &syllables {
        for j in &jamo {
            add("asm", &[s, j]);
            add("asm", &[&format!("{s}{j}")]);
            add("rlc", &[&format!("{s}{j}")]);
        }
    }
    for a in &small {
        for b in &small {
            add("asm", &[a, b]);
            add("rlc", &[&format!("{a}{b}")]);
        }
    }
    for a in &jamo {
        for b in &jamo {
            for c in &jamo {
                add("asm", &[a, b, c]);
            }
        }
    }
    add("asm", &[]);
    add("asm", &[""]);

    // Particles: every syllable, the alphabet, and odd words.
    let mut words: Vec<String> = syllables.clone();
    words.extend(["", "URL", "API", "Url", "A", "Z", "ABC123", "사과1", "책 ", "ㄱ", "ㅏ", "1", "a", "🍎"].map(String::from));
    words.extend(('A'..='Z').map(String::from));
    for w in &words {
        for j in h::Josa::ALL {
            add("josa", &[w, j.as_str()]);
            add("pick", &[w, j.as_str()]);
        }
    }

    // Korean sentences, plain and with marks and other scripts mixed in.
    let text = korean_text();
    assert!(text.len() > 1000, "macOS Korean strings: {}", text.len());
    for t in &text {
        let mixed = format!("{t} e\u{301}\u{323}a\u{0}\u{2000}Å🍎한\u{1100}\u{1161}ㄱ");
        for s in [t, &mixed] {
            for f in ["dis", "grp", "gju", "gjo", "rlc", "asm"] {
                add(f, &[s]);
            }
            add("gc", &[s, "0"]);
            add("gc", &[s, "1"]);
            add("bat", &[s, "any"]);
        }
        let d = h::disassemble(t);
        add("asm", &[&d]);
        for j in [h::Josa::IGa, h::Josa::EuroRo, h::Josa::WaGwa] {
            add("josa", &[t, j.as_str()]);
        }
    }

    // Numbers.
    let mut nums: Vec<String> = (0..=100_000).map(|n| n.to_string()).collect();
    let mut p = 1f64;
    for _ in 0..=21 {
        for x in [p - 1.0, p, p + 1.0, p * 1.5, p * 9.999] {
            nums.push(format!("{x:?}"));
            nums.push(format!("{:?}", -x));
        }
        p *= 10.0;
    }
    nums.extend(["0.5", "3.14", "-3.14", "0.000001", "0.0000015", "1e-7", "1e21", "123456789.123", "-0.0", "inf", "-inf", "NaN", "0.1", "12.0003"].map(String::from));
    for x in &nums {
        for sp in ["0", "1"] {
            add("n2h", &[x, sp]);
            add("n2m", &[x, sp]);
        }
        add("amt", &[x]);
    }
    for a in ["15,000원", "", ".", ".5", ".0", "0.0", "000", "00012", "1.2.3", "abc", "₩1,200,000.50", "0", "10000", "1000", "11", "101", "100010001"] {
        add("amt", &[a]);
    }
    add("amt", &[&"9".repeat(80)]);
    add("amt", &[&"9".repeat(81)]);
    add("amt", &[&format!("1{}", "0".repeat(79))]);
    for n in 0..=101 {
        add("susa", &[&n.to_string(), "0"]);
        add("susa", &[&n.to_string(), "1"]);
        add("days", &[&n.to_string()]);
    }
    for n in (0..=10_000u64).chain([99_999, 1_000_000, 123_456_789, 9_007_199_254_740_991]) {
        add("seo", &[&n.to_string()]);
    }

    // Keyboard: every 1 to 3 printable ASCII keys, every one-character string, and the
    // Korean sentences both ways.
    let keys: Vec<char> = (0x20u8..0x7f).map(char::from).collect();
    let mut buf = String::new();
    for &a in &keys {
        for f in ["qa", "qh"] {
            add(f, &[&a.to_string()]);
        }
        for &b in &keys {
            buf.clear();
            buf.extend([a, b]);
            add("qa", &[&buf]);
            add("qh", &[&buf]);
            for &c in &keys {
                buf.clear();
                buf.extend([a, b, c]);
                add("qh", &[&buf]);
            }
        }
    }
    for c in &chars {
        add("hq", &[c]);
        add("qa", &[c]);
        add("qh", &[c]);
    }
    for t in &text {
        let q = h::convert_hangul_to_qwerty(t);
        add("hq", &[t]);
        add("qa", &[&q]);
        add("qh", &[&q]);
        add("qh", &[t]);
    }
    add("qh", &[""]);
    add("hq", &[""]);

    // Pronunciation and romanization.
    let mut say = |w: &str| {
        add("sp", &[w, "1"]);
        add("sp", &[w, "0"]);
        add("rom", &[w]);
    };
    let syl = |cho: u32, jung: u32, jong: u32| char::from_u32(0xAC00 + (cho * 21 + jung) * 28 + jong).unwrap();
    // Two syllables: every final x vowel before it x initial x vowel after it.
    let mut w = String::new();
    for jong in 0..28 {
        for jung in 0..21 {
            for cho2 in 0..19 {
                for jung2 in 0..21 {
                    w.clear();
                    w.extend([syl(11, jung, jong), syl(cho2, jung2, 0)]);
                    say(&w);
                }
            }
        }
    }
    // Two syllables: every final x initial x final after it, two vowels.
    for jong in 0..28 {
        for cho2 in 0..19 {
            for jong2 in 0..28 {
                for (j1, j2) in [(0, 0), (0, 20), (20, 2)] {
                    w.clear();
                    w.extend([syl(0, j1, jong), syl(cho2, j2, jong2)]);
                    say(&w);
                }
            }
        }
    }
    // Every initial of the first syllable, with each final before every initial.
    for cho in 0..19 {
        for jong in 0..28 {
            for cho2 in 0..19 {
                w.clear();
                w.extend([syl(cho, 0, jong), syl(cho2, 20, 0)]);
                say(&w);
            }
        }
    }
    // Three and four syllables from a fixed pseudo-random sequence.
    let mut seed: u64 = 0x5eed_2026_1221;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for len in [3, 4] {
        for _ in 0..60_000 {
            w.clear();
            for _ in 0..len {
                w.push(char::from_u32(0xAC00 + rnd(11172) as u32).unwrap());
            }
            say(&w);
        }
    }
    // Letter names, the exception words, and what is around them.
    let names = ["기역", "니은", "디귿", "리을", "미음", "비읍", "시옷", "이응", "지읒", "치읓", "키읔", "티읕", "피읖", "히읗"];
    let exceptions = ["베갯잇", "깻잎", "나뭇잎", "도리깻열", "뒷윷", "전역"];
    for n in names.iter().chain(&exceptions) {
        for tail in ["", "이", "을", "에", "은", "의", "만", "도"] {
            for head in ["", "a", "ㄱ", " ", "가", "🍎", "a b"] {
                say(&format!("{head}{n}{tail}"));
                say(&format!("{n}{tail}{head}"));
            }
        }
    }
    for w in ["", " ", "  ", "a", "ㄱ", "ㅏ", "ㄳ", "ㅘ", "ㄱㅏ", "1월", "옷 입다", "닭 앞에", "밟다", "값어치", "솜이불", "전역 ", " 전역", "깻잎 깻잎"] {
        say(w);
    }
    for c in &chars {
        say(c);
    }
    for t in &text {
        say(t);
        say(&format!("{t} e\u{301}\u{323}a\u{0}\u{2000}Å🍎한\u{1100}\u{1161}ㄱ"));
    }
    v
}

#[test]
fn equals_es_hangul() {
    if std::env::var_os("STDKIT_SKIP_HANGUL_TOOLS").is_some() {
        return;
    }
    let cases = cases();
    let mut input = String::new();
    for (f, a) in &cases {
        input.push_str(f);
        for x in a {
            input.push('\t');
            input.push_str(&hex(x));
        }
        input.push('\n');
    }
    let dir = root().join(".refs/npm-hangul");
    let mut child = Command::new("node")
        .args(["-e", NODE])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node");
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).unwrap());
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(out.status.success(), "node failed");
    let theirs: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
    assert_eq!(theirs.len(), cases.len());

    let mut per: std::collections::BTreeMap<&str, (usize, usize)> = Default::default();
    let mut shown = 0;
    let mut exponent_form = 0;
    for ((f, a), want) in cases.iter().zip(&theirs) {
        let got = ours(f, a);
        if (f == "n2h" || f == "n2m") && { let x = num(&a[0]).abs(); x.is_finite() && (x >= 1e21 || (x != 0.0 && x < 1e-6)) } {
            // Exponent form in JavaScript: es-hangul's text is meaningless, we return None.
            assert_eq!(got, "!", "{f} {a:?}");
            exponent_form += 1;
            continue;
        }
        // es-hangul throws; we return None without a message.
        let same = got == *want || (got == "!" && want.starts_with('!'));
        let e = per.entry(f.as_str()).or_default();
        e.0 += 1;
        if !same {
            e.1 += 1;
            if shown < 30 {
                shown += 1;
                let text = |x: &str| {
                    let x = x.trim_start_matches('!');
                    String::from_utf8_lossy(&(0..x.len()).step_by(2).map(|i| u8::from_str_radix(&x[i..i + 2], 16).unwrap()).collect::<Vec<_>>()).into_owned()
                };
                eprintln!("DIFF {f} {a:?}: ours {:?}{}, es-hangul {:?}{}", text(&got), if got.starts_with('!') { " (error)" } else { "" }, text(want), if want.starts_with('!') { " (error)" } else { "" });
            }
        }
    }
    let total: usize = per.values().map(|x| x.1).sum();
    for (f, (n, d)) in &per {
        eprintln!("{f:6} cases {n:>9}  differ {d}");
    }
    eprintln!("all    cases {:>9}  differ {total}  (left out: {exponent_form} numbers in exponent form, from 1e21 or below 1e-6, where we return None)", cases.len());
    assert_eq!(total, 0);
}
