//! Parser: JSON text → [`Value`]. Strict RFC 8259.

use crate::error::{Error, ErrorKind, Result};
use crate::{Map, Number, Value};

/// Options for [`from_str_with`].
///
/// ```
/// use stdkit_json::{from_str_with, ErrorKind, ParseOptions};
/// let opts = ParseOptions::default().with_max_depth(2);
/// assert!(from_str_with("[[1]]", &opts).is_ok());
/// let err = from_str_with("[[[1]]]", &opts).unwrap_err();
/// assert_eq!(err.kind(), &ErrorKind::DepthLimitExceeded);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParseOptions {
    /// Maximum nesting of arrays/objects. Default 512. Guards against stack overflow.
    pub max_depth: usize,
}

impl Default for ParseOptions {
    fn default() -> ParseOptions {
        ParseOptions { max_depth: 512 }
    }
}

impl ParseOptions {
    /// Sets [`max_depth`](Self::max_depth).
    ///
    /// ```
    /// assert_eq!(stdkit_json::ParseOptions::default().with_max_depth(3).max_depth, 3);
    /// ```
    pub fn with_max_depth(mut self, max_depth: usize) -> ParseOptions {
        self.max_depth = max_depth;
        self
    }
}

/// Parses JSON text (Python `json.loads`, Go `json.Unmarshal` into `any`).
///
/// Integers that fit `i64`/`u64` stay integers; larger integers become `f64`
/// (Python would keep an exact big int).
///
/// ```
/// let v = stdkit_json::from_str(r#" {"a": [1, 2.5, "\u00e9\ud83d\ude00"]} "#).unwrap();
/// assert_eq!(v["a"][0], 1);
/// assert_eq!(v["a"][1], 2.5);
/// assert_eq!(v["a"][2], "é😀");
/// assert!(stdkit_json::from_str("[1,]").is_err());
/// ```
pub fn from_str(s: &str) -> Result<Value> {
    from_str_with(s, &ParseOptions::default())
}

/// Parses JSON text with options.
///
/// ```
/// use stdkit_json::{from_str_with, ParseOptions};
/// let v = from_str_with("[]", &ParseOptions::default()).unwrap();
/// assert_eq!(v.to_string(), "[]");
/// ```
pub fn from_str_with(s: &str, opts: &ParseOptions) -> Result<Value> {
    let mut p = Parser { s, b: s.as_bytes(), pos: 0, depth: 0, max_depth: opts.max_depth };
    let v = p.value()?;
    p.skip_ws();
    if p.pos != p.b.len() {
        return Err(p.err(ErrorKind::TrailingCharacters));
    }
    Ok(v)
}

/// Parses UTF-8 bytes. A leading UTF-8 BOM is skipped (as Python's `json.loads(bytes)` does).
///
/// ```
/// use stdkit_json::{from_slice, ErrorKind};
/// assert_eq!(from_slice(b"\xEF\xBB\xBF[true]").unwrap()[0], true);
/// assert_eq!(from_slice(b"[\"\xFF\"]").unwrap_err().kind(), &ErrorKind::InvalidUtf8);
/// ```
pub fn from_slice(bytes: &[u8]) -> Result<Value> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => from_str(s),
        Err(e) => {
            let valid = e.valid_up_to();
            let prefix = std::str::from_utf8(&bytes[..valid]).expect("prefix is valid UTF-8");
            Err(Error::at(ErrorKind::InvalidUtf8, prefix, valid))
        }
    }
}

struct Parser<'a> {
    s: &'a str,
    b: &'a [u8],
    pos: usize,
    depth: usize,
    max_depth: usize,
}

impl Parser<'_> {
    fn err(&self, kind: ErrorKind) -> Error {
        Error::at(kind, self.s, self.pos)
    }

    fn err_at(&self, kind: ErrorKind, pos: usize) -> Error {
        Error::at(kind, self.s, pos)
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn unexpected(&self) -> Error {
        // `pos` is always on a char boundary here: we only stop on ASCII bytes.
        match self.s.get(self.pos..).and_then(|rest| rest.chars().next()) {
            Some(c) => self.err(ErrorKind::UnexpectedChar(c)),
            None => self.err(ErrorKind::UnexpectedEof),
        }
    }

    fn skip_ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.peek() {
            self.pos += 1;
        }
    }

    fn value(&mut self) -> Result<Value> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Value::String),
            Some(b't') => self.literal(b"true", Value::Bool(true)),
            Some(b'f') => self.literal(b"false", Value::Bool(false)),
            Some(b'n') => self.literal(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number().map(Value::Number),
            _ => Err(self.unexpected()),
        }
    }

    fn literal(&mut self, word: &[u8], v: Value) -> Result<Value> {
        for &w in word {
            if self.peek() != Some(w) {
                return Err(self.unexpected());
            }
            self.pos += 1;
        }
        Ok(v)
    }

    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(self.err(ErrorKind::DepthLimitExceeded));
        }
        self.pos += 1; // the opening bracket
        self.skip_ws();
        Ok(())
    }

    fn array(&mut self) -> Result<Value> {
        self.enter()?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
        } else {
            loop {
                items.push(self.value()?);
                self.skip_ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b']') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err(self.unexpected()),
                }
            }
        }
        self.depth -= 1;
        Ok(Value::Array(items))
    }

    fn object(&mut self) -> Result<Value> {
        self.enter()?;
        let mut map = Map::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
        } else {
            loop {
                self.skip_ws();
                if self.peek() != Some(b'"') {
                    return Err(self.unexpected());
                }
                let key = self.string()?;
                self.skip_ws();
                if self.peek() != Some(b':') {
                    return Err(self.unexpected());
                }
                self.pos += 1;
                let v = self.value()?;
                map.insert(key, v);
                self.skip_ws();
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err(self.unexpected()),
                }
            }
        }
        self.depth -= 1;
        Ok(Value::Object(map))
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while let Some(b'0'..=b'9') = self.peek() {
            self.pos += 1;
        }
        self.pos - start
    }

    fn number(&mut self) -> Result<Number> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(self.err(ErrorKind::InvalidNumber)),
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if self.digits() == 0 {
                return Err(self.err(ErrorKind::InvalidNumber));
            }
            is_float = true;
        }
        if let Some(b'e' | b'E') = self.peek() {
            self.pos += 1;
            if let Some(b'+' | b'-') = self.peek() {
                self.pos += 1;
            }
            if self.digits() == 0 {
                return Err(self.err(ErrorKind::InvalidNumber));
            }
            is_float = true;
        }
        let text = &self.s[start..self.pos];
        if !is_float {
            if let Ok(i) = text.parse::<i64>() {
                return Ok(Number::from_i64(i));
            }
            if let Ok(u) = text.parse::<u64>() {
                return Ok(Number::from_u64(u));
            }
        }
        let f: f64 = text.parse().map_err(|_| self.err_at(ErrorKind::InvalidNumber, start))?;
        Number::from_f64(f).ok_or_else(|| self.err_at(ErrorKind::NumberOutOfRange, start))
    }

    fn string(&mut self) -> Result<String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        let mut run = self.pos;
        loop {
            match self.peek() {
                None => return Err(self.err(ErrorKind::UnexpectedEof)),
                Some(b'"') => {
                    out.push_str(&self.s[run..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    out.push_str(&self.s[run..self.pos]);
                    self.pos += 1;
                    self.escape(&mut out)?;
                    run = self.pos;
                }
                Some(0x00..=0x1F) => return Err(self.err(ErrorKind::ControlCharInString)),
                Some(_) => self.pos += 1,
            }
        }
    }

    /// Called with `pos` just after the backslash.
    fn escape(&mut self, out: &mut String) -> Result<()> {
        let ch = match self.peek() {
            None => return Err(self.err(ErrorKind::UnexpectedEof)),
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.pos += 1;
                return self.unicode_escape(out);
            }
            Some(_) => return Err(self.err_at(ErrorKind::InvalidEscape, self.pos - 1)),
        };
        self.pos += 1;
        out.push(ch);
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32> {
        let start = self.pos;
        let bad = || self.err_at(ErrorKind::InvalidEscape, start);
        let digits = self.b.get(start..start + 4).ok_or_else(bad)?;
        let mut v = 0;
        for &d in digits {
            v = v * 16 + char::from(d).to_digit(16).ok_or_else(bad)?;
        }
        self.pos += 4;
        Ok(v)
    }

    /// Called with `pos` just after `\u`.
    fn unicode_escape(&mut self, out: &mut String) -> Result<()> {
        let esc_start = self.pos - 2;
        let lone = |p: &Self| p.err_at(ErrorKind::LoneSurrogate, esc_start);
        let hi = self.hex4()?;
        let cp = match hi {
            0xD800..=0xDBFF => {
                if self.b.get(self.pos..self.pos + 2) != Some(b"\\u".as_slice()) {
                    return Err(lone(self));
                }
                self.pos += 2;
                let lo = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&lo) {
                    return Err(lone(self));
                }
                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
            }
            0xDC00..=0xDFFF => return Err(lone(self)),
            _ => hi,
        };
        out.push(char::from_u32(cp).expect("non-surrogate code point below 0x110000"));
        Ok(())
    }
}
