//! Main-content extraction, a port of Mozilla Readability's `_grabArticle` (Apache-2.0,
//! Copyright (c) 2010 Arc90 Inc): score paragraphs, propagate to ancestors, pick the best
//! candidate, merge related siblings, clean up; retry with fewer heuristics when the result
//! is under 500 characters.

mod clean;
mod meta;
mod prep;
mod score;

use crate::dom::{Document, NodeId};
use prep::{Flags, next_sibling, prep_article, prep_document, trim_trailing_ws};
use score::{
    byline, class_weight, comma_segments, has_ancestor, inner_text, is_phrasing, is_whitespace, js_len, link_density,
    match_string, maybe_candidate, text_similarity, unlikely, visible,
};

/// The main content of a page.
///
/// ```
/// let html = format!("<nav><a href=/>Home</a></nav><article><h1>T</h1><p>{}</p></article>",
///     "Readable text, with commas, and enough words to look like an article body. ".repeat(10));
/// let a = stdkit_html::extract(&html).unwrap();
/// assert!(a.markdown.starts_with("## T\n\nReadable text"));
/// assert!(!a.text.contains("Home"));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Article {
    /// Title from `<meta>` tags or `<title>`.
    pub title: String,
    /// The content as Markdown.
    pub markdown: String,
    /// The content as plain text (`textContent`).
    pub text: String,
}

/// Extracts the main content of an HTML page; `None` when nothing looks like content.
///
/// ```
/// assert!(stdkit_html::extract("<p></p>").is_none());
/// ```
pub fn extract(html: &str) -> Option<Article> {
    let mut doc = crate::parse(html);
    let title = meta::title(&doc);
    let meta_byline = meta::meta_byline(&doc).is_some();
    prep_document(&mut doc);
    let mut strip = true;
    let mut flags = Flags { weight_classes: true, clean_conditionally: true };
    let mut byline_found = meta_byline;
    let mut attempts: Vec<(Document, NodeId, usize)> = Vec::new();
    loop {
        let mut d = doc.clone();
        let art = grab(&mut d, &title, strip, &flags, &mut byline_found);
        let len = js_len(&inner_text(&d, art));
        if len >= 500 {
            return Some(finish(&d, art, title));
        }
        attempts.push((d, art, len));
        if strip {
            strip = false;
        } else if flags.weight_classes {
            flags.weight_classes = false;
        } else if flags.clean_conditionally {
            flags.clean_conditionally = false;
        } else {
            // stable sort, longest first: the earliest attempt wins ties
            attempts.sort_by_key(|a| std::cmp::Reverse(a.2));
            let (d, art, len) = attempts.swap_remove(0);
            return (len > 0).then(|| finish(&d, art, title));
        }
    }
}

fn finish(d: &Document, art: NodeId, title: String) -> Article {
    Article { title, markdown: d.to_markdown(art), text: d.text_content(art) }
}

const TAGS_TO_SCORE: &[&str] = &["section", "h2", "h3", "h4", "h5", "h6", "p", "td", "pre"];
const UNLIKELY_ROLES: &[&str] = &["menu", "menubar", "complementary", "navigation", "alert", "alertdialog", "dialog"];
const DIV_TO_P: &[&str] = &["blockquote", "dl", "div", "img", "ol", "p", "pre", "table", "ul"];

/// Next element in document order (`_getNextNode`).
fn next_node(d: &Document, node: NodeId, skip_children: bool) -> Option<NodeId> {
    if !skip_children && let Some(&c) = d.elements(node).first() {
        return Some(c);
    }
    let mut n = node;
    loop {
        if let Some(s) = next_element_sibling(d, n) {
            return Some(s);
        }
        n = d.parent(n)?;
    }
}

fn next_element_sibling(d: &Document, n: NodeId) -> Option<NodeId> {
    let mut s = next_sibling(d, n);
    while let Some(x) = s {
        if d.tag(x).is_some() {
            return Some(x);
        }
        s = next_sibling(d, x);
    }
    None
}

/// Queues `node` for removal and returns the next node after its subtree. The traversal
/// only looks forward, so queued nodes can stay in place until `Document::detach_all`.
fn remove_and_next(d: &Document, node: NodeId, removed: &mut Vec<NodeId>) -> Option<NodeId> {
    removed.push(node);
    next_node(d, node, true)
}

/// Some text below `n` is not whitespace (stops at the first such text).
fn has_text(d: &Document, n: NodeId) -> bool {
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        if let crate::NodeKind::Text(t) = d.kind(x)
            && !t.trim_matches(crate::markdown::js_ws).is_empty()
        {
            return true;
        }
        stack.extend(d.children(x).iter().rev());
    }
    false
}

fn without_content(d: &Document, n: NodeId) -> bool {
    !has_text(d, n)
        && (d.elements(n).is_empty() || d.elements(n).len() == d.find_all(n, "br").len() + d.find_all(n, "hr").len())
}

fn has_child_block(d: &Document, n: NodeId) -> bool {
    d.children(n).iter().any(|&c| d.tag(c).is_some_and(|t| DIV_TO_P.contains(&t)) || has_child_block(d, c))
}

fn single_child_tag(d: &Document, e: NodeId, tag: &str) -> bool {
    let els = d.elements(e);
    els.len() == 1
        && d.tag(els[0]) == Some(tag)
        && !d.children(e).iter().any(|&c| {
            matches!(d.kind(c), crate::NodeKind::Text(s) if s.chars().last().is_some_and(|c| !crate::markdown::js_ws(c)))
        })
}

fn initial_score(d: &Document, n: NodeId, weight: bool) -> f64 {
    let base = match d.tag(n).unwrap_or("") {
        "div" => 5.0,
        "pre" | "td" | "blockquote" => 3.0,
        "address" | "ol" | "ul" | "dl" | "dd" | "dt" | "li" | "form" => -3.0,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => -5.0,
        _ => 0.0,
    };
    base + class_weight(d, n, weight)
}

/// One pass of `_grabArticle`; returns a detached `<div>` holding the article.
fn grab(d: &mut Document, title: &str, strip: bool, flags: &Flags, byline_found: &mut bool) -> NodeId {
    let root = d.root();
    let mut to_score = Vec::new();
    let mut remove_title_header = true;
    let mut removed = Vec::new();
    let mut node = d.elements(root).first().copied();
    while let Some(n) = node {
        let ms = match_string(d, n);
        let tag = d.tag(n).unwrap_or("").to_string();
        if !visible(d, n) || (d.attr(n, "aria-modal") == Some("true") && d.attr(n, "role") == Some("dialog")) {
            node = remove_and_next(d, n, &mut removed);
            continue;
        }
        if !*byline_found {
            let author = d.attr(n, "rel") == Some("author")
                || d.attr(n, "itemprop").is_some_and(|i| i.contains("author"))
                || byline(&ms);
            if author && (1..100).contains(&js_len(d.text_content(n).trim_matches(crate::markdown::js_ws))) {
                *byline_found = true;
                node = remove_and_next(d, n, &mut removed);
                continue;
            }
        }
        if remove_title_header && matches!(tag.as_str(), "h1" | "h2") && text_similarity(title, d.text_content(n).trim_matches(crate::markdown::js_ws)) > 0.75 {
            remove_title_header = false;
            node = remove_and_next(d, n, &mut removed);
            continue;
        }
        if strip {
            let unlikely_node = unlikely(&ms)
                && !maybe_candidate(&ms)
                && !has_ancestor(d, n, "table", 3, |_| true)
                && !has_ancestor(d, n, "code", 3, |_| true)
                && tag != "a";
            if unlikely_node || d.attr(n, "role").is_some_and(|r| UNLIKELY_ROLES.contains(&r)) {
                node = remove_and_next(d, n, &mut removed);
                continue;
            }
        }
        if matches!(tag.as_str(), "div" | "section" | "header" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") && without_content(d, n) {
            node = remove_and_next(d, n, &mut removed);
            continue;
        }
        if TAGS_TO_SCORE.contains(&tag.as_str()) {
            to_score.push(n);
        }
        let mut cur = n;
        if tag == "div" {
            wrap_phrasing(d, n);
            if single_child_tag(d, n, "p") && link_density(d, n) < 0.25 {
                let p = d.elements(n)[0];
                d.replace(n, p);
                cur = p;
                to_score.push(p);
            } else if !has_child_block(d, n) {
                d.set_tag(n, "p");
                to_score.push(n);
            }
        }
        node = next_node(d, cur, false);
    }
    d.detach_all(&removed);
    let (top, created) = pick_top(d, &to_score, flags.weight_classes);
    let art = merge_siblings(d, top.0, &top.1, created);
    prep_article(d, art, flags);
    art
}

/// Groups runs of phrasing content directly inside a `<div>` into `<p>` elements.
fn wrap_phrasing(d: &mut Document, div: NodeId) {
    let mut p: Option<NodeId> = None;
    for child in d.children(div).to_vec() {
        if is_phrasing(d, child) {
            if let Some(p) = p {
                d.append(p, child);
            } else if !is_whitespace(d, child) {
                let np = d.create("p");
                d.replace(child, np);
                d.append(np, child);
                p = Some(np);
            }
        } else if let Some(pp) = p.take() {
            trim_trailing_ws(d, pp);
        }
    }
}

type Scores = Vec<Option<f64>>;

/// Scores paragraphs into ancestors and picks the top candidate (`created`: a new wrapper div).
fn pick_top(d: &mut Document, to_score: &[NodeId], weight: bool) -> ((NodeId, Scores), bool) {
    let root = d.root();
    let mut score: Scores = vec![None; d.nodes.len() + 1];
    let mut candidates = Vec::new();
    for &el in to_score {
        if d.parent(el).is_none() {
            continue;
        }
        let text = inner_text(d, el);
        let len = js_len(&text);
        if len < 25 {
            continue;
        }
        let s = 1.0 + comma_segments(&text) as f64 + (len / 100).min(3) as f64;
        let mut anc = d.parent(el);
        for level in 0..5 {
            let Some(a) = anc else { break };
            if score[a.0].is_none() {
                score[a.0] = Some(initial_score(d, a, weight));
                candidates.push(a);
            }
            let div = match level {
                0 => 1.0,
                1 => 2.0,
                l => l as f64 * 3.0,
            };
            *score[a.0].as_mut().unwrap() += s / div;
            anc = d.parent(a);
        }
    }
    let mut tops: Vec<NodeId> = Vec::new();
    for &c in &candidates {
        let v = score[c.0].unwrap() * (1.0 - link_density(d, c));
        score[c.0] = Some(v);
        if let Some(i) = (0..5).find(|&i| tops.get(i).is_none_or(|t| v > score[t.0].unwrap())) {
            tops.insert(i, c);
            tops.truncate(5);
        }
    }
    let Some(&first) = tops.first().filter(|&&t| t != root) else {
        let div = d.create("div");
        d.move_children(root, div);
        d.append(root, div);
        score.resize(d.nodes.len() + 1, None);
        score[div.0] = Some(initial_score(d, div, weight));
        return ((div, score), true);
    };
    let mut top = first;
    let s = |score: &Scores, n: NodeId| score[n.0].unwrap_or(0.0);
    let alts: Vec<Vec<NodeId>> =
        tops[1..].iter().filter(|&&t| s(&score, t) / s(&score, top) >= 0.75).map(|&t| ancestors(d, t)).collect();
    if alts.len() >= 3 {
        let mut p = d.parent(top);
        while let Some(pn) = p.filter(|&p| p != root) {
            if alts.iter().filter(|a| a.contains(&pn)).count() >= 3 {
                top = pn;
                break;
            }
            p = d.parent(pn);
        }
    }
    if score[top.0].is_none() {
        score[top.0] = Some(initial_score(d, top, weight));
    }
    let mut last = s(&score, top);
    let threshold = last / 3.0;
    let mut p = d.parent(top);
    while let Some(pn) = p.filter(|&p| p != root) {
        let Some(ps) = score[pn.0] else {
            p = d.parent(pn);
            continue;
        };
        if ps < threshold {
            break;
        }
        if ps > last {
            top = pn;
            break;
        }
        last = ps;
        p = d.parent(pn);
    }
    let mut p = d.parent(top);
    while let Some(pn) = p.filter(|&p| p != root && d.elements(p).len() == 1) {
        top = pn;
        p = d.parent(top);
    }
    if score[top.0].is_none() {
        score[top.0] = Some(initial_score(d, top, weight));
    }
    ((top, score), false)
}

fn ancestors(d: &Document, n: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut a = d.parent(n);
    while let Some(p) = a {
        out.push(p);
        a = d.parent(p);
    }
    out
}

/// Moves the top candidate and qualifying siblings into a new `<div>`.
fn merge_siblings(d: &mut Document, top: NodeId, score: &Scores, _created: bool) -> NodeId {
    let art = d.create("div");
    let top_score = score.get(top.0).copied().flatten().unwrap_or(0.0);
    let threshold = (top_score * 0.2).max(10.0);
    let Some(parent) = d.parent(top) else { return art };
    let top_class = d.attr(top, "class").unwrap_or("").to_string();
    for sib in d.elements(parent) {
        let mut append = sib == top;
        if !append {
            let bonus = if !top_class.is_empty() && d.attr(sib, "class").unwrap_or("") == top_class { top_score * 0.2 } else { 0.0 };
            if let Some(ss) = score.get(sib.0).copied().flatten()
                && ss + bonus >= threshold
            {
                append = true;
            } else if d.tag(sib) == Some("p") {
                let ld = link_density(d, sib);
                let text = inner_text(d, sib);
                let len = js_len(&text);
                append = (len > 80 && ld < 0.25) || (len < 80 && len > 0 && ld == 0.0 && (text.contains(". ") || text.ends_with('.')));
            }
        }
        if append {
            if !matches!(d.tag(sib), Some("div" | "article" | "section" | "p" | "ol" | "ul")) {
                d.set_tag(sib, "div");
            }
            d.append(art, sib);
        }
    }
    art
}
