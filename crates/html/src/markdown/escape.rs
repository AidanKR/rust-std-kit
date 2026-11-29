//! Markdown escaping and code delimiters (turndown's `escapeMarkdown`, code and fence rules),
//! and final blank-line tidying.

/// Escapes Markdown syntax in a text node, applying turndown's replacements in order.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' | '*' | '`' | '[' | ']' | '_' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    // Start-of-string rules. After the global rules a leading `\` came from an escape, so the
    // anchored patterns below (which need `-`, `+`, `=`, `#`, `~`, `>` or a digit first) behave as in turndown.
    let b = out.as_bytes();
    let prefix_escape = match b.first() {
        Some(b'-' | b'=' | b'>') => true,
        Some(b'+') => b.get(1) == Some(&b' '),
        Some(b'#') => {
            let n = b.iter().take_while(|&&c| c == b'#').count();
            n <= 6 && b.get(n) == Some(&b' ')
        }
        Some(b'~') => out.starts_with("~~~"),
        _ => false,
    };
    if prefix_escape {
        out.insert(0, '\\');
    } else {
        let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && out[digits..].starts_with(". ") {
            out.insert(digits, '\\');
        }
    }
    out
}

/// Inline code span with a delimiter longer than any backtick run inside.
pub(crate) fn inline_code(content: &str) -> String {
    if content.is_empty() {
        return String::new();
    }
    let content = content.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let inner_spaced = content.starts_with(' ')
        && content.ends_with(' ')
        && content.len() >= 2
        && content[1..content.len() - 1].contains(|c| c != ' ');
    let extra = if content.starts_with('`') || content.ends_with('`') || inner_spaced { " " } else { "" };
    let runs = backtick_runs(&content);
    let mut delim = 1;
    while runs.contains(&delim) {
        delim += 1;
    }
    let d = "`".repeat(delim);
    format!("{d}{extra}{content}{extra}{d}")
}

fn backtick_runs(s: &str) -> Vec<usize> {
    let mut runs = Vec::new();
    let mut n = 0;
    for c in s.chars() {
        if c == '`' {
            n += 1;
        } else if n > 0 {
            runs.push(n);
            n = 0;
        }
    }
    if n > 0 {
        runs.push(n);
    }
    runs
}

/// A backtick fence longer than any fence-like run at a line start in `code`.
pub(crate) fn fence_for(code: &str) -> String {
    let mut size = 3;
    for line in code.split('\n') {
        let n = line.bytes().take_while(|&c| c == b'`').count();
        if n >= 3 && n >= size {
            size = n + 1;
        }
    }
    "`".repeat(size)
}

/// Empties whitespace-only lines and keeps at most one blank line in a row, outside code fences.
pub(crate) fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut fence: Option<String> = None;
    let mut blank = false;
    for line in s.split('\n') {
        if fence.is_none() {
            if line.trim().is_empty() {
                blank = true;
                continue;
            }
            if !out.is_empty() {
                out.push_str(if blank { "\n\n" } else { "\n" });
            }
            blank = false;
        } else {
            out.push('\n');
        }
        out.push_str(line);
        let t = line.trim();
        let ticks = t.bytes().take_while(|&b| b == b'`').count();
        match &fence {
            None if ticks >= 3 => fence = Some("`".repeat(ticks)),
            Some(f) if t == f.as_str() => fence = None,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_turndown() {
        assert_eq!(escape("1. not a list"), "1\\. not a list");
        assert_eq!(escape("* star # hash _under_ [br]"), "\\* star # hash \\_under\\_ \\[br\\]");
        assert_eq!(escape("- a"), "\\- a");
        assert_eq!(escape("## h"), "\\## h");
        assert_eq!(escape("####### h"), "####### h");
        assert_eq!(escape("+ x"), "\\+ x");
        assert_eq!(escape("> q"), "\\> q");
        assert_eq!(escape("a\\b"), "a\\\\b");
    }

    #[test]
    fn tidy_keeps_code() {
        assert_eq!(tidy("a\n   \n\n\nb\n```\nx\n  \n\n```\nc"), "a\n\nb\n```\nx\n  \n\n```\nc");
    }

    #[test]
    fn code_delimiters() {
        assert_eq!(inline_code("a`b"), "``a`b``");
        assert_eq!(inline_code("`x"), "`` `x ``");
        assert_eq!(fence_for("```\nx"), "````");
    }
}
