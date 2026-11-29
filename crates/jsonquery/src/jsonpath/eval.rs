//! Evaluation: segments over node lists, filters, the five functions, normalized paths.

use std::rc::Rc;

use stdkit_json::{Number, Value};

use super::{Arg, Call, CmpOp, Comparable, Func, Logical, Query, Regex, Segment, Selector};
use crate::cmp::{json_eq, num_cmp};

enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

/// Path from the root, as a shared linked list (cheap to extend).
struct Path<'a> {
    parent: Option<Rc<Path<'a>>>,
    step: Step<'a>,
}

#[derive(Clone)]
struct Node<'a> {
    v: &'a Value,
    path: Option<Rc<Path<'a>>>,
}

fn child<'a>(n: &Node<'a>, v: &'a Value, step: Step<'a>, track: bool) -> Node<'a> {
    let path = track.then(|| Rc::new(Path { parent: n.path.clone(), step }));
    Node { v, path }
}

fn norm_index(i: i64, len: usize) -> Option<usize> {
    let len = len as i64;
    let k = if i < 0 { len + i } else { i };
    (0..len).contains(&k).then_some(k as usize)
}

/// RFC 9535 slice indices (section 2.3.4.2.2).
fn slice_indices(len: usize, start: Option<i64>, end: Option<i64>, step: Option<i64>) -> Vec<usize> {
    let step = step.unwrap_or(1);
    let len = len as i64;
    if step == 0 {
        return Vec::new();
    }
    let norm = |i: i64| if i >= 0 { i } else { len + i };
    let mut out = Vec::new();
    if step > 0 {
        let lo = norm(start.unwrap_or(0)).clamp(0, len);
        let hi = norm(end.unwrap_or(len)).clamp(0, len);
        let mut i = lo;
        while i < hi {
            out.push(i as usize);
            i += step;
        }
    } else {
        let hi = norm(start.unwrap_or(len - 1)).clamp(-1, len - 1);
        let lo = end.map_or(-1, |e| norm(e).clamp(-1, len - 1));
        let mut i = hi;
        while lo < i {
            out.push(i as usize);
            i += step;
        }
    }
    out
}

struct Ctx<'a> {
    root: &'a Value,
    track: bool,
}

impl<'a> Ctx<'a> {
    fn select(&self, n: &Node<'a>, sel: &Selector, out: &mut Vec<Node<'a>>) {
        match (sel, n.v) {
            (Selector::Name(k), Value::Object(m)) => {
                if let Some((key, v)) = m.iter().find(|(key, _)| *key == k.as_str()) {
                    out.push(child(n, v, Step::Key(key), self.track));
                }
            }
            (Selector::Wildcard, Value::Object(m)) => out.extend(m.iter().map(|(k, v)| child(n, v, Step::Key(k), self.track))),
            (Selector::Wildcard, Value::Array(a)) => out.extend(a.iter().enumerate().map(|(i, v)| child(n, v, Step::Index(i), self.track))),
            (Selector::Index(i), Value::Array(a)) => {
                if let Some(k) = norm_index(*i, a.len()) {
                    out.push(child(n, &a[k], Step::Index(k), self.track));
                }
            }
            (Selector::Slice(s, e, st), Value::Array(a)) => {
                out.extend(slice_indices(a.len(), *s, *e, *st).into_iter().map(|k| child(n, &a[k], Step::Index(k), self.track)));
            }
            (Selector::Filter(f), Value::Object(m)) => {
                out.extend(m.iter().filter(|(_, v)| self.test(f, v)).map(|(k, v)| child(n, v, Step::Key(k), self.track)));
            }
            (Selector::Filter(f), Value::Array(a)) => {
                out.extend(a.iter().enumerate().filter(|(_, v)| self.test(f, v)).map(|(i, v)| child(n, v, Step::Index(i), self.track)));
            }
            _ => {}
        }
    }

    /// The input node and its descendants, each before its descendants, children in order.
    fn descend(&self, n: &Node<'a>, out: &mut Vec<Node<'a>>) {
        out.push(n.clone());
        match n.v {
            Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| self.descend(&child(n, v, Step::Index(i), self.track), out)),
            Value::Object(m) => m.iter().for_each(|(k, v)| self.descend(&child(n, v, Step::Key(k), self.track), out)),
            _ => {}
        }
    }

    fn run(&self, segments: &[Segment], start: Node<'a>) -> Vec<Node<'a>> {
        let mut nodes = vec![start];
        for seg in segments {
            let mut next = Vec::new();
            match seg {
                Segment::Child(sels) => {
                    for n in &nodes {
                        for s in sels {
                            self.select(n, s, &mut next);
                        }
                    }
                }
                Segment::Descendant(sels) => {
                    for n in &nodes {
                        let mut all = Vec::new();
                        self.descend(n, &mut all);
                        for d in &all {
                            for s in sels {
                                self.select(d, s, &mut next);
                            }
                        }
                    }
                }
            }
            nodes = next;
        }
        nodes
    }

    /// A query inside a filter (no paths needed).
    fn nodes(&self, q: &Query, current: &'a Value) -> Vec<&'a Value> {
        let start = if q.absolute { self.root } else { current };
        let inner = Ctx { root: self.root, track: false };
        inner.run(&q.segments, Node { v: start, path: None }).into_iter().map(|n| n.v).collect()
    }

    fn test(&self, f: &Logical, current: &'a Value) -> bool {
        match f {
            Logical::Or(v) => v.iter().any(|x| self.test(x, current)),
            Logical::And(v) => v.iter().all(|x| self.test(x, current)),
            Logical::Not(x) => !self.test(x, current),
            Logical::Exists(q) => !self.nodes(q, current).is_empty(),
            Logical::Call(c) => self.logical_call(c, current),
            Logical::Compare(a, op, b) => compare(self.value(a, current).as_deref(), *op, self.value(b, current).as_deref()),
        }
    }

    /// A comparable's value; `None` is "Nothing".
    fn value(&self, c: &Comparable, current: &'a Value) -> Option<Cowv<'a>> {
        match c {
            Comparable::Literal(v) => Some(Cowv::Owned(v.clone())),
            Comparable::Query(q) => self.nodes(q, current).first().map(|v| Cowv::Borrowed(v)),
            Comparable::Call(c) => self.value_call(c, current),
        }
    }

    fn arg_value(&self, a: &Arg, current: &'a Value) -> Option<Cowv<'a>> {
        match a {
            Arg::Literal(v) => Some(Cowv::Owned(v.clone())),
            Arg::Query(q) => self.nodes(q, current).first().map(|v| Cowv::Borrowed(v)),
            Arg::Call(c) => self.value_call(c, current),
        }
    }

    fn arg_nodes(&self, a: &Arg, current: &'a Value) -> Vec<&'a Value> {
        match a {
            Arg::Query(q) => self.nodes(q, current),
            _ => Vec::new(),
        }
    }

    fn value_call(&self, c: &Call, current: &'a Value) -> Option<Cowv<'a>> {
        let int = |n: usize| Some(Cowv::Owned(Value::Number(Number::from_i64(n as i64))));
        match c.func {
            Func::Length => match self.arg_value(&c.args[0], current)?.as_ref() {
                Value::String(s) => int(s.chars().count()),
                Value::Array(a) => int(a.len()),
                Value::Object(m) => int(m.len()),
                _ => None,
            },
            Func::Count => int(self.arg_nodes(&c.args[0], current).len()),
            Func::Value => match self.arg_nodes(&c.args[0], current).as_slice() {
                [one] => Some(Cowv::Borrowed(one)),
                _ => None,
            },
            Func::Match | Func::Search => None,
        }
    }

    fn logical_call(&self, c: &Call, current: &'a Value) -> bool {
        let text = self.arg_value(&c.args[0], current);
        let Some(Value::String(text)) = text.as_deref() else { return false };
        let whole = c.func == Func::Match;
        match &c.regex {
            Some(Some(re)) => re.is_match(text, whole),
            Some(None) => false,
            None => match self.arg_value(&c.args[1], current).as_deref() {
                Some(Value::String(p)) => Regex::new(p).is_some_and(|re| re.is_match(text, whole)),
                _ => false,
            },
        }
    }
}

/// A value from the document or made by a function.
enum Cowv<'a> {
    Borrowed(&'a Value),
    Owned(Value),
}

impl std::ops::Deref for Cowv<'_> {
    type Target = Value;
    fn deref(&self) -> &Value {
        match self {
            Cowv::Borrowed(v) => v,
            Cowv::Owned(v) => v,
        }
    }
}

impl AsRef<Value> for Cowv<'_> {
    fn as_ref(&self) -> &Value {
        self
    }
}

fn less(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => num_cmp(x, y) == Some(std::cmp::Ordering::Less),
        (Value::String(x), Value::String(y)) => x < y,
        _ => false,
    }
}

fn equal(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => json_eq(x, y),
        _ => false,
    }
}

fn compare(a: Option<&Value>, op: CmpOp, b: Option<&Value>) -> bool {
    let lt = |x: Option<&Value>, y: Option<&Value>| matches!((x, y), (Some(x), Some(y)) if less(x, y));
    match op {
        CmpOp::Eq => equal(a, b),
        CmpOp::Ne => !equal(a, b),
        CmpOp::Lt => lt(a, b),
        CmpOp::Gt => lt(b, a),
        CmpOp::Le => lt(a, b) || equal(a, b),
        CmpOp::Ge => lt(b, a) || equal(a, b),
    }
}

pub(crate) fn query<'a>(q: &Query, doc: &'a Value, _root: &'a Value) -> Vec<&'a Value> {
    let ctx = Ctx { root: doc, track: false };
    ctx.run(&q.segments, Node { v: doc, path: None }).into_iter().map(|n| n.v).collect()
}

/// Normalized path: `$`, then `['name']` (with `\b \f \n \r \t \' \\` and `\u00xx` escapes) or `[index]`.
fn render(p: &Option<Rc<Path<'_>>>) -> String {
    let mut steps = Vec::new();
    let mut cur = p.as_deref();
    while let Some(node) = cur {
        steps.push(&node.step);
        cur = node.parent.as_deref();
    }
    let mut out = String::from("$");
    for s in steps.into_iter().rev() {
        match s {
            Step::Index(i) => out.push_str(&format!("[{i}]")),
            Step::Key(k) => {
                out.push_str("['");
                for c in k.chars() {
                    match c {
                        '\u{8}' => out.push_str("\\b"),
                        '\u{c}' => out.push_str("\\f"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        '\'' => out.push_str("\\'"),
                        '\\' => out.push_str("\\\\"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push_str("']");
            }
        }
    }
    out
}

pub(crate) fn query_located<'a>(q: &Query, doc: &'a Value) -> Vec<(String, &'a Value)> {
    let ctx = Ctx { root: doc, track: true };
    ctx.run(&q.segments, Node { v: doc, path: None }).into_iter().map(|n| (render(&n.path), n.v)).collect()
}
