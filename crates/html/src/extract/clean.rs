//! Readability's `_cleanConditionally`, with the subtree measures it takes for every candidate
//! (text length, tag counts, link and heading text) summed bottom-up once per pass and cached.
//! A removal clears the cache of the removed node's ancestors only, so a pass over nested
//! candidates costs about the size of the tree instead of size × depth.

use std::collections::HashSet;

use super::prep::{Flags, has_video_attr};
use super::score::{TextLen, class_weight, has_ancestor, inner_text, link_density};
use crate::dom::{Document, NodeId, NodeKind};

/// Text-ish tags whose share of the text is the "content density".
const TEXTISH: &[&str] = &["span", "li", "td", "blockquote", "dl", "div", "img", "ol", "p", "pre", "table", "ul"];

/// Measures of a subtree, the root element included.
#[derive(Clone, Copy, Default)]
struct Sums {
    text: TextLen,
    commas: usize,
    p: usize,
    img: usize,
    li: usize,
    input: usize,
    embeds: usize,
    video_embeds: usize,
    data_tables: usize,
    /// `js_len(inner_text)` summed over `ul`/`ol`, headings, text-ish elements and plain links.
    list: usize,
    heading: usize,
    textish: usize,
    link: usize,
    /// `#fragment` links, which weigh 0.3; the exact float sum then comes from [`link_density`].
    frag_links: usize,
}

impl Sums {
    fn add(&mut self, o: &Sums, sign_minus: bool) {
        let f = |a: &mut usize, b: usize| if sign_minus { *a -= b } else { *a += b };
        f(&mut self.commas, o.commas);
        f(&mut self.p, o.p);
        f(&mut self.img, o.img);
        f(&mut self.li, o.li);
        f(&mut self.input, o.input);
        f(&mut self.embeds, o.embeds);
        f(&mut self.video_embeds, o.video_embeds);
        f(&mut self.data_tables, o.data_tables);
        f(&mut self.list, o.list);
        f(&mut self.heading, o.heading);
        f(&mut self.textish, o.textish);
        f(&mut self.link, o.link);
        f(&mut self.frag_links, o.frag_links);
    }

    /// What element `n` adds for itself, given the length of its own text.
    fn own(d: &Document, n: NodeId, len: usize, data: &HashSet<NodeId>) -> Sums {
        let mut s = Sums::default();
        let Some(tag) = d.tag(n) else { return s };
        match tag {
            "p" => s.p = 1,
            "img" => s.img = 1,
            "li" => s.li = 1,
            "input" => s.input = 1,
            "object" | "embed" | "iframe" => {
                s.embeds = 1;
                s.video_embeds = usize::from(has_video_attr(d, n));
            }
            "table" => s.data_tables = usize::from(data.contains(&n)),
            "a" => {
                let href = d.attr(n, "href").unwrap_or("");
                if href.len() > 1 && href.starts_with('#') {
                    s.frag_links = 1;
                } else {
                    s.link = len;
                }
            }
            _ => {}
        }
        if matches!(tag, "ul" | "ol") {
            s.list = len;
        }
        if matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            s.heading = len;
        }
        if TEXTISH.contains(&tag) {
            s.textish = len;
        }
        s
    }
}

struct Cache<'a> {
    sums: Vec<Option<Sums>>,
    data: &'a HashSet<NodeId>,
}

impl Cache<'_> {
    /// Measures of `n`'s subtree, computing only what is not cached.
    fn sums(&mut self, d: &Document, n: NodeId) -> Sums {
        if let Some(s) = self.sums[n.0] {
            return s;
        }
        let mut frames = vec![(n, 0usize, Sums::default())];
        loop {
            let (x, i, acc) = frames.last_mut().expect("frame");
            if let Some(&c) = d.children(*x).get(*i) {
                *i += 1;
                match d.kind(c) {
                    NodeKind::Text(t) => {
                        acc.text = acc.text.then(TextLen::of(t));
                        acc.commas += t.matches(',').count();
                    }
                    NodeKind::Element { .. } => match self.sums[c.0] {
                        Some(s) => {
                            acc.text = acc.text.then(s.text);
                            acc.add(&s, false);
                        }
                        None => frames.push((c, 0, Sums::default())),
                    },
                    _ => {}
                }
                continue;
            }
            let (x, _, mut s) = frames.pop().expect("frame");
            s.add(&Sums::own(d, x, s.text.len(), self.data), false);
            self.sums[x.0] = Some(s);
            let Some(parent) = frames.last_mut() else { return s };
            parent.2.text = parent.2.text.then(s.text);
            parent.2.add(&s, false);
        }
    }

    /// Forgets the measures of `n`'s ancestors (a node without cached measures has none cached above it).
    fn invalidate_above(&mut self, d: &Document, n: NodeId) {
        let mut a = d.parent(n);
        while let Some(p) = a {
            if self.sums[p.0].take().is_none() {
                break;
            }
            a = d.parent(p);
        }
    }
}

fn is_ad_or_loading(text: &str) -> bool {
    let t = text.to_lowercase();
    const AD: &[&str] = &["ad", "advertising", "advertisement", "pub", "publicit\u{e9}", "werb", "werbung", "\u{5e7f}\u{544a}", "\u{440}\u{435}\u{43a}\u{43b}\u{430}\u{43c}\u{430}", "anuncio"];
    const LOADING: &[&str] = &["loading", "\u{6b63}\u{5728}\u{52a0}\u{8f7d}", "\u{437}\u{430}\u{433}\u{440}\u{443}\u{437}\u{43a}\u{430}", "chargement", "cargando"];
    AD.contains(&t.as_str())
        || LOADING.iter().any(|w| t == *w || t.strip_prefix(w).is_some_and(|r| r == "\u{2026}" || r == "..."))
}

/// Longest text (UTF-16 units) [`is_ad_or_loading`] can match, with room for case mapping.
const AD_MAX_LEN: usize = 64;

/// `_cleanConditionally`: drops `tag` elements below `root` that look like boilerplate,
/// visiting them in reverse document order.
pub(crate) fn clean_conditionally(doc: &mut Document, root: NodeId, tag: &str, flags: &Flags, data: &HashSet<NodeId>) {
    if !flags.clean_conditionally {
        return;
    }
    let mut nodes = Vec::new();
    doc.walk(root, &mut |d, n| {
        if n != root && d.tag(n) == Some(tag) {
            nodes.push(n);
        }
    });
    let mut cache = Cache { sums: vec![None; doc.nodes.len()], data };
    for &n in nodes.iter().rev() {
        if doc.parent(n).is_some() && remove(doc, n, tag, flags.weight_classes, &mut cache) {
            cache.invalidate_above(doc, n);
            doc.detach(n);
        }
    }
}

fn remove(d: &Document, node: NodeId, tag: &str, wc: bool, cache: &mut Cache) -> bool {
    let data = cache.data;
    let mut s = cache.sums(d, node);
    // measures of the descendants only, as `getElementsByTagName` gives
    let len = s.text.len();
    s.add(&Sums::own(d, node, len, data), true);
    let mut is_list = matches!(tag, "ul" | "ol");
    if !is_list && len > 0 {
        is_list = s.list as f64 / len as f64 > 0.9;
    }
    if (tag == "table" && data.contains(&node))
        || has_ancestor(d, node, "table", -1, |t| data.contains(&t))
        || has_ancestor(d, node, "code", 3, |_| true)
        || s.data_tables > 0
    {
        return false;
    }
    let weight = class_weight(d, node, wc);
    if weight < 0.0 {
        return true;
    }
    if s.commas + 1 > 10 {
        return false;
    }
    let density = |sum: usize| if len == 0 { 0.0 } else { sum as f64 / len as f64 };
    let p = s.p as f64;
    let img = s.img;
    let li = s.li as f64 - 100.0;
    let input = s.input as f64;
    let heading = density(s.heading);
    if s.video_embeds > 0 {
        return false;
    }
    let embeds = s.embeds;
    if len <= AD_MAX_LEN && is_ad_or_loading(&inner_text(d, node)) {
        return true;
    }
    let ld = if s.frag_links > 0 { link_density(d, node) } else { density(s.link) };
    let density = density(s.textish);
    let figure = has_ancestor(d, node, "figure", 3, |_| true);
    let imgf = img as f64;
    let remove = (!figure && img > 1 && p / imgf < 0.5)
        || (!is_list && li > p)
        || input > (p / 3.0).floor()
        || (!is_list && !figure && heading < 0.9 && len < 25 && (img == 0 || img > 2) && ld > 0.0)
        || (!is_list && weight < 25.0 && ld > 0.2)
        || (weight >= 25.0 && ld > 0.5)
        || (embeds == 1 && len < 75)
        || embeds > 1
        || (img == 0 && density == 0.0);
    if is_list && remove {
        if d.elements(node).iter().any(|&c| d.elements(c).len() > 1) {
            return true;
        }
        if img == s.li {
            return false;
        }
    }
    remove
}
