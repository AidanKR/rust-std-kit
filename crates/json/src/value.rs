//! The dynamic JSON value type.

use std::fmt;

use crate::{Map, Number};

/// Any JSON value.
///
/// ```
/// use stdkit_json::{from_str, Value};
/// let v = from_str(r#"{"name": "kit", "tags": ["a", "b"], "n": 1.5, "ok": true, "x": null}"#).unwrap();
/// assert_eq!(v["name"], "kit");
/// assert_eq!(v["tags"][1], "b");
/// assert_eq!(v["n"].as_f64(), Some(1.5));
/// assert_eq!(v["ok"], true);
/// assert!(v["x"].is_null());
/// assert!(v["missing"].is_null()); // indexing never panics
/// assert!(matches!(v, Value::Object(_)));
/// ```
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    /// `null`.
    #[default]
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object (insertion-ordered).
    Object(Map),
}

static NULL: Value = Value::Null;

impl Value {
    /// True for `null`.
    ///
    /// ```
    /// assert!(stdkit_json::Value::Null.is_null());
    /// ```
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// The bool, if this is a bool.
    ///
    /// ```
    /// assert_eq!(stdkit_json::Value::from(true).as_bool(), Some(true));
    /// ```
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The number, if this is a number.
    ///
    /// ```
    /// assert!(stdkit_json::Value::from(2).as_number().is_some());
    /// ```
    pub fn as_number(&self) -> Option<&Number> {
        match self {
            Value::Number(n) => Some(n),
            _ => None,
        }
    }

    /// The integer as `i64`, if this is an integer number in range.
    ///
    /// ```
    /// use stdkit_json::Value;
    /// assert_eq!(Value::from(-4).as_i64(), Some(-4));
    /// assert_eq!(Value::from(4.5).as_i64(), None);
    /// ```
    pub fn as_i64(&self) -> Option<i64> {
        self.as_number().and_then(Number::as_i64)
    }

    /// The integer as `u64`, if this is a non-negative integer.
    ///
    /// ```
    /// assert_eq!(stdkit_json::Value::from(4u64).as_u64(), Some(4));
    /// ```
    pub fn as_u64(&self) -> Option<u64> {
        self.as_number().and_then(Number::as_u64)
    }

    /// Any number as `f64`.
    ///
    /// ```
    /// use stdkit_json::Value;
    /// assert_eq!(Value::from(3).as_f64(), Some(3.0));
    /// assert_eq!(Value::from("3").as_f64(), None);
    /// ```
    pub fn as_f64(&self) -> Option<f64> {
        self.as_number().map(Number::as_f64)
    }

    /// The string, if this is a string.
    ///
    /// ```
    /// assert_eq!(stdkit_json::Value::from("hi").as_str(), Some("hi"));
    /// ```
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The elements, if this is an array.
    ///
    /// ```
    /// let v = stdkit_json::from_str("[1,2]").unwrap();
    /// assert_eq!(v.as_array().map(Vec::len), Some(2));
    /// ```
    pub fn as_array(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Mutable elements, if this is an array.
    ///
    /// ```
    /// let mut v = stdkit_json::from_str("[1]").unwrap();
    /// v.as_array_mut().unwrap().push(2.into());
    /// assert_eq!(v.to_string(), "[1,2]");
    /// ```
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The map, if this is an object.
    ///
    /// ```
    /// let v = stdkit_json::from_str(r#"{"a":1}"#).unwrap();
    /// assert!(v.as_object().unwrap().contains_key("a"));
    /// ```
    pub fn as_object(&self) -> Option<&Map> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Mutable map, if this is an object.
    ///
    /// ```
    /// let mut v = stdkit_json::from_str("{}").unwrap();
    /// v.as_object_mut().unwrap().insert("k", "v");
    /// assert_eq!(v.to_string(), r#"{"k":"v"}"#);
    /// ```
    pub fn as_object_mut(&mut self) -> Option<&mut Map> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Object member lookup; `None` if missing or not an object.
    ///
    /// ```
    /// let v = stdkit_json::from_str(r#"{"a":1}"#).unwrap();
    /// assert!(v.get("a").is_some());
    /// assert!(v.get("b").is_none());
    /// ```
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object().and_then(|m| m.get(key))
    }

    /// Name of the JSON type: `"null"`, `"bool"`, `"number"`, `"string"`, `"array"`, `"object"`.
    ///
    /// ```
    /// assert_eq!(stdkit_json::Value::from(vec![1]).type_name(), "array");
    /// ```
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }
}

impl std::ops::Index<&str> for Value {
    type Output = Value;
    /// Object member, or `Null` if missing or not an object.
    fn index(&self, key: &str) -> &Value {
        self.get(key).unwrap_or(&NULL)
    }
}

impl std::ops::Index<usize> for Value {
    type Output = Value;
    /// Array element, or `Null` if out of range or not an array.
    fn index(&self, i: usize) -> &Value {
        self.as_array().and_then(|a| a.get(i)).unwrap_or(&NULL)
    }
}

impl fmt::Display for Value {
    /// Compact JSON, same as [`to_string`](crate::to_string).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::to_string(self))
    }
}

macro_rules! from_int {
    ($ctor:ident as $wide:ty: $($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(x: $t) -> Value {
                Value::Number(Number::$ctor(x as $wide))
            }
        }
    )*};
}
from_int!(from_i64 as i64: i8, i16, i32, i64, isize);
from_int!(from_u64 as u64: u8, u16, u32, u64, usize);

impl From<f64> for Value {
    /// Finite floats become numbers; NaN and infinities become `Null`
    /// (as JavaScript's `JSON.stringify` does).
    fn from(x: f64) -> Value {
        Number::from_f64(x).map_or(Value::Null, Value::Number)
    }
}

impl From<f32> for Value {
    fn from(x: f32) -> Value {
        Value::from(f64::from(x))
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::String(s.to_owned())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::String(s)
    }
}

impl From<Number> for Value {
    fn from(n: Number) -> Value {
        Value::Number(n)
    }
}

impl From<Map> for Value {
    fn from(m: Map) -> Value {
        Value::Object(m)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Value {
        Value::Array(v.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(o: Option<T>) -> Value {
        o.map_or(Value::Null, Into::into)
    }
}

impl<T: Into<Value>> FromIterator<T> for Value {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Value {
        Value::Array(iter.into_iter().map(Into::into).collect())
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other.as_str())
    }
}

impl PartialEq<bool> for Value {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}

impl PartialEq<i32> for Value {
    fn eq(&self, other: &i32) -> bool {
        self.as_i64() == Some(i64::from(*other))
    }
}

impl PartialEq<i64> for Value {
    fn eq(&self, other: &i64) -> bool {
        self.as_i64() == Some(*other)
    }
}

impl PartialEq<u64> for Value {
    fn eq(&self, other: &u64) -> bool {
        self.as_u64() == Some(*other)
    }
}

impl PartialEq<f64> for Value {
    /// Compares against float numbers only (`Value` integer `1` != `1.0`).
    fn eq(&self, other: &f64) -> bool {
        matches!(self, Value::Number(n) if !n.is_integer() && n.as_f64() == *other)
    }
}
