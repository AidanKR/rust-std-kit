//! JSON numbers.

use std::fmt;

#[derive(Clone, Copy, Debug)]
enum N {
    /// Any integer that fits in `i64`.
    Int(i64),
    /// Integers above `i64::MAX` only (keeps the representation canonical).
    UInt(u64),
    /// Always finite.
    Float(f64),
}

/// A JSON number: an integer (`i64` or `u64`) or a finite `f64`.
///
/// Integers and floats are kept apart, like Python's `int` and `float`:
/// `1` and `1.0` parse to different numbers and print differently.
///
/// ```
/// use stdkit_json::Number;
/// assert_eq!(Number::from_i64(-3).to_string(), "-3");
/// assert_eq!(Number::from_f64(1.0).unwrap().to_string(), "1.0");
/// assert_ne!(Number::from_i64(1), Number::from_f64(1.0).unwrap());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Number(N);

impl Number {
    /// Number from a signed integer.
    ///
    /// ```
    /// assert_eq!(stdkit_json::Number::from_i64(7).as_i64(), Some(7));
    /// ```
    pub fn from_i64(i: i64) -> Number {
        Number(N::Int(i))
    }

    /// Number from an unsigned integer.
    ///
    /// ```
    /// let n = stdkit_json::Number::from_u64(u64::MAX);
    /// assert_eq!(n.as_u64(), Some(u64::MAX));
    /// assert_eq!(n.as_i64(), None);
    /// ```
    pub fn from_u64(u: u64) -> Number {
        match i64::try_from(u) {
            Ok(i) => Number(N::Int(i)),
            Err(_) => Number(N::UInt(u)),
        }
    }

    /// Number from a float; `None` for NaN and infinities, which JSON cannot represent.
    ///
    /// ```
    /// use stdkit_json::Number;
    /// assert!(Number::from_f64(0.5).is_some());
    /// assert!(Number::from_f64(f64::NAN).is_none());
    /// ```
    pub fn from_f64(f: f64) -> Option<Number> {
        f.is_finite().then_some(Number(N::Float(f)))
    }

    /// True for integer numbers (no fraction or exponent in the source).
    ///
    /// ```
    /// use stdkit_json::from_str;
    /// assert!(from_str("10").unwrap().as_number().unwrap().is_integer());
    /// assert!(!from_str("1e1").unwrap().as_number().unwrap().is_integer());
    /// ```
    pub fn is_integer(&self) -> bool {
        !matches!(self.0, N::Float(_))
    }

    /// The value as `i64`, if it is an integer in range.
    ///
    /// ```
    /// use stdkit_json::Number;
    /// assert_eq!(Number::from_i64(-1).as_i64(), Some(-1));
    /// assert_eq!(Number::from_f64(2.0).unwrap().as_i64(), None);
    /// ```
    pub fn as_i64(&self) -> Option<i64> {
        match self.0 {
            N::Int(i) => Some(i),
            _ => None,
        }
    }

    /// The value as `u64`, if it is a non-negative integer.
    ///
    /// ```
    /// use stdkit_json::Number;
    /// assert_eq!(Number::from_i64(5).as_u64(), Some(5));
    /// assert_eq!(Number::from_i64(-5).as_u64(), None);
    /// ```
    pub fn as_u64(&self) -> Option<u64> {
        match self.0 {
            N::Int(i) => u64::try_from(i).ok(),
            N::UInt(u) => Some(u),
            N::Float(_) => None,
        }
    }

    /// The value as `f64` (integers above 2^53 lose precision).
    ///
    /// ```
    /// assert_eq!(stdkit_json::Number::from_i64(3).as_f64(), 3.0);
    /// ```
    pub fn as_f64(&self) -> f64 {
        match self.0 {
            N::Int(i) => i as f64,
            N::UInt(u) => u as f64,
            N::Float(f) => f,
        }
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Number) -> bool {
        match (self.0, other.0) {
            (N::Int(a), N::Int(b)) => a == b,
            (N::UInt(a), N::UInt(b)) => a == b,
            (N::Float(a), N::Float(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for Number {
    /// Integers print as-is; floats print like Python's `repr(float)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            N::Int(i) => write!(f, "{i}"),
            N::UInt(u) => write!(f, "{u}"),
            N::Float(x) => f.write_str(&python_float_repr(x)),
        }
    }
}

/// Formats a finite float the way Python's `repr(float)` does: shortest
/// round-trip digits, fixed notation when `-4 <= exponent < 16`, otherwise
/// `d.ddde±XX`.
fn python_float_repr(x: f64) -> String {
    // `{:e}` gives the shortest round-trip digit count, e.g. "-1.2345e-7", but
    // breaks exact ties upward. Python picks the nearest digits with ties to
    // even, which is what Rust's fixed-precision `{:.N e}` does; use that when
    // it still round-trips.
    let shortest = format!("{x:e}");
    let n_digits = shortest.split('e').next().map_or(1, |m| m.bytes().filter(u8::is_ascii_digit).count());
    let nearest = format!("{x:.prec$e}", prec = n_digits.saturating_sub(1));
    let sci = if nearest.parse::<f64>() == Ok(x) { nearest } else { shortest };
    let (mant, exp) = sci.split_once('e').expect("LowerExp always has 'e'");
    let exp: i32 = exp.parse().expect("LowerExp exponent is an integer");
    let (neg, mant) = match mant.strip_prefix('-') {
        Some(m) => (true, m),
        None => (false, mant),
    };
    let mut digits: String = mant.chars().filter(|&c| c != '.').collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let mut out = String::with_capacity(digits.len() + 8);
    if neg {
        out.push('-');
    }
    if (-4..16).contains(&exp) {
        if exp >= 0 {
            let int_len = exp as usize + 1;
            if digits.len() <= int_len {
                out.push_str(&digits);
                out.extend(std::iter::repeat_n('0', int_len - digits.len()));
                out.push_str(".0");
            } else {
                out.push_str(&digits[..int_len]);
                out.push('.');
                out.push_str(&digits[int_len..]);
            }
        } else {
            out.push_str("0.");
            out.extend(std::iter::repeat_n('0', (-exp - 1) as usize));
            out.push_str(&digits);
        }
    } else {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.unsigned_abs()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::python_float_repr as r;

    #[test]
    fn repr_matches_python_rules() {
        assert_eq!(r(0.0), "0.0");
        assert_eq!(r(-0.0), "-0.0");
        assert_eq!(r(1.5), "1.5");
        assert_eq!(r(100.0), "100.0");
        assert_eq!(r(1e15), "1000000000000000.0");
        assert_eq!(r(1e16), "1e+16");
        assert_eq!(r(1.2345678901234568e17), "1.2345678901234568e+17");
        assert_eq!(r(0.0001), "0.0001");
        assert_eq!(r(0.00001), "1e-05");
        assert_eq!(r(1.5e-7), "1.5e-07");
        assert_eq!(r(1e300), "1e+300");
        assert_eq!(r(5e-324), "5e-324");
        assert_eq!(r(0.1), "0.1");
        // exact ties: Python rounds half to even
        assert_eq!(r("3657173268063.65625".parse().unwrap()), "3657173268063.6562");
        assert_eq!(r("-2401998849561.53125".parse().unwrap()), "-2401998849561.5312");
    }
}
