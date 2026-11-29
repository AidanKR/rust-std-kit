//! Tree construction: tokens → [`Document`], with the HTML5 rules that matter for
//! ordinary pages (implied end tags for `p`, `li`, `dt`/`dd`, table cells and rows,
//! `option`; void elements; scoped end tags). Content is parsed as if inside `<body>`.

use crate::dom::{Document, NodeId, NodeKind};
use crate::tokenizer::{Token, Tokenizer};

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
    "keygen", "command", "basefont", "bgsound", "frame",
];

/// Start tags that close an open `<p>`.
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "center", "details", "dialog", "dir", "div", "dl", "fieldset",
    "figcaption", "figure", "footer", "header", "hgroup", "main", "menu", "nav", "ol", "p", "section", "summary", "ul",
    "h1", "h2", "h3", "h4", "h5", "h6", "pre", "listing", "form", "table", "hr", "xmp", "plaintext",
];

/// Elements that bound "has an element in scope".
const SCOPE: &[&str] = &["applet", "caption", "html", "table", "td", "th", "marquee", "object", "template"];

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
    let mut b = Builder { doc: Document::new(), stack: vec![NodeId(0)], skip_newline: false };
    let mut tok = Tokenizer::new(html);
    while let Some(t) = tok.next_token() {
        b.token(t);
    }
    b.doc
}

struct Builder {
    doc: Document,
    stack: Vec<NodeId>,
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

    /// Index in the stack of the nearest open `target` within scope (stops at `bounds`).
    fn in_scope(&self, target: &[&str], bounds: &[&str]) -> Option<usize> {
        for (i, &id) in self.stack.iter().enumerate().rev().take(self.stack.len() - 1) {
            let n = self.name(id);
            if target.contains(&n) {
                return Some(i);
            }
            if bounds.contains(&n) {
                return None;
            }
        }
        None
    }

    fn pop_to(&mut self, i: usize) {
        self.stack.truncate(i.max(1));
    }

    fn close_p(&mut self) {
        let mut bounds = SCOPE.to_vec();
        bounds.push("button");
        if let Some(i) = self.in_scope(&["p"], &bounds) {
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
                    self.stack.pop();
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
                if let Some(i) = self.in_scope(&["a"], SCOPE) {
                    self.pop_to(i);
                }
            }
            "button" => {
                if let Some(i) = self.in_scope(&["button"], SCOPE) {
                    self.pop_to(i);
                }
            }
            _ => {}
        }
        let cur = self.current();
        let id = self.doc.add(cur, NodeKind::Element { name: name.clone(), attrs });
        if !VOID.contains(&n) {
            self.stack.push(id);
        }
        self.skip_newline = matches!(n, "pre" | "listing" | "textarea");
    }

    fn pop_while_current(&mut self, names: &[&str]) {
        while self.stack.len() > 1 && names.contains(&self.name(self.current())) {
            self.stack.pop();
        }
    }

    fn close_list_item(&mut self, names: &[&str]) {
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
                let mut bounds = SCOPE.to_vec();
                bounds.push("button");
                match self.in_scope(&["p"], &bounds) {
                    Some(i) => self.pop_to(i),
                    None => {
                        // `</p>` without an open p inserts an empty paragraph
                        let cur = self.current();
                        self.doc.add(cur, NodeKind::Element { name: "p".into(), attrs: Vec::new() });
                    }
                }
            }
            "li" => {
                let mut bounds = SCOPE.to_vec();
                bounds.extend(["ol", "ul"]);
                if let Some(i) = self.in_scope(&["li"], &bounds) {
                    self.pop_to(i);
                }
            }
            _ => {
                let bounds: &[&str] = if matches!(name, "td" | "th" | "tr" | "table" | "tbody" | "thead" | "tfoot") {
                    &["html", "table"][..(if name == "table" { 1 } else { 2 })]
                } else {
                    SCOPE
                };
                if let Some(i) = self.in_scope(&[name], bounds) {
                    self.pop_to(i);
                }
            }
        }
    }
}
