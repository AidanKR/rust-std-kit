//! Properties that need no external tools.

use stdkit_json::{from_str, to_string, to_string_with, Map, SerializeOptions, Value};
use stdkit_json_repair::{repair, repair_value, RepairError};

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
        const C: &[char] = &['a', ' ', '"', '\\', '/', '#', ':', ',', '{', ']', '\n', '\t', '\'', '\u{201c}', 'é', '😀', '+', '.'];
        (0..self.below(8)).map(|_| C[self.below(C.len())]).collect()
    }
    fn value(&mut self, depth: u32) -> Value {
        match self.below(if depth == 0 { 5 } else { 7 }) {
            0 => Value::Null,
            1 => Value::Bool(self.below(2) == 1),
            2 => Value::from(self.next() as i64 >> self.below(64)),
            3 => Value::from((self.next() as i64 as f64) / 1e6),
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

#[test]
fn valid_json_is_left_unchanged() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    let styles = [SerializeOptions::compact(), SerializeOptions::default(), SerializeOptions::pretty(2)];
    for i in 0..3000 {
        let v = rng.value(4);
        let text = to_string_with(&v, &styles[i % 3]);
        let got = repair_value(&text).unwrap_or_else(|e| panic!("case {i}: {e}\n{text}"));
        assert!(same(&got, &v), "case {i}:\n{text}\ngot {got}");
    }
}

#[test]
fn damaged_json_never_panics_and_output_is_valid_json() {
    let mut rng = Rng(0x0F0F_1234_ABCD_9876);
    for i in 0..5000 {
        let mut chars: Vec<char> = to_string(&rng.value(3)).chars().collect();
        for _ in 0..1 + rng.below(4) {
            if chars.is_empty() {
                break;
            }
            let at = rng.below(chars.len());
            match rng.below(4) {
                0 => {
                    chars.remove(at);
                }
                1 => chars.insert(at, ['"', '\'', ',', '{', ']', ':', '\\', '#', '/'][rng.below(9)]),
                2 => chars.truncate(at),
                _ => chars[at] = ' ',
            }
        }
        let text: String = chars.into_iter().collect();
        match repair(&text) {
            Ok(out) => assert!(from_str(&out).is_ok(), "case {i}: {text:?} -> {out:?}"),
            Err(e) => {
                // Only blank or comment-only input may give nothing back.
                let t = text.trim();
                let blank = t.is_empty() || t.starts_with('#') || t.starts_with("//") || t.starts_with("/*");
                assert!(blank || e == RepairError::TooDeep, "case {i}: {text:?}: {e}");
            }
        }
    }
}

#[test]
fn nesting_limit() {
    assert!(repair(&format!("{}{}", "[".repeat(512), "]".repeat(512))).is_ok());
    assert_eq!(repair(&"[".repeat(100_000)), Err(RepairError::TooDeep));
    assert_eq!(repair(&"{\"a\":".repeat(100_000)), Err(RepairError::TooDeep));
}

/// Backticks, `//`, `#` inside strings are data, not fences or comments (found on a real
/// tokenizer.json whose vocabulary has the key "▁```").
#[test]
fn fence_and_comment_text_inside_strings() {
    use stdkit_json_repair::repair;
    let valid = r#"{"▁```": 1, "url": "http://x/#a", "c": "/* not */", "d": "```json\n{}\n```"}"#;
    assert_eq!(repair(valid).unwrap(), stdkit_json::to_string(&stdkit_json::from_str(valid).unwrap()));
    assert_eq!(repair(r#"{"a": "x```y", "b": [1"#).unwrap(), r#"{"a":"x```y","b":[1]}"#);
    assert_eq!(repair("Here:\n```json\n{\"a\": \"```\"}\n```\nbye").unwrap(), r#"{"a":"```"}"#);
    assert_eq!(repair("{\"a\": 1}\n```").unwrap(), r#"{"a":1}"#);
}
