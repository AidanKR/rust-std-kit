//! Positions and errors.

use std::fmt;

/// A position in the input: 0-based char index, 1-based line and column.
///
/// ```
/// let err = stdkit_yaml::parse_events("a: [1,\n  2").unwrap_err();
/// assert_eq!((err.mark().line(), err.mark().column()), (2, 4));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mark {
    pub(crate) index: usize,
    pub(crate) line: usize,
    pub(crate) col: usize,
}

impl Mark {
    /// 0-based index in chars.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::Mark::default().index(), 0);
    /// ```
    pub fn index(&self) -> usize {
        self.index
    }

    /// 1-based line.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::Mark::default().line(), 1);
    /// ```
    pub fn line(&self) -> usize {
        self.line + 1
    }

    /// 1-based column, counted in chars.
    ///
    /// ```
    /// assert_eq!(stdkit_yaml::Mark::default().column(), 1);
    /// ```
    pub fn column(&self) -> usize {
        self.col + 1
    }
}

/// A YAML syntax or loading error.
///
/// ```
/// let err = stdkit_yaml::parse_events("a: b: c").unwrap_err();
/// assert_eq!(err.to_string(), "mapping values are not allowed in this context at line 1 column 5");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    msg: String,
    mark: Mark,
}

impl Error {
    pub(crate) fn new(msg: impl Into<String>, mark: Mark) -> Error {
        Error { msg: msg.into(), mark }
    }

    /// Description without the position.
    ///
    /// ```
    /// let err = stdkit_yaml::parse_events("[").unwrap_err();
    /// assert!(!err.message().is_empty());
    /// ```
    pub fn message(&self) -> &str {
        &self.msg
    }

    /// Where the error was detected.
    ///
    /// ```
    /// let err = stdkit_yaml::parse_events("x: 'a").unwrap_err();
    /// assert_eq!(err.mark().line(), 1);
    /// ```
    pub fn mark(&self) -> Mark {
        self.mark
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at line {} column {}", self.msg, self.mark.line(), self.mark.column())
    }
}

impl std::error::Error for Error {}

/// Result alias for this crate.
///
/// ```
/// let r: stdkit_yaml::Result<Vec<stdkit_yaml::Event>> = stdkit_yaml::parse_events("a");
/// assert!(r.is_ok());
/// ```
pub type Result<T, E = Error> = std::result::Result<T, E>;
