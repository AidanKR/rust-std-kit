//! JMESPath tokens, as jmespath.py 1.1.0's lexer produces them.

use stdkit_json::Value;

use super::{Error, ErrorKind};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Dot,
    Star,
    RBracket,
    Comma,
    Colon,
    Current,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Ident(String),
    Quoted(String),
    Flatten,
    Filter,
    LBracket,
    Literal(Value),
    Or,
    Pipe,
    And,
    Expref,
    Number(i64),
    Lt,
    Le,
    Gt,
    Ge,
    Ne,
    Not,
    Eq,
    Eof,
}

impl Tok {
    /// Binding power (jmespath.py `Parser.BINDING_POWER`).
    pub(crate) fn bp(&self) -> u8 {
        match self {
            Tok::Pipe => 1,
            Tok::Or => 2,
            Tok::And => 3,
            Tok::Eq | Tok::Gt | Tok::Lt | Tok::Ge | Tok::Le | Tok::Ne => 5,
            Tok::Flatten => 9,
            Tok::Star => 20,
            Tok::Filter => 21,
            Tok::Dot => 40,
            Tok::Not => 45,
            Tok::LBrace => 50,
            Tok::LBracket => 55,
            Tok::LParen => 60,
            _ => 0,
        }
    }
}

fn syntax(msg: &str) -> Error {
    Error { kind: ErrorKind::Syntax, message: msg.to_string() }
}

/// Text up to `delim`, keeping each `\` together with the char after it.
fn until(c: &[char], i: &mut usize, delim: char) -> Result<String, Error> {
    let mut buf = String::new();
    *i += 1;
    loop {
        let Some(&ch) = c.get(*i) else { return Err(syntax(&format!("unclosed {delim} delimiter"))) };
        if ch == delim {
            *i += 1;
            return Ok(buf);
        }
        if ch == '\\' {
            buf.push('\\');
            *i += 1;
            let Some(&n) = c.get(*i) else { return Err(syntax(&format!("unclosed {delim} delimiter"))) };
            buf.push(n);
        } else {
            buf.push(ch);
        }
        *i += 1;
    }
}

fn number(c: &[char], i: &mut usize) -> String {
    let start = *i;
    *i += 1;
    while c.get(*i).is_some_and(|d| d.is_ascii_digit()) {
        *i += 1;
    }
    c[start..*i].iter().collect()
}

fn parse_int(s: &str) -> i64 {
    // Python ints are unbounded; past i64 the index or slice bound is out of range anyway.
    s.parse().unwrap_or(if s.starts_with('-') { i64::MIN } else { i64::MAX })
}

pub(crate) fn tokenize(expr: &str) -> Result<Vec<Tok>, Error> {
    if expr.is_empty() {
        return Err(syntax("empty expression"));
    }
    let c: Vec<char> = expr.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let two = |i: usize, next: char, yes: Tok, no: Tok| if c.get(i + 1) == Some(&next) { (yes, 2) } else { (no, 1) };
    while i < c.len() {
        let ch = c[i];
        let simple = match ch {
            '.' => Some(Tok::Dot),
            '*' => Some(Tok::Star),
            ']' => Some(Tok::RBracket),
            ',' => Some(Tok::Comma),
            ':' => Some(Tok::Colon),
            '@' => Some(Tok::Current),
            '(' => Some(Tok::LParen),
            ')' => Some(Tok::RParen),
            '{' => Some(Tok::LBrace),
            '}' => Some(Tok::RBrace),
            _ => None,
        };
        if let Some(t) = simple {
            out.push(t);
            i += 1;
            continue;
        }
        match ch {
            'a'..='z' | 'A'..='Z' | '_' => {
                let start = i;
                while c.get(i).is_some_and(|d| d.is_ascii_alphanumeric() || *d == '_') {
                    i += 1;
                }
                out.push(Tok::Ident(c[start..i].iter().collect()));
            }
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '[' => match c.get(i + 1) {
                Some(']') => {
                    out.push(Tok::Flatten);
                    i += 2;
                }
                Some('?') => {
                    out.push(Tok::Filter);
                    i += 2;
                }
                _ => {
                    out.push(Tok::LBracket);
                    i += 1;
                }
            },
            '\'' => {
                let s = until(&c, &mut i, '\'')?.replace("\\'", "'");
                out.push(Tok::Literal(Value::String(s)));
            }
            '|' | '&' | '<' | '>' | '!' => {
                let (t, n) = match ch {
                    '|' => two(i, '|', Tok::Or, Tok::Pipe),
                    '&' => two(i, '&', Tok::And, Tok::Expref),
                    '<' => two(i, '=', Tok::Le, Tok::Lt),
                    '>' => two(i, '=', Tok::Ge, Tok::Gt),
                    _ => two(i, '=', Tok::Ne, Tok::Not),
                };
                out.push(t);
                i += n;
            }
            '`' => {
                let lexeme = until(&c, &mut i, '`')?.replace("\\`", "`");
                let v = stdkit_json::from_str(&lexeme)
                    .or_else(|_| stdkit_json::from_str(&format!("\"{}\"", lexeme.trim_start())))
                    .map_err(|_| syntax(&format!("bad literal {lexeme}")))?;
                out.push(Tok::Literal(v));
            }
            '0'..='9' => {
                let s = number(&c, &mut i);
                out.push(Tok::Number(parse_int(&s)));
            }
            '-' => {
                let s = number(&c, &mut i);
                if s.len() == 1 {
                    return Err(syntax("unknown token '-'"));
                }
                out.push(Tok::Number(parse_int(&s)));
            }
            '"' => {
                let lexeme = format!("\"{}\"", until(&c, &mut i, '"')?);
                match stdkit_json::from_str(&lexeme) {
                    Ok(Value::String(s)) => out.push(Tok::Quoted(s)),
                    _ => return Err(syntax("bad quoted identifier")),
                }
            }
            '=' if c.get(i + 1) == Some(&'=') => {
                out.push(Tok::Eq);
                i += 2;
            }
            _ => return Err(syntax(&format!("unknown token {ch}"))),
        }
    }
    out.push(Tok::Eof);
    Ok(out)
}
