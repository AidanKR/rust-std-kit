//! Parser: tokens → events (state machine after libyaml, with YAML 1.2 document rules).

use crate::error::{Error, Mark, Result};
use crate::event::{Event, ScalarStyle};
use crate::scanner::{Scanner, Tok};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    StreamStart,
    DocumentStart { implicit_ok: bool },
    DocumentContent,
    DocumentEnd,
    BlockNode,
    BlockSequenceEntry { first: bool },
    IndentlessSequenceEntry,
    BlockMappingKey { first: bool },
    BlockMappingValue,
    FlowSequenceEntry { first: bool },
    FlowSequenceEntryMappingKey,
    FlowSequenceEntryMappingValue,
    FlowSequenceEntryMappingEnd,
    FlowMappingKey { first: bool },
    FlowMappingValue { empty: bool },
    End,
}

/// Streaming YAML parser yielding [`Event`]s with their start [`Mark`]s.
///
/// ```
/// use stdkit_yaml::{Event, Parser};
/// let mut p = Parser::new("a: 1").unwrap();
/// let mut n = 0;
/// while let Some(ev) = p.next_event().unwrap() {
///     n += 1;
///     if ev.0 == Event::StreamEnd { break; }
/// }
/// assert_eq!(n, 8);
/// ```
pub struct Parser {
    scanner: Scanner,
    state: State,
    states: Vec<State>,
    tags: Vec<(String, String)>,
    failed: bool,
}

const DEFAULT_TAGS: [(&str, &str); 2] = [("!", "!"), ("!!", "tag:yaml.org,2002:")];

impl Parser {
    /// Creates a parser over `input`. Fails only on a NUL character.
    ///
    /// ```
    /// assert!(stdkit_yaml::Parser::new("x").is_ok());
    /// ```
    pub fn new(input: &str) -> Result<Parser> {
        Ok(Parser { scanner: Scanner::new(input)?, state: State::StreamStart, states: Vec::new(), tags: Vec::new(), failed: false })
    }

    /// Next event, or `None` after [`Event::StreamEnd`]. After an error, returns `None`.
    ///
    /// ```
    /// let mut p = stdkit_yaml::Parser::new("[").unwrap();
    /// let mut saw_err = false;
    /// loop {
    ///     match p.next_event() {
    ///         Ok(Some(_)) => continue,
    ///         Ok(None) => break,
    ///         Err(_) => saw_err = true,
    ///     }
    /// }
    /// assert!(saw_err);
    /// ```
    pub fn next_event(&mut self) -> Result<Option<(Event, Mark)>> {
        if self.failed || self.state == State::End {
            return Ok(None);
        }
        match self.step() {
            Ok(ev) => Ok(Some(ev)),
            Err(e) => {
                self.failed = true;
                Err(e)
            }
        }
    }

    fn peek(&mut self) -> Result<(Tok, Mark)> {
        let t = self.scanner.peek()?;
        Ok((t.tok.clone(), t.mark))
    }

    fn skip(&mut self) -> Result<()> {
        self.scanner.next().map(|_| ())
    }

    fn pop_state(&mut self) {
        self.state = self.states.pop().unwrap_or(State::End);
    }

    fn empty_scalar(mark: Mark) -> (Event, Mark) {
        (Event::Scalar { anchor: None, tag: None, value: String::new(), style: ScalarStyle::Plain }, mark)
    }

    fn step(&mut self) -> Result<(Event, Mark)> {
        match self.state {
            State::StreamStart => {
                let (tok, mark) = self.peek()?;
                if tok != Tok::StreamStart {
                    return Err(Error::new("did not find expected <stream-start>", mark));
                }
                self.skip()?;
                self.state = State::DocumentStart { implicit_ok: true };
                Ok((Event::StreamStart, mark))
            }
            State::DocumentStart { implicit_ok } => self.document_start(implicit_ok),
            State::DocumentContent => {
                let (tok, mark) = self.peek()?;
                if matches!(
                    tok,
                    Tok::VersionDirective(..)
                        | Tok::TagDirective(..)
                        | Tok::ReservedDirective
                        | Tok::DocumentStart
                        | Tok::DocumentEnd
                        | Tok::StreamEnd
                ) {
                    self.pop_state();
                    Ok(Self::empty_scalar(mark))
                } else {
                    self.node(true, false)
                }
            }
            State::DocumentEnd => {
                let (tok, mark) = self.peek()?;
                let explicit = tok == Tok::DocumentEnd;
                if explicit {
                    self.skip()?;
                } else if matches!(tok, Tok::VersionDirective(..) | Tok::TagDirective(..) | Tok::ReservedDirective) {
                    return Err(Error::new("missing explicit document end marker before directive", mark));
                } else if !matches!(tok, Tok::DocumentStart | Tok::StreamEnd) {
                    return Err(Error::new("did not find expected <document end>", mark));
                }
                self.state = State::DocumentStart { implicit_ok: explicit };
                Ok((Event::DocumentEnd { explicit }, mark))
            }
            State::BlockNode => self.node(true, false),
            State::BlockSequenceEntry { first } => self.block_sequence_entry(first),
            State::IndentlessSequenceEntry => self.indentless_sequence_entry(),
            State::BlockMappingKey { first } => self.block_mapping_key(first),
            State::BlockMappingValue => self.block_mapping_value(),
            State::FlowSequenceEntry { first } => self.flow_sequence_entry(first),
            State::FlowSequenceEntryMappingKey => {
                let (tok, mark) = self.peek()?;
                if matches!(tok, Tok::Value | Tok::FlowEntry | Tok::FlowSequenceEnd) {
                    self.state = State::FlowSequenceEntryMappingValue;
                    Ok(Self::empty_scalar(mark))
                } else {
                    self.states.push(State::FlowSequenceEntryMappingValue);
                    self.node(false, false)
                }
            }
            State::FlowSequenceEntryMappingValue => {
                let (tok, mark) = self.peek()?;
                if tok == Tok::Value {
                    self.skip()?;
                    let (tok, mark) = self.peek()?;
                    if !matches!(tok, Tok::FlowEntry | Tok::FlowSequenceEnd) {
                        self.states.push(State::FlowSequenceEntryMappingEnd);
                        return self.node(false, false);
                    }
                    self.state = State::FlowSequenceEntryMappingEnd;
                    return Ok(Self::empty_scalar(mark));
                }
                self.state = State::FlowSequenceEntryMappingEnd;
                Ok(Self::empty_scalar(mark))
            }
            State::FlowSequenceEntryMappingEnd => {
                let (_, mark) = self.peek()?;
                self.state = State::FlowSequenceEntry { first: false };
                Ok((Event::MappingEnd, mark))
            }
            State::FlowMappingKey { first } => self.flow_mapping_key(first),
            State::FlowMappingValue { empty } => self.flow_mapping_value(empty),
            State::End => Err(Error::new("no more events", self.scanner.mark)),
        }
    }

    fn document_start(&mut self, mut implicit_ok: bool) -> Result<(Event, Mark)> {
        while self.peek()?.0 == Tok::DocumentEnd {
            self.skip()?;
            implicit_ok = true;
        }
        let (tok, mark) = self.peek()?;
        match tok {
            Tok::StreamEnd => {
                self.skip()?;
                self.state = State::End;
                Ok((Event::StreamEnd, mark))
            }
            Tok::VersionDirective(..) | Tok::TagDirective(..) | Tok::ReservedDirective | Tok::DocumentStart => {
                self.directives()?;
                let (tok, mark) = self.peek()?;
                if tok != Tok::DocumentStart {
                    return Err(Error::new("did not find expected <document start>", mark));
                }
                self.skip()?;
                self.states.push(State::DocumentEnd);
                self.state = State::DocumentContent;
                Ok((Event::DocumentStart { explicit: true }, mark))
            }
            _ if implicit_ok => {
                self.tags.clear();
                self.states.push(State::DocumentEnd);
                self.state = State::BlockNode;
                Ok((Event::DocumentStart { explicit: false }, mark))
            }
            _ => Err(Error::new("did not find expected <document start>", mark)),
        }
    }

    fn directives(&mut self) -> Result<()> {
        self.tags.clear();
        let mut version_seen = false;
        loop {
            let (tok, mark) = self.peek()?;
            match tok {
                Tok::VersionDirective(major, _) => {
                    if version_seen {
                        return Err(Error::new("found duplicate %YAML directive", mark));
                    }
                    if major != 1 {
                        return Err(Error::new("found incompatible YAML document", mark));
                    }
                    version_seen = true;
                }
                Tok::TagDirective(handle, prefix) => {
                    if self.tags.iter().any(|(h, _)| *h == handle) {
                        return Err(Error::new("found duplicate %TAG directive", mark));
                    }
                    self.tags.push((handle, prefix));
                }
                Tok::ReservedDirective => {}
                _ => return Ok(()),
            }
            self.skip()?;
        }
    }

    fn resolve_tag(&self, handle: &str, suffix: &str, mark: Mark) -> Result<String> {
        if handle.is_empty() {
            return Ok(suffix.to_string());
        }
        let user = self.tags.iter().map(|(h, p)| (h.as_str(), p.as_str()));
        match user.chain(DEFAULT_TAGS).find(|(h, _)| *h == handle) {
            Some((_, prefix)) => Ok(format!("{prefix}{suffix}")),
            None => Err(Error::new(format!("found undefined tag handle {handle:?}"), mark)),
        }
    }

    fn node(&mut self, block: bool, indentless: bool) -> Result<(Event, Mark)> {
        let (tok, start) = self.peek()?;
        if let Tok::Alias(name) = tok {
            self.skip()?;
            self.pop_state();
            return Ok((Event::Alias(name), start));
        }
        let mut anchor = None;
        let mut tag = None;
        loop {
            let (tok, mark) = self.peek()?;
            match tok {
                Tok::Anchor(a) if anchor.is_none() => anchor = Some(a),
                Tok::Tag(h, s) if tag.is_none() => tag = Some(self.resolve_tag(&h, &s, mark)?),
                _ => break,
            }
            self.skip()?;
        }
        let (tok, mark) = self.peek()?;
        match tok {
            Tok::BlockEntry if indentless => {
                self.state = State::IndentlessSequenceEntry;
                Ok((Event::SequenceStart { anchor, tag, flow: false }, mark))
            }
            Tok::Scalar(style, value) => {
                self.skip()?;
                self.pop_state();
                Ok((Event::Scalar { anchor, tag, value, style }, start))
            }
            Tok::FlowSequenceStart => {
                self.state = State::FlowSequenceEntry { first: true };
                Ok((Event::SequenceStart { anchor, tag, flow: true }, start))
            }
            Tok::FlowMappingStart => {
                self.state = State::FlowMappingKey { first: true };
                Ok((Event::MappingStart { anchor, tag, flow: true }, start))
            }
            Tok::BlockSequenceStart if block => {
                self.state = State::BlockSequenceEntry { first: true };
                Ok((Event::SequenceStart { anchor, tag, flow: false }, start))
            }
            Tok::BlockMappingStart if block => {
                self.state = State::BlockMappingKey { first: true };
                Ok((Event::MappingStart { anchor, tag, flow: false }, start))
            }
            _ if anchor.is_some() || tag.is_some() => {
                self.pop_state();
                Ok((Event::Scalar { anchor, tag, value: String::new(), style: ScalarStyle::Plain }, start))
            }
            Tok::Alias(_) | Tok::Anchor(_) | Tok::Tag(..) => {
                Err(Error::new("found more than one anchor or tag on a node", mark))
            }
            _ => Err(Error::new("did not find expected node content", mark)),
        }
    }

    fn block_sequence_entry(&mut self, first: bool) -> Result<(Event, Mark)> {
        if first {
            self.skip()?;
        }
        let (tok, mark) = self.peek()?;
        match tok {
            Tok::BlockEntry => {
                self.skip()?;
                let (tok, mark) = self.peek()?;
                if matches!(tok, Tok::BlockEntry | Tok::BlockEnd) {
                    self.state = State::BlockSequenceEntry { first: false };
                    Ok(Self::empty_scalar(mark))
                } else {
                    self.states.push(State::BlockSequenceEntry { first: false });
                    self.node(true, false)
                }
            }
            Tok::BlockEnd => {
                self.skip()?;
                self.pop_state();
                Ok((Event::SequenceEnd, mark))
            }
            _ => Err(Error::new("did not find expected '-' indicator", mark)),
        }
    }

    fn indentless_sequence_entry(&mut self) -> Result<(Event, Mark)> {
        let (tok, mark) = self.peek()?;
        if tok != Tok::BlockEntry {
            self.pop_state();
            return Ok((Event::SequenceEnd, mark));
        }
        self.skip()?;
        let (tok, mark) = self.peek()?;
        if matches!(tok, Tok::BlockEntry | Tok::Key | Tok::Value | Tok::BlockEnd) {
            self.state = State::IndentlessSequenceEntry;
            Ok(Self::empty_scalar(mark))
        } else {
            self.states.push(State::IndentlessSequenceEntry);
            self.node(true, false)
        }
    }

    fn block_mapping_key(&mut self, first: bool) -> Result<(Event, Mark)> {
        if first {
            self.skip()?;
        }
        let (tok, mark) = self.peek()?;
        match tok {
            Tok::Key => {
                self.skip()?;
                let (tok, mark) = self.peek()?;
                if matches!(tok, Tok::Key | Tok::Value | Tok::BlockEnd) {
                    self.state = State::BlockMappingValue;
                    Ok(Self::empty_scalar(mark))
                } else {
                    self.states.push(State::BlockMappingValue);
                    self.node(true, true)
                }
            }
            Tok::Value => {
                self.state = State::BlockMappingValue;
                Ok(Self::empty_scalar(mark))
            }
            Tok::BlockEnd => {
                self.skip()?;
                self.pop_state();
                Ok((Event::MappingEnd, mark))
            }
            _ => Err(Error::new("did not find expected key", mark)),
        }
    }

    fn block_mapping_value(&mut self) -> Result<(Event, Mark)> {
        let (tok, mark) = self.peek()?;
        if tok == Tok::Value {
            self.skip()?;
            let (tok, mark) = self.peek()?;
            if matches!(tok, Tok::Key | Tok::Value | Tok::BlockEnd) {
                self.state = State::BlockMappingKey { first: false };
                return Ok(Self::empty_scalar(mark));
            }
            self.states.push(State::BlockMappingKey { first: false });
            return self.node(true, true);
        }
        self.state = State::BlockMappingKey { first: false };
        Ok(Self::empty_scalar(mark))
    }

    fn flow_sequence_entry(&mut self, first: bool) -> Result<(Event, Mark)> {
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

    fn flow_mapping_key(&mut self, first: bool) -> Result<(Event, Mark)> {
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

    fn flow_mapping_value(&mut self, empty: bool) -> Result<(Event, Mark)> {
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

/// Parses all events of `input` (stops at the first error).
///
/// ```
/// let ev = stdkit_yaml::parse_events("a: [b]").unwrap();
/// assert_eq!(ev.len(), 10);
/// assert!(stdkit_yaml::parse_events("a: [b").is_err());
/// ```
pub fn parse_events(input: &str) -> Result<Vec<crate::Event>> {
    let mut p = Parser::new(input)?;
    let mut out = Vec::new();
    while let Some((ev, _)) = p.next_event()? {
        out.push(ev);
    }
    Ok(out)
}
