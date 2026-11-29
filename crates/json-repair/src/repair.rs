//! Tolerant parser that turns almost-JSON into a [`Value`].

use stdkit_json::{Map, Number, Value};

use crate::RepairError;

const MAX_DEPTH: usize = 512;

pub(crate) struct Repairer {
    s: Vec<char>,
    pos: usize,
    depth: usize,
}

fn is_open_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '\u{201c}' | '\u{201d}' | '\u{2018}' | '\u{2019}' | '`')
}

/// A straight quote is closed only by the same quote (so valid JSON is never changed);
/// a curly quote may be closed by its partner or a straight quote.
fn closes(open: char, c: char) -> bool {
    match open {
        '\u{201c}' | '\u{201d}' => matches!(c, '"' | '\u{201c}' | '\u{201d}'),
        '\u{2018}' | '\u{2019}' => matches!(c, '\'' | '\u{2018}' | '\u{2019}'),
        _ => c == open,
    }
}

/// Where a bare (unquoted) token ends.
fn ends_bare(c: char) -> bool {
    matches!(c, ',' | '}' | ']' | ':' | '\n' | '\r') || is_open_quote(c) && c != '\'' && c != '\u{2019}'
}

impl Repairer {
    pub(crate) fn new(text: &str) -> Repairer {
        Repairer { s: text.chars().collect(), pos: 0, depth: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.s.get(self.pos).copied()
    }

    fn at(&self, n: usize) -> Option<char> {
        self.s.get(self.pos + n).copied()
    }

    fn starts_with(&self, word: &str) -> bool {
        word.chars().enumerate().all(|(i, c)| self.at(i) == Some(c))
    }

    /// Skips whitespace and `//`, `/* */`, `#` comments.
    fn skip_ws(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() || c == '\u{feff}' => self.pos += 1,
                Some('/') if self.at(1) == Some('/') => self.skip_line(),
                Some('#') => self.skip_line(),
                Some('/') if self.at(1) == Some('*') => {
                    self.pos += 2;
                    while self.peek().is_some() && !self.starts_with("*/") {
                        self.pos += 1;
                    }
                    self.pos = (self.pos + 2).min(self.s.len());
                }
                _ => return,
            }
        }
    }

    fn skip_line(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.pos += 1;
        }
    }

    /// Parses the whole input: one value, or an array when several top-level values follow each other.
    pub(crate) fn top(&mut self) -> Result<Value, RepairError> {
        let mut values = Vec::new();
        loop {
            self.skip_ws();
            let Some(c) = self.peek() else { break };
            if values.is_empty() && !matches!(c, '{' | '[') && !is_open_quote(c) {
                // Leading prose: jump to the first bracket when there is one.
                if let Some(off) = self.s[self.pos..].iter().position(|&c| c == '{' || c == '[') {
                    self.pos += off;
                    continue;
                }
                values.push(self.value()?.unwrap_or(Value::Null));
                break;
            }
            if !values.is_empty() && !matches!(c, '{' | '[') {
                break; // trailing junk after the JSON
            }
            match self.value()? {
                Some(v) => values.push(v),
                None => self.pos += 1,
            }
        }
        match values.len() {
            0 => Err(RepairError::Empty),
            1 => Ok(values.pop().expect("one value")),
            _ => Ok(Value::Array(values)),
        }
    }

    fn enter(&mut self) -> Result<(), RepairError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { Err(RepairError::TooDeep) } else { Ok(()) }
    }

    /// `None` when there is no value here (end of input or a closing bracket).
    fn value(&mut self) -> Result<Option<Value>, RepairError> {
        self.skip_ws();
        let Some(c) = self.peek() else { return Ok(None) };
        let v = match c {
            '{' => self.object()?,
            '[' => self.array()?,
            '}' | ']' | ',' | ':' => return Ok(None),
            c if is_open_quote(c) => Value::String(self.string_concat()),
            '-' | '+' | '.' | '0'..='9' => self.number(),
            _ => {
                let word = self.bare_token(&[]);
                literal(&word).unwrap_or(Value::String(word))
            }
        };
        Ok(Some(v))
    }

    fn object(&mut self) -> Result<Value, RepairError> {
        self.enter()?;
        self.pos += 1;
        let mut map = Map::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                Some(']') => break,
                Some(',') => {
                    self.pos += 1;
                    continue;
                }
                _ => {}
            }
            if self.starts_with("...") {
                self.pos += 3;
                continue;
            }
            let key = match self.peek() {
                Some(c) if is_open_quote(c) => self.string_concat(),
                _ => {
                    let k = self.bare_token(&[' ', '\t']);
                    if k.is_empty() {
                        self.pos += 1; // a stray character: drop it
                        continue;
                    }
                    k
                }
            };
            self.skip_ws();
            if self.peek() == Some(':') {
                self.pos += 1;
            }
            let v = self.value()?.unwrap_or(Value::Null);
            map.insert(key, v);
        }
        self.depth -= 1;
        Ok(Value::Object(map))
    }

    fn array(&mut self) -> Result<Value, RepairError> {
        self.enter()?;
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None | Some('}') => break,
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                Some(',') | Some(':') => {
                    self.pos += 1;
                    continue;
                }
                _ => {}
            }
            if self.starts_with("...") {
                self.pos += 3;
                continue;
            }
            match self.value()? {
                Some(v) => items.push(v),
                None => self.pos += 1,
            }
        }
        self.depth -= 1;
        Ok(Value::Array(items))
    }

    /// An unquoted token up to a delimiter, trimmed. `stop` adds extra stop chars (used for keys).
    fn bare_token(&mut self, stop: &[char]) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if ends_bare(c) || stop.contains(&c) || (c == '/' && matches!(self.at(1), Some('/' | '*'))) {
                break;
            }
            self.pos += 1;
        }
        self.s[start..self.pos].iter().collect::<String>().trim().to_string()
    }

    fn number(&mut self) -> Value {
        let start = self.pos;
        let mut i = self.pos;
        let get = |i: usize| self.s.get(i).copied();
        if matches!(get(i), Some('-' | '+')) {
            i += 1;
        }
        while get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        if get(i) == Some('.') {
            i += 1;
            while get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
            }
        }
        let mut end = i;
        if matches!(get(i), Some('e' | 'E')) {
            let mut j = i + 1;
            if matches!(get(j), Some('-' | '+')) {
                j += 1;
            }
            let digits_start = j;
            while get(j).is_some_and(|c| c.is_ascii_digit()) {
                j += 1;
            }
            // `1e` with no exponent digits: keep the mantissa.
            end = if j > digits_start { j } else { i };
            i = j;
        }
        // Followed by more token characters (`1_000`, `0x1F`, `12abc`): keep the text as a string.
        if get(i).is_some_and(|c| !c.is_whitespace() && !ends_bare(c) && c != '/' && c != '#') {
            self.pos = start;
            let word = self.bare_token(&[]);
            return literal(&word).unwrap_or(Value::String(word));
        }
        self.pos = i;
        let text: String = self.s[start..end].iter().collect();
        let text = text.trim_start_matches('+');
        let digits = text.trim_start_matches('-');
        // Leading zeros (`01`) are kept as text: they are usually identifiers, not numbers.
        if digits.len() > 1 && digits.starts_with('0') && digits.as_bytes()[1].is_ascii_digit() {
            return Value::String(self.s[start..end].iter().collect());
        }
        number_value(text)
    }

    /// A quoted string, joined with following `+ "..."` parts.
    fn string_concat(&mut self) -> String {
        let mut s = self.string();
        loop {
            let save = self.pos;
            self.skip_ws();
            if self.peek() == Some('+') {
                self.pos += 1;
                self.skip_ws();
                if self.peek().is_some_and(is_open_quote) {
                    s.push_str(&self.string());
                    continue;
                }
            }
            self.pos = save;
            return s;
        }
    }

    fn string(&mut self) -> String {
        let open = self.s[self.pos];
        self.pos += 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.escape(&mut out, open);
                continue;
            }
            if closes(open, c) && self.is_real_close() {
                self.pos += 1;
                return out;
            }
            out.push(c);
            self.pos += 1;
        }
        // Unterminated at end of input: drop closing brackets that belong to the structure.
        out.trim_end_matches(['}', ']']).to_string()
    }

    /// A quote closes the string if what follows looks like JSON structure.
    fn is_real_close(&self) -> bool {
        let mut i = self.pos + 1;
        let mut newline = false;
        while let Some(&c) = self.s.get(i) {
            if c == '\n' {
                newline = true;
            }
            if !c.is_whitespace() {
                let comment = c == '/' && matches!(self.s.get(i + 1), Some('/' | '*'));
                return matches!(c, ',' | '}' | ']' | ':' | '+') || comment || (newline && is_open_quote(c));
            }
            i += 1;
        }
        true
    }

    fn escape(&mut self, out: &mut String, open: char) {
        let next = self.at(1);
        let simple = match next {
            Some('"') => Some('"'),
            Some('\\') => Some('\\'),
            Some('/') => Some('/'),
            Some('b') => Some('\u{8}'),
            Some('f') => Some('\u{c}'),
            Some('n') => Some('\n'),
            Some('r') => Some('\r'),
            Some('t') => Some('\t'),
            Some('\'') => Some('\''),
            Some(c) if c == open => Some(c),
            _ => None,
        };
        if let Some(c) = simple {
            out.push(c);
            self.pos += 2;
            return;
        }
        let hex = |r: &Repairer, from: usize, n: usize| -> Option<u32> {
            let t: String = r.s.get(from..from + n)?.iter().collect();
            u32::from_str_radix(&t, 16).ok().filter(|_| t.len() == n)
        };
        match next {
            Some('u') => {
                if let Some(hi) = hex(self, self.pos + 2, 4) {
                    self.pos += 6;
                    if (0xD800..0xDC00).contains(&hi)
                        && self.starts_with("\\u")
                        && let Some(lo) = hex(self, self.pos + 2, 4).filter(|lo| (0xDC00..0xE000).contains(lo))
                    {
                        self.pos += 6;
                        out.push(char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)).unwrap_or('\u{fffd}'));
                        return;
                    }
                    out.push(char::from_u32(hi).unwrap_or('\u{fffd}'));
                    return;
                }
            }
            Some('x') => {
                if let Some(v) = hex(self, self.pos + 2, 2) {
                    self.pos += 4;
                    out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                    return;
                }
            }
            _ => {}
        }
        // Unknown escape: keep the backslash, so no data is lost.
        out.push('\\');
        self.pos += 1;
    }
}

fn number_value(text: &str) -> Value {
    let body = text.trim_start_matches('-');
    if body.is_empty() || body == "." {
        return Value::Number(Number::from_i64(0));
    }
    let is_int = body.chars().all(|c| c.is_ascii_digit());
    if is_int && let Ok(i) = text.parse::<i64>() {
        return Value::Number(Number::from_i64(i));
    }
    let t = if text.ends_with('.') { format!("{text}0") } else { text.to_string() };
    let t = if t.starts_with('.') || t.starts_with("-.") { t.replacen('.', "0.", 1) } else { t };
    t.parse::<f64>().ok().and_then(Number::from_f64).map_or(Value::String(text.to_string()), Value::Number)
}

/// JSON, Python and JavaScript literal words.
fn literal(word: &str) -> Option<Value> {
    Some(match word {
        "true" | "True" => Value::Bool(true),
        "false" | "False" => Value::Bool(false),
        "null" | "None" | "undefined" => Value::Null,
        _ => return None,
    })
}
