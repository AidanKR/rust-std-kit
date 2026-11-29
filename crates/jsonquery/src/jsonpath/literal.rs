//! String and number literals of the RFC 9535 grammar.

use stdkit_json::{Number, Value};

use super::parse::{P, R};
use super::Error;

impl P<'_> {
    fn hex4(&mut self) -> R<u32> {
        let h = self.s.get(self.i..self.i + 4).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
        let Some(h) = h else { return self.err("expected 4 hex digits") };
        self.i += 4;
        Ok(u32::from_str_radix(h, 16).expect("hex"))
    }

    /// A single- or double-quoted string literal.
    pub(super) fn string(&mut self) -> R<String> {
        let q = self.peek().expect("quote");
        self.i += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek_char() else { return self.err("unterminated string") };
            if c as u32 == q as u32 {
                self.i += 1;
                return Ok(out);
            }
            if (c as u32) < 0x20 {
                return self.err("control character in string");
            }
            self.i += c.len_utf8();
            if c != '\\' {
                out.push(c);
                continue;
            }
            let Some(e) = self.peek() else { return self.err("unterminated string") };
            self.i += 1;
            out.push(match e {
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'/' => '/',
                b'\\' => '\\',
                b'\'' if q == b'\'' => '\'',
                b'"' if q == b'"' => '"',
                b'u' => {
                    let hi = self.hex4()?;
                    let cp = if (0xD800..0xDC00).contains(&hi) {
                        if !self.eat_str("\\u") {
                            return self.err("lone surrogate");
                        }
                        let lo = self.hex4()?;
                        if !(0xDC00..0xE000).contains(&lo) {
                            return self.err("lone surrogate");
                        }
                        0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                    } else if (0xDC00..0xE000).contains(&hi) {
                        return self.err("lone surrogate");
                    } else {
                        hi
                    };
                    char::from_u32(cp).expect("valid scalar")
                }
                _ => {
                    self.i -= 1;
                    return self.err("invalid escape");
                }
            });
        }
    }

    pub(super) fn number(&mut self) -> R<Value> {
        let start = self.i;
        self.eat(b'-');
        let digits = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        let int = &self.s[digits..self.i];
        if int.is_empty() {
            return self.err("expected a number");
        }
        if int.len() > 1 && int.starts_with('0') {
            return self.err("leading zero");
        }
        let mut float = false;
        if self.peek() == Some(b'.') {
            self.i += 1;
            let f = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.i += 1;
            }
            if f == self.i {
                return self.err("expected fraction digits");
            }
            float = true;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            let e = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.i += 1;
            }
            if e == self.i {
                return self.err("expected exponent digits");
            }
            float = true;
        }
        let text = &self.s[start..self.i];
        if !float && let Ok(v) = text.parse::<i64>() {
            return Ok(Value::Number(Number::from_i64(v)));
        }
        let f: f64 = text.parse().map_err(|_| Error { offset: start, message: "bad number" })?;
        Number::from_f64(f).map(Value::Number).ok_or(Error { offset: start, message: "number out of range" })
    }

}
