//! Converts the same HTML with Python `markdownify` 1.2.4 and npm `turndown` 7.2.5 (both run
//! live from `<workspace>/.refs`) and compares.
//!
//! * Snippets: both tools give the same Markdown → this crate must give it too. Where they
//!   disagree, this crate gives the answer in [`ON_DISAGREEMENT`] and the test checks that
//!   the tools still disagree, so the table stays true.
//! * Real pages (Mozilla Readability's 130 test pages): lines that both tools produce
//!   ("agreed lines") must also appear in ours; the share is reported and must stay above
//!   [`MIN_AGREED_LINE_RECALL`].
//!
//! Set `STDKIT_SKIP_HTML_TOOLS=1` to skip; otherwise missing tools fail the test.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SNIPPETS: &[&str] = &[
    "<p>Hello <b>bold</b> and <i>it</i> and <strong>s</strong> <em>e</em></p>",
    "<h1>H1</h1><h2>H2</h2><h3>H3 <a href='/x'>link</a></h3><h6>H6</h6>",
    "<ul><li>one</li><li>two<ul><li>nested</li></ul></li></ul>",
    "<ol><li>first</li><li>second</li></ol>",
    "<ol start='3'><li>c</li><li>d</li></ol>",
    "<pre><code>fn main() {\n    x();\n}</code></pre>",
    "<pre><code class='language-rust'>let a = 1;</code></pre>",
    "<p>inline <code>code</code> here</p>",
    "<blockquote><p>quoted</p><p>two</p></blockquote>",
    "<p>a<br>b</p>",
    "<hr>",
    "<p><img src='a.png' alt='Alt'></p>",
    "<a href='http://x.com' title='T'>t</a>",
    "<p>1. not a list</p>",
    "<p>* star # hash _under_ [br]</p>",
    "<p>  lots   of    spaces  </p>",
    "<div><p>in div</p></div>",
    "<table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>",
    "<p>&amp; &lt; &gt; &quot; &copy; &nbsp; &#x41; &#65;</p>",
    "text only",
    "<script>x</script><p>after</p>",
    "<style>p{}</style><p>s</p>",
    "<p>unclosed <b>bold",
    "<li>orphan</li>",
    "<p>A</p>\n\n<p>B</p>",
    "<span>x</span><span>y</span>",
    "<p><b><i>both</i></b></p>",
    "<p><a href='u'><b>bl</b></a></p>",
    "<h2>\n  Title\n</h2>",
    "<dl><dt>t</dt><dd>d</dd></dl>",
    "<p>x<sup>2</sup> H<sub>2</sub>O</p>",
    "<p><del>gone</del> <s>s</s></p>",
    "<ul><li><p>para item</p></li></ul>",
    "<pre>no code tag\n  kept</pre>",
    // more
    "<p>a <b> spaced </b> b</p>",
    "<p>x<b></b>y</p>",
    "<p>tab\there</p>",
    "<h3>Heading with <code>code</code></h3>",
    "<p><a href='/a'>one</a> and <a href='/b'>two</a></p>",
    "<p><a>no href</a></p>",
    "<p><img src='i.png'></p>",
    "<ul><li>a</li><li>b</li><li>c</li></ul><p>after list</p>",
    "<ol><li>one<ol><li>inner</li></ol></li><li>two</li></ol>",
    "<blockquote>plain quote</blockquote>",
    "<blockquote><blockquote>deep</blockquote></blockquote>",
    "<p>emoji \u{1F600} and \u{e9}</p>",
    "<p>a</p><hr><p>b</p>",
    "<div>one</div><div>two</div>",
    "<p>line<br>break<br>again</p>",
    "<p><em>e1</em><em>e2</em></p>",
    "<p>under_score and back\\slash</p>",
    "<p>`tick` here</p>",
    "<p><code>a`b</code></p>",
    "<section><h2>S</h2><p>body</p></section>",
    "<article><header><h1>T</h1></header><p>p</p><footer>f</footer></article>",
    "<p>- dash start</p>",
    "<p># not heading</p>",
    "<p>&gt; not quote</p>",
    "<p>a</p><!-- comment --><p>b</p>",
    "<p>Price: $5 &amp; up</p>",
];

/// Snippets where the tools disagree: (input, our Markdown, which tool we follow and why).
const ON_DISAGREEMENT: &[(&str, &str, &str)] = &[
    ("<ul><li>one</li><li>two<ul><li>nested</li></ul></li></ul>", "- one\n- two\n  - nested", "markdownify: `- ` marker"),
    ("<ol><li>first</li><li>second</li></ol>", "1. first\n2. second", "markdownify: `1. ` marker"),
    ("<ol start='3'><li>c</li><li>d</li></ol>", "3. c\n4. d", "markdownify: `1. ` marker"),
    ("<pre><code class='language-rust'>let a = 1;</code></pre>", "```rust\nlet a = 1;\n```", "turndown: keep the class language"),
    ("<blockquote><p>quoted</p><p>two</p></blockquote>", "> quoted\n>\n> two", "markdownify: no trailing space"),
    ("<p>1. not a list</p>", "1\\. not a list", "turndown: escape what would become a list"),
    ("<p>* star # hash _under_ [br]</p>", "\\* star # hash \\_under\\_ \\[br\\]", "turndown: escape `*`, `_`, `[`, `]`"),
    ("<table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>", "| a | b |\n| --- | --- |\n| 1 | 2 |", "markdownify: pipe table"),
    ("<script>x</script><p>after</p>", "after", "markdownify: drop script"),
    ("<style>p{}</style><p>s</p>", "s", "markdownify: drop style"),
    ("<li>orphan</li>", "- orphan", "turndown: an orphan item is still an item"),
    ("<dl><dt>t</dt><dd>d</dd></dl>", "t\n\nd", "turndown: plain paragraphs"),
    ("<p><del>gone</del> <s>s</s></p>", "~~gone~~ ~~s~~", "markdownify: strikethrough"),
    ("<ul><li><p>para item</p></li></ul>", "- para item", "markdownify: `- ` marker"),
    ("<pre>no code tag\n  kept</pre>", "```\nno code tag\n  kept\n```", "markdownify: fence a bare pre"),
    ("<p>a <b> spaced </b> b</p>", "a **spaced** b", "turndown: no doubled spaces"),
    ("<ul><li>a</li><li>b</li><li>c</li></ul><p>after list</p>", "- a\n- b\n- c\n\nafter list", "markdownify: `- ` marker"),
    ("<ol><li>one<ol><li>inner</li></ol></li><li>two</li></ol>", "1. one\n   1. inner\n2. two", "markdownify: `1. ` marker"),
    ("<p>under_score and back\\slash</p>", "under\\_score and back\\\\slash", "turndown: escape the backslash"),
    ("<p>`tick` here</p>", "\\`tick\\` here", "turndown: escape backticks in text"),
    ("<p><code>a`b</code></p>", "``a`b``", "turndown: no padding needed"),
    ("<p>- dash start</p>", "\\- dash start", "turndown: escape what would become a list"),
    ("<p># not heading</p>", "\\# not heading", "turndown: escape what would become a heading"),
    ("<p>&gt; not quote</p>", "\\> not quote", "turndown: escape what would become a quote"),
];

fn refs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.refs")
}

fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> String {
    let bytes: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
    String::from_utf8(bytes).unwrap()
}

const PY: &str = r#"
import sys
from markdownify import markdownify
out = []
for line in sys.stdin.read().split('\n'):
    if not line: continue
    html = open(line[1:]).read() if line[0] == 'f' else bytes.fromhex(line[1:]).decode()
    out.append(markdownify(html, heading_style="ATX", bullets="-", strong_em_symbol="*").strip().encode().hex())
sys.stdout.write('\n'.join(out))
"#;

const JS: &str = r#"
const TD = require(process.argv[1]);
const td = new TD({headingStyle: "atx", bulletListMarker: "-", codeBlockStyle: "fenced", emDelimiter: "*", strongDelimiter: "**", hr: "---"});
const fs = require('fs');
const lines = fs.readFileSync(0, 'utf8').split('\n').filter(l => l.length > 0);
process.stdout.write(lines.map(l => {
  const html = l[0] === 'f' ? fs.readFileSync(l.slice(1), 'utf8') : Buffer.from(l.slice(1), 'hex').toString('utf8');
  return Buffer.from(td.turndown(html), 'utf8').toString('hex');
}).join('\n'));
"#;

/// Runs a tool over inputs given as `x<hex>` (inline HTML) or `f<path>` (a file).
fn run(program: &Path, args: &[&str], inputs: &[String]) -> Vec<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot run {program:?}: {e}"));
    let stdin: String = inputs.iter().map(|s| format!("{s}\n")).collect();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{program:?} failed");
    let rows: Vec<String> = String::from_utf8(out.stdout).unwrap().split('\n').map(unhex).collect();
    assert_eq!(rows.len(), inputs.len());
    rows
}

fn tools(inputs: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    if std::env::var_os("STDKIT_SKIP_HTML_TOOLS").is_some() {
        return None;
    }
    let python = refs().join("json-repair-venv/bin/python");
    let module = refs().join("npm-html/node_modules/turndown");
    assert!(python.exists() && module.is_dir(), "markdownify / turndown not found under {:?}", refs());
    let md = run(&python, &["-I", "-c", PY], inputs);
    let td = run(Path::new("node"), &["-e", JS, module.to_str().unwrap()], inputs);
    Some((md, td))
}

#[test]
fn snippets_match_markdownify_and_turndown() {
    let inputs: Vec<String> = SNIPPETS.iter().map(|s| format!("x{}", hex(s))).collect();
    let Some((md, td)) = tools(&inputs) else { return };
    let (mut agreed, mut disagreed, mut bad) = (0, 0, Vec::new());
    for ((html, m), t) in SNIPPETS.iter().zip(&md).zip(&td) {
        let ours = stdkit_html::to_markdown(html);
        let listed = ON_DISAGREEMENT.iter().find(|(i, _, _)| i == html);
        if m == t {
            agreed += 1;
            if listed.is_some() {
                bad.push(format!("{html:?}: listed as a disagreement but the tools now agree"));
            }
            if &ours != m {
                bad.push(format!("{html:?}: tools say {m:?}, ours {ours:?}"));
            }
        } else {
            disagreed += 1;
            match listed {
                None => bad.push(format!("{html:?}: tools disagree (markdownify {m:?}, turndown {t:?}), ours {ours:?}")),
                Some((_, want, _)) if ours != *want => bad.push(format!("{html:?}: listed {want:?}, ours {ours:?}")),
                Some(_) => {}
            }
        }
    }
    eprintln!("tools agree on {agreed} snippets, disagree on {disagreed}; mismatches: {}", bad.len());
    for b in &bad {
        eprintln!("FAIL {b}");
    }
    assert!(bad.is_empty());
}

/// Lower bound on the share of agreed lines that ours also produces, over all 130 pages.
const MIN_AGREED_LINE_RECALL: f64 = 0.999;

/// Trimmed non-empty lines, with list markers normalised to one space (`-   x` → `- x`).
fn lines(md: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for l in md.lines() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        let digits = l.bytes().take_while(u8::is_ascii_digit).count();
        let marker = if l.starts_with("- ") || l.starts_with("* ") {
            1
        } else if digits > 0 && l[digits..].starts_with(". ") {
            digits + 1
        } else {
            0
        };
        let l = if marker > 0 { format!("{} {}", &l[..marker], l[marker..].trim_start()) } else { l.to_string() };
        *out.entry(l).or_insert(0) += 1;
    }
    out
}

fn overlap(a: &HashMap<String, usize>, b: &HashMap<String, usize>) -> HashMap<String, usize> {
    a.iter().filter_map(|(k, &n)| b.get(k).map(|&m| (k.clone(), n.min(m)))).collect()
}

#[test]
fn real_pages_agreed_line_recall() {
    let dir = refs().join("readability/test/test-pages");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{dir:?}: {e}"))
        .map(|e| e.unwrap().path().join("source.html"))
        .collect();
    pages.sort();
    let inputs: Vec<String> = pages.iter().map(|p| format!("f{}", p.display())).collect();
    let Some((md, td)) = tools(&inputs) else { return };
    let (mut agreed, mut kept, mut worst) = (0usize, 0usize, Vec::new());
    for ((page, m), t) in pages.iter().zip(&md).zip(&td) {
        let ours = lines(&stdkit_html::to_markdown(&std::fs::read_to_string(page).unwrap()));
        let both = overlap(&lines(m), &lines(t));
        let a: usize = both.values().sum();
        let k: usize = overlap(&both, &ours).values().sum();
        agreed += a;
        kept += k;
        worst.push((a - k, page.parent().unwrap().file_name().unwrap().to_string_lossy().to_string()));
    }
    worst.sort();
    let recall = kept as f64 / agreed as f64;
    eprintln!("pages {}, agreed lines {agreed}, also ours {kept} ({:.2}%)", pages.len(), recall * 100.0);
    eprintln!("most missed: {:?}", &worst[worst.len().saturating_sub(8)..]);
    assert!(recall >= MIN_AGREED_LINE_RECALL);
}
