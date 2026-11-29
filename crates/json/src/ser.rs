//! Serializer: [`Value`] → JSON text.

use std::io;

use crate::Value;

/// Output format for [`to_string_with`]. Mirrors the arguments of Python's `json.dumps`.
///
/// [`SerializeOptions::default()`] equals `json.dumps(v)` with no arguments:
/// `", "` / `": "` separators, `ensure_ascii=True`, no indent, no key sorting.
///
/// ```
/// use stdkit_json::{from_str, to_string_with, SerializeOptions};
/// let v = from_str(r#"{"b":[1,"é"],"a":{}}"#).unwrap();
/// assert_eq!(to_string_with(&v, &SerializeOptions::default()), r#"{"b": [1, "\u00e9"], "a": {}}"#);
/// assert_eq!(to_string_with(&v, &SerializeOptions::compact()), r#"{"b":[1,"é"],"a":{}}"#);
/// let sorted = SerializeOptions::pretty(2).with_sort_keys(true);
/// assert_eq!(to_string_with(&v, &sorted), "{\n  \"a\": {},\n  \"b\": [\n    1,\n    \"é\"\n  ]\n}");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SerializeOptions {
    /// Spaces per nesting level; `None` puts everything on one line (Python `indent`).
    pub indent: Option<usize>,
    /// Written between array items / object members (Python `separators[0]`).
    pub item_separator: String,
    /// Written between a key and its value (Python `separators[1]`).
    pub key_separator: String,
    /// Escape every non-ASCII char as `\uXXXX` (Python `ensure_ascii`).
    pub ensure_ascii: bool,
    /// Output object members sorted by key (Python `sort_keys`).
    pub sort_keys: bool,
}

impl Default for SerializeOptions {
    fn default() -> SerializeOptions {
        SerializeOptions {
            indent: None,
            item_separator: ", ".into(),
            key_separator: ": ".into(),
            ensure_ascii: true,
            sort_keys: false,
        }
    }
}

impl SerializeOptions {
    /// No whitespace, UTF-8 output. Python `separators=(",", ":"), ensure_ascii=False`.
    ///
    /// ```
    /// use stdkit_json::{to_string_with, SerializeOptions, Value};
    /// let v: Value = vec![1, 2].into();
    /// assert_eq!(to_string_with(&v, &SerializeOptions::compact()), "[1,2]");
    /// ```
    pub fn compact() -> SerializeOptions {
        SerializeOptions {
            item_separator: ",".into(),
            key_separator: ":".into(),
            ensure_ascii: false,
            ..SerializeOptions::default()
        }
    }

    /// Indented, UTF-8 output. Python `indent=n, ensure_ascii=False`.
    ///
    /// ```
    /// use stdkit_json::{to_string_with, SerializeOptions, Value};
    /// let v: Value = vec![1].into();
    /// assert_eq!(to_string_with(&v, &SerializeOptions::pretty(4)), "[\n    1\n]");
    /// ```
    pub fn pretty(indent: usize) -> SerializeOptions {
        SerializeOptions {
            indent: Some(indent),
            item_separator: ",".into(),
            key_separator: ": ".into(),
            ensure_ascii: false,
            sort_keys: false,
        }
    }

    /// Sets [`indent`](Self::indent).
    ///
    /// ```
    /// let o = stdkit_json::SerializeOptions::default().with_indent(Some(0));
    /// assert_eq!(o.indent, Some(0));
    /// ```
    pub fn with_indent(mut self, indent: Option<usize>) -> SerializeOptions {
        self.indent = indent;
        self
    }

    /// Sets both separators.
    ///
    /// ```
    /// use stdkit_json::{to_string_with, SerializeOptions, Value};
    /// let v: Value = vec![1, 2].into();
    /// let o = SerializeOptions::default().with_separators(" ; ", "=");
    /// assert_eq!(to_string_with(&v, &o), "[1 ; 2]");
    /// ```
    pub fn with_separators(mut self, item: &str, key: &str) -> SerializeOptions {
        self.item_separator = item.into();
        self.key_separator = key.into();
        self
    }

    /// Sets [`ensure_ascii`](Self::ensure_ascii).
    ///
    /// ```
    /// use stdkit_json::{to_string_with, SerializeOptions, Value};
    /// let o = SerializeOptions::compact().with_ensure_ascii(true);
    /// assert_eq!(to_string_with(&Value::from("😀"), &o), r#""\ud83d\ude00""#);
    /// ```
    pub fn with_ensure_ascii(mut self, on: bool) -> SerializeOptions {
        self.ensure_ascii = on;
        self
    }

    /// Sets [`sort_keys`](Self::sort_keys).
    ///
    /// ```
    /// use stdkit_json::{from_str, to_string_with, SerializeOptions};
    /// let v = from_str(r#"{"b":1,"a":2}"#).unwrap();
    /// let o = SerializeOptions::compact().with_sort_keys(true);
    /// assert_eq!(to_string_with(&v, &o), r#"{"a":2,"b":1}"#);
    /// ```
    pub fn with_sort_keys(mut self, on: bool) -> SerializeOptions {
        self.sort_keys = on;
        self
    }
}

/// Compact JSON with UTF-8 output (Go `json.Marshal` without HTML escaping).
///
/// ```
/// let v = stdkit_json::from_str(r#"{ "a" : [ 1 , 2.0 ] }"#).unwrap();
/// assert_eq!(stdkit_json::to_string(&v), r#"{"a":[1,2.0]}"#);
/// ```
pub fn to_string(v: &Value) -> String {
    to_string_with(v, &SerializeOptions::compact())
}

/// Two-space indented JSON with UTF-8 output.
///
/// ```
/// let v = stdkit_json::from_str(r#"{"a":[]}"#).unwrap();
/// assert_eq!(stdkit_json::to_string_pretty(&v), "{\n  \"a\": []\n}");
/// ```
pub fn to_string_pretty(v: &Value) -> String {
    to_string_with(v, &SerializeOptions::pretty(2))
}

/// JSON text with explicit options (Python `json.dumps(v, **opts)`).
///
/// ```
/// use stdkit_json::{to_string_with, SerializeOptions, Value};
/// assert_eq!(to_string_with(&Value::from(1e16), &SerializeOptions::default()), "1e+16");
/// ```
pub fn to_string_with(v: &Value, opts: &SerializeOptions) -> String {
    let mut w = Writer { out: String::new(), opts };
    w.value(v, 0);
    w.out
}

/// Writes JSON text to an [`io::Write`] (Python `json.dump(v, fp, **opts)`).
///
/// ```
/// use stdkit_json::{to_writer_with, SerializeOptions, Value};
/// let mut buf = Vec::new();
/// to_writer_with(&mut buf, &Value::from(vec![true]), &SerializeOptions::compact()).unwrap();
/// assert_eq!(buf, b"[true]");
/// ```
pub fn to_writer_with<W: io::Write>(mut w: W, v: &Value, opts: &SerializeOptions) -> io::Result<()> {
    w.write_all(to_string_with(v, opts).as_bytes())
}

struct Writer<'o> {
    out: String,
    opts: &'o SerializeOptions,
}

impl Writer<'_> {
    fn newline(&mut self, level: usize) {
        if let Some(n) = self.opts.indent {
            self.out.push('\n');
            self.out.extend(std::iter::repeat_n(' ', n * level));
        }
    }

    fn value(&mut self, v: &Value, level: usize) {
        match v {
            Value::Null => self.out.push_str("null"),
            Value::Bool(true) => self.out.push_str("true"),
            Value::Bool(false) => self.out.push_str("false"),
            Value::Number(n) => self.out.push_str(&n.to_string()),
            Value::String(s) => write_str(&mut self.out, s, self.opts.ensure_ascii),
            Value::Array(items) if items.is_empty() => self.out.push_str("[]"),
            Value::Array(items) => {
                self.out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(&self.opts.item_separator);
                    }
                    self.newline(level + 1);
                    self.value(item, level + 1);
                }
                self.newline(level);
                self.out.push(']');
            }
            Value::Object(m) if m.is_empty() => self.out.push_str("{}"),
            Value::Object(m) => {
                let mut members: Vec<_> = m.iter().collect();
                if self.opts.sort_keys {
                    members.sort_by(|a, b| a.0.cmp(b.0));
                }
                self.out.push('{');
                for (i, (k, item)) in members.into_iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(&self.opts.item_separator);
                    }
                    self.newline(level + 1);
                    write_str(&mut self.out, k, self.opts.ensure_ascii);
                    self.out.push_str(&self.opts.key_separator);
                    self.value(item, level + 1);
                }
                self.newline(level);
                self.out.push('}');
            }
        }
    }
}

/// Quotes and escapes `s` exactly like Python's `json` encoder.
fn write_str(out: &mut String, s: &str, ensure_ascii: bool) {
    out.push('"');
    let mut run = 0;
    for (i, c) in s.char_indices() {
        let short = match c {
            '"' => Some("\\\""),
            '\\' => Some("\\\\"),
            '\n' => Some("\\n"),
            '\r' => Some("\\r"),
            '\t' => Some("\\t"),
            '\u{8}' => Some("\\b"),
            '\u{c}' => Some("\\f"),
            _ => None,
        };
        let needs_u = c < ' ' || (ensure_ascii && !(' '..='~').contains(&c));
        if short.is_none() && !needs_u {
            continue;
        }
        out.push_str(&s[run..i]);
        run = i + c.len_utf8();
        if let Some(esc) = short {
            out.push_str(esc);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out.push_str(&s[run..]);
    out.push('"');
}
