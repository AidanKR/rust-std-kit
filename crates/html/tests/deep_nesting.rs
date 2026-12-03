//! Hostile nesting and width: every entry point must finish without overflowing the stack.
//! Sizes are moderate so the debug build stays quick; timing is checked in release by hand
//! (see the commit message), not asserted here.

use stdkit_html::{Document, NodeId, extract, parse, to_markdown};

fn depth(doc: &Document) -> usize {
    let mut best = 0;
    let mut stack: Vec<(NodeId, usize)> = vec![(doc.root(), 0)];
    while let Some((n, d)) = stack.pop() {
        best = best.max(d);
        stack.extend(doc.children(n).iter().map(|&c| (c, d + 1)));
    }
    best
}

fn deep(open: &str, n: usize) -> String {
    open.repeat(n) + "x"
}

#[test]
fn tree_depth_is_capped() {
    for open in ["<div>", "<b>", "<ul><li>", "<table><tr><td>", "<div><p>", "<span><a href=/>"] {
        let doc = parse(&deep(open, 3_000));
        let d = depth(&doc);
        // 512 open elements, plus the element appended below them and its text
        assert!(d <= 514, "{open}: depth {d}");
        assert!(doc.text_content(doc.root()).ends_with('x'), "{open}");
    }
}

#[test]
fn shallow_input_is_not_capped() {
    let doc = parse(&deep("<div>", 500));
    assert_eq!(depth(&doc), 501);
    assert_eq!(to_markdown(&deep("<i>", 3)), "***x***");
}

#[test]
fn markdown_of_deep_input() {
    assert_eq!(to_markdown(&deep("<div>", 5_000)), "x");
    assert_eq!(to_markdown(&deep("<b>", 5_000)).trim_matches('*'), "x");
    assert!(to_markdown(&deep("<ul><li>", 3_000)).ends_with('x'));
    // beyond the cap the text lands in a `<tr>`, where tables keep no text; it must still finish
    to_markdown(&deep("<table><tr><td>", 1_000));
    assert!(to_markdown(&deep("<table><tr><td>", 100)).contains('x'));
    assert!(to_markdown(&deep("<blockquote>", 3_000)).ends_with('x'));
    assert!(to_markdown(&deep("<pre><code>", 3_000)).contains('x'));
}

#[test]
fn extract_of_deep_input() {
    let body = "Readable text, with commas, and enough words to look like an article body. ".repeat(10);
    for open in ["<div><p>", "<ul><li>", "<b>", "<table><tr><td>", "<section>"] {
        let html = open.repeat(2_000) + &body;
        let a = extract(&html).expect(open);
        assert!(a.text.contains("Readable text"), "{open}");
    }
}

#[test]
fn wide_input() {
    let md = to_markdown(&("<ol>".to_string() + &"<li>x".repeat(20_000)));
    assert!(md.ends_with("20000. x"));
    let a = extract(&"<p>word word, word.</p>".repeat(20_000)).unwrap();
    assert_eq!(a.text.len(), 16 * 20_000);
    // end tags whose element is open but out of scope
    let html = "<b><table>".to_string() + &"<span>".repeat(600) + &"</b>".repeat(20_000) + "x";
    assert_eq!(to_markdown(&html).trim_matches(['*', '\n']), "x");
}
