//! JMESPath, following jmespath.py 1.1.0 (the reference implementation): expressions,
//! projections, filters, multi-selects, pipes and the 26 built-in functions.

mod functions;
mod interp;
mod lexer;
mod parser;

use std::fmt;

use stdkit_json::Value;

/// The JMESPath error kinds (as named by the compliance tests).
///
/// ```
/// let e = stdkit_jsonquery::jmespath(&stdkit_json::Value::Null, "foo[").unwrap_err();
/// assert_eq!(e.kind, stdkit_jsonquery::JmesPathErrorKind::Syntax);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The expression does not parse.
    Syntax,
    /// A function got an argument of the wrong type.
    InvalidType,
    /// A value is out of range (a slice step of 0).
    InvalidValue,
    /// A function got the wrong number of arguments.
    InvalidArity,
    /// No function by that name.
    UnknownFunction,
}

/// A JMESPath error.
///
/// ```
/// let e = stdkit_jsonquery::jmespath(&stdkit_json::Value::Null, "nope(@)").unwrap_err();
/// assert_eq!(e.to_string(), "unknown-function: unknown function: nope()");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Which kind.
    pub kind: ErrorKind,
    /// Details.
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let k = match self.kind {
            ErrorKind::Syntax => "syntax",
            ErrorKind::InvalidType => "invalid-type",
            ErrorKind::InvalidValue => "invalid-value",
            ErrorKind::InvalidArity => "invalid-arity",
            ErrorKind::UnknownFunction => "unknown-function",
        };
        write!(f, "{k}: {}", self.message)
    }
}

impl std::error::Error for Error {}

/// A compiled JMESPath expression.
///
/// ```
/// use stdkit_jsonquery::JmesPath;
/// let doc = stdkit_json::from_str(r#"{"people":[{"name":"a","age":30},{"name":"b","age":20}]}"#).unwrap();
/// let e = JmesPath::compile("sort_by(people, &age)[].name").unwrap();
/// assert_eq!(stdkit_json::to_string(&e.search(&doc).unwrap()), r#"["b","a"]"#);
/// ```
#[derive(Debug, Clone)]
pub struct JmesPath(parser::Ast);

impl JmesPath {
    /// Parses an expression (syntax errors only; function errors come at search time).
    ///
    /// ```
    /// assert!(stdkit_jsonquery::JmesPath::compile("a.b[0]").is_ok());
    /// ```
    pub fn compile(expr: &str) -> Result<JmesPath, Error> {
        parser::Parser::parse(lexer::tokenize(expr)?).map(JmesPath)
    }

    /// Evaluates against `doc`.
    ///
    /// ```
    /// let e = stdkit_jsonquery::JmesPath::compile("length(@)").unwrap();
    /// assert_eq!(e.search(&stdkit_json::from_str("[1,2,3]").unwrap()).unwrap(), stdkit_json::Value::from(3));
    /// ```
    pub fn search(&self, doc: &Value) -> Result<Value, Error> {
        interp::eval(&self.0, doc)
    }
}

/// Compiles `expr` and evaluates it against `doc`.
///
/// ```
/// let doc = stdkit_json::from_str(r#"{"a":{"b":[1,2,3]}}"#).unwrap();
/// assert_eq!(stdkit_jsonquery::jmespath(&doc, "a.b[-1]").unwrap(), stdkit_json::Value::from(3));
/// ```
pub fn jmespath(doc: &Value, expr: &str) -> Result<Value, Error> {
    JmesPath::compile(expr)?.search(doc)
}
