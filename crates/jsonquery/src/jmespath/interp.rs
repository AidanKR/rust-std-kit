//! Tree interpreter, as jmespath.py 1.1.0's `TreeInterpreter` (Python truthiness, slices,
//! projections that drop nulls).

use std::borrow::Cow;
use std::cmp::Ordering;

use stdkit_json::{Map, Value};

use super::functions::{call, Arg};
use super::parser::{Ast, Cmp};
use super::{Error, ErrorKind};
use crate::cmp::{json_eq, num_cmp};

type R = Result<Value, Error>;

/// jmespath.py `_is_false`: `""`, `[]`, `{}`, null and false.
pub(crate) fn is_false(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        _ => false,
    }
}

/// Python `slice(start, stop, step).indices(len)` iteration.
fn slice(len: usize, start: Option<i64>, stop: Option<i64>, step: Option<i64>) -> Result<Vec<usize>, Error> {
    let step = step.unwrap_or(1) as i128;
    if step == 0 {
        return Err(Error { kind: ErrorKind::InvalidValue, message: "slice step cannot be zero".into() });
    }
    let len = len as i128;
    let (lower, upper) = if step < 0 { (-1, len - 1) } else { (0, len) };
    let fix = |v: Option<i64>, default: i128| match v {
        None => default,
        Some(v) => {
            let mut v = v as i128;
            if v < 0 {
                v += len;
                if v < lower {
                    v = lower;
                }
            } else if v > upper {
                v = upper;
            }
            v
        }
    };
    let start = fix(start, if step < 0 { upper } else { lower });
    let stop = fix(stop, if step < 0 { lower } else { upper });
    let mut out = Vec::new();
    let mut i = start;
    while (step > 0 && i < stop) || (step < 0 && i > stop) {
        out.push(i as usize);
        i += step;
    }
    Ok(out)
}

fn compare(op: Cmp, a: &Value, b: &Value) -> Value {
    let eq = |a: &Value, b: &Value| json_eq(a, b);
    match op {
        Cmp::Eq => return Value::Bool(eq(a, b)),
        Cmp::Ne => return Value::Bool(!eq(a, b)),
        _ => {}
    }
    let ord = match (a, b) {
        (Value::Number(x), Value::Number(y)) => num_cmp(x, y),
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        _ => None,
    };
    let Some(ord) = ord else { return Value::Null };
    Value::Bool(match op {
        Cmp::Lt => ord == Ordering::Less,
        Cmp::Le => ord != Ordering::Greater,
        Cmp::Gt => ord == Ordering::Greater,
        _ => ord != Ordering::Less,
    })
}

type C<'a> = Result<Cow<'a, Value>, Error>;

fn collect_non_null<'a>(items: impl Iterator<Item = C<'a>>) -> R {
    let mut out = Vec::new();
    for v in items {
        let v = v?;
        if !v.is_null() {
            out.push(v.into_owned());
        }
    }
    Ok(Value::Array(out))
}

pub(crate) fn eval(ast: &Ast, v: &Value) -> R {
    eval_ref(ast, v).map(Cow::into_owned)
}

/// Evaluates without copying parts of the input that are passed through unchanged.
pub(crate) fn eval_ref<'a>(ast: &Ast, v: &'a Value) -> C<'a> {
    let owned = |x: Value| -> C<'a> { Ok(Cow::Owned(x)) };
    match ast {
        Ast::Identity | Ast::Current => Ok(Cow::Borrowed(v)),
        Ast::Field(k) => Ok(match v {
            Value::Object(m) => m.get(k).map_or(Cow::Owned(Value::Null), Cow::Borrowed),
            _ => Cow::Owned(Value::Null),
        }),
        Ast::Literal(l) => owned(l.clone()),
        Ast::Subexpr(children) | Ast::IndexExpr(children) => {
            let mut cur = Cow::Borrowed(v);
            for c in children {
                cur = match cur {
                    Cow::Borrowed(b) => eval_ref(c, b)?,
                    Cow::Owned(o) => Cow::Owned(eval_ref(c, &o)?.into_owned()),
                };
            }
            Ok(cur)
        }
        Ast::Index(i) => Ok(match v {
            Value::Array(a) => {
                let k = if *i < 0 { a.len() as i128 + *i as i128 } else { *i as i128 };
                if k >= 0 && (k as usize) < a.len() { Cow::Borrowed(&a[k as usize]) } else { Cow::Owned(Value::Null) }
            }
            _ => Cow::Owned(Value::Null),
        }),
        Ast::Slice(s, e, st) => match v {
            Value::Array(a) => owned(Value::Array(slice(a.len(), *s, *e, *st)?.into_iter().map(|k| a[k].clone()).collect())),
            _ => owned(Value::Null),
        },
        Ast::Projection(left, right) => match eval_ref(left, v)? {
            Cow::Borrowed(Value::Array(a)) => owned(collect_non_null(a.iter().map(|e| eval_ref(right, e)))?),
            Cow::Owned(Value::Array(a)) => owned(collect_non_null(a.iter().map(|e| eval_ref(right, e).map(|c| Cow::Owned(c.into_owned()))))?),
            _ => owned(Value::Null),
        },
        Ast::ValueProjection(left, right) => match eval_ref(left, v)? {
            Cow::Borrowed(Value::Object(m)) => owned(collect_non_null(m.values().map(|e| eval_ref(right, e)))?),
            Cow::Owned(Value::Object(m)) => owned(collect_non_null(m.values().map(|e| eval_ref(right, e).map(|c| Cow::Owned(c.into_owned()))))?),
            _ => owned(Value::Null),
        },
        Ast::FilterProjection(left, right, cond) => {
            let base = eval_ref(left, v)?;
            let Value::Array(a) = base.as_ref() else { return owned(Value::Null) };
            let mut out = Vec::new();
            for e in a {
                let c = eval_ref(cond, e)?;
                if !is_false(&c) {
                    let r = eval_ref(right, e)?;
                    if !r.is_null() {
                        out.push(r.into_owned());
                    }
                }
            }
            owned(Value::Array(out))
        }
        Ast::Flatten(inner) => {
            let base = eval_ref(inner, v)?;
            let Value::Array(a) = base.as_ref() else { return owned(Value::Null) };
            let mut out = Vec::new();
            for e in a {
                match e {
                    Value::Array(x) => out.extend(x.iter().cloned()),
                    x => out.push(x.clone()),
                }
            }
            owned(Value::Array(out))
        }
        Ast::Pipe(a, b) => match eval_ref(a, v)? {
            Cow::Borrowed(x) => eval_ref(b, x),
            Cow::Owned(x) => owned(eval_ref(b, &x)?.into_owned()),
        },
        Ast::Or(a, b) => {
            let l = eval_ref(a, v)?;
            if is_false(&l) { eval_ref(b, v) } else { Ok(l) }
        }
        Ast::And(a, b) => {
            let l = eval_ref(a, v)?;
            if is_false(&l) { Ok(l) } else { eval_ref(b, v) }
        }
        Ast::Not(a) => {
            let r = eval_ref(a, v)?;
            // Python `not x` with numbers always false (jmespath.py makes `!0` false too)
            owned(Value::Bool(!matches!(r.as_ref(), Value::Number(_)) && is_false(&r)))
        }
        Ast::Compare(op, a, b) => {
            let (x, y) = (eval_ref(a, v)?, eval_ref(b, v)?);
            owned(compare(*op, &x, &y))
        }
        Ast::MultiList(items) => {
            if v.is_null() {
                return owned(Value::Null);
            }
            owned(Value::Array(items.iter().map(|x| eval(x, v)).collect::<Result<_, _>>()?))
        }
        Ast::MultiHash(pairs) => {
            if v.is_null() {
                return owned(Value::Null);
            }
            let mut m = Map::new();
            for (k, x) in pairs {
                m.insert(k.clone(), eval(x, v)?);
            }
            owned(Value::Object(m))
        }
        Ast::Function(name, args) => {
            let mut resolved = Vec::with_capacity(args.len());
            for a in args {
                resolved.push(match a {
                    Ast::Expref(e) => Arg::Expr(e),
                    other => Arg::Value(eval_ref(other, v)?),
                });
            }
            owned(call(name, resolved)?)
        }
        // An expression reference outside a function argument has no JSON value.
        Ast::Expref(_) => owned(Value::Null),
    }
}
