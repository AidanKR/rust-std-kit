//! Scalar, tag and directive scanning (the parts of the scanner that read text).

use crate::error::{Error, Result};
use crate::scanner::{is_blank, is_blankz, is_break, is_breakz, is_flow_ind, Scanner};

mod tag;

/// Folds a line break run: one break becomes a space, more keep all but the first.
fn fold(out: &mut String, trailing: &mut String) {
    if trailing.is_empty() {
        out.push(' ');
    } else {
        out.push_str(trailing);
        trailing.clear();
    }
}

impl Scanner {
    pub(crate) fn scan_plain(&mut self) -> Result<String> {
        let indent = self.indent + 1;
        let mut s = String::new();
        let mut ws = String::new();
        let mut trailing = String::new();
        let mut leading_blanks = false;
        loop {
            if self.doc_indicator("---") || self.doc_indicator("...") || self.ch() == '#' {
                break;
            }
            while !is_blankz(self.ch()) {
                let (c, n) = (self.ch(), self.at(1));
                if c == ':' && (is_blankz(n) || (self.flow_level > 0 && is_flow_ind(n))) {
                    break;
                }
                if self.flow_level > 0 && is_flow_ind(c) {
                    break;
                }
                if leading_blanks {
                    fold(&mut s, &mut trailing);
                    leading_blanks = false;
                } else {
                    s.push_str(&ws);
                }
                ws.clear();
                s.push(c);
                self.advance();
            }
            if !is_blank(self.ch()) && !is_break(self.ch()) {
                break;
            }
            while is_blank(self.ch()) || is_break(self.ch()) {
                if is_blank(self.ch()) {
                    if !leading_blanks {
                        ws.push(self.ch());
                    }
                    self.advance();
                } else {
                    self.read_break();
                    if leading_blanks {
                        trailing.push('\n');
                    } else {
                        ws.clear();
                        leading_blanks = true;
                    }
                }
            }
            if self.flow_level == 0 && leading_blanks && self.line_indent_spaces() < indent {
                break;
            }
        }
        if leading_blanks {
            self.simple_key_allowed = true;
        }
        Ok(s)
    }

    pub(crate) fn scan_quoted(&mut self, single: bool) -> Result<String> {
        let quote = if single { '\'' } else { '"' };
        let start = self.mark;
        self.advance();
        let mut s = String::new();
        let mut ws = String::new();
        let mut trailing = String::new();
        loop {
            if self.doc_indicator("---") || self.doc_indicator("...") {
                return self.err("found unexpected document indicator while scanning a quoted scalar");
            }
            if self.eof() {
                return Err(Error::new("found unexpected end of stream while scanning a quoted scalar", start));
            }
            let mut leading_blanks = false;
            let mut escaped_break = false;
            while !is_blankz(self.ch()) {
                let c = self.ch();
                if single && c == '\'' && self.at(1) == '\'' {
                    s.push('\'');
                    self.advance();
                    self.advance();
                } else if c == quote {
                    break;
                } else if !single && c == '\\' && is_break(self.at(1)) {
                    self.advance();
                    self.read_break();
                    leading_blanks = true;
                    escaped_break = true;
                    break;
                } else if !single && c == '\\' {
                    self.escape(&mut s)?;
                } else {
                    s.push(c);
                    self.advance();
                }
            }
            if self.ch() == quote {
                break;
            }
            while is_blank(self.ch()) || is_break(self.ch()) {
                if is_blank(self.ch()) {
                    if !leading_blanks {
                        ws.push(self.ch());
                    }
                    self.advance();
                } else {
                    self.read_break();
                    if leading_blanks {
                        trailing.push('\n');
                    } else {
                        ws.clear();
                        leading_blanks = true;
                    }
                }
            }
            if leading_blanks && self.flow_level == 0 && self.line_indent_spaces() <= self.indent && !self.eof() {
                return self.err("invalid indentation in quoted scalar");
            }
            if leading_blanks {
                if escaped_break {
                    s.push_str(&trailing);
                    trailing.clear();
                } else {
                    fold(&mut s, &mut trailing);
                }
            } else {
                s.push_str(&ws);
            }
            ws.clear();
        }
        self.advance();
        Ok(s)
    }

    fn escape(&mut self, s: &mut String) -> Result<()> {
        let m = self.mark;
        self.advance();
        let simple = match self.ch() {
            '0' => Some('\0'),
            'a' => Some('\u{7}'),
            'b' => Some('\u{8}'),
            't' | '\t' => Some('\t'),
            'n' => Some('\n'),
            'v' => Some('\u{b}'),
            'f' => Some('\u{c}'),
            'r' => Some('\r'),
            'e' => Some('\u{1b}'),
            ' ' => Some(' '),
            '"' => Some('"'),
            '/' => Some('/'),
            '\\' => Some('\\'),
            'N' => Some('\u{85}'),
            '_' => Some('\u{a0}'),
            'L' => Some('\u{2028}'),
            'P' => Some('\u{2029}'),
            _ => None,
        };
        if let Some(c) = simple {
            s.push(c);
            self.advance();
            return Ok(());
        }
        let len = match self.ch() {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => return Err(Error::new("found unknown escape character", m)),
        };
        self.advance();
        let mut v: u32 = 0;
        for _ in 0..len {
            let d = self.ch().to_digit(16).ok_or_else(|| Error::new("did not find expected hexadecimal digit", self.mark))?;
            v = v * 16 + d;
            self.advance();
        }
        let c = char::from_u32(v).ok_or_else(|| Error::new("invalid Unicode escape", m))?;
        s.push(c);
        Ok(())
    }

    pub(crate) fn scan_block_scalar(&mut self, literal: bool) -> Result<String> {
        self.advance();
        let mut chomp = 0i8;
        let mut increment = 0isize;
        let indicator = |c: char| match c {
            '+' => Some(1),
            '-' => Some(-1),
            _ => None,
        };
        for _ in 0..2 {
            let c = self.ch();
            if let Some(ch) = indicator(c).filter(|_| chomp == 0) {
                chomp = ch;
            } else if let Some(d) = c.to_digit(10).filter(|_| increment == 0) {
                if d == 0 {
                    return self.err("found an indentation indicator equal to 0");
                }
                increment = d as isize;
            } else {
                break;
            }
            self.advance();
        }
        let mut had_blank = false;
        while is_blank(self.ch()) {
            had_blank = true;
            self.advance();
        }
        if self.ch() == '#' {
            if !had_blank {
                return self.err("comments must be separated from other tokens by whitespace");
            }
            while !is_breakz(self.ch()) {
                self.advance();
            }
        }
        if !is_breakz(self.ch()) {
            return self.err("did not find expected comment or line break");
        }
        if is_break(self.ch()) {
            self.read_break();
        }
        let mut indent = (increment > 0).then(|| self.indent.max(0) + increment);
        let mut s = String::new();
        let mut leading_break = false;
        let mut trailing = String::new();
        self.block_breaks(&mut indent, &mut trailing)?;
        let mut leading_blank = false;
        let indent = indent.expect("block_breaks sets the indentation");
        while self.col() == indent && !self.eof() && !self.doc_indicator("---") && !self.doc_indicator("...") {
            let trailing_blank = is_blank(self.ch());
            if !literal && leading_break && !leading_blank && !trailing_blank {
                if trailing.is_empty() {
                    s.push(' ');
                }
            } else if leading_break {
                s.push('\n');
            }
            s.push_str(&trailing);
            trailing.clear();
            leading_blank = is_blank(self.ch());
            let line_start = s.len();
            while !is_breakz(self.ch()) {
                s.push(self.ch());
                self.advance();
            }
            if self.eof() {
                // A final line of only spaces counts as terminated by the end of input.
                leading_break = s[line_start..].chars().all(|c| c == ' ');
                break;
            }
            self.read_break();
            leading_break = true;
            self.block_breaks(&mut Some(indent), &mut trailing)?;
        }
        if chomp != -1 && leading_break {
            s.push('\n');
        }
        if chomp == 1 {
            s.push_str(&trailing);
        }
        Ok(s)
    }

    fn block_breaks(&mut self, indent: &mut Option<isize>, breaks: &mut String) -> Result<()> {
        let mut max_blank: isize = 0;
        loop {
            while indent.is_none_or(|n| self.col() < n) && self.ch() == ' ' {
                self.advance();
            }
            if self.ch() == '\t' && self.col() < indent.unwrap_or(self.indent + 1) {
                return self.err("found a tab character where an indentation space is expected");
            }
            if self.eof() && self.mark.col > 0 && self.buf[self.mark.index - 1] == ' ' {
                // A trailing spaces-only line at end of input acts as an empty line.
                max_blank = max_blank.max(self.col());
                breaks.push('\n');
                break;
            }
            if !is_break(self.ch()) {
                break;
            }
            max_blank = max_blank.max(self.col());
            self.read_break();
            breaks.push('\n');
        }
        if indent.is_none() {
            let content = if self.eof() { 0 } else { self.col() };
            if !self.eof() && !is_blank(self.ch()) && max_blank > content && content > self.indent {
                return self.err("leading empty line has more spaces than the first content line");
            }
            *indent = Some(content.max(max_blank).max(self.indent + 1));
        }
        Ok(())
    }
}
