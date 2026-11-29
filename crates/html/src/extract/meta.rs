//! Article title and byline from `<meta>` tags and `<title>` (Readability's
//! `_getArticleMetadata` without JSON-LD, and `_getArticleTitle`).

use super::score::{inner_text, js_len};
use crate::dom::{Document, NodeId};
use crate::markdown::js_ws;

const PROP_PREFIX: &[&str] = &["article", "dc", "dcterm", "og", "twitter"];
const PROP_FIELD: &[&str] = &["author", "creator", "description", "published_time", "title", "site_name"];
const NAME_PREFIX: &[&str] = &["dc", "dcterm", "og", "twitter", "parsely", "weibo:article", "weibo:webpage"];
const NAME_FIELD: &[&str] = &["author", "creator", "pub-date", "description", "title", "site_name"];

fn skip_ws(s: &str) -> &str {
    s.trim_start_matches(js_ws)
}

/// `(prefix)\s*:\s*(field)` found anywhere in a `property` value → `prefix:field`.
fn property_key(p: &str) -> Option<String> {
    let l = p.to_lowercase();
    for (i, _) in l.char_indices() {
        for pre in PROP_PREFIX {
            let Some(r) = l[i..].strip_prefix(pre) else { continue };
            let Some(r) = skip_ws(r).strip_prefix(':') else { continue };
            let r = skip_ws(r);
            if let Some(f) = PROP_FIELD.iter().find(|f| r.starts_with(**f)) {
                return Some(format!("{pre}:{f}"));
            }
        }
    }
    None
}

/// Whole `name` value is `[prefix [-.:]] field`.
fn name_matches(n: &str) -> bool {
    let l = n.to_lowercase();
    let t = l.trim_matches(js_ws);
    let field = |s: &str| NAME_FIELD.contains(&s.trim_matches(js_ws));
    field(t)
        || NAME_PREFIX.iter().any(|pre| {
            t.strip_prefix(pre).is_some_and(|r| {
                let r = skip_ws(r);
                r.strip_prefix(['-', '.', ':']).is_some_and(|r| field(skip_ws(r)))
            })
        })
}

/// `<meta>` values keyed like Readability's `_getArticleMetadata` (later tags overwrite earlier ones).
fn meta_values(doc: &Document) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut set = |k: String, v: &str| match out.iter_mut().find(|(key, _)| *key == k) {
        Some(e) => e.1 = v.trim().to_string(),
        None => out.push((k, v.trim().to_string())),
    };
    for m in doc.find_all(doc.root(), "meta") {
        let Some(content) = doc.attr(m, "content").filter(|c| !c.is_empty()) else { continue };
        if let Some(k) = doc.attr(m, "property").and_then(property_key) {
            set(k, content);
        } else if let Some(n) = doc.attr(m, "name").filter(|n| name_matches(n)) {
            set(n.to_lowercase().chars().filter(|c| !js_ws(*c)).collect::<String>().replace('.', ":"), content);
        }
    }
    out
}

fn first(values: &[(String, String)], keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| values.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()))
}

/// Byline from metadata, if any (then Readability keeps byline-looking nodes in the text).
pub(crate) fn meta_byline(doc: &Document) -> Option<String> {
    let values = meta_values(doc);
    first(&values, &["dc:creator", "dcterm:creator", "author", "parsely-author"]).or_else(|| {
        first(&values, &["article:author"]).filter(|a| !(a.starts_with("http://") || a.starts_with("https://")))
    })
}

/// Article title: metadata first, else the cleaned-up `<title>`.
pub(crate) fn title(doc: &Document) -> String {
    let values = meta_values(doc);
    let keys = ["dc:title", "dcterm:title", "og:title", "weibo:article:title", "weibo:webpage:title", "title", "twitter:title", "parsely-title"];
    if let Some(t) = first(&values, &keys) {
        return t;
    }
    title_from_doc(doc)
}

fn word_count(s: &str) -> usize {
    // JS: str.split(/\s+/).length
    let mut n = 1;
    let mut prev_ws = false;
    for c in s.chars() {
        let ws = js_ws(c);
        if ws && !prev_ws {
            n += 1;
        }
        prev_ws = ws;
    }
    n
}

const SEPS: &[char] = &['|', '-', '\u{2013}', '\u{2014}', '\\', '/', '>', '\u{bb}'];

/// Byte offsets of ` <sep> ` (space, separator, space), with whether the separator is hierarchical.
fn separators(s: &str) -> Vec<(usize, bool)> {
    let cs: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = Vec::new();
    for w in cs.windows(3) {
        if w[0].1 == ' ' && SEPS.contains(&w[1].1) && w[2].1 == ' ' {
            out.push((w[0].0, matches!(w[1].1, '\\' | '/' | '>' | '\u{bb}')));
        }
    }
    out
}

fn title_from_doc(doc: &Document) -> String {
    let Some(t) = doc.find_all(doc.root(), "title").first().copied() else { return String::new() };
    // document.title: strip and collapse ASCII whitespace
    let orig = doc.text_content(t).split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    let mut cur = orig.clone();
    let mut hierarchical = false;
    let seps = separators(&cur);
    if !seps.is_empty() {
        hierarchical = seps.iter().any(|s| s.1);
        cur = orig[..seps.last().unwrap().0].to_string();
        if word_count(&cur) < 3 {
            cur = match orig.find(SEPS) {
                Some(i) => orig[i..].chars().skip(1).collect(),
                None => orig.clone(),
            };
        }
    } else if cur.contains(": ") {
        let heads: Vec<NodeId> = [doc.find_all(doc.root(), "h1"), doc.find_all(doc.root(), "h2")].concat();
        let trimmed = cur.trim_matches(js_ws);
        if !heads.iter().any(|&h| doc.text_content(h).trim_matches(js_ws) == trimmed) {
            let last = orig.rfind(':').unwrap_or(0);
            cur = orig[last + 1..].to_string();
            let first = orig.find(':').unwrap_or(0);
            if word_count(&cur) < 3 {
                cur = orig[first + 1..].to_string();
            } else if word_count(&orig[..first]) > 5 {
                cur = orig.clone();
            }
        }
    } else if js_len(&cur) > 150 || js_len(&cur) < 15 {
        let h1s = doc.find_all(doc.root(), "h1");
        if h1s.len() == 1 {
            cur = inner_text(doc, h1s[0]);
        }
    }
    let cur = cur.trim_matches(js_ws).split(js_ws).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let n = word_count(&cur);
    let stripped: String = orig.chars().filter(|c| !SEPS.contains(c)).collect();
    if n <= 4 && (!hierarchical || n != word_count(&stripped) - 1) { orig } else { cur }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_keys() {
        assert_eq!(property_key("og:title"), Some("og:title".into()));
        assert_eq!(property_key("author"), None);
        assert!(name_matches("author") && name_matches("twitter:title") && name_matches("parsely-author") && !name_matches("x-author"));
    }

    #[test]
    fn titles() {
        let t = |h: &str| title(&crate::parse(h));
        assert_eq!(t("<title>A long article title here | Site</title>"), "A long article title here");
        assert_eq!(t("<meta property='og:title' content='OG'><title>x</title>"), "OG");
        assert_eq!(t("<title>Site: The real article name is this</title>"), " The real article name is this".trim());
    }
}
