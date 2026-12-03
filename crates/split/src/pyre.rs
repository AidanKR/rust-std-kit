//! The part of Python's `re` the separators need: literals and escapes, `.`, classes,
//! groups, alternation, greedy and lazy quantifiers, look-ahead and look-behind, `^` and `$`
//! (Python meaning: `$` also matches before a final `\n`), and `re.split` with one capturing
//! group (Python 3.7+ empty-match rules). Backtracking, so the leftmost match and the choice
//! among alternatives are Python's.

use crate::pyspace;

#[derive(Debug, Clone)]
enum Item {
    Range(char, char),
    Space(bool),
    Digit(bool),
    Word(bool),
}

#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class(bool, Vec<Item>),
    Start,
    End,
    Group(Box<Node>),
    Look { behind: bool, negate: bool, node: Box<Node> },
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat { node: Box<Node>, min: usize, max: Option<usize>, greedy: bool },
}

/// A compiled pattern.
#[derive(Debug, Clone)]
pub(crate) struct Regex(Node, bool);

/// Whether matching can recurse once per repetition: a repeated node that is not a
/// single character (single-character repetition runs as a loop). Only such patterns
/// need the big stack; the others recurse no deeper than the pattern itself.
fn repeats_groups(n: &Node) -> bool {
    match n {
        Node::Repeat { node, .. } => one_char(node).is_none() || repeats_groups(node),
        Node::Group(x) | Node::Look { node: x, .. } => repeats_groups(x),
        Node::Concat(v) | Node::Alt(v) => v.iter().any(repeats_groups),
        _ => false,
    }
}

fn item_matches(it: &Item, c: char) -> bool {
    match *it {
        Item::Range(a, b) => (a..=b).contains(&c),
        Item::Space(neg) => pyspace(c) != neg,
        Item::Digit(neg) => c.is_ascii_digit() != neg,
        Item::Word(neg) => (c.is_alphanumeric() || c == '_') != neg,
    }
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    depth: usize,
}

/// Deepest group nesting; deeper patterns are refused (and then used as literal text).
const MAX_GROUP_DEPTH: usize = 100;

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }

    fn alt(&mut self) -> Option<Node> {
        let mut v = vec![self.concat()?];
        while self.eat('|') {
            v.push(self.concat()?);
        }
        Some(if v.len() == 1 { v.pop()? } else { Node::Alt(v) })
    }

    fn concat(&mut self) -> Option<Node> {
        let mut v = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            v.push(self.quant(atom)?);
        }
        Some(Node::Concat(v))
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect::<String>().parse().ok()
    }

    fn quant(&mut self, atom: Node) -> Option<Node> {
        let save = self.i;
        let (min, max) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                self.i += 1;
                let Some(lo) = self.number() else {
                    self.i = save;
                    return Some(atom); // a literal `{`, as in Python
                };
                let hi = if self.eat(',') { if self.peek() == Some('}') { None } else { Some(self.number()?) } } else { Some(lo) };
                if !self.eat('}') {
                    self.i = save;
                    return Some(atom);
                }
                let greedy = !self.eat('?');
                return Some(Node::Repeat { node: Box::new(atom), min: lo, max: hi, greedy });
            }
            _ => return Some(atom),
        };
        self.i += 1;
        let greedy = !self.eat('?');
        Some(Node::Repeat { node: Box::new(atom), min, max, greedy })
    }

    fn escape(&mut self) -> Option<Result<char, Item>> {
        let c = self.peek()?;
        self.i += 1;
        Some(match c {
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'r' => Ok('\r'),
            'f' => Ok('\u{c}'),
            'v' => Ok('\u{b}'),
            's' => Err(Item::Space(false)),
            'S' => Err(Item::Space(true)),
            'd' => Err(Item::Digit(false)),
            'D' => Err(Item::Digit(true)),
            'w' => Err(Item::Word(false)),
            'W' => Err(Item::Word(true)),
            c if !c.is_ascii_alphanumeric() => Ok(c),
            _ => return None,
        })
    }

    fn atom(&mut self) -> Option<Node> {
        let c = self.peek()?;
        self.i += 1;
        Some(match c {
            '(' => {
                let (look, behind, negate) = if self.eat('?') {
                    if self.eat(':') {
                        (false, false, false)
                    } else if self.eat('=') {
                        (true, false, false)
                    } else if self.eat('!') {
                        (true, false, true)
                    } else if self.eat('<') {
                        let neg = if self.eat('!') { true } else if self.eat('=') { false } else { return None };
                        (true, true, neg)
                    } else {
                        return None;
                    }
                } else {
                    (false, false, false)
                };
                self.depth += 1;
                if self.depth > MAX_GROUP_DEPTH {
                    return None;
                }
                let inner = self.alt()?;
                if !self.eat(')') {
                    return None;
                }
                self.depth -= 1;
                if look { Node::Look { behind, negate, node: Box::new(inner) } } else { Node::Group(Box::new(inner)) }
            }
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '\\' => match self.escape()? {
                Ok(c) => Node::Char(c),
                Err(it) => Node::Class(false, vec![it]),
            },
            '[' => {
                let neg = self.eat('^');
                let mut items = Vec::new();
                let mut first = true;
                loop {
                    let c = self.peek()?;
                    if c == ']' && !first {
                        self.i += 1;
                        break;
                    }
                    first = false;
                    self.i += 1;
                    let lo = if c == '\\' {
                        match self.escape()? {
                            Ok(c) => c,
                            Err(it) => {
                                items.push(it);
                                continue;
                            }
                        }
                    } else {
                        c
                    };
                    if self.peek() == Some('-') && self.s.get(self.i + 1).is_some_and(|&n| n != ']') {
                        self.i += 1;
                        let mut hi = self.peek()?;
                        self.i += 1;
                        if hi == '\\' {
                            hi = self.escape()?.ok()?;
                        }
                        items.push(Item::Range(lo, hi));
                    } else {
                        items.push(Item::Range(lo, lo));
                    }
                }
                Node::Class(neg, items)
            }
            '*' | '+' | '?' | ')' => return None,
            c => Node::Char(c),
        })
    }
}

/// Continuation-passing backtracking matcher over chars.
struct M<'a> {
    t: &'a [char],
    depth: std::cell::Cell<usize>,
}

/// Deepest backtracking recursion (nested `node` calls). Going deeper panics with a
/// message instead of overflowing the stack; Python's `re` has no such limit.
const MAX_BACKTRACK_DEPTH: usize = 100_000;

/// Texts longer than this are matched on a thread with [`BIG_STACK`], since recursion
/// grows with the number of repetitions matched (measured: about 1,000 repetitions of
/// `(?:ab)+` overflowed a 2 MiB stack).
const INLINE_CHARS: usize = 64;

/// Stack for long texts; only the pages actually used are committed.
const BIG_STACK: usize = 512 << 20;

/// Runs `f` here for short texts and on a big-stack thread for long ones.
fn with_stack<T: Send>(chars: usize, f: impl FnOnce() -> T + Send) -> T {
    if chars <= INLINE_CHARS {
        return f();
    }
    std::thread::scope(|s| match std::thread::Builder::new().stack_size(BIG_STACK).spawn_scoped(s, f).expect("spawn regex thread").join() {
        Ok(v) => v,
        Err(e) => std::panic::resume_unwind(e),
    })
}

impl M<'_> {
    fn node(&self, n: &Node, pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        let d = self.depth.get() + 1;
        assert!(d <= MAX_BACKTRACK_DEPTH, "regex backtracking deeper than {MAX_BACKTRACK_DEPTH} levels");
        self.depth.set(d);
        let r = self.node_inner(n, pos, k);
        self.depth.set(d - 1);
        r
    }

    fn node_inner(&self, n: &Node, pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        let t = self.t;
        match n {
            Node::Char(c) => t.get(pos) == Some(c) && k(pos + 1),
            Node::Any => t.get(pos).is_some_and(|&c| c != '\n') && k(pos + 1),
            Node::Class(neg, items) => t.get(pos).is_some_and(|&c| items.iter().any(|it| item_matches(it, c)) != *neg) && k(pos + 1),
            Node::Start => pos == 0 && k(pos),
            Node::End => (pos == t.len() || (pos + 1 == t.len() && t[pos] == '\n')) && k(pos),
            Node::Group(inner) => self.node(inner, pos, k),
            Node::Look { behind, negate, node } => {
                let found = if *behind {
                    (0..=pos).rev().any(|start| self.node(node, start, &mut |e| e == pos))
                } else {
                    self.node(node, pos, &mut |_| true)
                };
                found != *negate && k(pos)
            }
            Node::Concat(v) => self.seq(v, pos, k),
            Node::Alt(v) => v.iter().any(|x| self.node(x, pos, k)),
            Node::Repeat { node, min, max, greedy } => match one_char(node) {
                Some(test) => self.rep_chars(test, *min, *max, *greedy, pos, k),
                None => self.rep(node, *min, *max, *greedy, 0, pos, usize::MAX, k),
            },
        }
    }

    /// Repetition of a one-character node without recursion: the run is measured once and
    /// the continuation tried at each length, longest first when greedy and shortest first
    /// when lazy, which is the order `rep` tries them in.
    fn rep_chars(&self, test: impl Fn(char) -> bool, min: usize, max: Option<usize>, greedy: bool, pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        let cap = max.unwrap_or(usize::MAX);
        let run = self.t[pos.min(self.t.len())..].iter().take(cap).take_while(|&&c| test(c)).count();
        if run < min {
            return false;
        }
        if greedy { (min..=run).rev().any(|n| k(pos + n)) } else { (min..=run).any(|n| k(pos + n)) }
    }

    fn seq(&self, v: &[Node], pos: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        match v.split_first() {
            None => k(pos),
            Some((first, rest)) => self.node(first, pos, &mut |p| self.seq(rest, p, k)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rep(&self, n: &Node, min: usize, max: Option<usize>, greedy: bool, count: usize, pos: usize, last: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        let can_more = max.is_none_or(|m| count < m) && pos != last; // no endless empty iterations
        let more = |k: &mut dyn FnMut(usize) -> bool| can_more && self.node(n, pos, &mut |p| self.rep(n, min, max, greedy, count + 1, p, pos, k));
        if count < min {
            return more(k);
        }
        // the order is the point: greedy tries one more repetition first, lazy one fewer
        if greedy {
            return more(k) || k(pos);
        }
        k(pos) || more(k)
    }
}

/// The character test of a node that always matches exactly one character.
fn one_char(n: &Node) -> Option<Box<dyn Fn(char) -> bool + '_>> {
    match n {
        Node::Char(x) => Some(Box::new(move |c| c == *x)),
        Node::Any => Some(Box::new(|c| c != '\n')),
        Node::Class(neg, items) => Some(Box::new(move |c| items.iter().any(|it| item_matches(it, c)) != *neg)),
        Node::Group(inner) => one_char(inner),
        _ => None,
    }
}

/// Whether a match of `n` can start with `c` (`None`: cannot tell, e.g. it may be empty).
fn may_start(n: &Node, c: char) -> Option<bool> {
    match n {
        Node::Char(x) => Some(*x == c),
        Node::Any => Some(c != '\n'),
        Node::Class(neg, items) => Some(items.iter().any(|it| item_matches(it, c)) != *neg),
        Node::Group(inner) => may_start(inner, c),
        Node::Concat(v) => v.first().and_then(|f| may_start(f, c)),
        Node::Alt(v) => v.iter().try_fold(false, |acc, x| may_start(x, c).map(|b| acc || b)),
        Node::Repeat { node, min, .. } if *min >= 1 => may_start(node, c),
        _ => None,
    }
}

impl Regex {
    pub(crate) fn new(pattern: &str) -> Option<Regex> {
        let s: Vec<char> = pattern.chars().collect();
        let mut p = Parser { s: &s, i: 0, depth: 0 };
        let n = p.alt()?;
        (p.i == s.len()).then(|| {
            let deep = repeats_groups(&n);
            Regex(n, deep)
        })
    }

    /// Leftmost match starting at or after `from` (char index); with `non_empty_at_from`,
    /// an empty match exactly at `from` is skipped (Python's `must_advance`).
    pub(crate) fn find_at(&self, t: &[char], from: usize, non_empty_at_from: bool) -> Option<(usize, usize)> {
        let m = M { t, depth: std::cell::Cell::new(0) };
        for start in from..=t.len() {
            if t.get(start).is_some_and(|&c| may_start(&self.0, c) == Some(false)) || (start == t.len() && may_start(&self.0, '\0').is_some()) {
                continue;
            }
            let mut end = None;
            let forbid_empty = non_empty_at_from && start == from;
            m.node(&self.0, start, &mut |e| {
                if forbid_empty && e == start {
                    return false;
                }
                end = Some(e);
                true
            });
            if let Some(e) = end {
                return Some((start, e));
            }
        }
        None
    }

    /// `re.split(f"({pattern})", text)`: pieces and separators alternating.
    pub(crate) fn split_keep(&self, text: &str) -> Vec<String> {
        let t: Vec<char> = text.chars().collect();
        with_stack(if self.1 { t.len() } else { 0 }, || {
            let mut out = Vec::new();
            let (mut last, mut pos, mut must_advance) = (0, 0, false);
            while pos <= t.len() {
                let Some((s, e)) = self.find_at(&t, pos, must_advance) else { break };
                out.push(t[last..s].iter().collect());
                out.push(t[s..e].iter().collect());
                must_advance = s == e;
                last = e;
                pos = e;
            }
            out.push(t[last..].iter().collect());
            out
        })
    }

    /// The text the pattern matches, if it is only literal chars.
    pub(crate) fn literal(&self) -> Option<String> {
        match &self.0 {
            Node::Char(c) => Some(c.to_string()),
            Node::Concat(v) if !v.is_empty() => v.iter().map(|n| if let Node::Char(c) = n { Some(*c) } else { None }).collect(),
            _ => None,
        }
    }

    pub(crate) fn is_found(&self, text: &str) -> bool {
        let t: Vec<char> = text.chars().collect();
        with_stack(if self.1 { t.len() } else { 0 }, || self.find_at(&t, 0, false).is_some())
    }
}

/// Python `re.escape`.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "()[]{}?*+-|^$\\.&~# \t\n\r\u{b}\u{c}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_split_semantics() {
        let sp = |p: &str, t: &str| Regex::new(p).unwrap().split_keep(t);
        assert_eq!(sp("x*", "axb"), ["", "", "a", "x", "", "", "b", "", ""]);
        assert_eq!(sp("\\n\\n", "a\n\nb"), ["a", "\n\n", "b"]);
        assert_eq!(sp("$", "ab\n"), ["ab", "", "\n", "", ""]);
        assert_eq!(sp("\\n(?!End\\s)If\\s+", "x\nIf a\nEnd If"), ["x", "\nIf ", "a\nEnd If"]);
        assert_eq!(sp("\\n#{1,6} ", "a\n## b"), ["a", "\n## ", "b"]);
        assert_eq!(sp("(?<=\\.) ", "a. b c"), ["a.", " ", "b c"]);
        assert_eq!(escape("a.b c"), "a\\.b\\ c");
    }
}
