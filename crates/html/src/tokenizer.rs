//! HTML tokenizer (WHATWG-style, without foreign content or error reporting).

use crate::entities::ENTITIES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Start { name: String, attrs: Vec<(String, String)> },
    End { name: String },
    Text(String),
    Comment(String),
}

/// Elements whose content is raw text (no tags, no character references). `<noscript>` is
/// parsed as markup, as with scripting disabled (what markdownify and turndown see).
const RAWTEXT: &[&str] = &["script", "style", "xmp", "iframe", "noembed", "noframes"];
/// Elements whose content is text with character references.
const RCDATA: &[&str] = &["title", "textarea"];

/// Windows-1252 code points for numeric references &#x80;–&#x9F;.
const C1: [u32; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D,
    0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D,
    0x017E, 0x0178,
];

/// Decodes character references in `s` (`in_attr` applies the attribute-value legacy rule).
pub(crate) fn decode_entities(s: &str, in_attr: bool) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some((c, used)) = numeric_ref(rest) {
            out.push(c);
            rest = &rest[used..];
        } else if let Some((rep, used)) = named_ref(rest, in_attr) {
            out.push_str(rep);
            rest = &rest[used..];
        } else {
            out.push('&');
        }
    }
    out.push_str(rest);
    out
}

fn numeric_ref(s: &str) -> Option<(char, usize)> {
    let body = s.strip_prefix('#')?;
    let (hex, digits_from) = match body.as_bytes().first() {
        Some(b'x' | b'X') => (true, 2),
        _ => (false, 1),
    };
    let radix = if hex { 16 } else { 10 };
    let digits: String = s[digits_from..].chars().take_while(|c| c.is_digit(radix)).collect();
    if digits.is_empty() {
        return None;
    }
    let mut used = digits_from + digits.len();
    if s[used..].starts_with(';') {
        used += 1;
    }
    let v = u32::from_str_radix(&digits, radix).unwrap_or(u32::MAX);
    let cp = match v {
        0 => 0xFFFD,
        0x80..=0x9F => C1[(v - 0x80) as usize],
        0xD800..=0xDFFF => 0xFFFD,
        v if v > 0x10FFFF => 0xFFFD,
        v => v,
    };
    Some((char::from_u32(cp).unwrap_or('\u{fffd}'), used))
}

fn named_ref(s: &str, in_attr: bool) -> Option<(&'static str, usize)> {
    let run = s.bytes().take_while(u8::is_ascii_alphanumeric).count().min(32);
    if run == 0 {
        return None;
    }
    let with_semi = s.as_bytes().get(run) == Some(&b';');
    let max = run + usize::from(with_semi);
    for len in (1..=max).rev() {
        let name = &s[..len];
        if let Ok(i) = ENTITIES.binary_search_by(|(k, _)| k.cmp(&name)) {
            let after = s.as_bytes().get(len).copied();
            if !name.ends_with(';') && in_attr && after.is_some_and(|b| b == b'=' || b.is_ascii_alphanumeric()) {
                return None;
            }
            return Some((ENTITIES[i].1, len));
        }
    }
    None
}

pub(crate) struct Tokenizer<'a> {
    s: &'a str,
    pos: usize,
    /// Set after a raw-text or RCDATA start tag: read text up to `</name`.
    raw: Option<(&'static str, bool)>,
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(s: &'a str) -> Tokenizer<'a> {
        Tokenizer { s, pos: 0, raw: None }
    }

    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    pub(crate) fn next_token(&mut self) -> Option<Token> {
        if self.pos >= self.s.len() {
            return None;
        }
        if let Some((name, rcdata)) = self.raw.take() {
            let end = find_end_tag(self.rest(), name).unwrap_or(self.rest().len());
            let text = &self.rest()[..end];
            self.pos += end;
            if !text.is_empty() {
                return Some(Token::Text(if rcdata { decode_entities(text, false) } else { text.to_string() }));
            }
        }
        let rest = self.rest();
        if let Some(body) = rest.strip_prefix("<!--") {
            let (text, used) = match body.find("-->") {
                Some(i) => (&body[..i], 4 + i + 3),
                None => (body, rest.len()),
            };
            self.pos += used;
            return Some(Token::Comment(text.to_string()));
        }
        if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</>") {
            let used = rest.find('>').map_or(rest.len(), |i| i + 1);
            self.pos += used;
            return Some(Token::Comment(rest[2..used.saturating_sub(1).max(2)].to_string()));
        }
        let b = rest.as_bytes();
        if b[0] == b'<' && b.len() > 1 && (b[1].is_ascii_alphabetic() || (b[1] == b'/' && b.get(2).is_some_and(u8::is_ascii_alphabetic))) {
            return Some(self.tag());
        }
        // text up to the next '<' that can start markup
        let mut end = 1;
        while end < b.len() && b[end] != b'<' {
            end += 1;
        }
        let text = &rest[..end];
        self.pos += end;
        Some(Token::Text(decode_entities(text, false)))
    }

    fn tag(&mut self) -> Token {
        let s = self.s.as_bytes();
        let end_tag = s[self.pos + 1] == b'/';
        self.pos += if end_tag { 2 } else { 1 };
        let start = self.pos;
        while self.pos < s.len() && !s[self.pos].is_ascii_whitespace() && s[self.pos] != b'/' && s[self.pos] != b'>' {
            self.pos += 1;
        }
        let name = self.s[start..self.pos].to_ascii_lowercase();
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            while self.pos < s.len() && (s[self.pos].is_ascii_whitespace() || s[self.pos] == b'/') {
                self.pos += 1;
            }
            if self.pos >= s.len() {
                break;
            }
            if s[self.pos] == b'>' {
                self.pos += 1;
                break;
            }
            let ks = self.pos;
            self.pos += 1; // a name may start with '='
            while self.pos < s.len() && !s[self.pos].is_ascii_whitespace() && !matches!(s[self.pos], b'/' | b'>' | b'=') {
                self.pos += 1;
            }
            let key = self.s[ks..self.pos].to_ascii_lowercase();
            while self.pos < s.len() && s[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
            let mut value = String::new();
            if self.pos < s.len() && s[self.pos] == b'=' {
                self.pos += 1;
                while self.pos < s.len() && s[self.pos].is_ascii_whitespace() {
                    self.pos += 1;
                }
                if self.pos < s.len() && (s[self.pos] == b'"' || s[self.pos] == b'\'') {
                    let q = s[self.pos];
                    let vs = self.pos + 1;
                    let ve = self.s[vs..].bytes().position(|c| c == q).map_or(s.len(), |i| vs + i);
                    value = decode_entities(&self.s[vs..ve], true);
                    self.pos = (ve + 1).min(s.len());
                } else {
                    let vs = self.pos;
                    while self.pos < s.len() && !s[self.pos].is_ascii_whitespace() && s[self.pos] != b'>' {
                        self.pos += 1;
                    }
                    value = decode_entities(&self.s[vs..self.pos], true);
                }
            }
            if !end_tag && !attrs.iter().any(|(k, _)| *k == key) {
                attrs.push((key, value));
            }
        }
        if end_tag {
            return Token::End { name };
        }
        if let Some(r) = RAWTEXT.iter().find(|r| **r == name) {
            self.raw = Some((r, false));
        } else if let Some(r) = RCDATA.iter().find(|r| **r == name) {
            self.raw = Some((r, true));
        }
        Token::Start { name, attrs }
    }
}

/// Byte offset of `</name` (case-insensitive) followed by whitespace, `/` or `>`.
fn find_end_tag(s: &str, name: &str) -> Option<usize> {
    let b = s.as_bytes();
    let n = name.len();
    let mut i = 0;
    while let Some(off) = s[i..].find("</") {
        let at = i + off;
        let cand = b.get(at + 2..at + 2 + n);
        let after = b.get(at + 2 + n).copied();
        if cand.is_some_and(|c| c.eq_ignore_ascii_case(name.as_bytes()))
            && after.is_none_or(|c| c.is_ascii_whitespace() || c == b'/' || c == b'>')
        {
            return Some(at);
        }
        i = at + 2;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::decode_entities as d;

    #[test]
    fn character_references() {
        assert_eq!(d("&amp; &lt;b&gt; &quot;", false), "& <b> \"");
        assert_eq!(d("&#65;&#x42;&#X43;&#0;&#x80;", false), "ABC\u{fffd}\u{20ac}");
        assert_eq!(d("&notit; &copy &copy;", false), "\u{ac}it; \u{a9} \u{a9}");
        assert_eq!(d("?a=1&copy=2", true), "?a=1&copy=2");
        assert_eq!(d("&nosuch; & x", false), "&nosuch; & x");
    }
}
