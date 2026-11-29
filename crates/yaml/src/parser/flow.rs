//! Flow-collection states of the parser (`[...]` and `{...}`).

use super::{Parser, State};
use crate::error::{Error, Mark, Result};
use crate::event::Event;
use crate::scanner::Tok;

impl Parser {
    pub(super) fn flow_sequence_entry(&mut self, first: bool) -> Result<(Event, Mark)> {
        if first {
            self.skip()?;
        }
        let (mut tok, mut mark) = self.peek()?;
        if tok != Tok::FlowSequenceEnd {
            if !first {
                if tok != Tok::FlowEntry {
                    return Err(Error::new("did not find expected ',' or ']'", mark));
                }
                self.skip()?;
                (tok, mark) = self.peek()?;
            }
            match tok {
                Tok::Key => {
                    self.skip()?;
                    self.state = State::FlowSequenceEntryMappingKey;
                    return Ok((Event::MappingStart { anchor: None, tag: None, flow: true }, mark));
                }
                Tok::Value => {
                    self.state = State::FlowSequenceEntryMappingKey;
                    return Ok((Event::MappingStart { anchor: None, tag: None, flow: true }, mark));
                }
                Tok::FlowSequenceEnd => {}
                Tok::FlowEntry => return Err(Error::new("found an empty flow sequence entry", mark)),
                _ => {
                    self.states.push(State::FlowSequenceEntry { first: false });
                    return self.node(false, false);
                }
            }
        }
        self.skip()?;
        self.pop_state();
        Ok((Event::SequenceEnd, mark))
    }

    pub(super) fn flow_mapping_key(&mut self, first: bool) -> Result<(Event, Mark)> {
        if first {
            self.skip()?;
        }
        let (mut tok, mut mark) = self.peek()?;
        if tok != Tok::FlowMappingEnd {
            if !first {
                if tok != Tok::FlowEntry {
                    return Err(Error::new("did not find expected ',' or '}'", mark));
                }
                self.skip()?;
                (tok, mark) = self.peek()?;
            }
            match tok {
                Tok::Key => {
                    self.skip()?;
                    let (tok, mark) = self.peek()?;
                    if matches!(tok, Tok::Value | Tok::FlowEntry | Tok::FlowMappingEnd) {
                        self.state = State::FlowMappingValue { empty: false };
                        return Ok(Self::empty_scalar(mark));
                    }
                    self.states.push(State::FlowMappingValue { empty: false });
                    return self.node(false, false);
                }
                Tok::Value => {
                    self.state = State::FlowMappingValue { empty: false };
                    return Ok(Self::empty_scalar(mark));
                }
                Tok::FlowMappingEnd => {}
                Tok::FlowEntry => return Err(Error::new("found an empty flow mapping entry", mark)),
                _ => {
                    self.states.push(State::FlowMappingValue { empty: true });
                    return self.node(false, false);
                }
            }
        }
        self.skip()?;
        self.pop_state();
        Ok((Event::MappingEnd, mark))
    }

    pub(super) fn flow_mapping_value(&mut self, empty: bool) -> Result<(Event, Mark)> {
        let (tok, mark) = self.peek()?;
        if empty {
            self.state = State::FlowMappingKey { first: false };
            return Ok(Self::empty_scalar(mark));
        }
        if tok == Tok::Value {
            self.skip()?;
            let (tok, mark) = self.peek()?;
            if !matches!(tok, Tok::FlowEntry | Tok::FlowMappingEnd) {
                self.states.push(State::FlowMappingKey { first: false });
                return self.node(false, false);
            }
            self.state = State::FlowMappingKey { first: false };
            return Ok(Self::empty_scalar(mark));
        }
        self.state = State::FlowMappingKey { first: false };
        Ok(Self::empty_scalar(mark))
    }
}
