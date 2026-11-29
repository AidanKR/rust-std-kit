//! The 26 built-in functions with jmespath.py 1.1.0's signatures, type checks and Python
//! number behaviour (ints stay ints, `avg` divides to a float, `ceil`/`floor` give ints).

use std::borrow::Cow;
use std::cmp::Ordering;

use stdkit_json::{Map, Number, SerializeOptions, Value};

use super::interp::eval;
use super::parser::Ast;
use super::{Error, ErrorKind};
use crate::cmp::{json_eq, num_cmp};

pub(crate) enum Arg<'a, 'v> {
    Value(Cow<'v, Value>),
    Expr(&'a Ast),
}

type R = Result<Value, Error>;

fn err(kind: ErrorKind, message: String) -> Error {
    Error { kind, message }
}

fn type_err(f: &str, what: &str) -> Error {
    err(ErrorKind::InvalidType, format!("{f}() expected {what}"))
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn int(i: i64) -> Value {
    Value::Number(Number::from_i64(i))
}

fn float(f: f64) -> Value {
    Number::from_f64(f).map_or(Value::Null, Value::Number)
}

/// A Python number result that is an int when it fits.
fn int_of_f64(f: f64) -> Value {
    if f.is_finite() && f.abs() < 9.2e18 { int(f as i64) } else { float(f) }
}

/// Python `sum`: left to right, int until the first float.
fn sum(a: &[Value]) -> Value {
    let (mut i, mut f, mut is_float) = (0i128, 0.0f64, false);
    for v in a {
        let Value::Number(n) = v else { continue };
        match (is_float, n.as_i64()) {
            (false, Some(x)) if n.is_integer() => i += x as i128,
            (false, _) => {
                is_float = true;
                f = i as f64 + n.as_f64();
            }
            (true, _) => f += n.as_f64(),
        }
    }
    if is_float {
        float(f)
    } else if let Ok(x) = i64::try_from(i) {
        int(x)
    } else {
        float(i as f64)
    }
}

/// Python `int(s)` then `float(s)` on a string, as `to_number` does.
fn parse_number(s: &str) -> Value {
    let t = s.trim();
    let digits_ok = |d: &str| !d.is_empty() && !d.starts_with('_') && !d.ends_with('_') && !d.contains("__") && d.bytes().all(|c| c.is_ascii_digit() || c == b'_');
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits_ok(body) {
        let clean: String = t.chars().filter(|&c| c != '_').collect();
        if let Ok(i) = clean.parse::<i64>() {
            return int(i);
        }
        return clean.parse::<f64>().map_or(Value::Null, float);
    }
    if t.contains("__") || t.starts_with('_') || t.ends_with('_') || t.contains("_.") || t.contains("._") {
        return Value::Null;
    }
    let clean: String = t.chars().filter(|&c| c != '_').collect();
    clean.parse::<f64>().map_or(Value::Null, float)
}

fn cmp_values(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => num_cmp(x, y).unwrap_or(Ordering::Equal),
        (Value::String(x), Value::String(y)) => x.cmp(y),
        _ => Ordering::Equal,
    }
}

/// Elements all numbers, or all strings (decided by the first), as `array-number` / `array-string`.
fn homogeneous<'a>(f: &str, v: &'a Value, allow_numbers: bool, allow_strings: bool) -> Result<&'a [Value], Error> {
    let Value::Array(a) = v else { return Err(type_err(f, "an array")) };
    if let Some(first) = a.first() {
        let kind = type_name(first);
        let ok = (kind == "number" && allow_numbers) || (kind == "string" && allow_strings);
        if !ok || a.iter().any(|x| type_name(x) != kind) {
            return Err(type_err(f, "an array of numbers or strings"));
        }
    }
    Ok(a)
}

fn key_of(f: &str, e: &Ast, x: &Value, allowed: &[&str]) -> R {
    let k = eval(e, x)?;
    if !allowed.contains(&type_name(&k)) {
        return Err(type_err(f, "the expression to give numbers or strings"));
    }
    Ok(k)
}

fn arity(name: &str, n: usize, want: usize, variadic: bool) -> Result<(), Error> {
    if (variadic && n < want) || (!variadic && n != want) {
        return Err(err(ErrorKind::InvalidArity, format!("{name}() takes {want} argument(s), got {n}")));
    }
    Ok(())
}

pub(crate) fn call(name: &str, mut args: Vec<Arg<'_, '_>>) -> R {
    let (want, variadic) = match name {
        "abs" | "avg" | "ceil" | "floor" | "keys" | "length" | "max" | "min" | "reverse" | "sort" | "sum" | "to_array" | "to_string" | "to_number"
        | "type" | "values" => (1, false),
        "contains" | "ends_with" | "starts_with" | "join" | "map" | "max_by" | "min_by" | "sort_by" => (2, false),
        "merge" | "not_null" => (1, true),
        _ => return Err(err(ErrorKind::UnknownFunction, format!("unknown function: {name}()"))),
    };
    arity(name, args.len(), want, variadic)?;
    let expr_at = match name {
        "map" => Some(0),
        "max_by" | "min_by" | "sort_by" => Some(1),
        _ => None,
    };
    let mut expr: Option<&Ast> = None;
    let mut vals: Vec<Cow<'_, Value>> = Vec::with_capacity(args.len());
    for (k, a) in args.drain(..).enumerate() {
        match (a, expr_at == Some(k)) {
            (Arg::Expr(e), true) => expr = Some(e),
            (Arg::Value(_), true) => return Err(type_err(name, "an expression reference")),
            (Arg::Expr(_), false) if k < want => return Err(type_err(name, "a value, not an expression reference")),
            (Arg::Expr(_), false) => vals.push(Cow::Owned(Value::Null)),
            (Arg::Value(v), false) => vals.push(v),
        }
    }
    let v0 = vals.first().map(|c| c.as_ref());
    let num = |v: Option<&Value>| match v {
        Some(Value::Number(n)) => Ok(*n),
        _ => Err(type_err(name, "a number")),
    };
    let string = |v: Option<&Value>| match v {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(type_err(name, "a string")),
    };
    Ok(match name {
        "abs" => {
            let n = num(v0)?;
            match n.as_i64() {
                Some(i) if n.is_integer() => int_or_float_abs(i),
                _ => float(n.as_f64().abs()),
            }
        }
        "avg" => {
            let a = homogeneous(name, &vals[0], true, false)?;
            if a.is_empty() {
                Value::Null
            } else {
                let s = sum(a);
                float(s.as_number().map_or(0.0, |n| n.as_f64()) / a.len() as f64)
            }
        }
        "ceil" | "floor" => {
            let n = num(v0)?;
            if n.is_integer() {
                Value::Number(n)
            } else if name == "ceil" {
                int_of_f64(n.as_f64().ceil())
            } else {
                int_of_f64(n.as_f64().floor())
            }
        }
        "contains" => match vals[0].as_ref() {
            Value::Array(a) => Value::Bool(a.iter().any(|x| json_eq(x, &vals[1]))),
            Value::String(s) => Value::Bool(matches!(vals[1].as_ref(), Value::String(t) if s.contains(t.as_str()))),
            _ => return Err(type_err(name, "an array or a string")),
        },
        "ends_with" => Value::Bool(string(v0)?.ends_with(&string(vals.get(1).map(|c| c.as_ref()))?)),
        "starts_with" => Value::Bool(string(v0)?.starts_with(&string(vals.get(1).map(|c| c.as_ref()))?)),
        "join" => {
            let sep = string(v0)?;
            let Value::Array(a) = vals[1].as_ref() else { return Err(type_err(name, "an array of strings")) };
            let parts: Vec<&str> = a.iter().map(|x| x.as_str().ok_or_else(|| type_err(name, "an array of strings"))).collect::<Result<_, _>>()?;
            Value::String(parts.join(&sep))
        }
        "keys" | "values" => match vals[0].as_ref() {
            Value::Object(m) if name == "keys" => Value::Array(m.keys().map(|k| Value::String(k.to_string())).collect()),
            Value::Object(m) => Value::Array(m.values().cloned().collect()),
            _ => return Err(type_err(name, "an object")),
        },
        "length" => match vals[0].as_ref() {
            Value::String(s) => int(s.chars().count() as i64),
            Value::Array(a) => int(a.len() as i64),
            Value::Object(m) => int(m.len() as i64),
            _ => return Err(type_err(name, "a string, array or object")),
        },
        "map" => {
            let Value::Array(a) = vals[0].as_ref() else { return Err(type_err(name, "an array")) };
            let e = expr.expect("checked");
            Value::Array(a.iter().map(|x| eval(e, x)).collect::<Result<_, _>>()?)
        }
        "max" | "min" => {
            let a = homogeneous(name, &vals[0], true, true)?;
            let want = if name == "max" { Ordering::Greater } else { Ordering::Less };
            let mut best: Option<&Value> = None;
            for x in a {
                if best.is_none_or(|b| cmp_values(x, b) == want) {
                    best = Some(x);
                }
            }
            best.cloned().unwrap_or(Value::Null)
        }
        "max_by" | "min_by" => {
            let Value::Array(a) = vals[0].as_ref() else { return Err(type_err(name, "an array")) };
            let e = expr.expect("checked");
            let want = if name == "max_by" { Ordering::Greater } else { Ordering::Less };
            let mut best: Option<(&Value, Value)> = None;
            for x in a {
                let k = key_of(name, e, x, &["number", "string"])?;
                let better = match &best {
                    None => true,
                    Some((_, bk)) => {
                        if type_name(&k) != type_name(bk) {
                            return Err(type_err(name, "keys of one type"));
                        }
                        cmp_values(&k, bk) == want
                    }
                };
                if better {
                    best = Some((x, k));
                }
            }
            best.map_or(Value::Null, |b| b.0.clone())
        }
        "merge" => {
            let mut m = Map::new();
            for (k, v) in vals.iter().enumerate() {
                match v.as_ref() {
                    Value::Object(o) => o.iter().for_each(|(key, val)| {
                        m.insert(key, val.clone());
                    }),
                    _ if k == 0 => return Err(type_err(name, "objects")),
                    _ => return Err(type_err(name, "objects")),
                }
            }
            Value::Object(m)
        }
        "not_null" => vals.into_iter().find(|v| !v.is_null()).map_or(Value::Null, Cow::into_owned),
        "reverse" => match vals[0].as_ref() {
            Value::String(s) => Value::String(s.chars().rev().collect()),
            Value::Array(a) => Value::Array(a.iter().rev().cloned().collect()),
            _ => return Err(type_err(name, "an array or a string")),
        },
        "sort" => {
            let mut a = homogeneous(name, &vals[0], true, true)?.to_vec();
            a.sort_by(cmp_values);
            Value::Array(a)
        }
        "sort_by" => {
            let Value::Array(a) = vals[0].as_ref() else { return Err(type_err(name, "an array")) };
            if a.is_empty() {
                return Ok(Value::Array(Vec::new()));
            }
            let e = expr.expect("checked");
            let first = key_of(name, e, &a[0], &["number", "string"])?;
            let kind = type_name(&first);
            let mut keyed: Vec<(Value, &Value)> = Vec::with_capacity(a.len());
            for x in a {
                keyed.push((key_of(name, e, x, &[kind])?, x));
            }
            keyed.sort_by(|p, q| cmp_values(&p.0, &q.0));
            Value::Array(keyed.into_iter().map(|p| p.1.clone()).collect())
        }
        "sum" => sum(homogeneous(name, &vals[0], true, false)?),
        "to_array" => match vals.pop().expect("one").into_owned() {
            Value::Array(a) => Value::Array(a),
            v => Value::Array(vec![v]),
        },
        "to_string" => match vals.pop().expect("one").into_owned() {
            Value::String(s) => Value::String(s),
            v => Value::String(stdkit_json::to_string_with(&v, &SerializeOptions::default().with_separators(",", ":"))),
        },
        "to_number" => match vals[0].as_ref() {
            Value::Number(n) => Value::Number(*n),
            Value::String(s) => parse_number(s),
            _ => Value::Null,
        },
        "type" => Value::String(type_name(&vals[0]).to_string()),
        _ => unreachable!("listed above"),
    })
}

fn int_or_float_abs(i: i64) -> Value {
    match i.checked_abs() {
        Some(a) => int(a),
        None => float((i as f64).abs()),
    }
}
