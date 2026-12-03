//! Pre-tokenizers: hand-written equivalents of tiktoken's split regexes.
//!
//! The regexes (from tiktoken 0.14.0 `tiktoken_ext/openai_public.py`) are
//! implemented as explicit matchers that follow the same leftmost-first,
//! greedy / possessive rules, so no regex engine is needed.

mod unicode;

pub(crate) use unicode::UNICODE_VERSION;

/// The general categories the patterns distinguish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cat {
    Lu,
    Ll,
    Lt,
    Lm,
    Lo,
    /// Mn, Mc, Me
    M,
    /// Nd, Nl, No
    N,
    Other,
}

fn cat(c: char) -> Cat {
    let cp = c as u32;
    if cp < 0x80 {
        return match c {
            'A'..='Z' => Cat::Lu,
            'a'..='z' => Cat::Ll,
            '0'..='9' => Cat::N,
            _ => Cat::Other,
        };
    }
    let r = unicode::RANGES;
    match r.binary_search_by(|&(lo, hi, _)| {
        if hi < cp {
            std::cmp::Ordering::Less
        } else if lo > cp {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) => r[i].2,
        Err(_) => Cat::Other,
    }
}

fn is_l(c: char) -> bool {
    matches!(cat(c), Cat::Lu | Cat::Ll | Cat::Lt | Cat::Lm | Cat::Lo)
}
fn is_n(c: char) -> bool {
    cat(c) == Cat::N
}
/// `\s` in the Rust regex crate is Unicode White_Space, which is what `char::is_whitespace` tests.
fn is_ws(c: char) -> bool {
    c.is_whitespace()
}
fn is_nl(c: char) -> bool {
    c == '\r' || c == '\n'
}
/// `[^\r\n\p{L}\p{N}]`
fn is_prefix(c: char) -> bool {
    !is_nl(c) && !is_l(c) && !is_n(c)
}
/// `[^\s\p{L}\p{N}]`
fn is_other(c: char) -> bool {
    !is_ws(c) && !is_l(c) && !is_n(c)
}
/// o200k `[\p{Lu}\p{Lt}\p{Lm}\p{Lo}\p{M}]`
fn is_upperish(c: char) -> bool {
    matches!(cat(c), Cat::Lu | Cat::Lt | Cat::Lm | Cat::Lo | Cat::M)
}
/// o200k `[\p{Ll}\p{Lm}\p{Lo}\p{M}]`
fn is_lowerish(c: char) -> bool {
    matches!(cat(c), Cat::Ll | Cat::Lm | Cat::Lo | Cat::M)
}

/// Case-insensitive match of one ASCII letter, with the simple case folds the
/// regex crate applies (`s` also matches U+017F LATIN SMALL LETTER LONG S).
fn ci(c: char, lower: char) -> bool {
    c.to_ascii_lowercase() == lower || (lower == 's' && c == '\u{17f}')
}

struct Text<'a> {
    s: &'a str,
    chars: Vec<char>,
    /// Byte offset of each char, plus `s.len()` at the end.
    offs: Vec<usize>,
}

impl<'a> Text<'a> {
    fn new(s: &'a str) -> Text<'a> {
        let mut chars = Vec::with_capacity(s.len());
        let mut offs = Vec::with_capacity(s.len() + 1);
        for (i, c) in s.char_indices() {
            chars.push(c);
            offs.push(i);
        }
        offs.push(s.len());
        Text { s, chars, offs }
    }

    fn len(&self) -> usize {
        self.chars.len()
    }

    fn at(&self, i: usize) -> Option<char> {
        self.chars.get(i).copied()
    }

    /// End of the run of chars matching `f` starting at `i`.
    fn run(&self, i: usize, f: impl Fn(char) -> bool) -> usize {
        let mut j = i;
        while self.at(j).is_some_and(&f) {
            j += 1;
        }
        j
    }

    /// End of the run of at most `max` chars matching `f` starting at `i`
    /// (does not look further, so `\p{N}{1,3}` stays linear on long digit runs).
    fn run_max(&self, i: usize, max: usize, f: impl Fn(char) -> bool) -> usize {
        let mut j = i;
        while j - i < max && self.at(j).is_some_and(&f) {
            j += 1;
        }
        j
    }

    /// Splits with `matcher`, which returns the end (exclusive) of the match at `i`.
    fn split(self, matcher: impl Fn(&Text<'_>, usize) -> Option<usize>) -> Vec<&'a str> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.len() {
            let end = matcher(&self, i).filter(|&e| e > i).unwrap_or(i + 1);
            out.push(&self.s[self.offs[i]..self.offs[end]]);
            i = end;
        }
        out
    }
}

/// o200k `(?i:'s|'t|'re|'ve|'m|'ll|'d)?` — returns chars consumed.
fn contraction_o200k(t: &Text<'_>, i: usize) -> usize {
    if t.at(i) != Some('\'') {
        return 0;
    }
    let is = |k: usize, l: char| t.at(i + k).is_some_and(|c| ci(c, l));
    for word in ["s", "t", "re", "ve", "m", "ll", "d"] {
        if word.chars().enumerate().all(|(k, l)| is(k + 1, l)) {
            return 1 + word.len();
        }
    }
    0
}

/// `\s*[\r\n]+` / `\s*[\r\n]`: greedy whitespace, backing off to just after the last line break.
fn ws_then_newline(t: &Text<'_>, i: usize) -> Option<usize> {
    let w = t.run(i, is_ws);
    (i..w).rev().find(|&k| t.at(k).is_some_and(is_nl)).map(|k| k + 1)
}

/// `\s+(?!\S)`
fn ws_not_before_nonspace(t: &Text<'_>, i: usize) -> Option<usize> {
    let w = t.run(i, is_ws);
    if w == i {
        None
    } else if w == t.len() {
        Some(w)
    } else if w - i >= 2 {
        Some(w - 1)
    } else {
        None
    }
}

/// o200k: `P? U* L+ C?` (first alternative), with backtracking on the optional prefix and `U*`.
fn o200k_word_lower(t: &Text<'_>, i: usize) -> Option<usize> {
    let starts: &[usize] = if t.at(i).is_some_and(is_prefix) { &[1, 0] } else { &[0] };
    for &pre in starts {
        let p = i + pre;
        let u = t.run(p, is_upperish);
        // greedy U*: the largest k <= u where L+ can start
        let k = if t.at(u).is_some_and(is_lowerish) {
            Some(u)
        } else {
            (p..u).rev().find(|&k| t.at(k).is_some_and(is_lowerish))
        };
        if let Some(k) = k {
            let l = t.run(k, is_lowerish);
            return Some(l + contraction_o200k(t, l));
        }
    }
    None
}

/// o200k: `P? U+ L* C?` (second alternative).
fn o200k_word_upper(t: &Text<'_>, i: usize) -> Option<usize> {
    let starts: &[usize] = if t.at(i).is_some_and(is_prefix) { &[1, 0] } else { &[0] };
    for &pre in starts {
        let p = i + pre;
        let u = t.run(p, is_upperish);
        if u > p {
            let l = t.run(u, is_lowerish);
            return Some(l + contraction_o200k(t, l));
        }
    }
    None
}

/// ` ?[^\s\p{L}\p{N}]+` then a tail run of `tail` chars.
fn punct(t: &Text<'_>, i: usize, tail: fn(char) -> bool) -> Option<usize> {
    let p = if t.at(i) == Some(' ') && t.at(i + 1).is_some_and(is_other) { i + 1 } else { i };
    let o = t.run(p, is_other);
    (o > p).then(|| t.run(o, tail))
}

fn o200k_match(t: &Text<'_>, i: usize) -> Option<usize> {
    o200k_word_lower(t, i)
        .or_else(|| o200k_word_upper(t, i))
        .or_else(|| {
            let n = t.run_max(i, 3, is_n);
            (n > i).then_some(n)
        })
        .or_else(|| punct(t, i, |c| is_nl(c) || c == '/'))
        .or_else(|| ws_then_newline(t, i))
        .or_else(|| ws_not_before_nonspace(t, i))
        .or_else(|| {
            let w = t.run(i, is_ws);
            (w > i).then_some(w)
        })
}

fn cl100k_match(t: &Text<'_>, i: usize) -> Option<usize> {
    // '(?i:[sdmt]|ll|ve|re)
    if t.at(i) == Some('\'') {
        let is = |k: usize, l: char| t.at(i + k).is_some_and(|c| ci(c, l));
        if ['s', 'd', 'm', 't'].iter().any(|&l| is(1, l)) {
            return Some(i + 2);
        }
        if ["ll", "ve", "re"].iter().any(|w| w.chars().enumerate().all(|(k, l)| is(k + 1, l))) {
            return Some(i + 3);
        }
    }
    // [^\r\n\p{L}\p{N}]?+\p{L}++  (possessive: a taken prefix is never given back)
    let p = if t.at(i).is_some_and(is_prefix) { i + 1 } else { i };
    let l = t.run(p, is_l);
    if l > p {
        return Some(l);
    }
    // \p{N}{1,3}+
    let n = t.run_max(i, 3, is_n);
    if n > i {
        return Some(n);
    }
    // ' ?[^\s\p{L}\p{N}]++[\r\n]*+'
    if let Some(e) = punct(t, i, is_nl) {
        return Some(e);
    }
    // \s++$
    let w = t.run(i, is_ws);
    if w > i && w == t.len() {
        return Some(w);
    }
    // \s*[\r\n] | \s+(?!\S) | \s
    ws_then_newline(t, i).or_else(|| ws_not_before_nonspace(t, i)).or_else(|| (w > i).then_some(i + 1))
}

/// Qwen2/Qwen2.5/Qwen3 `Split` regex (Oniguruma in HF tokenizers):
/// `(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+`
pub(crate) const QWEN_PATTERN: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";

fn qwen_match(t: &Text<'_>, i: usize) -> Option<usize> {
    let c = contraction_o200k(t, i);
    if c > 0 {
        return Some(i + c);
    }
    // [^\r\n\p{L}\p{N}]?\p{L}+ : a prefix that is not a letter cannot start \p{L}+ either,
    // so backtracking over the optional prefix never finds another match
    let p = if t.at(i).is_some_and(is_prefix) { i + 1 } else { i };
    let l = t.run(p, is_l);
    if l > p {
        return Some(l);
    }
    if t.at(i).is_some_and(is_n) {
        return Some(i + 1);
    }
    punct(t, i, is_nl).or_else(|| ws_then_newline(t, i)).or_else(|| ws_not_before_nonspace(t, i)).or_else(|| {
        let w = t.run(i, is_ws);
        (w > i).then_some(w)
    })
}

/// Pre-tokenizer pieces for the Qwen split pattern.
pub(crate) fn split_qwen(s: &str) -> Vec<&str> {
    Text::new(s).split(qwen_match)
}

/// Pre-tokenizer pieces for o200k_base.
pub(crate) fn split_o200k(s: &str) -> Vec<&str> {
    Text::new(s).split(o200k_match)
}

/// Pre-tokenizer pieces for cl100k_base.
pub(crate) fn split_cl100k(s: &str) -> Vec<&str> {
    Text::new(s).split(cl100k_match)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories() {
        assert_eq!(cat('A'), Cat::Lu);
        assert_eq!(cat('é'), Cat::Ll);
        assert_eq!(cat('한'), Cat::Lo);
        assert_eq!(cat('\u{301}'), Cat::M);
        assert_eq!(cat('٣'), Cat::N);
        assert_eq!(cat('😀'), Cat::Other);
    }

    #[test]
    fn known_splits() {
        assert_eq!(split_cl100k("Hello world's  end\n\n x"), ["Hello", " world", "'s", " ", " end", "\n\n", " x"]);
        assert_eq!(split_o200k("Hello world's  end\n\n x"), ["Hello", " world's", " ", " end", "\n\n", " x"]);
        assert_eq!(split_cl100k("12345"), ["123", "45"]);
        assert_eq!(split_o200k("camelCase"), ["camel", "Case"]);
    }
}
