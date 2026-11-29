//! Partial parsing properties that need no external tools.

use stdkit_json::{to_string_with, Map, SerializeOptions, Value};
use stdkit_json_repair::{parse_partial, PartialOptions, StreamParser};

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
        const C: &[char] = &['a', ' ', '"', '\\', '/', '\n', '\t', 'é', '😀', '\u{1}', '\u{2028}'];
        (0..self.below(6)).map(|_| C[self.below(C.len())]).collect()
    }
    fn value(&mut self, depth: u32) -> Value {
        match self.below(if depth == 0 { 5 } else { 7 }) {
            0 => Value::Null,
            1 => Value::Bool(self.below(2) == 1),
            2 => Value::from(self.next() as i64 >> self.below(64)),
            3 => Value::from((self.next() as i64 as f64) / 1e9),
            4 => Value::from(self.string()),
            5 => (0..self.below(4)).map(|_| self.value(depth - 1)).collect(),
            _ => {
                let mut m = Map::new();
                for _ in 0..self.below(4) {
                    let k = self.string();
                    m.insert(k, self.value(depth - 1));
                }
                m.into()
            }
        }
    }
}

/// `a` is an earlier state of `b`: containers may grow, finished scalars never change.
fn grows_into(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            x.len() <= y.len() && x.iter().zip(y).all(|(p, q)| grows_into(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() <= y.len() && x.iter().zip(y.iter()).all(|((k1, v1), (k2, v2))| k1 == k2 && grows_into(v1, v2))
        }
        _ => a == b,
    }
}

fn docs(n: usize) -> Vec<(Value, String)> {
    let mut rng = Rng(0xC0FF_EE12_3456_789B);
    let styles = [SerializeOptions::compact(), SerializeOptions::default(), SerializeOptions::pretty(2)];
    (0..n)
        .map(|i| {
            let v = rng.value(3);
            let t = to_string_with(&v, &styles[i % 3]);
            (v, t)
        })
        .collect()
}

#[test]
fn every_prefix_of_valid_json_parses_and_the_end_is_exact() {
    let all = PartialOptions::default();
    for (i, (v, text)) in docs(600).iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        for cut in 0..=chars.len() {
            let prefix: String = chars[..cut].iter().collect();
            if let Err(e) = parse_partial(&prefix, &all) {
                panic!("doc {i}, prefix {prefix:?}: {e}");
            }
        }
        assert_eq!(parse_partial(text, &all).unwrap().as_ref(), Some(v), "doc {i}");
    }
}

#[test]
fn stable_mode_only_grows() {
    let stable = PartialOptions::default().with_strings(false).with_numbers(false).with_literals(false);
    for (i, (v, text)) in docs(600).iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        let mut prev: Option<Value> = None;
        for cut in 0..=chars.len() {
            let prefix: String = chars[..cut].iter().collect();
            let now = parse_partial(&prefix, &stable).unwrap();
            if let (Some(p), Some(n)) = (&prev, &now) {
                assert!(grows_into(p, n), "doc {i} at {cut}: {p} then {n}");
            }
            assert!(!(prev.is_some() && now.is_none()), "doc {i} at {cut}: value vanished");
            prev = now;
        }
        // stable mode drops a top-level bare number until it is known to be finished
        if !matches!(v, Value::Number(_)) {
            assert_eq!(prev.as_ref(), Some(v), "doc {i}");
        }
    }
}

#[test]
fn stream_parser_matches_parse_partial() {
    let mut rng = Rng(7);
    for (v, text) in docs(200) {
        let chars: Vec<char> = text.chars().collect();
        let mut sp = StreamParser::new();
        let mut at = 0;
        while at < chars.len() {
            let step = 1 + rng.below(8);
            let end = (at + step).min(chars.len());
            let chunk: String = chars[at..end].iter().collect();
            let got = sp.push(&chunk).unwrap();
            let want = parse_partial(&chars[..end].iter().collect::<String>(), &PartialOptions::default()).unwrap();
            assert_eq!(got, want);
            at = end;
        }
        assert!(sp.is_complete());
        assert_eq!(sp.push("").unwrap(), Some(v));
    }
}

#[test]
fn invalid_prefixes_are_errors() {
    let o = PartialOptions::default();
    for bad in ["{a", "[1 2", "[1,,", "{\"a\" 1", "tx", "nul!", "01", "-a", "1.x", "\"a\u{1}", "[1]]", "{}x", "\"\\x\"", "[-]"] {
        assert!(parse_partial(bad, &o).is_err(), "{bad:?} should be an error");
    }
    for ok in ["", " ", "[", "{", "{\"", "{\"a", "{\"a\"", "{\"a\":", "[1,", "-", "1.", "1e", "1e-", "\"\\", "\"\\u00", "t", "[nu"] {
        assert!(parse_partial(ok, &o).is_ok(), "{ok:?} should be a valid prefix");
    }
}
