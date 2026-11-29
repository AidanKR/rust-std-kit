//! Whitespace collapsing before conversion, ported from turndown's `collapseWhitespace`
//! (itself adapted from collapse-whitespace by Luc Thevenard, MIT licence).

use crate::dom::{Document, NodeId, NodeKind};

/// Block-level elements (turndown's list).
pub(crate) const BLOCK: &[&str] = &[
    "address", "article", "aside", "audio", "blockquote", "body", "canvas", "center", "dd", "dir", "div", "dl", "dt",
    "fieldset", "figcaption", "figure", "footer", "form", "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "header",
    "hgroup", "hr", "html", "isindex", "li", "main", "menu", "nav", "noframes", "noscript", "ol", "output", "p", "pre",
    "section", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "ul",
];

/// Void elements (turndown's list).
pub(crate) const VOID: &[&str] = &[
    "area", "base", "br", "col", "command", "embed", "hr", "img", "input", "keygen", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements kept even when they contain no text.
pub(crate) const MEANINGFUL: &[&str] =
    &["a", "table", "thead", "tbody", "tfoot", "th", "td", "iframe", "script", "audio", "video"];

/// JavaScript's `\s`.
pub(crate) fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

struct State {
    prev_text: Option<NodeId>,
    keep_leading: bool,
    removed: Vec<bool>,
}

/// Collapses runs of ASCII whitespace inside `root` (except under `<pre>`), drops comments and
/// whitespace that would not render, then removes the dropped nodes from the tree.
pub(crate) fn collapse(doc: &mut Document, root: NodeId) {
    if doc.children(root).is_empty() || doc.tag(root) == Some("pre") {
        return;
    }
    let mut st = State { prev_text: None, keep_leading: false, removed: vec![false; doc.nodes.len()] };
    walk(doc, root, &mut st);
    if let Some(p) = st.prev_text {
        let empty = trim_end_space(doc, p);
        if empty {
            st.removed[p.0] = true;
        }
    }
    for node in &mut doc.nodes {
        node.children.retain(|c| !st.removed[c.0]);
    }
}

/// Removes one trailing space; returns whether the text is now empty.
fn trim_end_space(doc: &mut Document, id: NodeId) -> bool {
    if let NodeKind::Text(t) = &mut doc.nodes[id.0].kind {
        if t.ends_with(' ') {
            t.pop();
        }
        return t.is_empty();
    }
    false
}

fn element_visit(doc: &mut Document, name: &str, st: &mut State) {
    if BLOCK.contains(&name) || name == "br" {
        if let Some(p) = st.prev_text {
            trim_end_space(doc, p);
        }
        st.prev_text = None;
        st.keep_leading = false;
    } else if VOID.contains(&name) || name == "pre" {
        st.prev_text = None;
        st.keep_leading = true;
    } else if st.prev_text.is_some() {
        st.keep_leading = false;
    }
}

fn walk(doc: &mut Document, parent: NodeId, st: &mut State) {
    let kids = doc.nodes[parent.0].children.clone();
    for k in kids {
        match &doc.nodes[k.0].kind {
            NodeKind::Text(t) => {
                let mut text = String::with_capacity(t.len());
                let mut in_ws = false;
                for c in t.chars() {
                    if matches!(c, ' ' | '\r' | '\n' | '\t') {
                        if !in_ws {
                            text.push(' ');
                        }
                        in_ws = true;
                    } else {
                        text.push(c);
                        in_ws = false;
                    }
                }
                let prev_ends_space = match st.prev_text {
                    None => true,
                    Some(p) => matches!(&doc.nodes[p.0].kind, NodeKind::Text(pt) if pt.ends_with(' ')),
                };
                if prev_ends_space && !st.keep_leading && text.starts_with(' ') {
                    text.remove(0);
                }
                if text.is_empty() {
                    st.removed[k.0] = true;
                    continue;
                }
                doc.nodes[k.0].kind = NodeKind::Text(text);
                st.prev_text = Some(k);
            }
            NodeKind::Element { name, .. } => {
                let name = name.clone();
                element_visit(doc, &name, st);
                if name != "pre" && !doc.nodes[k.0].children.is_empty() {
                    walk(doc, k, st);
                    element_visit(doc, &name, st);
                }
            }
            _ => st.removed[k.0] = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_and_trims() {
        let mut doc = crate::parse("<p>  a \n\t b  </p>  <p> <b> c </b> d</p><pre>  x  </pre>");
        let root = doc.root();
        collapse(&mut doc, root);
        let ps = doc.find_all(doc.root(), "p");
        assert_eq!(doc.text_content(ps[0]), "a b");
        assert_eq!(doc.text_content(ps[1]), "c d");
        assert_eq!(doc.text_content(doc.find_all(doc.root(), "pre")[0]), "  x  ");
        assert_eq!(doc.children(doc.root()).len(), 3);
    }
}
