//! Unified diff parsing: `git diff`, `diff -u`, and the looser diffs language models write
//! (hunk counts that do not match the body, `@@ @@` without line numbers, prose and code
//! fences around the diff).

use std::fmt;

/// What a hunk line does.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -1 +1 @@\n-a\n+b\n").unwrap()[0];
/// assert_eq!(f.hunks[0].lines[0].kind, stdkit_diff::LineKind::Delete);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// ` ` unchanged line.
    Context,
    /// `-` line removed from the old text.
    Delete,
    /// `+` line added in the new text.
    Insert,
}

/// One line of a hunk, without its leading ` `, `-` or `+` and without the line break.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -1 +1 @@\n-a\n+b\n").unwrap()[0];
/// assert_eq!(f.hunks[0].lines[1].text, "b");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkLine {
    /// Context, delete or insert.
    pub kind: LineKind,
    /// The line's text.
    pub text: String,
}

/// One `@@` section of a diff.
///
/// ```
/// let f = &stdkit_diff::parse("@@ -3,2 +3 @@ fn main\n x\n-y\n").unwrap()[0];
/// let h = &f.hunks[0];
/// assert_eq!((h.old_start, h.new_start, h.old_count(), h.new_count()), (Some(3), Some(3), 2, 1));
/// assert_eq!(h.section, "fn main");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hunk {
    /// First old line (1-based; for an empty old range, the line before it), if the header has one.
    pub old_start: Option<usize>,
    /// First new line, as for `old_start`.
    pub new_start: Option<usize>,
    /// Text after the closing `@@` and one space (often the enclosing function).
    pub section: String,
    /// The hunk body.
    pub lines: Vec<HunkLine>,
    /// The old text's last line has no line break (`\ No newline at end of file`).
    pub old_missing_newline: bool,
    /// The new text's last line has no line break.
    pub new_missing_newline: bool,
}

impl Hunk {
    /// Old lines in the body (context and deleted).
    ///
    /// ```
    /// let f = &stdkit_diff::parse("@@ -1,99 +1 @@\n a\n-b\n").unwrap()[0];
    /// assert_eq!(f.hunks[0].old_count(), 2);
    /// ```
    pub fn old_count(&self) -> usize {
        self.lines.iter().filter(|l| l.kind != LineKind::Insert).count()
    }

    /// New lines in the body (context and inserted).
    ///
    /// ```
    /// let f = &stdkit_diff::parse("@@ -1 +1,2 @@\n a\n+b\n").unwrap()[0];
    /// assert_eq!(f.hunks[0].new_count(), 2);
    /// ```
    pub fn new_count(&self) -> usize {
        self.lines.iter().filter(|l| l.kind != LineKind::Delete).count()
    }
}

/// The hunks for one file.
///
/// ```
/// let files = stdkit_diff::parse("--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-a\n+b\n").unwrap();
/// assert_eq!(files[0].new_path.as_deref(), Some("b/x.rs"));
/// assert_eq!(files[0].path(), Some("x.rs"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilePatch {
    /// Path on the `---` line (timestamp removed); `None` for `/dev/null` or when absent.
    pub old_path: Option<String>,
    /// Path on the `+++` line, as for `old_path`.
    pub new_path: Option<String>,
    /// The `@@` sections in order.
    pub hunks: Vec<Hunk>,
}

impl FilePatch {
    /// The new path (else the old one) without a leading `a/` or `b/`.
    ///
    /// ```
    /// let f = &stdkit_diff::parse("--- a/old.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n").unwrap()[0];
    /// assert_eq!(f.path(), Some("old.txt"));
    /// ```
    pub fn path(&self) -> Option<&str> {
        let p = self.new_path.as_deref().or(self.old_path.as_deref())?;
        Some(p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(p))
    }
}

/// A diff with no hunks.
///
/// ```
/// let e = stdkit_diff::parse("just prose").unwrap_err();
/// assert_eq!(e.to_string(), "no @@ hunk found");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no @@ hunk found")
    }
}

impl std::error::Error for ParseError {}

fn header_path(s: &str) -> Option<String> {
    let s = s.trim_end_matches('\r');
    let s = s.split('\t').next().unwrap_or(s).trim_end();
    let s = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s);
    (s != "/dev/null" && !s.is_empty()).then(|| s.to_string())
}

fn is_file_header(lines: &[&str], i: usize) -> bool {
    let l = lines[i];
    l.starts_with("diff ")
        || l.starts_with("Index: ")
        || (l.starts_with("--- ") && lines.get(i + 1).is_some_and(|n| n.starts_with("+++ ")))
}

/// Parses every file section of a unified diff. Text outside hunks (prose, code fences,
/// `index` lines) is skipped; hunks before any `---`/`+++` header form one unnamed file.
/// A `git diff` section without hunks (binary file, mode change) is kept with its paths.
///
/// ```
/// let d = "Here is the fix:\n```diff\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n```\n";
/// let files = stdkit_diff::parse(d).unwrap();
/// assert_eq!(files.len(), 1);
/// assert_eq!(files[0].hunks[0].lines.len(), 3);
/// ```
pub fn parse(patch: &str) -> Result<Vec<FilePatch>, ParseError> {
    let mut lines: Vec<&str> = patch.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let mut files: Vec<FilePatch> = Vec::new();
    // Whether the last file got its `---` line (a second one starts a new file).
    let mut has_names = false;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("diff --git ") || l.starts_with("Index: ") {
            let mut f = FilePatch::default();
            // `diff --git a/x b/y`: the names, until `---`/`+++` (absent for binary files) say otherwise
            if let Some((a, b)) = l.strip_prefix("diff --git ").and_then(|r| r.trim_end_matches('\r').split_once(" b/")) {
                f.old_path = Some(a.to_string());
                f.new_path = Some(format!("b/{b}"));
            }
            files.push(f);
            has_names = false;
            i += 1;
        } else if !has_names
            && files.last().is_some_and(|f| f.hunks.is_empty())
            && (l.starts_with("new file mode") || l.starts_with("deleted file mode") || l.starts_with("Binary files "))
        {
            // git extended header lines (a binary file has no `---`/`+++` lines)
            let f = files.last_mut().expect("checked");
            if l.starts_with("new file mode") {
                f.old_path = None;
            } else if l.starts_with("deleted file mode") {
                f.new_path = None;
            } else if let Some((a, b)) = l["Binary files ".len()..].trim_end_matches('\r').strip_suffix(" differ").and_then(|r| r.split_once(" and ")) {
                f.old_path = header_path(a);
                f.new_path = header_path(b);
            }
            i += 1;
        } else if l.starts_with("--- ") && lines.get(i + 1).is_some_and(|n| n.starts_with("+++ ")) {
            if files.last().is_none_or(|f| has_names || !f.hunks.is_empty()) {
                files.push(FilePatch::default());
            }
            let f = files.last_mut().expect("pushed");
            f.old_path = header_path(&l[4..]);
            f.new_path = header_path(&lines[i + 1][4..]);
            has_names = true;
            i += 2;
        } else if l.starts_with("@@") {
            let (old_start, old_n, new_start, new_n, section) = hunk_header(l);
            let counts = old_n.zip(new_n);
            let (mut hunk, next) = counts
                .and_then(|c| counted_body(&lines, i + 1, c))
                .unwrap_or_else(|| loose_body(&lines, i + 1));
            hunk.old_start = old_start;
            hunk.new_start = new_start;
            hunk.section = section;
            if files.is_empty() {
                files.push(FilePatch::default());
            }
            files.last_mut().expect("pushed").hunks.push(hunk);
            i = next;
        } else {
            i += 1;
        }
    }
    files.retain(|f| !f.hunks.is_empty() || f.old_path.is_some() || f.new_path.is_some());
    if files.iter().all(|f| f.hunks.is_empty()) {
        return Err(ParseError);
    }
    Ok(files)
}

/// `(start, count)` from `12,3` or `12` (count 1).
fn range(s: &str) -> Option<(usize, usize)> {
    match s.split_once(',') {
        Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
        None => Some((s.parse().ok()?, 1)),
    }
}

type Header = (Option<usize>, Option<usize>, Option<usize>, Option<usize>, String);

fn hunk_header(l: &str) -> Header {
    let l = l.trim_end_matches('\r');
    let rest = l.trim_start_matches('@');
    let (ranges, section) = match rest.find("@@") {
        // As unidiff: one optional space after the closing `@@`, the rest kept as is.
        Some(p) => (&rest[..p], rest[p..].trim_start_matches('@').strip_prefix(' ').unwrap_or_else(|| rest[p..].trim_start_matches('@'))),
        None => (rest, ""),
    };
    let (mut old, mut new) = (None, None);
    for part in ranges.split_whitespace() {
        if let Some(r) = part.strip_prefix('-') {
            old = old.or(range(r));
        } else if let Some(r) = part.strip_prefix('+') {
            new = new.or(range(r));
        }
    }
    (old.map(|r| r.0), old.map(|r| r.1), new.map(|r| r.0), new.map(|r| r.1), section.to_string())
}

fn mark_no_newline(h: &mut Hunk) {
    match h.lines.last().map(|l| l.kind) {
        Some(LineKind::Context) => {
            h.old_missing_newline = true;
            h.new_missing_newline = true;
        }
        Some(LineKind::Delete) => h.old_missing_newline = true,
        Some(LineKind::Insert) => h.new_missing_newline = true,
        None => {}
    }
}

fn body_line(l: &str) -> Option<(LineKind, &str)> {
    match l.as_bytes().first() {
        None => Some((LineKind::Context, "")),
        Some(b' ') => Some((LineKind::Context, &l[1..])),
        Some(b'-') => Some((LineKind::Delete, &l[1..])),
        Some(b'+') => Some((LineKind::Insert, &l[1..])),
        _ => None,
    }
}

/// The body read by the header's counts, if the counts fit what follows.
fn counted_body(lines: &[&str], start: usize, (mut old, mut new): (usize, usize)) -> Option<(Hunk, usize)> {
    let mut h = Hunk::default();
    let mut i = start;
    while old > 0 || new > 0 {
        let l = *lines.get(i)?;
        if l.starts_with('\\') {
            mark_no_newline(&mut h);
            i += 1;
            continue;
        }
        let (kind, text) = body_line(l)?;
        let (o, n) = match kind {
            LineKind::Context => (1, 1),
            LineKind::Delete => (1, 0),
            LineKind::Insert => (0, 1),
        };
        if old < o || new < n {
            return None;
        }
        old -= o;
        new -= n;
        h.lines.push(HunkLine { kind, text: text.to_string() });
        i += 1;
    }
    while lines.get(i).is_some_and(|l| l.starts_with('\\')) {
        mark_no_newline(&mut h);
        i += 1;
    }
    // A body line right after the counted ones means the counts are too small.
    let fits = match lines.get(i) {
        None => true,
        Some(&l) => {
            is_file_header(lines, i)
                || l.starts_with("@@")
                || l == "-- "
                || l.is_empty() && lines[i..].iter().all(|l| l.is_empty() || !l.starts_with([' ', '-', '+']))
                || !l.starts_with([' ', '-', '+'])
        }
    };
    fits.then_some((h, i))
}

/// The body read line by line up to the next header or non-diff line.
fn loose_body(lines: &[&str], start: usize) -> (Hunk, usize) {
    let mut h = Hunk::default();
    let mut i = start;
    // Lines that were empty in the input (taken as empty context, dropped if trailing).
    let mut trailing_empty = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("@@") || is_file_header(lines, i) {
            break;
        }
        if l == "-- " && lines.get(i + 1).is_none_or(|n| body_line(n).is_none() || n.is_empty()) {
            break;
        }
        if l.starts_with('\\') {
            mark_no_newline(&mut h);
            i += 1;
            continue;
        }
        let Some((kind, text)) = body_line(l) else { break };
        trailing_empty = if l.is_empty() { trailing_empty + 1 } else { 0 };
        h.lines.push(HunkLine { kind, text: text.to_string() });
        i += 1;
    }
    h.lines.truncate(h.lines.len() - trailing_empty);
    (h, i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_multi_file() {
        let d = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n a\n-b\n+c\ndiff --git a/y b/y\nnew file mode 100644\n--- /dev/null\n+++ b/y\n@@ -0,0 +1 @@\n+n\n\\ No newline at end of file\n";
        let f = parse(d).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[1].old_path, None);
        assert_eq!(f[1].hunks[0].old_start, Some(0));
        assert!(f[1].hunks[0].new_missing_newline && !f[1].hunks[0].old_missing_newline);
    }

    #[test]
    fn binary_section_kept_with_paths() {
        let d = "diff --git a/x.pyc b/x.pyc\nnew file mode 100644\nindex 0..1\nBinary files /dev/null and b/x.pyc differ\ndiff --git a/y b/y\n--- a/y\n+++ b/y\n@@ -1 +1 @@\n-a\n+b\n";
        let f = parse(d).unwrap();
        assert_eq!((f[0].old_path.as_deref(), f[0].new_path.as_deref(), f[0].hunks.len()), (None, Some("b/x.pyc"), 0));
        assert_eq!(f[1].hunks.len(), 1);
    }

    #[test]
    fn wrong_counts_and_no_numbers() {
        let f = parse("@@ -1,9 +1,1 @@\n a\n-b\n+c\n d\n@@ @@\n-x\n+y\n\n").unwrap();
        assert_eq!(f[0].hunks.len(), 2);
        assert_eq!(f[0].hunks[0].lines.len(), 4);
        assert_eq!(f[0].hunks[1].old_start, None);
        assert_eq!(f[0].hunks[1].lines.len(), 2);
    }

    #[test]
    fn deleted_line_starting_with_dashes() {
        let f = parse("--- a/x\n+++ b/x\n@@ -1,2 +1 @@\n--- not a header\n x\n").unwrap();
        assert_eq!(f[0].hunks[0].lines[0], HunkLine { kind: LineKind::Delete, text: "-- not a header".into() });
    }
}
