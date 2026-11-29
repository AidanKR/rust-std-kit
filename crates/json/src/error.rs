//! Error type shared by parsing and conversion.

use std::fmt;

/// Result alias used throughout this crate.
///
/// ```
/// fn parse(s: &str) -> stdkit_json::Result<stdkit_json::Value> {
///     stdkit_json::from_str(s)
/// }
/// assert!(parse("[1]").is_ok());
/// ```
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What went wrong.
///
/// ```
/// use stdkit_json::{from_str, ErrorKind};
/// assert_eq!(from_str("[1,]").unwrap_err().kind(), &ErrorKind::UnexpectedChar(']'));
/// assert_eq!(from_str("[1").unwrap_err().kind(), &ErrorKind::UnexpectedEof);
/// assert_eq!(from_str("01").unwrap_err().kind(), &ErrorKind::TrailingCharacters);
/// assert_eq!(from_str("1.").unwrap_err().kind(), &ErrorKind::InvalidNumber);
/// assert_eq!(from_str("1e400").unwrap_err().kind(), &ErrorKind::NumberOutOfRange);
/// assert_eq!(from_str(r#""\x""#).unwrap_err().kind(), &ErrorKind::InvalidEscape);
/// assert_eq!(from_str(r#""\ud800""#).unwrap_err().kind(), &ErrorKind::LoneSurrogate);
/// assert_eq!(from_str("\"a\tb\"").unwrap_err().kind(), &ErrorKind::ControlCharInString);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Input ended before the value was complete.
    UnexpectedEof,
    /// A character that cannot appear at this position.
    UnexpectedChar(char),
    /// Malformed number such as `1.`, `-` or `1e`.
    InvalidNumber,
    /// Number that does not fit in a finite `f64` (e.g. `1e400`).
    NumberOutOfRange,
    /// Unknown escape such as `\x`, or a malformed `\u` escape.
    InvalidEscape,
    /// A `\uD800`–`\uDFFF` escape that is not part of a valid surrogate pair.
    LoneSurrogate,
    /// Raw control character (U+0000–U+001F) inside a string.
    ControlCharInString,
    /// Non-whitespace input after the top-level value.
    TrailingCharacters,
    /// Nesting deeper than [`ParseOptions::max_depth`](crate::ParseOptions::max_depth).
    DepthLimitExceeded,
    /// Input bytes are not valid UTF-8.
    InvalidUtf8,
    /// A [`Value`](crate::Value) had the wrong shape for the requested Rust type.
    Conversion(String),
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::UnexpectedEof => f.write_str("unexpected end of input"),
            ErrorKind::UnexpectedChar(c) => write!(f, "unexpected character {c:?}"),
            ErrorKind::InvalidNumber => f.write_str("invalid number"),
            ErrorKind::NumberOutOfRange => f.write_str("number out of range"),
            ErrorKind::InvalidEscape => f.write_str("invalid escape sequence"),
            ErrorKind::LoneSurrogate => f.write_str("lone surrogate in \\u escape"),
            ErrorKind::ControlCharInString => f.write_str("control character in string"),
            ErrorKind::TrailingCharacters => f.write_str("trailing characters"),
            ErrorKind::DepthLimitExceeded => f.write_str("nesting depth limit exceeded"),
            ErrorKind::InvalidUtf8 => f.write_str("invalid UTF-8"),
            ErrorKind::Conversion(msg) => f.write_str(msg),
        }
    }
}

/// A parse or conversion error, with 1-based line/column for parse errors.
///
/// ```
/// let err = stdkit_json::from_str("{\n  \"a\": tru }").unwrap_err();
/// assert_eq!((err.line(), err.column()), (2, 11));
/// assert_eq!(err.to_string(), "unexpected character ' ' at line 2 column 11");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
    line: usize,
    column: usize,
}

impl Error {
    /// Builds a conversion error (no position). Useful in [`FromJson`](crate::FromJson) impls.
    ///
    /// ```
    /// let e = stdkit_json::Error::conversion("age must be positive");
    /// assert_eq!(e.to_string(), "age must be positive");
    /// assert_eq!(e.line(), 0);
    /// ```
    pub fn conversion(msg: impl Into<String>) -> Error {
        Error { kind: ErrorKind::Conversion(msg.into()), line: 0, column: 0 }
    }

    /// Error located at byte offset `pos` of `src`.
    pub(crate) fn at(kind: ErrorKind, src: &str, pos: usize) -> Error {
        let before = &src.as_bytes()[..pos.min(src.len())];
        let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
        let line_start = before.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        // Count chars, not bytes: skip UTF-8 continuation bytes.
        let column = before[line_start..].iter().filter(|&&b| b & 0xC0 != 0x80).count() + 1;
        Error { kind, line, column }
    }

    /// The error kind.
    ///
    /// ```
    /// let e = stdkit_json::from_str("").unwrap_err();
    /// assert_eq!(e.kind(), &stdkit_json::ErrorKind::UnexpectedEof);
    /// ```
    pub fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// 1-based line of a parse error; 0 for conversion errors.
    ///
    /// ```
    /// assert_eq!(stdkit_json::from_str("\n\n x").unwrap_err().line(), 3);
    /// ```
    pub fn line(&self) -> usize {
        self.line
    }

    /// 1-based column (in characters) of a parse error; 0 for conversion errors.
    ///
    /// ```
    /// assert_eq!(stdkit_json::from_str("[\"é\", x]").unwrap_err().column(), 7);
    /// ```
    pub fn column(&self) -> usize {
        self.column
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.kind)
        } else {
            write!(f, "{} at line {} column {}", self.kind, self.line, self.column)
        }
    }
}

impl std::error::Error for Error {}
