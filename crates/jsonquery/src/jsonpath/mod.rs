//! JSONPath (RFC 9535): selectors, filters with the five standard functions, normalized paths.

mod categories;
mod eval;
mod literal;
mod parse;
mod regex;

use std::fmt;

use stdkit_json::Value;

pub(crate) use regex::Regex;

#[derive(Debug, Clone)]
pub(crate) enum Segment {
    Child(Vec<Selector>),
    Descendant(Vec<Selector>),
}

#[derive(Debug, Clone)]
pub(crate) enum Selector {
    Name(String),
    Wildcard,
    Index(i64),
    Slice(Option<i64>, Option<i64>, Option<i64>),
    Filter(Box<Logical>),
}

#[derive(Debug, Clone)]
pub(crate) struct Query {
    pub(crate) absolute: bool,
    pub(crate) segments: Vec<Segment>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Func {
    Length,
    Count,
    Match,
    Search,
    Value,
}

#[derive(Debug, Clone)]
pub(crate) enum Arg {
    Literal(Value),
    Query(Query),
    Call(Call),
}

#[derive(Debug, Clone)]
pub(crate) struct Call {
    pub(crate) func: Func,
    pub(crate) args: Vec<Arg>,
    /// `match` / `search` with a literal pattern: compiled once (`None` if invalid).
    pub(crate) regex: Option<Option<Regex>>,
}

#[derive(Debug, Clone)]
pub(crate) enum Comparable {
    Literal(Value),
    Query(Query),
    Call(Call),
}

#[derive(Debug, Clone)]
pub(crate) enum Logical {
    Or(Vec<Logical>),
    And(Vec<Logical>),
    Not(Box<Logical>),
    Exists(Query),
    Call(Call),
    Compare(Comparable, CmpOp, Comparable),
}

/// Why a JSONPath query is not valid (byte offset into the query).
///
/// ```
/// let e = stdkit_jsonquery::JsonPath::parse("$[01]").unwrap_err();
/// assert_eq!(e.to_string(), "invalid JSONPath at byte 2: leading zero");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// Byte offset of the problem.
    pub offset: usize,
    /// What is wrong.
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid JSONPath at byte {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for Error {}

/// A parsed JSONPath query.
///
/// ```
/// use stdkit_jsonquery::JsonPath;
/// let doc = stdkit_json::from_str(r#"{"store":{"book":[{"price":8},{"price":23}]}}"#).unwrap();
/// let p = JsonPath::parse("$.store.book[?@.price < 10].price").unwrap();
/// assert_eq!(p.query(&doc), [&stdkit_json::Value::from(8)]);
/// ```
#[derive(Debug, Clone)]
pub struct JsonPath(Query);

impl JsonPath {
    /// Parses and type-checks a query (RFC 9535 well-formedness and validity).
    ///
    /// ```
    /// assert!(stdkit_jsonquery::JsonPath::parse("$..a[?length(@) > 1]").is_ok());
    /// assert!(stdkit_jsonquery::JsonPath::parse("$[?length(@)]").is_err()); // not a test
    /// ```
    pub fn parse(query: &str) -> Result<JsonPath, Error> {
        parse::parse(query).map(JsonPath)
    }

    /// The selected values, in order.
    ///
    /// ```
    /// let doc = stdkit_json::from_str("[1, 2, 3, 4]").unwrap();
    /// let p = stdkit_jsonquery::JsonPath::parse("$[-2:]").unwrap();
    /// assert_eq!(p.query(&doc).len(), 2);
    /// ```
    pub fn query<'a>(&self, doc: &'a Value) -> Vec<&'a Value> {
        eval::query(&self.0, doc, doc)
    }

    /// The selected values with their normalized paths (`$['a'][0]`).
    ///
    /// ```
    /// let doc = stdkit_json::from_str(r#"{"a": [10, 20]}"#).unwrap();
    /// let p = stdkit_jsonquery::JsonPath::parse("$.a[1]").unwrap();
    /// assert_eq!(p.query_located(&doc)[0].0, "$['a'][1]");
    /// ```
    pub fn query_located<'a>(&self, doc: &'a Value) -> Vec<(String, &'a Value)> {
        eval::query_located(&self.0, doc)
    }
}

/// Parses `path` and returns the values it selects from `doc`.
///
/// ```
/// let doc = stdkit_json::from_str(r#"{"users":[{"name":"kim"},{"name":"lee"}]}"#).unwrap();
/// let names = stdkit_jsonquery::jsonpath(&doc, "$.users[*].name").unwrap();
/// assert_eq!(names, [&stdkit_json::Value::from("kim"), &stdkit_json::Value::from("lee")]);
/// ```
pub fn jsonpath<'a>(doc: &'a Value, path: &str) -> Result<Vec<&'a Value>, Error> {
    Ok(JsonPath::parse(path)?.query(doc))
}
