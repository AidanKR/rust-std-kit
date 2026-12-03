//! RFC 9535 grammar and the function type rules (well-typedness, section 2.4.3).

use stdkit_json::Value;

use super::{Arg, Call, CmpOp, Comparable, Error, Func, Logical, Query, Regex, Segment, Selector};

/// Largest index allowed (I-JSON exact integers).
const MAX_INT: i64 = (1 << 53) - 1;

/// Deepest nesting of parentheses, filters and function calls; deeper queries are refused.
/// Keeps the recursive parser and evaluator well inside a 2 MiB thread stack.
const MAX_NEST: usize = 128;

pub(super) struct P<'a> {
    pub(super) s: &'a str,
    pub(super) b: &'a [u8],
    pub(super) i: usize,
    depth: usize,
}

pub(super) type R<T> = Result<T, Error>;

fn is_name_first(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c as u32 >= 0x80
}

impl<'a> P<'a> {
    pub(super) fn err<T>(&self, message: &'static str) -> R<T> {
        Err(Error { offset: self.i, message })
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    pub(super) fn peek_char(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }

    pub(super) fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    pub(super) fn eat_str(&mut self, t: &str) -> bool {
        if self.s[self.i..].starts_with(t) {
            self.i += t.len();
            true
        } else {
            false
        }
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    /// Segments after `$` or `@`; whitespace may come before each segment.
    fn segments(&mut self) -> R<Vec<Segment>> {
        let mut out = Vec::new();
        loop {
            let save = self.i;
            self.ws();
            match self.peek() {
                Some(b'[') => out.push(Segment::Child(self.bracketed()?)),
                Some(b'.') if self.b.get(self.i + 1) == Some(&b'.') => {
                    self.i += 2;
                    let sels = match self.peek() {
                        Some(b'[') => self.bracketed()?,
                        Some(b'*') => {
                            self.i += 1;
                            vec![Selector::Wildcard]
                        }
                        _ => vec![Selector::Name(self.shorthand()?)],
                    };
                    out.push(Segment::Descendant(sels));
                }
                Some(b'.') => {
                    self.i += 1;
                    if self.eat(b'*') {
                        out.push(Segment::Child(vec![Selector::Wildcard]));
                    } else {
                        out.push(Segment::Child(vec![Selector::Name(self.shorthand()?)]));
                    }
                }
                _ => {
                    self.i = save;
                    return Ok(out);
                }
            }
        }
    }

    fn shorthand(&mut self) -> R<String> {
        let start = self.i;
        match self.peek_char() {
            Some(c) if is_name_first(c) => {}
            _ => return self.err("expected a member name"),
        }
        while let Some(c) = self.peek_char() {
            if is_name_first(c) || c.is_ascii_digit() {
                self.i += c.len_utf8();
            } else {
                break;
            }
        }
        Ok(self.s[start..self.i].to_string())
    }

    fn bracketed(&mut self) -> R<Vec<Selector>> {
        self.i += 1; // [
        let mut sels = Vec::new();
        loop {
            self.ws();
            sels.push(self.selector()?);
            self.ws();
            if self.eat(b']') {
                return Ok(sels);
            }
            if !self.eat(b',') {
                return self.err("expected ',' or ']'");
            }
        }
    }

    fn int(&mut self) -> R<Option<i64>> {
        let start = self.i;
        let neg = self.eat(b'-');
        let digits = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == digits {
            if neg {
                return self.err("expected digits");
            }
            return Ok(None);
        }
        let text = &self.s[digits..self.i];
        if text.len() > 1 && text.starts_with('0') {
            self.i = digits;
            return self.err("leading zero");
        }
        if neg && text == "0" {
            self.i = start;
            return self.err("-0 is not an index");
        }
        match self.s[start..self.i].parse::<i64>() {
            Ok(v) if (-MAX_INT..=MAX_INT).contains(&v) => Ok(Some(v)),
            _ => {
                self.i = start;
                self.err("integer out of range")
            }
        }
    }

    fn selector(&mut self) -> R<Selector> {
        match self.peek() {
            Some(b'\'' | b'"') => Ok(Selector::Name(self.string()?)),
            Some(b'*') => {
                self.i += 1;
                Ok(Selector::Wildcard)
            }
            Some(b'?') => {
                self.i += 1;
                self.ws();
                Ok(Selector::Filter(Box::new(self.logical()?)))
            }
            _ => {
                let start = self.int()?;
                self.ws();
                if !self.eat(b':') {
                    return match start {
                        Some(v) => Ok(Selector::Index(v)),
                        None => self.err("expected a selector"),
                    };
                }
                self.ws();
                let end = self.int()?;
                self.ws();
                let step = if self.eat(b':') {
                    self.ws();
                    self.int()?
                } else {
                    None
                };
                Ok(Selector::Slice(start, end, step))
            }
        }
    }

    fn nest(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_NEST { self.err("nesting too deep") } else { Ok(()) }
    }

    fn logical(&mut self) -> R<Logical> {
        self.nest()?;
        let out = self.logical_inner();
        self.depth -= 1;
        out
    }

    fn logical_inner(&mut self) -> R<Logical> {
        let mut ors = vec![self.and()?];
        loop {
            let save = self.i;
            self.ws();
            if self.eat_str("||") {
                self.ws();
                ors.push(self.and()?);
            } else {
                self.i = save;
                break;
            }
        }
        Ok(if ors.len() == 1 { ors.pop().expect("one") } else { Logical::Or(ors) })
    }

    fn and(&mut self) -> R<Logical> {
        let mut ands = vec![self.basic()?];
        loop {
            let save = self.i;
            self.ws();
            if self.eat_str("&&") {
                self.ws();
                ands.push(self.basic()?);
            } else {
                self.i = save;
                break;
            }
        }
        Ok(if ands.len() == 1 { ands.pop().expect("one") } else { Logical::And(ands) })
    }

    fn cmp_op(&mut self) -> Option<CmpOp> {
        for (t, op) in [("==", CmpOp::Eq), ("!=", CmpOp::Ne), ("<=", CmpOp::Le), (">=", CmpOp::Ge), ("<", CmpOp::Lt), (">", CmpOp::Gt)] {
            if self.eat_str(t) {
                return Some(op);
            }
        }
        None
    }

    fn basic(&mut self) -> R<Logical> {
        if self.eat(b'!') {
            self.ws();
            if self.eat(b'(') {
                return Ok(Logical::Not(Box::new(self.paren()?)));
            }
            let start = self.i;
            return match self.comparable()? {
                Comparable::Query(q) => Ok(Logical::Not(Box::new(Logical::Exists(q)))),
                Comparable::Call(c) if returns_logical(c.func) => Ok(Logical::Not(Box::new(Logical::Call(c)))),
                _ => Err(Error { offset: start, message: "not a test expression" }),
            };
        }
        if self.eat(b'(') {
            return self.paren();
        }
        let start = self.i;
        let left = self.comparable()?;
        let save = self.i;
        self.ws();
        let Some(op) = self.cmp_op() else {
            self.i = save;
            return match left {
                Comparable::Query(q) => Ok(Logical::Exists(q)),
                Comparable::Call(c) if returns_logical(c.func) => Ok(Logical::Call(c)),
                _ => Err(Error { offset: start, message: "not a test expression" }),
            };
        };
        self.ws();
        let rstart = self.i;
        let right = self.comparable()?;
        check_comparable(&left, start)?;
        check_comparable(&right, rstart)?;
        Ok(Logical::Compare(left, op, right))
    }

    fn paren(&mut self) -> R<Logical> {
        self.ws();
        let l = self.logical()?;
        self.ws();
        if !self.eat(b')') {
            return self.err("expected ')'");
        }
        Ok(l)
    }

    fn comparable(&mut self) -> R<Comparable> {
        self.nest()?;
        let out = self.comparable_inner();
        self.depth -= 1;
        out
    }

    fn comparable_inner(&mut self) -> R<Comparable> {
        match self.peek() {
            Some(b'$' | b'@') => {
                let absolute = self.peek() == Some(b'$');
                self.i += 1;
                Ok(Comparable::Query(Query { absolute, segments: self.segments()? }))
            }
            Some(b'\'' | b'"') => Ok(Comparable::Literal(Value::String(self.string()?))),
            Some(b'-' | b'0'..=b'9') => Ok(Comparable::Literal(self.number()?)),
            _ => {
                for (t, v) in [("true", Value::Bool(true)), ("false", Value::Bool(false)), ("null", Value::Null)] {
                    if self.s[self.i..].starts_with(t) && !self.b.get(self.i + t.len()).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'(') {
                        self.i += t.len();
                        return Ok(Comparable::Literal(v));
                    }
                }
                Ok(Comparable::Call(self.call()?))
            }
        }
    }

    fn call(&mut self) -> R<Call> {
        let start = self.i;
        if !self.peek().is_some_and(|c| c.is_ascii_lowercase()) {
            return self.err("expected a filter expression");
        }
        while self.peek().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
            self.i += 1;
        }
        let func = match &self.s[start..self.i] {
            "length" => Func::Length,
            "count" => Func::Count,
            "match" => Func::Match,
            "search" => Func::Search,
            "value" => Func::Value,
            _ => return Err(Error { offset: start, message: "unknown function" }),
        };
        if !self.eat(b'(') {
            return self.err("expected '('");
        }
        self.ws();
        let mut args = Vec::new();
        if !self.eat(b')') {
            loop {
                let astart = self.i;
                let arg = match self.comparable()? {
                    Comparable::Literal(v) => Arg::Literal(v),
                    Comparable::Query(q) => Arg::Query(q),
                    Comparable::Call(c) => Arg::Call(c),
                };
                args.push((arg, astart));
                self.ws();
                if self.eat(b')') {
                    break;
                }
                if !self.eat(b',') {
                    return self.err("expected ',' or ')'");
                }
                self.ws();
            }
        }
        let arity = match func {
            Func::Length | Func::Count | Func::Value => 1,
            Func::Match | Func::Search => 2,
        };
        if args.len() != arity {
            return Err(Error { offset: start, message: "wrong number of arguments" });
        }
        for (k, (a, at)) in args.iter().enumerate() {
            let nodes_param = matches!(func, Func::Count | Func::Value);
            let ok = match a {
                Arg::Query(q) => nodes_param || is_singular(q),
                Arg::Literal(_) => !nodes_param,
                Arg::Call(c) => !nodes_param && !returns_logical(c.func),
            };
            if !ok {
                return Err(Error { offset: *at, message: if k == 0 { "argument of the wrong type" } else { "second argument of the wrong type" } });
            }
        }
        let args: Vec<Arg> = args.into_iter().map(|a| a.0).collect();
        let regex = match (&func, args.get(1)) {
            (Func::Match | Func::Search, Some(Arg::Literal(Value::String(p)))) => Some(Regex::new(p)),
            _ => None,
        };
        Ok(Call { func, args, regex })
    }
}

fn returns_logical(f: Func) -> bool {
    matches!(f, Func::Match | Func::Search)
}

/// Only `["name"]` / `.name` / `[index]` child segments.
pub(crate) fn is_singular(q: &Query) -> bool {
    q.segments.iter().all(|s| matches!(s, Segment::Child(v) if v.len() == 1 && matches!(v[0], Selector::Name(_) | Selector::Index(_))))
}

fn check_comparable(c: &Comparable, at: usize) -> R<()> {
    match c {
        Comparable::Query(q) if !is_singular(q) => Err(Error { offset: at, message: "non-singular query in a comparison" }),
        Comparable::Call(f) if returns_logical(f.func) => Err(Error { offset: at, message: "logical function in a comparison" }),
        _ => Ok(()),
    }
}

pub(crate) fn parse(s: &str) -> R<Query> {
    let mut p = P { s, b: s.as_bytes(), i: 0, depth: 0 };
    if !p.eat(b'$') {
        return p.err("expected '$'");
    }
    let segments = p.segments()?;
    if p.i != s.len() {
        return p.err("unexpected character");
    }
    Ok(Query { absolute: true, segments })
}
