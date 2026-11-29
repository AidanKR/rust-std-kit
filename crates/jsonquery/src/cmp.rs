//! JSON equality and number ordering shared by both query languages: numbers compare by
//! value (`1 == 1.0`), objects ignore member order.

use std::cmp::Ordering;

use stdkit_json::{Number, Value};

/// Order of two numbers by value; integers exactly, otherwise as `f64`.
pub(crate) fn num_cmp(a: &Number, b: &Number) -> Option<Ordering> {
    match (a.as_i64(), b.as_i64()) {
        (Some(x), Some(y)) => Some(x.cmp(&y)),
        _ => match (a.as_u64(), b.as_u64()) {
            (Some(x), Some(y)) if a.is_integer() && b.is_integer() => Some(x.cmp(&y)),
            _ => a.as_f64().partial_cmp(&b.as_f64()),
        },
    }
}

/// Deep equality with numbers compared by value and objects as unordered member sets.
pub(crate) fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => num_cmp(x, y) == Some(Ordering::Equal),
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w))),
        _ => false,
    }
}
