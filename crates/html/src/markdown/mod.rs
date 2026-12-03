//! HTML → Markdown, a port of the turndown algorithm (MIT, Dom Christie) with these choices
//! where turndown and markdownify disagree: `- ` / `1. ` list markers, pipe tables,
//! `~~strike~~`, fenced `<pre>` without `<code>`, `<script>`/`<style>` dropped,
//! and no trailing space on blank lines (`>` in quotes, unindented blank lines in lists).

mod escape;
mod whitespace;

use crate::dom::{Document, NodeId, NodeKind};
use escape::{escape, fence_for, inline_code, tidy};
pub(crate) use whitespace::js_ws;
use whitespace::{BLOCK, MEANINGFUL, VOID, edge_char, edge_ws};

/// Converts an HTML string to Markdown.
///
/// ```
/// let md = stdkit_html::to_markdown("<h1>Title</h1><p>Some <b>bold</b> and a <a href='/x'>link</a>.</p>");
/// assert_eq!(md, "# Title\n\nSome **bold** and a [link](/x).");
/// ```
pub fn to_markdown(html: &str) -> String {
    let doc = crate::parse(html);
    let root = doc.root();
    convert(doc, root)
}

impl Document {
    /// Converts the children of `id` to Markdown (the node's own tag is not rendered, as in turndown).
    ///
    /// ```
    /// let doc = stdkit_html::parse("<nav>menu</nav><article><p>Body <i>text</i></p></article>");
    /// let art = doc.find_all(doc.root(), "article")[0];
    /// assert_eq!(doc.to_markdown(art), "Body *text*");
    /// ```
    pub fn to_markdown(&self, id: NodeId) -> String {
        convert(self.clone(), id)
    }
}

/// Converts the children of `id`, consuming the document (its text is collapsed in place).
fn convert(mut doc: Document, id: NodeId) -> String {
    drop_unrendered(&mut doc);
    whitespace::collapse(&mut doc, id);
    let solid = solid(&doc, id);
    let conv = Converter { doc: &doc, solid, li_index: li_index(&doc) };
    let out = conv.children(id, false);
    let start = out.find(|c| !matches!(c, '\t' | '\r' | '\n')).unwrap_or(out.len());
    tidy(out[start..].trim_end_matches(|c: char| js_ws(c)))
}

/// Removes `<script>`, `<style>` and `<template>` subtrees.
fn drop_unrendered(doc: &mut Document) {
    let dead: Vec<bool> =
        doc.nodes.iter().map(|n| matches!(&n.kind, NodeKind::Element { name, .. } if matches!(name.as_str(), "script" | "style" | "template"))).collect();
    for n in &mut doc.nodes {
        n.children.retain(|c| !dead[c.0]);
    }
}

/// `solid[n]`: the node has non-whitespace text, or is / contains a void or "meaningful" element.
fn solid(doc: &Document, root: NodeId) -> Vec<bool> {
    let mut solid = vec![false; doc.nodes.len()];
    // post-order without recursion: push (node, children_done)
    let mut stack = vec![(root, false)];
    while let Some((n, done)) = stack.pop() {
        if !done {
            stack.push((n, true));
            stack.extend(doc.nodes[n.0].children.iter().map(|&c| (c, false)));
            continue;
        }
        solid[n.0] = match &doc.nodes[n.0].kind {
            NodeKind::Text(t) => t.chars().any(|c| !js_ws(c)),
            NodeKind::Element { name, .. } => {
                VOID.contains(&name.as_str())
                    || MEANINGFUL.contains(&name.as_str())
                    || doc.nodes[n.0].children.iter().any(|c| solid[c.0])
            }
            _ => false,
        };
    }
    solid
}

/// For each `<li>`, how many `<li>` siblings come before it.
fn li_index(doc: &Document) -> Vec<usize> {
    let mut index = vec![0; doc.nodes.len()];
    for n in &doc.nodes {
        let mut k = 0;
        for &c in &n.children {
            if doc.tag(c) == Some("li") {
                index[c.0] = k;
                k += 1;
            }
        }
    }
    index
}

/// Joins `rep` onto `out`, keeping at most two newlines between them (turndown's `join`).
fn join(out: &mut String, rep: &str) {
    let s1_len = out.trim_end_matches('\n').len();
    let trailing = out.len() - s1_len;
    let s2 = rep.trim_start_matches('\n');
    let nls = trailing.max(rep.len() - s2.len()).min(2);
    out.truncate(s1_len);
    out.push_str(&"\n\n"[..nls]);
    out.push_str(s2);
}

fn trim_newlines(s: &str) -> &str {
    s.trim_matches('\n')
}

/// Indents every non-empty line after the first by `n` spaces.
fn indent(s: &str, n: usize) -> String {
    let pad = " ".repeat(n);
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(&pad);
            }
        }
        out.push_str(line);
    }
    out
}

fn clean_attr(s: Option<&str>) -> String {
    // (\n+\s*)+ → \n
    let s = s.unwrap_or("");
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            while chars.peek().is_some_and(|&c| js_ws(c)) {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

fn link_dest(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '<' | '>' | '(' | ')') {
            out.push('\\');
        }
        out.push(c);
    }
    if out.contains(' ') { format!("<{out}>") } else { out }
}

fn title_part(title: &str) -> String {
    if title.is_empty() { String::new() } else { format!(" \"{}\"", title.replace('"', "\\\"")) }
}

struct Converter<'a> {
    doc: &'a Document,
    solid: Vec<bool>,
    li_index: Vec<usize>,
}

impl Converter<'_> {
    fn name(&self, id: NodeId) -> &str {
        self.doc.tag(id).unwrap_or("")
    }

    fn children(&self, id: NodeId, in_code: bool) -> String {
        let mut out = String::new();
        for &k in self.doc.children(id) {
            match self.doc.kind(k) {
                NodeKind::Text(t) => join(&mut out, &if in_code { t.clone() } else { escape(t) }),
                NodeKind::Element { .. } => join(&mut out, &self.element(k, in_code)),
                _ => {}
            }
        }
        out
    }

    fn element(&self, id: NodeId, in_code: bool) -> String {
        let name = self.name(id);
        let block = BLOCK.contains(&name);
        let in_code = in_code || name == "code";
        let (lead, trail) = if block { (String::new(), String::new()) } else { self.flanking(id) };
        let rep = if !self.solid[id.0] {
            if block { "\n\n".to_string() } else { String::new() }
        } else {
            let mut content = if matches!(name, "pre" | "table") { String::new() } else { self.children(id, in_code) };
            if !lead.is_empty() || !trail.is_empty() {
                content.truncate(content.trim_end_matches(js_ws).len());
                content.drain(..content.len() - content.trim_start_matches(js_ws).len());
            }
            self.rule(id, name, block, content)
        };
        if lead.is_empty() && trail.is_empty() {
            return rep;
        }
        format!("{lead}{rep}{trail}")
    }

    fn rule(&self, id: NodeId, name: &str, block: bool, content: String) -> String {
        let d = self.doc;
        match name {
            "p" => format!("\n\n{content}\n\n"),
            "br" => "  \n".to_string(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = usize::from(name.as_bytes()[1] - b'0');
                format!("\n\n{} {content}\n\n", "#".repeat(level))
            }
            "blockquote" => {
                let quoted: Vec<String> = trim_newlines(&content)
                    .split('\n')
                    .map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") })
                    .collect();
                format!("\n\n{}\n\n", quoted.join("\n"))
            }
            "ul" | "ol" => {
                let parent = d.parent(id);
                let last_el = parent.and_then(|p| d.children(p).iter().rev().find(|&&c| d.tag(c).is_some()).copied());
                if parent.is_some_and(|p| d.tag(p) == Some("li")) && last_el == Some(id) {
                    format!("\n{content}")
                } else {
                    format!("\n\n{content}\n\n")
                }
            }
            "li" => self.list_item(id, content),
            "hr" => "\n\n---\n\n".to_string(),
            "pre" => self.pre(id),
            "a" if d.attr(id, "href").is_some_and(|h| !h.is_empty()) => {
                let href = link_dest(d.attr(id, "href").unwrap_or(""));
                format!("[{content}]({href}{})", title_part(&clean_attr(d.attr(id, "title"))))
            }
            "em" | "i" | "strong" | "b" | "del" | "s" | "strike" => {
                if content.trim_matches(js_ws).is_empty() {
                    return String::new();
                }
                let delim = match name {
                    "em" | "i" => "*",
                    "strong" | "b" => "**",
                    _ => "~~",
                };
                format!("{delim}{content}{delim}")
            }
            "code" if !self.is_code_block(id) => inline_code(&content),
            "img" => {
                let src = d.attr(id, "src").unwrap_or("");
                if src.is_empty() {
                    return String::new();
                }
                let alt = escape(&clean_attr(d.attr(id, "alt")));
                format!("![{alt}]({}{})", link_dest(src), title_part(&clean_attr(d.attr(id, "title"))))
            }
            "table" => self.table(id),
            _ if block => format!("\n\n{content}\n\n"),
            _ => content,
        }
    }

    fn is_code_block(&self, id: NodeId) -> bool {
        let d = self.doc;
        d.parent(id).is_some_and(|p| d.tag(p) == Some("pre") && d.children(p).len() == 1)
    }

    fn list_item(&self, id: NodeId, content: String) -> String {
        let d = self.doc;
        let parent = d.parent(id);
        let prefix = match parent {
            Some(p) if d.tag(p) == Some("ol") => {
                let start: i64 = d.attr(p, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
                format!("{}. ", start + self.li_index[id.0] as i64)
            }
            _ => "- ".to_string(),
        };
        let is_paragraph = content.ends_with('\n');
        let mut body = trim_newlines(&content).to_string();
        if is_paragraph {
            body.push('\n');
        }
        let has_next = parent.is_some_and(|p| d.children(p).last() != Some(&id));
        format!("{prefix}{}{}", indent(&body, prefix.len()), if has_next { "\n" } else { "" })
    }

    fn pre(&self, id: NodeId) -> String {
        let d = self.doc;
        let first = d.children(id).first().copied();
        let (code, lang) = match first {
            Some(c) if d.tag(c) == Some("code") => {
                let class = d.attr(c, "class").unwrap_or("");
                let lang = class
                    .find("language-")
                    .map(|i| class[i + 9..].split(|c: char| js_ws(c)).next().unwrap_or(""))
                    .unwrap_or("");
                let text = d.text_content(c);
                (text.strip_suffix('\n').unwrap_or(&text).to_string(), lang.to_string())
            }
            _ => {
                let text = d.text_content(id);
                let text = text.trim_start_matches('\n').trim_end_matches([' ', '\n']).to_string();
                if text.is_empty() {
                    return String::new();
                }
                (text, String::new())
            }
        };
        let fence = fence_for(&code);
        format!("\n\n{fence}{lang}\n{code}\n{fence}\n\n")
    }

    fn table(&self, id: NodeId) -> String {
        let d = self.doc;
        let mut rows = Vec::new();
        let mut caption = String::new();
        for &c in d.children(id) {
            match d.tag(c) {
                Some("tr") => rows.push(c),
                Some("thead" | "tbody" | "tfoot") => rows.extend(d.children(c).iter().filter(|&&r| d.tag(r) == Some("tr"))),
                Some("caption") => caption = self.children(c, false).trim_matches(js_ws).to_string(),
                _ => {}
            }
        }
        let mut lines = Vec::new();
        for &row in &rows {
            let cells: Vec<NodeId> = d.children(row).iter().copied().filter(|&c| matches!(d.tag(c), Some("td" | "th"))).collect();
            if cells.is_empty() {
                continue;
            }
            let mut line = String::from("|");
            let mut width = 0;
            for &cell in &cells {
                let span: usize = d.attr(cell, "colspan").and_then(|s| s.parse().ok()).unwrap_or(1).clamp(1, 1000);
                width += span;
                let text = self.children(cell, false).replace('\n', " ").replace('|', "\\|");
                line.push(' ');
                line.push_str(text.trim_matches(js_ws));
                line.push_str(&" |".repeat(span));
            }
            if lines.is_empty() {
                let head = cells.iter().all(|&c| d.tag(c) == Some("th")) || d.parent(row).is_some_and(|p| d.tag(p) == Some("thead"));
                let sep = format!("| {} |", vec!["---"; width].join(" | "));
                if head {
                    lines.push(line);
                    lines.push(sep);
                } else {
                    lines.push(format!("| {} |", vec![""; width].join(" | ")));
                    lines.push(sep);
                    lines.push(line);
                }
            } else {
                lines.push(line);
            }
        }
        if lines.is_empty() {
            return format!("\n\n{}\n\n", self.children(id, false));
        }
        let cap = if caption.is_empty() { String::new() } else { format!("{caption}\n\n") };
        format!("\n\n{cap}{}\n\n", lines.join("\n"))
    }

    /// Leading/trailing whitespace kept outside an inline element (turndown's `flankingWhitespace`).
    fn flanking(&self, id: NodeId) -> (String, String) {
        let (leading, more) = edge_ws(self.doc, id, false);
        let trailing = if more { edge_ws(self.doc, id, true).0 } else { String::new() };
        let (leading, trailing) = (leading.as_str(), trailing.as_str());
        let ascii = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
        let mut lead = leading.to_string();
        let lead_ascii = leading.len() - leading.trim_start_matches(ascii).len();
        if lead_ascii > 0 && self.flanked(id, true) {
            lead = leading[lead_ascii..].to_string();
        }
        let mut trail = trailing.to_string();
        let trail_ascii = trailing.len() - trailing.trim_end_matches(ascii).len();
        if trail_ascii > 0 && self.flanked(id, false) {
            trail = trailing[..trailing.len() - trail_ascii].to_string();
        }
        (lead, trail)
    }

    fn flanked(&self, id: NodeId, left: bool) -> bool {
        let d = self.doc;
        let Some((p, i)) = d.position(id) else { return false };
        let kids = d.children(p);
        let sib = if left { i.checked_sub(1).map(|j| kids[j]) } else { kids.get(i + 1).copied() };
        let Some(s) = sib else { return false };
        match d.kind(s) {
            NodeKind::Text(_) | NodeKind::Element { .. } if d.tag(s).is_none_or(|t| !BLOCK.contains(&t)) => {
                edge_char(d, s, left) == Some(' ')
            }
            _ => false,
        }
    }
}

