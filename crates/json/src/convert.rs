//! Typed conversion between Rust values and [`Value`].

use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

use crate::error::{Error, Result};
use crate::{Map, Value};

/// Converts a Rust value into a [`Value`].
///
/// ```
/// use stdkit_json::{encode, Map, ToJson, Value};
/// struct Point { x: i32, y: i32 }
/// impl ToJson for Point {
///     fn to_json(&self) -> Value {
///         let mut m = Map::new();
///         m.insert("x", self.x);
///         m.insert("y", self.y);
///         m.into()
///     }
/// }
/// assert_eq!(encode(&Point { x: 1, y: -2 }), r#"{"x":1,"y":-2}"#);
/// ```
pub trait ToJson {
    /// Builds the JSON value.
    fn to_json(&self) -> Value;
}

/// Builds a Rust value from a [`Value`].
///
/// ```
/// use stdkit_json::{decode, FromJson, Result, Value};
/// #[derive(Debug, PartialEq)]
/// struct Point { x: i32, y: i32, label: Option<String> }
/// impl FromJson for Point {
///     fn from_json(v: &Value) -> Result<Self> {
///         let m = stdkit_json::expect_object(v)?;
///         Ok(Point { x: m.decode_field("x")?, y: m.decode_field("y")?, label: m.decode_field("label")? })
///     }
/// }
/// let p: Point = decode(r#"{"x":1,"y":2}"#).unwrap();
/// assert_eq!(p, Point { x: 1, y: 2, label: None });
/// assert!(decode::<Point>(r#"{"x":1}"#).is_err());
/// ```
pub trait FromJson: Sized {
    /// Converts, failing with [`ErrorKind::Conversion`](crate::ErrorKind::Conversion) on shape mismatch.
    fn from_json(v: &Value) -> Result<Self>;
}

/// Encodes any [`ToJson`] value as compact JSON (Go `json.Marshal`).
///
/// ```
/// assert_eq!(stdkit_json::encode(&vec![Some(1), None]), "[1,null]");
/// ```
pub fn encode<T: ToJson + ?Sized>(value: &T) -> String {
    crate::to_string(&value.to_json())
}

/// Parses text and converts it to `T` (Go `json.Unmarshal`).
///
/// ```
/// use std::collections::BTreeMap;
/// let m: BTreeMap<String, Vec<u8>> = stdkit_json::decode(r#"{"a":[1,2]}"#).unwrap();
/// assert_eq!(m["a"], [1, 2]);
/// assert!(stdkit_json::decode::<Vec<u8>>("[256]").is_err());
/// ```
pub fn decode<T: FromJson>(text: &str) -> Result<T> {
    T::from_json(&crate::from_str(text)?)
}

/// Returns the object map or a conversion error naming the actual type.
///
/// ```
/// let v = stdkit_json::from_str("[]").unwrap();
/// let err = stdkit_json::expect_object(&v).unwrap_err();
/// assert_eq!(err.to_string(), "expected object, found array");
/// ```
pub fn expect_object(v: &Value) -> Result<&Map> {
    v.as_object().ok_or_else(|| mismatch("object", v))
}

fn mismatch(expected: &str, found: &Value) -> Error {
    Error::conversion(format!("expected {expected}, found {}", found.type_name()))
}

impl Map {
    /// Converts member `key`. A missing key is treated as `null`, so
    /// `Option<T>` fields may be absent while required fields report an error.
    ///
    /// ```
    /// let v = stdkit_json::from_str(r#"{"n": 3}"#).unwrap();
    /// let m = v.as_object().unwrap();
    /// assert_eq!(m.decode_field::<u32>("n").unwrap(), 3);
    /// assert_eq!(m.decode_field::<Option<u32>>("z").unwrap(), None);
    /// assert_eq!(m.decode_field::<u32>("z").unwrap_err().to_string(), "field \"z\": expected u32, found null");
    /// ```
    pub fn decode_field<T: FromJson>(&self, key: &str) -> Result<T> {
        let v = self.get(key).unwrap_or(&Value::Null);
        T::from_json(v).map_err(|e| Error::conversion(format!("field {key:?}: {e}")))
    }
}

impl ToJson for Value {
    fn to_json(&self) -> Value {
        self.clone()
    }
}

impl FromJson for Value {
    fn from_json(v: &Value) -> Result<Self> {
        Ok(v.clone())
    }
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn to_json(&self) -> Value {
        (**self).to_json()
    }
}

impl ToJson for bool {
    fn to_json(&self) -> Value {
        Value::Bool(*self)
    }
}

impl FromJson for bool {
    fn from_json(v: &Value) -> Result<Self> {
        v.as_bool().ok_or_else(|| mismatch("bool", v))
    }
}

macro_rules! int_impls {
    ($($t:ty),*) => {$(
        impl ToJson for $t {
            fn to_json(&self) -> Value {
                Value::from(*self)
            }
        }
        impl FromJson for $t {
            fn from_json(v: &Value) -> Result<Self> {
                let n = v.as_number().filter(|n| n.is_integer())
                    .ok_or_else(|| mismatch(stringify!($t), v))?;
                let converted = match n.as_i64() {
                    Some(i) => <$t>::try_from(i).ok(),
                    None => n.as_u64().and_then(|u| <$t>::try_from(u).ok()),
                };
                converted.ok_or_else(|| Error::conversion(
                    format!("{} out of range for {}", n, stringify!($t))))
            }
        }
    )*};
}
int_impls!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl ToJson for f64 {
    /// NaN and infinities become `null`.
    fn to_json(&self) -> Value {
        Value::from(*self)
    }
}

impl FromJson for f64 {
    /// Accepts any number, integers included.
    fn from_json(v: &Value) -> Result<Self> {
        v.as_f64().ok_or_else(|| mismatch("f64", v))
    }
}

impl ToJson for f32 {
    fn to_json(&self) -> Value {
        Value::from(*self)
    }
}

impl FromJson for f32 {
    fn from_json(v: &Value) -> Result<Self> {
        v.as_f64().map(|f| f as f32).ok_or_else(|| mismatch("f32", v))
    }
}

impl ToJson for str {
    fn to_json(&self) -> Value {
        Value::from(self)
    }
}

impl ToJson for String {
    fn to_json(&self) -> Value {
        Value::from(self.as_str())
    }
}

impl FromJson for String {
    fn from_json(v: &Value) -> Result<Self> {
        v.as_str().map(str::to_owned).ok_or_else(|| mismatch("string", v))
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn to_json(&self) -> Value {
        self.as_ref().map_or(Value::Null, ToJson::to_json)
    }
}

impl<T: FromJson> FromJson for Option<T> {
    /// `null` → `None`, anything else → `Some(T)`.
    fn from_json(v: &Value) -> Result<Self> {
        if v.is_null() { Ok(None) } else { T::from_json(v).map(Some) }
    }
}

impl<T: ToJson> ToJson for [T] {
    fn to_json(&self) -> Value {
        Value::Array(self.iter().map(ToJson::to_json).collect())
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self) -> Value {
        self.as_slice().to_json()
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn from_json(v: &Value) -> Result<Self> {
        let items = v.as_array().ok_or_else(|| mismatch("array", v))?;
        items
            .iter()
            .enumerate()
            .map(|(i, x)| T::from_json(x).map_err(|e| Error::conversion(format!("index {i}: {e}"))))
            .collect()
    }
}

fn map_from_json<T: FromJson, C: FromIterator<(String, T)>>(v: &Value) -> Result<C> {
    expect_object(v)?
        .iter()
        .map(|(k, x)| {
            T::from_json(x)
                .map(|t| (k.to_owned(), t))
                .map_err(|e| Error::conversion(format!("field {k:?}: {e}")))
        })
        .collect()
}

impl<T: ToJson> ToJson for BTreeMap<String, T> {
    fn to_json(&self) -> Value {
        Value::Object(self.iter().map(|(k, v)| (k.as_str(), v.to_json())).collect())
    }
}

impl<T: FromJson> FromJson for BTreeMap<String, T> {
    fn from_json(v: &Value) -> Result<Self> {
        map_from_json(v)
    }
}

impl<T: ToJson, S: BuildHasher> ToJson for HashMap<String, T, S> {
    /// Key order follows the `HashMap`'s iteration order.
    fn to_json(&self) -> Value {
        Value::Object(self.iter().map(|(k, v)| (k.as_str(), v.to_json())).collect())
    }
}

impl<T: FromJson, S: BuildHasher + Default> FromJson for HashMap<String, T, S> {
    fn from_json(v: &Value) -> Result<Self> {
        map_from_json(v)
    }
}
