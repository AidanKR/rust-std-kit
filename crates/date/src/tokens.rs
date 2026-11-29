//! Words (lower-cased), digit runs and single symbols, with byte offsets.

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum K {
    Word(String),
    Num(String),
    Sym(char),
}

#[derive(Debug, Clone)]
pub(crate) struct Tok {
    pub(crate) k: K,
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// Whitespace right before this token.
    pub(crate) gap: bool,
}

pub(crate) fn tokenize(s: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut gap = false;
    let mut it = s.char_indices().peekable();
    while let Some(&(i, c)) = it.peek() {
        if c.is_whitespace() {
            gap = true;
            it.next();
            continue;
        }
        let (k, end) = if c.is_ascii_digit() {
            let mut e = i;
            while let Some(&(j, d)) = it.peek().filter(|(_, d)| d.is_ascii_digit()) {
                e = j + d.len_utf8();
                it.next();
            }
            (K::Num(s[i..e].to_string()), e)
        } else if c.is_alphabetic() {
            // letters, with an apostrophe only between letters ("o'clock", not "days'")
            let mut e = i;
            while let Some(&(j, d)) = it.peek() {
                let inner_quote = d == '\'' && s[j + 1..].starts_with(char::is_alphabetic);
                if !(d.is_alphabetic() || inner_quote) {
                    break;
                }
                e = j + d.len_utf8();
                it.next();
            }
            (K::Word(s[i..e].to_lowercase()), e)
        } else {
            it.next();
            (K::Sym(c), i + c.len_utf8())
        };
        out.push(Tok { k, start: i, end, gap });
        gap = false;
    }
    out
}

