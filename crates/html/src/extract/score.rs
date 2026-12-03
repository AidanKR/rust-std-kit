//! Readability's text measures and class/id patterns (Mozilla Readability, Apache-2.0),
//! written as plain string tests equivalent to its regular expressions.

use crate::dom::{Document, NodeId, NodeKind};
use crate::markdown::js_ws;

/// Length in UTF-16 code units, as JavaScript's `String.length`.
pub(crate) fn js_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// `textContent.trim()` with runs of two or more whitespace characters replaced by one space.
pub(crate) fn inner_text(doc: &Document, id: NodeId) -> String {
    let t = doc.text_content(id);
    let t = t.trim_matches(js_ws);
    let mut out = String::with_capacity(t.len());
    let mut run = 0;
    let mut first_ws = ' ';
    for c in t.chars() {
        if js_ws(c) {
            if run == 0 {
                first_ws = c;
            }
            run += 1;
            continue;
        }
        match run {
            0 => {}
            1 => out.push(first_ws),
            _ => out.push(' '),
        }
        run = 0;
        out.push(c);
    }
    out
}

/// Enough of a text to know `js_len(inner_text(..))` of a concatenation: every whitespace run
/// inside the trimmed text becomes one BMP character, so the length is the non-whitespace
/// length plus the number of inner runs.
#[derive(Clone, Copy, Default)]
pub(crate) struct TextLen {
    units: usize,
    runs: usize,
    nonws: bool,
    /// For text with non-whitespace: starts / ends with whitespace. Otherwise: any whitespace.
    lead: bool,
    trail: bool,
}

impl TextLen {
    pub(crate) fn of(s: &str) -> TextLen {
        let mut t = TextLen::default();
        let mut in_ws = false;
        for c in s.chars() {
            if js_ws(c) {
                if !t.nonws {
                    t.lead = true;
                }
                in_ws = true;
            } else {
                if in_ws && t.nonws {
                    t.runs += 1;
                }
                t.nonws = true;
                in_ws = false;
                t.units += c.len_utf16();
            }
        }
        t.trail = in_ws;
        t
    }

    pub(crate) fn then(self, b: TextLen) -> TextLen {
        match (self.nonws, b.nonws) {
            (false, false) => TextLen { lead: self.lead || b.lead, trail: self.lead || b.lead, ..b },
            (false, true) => TextLen { lead: self.lead || b.lead, ..b },
            (true, false) => TextLen { trail: self.trail || b.lead, ..self },
            (true, true) => TextLen {
                units: self.units + b.units,
                runs: self.runs + b.runs + usize::from(self.trail || b.lead),
                nonws: true,
                lead: self.lead,
                trail: b.trail,
            },
        }
    }

    pub(crate) fn len(self) -> usize {
        self.units + self.runs
    }
}

/// `className + " " + id`.
pub(crate) fn match_string(doc: &Document, id: NodeId) -> String {
    format!("{} {}", doc.attr(id, "class").unwrap_or(""), doc.attr(id, "id").unwrap_or(""))
}

fn any(s: &str, words: &[&str]) -> bool {
    let s = s.to_ascii_lowercase();
    words.iter().any(|w| s.contains(w))
}

pub(crate) fn unlikely(s: &str) -> bool {
    any(s, &[
        "-ad-", "ai2html", "banner", "breadcrumbs", "combx", "comment", "community", "cover-wrap", "disqus", "extra",
        "footer", "gdpr", "header", "legends", "menu", "related", "remark", "replies", "rss", "shoutbox", "sidebar",
        "skyscraper", "social", "sponsor", "supplemental", "ad-break", "agegate", "pagination", "pager", "popup",
        "yom-remote",
    ])
}

pub(crate) fn maybe_candidate(s: &str) -> bool {
    any(s, &["and", "article", "body", "column", "content", "main", "shadow"])
}

fn positive(s: &str) -> bool {
    any(s, &[
        "article", "body", "content", "entry", "hentry", "h-entry", "main", "page", "pagination", "post", "text", "blog",
        "story",
    ])
}

fn negative(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l == "hid"
        || l.ends_with(" hid")
        || l.contains(" hid ")
        || l.starts_with("hid ")
        || any(s, &[
            "-ad-", "hidden", "banner", "combx", "comment", "com-", "contact", "footer", "gdpr", "masthead", "media",
            "meta", "outbrain", "promo", "related", "scroll", "share", "shoutbox", "sidebar", "skyscraper", "sponsor",
            "shopping", "tags", "widget",
        ])
}

pub(crate) fn byline(s: &str) -> bool {
    any(s, &["byline", "author", "dateline", "writtenby", "p-author"])
}

/// `(\b|_)(share|sharedaddy)(\b|_)`.
pub(crate) fn share(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    let b = l.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(i) = l[from..].find("share").map(|i| i + from) {
        let before_ok = i == 0 || !word(b[i - 1]) || b[i - 1] == b'_';
        for len in [5, 10] {
            if len == 10 && !l[i..].starts_with("sharedaddy") {
                continue;
            }
            let after_ok = b.get(i + len).is_none_or(|&c| !word(c) || c == b'_');
            if before_ok && after_ok {
                return true;
            }
        }
        from = i + 1;
    }
    false
}

/// ±25 for negative / positive words in `class` and `id` (0 when class weighting is off).
pub(crate) fn class_weight(doc: &Document, id: NodeId, enabled: bool) -> f64 {
    if !enabled {
        return 0.0;
    }
    let mut w = 0.0;
    for attr in ["class", "id"] {
        if let Some(v) = doc.attr(id, attr).filter(|v| !v.is_empty()) {
            if negative(v) {
                w -= 25.0;
            }
            if positive(v) {
                w += 25.0;
            }
        }
    }
    w
}

/// Share of the text that sits inside links (`#fragment` links count 0.3).
pub(crate) fn link_density(doc: &Document, id: NodeId) -> f64 {
    let total = js_len(&inner_text(doc, id));
    if total == 0 {
        return 0.0;
    }
    let mut links = 0.0;
    for a in doc.find_all(id, "a") {
        let href = doc.attr(a, "href").unwrap_or("");
        let k = if href.len() > 1 && href.starts_with('#') { 0.3 } else { 1.0 };
        links += js_len(&inner_text(doc, a)) as f64 * k;
    }
    links / total as f64
}

/// Number of comma-like characters + 1 (`innerText.split(commas).length`).
pub(crate) fn comma_segments(s: &str) -> usize {
    1 + s.chars().filter(|c| matches!(c, ',' | '\u{60c}' | '\u{fe50}' | '\u{fe10}' | '\u{fe11}' | '\u{2e41}' | '\u{2e34}' | '\u{2e32}' | '\u{ff0c}')).count()
}

/// Not hidden by `style`, `hidden` or `aria-hidden`.
pub(crate) fn visible(doc: &Document, id: NodeId) -> bool {
    let style = doc.attr(id, "style").unwrap_or("").to_ascii_lowercase();
    let decl = |prop: &str, val: &str| {
        style.split(';').any(|d| {
            let mut kv = d.splitn(2, ':');
            kv.next().is_some_and(|k| k.trim() == prop)
                && kv.next().is_some_and(|v| v.trim().trim_end_matches("!important").trim() == val)
        })
    };
    if decl("display", "none") || decl("visibility", "hidden") || doc.attr(id, "hidden").is_some() {
        return false;
    }
    doc.attr(id, "aria-hidden") != Some("true") || doc.attr(id, "class").is_some_and(|c| c.contains("fallback-image"))
}

const PHRASING: &[&str] = &[
    "abbr", "audio", "b", "bdo", "br", "button", "cite", "code", "data", "datalist", "dfn", "em", "embed", "i", "img",
    "input", "kbd", "label", "mark", "math", "meter", "noscript", "object", "output", "progress", "q", "ruby", "samp",
    "script", "select", "small", "span", "strong", "sub", "sup", "textarea", "time", "var", "wbr",
];

pub(crate) fn is_phrasing(doc: &Document, id: NodeId) -> bool {
    match doc.kind(id) {
        NodeKind::Text(_) => true,
        NodeKind::Element { name, .. } => {
            PHRASING.contains(&name.as_str())
                || (matches!(name.as_str(), "a" | "del" | "ins") && doc.children(id).iter().all(|&c| is_phrasing(doc, c)))
        }
        _ => false,
    }
}

pub(crate) fn is_whitespace(doc: &Document, id: NodeId) -> bool {
    match doc.kind(id) {
        NodeKind::Text(t) => t.trim_matches(js_ws).is_empty(),
        NodeKind::Element { name, .. } => name == "br",
        _ => false,
    }
}

/// Some ancestor within `max_depth` levels (unlimited when `max_depth <= 0`) is `tag` and passes `ok`.
pub(crate) fn has_ancestor(doc: &Document, id: NodeId, tag: &str, max_depth: i32, ok: impl Fn(NodeId) -> bool) -> bool {
    let mut depth = 0;
    let mut node = id;
    while let Some(p) = doc.parent(node) {
        if max_depth > 0 && depth > max_depth {
            return false;
        }
        if doc.tag(p) == Some(tag) && ok(p) {
            return true;
        }
        node = p;
        depth += 1;
    }
    false
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Readability's `_textSimilarity`: how much of `b` is made of words also in `a`.
pub(crate) fn text_similarity(a: &str, b: &str) -> f64 {
    let (ta, tb) = (words(a), words(b));
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let uniq: Vec<&String> = tb.iter().filter(|w| !ta.contains(w)).collect();
    let uniq_len = uniq.iter().map(|w| w.len()).sum::<usize>() + uniq.len().saturating_sub(1);
    let all_len = tb.iter().map(|w| w.len()).sum::<usize>() + tb.len() - 1;
    1.0 - uniq_len as f64 / all_len as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(share("btn share-x") && share("x_share") && share("sharedaddy") && !share("shared"));
        assert!(negative("hid") && negative("a hid b") && !negative("hide"));
        assert!(unlikely("site-Footer") && maybe_candidate("main-col"));
        assert_eq!(comma_segments("a, b\u{ff0c}c"), 3);
        assert!((text_similarity("Hello world", "hello world") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn measures() {
        let doc = crate::parse("<div id=d style='DISPLAY: none'><p>a  b <a href=x>link</a></p></div><p hidden>x</p>");
        let d = doc.find_all(doc.root(), "div")[0];
        assert_eq!(inner_text(&doc, d), "a b link");
        assert!((link_density(&doc, d) - 0.5).abs() < 1e-9);
        assert!(!visible(&doc, d));
        assert!(!visible(&doc, doc.find_all(doc.root(), "p")[1]));
    }
}
