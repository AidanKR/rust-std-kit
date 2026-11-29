//! Emitter: [`Yaml`] → block-style YAML text.
//!
//! Output is chosen so that both YAML 1.2 and YAML 1.1 parsers (PyYAML) read
//! back the same value: strings that 1.1 would resolve differently (`yes`,
//! `0777`, `2001-12-14`, `1_000`) are quoted, and floats always carry a `.`.

use std::fmt::Write as _;

use crate::load::resolve_plain;
use crate::value::Yaml;

/// Options for [`dump_with`].
///
/// ```
/// use stdkit_yaml::{dump_with, load, DumpOptions};
/// let y = load("a: {b: 1}").unwrap();
/// assert_eq!(dump_with(&y, &DumpOptions::default().with_indent(4)), "a:\n    b: 1\n");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DumpOptions {
    /// Spaces per nesting level for mappings and block scalars (2–9). Default 2.
    pub indent: usize,
}

impl Default for DumpOptions {
    fn default() -> DumpOptions {
        DumpOptions { indent: 2 }
    }
}

impl DumpOptions {
    /// Sets [`indent`](Self::indent), clamped to 2–9.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::DumpOptions::default().with_indent(20).indent, 9);
    /// ```
    pub fn with_indent(mut self, indent: usize) -> DumpOptions {
        self.indent = indent.clamp(2, 9);
        self
    }
}

/// Serializes one document (Python `yaml.safe_dump`).
///
/// ```
/// use stdkit_yaml::{dump, load};
/// let y = load("name: kit\ntags: [a, 'yes']\nnote: \"line1\\nline2\\n\"\n").unwrap();
/// let text = dump(&y);
/// assert_eq!(text, "name: kit\ntags:\n  - a\n  - 'yes'\nnote: |\n  line1\n  line2\n");
/// assert_eq!(load(&text).unwrap(), y);
/// ```
pub fn dump(y: &Yaml) -> String {
    dump_with(y, &DumpOptions::default())
}

/// [`dump`] with options.
///
/// ```
/// let y = stdkit_yaml::load("- [1, 2]").unwrap();
/// assert_eq!(stdkit_yaml::dump_with(&y, &Default::default()), "- - 1\n  - 2\n");
/// ```
pub fn dump_with(y: &Yaml, opts: &DumpOptions) -> String {
    let mut w = Writer { out: String::new(), step: opts.indent };
    w.node(y, 0, After::Root);
    if !w.out.ends_with('\n') {
        w.out.push('\n');
    }
    w.out
}

/// Serializes several documents, each starting with `---` (Python `yaml.safe_dump_all`).
///
/// ```
/// use stdkit_yaml::{dump_all, load_all, Yaml};
/// let docs = vec![Yaml::Int(1), Yaml::String("two".into())];
/// let text = dump_all(&docs);
/// assert_eq!(text, "---\n1\n---\ntwo\n");
/// assert_eq!(load_all(&text).unwrap(), docs);
/// ```
pub fn dump_all(docs: &[Yaml]) -> String {
    docs.iter().map(|d| format!("---\n{}", dump(d))).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    /// Document root.
    Root,
    /// After `key:`.
    Key,
    /// After `-`, `?` or an explicit `:`; a collection may start on the same line.
    Dash,
}

struct Writer {
    out: String,
    step: usize,
}

impl Writer {
    fn line(&mut self, indent: usize) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.extend(std::iter::repeat_n(' ', indent));
    }

    /// `indent` is the column of the entry that holds this node.
    fn node(&mut self, y: &Yaml, indent: usize, after: After) {
        let (tag, y) = match y {
            Yaml::Tagged(t, inner) => (Some(t.as_str()), &**inner),
            other => (None, other),
        };
        let mut inline = after == After::Dash;
        if let Some(t) = tag {
            if after != After::Root {
                self.out.push(' ');
            }
            self.out.push_str(&tag_text(t));
            inline = false;
        }
        let child = match after {
            After::Root => indent,
            After::Key => indent + self.step,
            After::Dash => indent + 2,
        };
        match y {
            Yaml::Seq(items) if !items.is_empty() => {
                for (i, item) in items.iter().enumerate() {
                    if i == 0 && inline {
                        self.out.push(' ');
                    } else {
                        self.line(child);
                    }
                    self.out.push('-');
                    self.node(item, child, After::Dash);
                }
            }
            Yaml::Map(entries) if !entries.is_empty() => {
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i == 0 && inline {
                        self.out.push(' ');
                    } else {
                        self.line(child);
                    }
                    match implicit_key(k) {
                        Some(text) => {
                            self.out.push_str(&text);
                            self.out.push(':');
                            self.node(v, child, After::Key);
                        }
                        None => {
                            self.out.push('?');
                            self.node(k, child, After::Dash);
                            self.line(child);
                            self.out.push(':');
                            self.node(v, child, After::Dash);
                        }
                    }
                }
            }
            scalar => {
                if tag.is_some() || after != After::Root {
                    self.out.push(' ');
                }
                let block_indent = if after == After::Root { self.step } else { indent + self.step };
                self.scalar(scalar, block_indent);
            }
        }
    }

    fn scalar(&mut self, y: &Yaml, block_indent: usize) {
        match y {
            Yaml::String(s) if literal_ok(s) => {
                let trailing = s.len() - s.trim_end_matches('\n').len();
                self.out.push_str(match trailing {
                    0 => "|-",
                    1 => "|",
                    _ => "|+",
                });
                for line in s.trim_end_matches('\n').split('\n') {
                    self.out.push('\n');
                    if !line.is_empty() {
                        self.out.extend(std::iter::repeat_n(' ', block_indent));
                        self.out.push_str(line);
                    }
                }
                self.out.extend(std::iter::repeat_n('\n', trailing));
            }
            other => self.out.push_str(&flow_scalar(other)),
        }
    }
}

/// Text for a key written as `key:`; `None` when the key needs the explicit `? ` form.
fn implicit_key(k: &Yaml) -> Option<String> {
    let (tag, inner) = match k {
        Yaml::Tagged(t, inner) => (Some(t.as_str()), &**inner),
        other => (None, other),
    };
    let text = match inner {
        Yaml::Seq(_) | Yaml::Map(_) | Yaml::Tagged(..) => return None,
        other => flow_scalar(other),
    };
    if text.len() > 1000 {
        return None;
    }
    Some(match tag {
        Some(t) => format!("{} {text}", tag_text(t)),
        None => text,
    })
}

fn tag_text(t: &str) -> String {
    if let Some(rest) = t.strip_prefix("tag:yaml.org,2002:").filter(|r| uri_safe(r)) {
        format!("!!{rest}")
    } else if t.starts_with('!') && uri_safe(&t[1..]) && !t[1..].contains('!') {
        t.to_string()
    } else {
        let mut s = String::from("!<");
        for b in t.bytes() {
            if b.is_ascii_alphanumeric() || b"-;/?:@&=+$_.~*'()!,[]#".contains(&b) {
                s.push(b as char);
            } else {
                let _ = write!(s, "%{b:02X}");
            }
        }
        s.push('>');
        s
    }
}

fn uri_safe(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-;/?:@&=+$_.~*'()#".contains(&b))
}

/// Single-line representation of a scalar (plain, single- or double-quoted).
fn flow_scalar(y: &Yaml) -> String {
    match y {
        Yaml::Null => "null".into(),
        Yaml::Bool(b) => b.to_string(),
        Yaml::Int(i) => i.to_string(),
        Yaml::Float(f) => float_text(*f),
        Yaml::String(s) if plain_ok(s) => s.clone(),
        Yaml::String(s) if single_ok(s) => format!("'{}'", s.replace('\'', "''")),
        Yaml::String(s) => double_quoted(s),
        Yaml::Seq(v) if v.is_empty() => "[]".into(),
        Yaml::Map(m) if m.is_empty() => "{}".into(),
        Yaml::Seq(_) | Yaml::Map(_) | Yaml::Tagged(..) => unreachable!("collections are written in block style"),
    }
}

/// Float text that both YAML 1.2 core and YAML 1.1 read as a float.
fn float_text(f: f64) -> String {
    if f.is_nan() {
        return ".nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { ".inf".into() } else { "-.inf".into() };
    }
    let s = format!("{f:?}"); // shortest round-trip: "1.0", "1e16", "1.5e-7"
    match s.split_once('e') {
        Some((m, e)) => {
            let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
            let e = if e.starts_with('-') { e.to_string() } else { format!("+{e}") };
            format!("{m}e{e}")
        }
        None => s,
    }
}

fn is_printable(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{7e}' | '\u{85}' | '\u{a0}'..='\u{d7ff}' | '\u{e000}'..='\u{fefe}' | '\u{ff00}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

/// Line breaks in YAML 1.1 (NEL, LS, PS) are only safe as escapes.
fn is_special_break(c: char) -> bool {
    matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Strings a YAML 1.1 parser would read as something else (bool, number, date, merge key…).
fn looks_special_11(s: &str) -> bool {
    const WORDS: &[&str] = &[
        "y", "Y", "yes", "Yes", "YES", "n", "N", "no", "No", "NO", "on", "On", "ON", "off", "Off", "OFF", "=", "<<",
    ];
    if WORDS.contains(&s) {
        return true;
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap_or(' ');
    let second = chars.next().unwrap_or(' ');
    first.is_ascii_digit() || (matches!(first, '+' | '-' | '.') && (second.is_ascii_digit() || second == '.'))
}

fn plain_ok(s: &str) -> bool {
    let (Some(first), Some(last)) = (s.chars().next(), s.chars().last()) else { return false };
    !first.is_whitespace()
        && !last.is_whitespace()
        && !"-?:,[]{}#&*!|>'\"%@`".contains(first)
        && last != ':'
        && !s.contains(": ")
        && !s.contains(" #")
        && s.chars().all(|c| is_printable(c) && !matches!(c, '\n' | '\r' | '\t') && !is_special_break(c) && c != '\u{a0}')
        && matches!(resolve_plain(s.to_string()), Yaml::String(_))
        && !looks_special_11(s)
}

fn single_ok(s: &str) -> bool {
    s.chars().all(|c| is_printable(c) && !matches!(c, '\n' | '\r' | '\t') && !is_special_break(c))
}

fn literal_ok(s: &str) -> bool {
    s.contains('\n')
        && !s.starts_with([' ', '\n', '\t'])
        && !s.trim_end_matches('\n').ends_with([' ', '\t'])
        && !s.trim_end_matches('\n').split('\n').any(|l| l.starts_with('\t') || l.ends_with(' ') || l.ends_with('\t'))
        && s.chars().all(|c| is_printable(c) && c != '\r' && !is_special_break(c))
}

fn double_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0' => out.push_str("\\0"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\e"),
            '\u{85}' => out.push_str("\\N"),
            '\u{a0}' => out.push_str("\\_"),
            '\u{2028}' => out.push_str("\\L"),
            '\u{2029}' => out.push_str("\\P"),
            c if is_printable(c) => out.push(c),
            c if (c as u32) < 0x100 => {
                let _ = write!(out, "\\x{:02X}", c as u32);
            }
            c if (c as u32) < 0x10000 => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => {
                let _ = write!(out, "\\U{:08X}", c as u32);
            }
        }
    }
    out.push('"');
    out
}
