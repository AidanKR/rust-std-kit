//! I-Regexp (RFC 9485) for the JSONPath `match` and `search` functions: parsed to a
//! Thompson NFA and run as a Pike VM (no backtracking, time linear in the input).
//! Outside character classes `^` and `$` anchor at the start and end, as the JSONPath
//! compliance test suite expects.

use super::categories::{category, NAMES};

#[derive(Debug, Clone)]
enum Item {
    Range(char, char),
    /// General category names this item covers (`L` covers `Lu`, `Ll`, ...), and whether negated.
    Category(Vec<usize>, bool),
}

#[derive(Debug, Clone)]
struct Class {
    negated: bool,
    items: Vec<Item>,
}

impl Class {
    fn matches(&self, c: char) -> bool {
        let hit = self.items.iter().any(|it| match it {
            Item::Range(lo, hi) => (*lo..=*hi).contains(&c),
            Item::Category(cats, neg) => cats.contains(&category(c)) != *neg,
        });
        hit != self.negated
    }
}

#[derive(Debug, Clone)]
enum Node {
    Class(Class),
    Start,
    End,
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat(Box<Node>, usize, Option<usize>),
}

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    depth: usize,
}

/// Deepest group nesting; deeper patterns are refused.
const MAX_GROUP_DEPTH: usize = 128;

/// Largest compiled program; bigger patterns (nested counted repetition) are refused.
/// Matching costs program size × text length, so this also bounds match time.
const MAX_PROGRAM: usize = 20_000;

/// Repetition counts above this are refused (the NFA copies the repeated part).
const MAX_REPEAT: usize = 1000;

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn alt(&mut self) -> Option<Node> {
        let mut branches = vec![self.branch()?];
        while self.eat('|') {
            branches.push(self.branch()?);
        }
        Some(if branches.len() == 1 { branches.pop()? } else { Node::Alt(branches) })
    }

    fn branch(&mut self) -> Option<Node> {
        let mut pieces = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            pieces.push(self.quantifier(atom)?);
        }
        Some(Node::Concat(pieces))
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if start == self.i {
            return None;
        }
        self.s[start..self.i].iter().collect::<String>().parse().ok()
    }

    fn quantifier(&mut self, atom: Node) -> Option<Node> {
        let (lo, hi) = match self.peek() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                self.i += 1;
                let lo = self.number()?;
                let hi = if self.eat(',') { if self.peek() == Some('}') { None } else { Some(self.number()?) } } else { Some(lo) };
                if !self.eat('}') || hi.is_some_and(|h| h < lo) || lo > MAX_REPEAT || hi.is_some_and(|h| h > MAX_REPEAT) {
                    return None;
                }
                return Some(Node::Repeat(Box::new(atom), lo, hi));
            }
            _ => return Some(atom),
        };
        self.i += 1;
        Some(Node::Repeat(Box::new(atom), lo, hi))
    }

    fn atom(&mut self) -> Option<Node> {
        let c = self.peek()?;
        self.i += 1;
        Some(match c {
            '(' => {
                self.depth += 1;
                if self.depth > MAX_GROUP_DEPTH {
                    return None;
                }
                let n = self.alt()?;
                if !self.eat(')') {
                    return None;
                }
                self.depth -= 1;
                n
            }
            '.' => Node::Class(Class { negated: true, items: vec![Item::Range('\n', '\n'), Item::Range('\r', '\r')] }),
            '^' => Node::Start,
            '$' => Node::End,
            '[' => Node::Class(self.class()?),
            '\\' => match self.escape()? {
                Esc::Char(c) => Node::Class(Class { negated: false, items: vec![Item::Range(c, c)] }),
                Esc::Item(it) => Node::Class(Class { negated: false, items: vec![it] }),
            },
            '*' | '+' | '?' | '{' | '}' | ')' | ']' | '|' => return None,
            c => Node::Class(Class { negated: false, items: vec![Item::Range(c, c)] }),
        })
    }

    /// After `\`: a single-char escape or `\p{..}` / `\P{..}`.
    fn escape(&mut self) -> Option<Esc> {
        let c = self.peek()?;
        self.i += 1;
        Some(match c {
            'n' => Esc::Char('\n'),
            'r' => Esc::Char('\r'),
            't' => Esc::Char('\t'),
            '(' | ')' | '*' | '+' | '-' | '.' | '?' | '[' | '\\' | ']' | '^' | '{' | '|' | '}' => Esc::Char(c),
            'p' | 'P' => {
                if !self.eat('{') {
                    return None;
                }
                let start = self.i;
                while self.peek().is_some_and(|c| c != '}') {
                    self.i += 1;
                }
                let name: String = self.s[start..self.i].iter().collect();
                if !self.eat('}') {
                    return None;
                }
                let cats: Vec<usize> = match name.len() {
                    1 if "LMNPZSC".contains(name.as_str()) => (0..NAMES.len()).filter(|&k| NAMES[k].starts_with(&name) && NAMES[k] != "Cs").collect(),
                    2 if name != "Cs" => vec![NAMES.iter().position(|n| *n == name)?],
                    _ => return None,
                };
                Esc::Item(Item::Category(cats, c == 'P'))
            }
            _ => return None,
        })
    }

    fn class(&mut self) -> Option<Class> {
        let negated = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let c = self.peek()?;
            if c == ']' && !first {
                self.i += 1;
                break;
            }
            // '-' is literal first or last
            if c == '-' && (first || self.s.get(self.i + 1) == Some(&']')) {
                self.i += 1;
                items.push(Item::Range('-', '-'));
                first = false;
                continue;
            }
            first = false;
            let lo = match self.class_char()? {
                Esc::Item(it) => {
                    items.push(it);
                    continue;
                }
                Esc::Char(c) => c,
            };
            if self.peek() == Some('-') && self.s.get(self.i + 1) != Some(&']') {
                self.i += 1;
                let Esc::Char(hi) = self.class_char()? else { return None };
                if hi < lo {
                    return None;
                }
                items.push(Item::Range(lo, hi));
            } else {
                items.push(Item::Range(lo, lo));
            }
        }
        Some(Class { negated, items })
    }

    fn class_char(&mut self) -> Option<Esc> {
        let c = self.peek()?;
        self.i += 1;
        match c {
            '\\' => self.escape(),
            '[' | ']' | '-' => None,
            c => Some(Esc::Char(c)),
        }
    }
}

enum Esc {
    Char(char),
    Item(Item),
}

#[derive(Debug, Clone)]
enum Inst {
    Class(usize),
    Start,
    End,
    Split(usize, usize),
    Jmp(usize),
    Match,
}

/// A compiled I-Regexp.
#[derive(Debug, Clone)]
pub(crate) struct Regex {
    prog: Vec<Inst>,
    classes: Vec<Class>,
}

/// Number of instructions `compile` emits for `n` (saturating).
fn size(n: &Node) -> usize {
    match n {
        Node::Class(_) | Node::Start | Node::End => 1,
        Node::Concat(v) => v.iter().fold(0, |a, x| a.saturating_add(size(x))),
        Node::Alt(v) => v.iter().fold(2 * v.len(), |a, x| a.saturating_add(size(x))),
        Node::Repeat(x, lo, hi) => {
            let one = size(x);
            let extra = match hi {
                None => one.saturating_add(2),
                Some(h) => (h - lo).saturating_mul(one.saturating_add(1)),
            };
            lo.saturating_mul(one).saturating_add(extra)
        }
    }
}

fn compile(n: &Node, prog: &mut Vec<Inst>, classes: &mut Vec<Class>) {
    match n {
        Node::Class(c) => {
            classes.push(c.clone());
            prog.push(Inst::Class(classes.len() - 1));
        }
        Node::Start => prog.push(Inst::Start),
        Node::End => prog.push(Inst::End),
        Node::Concat(v) => v.iter().for_each(|x| compile(x, prog, classes)),
        Node::Alt(v) => {
            let mut jumps = Vec::new();
            for (k, x) in v.iter().enumerate() {
                if k + 1 < v.len() {
                    let split = prog.len();
                    prog.push(Inst::Split(split + 1, 0));
                    compile(x, prog, classes);
                    jumps.push(prog.len());
                    prog.push(Inst::Jmp(0));
                    let next = prog.len();
                    prog[split] = Inst::Split(split + 1, next);
                } else {
                    compile(x, prog, classes);
                }
            }
            let end = prog.len();
            for j in jumps {
                prog[j] = Inst::Jmp(end);
            }
        }
        Node::Repeat(x, lo, hi) => {
            for _ in 0..*lo {
                compile(x, prog, classes);
            }
            match hi {
                None => {
                    let split = prog.len();
                    prog.push(Inst::Split(split + 1, 0));
                    compile(x, prog, classes);
                    prog.push(Inst::Jmp(split));
                    let end = prog.len();
                    prog[split] = Inst::Split(split + 1, end);
                }
                Some(h) => {
                    let mut splits = Vec::new();
                    for _ in *lo..*h {
                        splits.push(prog.len());
                        prog.push(Inst::Split(prog.len() + 1, 0));
                        compile(x, prog, classes);
                    }
                    let end = prog.len();
                    for s in splits {
                        prog[s] = Inst::Split(s + 1, end);
                    }
                }
            }
        }
    }
}

impl Regex {
    /// Parses an I-Regexp; `None` if it is not one.
    pub(crate) fn new(pattern: &str) -> Option<Regex> {
        let s: Vec<char> = pattern.chars().collect();
        let mut p = Parser { s: &s, i: 0, depth: 0 };
        let node = p.alt()?;
        if p.i != s.len() || size(&node) > MAX_PROGRAM {
            return None;
        }
        let (mut prog, mut classes) = (Vec::new(), Vec::new());
        compile(&node, &mut prog, &mut classes);
        prog.push(Inst::Match);
        Some(Regex { prog, classes })
    }

    /// Follows empty transitions from `pc` with an explicit stack (no recursion), in the
    /// same order as a depth-first walk: the first branch of a split before the second.
    fn add(&self, list: &mut Vec<usize>, seen: &mut [bool], pc: usize, at: usize, len: usize) {
        let mut stack = vec![pc];
        while let Some(pc) = stack.pop() {
            if seen[pc] {
                continue;
            }
            seen[pc] = true;
            match self.prog[pc] {
                Inst::Jmp(t) => stack.push(t),
                Inst::Split(a, b) => {
                    stack.push(b);
                    stack.push(a);
                }
                Inst::Start if at == 0 => stack.push(pc + 1),
                Inst::End if at == len => stack.push(pc + 1),
                Inst::Start | Inst::End => {}
                _ => list.push(pc),
            }
        }
    }

    /// Whether the pattern matches all of `text` (`whole`) or some part of it.
    pub(crate) fn is_match(&self, text: &str, whole: bool) -> bool {
        let t: Vec<char> = text.chars().collect();
        let n = self.prog.len();
        let mut cur = Vec::new();
        let mut seen = vec![false; n];
        self.add(&mut cur, &mut seen, 0, 0, t.len());
        for (at, &c) in t.iter().enumerate() {
            if !whole && cur.iter().any(|&pc| matches!(self.prog[pc], Inst::Match)) {
                return true;
            }
            let mut next = Vec::new();
            let mut seen = vec![false; n];
            for &pc in &cur {
                if let Inst::Class(k) = self.prog[pc]
                    && self.classes[k].matches(c)
                {
                    self.add(&mut next, &mut seen, pc + 1, at + 1, t.len());
                }
            }
            if !whole {
                self.add(&mut next, &mut seen, 0, at + 1, t.len());
            }
            cur = next;
        }
        cur.iter().any(|&pc| matches!(self.prog[pc], Inst::Match))
    }
}

#[cfg(test)]
mod tests {
    use super::Regex;

    #[test]
    fn i_regexp() {
        let m = |p: &str, t: &str| Regex::new(p).unwrap().is_match(t, true);
        let s = |p: &str, t: &str| Regex::new(p).unwrap().is_match(t, false);
        assert!(m("a.c", "abc") && !m("a.c", "a\nc") && !m("a.c", "abcd"));
        assert!(m("[a-z]+", "hello") && !m("[a-z]+", "Hello"));
        assert!(m("\\p{Lu}", "Ä") && !m("\\p{Lu}", "ä") && m("\\P{Lu}", "ä"));
        assert!(m("(ab|cd){2}", "abcd") && !m("(ab|cd){2}", "ab"));
        assert!(m("a[\\].]c", "a]c") && m("a[\\].]c", "a.c"));
        assert!(s("bc", "abcd") && !s("^bc", "abcd") && s("cd$", "abcd"));
        assert!(Regex::new("a{2,1}").is_none() && Regex::new("(a").is_none() && Regex::new("\\d").is_none());
    }
}
