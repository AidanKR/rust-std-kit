//! Partial parsing: the value so far of a JSON text that is still arriving.

use std::fmt;

use stdkit_json::Value;

mod scan;

use scan::P;

/// Which unfinished pieces at the end of the input are included.
///
/// Containers (`[`, `{`) are always closed. A member whose key or value has
/// not started is left out.
///
/// ```
/// use stdkit_json_repair::{parse_partial, PartialOptions};
/// let all = PartialOptions::default();
/// assert_eq!(parse_partial(r#"{"a": "hel"#, &all).unwrap().unwrap().to_string(), r#"{"a":"hel"}"#);
/// let stable = PartialOptions::default().with_strings(false).with_numbers(false);
/// assert_eq!(parse_partial(r#"{"a": "hel"#, &stable).unwrap().unwrap().to_string(), "{}");
/// assert_eq!(parse_partial(r#"[1, 23"#, &stable).unwrap().unwrap().to_string(), "[1]");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct PartialOptions {
    /// Include a string whose closing quote has not arrived. Default true.
    pub strings: bool,
    /// Include a number at the very end, which may still grow (`12` → `123`). Default true.
    pub numbers: bool,
    /// Complete a started `true`/`false`/`null` (`tr` → `true`). Default true.
    pub literals: bool,
}

impl Default for PartialOptions {
    fn default() -> PartialOptions {
        PartialOptions { strings: true, numbers: true, literals: true }
    }
}

impl PartialOptions {
    /// Sets [`strings`](Self::strings).
    ///
    /// ```
    /// assert!(!stdkit_json_repair::PartialOptions::default().with_strings(false).strings);
    /// ```
    pub fn with_strings(mut self, on: bool) -> PartialOptions {
        self.strings = on;
        self
    }

    /// Sets [`numbers`](Self::numbers).
    ///
    /// ```
    /// assert!(!stdkit_json_repair::PartialOptions::default().with_numbers(false).numbers);
    /// ```
    pub fn with_numbers(mut self, on: bool) -> PartialOptions {
        self.numbers = on;
        self
    }

    /// Sets [`literals`](Self::literals).
    ///
    /// ```
    /// use stdkit_json_repair::{parse_partial, PartialOptions};
    /// let o = PartialOptions::default().with_literals(false);
    /// assert_eq!(parse_partial("[true, fa", &o).unwrap().unwrap().to_string(), "[true]");
    /// ```
    pub fn with_literals(mut self, on: bool) -> PartialOptions {
        self.literals = on;
        self
    }
}

/// The text so far cannot be the start of any JSON document.
///
/// ```
/// let e = stdkit_json_repair::parse_partial("[1 2", &Default::default()).unwrap_err();
/// assert_eq!(e.position(), 3);
/// assert_eq!(e.to_string(), "expected ',' or ']' at char 3");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialError {
    pub(crate) msg: &'static str,
    pub(crate) pos: usize,
}

impl PartialError {
    /// 0-based char index where the text stopped being a valid JSON prefix.
    ///
    /// ```
    /// let e = stdkit_json_repair::parse_partial("{a", &Default::default()).unwrap_err();
    /// assert_eq!(e.position(), 1);
    /// ```
    pub fn position(&self) -> usize {
        self.pos
    }
}

impl fmt::Display for PartialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at char {}", self.msg, self.pos)
    }
}

impl std::error::Error for PartialError {}

/// Parses a JSON prefix. `Ok(None)` means no value has started (or the only
/// value is an unfinished piece that `opts` excludes).
///
/// ```
/// use stdkit_json_repair::parse_partial;
/// let o = Default::default();
/// assert_eq!(parse_partial(r#"{"user": {"name": "Ki"#, &o).unwrap().unwrap().to_string(), r#"{"user":{"name":"Ki"}}"#);
/// assert_eq!(parse_partial(r#"{"a": 1, "b"#, &o).unwrap().unwrap().to_string(), r#"{"a":1}"#);
/// assert_eq!(parse_partial("", &o).unwrap(), None);
/// assert!(parse_partial("{a:", &o).is_err());
/// ```
pub fn parse_partial(text: &str, opts: &PartialOptions) -> Result<Option<Value>, PartialError> {
    let mut p = P { s: text.chars().collect(), pos: 0, depth: 0, opts: *opts };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.pos < p.s.len() {
        return Err(p.err("unexpected text after the JSON value"));
    }
    Ok(v.map(|(v, _)| v))
}

/// Feeds chunks of a streamed JSON text and returns the value so far after each one.
///
/// ```
/// use stdkit_json_repair::StreamParser;
/// let mut sp = StreamParser::new();
/// let mut seen = Vec::new();
/// for chunk in [r#"{"ste"#, r#"ps": [1, "#, r#"2], "done": tr"#, "ue}"] {
///     seen.push(sp.push(chunk).unwrap().map(|v| v.to_string()));
/// }
/// assert_eq!(seen, [
///     Some("{}".to_string()),
///     Some(r#"{"steps":[1]}"#.to_string()),
///     Some(r#"{"steps":[1,2],"done":true}"#.to_string()),
///     Some(r#"{"steps":[1,2],"done":true}"#.to_string()),
/// ]);
/// assert!(sp.is_complete());
/// ```
#[derive(Debug, Clone, Default)]
pub struct StreamParser {
    buf: String,
    opts: PartialOptions,
}

impl StreamParser {
    /// A parser with default [`PartialOptions`].
    ///
    /// ```
    /// assert_eq!(stdkit_json_repair::StreamParser::new().text(), "");
    /// ```
    pub fn new() -> StreamParser {
        StreamParser::default()
    }

    /// A parser with the given options.
    ///
    /// ```
    /// use stdkit_json_repair::{PartialOptions, StreamParser};
    /// let mut sp = StreamParser::with_options(PartialOptions::default().with_strings(false));
    /// assert_eq!(sp.push(r#"["ab"#).unwrap().unwrap().to_string(), "[]");
    /// ```
    pub fn with_options(opts: PartialOptions) -> StreamParser {
        StreamParser { buf: String::new(), opts }
    }

    /// Appends `chunk` and returns the value so far (the whole text is re-parsed each time).
    ///
    /// ```
    /// let mut sp = stdkit_json_repair::StreamParser::new();
    /// assert!(sp.push("[1,").unwrap().is_some());
    /// assert!(sp.push(" oops").is_err());
    /// ```
    pub fn push(&mut self, chunk: &str) -> Result<Option<Value>, PartialError> {
        self.buf.push_str(chunk);
        parse_partial(&self.buf, &self.opts)
    }

    /// All text received so far.
    ///
    /// ```
    /// let mut sp = stdkit_json_repair::StreamParser::new();
    /// sp.push("[1").unwrap();
    /// assert_eq!(sp.text(), "[1");
    /// ```
    pub fn text(&self) -> &str {
        &self.buf
    }

    /// True once the text is one complete JSON value.
    ///
    /// ```
    /// let mut sp = stdkit_json_repair::StreamParser::new();
    /// sp.push("[1").unwrap();
    /// assert!(!sp.is_complete());
    /// sp.push("]").unwrap();
    /// assert!(sp.is_complete());
    /// ```
    pub fn is_complete(&self) -> bool {
        stdkit_json::from_str(&self.buf).is_ok()
    }
}
