//! The prefix parser behind [`parse_partial`](super::parse_partial).

use stdkit_json::{Map, Number, Value};

use super::{PartialError, PartialOptions};

const MAX_DEPTH: usize = 512;

pub(super) struct P {
    pub(super) s: Vec<char>,
    pub(super) pos: usize,
    pub(super) depth: usize,
    pub(super) opts: PartialOptions,
}

/// A parsed value and whether it is finished.
type Piece = Option<(Value, bool)>;

impl P {
    pub(super) fn err(&self, msg: &'static str) -> PartialError {
        PartialError { msg, pos: self.pos }
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.s.get(self.pos).copied()
    }

    pub(super) fn ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    pub(super) fn value(&mut self) -> Result<Piece, PartialError> {
        match self.peek() {
            None => Ok(None),
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => {
                let (s, done) = self.string()?;
                Ok((done || self.opts.strings).then_some((Value::String(s), done)))
            }
            Some('-' | '0'..='9') => self.number(),
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('n') => self.literal("null", Value::Null),
            Some(_) => Err(self.err("expected a JSON value")),
        }
    }

    fn enter(&mut self) -> Result<(), PartialError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err("nesting deeper than 512 levels"));
        }
        self.pos += 1;
        self.ws();
        Ok(())
    }

    fn array(&mut self) -> Result<Piece, PartialError> {
        self.enter()?;
        let mut items = Vec::new();
        if self.peek() == Some(']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Some((Value::Array(items), true)));
        }
        loop {
            let item = self.value()?;
            let item_done = item.as_ref().is_some_and(|(_, d)| *d);
            if let Some((v, _)) = item {
                items.push(v);
            }
            if !item_done {
                return Ok(Some((Value::Array(items), false))); // input ended inside the item
            }
            self.ws();
            match self.peek() {
                None => return Ok(Some((Value::Array(items), false))),
                Some(',') => {
                    self.pos += 1;
                    self.ws();
                }
                Some(']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Some((Value::Array(items), true)));
                }
                Some(_) => return Err(self.err("expected ',' or ']'")),
            }
        }
    }

    fn object(&mut self) -> Result<Piece, PartialError> {
        self.enter()?;
        let mut map = Map::new();
        if self.peek() == Some('}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Some((Value::Object(map), true)));
        }
        loop {
            match self.peek() {
                None => return Ok(Some((Value::Object(map), false))),
                Some('"') => {}
                Some(_) => return Err(self.err("expected a string key")),
            }
            let (key, key_done) = self.string()?;
            self.ws();
            if !key_done || self.peek().is_none() {
                return Ok(Some((Value::Object(map), false)));
            }
            if self.peek() != Some(':') {
                return Err(self.err("expected ':'"));
            }
            self.pos += 1;
            self.ws();
            let value = self.value()?;
            let value_done = value.as_ref().is_some_and(|(_, d)| *d);
            if let Some((v, _)) = value {
                map.insert(key, v);
            }
            if !value_done {
                return Ok(Some((Value::Object(map), false)));
            }
            self.ws();
            match self.peek() {
                None => return Ok(Some((Value::Object(map), false))),
                Some(',') => {
                    self.pos += 1;
                    self.ws();
                }
                Some('}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Some((Value::Object(map), true)));
                }
                Some(_) => return Err(self.err("expected ',' or '}'")),
            }
        }
    }

    fn literal(&mut self, word: &str, v: Value) -> Result<Piece, PartialError> {
        for c in word.chars() {
            match self.peek() {
                None => return Ok(self.opts.literals.then_some((v, false))),
                Some(x) if x == c => self.pos += 1,
                Some(_) => return Err(self.err("invalid literal")),
            }
        }
        Ok(Some((v, true)))
    }

    fn number(&mut self) -> Result<Piece, PartialError> {
        let start = self.pos;
        let digits = |p: &mut P| {
            let s = p.pos;
            while p.peek().is_some_and(|c| c.is_ascii_digit()) {
                p.pos += 1;
            }
            p.pos - s
        };
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        match self.peek() {
            Some('0') => self.pos += 1,
            Some('1'..='9') => {
                digits(self);
            }
            None => return Ok(None),
            Some(_) => return Err(self.err("invalid number")),
        }
        let mut usable = self.pos; // end of the longest prefix that is a number by itself
        let mut float = false;
        if self.peek() == Some('.') {
            self.pos += 1;
            if digits(self) == 0 && self.peek().is_some() {
                return Err(self.err("invalid number"));
            }
            if self.s[self.pos - 1] != '.' {
                usable = self.pos;
                float = true;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.pos += 1;
            }
            if digits(self) == 0 && self.peek().is_some() {
                return Err(self.err("invalid number"));
            }
            if self.s[self.pos - 1].is_ascii_digit() {
                usable = self.pos;
                float = true;
            }
        }
        let at_end = self.peek().is_none();
        if at_end && !self.opts.numbers {
            return Ok(None);
        }
        let text: String = self.s[start..usable].iter().collect();
        let n = if float {
            text.parse::<f64>().ok().and_then(Number::from_f64)
        } else {
            text.parse::<i64>().ok().map(Number::from_i64).or_else(|| text.parse::<f64>().ok().and_then(Number::from_f64))
        };
        Ok(n.map(|n| (Value::Number(n), !at_end)))
    }

    /// Returns the text and whether the closing quote was seen.
    fn string(&mut self) -> Result<(String, bool), PartialError> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else { return Ok((out, false)) };
            match c {
                '"' => {
                    self.pos += 1;
                    return Ok((out, true));
                }
                '\\' => {
                    if !self.escape(&mut out)? {
                        self.pos = self.s.len(); // input ended inside the escape
                        return Ok((out, false));
                    }
                }
                c if (c as u32) < 0x20 => return Err(self.err("control character in string")),
                c => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// `Ok(false)` if the input ends before the escape is complete.
    fn escape(&mut self, out: &mut String) -> Result<bool, PartialError> {
        let Some(&c) = self.s.get(self.pos + 1) else { return Ok(false) };
        let simple = match c {
            '"' => '"',
            '\\' => '\\',
            '/' => '/',
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => return self.unicode(out),
            _ => return Err(self.err("invalid escape")),
        };
        out.push(simple);
        self.pos += 2;
        Ok(true)
    }

    fn unicode(&mut self, out: &mut String) -> Result<bool, PartialError> {
        let hex = |p: &P, at: usize| -> Result<Option<u32>, PartialError> {
            let mut v = 0;
            for i in 0..4 {
                match p.s.get(at + i) {
                    None => return Ok(None),
                    Some(c) => v = v * 16 + c.to_digit(16).ok_or_else(|| p.err("invalid \\u escape"))?,
                }
            }
            Ok(Some(v))
        };
        let Some(hi) = hex(self, self.pos + 2)? else { return Ok(false) };
        if (0xD800..0xDC00).contains(&hi) {
            // need the low surrogate too
            match (self.s.get(self.pos + 6), self.s.get(self.pos + 7)) {
                (None, _) | (Some('\\'), None) => return Ok(false),
                (Some('\\'), Some('u')) => {}
                _ => return Err(self.err("lone surrogate")),
            }
            let Some(lo) = hex(self, self.pos + 8)? else { return Ok(false) };
            if !(0xDC00..0xE000).contains(&lo) {
                return Err(self.err("lone surrogate"));
            }
            out.push(char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)).expect("valid pair"));
            self.pos += 12;
            return Ok(true);
        }
        if (0xDC00..0xE000).contains(&hi) {
            return Err(self.err("lone surrogate"));
        }
        out.push(char::from_u32(hi).expect("not a surrogate"));
        self.pos += 6;
        Ok(true)
    }
}
