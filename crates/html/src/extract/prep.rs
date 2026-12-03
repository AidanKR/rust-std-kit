//! Readability's document preparation and article clean-up (`_prepDocument`, `_replaceBrs`,
//! `_prepArticle`, `_cleanConditionally`, `_markDataTables`, `_clean`).

use std::collections::HashSet;

use super::clean::clean_conditionally;
use super::score::{class_weight, is_phrasing, is_whitespace, js_len, match_string, share};
use crate::dom::{Document, NodeId, NodeKind};
use crate::markdown::js_ws;

pub(crate) fn next_sibling(doc: &Document, id: NodeId) -> Option<NodeId> {
    doc.next_sibling(id)
}

/// Skips non-element nodes whose text is whitespace (`_nextNode`).
fn skip_ws(doc: &Document, mut n: Option<NodeId>) -> Option<NodeId> {
    while let Some(id) = n {
        let ws = match doc.kind(id) {
            NodeKind::Element { .. } => return Some(id),
            NodeKind::Text(t) | NodeKind::Comment(t) => t.trim_matches(js_ws).is_empty(),
            NodeKind::Root => false,
        };
        if !ws {
            return Some(id);
        }
        n = next_sibling(doc, id);
    }
    None
}

fn is_tag(doc: &Document, n: Option<NodeId>, tag: &str) -> bool {
    n.is_some_and(|n| doc.tag(n) == Some(tag))
}

/// Removes every element with one of `tags` below `root`, in reverse document order, when `keep` says no.
fn remove_tags(doc: &mut Document, root: NodeId, tags: &[&str], mut remove: impl FnMut(&Document, NodeId) -> bool) {
    let mut nodes = Vec::new();
    doc.walk(root, &mut |d, n| {
        if n != root && d.tag(n).is_some_and(|t| tags.contains(&t)) {
            nodes.push(n);
        }
    });
    for &n in nodes.iter().rev() {
        if doc.parent(n).is_some() && remove(doc, n) {
            doc.detach(n);
        }
    }
}

/// Drops scripts, styles and `<head>` elements, turns `<br><br>` runs into paragraphs, renames `<font>` to `<span>`.
pub(crate) fn prep_document(doc: &mut Document) {
    let root = doc.root();
    remove_tags(doc, root, &["script", "noscript", "style"], |_, _| true);
    // the parser keeps <head> content at the top level; Readability only reads <body>
    for c in doc.children(root).to_vec() {
        if matches!(doc.tag(c), Some("title" | "meta" | "link" | "base")) {
            doc.detach(c);
        }
    }
    for br in doc.find_all(root, "br") {
        if doc.parent(br).is_none() {
            continue;
        }
        let mut next = next_sibling(doc, br);
        let mut replaced = false;
        loop {
            next = skip_ws(doc, next);
            if !is_tag(doc, next, "br") {
                break;
            }
            replaced = true;
            let n = next.unwrap();
            let after = next_sibling(doc, n);
            doc.detach(n);
            next = after;
        }
        if !replaced {
            continue;
        }
        let p = doc.create("p");
        doc.replace(br, p);
        let mut next = next_sibling(doc, p);
        while let Some(n) = next {
            if doc.tag(n) == Some("br") && is_tag(doc, skip_ws(doc, next_sibling(doc, n)), "br") {
                break;
            }
            if !is_phrasing(doc, n) {
                break;
            }
            next = next_sibling(doc, n);
            doc.append(p, n);
        }
        trim_trailing_ws(doc, p);
        if let Some(parent) = doc.parent(p)
            && doc.tag(parent) == Some("p")
        {
            doc.set_tag(parent, "div");
        }
    }
    for f in doc.find_all(root, "font") {
        doc.set_tag(f, "span");
    }
}

pub(crate) fn trim_trailing_ws(doc: &mut Document, p: NodeId) {
    while let Some(&last) = doc.children(p).last() {
        if !is_whitespace(doc, last) {
            break;
        }
        doc.detach(last);
    }
}

fn count(doc: &Document, id: NodeId, tag: &str) -> usize {
    doc.find_all(id, tag).len()
}

/// Tables that look like data rather than layout (`_markDataTables`).
fn data_tables(doc: &Document, root: NodeId) -> HashSet<NodeId> {
    let mut out = HashSet::new();
    for t in doc.find_all(root, "table") {
        if doc.attr(t, "role") == Some("presentation") || doc.attr(t, "datatable") == Some("0") {
            continue;
        }
        let caption = doc.find_all(t, "caption").first().is_some_and(|&c| !doc.children(c).is_empty());
        if doc.attr(t, "summary").is_some_and(|s| !s.is_empty())
            || caption
            || ["col", "colgroup", "tfoot", "thead", "th"].iter().any(|tag| count(doc, t, tag) > 0)
        {
            out.insert(t);
            continue;
        }
        if count(doc, t, "table") > 0 {
            continue;
        }
        let span = |n: NodeId, a: &str| doc.attr(n, a).and_then(leading_int).filter(|&v| v != 0).unwrap_or(1);
        let (mut rows, mut cols) = (0i64, 0i64);
        for tr in doc.find_all(t, "tr") {
            rows += span(tr, "rowspan");
            cols = cols.max(doc.find_all(tr, "td").iter().map(|&td| span(td, "colspan")).sum());
        }
        if cols == 1 || rows == 1 {
            continue;
        }
        if rows >= 10 || cols > 4 || rows * cols > 10 {
            out.insert(t);
        }
    }
    out
}

/// JavaScript `parseInt(v, 10)` (`None` for NaN).
fn leading_int(v: &str) -> Option<i64> {
    let v = v.trim_start_matches(js_ws);
    let (sign, rest) = match v.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, v.strip_prefix('+').unwrap_or(v)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<i64>().ok().map(|d| sign * d)
}

/// Readability's `videos` pattern: an embed from a known video host.
pub(crate) fn is_video(value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    let hosts = [
        "dailymotion.com", "youtube.com", "youtube-nocookie.com", "player.vimeo.com", "v.qq.com", "archive.org",
        "upload.wikimedia.org", "player.twitch.tv",
    ];
    hosts.iter().any(|h| v.contains(&format!("//{h}")) || v.contains(&format!("//www.{h}")))
}

pub(crate) fn has_video_attr(doc: &Document, id: NodeId) -> bool {
    matches!(doc.kind(id), NodeKind::Element { attrs, .. } if attrs.iter().any(|(_, v)| is_video(v)))
}

pub(crate) struct Flags {
    pub(crate) weight_classes: bool,
    pub(crate) clean_conditionally: bool,
}

/// `_prepArticle`: clean the chosen content before output.
pub(crate) fn prep_article(doc: &mut Document, art: NodeId, flags: &Flags) {
    let data = data_tables(doc, art);
    clean_conditionally(doc, art, "form", flags, &data);
    clean_conditionally(doc, art, "fieldset", flags, &data);
    for tag in ["object", "embed", "footer", "link", "aside"] {
        let embed = matches!(tag, "object" | "embed");
        remove_tags(doc, art, &[tag], |d, n| !(embed && has_video_attr(d, n)));
    }
    for top in doc.elements(art) {
        let mut nodes = Vec::new();
        doc.walk(top, &mut |d, n| {
            if n != top && d.tag(n).is_some() {
                nodes.push(n);
            }
        });
        for n in nodes {
            if share(&match_string(doc, n)) && js_len(&doc.text_content(n)) < 500 && doc.parent(n).is_some() {
                doc.detach(n);
            }
        }
    }
    remove_tags(doc, art, &["iframe"], |d, n| !has_video_attr(d, n));
    remove_tags(doc, art, &["input", "textarea", "select", "button"], |_, _| true);
    let wc = flags.weight_classes;
    remove_tags(doc, art, &["h1", "h2"], |d, n| class_weight(d, n, wc) < 0.0);
    for tag in ["table", "ul", "div"] {
        clean_conditionally(doc, art, tag, flags, &data);
    }
    for h in doc.find_all(art, "h1") {
        doc.set_tag(h, "h2");
    }
    remove_tags(doc, art, &["p"], |d, p| {
        ["img", "embed", "object", "iframe"].iter().all(|t| count(d, p, t) == 0) && d.text_content(p).trim_matches(js_ws).is_empty()
    });
    for br in doc.find_all(art, "br") {
        if is_tag(doc, skip_ws(doc, next_sibling(doc, br)), "p") {
            doc.detach(br);
        }
    }
    for t in doc.find_all(art, "table") {
        let single = |d: &Document, e: NodeId, tag: &str| {
            let els = d.elements(e);
            els.len() == 1
                && d.tag(els[0]) == Some(tag)
                && !d.children(e).iter().any(|&c| matches!(d.kind(c), NodeKind::Text(s) if s.chars().last().is_some_and(|c| !js_ws(c))))
        };
        let body = if single(doc, t, "tbody") { doc.elements(t)[0] } else { t };
        if single(doc, body, "tr") {
            let row = doc.elements(body)[0];
            if single(doc, row, "td") {
                let cell = doc.elements(row)[0];
                let phrasing = doc.children(cell).iter().all(|&c| is_phrasing(doc, c));
                doc.set_tag(cell, if phrasing { "p" } else { "div" });
                if doc.parent(t).is_some() {
                    doc.replace(t, cell);
                }
            }
        }
    }
}
