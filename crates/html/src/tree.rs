//! Tree construction: tokens → [`Document`], with the HTML5 rules that matter for
//! ordinary pages (implied end tags for `p`, `li`, `dt`/`dd`, table cells and rows,
//! `option`; void elements; scoped end tags). Content is parsed as if inside `<body>`.
//!
//! At most `MAX_DEPTH` (512) elements are open at once; deeper start tags are appended to the
//! deepest open element without being opened (as Blink does at 512), so tree depth, and with
//! it every recursion and stack scan over it, stays bounded on hostile input.

use std::collections::HashMap;

use crate::dom::{Document, NodeId, NodeKind};
use crate::tokenizer::{Token, Tokenizer};

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
    "keygen", "command", "basefont", "bgsound", "frame",
];

/// Most elements open at once; a start tag beyond this depth is appended but not opened.
pub(crate) const MAX_DEPTH: usize = 512;

/// Start tags that close an open `<p>`.
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "center", "details", "dialog", "dir", "div", "dl", "fieldset",
    "figcaption", "figure", "footer", "header", "hgroup", "main", "menu", "nav", "ol", "p", "section", "summary", "ul",
    "h1", "h2", "h3", "h4", "h5", "h6", "pre", "listing", "form", "table", "hr", "xmp", "plaintext",
];

/// Elements that bound "has an element in scope".
const SCOPE: &[&str] = &["applet", "caption", "html", "table", "td", "th", "marquee", "object", "template"];

/// Scope boundaries as bits, kept per open element so a scope search tests one byte per level.
const IN_SCOPE: u8 = 1;
const IN_BUTTON: u8 = 2;
const IN_LIST: u8 = 4;
const IN_TABLE: u8 = 8;
const IN_HTML: u8 = 16;

fn bounds_of(name: &str) -> u8 {
    let mut b = 0;
    if SCOPE.contains(&name) {
        b |= IN_SCOPE;
    }
    match name {
        "button" => b |= IN_BUTTON,
        "ol" | "ul" => b |= IN_LIST,
        "table" => b |= IN_TABLE,
        "html" => b |= IN_HTML,
        _ => {}
    }
    b
}

/// Elements that stop the search for an open `li` / `dd` / `dt` (HTML "special" minus address, div, p).
const SPECIAL_STOP: &[&str] = &[
    "applet", "area", "article", "aside", "base", "basefont", "bgsound", "blockquote", "body", "br", "button", "caption",
    "center", "col", "colgroup", "dd", "details", "dir", "dl", "dt", "embed", "fieldset", "figcaption", "figure",
    "footer", "form", "frame", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html",
    "iframe", "img", "input", "li", "link", "listing", "main", "marquee", "menu", "meta", "nav", "noembed", "noframes",
    "noscript", "object", "ol", "p", "param", "plaintext", "pre", "script", "section", "select", "source", "style",
    "summary", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "title", "tr", "track", "ul",
    "wbr", "xmp",
];

/// Parses an HTML document or fragment.
///
/// ```
/// let doc = stdkit_html::parse("<ul><li>a<li>b</ul><p>one<p>two");
/// let lis = doc.find_all(doc.root(), "li");
/// assert_eq!(lis.len(), 2);
/// assert_eq!(doc.text_content(lis[0]), "a");
/// assert_eq!(doc.find_all(doc.root(), "p").len(), 2);
/// ```
pub fn parse(html: &str) -> crate::Document {
    let mut b = Builder { doc: Document::new(), stack: vec![NodeId(0)], bounds: vec![0], open: HashMap::new(), skip_newline: false };
    let mut tok = Tokenizer::new(html);
    while let Some(t) = tok.next_token() {
        b.token(t);
    }
    b.doc
}

struct Builder {
    doc: Document,
    stack: Vec<NodeId>,
    /// [`bounds_of`] for each element on `stack`.
    bounds: Vec<u8>,
    /// How many elements of each tag name are on `stack`, so that looking for one that is not
    /// open needs no scan.
    open: HashMap<String, usize>,
    /// A newline right after `<pre>`, `<listing>` or `<textarea>` is dropped.
    skip_newline: bool,
}

impl Builder {
    fn current(&self) -> NodeId {
        *self.stack.last().expect("root stays on the stack")
    }

    fn name(&self, id: NodeId) -> &str {
        self.doc.tag(id).unwrap_or("")
    }

    /// Index in the stack of the nearest open `target` within scope (stops at an element
    /// with one of the `bounds` bits).
    fn in_scope(&self, target: &str, bounds: u8) -> Option<usize> {
        if !self.open.contains_key(target) {
            return None;
        }
        for i in (1..self.stack.len()).rev() {
            if self.name(self.stack[i]) == target {
                return Some(i);
            }
            if self.bounds[i] & bounds != 0 {
                return None;
            }
        }
        None
    }

    fn pop_to(&mut self, i: usize) {
        while self.stack.len() > i.max(1) {
            self.pop();
        }
    }

    fn pop(&mut self) {
        let Some(id) = self.stack.pop() else { return };
        self.bounds.pop();
        let Some(NodeKind::Element { name, .. }) = self.doc.nodes.get(id.0).map(|n| &n.kind) else { return };
        if let Some(c) = self.open.get_mut(name.as_str()) {
            *c -= 1;
            if *c == 0 {
                self.open.remove(name.as_str());
            }
        }
    }

    fn close_p(&mut self) {
        if let Some(i) = self.in_scope("p", IN_SCOPE | IN_BUTTON) {
            self.pop_to(i);
        }
    }

    fn token(&mut self, t: Token) {
        let skip = std::mem::take(&mut self.skip_newline);
        match t {
            Token::Text(mut s) => {
                if skip && s.starts_with('\n') {
                    s.remove(0);
                    if s.is_empty() {
                        return;
                    }
                }
                let cur = self.current();
                if let Some(&last) = self.doc.children(cur).last()
                    && let NodeKind::Text(prev) = &mut self.doc.nodes[last.0].kind
                {
                    prev.push_str(&s);
                    return;
                }
                self.doc.add(cur, NodeKind::Text(s));
            }
            Token::Comment(c) => {
                let cur = self.current();
                self.doc.add(cur, NodeKind::Comment(c));
            }
            Token::Start { name, attrs } => self.start(name, attrs),
            Token::End { name } => self.end(&name),
        }
    }

    fn start(&mut self, name: String, attrs: Vec<(String, String)>) {
        let n = name.as_str();
        if matches!(n, "html" | "head" | "body" | "frameset") {
            return;
        }
        if CLOSES_P.contains(&n) {
            self.close_p();
        }
        match n {
            "li" => self.close_list_item(&["li"]),
            "dd" | "dt" => self.close_list_item(&["dd", "dt"]),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if matches!(self.name(self.current()), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                    self.pop();
                }
            }
            "td" | "th" => self.pop_while_current(&["td", "th"]),
            "tr" => self.pop_while_current(&["td", "th", "tr"]),
            "thead" | "tbody" | "tfoot" | "caption" | "colgroup" => {
                self.pop_while_current(&["td", "th", "tr", "thead", "tbody", "tfoot", "caption", "colgroup"])
            }
            "option" => self.pop_while_current(&["option"]),
            "optgroup" => self.pop_while_current(&["option", "optgroup"]),
            "a" => {
                if let Some(i) = self.in_scope("a", IN_SCOPE) {
                    self.pop_to(i);
                }
            }
            "button" => {
                if let Some(i) = self.in_scope("button", IN_SCOPE) {
                    self.pop_to(i);
                }
            }
            _ => {}
        }
        let cur = self.current();
        let id = self.doc.add(cur, NodeKind::Element { name: name.clone(), attrs });
        if !VOID.contains(&n) && self.stack.len() <= MAX_DEPTH {
            match self.open.get_mut(n) {
                Some(c) => *c += 1,
                None => {
                    self.open.insert(name.clone(), 1);
                }
            }
            self.stack.push(id);
            self.bounds.push(bounds_of(n));
        }
        self.skip_newline = matches!(n, "pre" | "listing" | "textarea");
    }

    fn pop_while_current(&mut self, names: &[&str]) {
        while self.stack.len() > 1 && names.contains(&self.name(self.current())) {
            self.pop();
        }
    }

    fn close_list_item(&mut self, names: &[&str]) {
        if names.iter().all(|t| !self.open.contains_key(*t)) {
            return;
        }
        for i in (1..self.stack.len()).rev() {
            let n = self.name(self.stack[i]);
            if names.contains(&n) {
                self.pop_to(i);
                return;
            }
            if SPECIAL_STOP.contains(&n) && !matches!(n, "address" | "div" | "p") {
                return;
            }
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "html" | "head" | "body" | "frameset" => {}
            "br" => self.start("br".to_string(), Vec::new()),
            "p" => {
                match self.in_scope("p", IN_SCOPE | IN_BUTTON) {
                    Some(i) => self.pop_to(i),
                    None => {
                        // `</p>` without an open p inserts an empty paragraph
                        let cur = self.current();
                        self.doc.add(cur, NodeKind::Element { name: "p".into(), attrs: Vec::new() });
                    }
                }
            }
            "li" => {
                if let Some(i) = self.in_scope("li", IN_SCOPE | IN_LIST) {
                    self.pop_to(i);
                }
            }
            _ => {
                let bounds = match name {
                    "table" => IN_HTML,
                    "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" => IN_HTML | IN_TABLE,
                    _ => IN_SCOPE,
                };
                if let Some(i) = self.in_scope(name, bounds) {
                    self.pop_to(i);
                }
            }
        }
    }
}
