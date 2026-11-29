//! Scanner: chars → tokens. Structure follows libyaml, with YAML 1.2 rules
//! (adjacent `:` after JSON-like keys in flow, tab checks, single-line implicit keys).

use std::collections::VecDeque;

use crate::error::{Error, Mark, Result};
use crate::event::ScalarStyle;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    StreamStart,
    StreamEnd,
    VersionDirective(u32, u32),
    TagDirective(String, String),
    ReservedDirective,
    DocumentStart,
    DocumentEnd,
    BlockSequenceStart,
    BlockMappingStart,
    BlockEnd,
    FlowSequenceStart,
    FlowSequenceEnd,
    FlowMappingStart,
    FlowMappingEnd,
    BlockEntry,
    FlowEntry,
    Key,
    Value,
    Alias(String),
    Anchor(String),
    Tag(String, String),
    Scalar(ScalarStyle, String),
}

#[derive(Debug, Clone)]
pub(crate) struct Token {
    pub mark: Mark,
    pub tok: Tok,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SimpleKey {
    pub(crate) possible: bool,
    pub(crate) tab_before: bool,
    pub(crate) required: bool,
    pub(crate) token_number: usize,
    pub(crate) mark: Mark,
}

/// Maximum nesting of collections (flow levels plus block indentation levels).
/// Bounds per-token work and stack use on hostile input.
pub(crate) const MAX_DEPTH: usize = 512;

pub(crate) fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}
pub(crate) fn is_break(c: char) -> bool {
    c == '\n' || c == '\r'
}
pub(crate) fn is_breakz(c: char) -> bool {
    is_break(c) || c == '\0'
}
pub(crate) fn is_blankz(c: char) -> bool {
    is_blank(c) || is_breakz(c)
}
pub(crate) fn is_flow_ind(c: char) -> bool {
    matches!(c, ',' | '[' | ']' | '{' | '}')
}

pub(crate) struct Scanner {
    pub(crate) buf: Vec<char>,
    pub(crate) mark: Mark,
    pub(crate) tokens: VecDeque<Token>,
    pub(crate) tokens_parsed: usize,
    stream_start_produced: bool,
    pub(crate) stream_end_produced: bool,
    pub(crate) indent: isize,
    pub(crate) indents: Vec<isize>,
    pub(crate) simple_key_allowed: bool,
    pub(crate) simple_keys: Vec<SimpleKey>,
    pub(crate) flow_level: usize,
    /// Last token was a JSON-like node (quoted scalar, flow collection end):
    /// in flow context a following `:` is a value indicator even without a space.
    pub(crate) after_json_node: bool,
    /// One entry per open flow collection: true for a mapping.
    pub(crate) flow_is_map: Vec<bool>,
    /// Start line of the last appended token if it was a node (scalar/alias/flow end).
    pub(crate) last_node_line: Option<usize>,
    /// The whitespace right before the current token (same line) contained a tab.
    pub(crate) tab_before: bool,
    /// Index where the current line starts.
    line_begin: usize,
    /// A non-blank char was consumed on the current line.
    nonblank_on_line: bool,
}

impl Scanner {
    pub(crate) fn new(input: &str) -> Result<Scanner> {
        let input = input.strip_prefix('\u{feff}').unwrap_or(input);
        let buf: Vec<char> = input.chars().collect();
        if let Some(i) = buf.iter().position(|&c| c == '\0') {
            let line = buf[..i].iter().filter(|&&c| c == '\n').count();
            return Err(Error::new("NUL character is not allowed", Mark { index: i, line, col: 0 }));
        }
        Ok(Scanner {
            buf,
            mark: Mark::default(),
            tokens: VecDeque::new(),
            tokens_parsed: 0,
            stream_start_produced: false,
            stream_end_produced: false,
            indent: -1,
            indents: Vec::new(),
            simple_key_allowed: false,
            simple_keys: Vec::new(),
            flow_level: 0,
            after_json_node: false,
            flow_is_map: Vec::new(),
            tab_before: false,
            line_begin: 0,
            nonblank_on_line: false,
            last_node_line: None,
        })
    }

    pub(crate) fn err<T>(&self, msg: &str) -> Result<T> {
        Err(Error::new(msg, self.mark))
    }

    pub(crate) fn at(&self, n: usize) -> char {
        self.buf.get(self.mark.index + n).copied().unwrap_or('\0')
    }

    pub(crate) fn ch(&self) -> char {
        self.at(0)
    }

    pub(crate) fn eof(&self) -> bool {
        self.mark.index >= self.buf.len()
    }

    pub(crate) fn advance(&mut self) {
        let c = self.ch();
        self.mark.index += 1;
        if c == '\n' || (c == '\r' && self.ch() != '\n') {
            self.mark.line += 1;
            self.mark.col = 0;
            self.line_begin = self.mark.index;
            self.nonblank_on_line = false;
        } else {
            self.mark.col += 1;
            self.nonblank_on_line |= !is_blank(c) && c != '\r';
        }
    }

    /// Consumes one line break (`\r\n`, `\r` or `\n`).
    pub(crate) fn read_break(&mut self) {
        if self.ch() == '\r' && self.at(1) == '\n' {
            self.advance();
        }
        self.advance();
    }

    pub(crate) fn col(&self) -> isize {
        self.mark.col as isize
    }

    /// True if only blanks precede the current position on its line.
    pub(crate) fn line_start(&self) -> bool {
        !self.nonblank_on_line
    }

    /// Number of spaces (not tabs) at the start of the current line.
    pub(crate) fn line_indent_spaces(&self) -> isize {
        self.buf[self.line_begin..].iter().take_while(|&&c| c == ' ').count() as isize
    }

    pub(crate) fn doc_indicator(&self, marker: &str) -> bool {
        self.mark.col == 0 && marker.chars().enumerate().all(|(i, c)| self.at(i) == c) && is_blankz(self.at(3))
    }

    pub(crate) fn peek(&mut self) -> Result<&Token> {
        self.fetch_more()?;
        match self.tokens.front() {
            Some(t) => Ok(t),
            None => self.err("unexpected end of token stream"),
        }
    }

    pub(crate) fn next(&mut self) -> Result<Token> {
        self.fetch_more()?;
        let t = match self.tokens.pop_front() {
            Some(t) => t,
            None => return self.err("unexpected end of token stream"),
        };
        self.tokens_parsed += 1;
        Ok(t)
    }

    fn fetch_more(&mut self) -> Result<()> {
        loop {
            let mut need = self.tokens.is_empty();
            if !need {
                self.stale_simple_keys()?;
                let parsed = self.tokens_parsed;
                need = self.simple_keys.iter().any(|k| k.possible && k.token_number == parsed);
            }
            if !need || self.stream_end_produced {
                return Ok(());
            }
            self.fetch_next()?;
        }
    }

    pub(crate) fn push(&mut self, tok: Tok, mark: Mark) {
        let is_node = matches!(
            tok,
            Tok::Scalar(..) | Tok::Alias(_) | Tok::FlowSequenceEnd | Tok::FlowMappingEnd
        );
        self.last_node_line = is_node.then_some(mark.line);
        self.after_json_node = matches!(
            tok,
            Tok::Scalar(ScalarStyle::SingleQuoted | ScalarStyle::DoubleQuoted, _)
                | Tok::FlowSequenceEnd
                | Tok::FlowMappingEnd
        );
        self.tokens.push_back(Token { mark, tok });
    }

    pub(crate) fn fetch_next(&mut self) -> Result<()> {
        if !self.stream_start_produced {
            self.stream_start_produced = true;
            self.simple_key_allowed = true;
            self.simple_keys.push(SimpleKey::default());
            self.push(Tok::StreamStart, self.mark);
            return Ok(());
        }
        self.scan_to_next_token()?;
        self.stale_simple_keys()?;
        self.unroll_indent(self.col());
        if self.eof() {
            return self.fetch_stream_end();
        }
        if self.flow_level > 0 && self.indent >= 0 && self.line_start() && self.line_indent_spaces() <= self.indent {
            return self.err("invalid indentation in flow collection");
        }
        let c = self.ch();
        let n = self.at(1);
        if self.mark.col == 0 {
            if c == '%' && self.flow_level == 0 {
                return self.fetch_directive();
            }
            if self.flow_level > 0 && (self.doc_indicator("---") || self.doc_indicator("...")) {
                return self.err("document marker inside a flow collection");
            }
            if self.doc_indicator("---") {
                return self.fetch_document_indicator(Tok::DocumentStart);
            }
            if self.doc_indicator("...") {
                return self.fetch_document_indicator(Tok::DocumentEnd);
            }
        }
        match c {
            '[' => self.fetch_flow_start(Tok::FlowSequenceStart),
            '{' => self.fetch_flow_start(Tok::FlowMappingStart),
            ']' => self.fetch_flow_end(Tok::FlowSequenceEnd),
            '}' => self.fetch_flow_end(Tok::FlowMappingEnd),
            ',' => self.fetch_flow_entry(),
            '-' if is_blankz(n) => self.fetch_block_entry(),
            '?' if is_blankz(n) || (self.flow_level > 0 && is_flow_ind(n)) => self.fetch_key(),
            ':' if self.is_value_indicator() => self.fetch_value(),
            '*' => self.fetch_anchor(true),
            '&' => self.fetch_anchor(false),
            '!' => self.fetch_tag(),
            '|' | '>' if self.flow_level == 0 => self.fetch_block_scalar(c == '|'),
            '\'' | '"' => self.fetch_flow_scalar(c == '\''),
            _ if self.can_start_plain() => self.fetch_plain_scalar(),
            _ => self.err(&format!("found character {c:?} that cannot start any token")),
        }
    }

    pub(crate) fn is_value_indicator(&self) -> bool {
        let n = self.at(1);
        is_blankz(n)
            || (self.flow_level > 0 && (is_flow_ind(n) || self.after_json_node))
    }

    pub(crate) fn can_start_plain(&self) -> bool {
        let (c, n) = (self.ch(), self.at(1));
        match c {
            _ if is_blankz(c) => false,
            '-' | '?' | ':' => !is_blankz(n) && !(self.flow_level > 0 && is_flow_ind(n)),
            ',' | '[' | ']' | '{' | '}' | '#' | '&' | '*' | '!' | '|' | '>' | '\'' | '"' | '%' | '@'
            | '`' => false,
            _ => true,
        }
    }

    pub(crate) fn scan_to_next_token(&mut self) -> Result<()> {
        loop {
            let mut saw_tab = false;
            while is_blank(self.ch()) {
                saw_tab |= self.ch() == '\t';
                self.advance();
            }
            if self.ch() == '#' {
                if self.mark.index > 0 && !is_blankz(self.buf[self.mark.index - 1]) {
                    return self.err("comments must be separated from other tokens by whitespace");
                }
                while !is_breakz(self.ch()) {
                    self.advance();
                }
            }
            if is_break(self.ch()) {
                self.read_break();
                if self.flow_level == 0 {
                    self.simple_key_allowed = true;
                }
                continue;
            }
            self.tab_before = saw_tab;
            return Ok(());
        }
    }

    pub(crate) fn stale_simple_keys(&mut self) -> Result<()> {
        let mark = self.mark;
        for (level, k) in self.simple_keys.iter_mut().enumerate() {
            // Keys inside a flow mapping may span lines; elsewhere implicit keys are single-line.
            let in_flow_map = level > 0 && self.flow_is_map.get(level - 1) == Some(&true);
            if k.possible && !in_flow_map && (k.mark.line < mark.line || k.mark.index + 1024 < mark.index) {
                if k.required {
                    return Err(Error::new("could not find expected ':'", k.mark));
                }
                k.possible = false;
            }
        }
        Ok(())
    }

    pub(crate) fn save_simple_key(&mut self) -> Result<()> {
        let required = self.flow_level == 0 && self.indent == self.col();
        if self.simple_key_allowed {
            self.remove_simple_key()?;
            let token_number = self.tokens_parsed + self.tokens.len();
            let mark = self.mark;
            let tab_before = self.tab_before;
            *self.simple_keys.last_mut().expect("key stack never empty") =
                SimpleKey { possible: true, tab_before, required, token_number, mark };
        }
        Ok(())
    }

    pub(crate) fn remove_simple_key(&mut self) -> Result<()> {
        let k = self.simple_keys.last_mut().expect("key stack never empty");
        if k.possible && k.required {
            return Err(Error::new("could not find expected ':'", k.mark));
        }
        k.possible = false;
        Ok(())
    }

    pub(crate) fn roll_indent(&mut self, col: isize, at: Option<usize>, tok: Tok, mark: Mark, tab: bool) -> Result<()> {
        if self.flow_level > 0 || self.indent >= col {
            return Ok(());
        }
        if tab {
            return Err(Error::new("tabs must not be used to indent a block collection", mark));
        }
        if self.indents.len() + self.flow_level >= MAX_DEPTH {
            return Err(Error::new("collections are nested too deeply", mark));
        }
        self.indents.push(self.indent);
        self.indent = col;
        let t = Token { mark, tok };
        match at {
            Some(i) => self.tokens.insert(i, t),
            None => self.tokens.push_back(t),
        }
        Ok(())
    }

    pub(crate) fn unroll_indent(&mut self, col: isize) {
        if self.flow_level > 0 {
            return;
        }
        while self.indent > col {
            self.push(Tok::BlockEnd, self.mark);
            self.indent = self.indents.pop().unwrap_or(-1);
        }
    }
}
