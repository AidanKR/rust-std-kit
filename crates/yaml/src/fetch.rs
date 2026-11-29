//! Token fetchers: one method per indicator, updating indentation and simple-key state.

use crate::error::Result;
use crate::event::ScalarStyle;
use crate::scanner::{is_blank, is_blankz, is_breakz, is_flow_ind, Scanner, SimpleKey, Tok, Token, MAX_DEPTH};

impl Scanner {
    pub(crate) fn fetch_stream_end(&mut self) -> Result<()> {
        if self.flow_level > 0 {
            return self.err("unexpected end of stream inside a flow collection");
        }
        self.unroll_indent(-1);
        self.remove_simple_key()?;
        self.simple_key_allowed = false;
        self.stream_end_produced = true;
        self.push(Tok::StreamEnd, self.mark);
        Ok(())
    }

    pub(crate) fn fetch_document_indicator(&mut self, tok: Tok) -> Result<()> {
        self.unroll_indent(-1);
        self.remove_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        for _ in 0..3 {
            self.advance();
        }
        if tok == Tok::DocumentEnd {
            while is_blank(self.ch()) {
                self.advance();
            }
            if !is_breakz(self.ch()) && !(self.ch() == '#' && is_blank(self.buf[self.mark.index - 1])) {
                return self.err("invalid content after document end marker");
            }
        }
        self.push(tok, m);
        Ok(())
    }

    pub(crate) fn fetch_flow_start(&mut self, tok: Tok) -> Result<()> {
        if self.flow_level + self.indents.len() >= MAX_DEPTH {
            return self.err("collections are nested too deeply");
        }
        self.save_simple_key()?;
        self.simple_keys.push(SimpleKey::default());
        self.flow_is_map.push(tok == Tok::FlowMappingStart);
        self.flow_level += 1;
        self.simple_key_allowed = true;
        let m = self.mark;
        self.advance();
        self.push(tok, m);
        Ok(())
    }

    pub(crate) fn fetch_flow_end(&mut self, tok: Tok) -> Result<()> {
        self.remove_simple_key()?;
        if self.flow_level > 0 {
            self.flow_level -= 1;
            self.simple_keys.pop();
            self.flow_is_map.pop();
        }
        self.simple_key_allowed = false;
        let m = self.mark;
        self.advance();
        self.push(tok, m);
        Ok(())
    }

    pub(crate) fn fetch_flow_entry(&mut self) -> Result<()> {
        self.remove_simple_key()?;
        self.simple_key_allowed = true;
        let m = self.mark;
        self.advance();
        self.push(Tok::FlowEntry, m);
        Ok(())
    }

    pub(crate) fn fetch_block_entry(&mut self) -> Result<()> {
        if self.flow_level > 0 {
            return self.err("block sequence entries are not allowed in a flow collection");
        }
        if !self.simple_key_allowed {
            return self.err("block sequence entries are not allowed in this context");
        }
        self.roll_indent(self.col(), None, Tok::BlockSequenceStart, self.mark, self.tab_before)?;
        self.remove_simple_key()?;
        self.simple_key_allowed = true;
        let m = self.mark;
        self.advance();
        self.push(Tok::BlockEntry, m);
        Ok(())
    }

    pub(crate) fn fetch_key(&mut self) -> Result<()> {
        if self.flow_level == 0 {
            if !self.simple_key_allowed {
                return self.err("mapping keys are not allowed in this context");
            }
            self.roll_indent(self.col(), None, Tok::BlockMappingStart, self.mark, self.tab_before)?;
        }
        self.remove_simple_key()?;
        self.simple_key_allowed = self.flow_level == 0;
        let m = self.mark;
        self.advance();
        self.push(Tok::Key, m);
        Ok(())
    }

    pub(crate) fn fetch_value(&mut self) -> Result<()> {
        let k = *self.simple_keys.last().expect("key stack never empty");
        if k.possible {
            let pos = k.token_number - self.tokens_parsed;
            self.tokens.insert(pos, Token { mark: k.mark, tok: Tok::Key });
            self.roll_indent(k.mark.col as isize, Some(pos), Tok::BlockMappingStart, k.mark, k.tab_before)?;
            self.simple_keys.last_mut().expect("key stack never empty").possible = false;
            self.simple_key_allowed = false;
        } else {
            if self.flow_level == 0 {
                if !self.simple_key_allowed {
                    return self.err("mapping values are not allowed in this context");
                }
                if self.last_node_line.is_some_and(|l| l < self.mark.line) && !self.line_start() {
                    return self.err("implicit keys must be on a single line");
                }
                self.roll_indent(self.col(), None, Tok::BlockMappingStart, self.mark, self.tab_before)?;
            }
            self.simple_key_allowed = self.flow_level == 0;
        }
        let m = self.mark;
        self.advance();
        self.push(Tok::Value, m);
        Ok(())
    }

    pub(crate) fn fetch_anchor(&mut self, alias: bool) -> Result<()> {
        self.save_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        self.advance();
        let mut name = String::new();
        while !is_blankz(self.ch()) && !is_flow_ind(self.ch()) {
            name.push(self.ch());
            self.advance();
        }
        if name.is_empty() {
            return self.err("did not find expected anchor or alias name");
        }
        if alias {
            self.push(Tok::Alias(name), m);
        } else {
            self.push(Tok::Anchor(name), m);
        }
        Ok(())
    }

    pub(crate) fn fetch_tag(&mut self) -> Result<()> {
        self.save_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        let (handle, suffix) = self.scan_tag()?;
        self.push(Tok::Tag(handle, suffix), m);
        Ok(())
    }

    pub(crate) fn fetch_block_scalar(&mut self, literal: bool) -> Result<()> {
        self.remove_simple_key()?;
        self.simple_key_allowed = true;
        let m = self.mark;
        let value = self.scan_block_scalar(literal)?;
        let style = if literal { ScalarStyle::Literal } else { ScalarStyle::Folded };
        self.push(Tok::Scalar(style, value), m);
        Ok(())
    }

    pub(crate) fn fetch_flow_scalar(&mut self, single: bool) -> Result<()> {
        self.save_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        let value = self.scan_quoted(single)?;
        let style = if single { ScalarStyle::SingleQuoted } else { ScalarStyle::DoubleQuoted };
        self.push(Tok::Scalar(style, value), m);
        Ok(())
    }

    pub(crate) fn fetch_plain_scalar(&mut self) -> Result<()> {
        self.save_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        let value = self.scan_plain()?;
        if self.mark.index == m.index {
            return self.err("could not scan a plain scalar");
        }
        self.push(Tok::Scalar(ScalarStyle::Plain, value), m);
        Ok(())
    }

    pub(crate) fn fetch_directive(&mut self) -> Result<()> {
        self.unroll_indent(-1);
        self.remove_simple_key()?;
        self.simple_key_allowed = false;
        let m = self.mark;
        let tok = self.scan_directive()?;
        self.push(tok, m);
        Ok(())
    }
}
