use std::fmt;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Value {
    Number(f64),
    String(String),
    Bool(bool),
    List(Vec<Value>),
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.scratch_equals(other)
    }
}

impl Value {
    pub fn to_f64(&self) -> f64 {
        match self {
            Value::Number(n) => {
                if n.is_nan() {
                    0.0
                } else {
                    *n
                }
            }
            Value::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return 0.0;
                }
                let n = trimmed.parse::<f64>();
                match n {
                    Ok(v) if v.is_nan() => 0.0,
                    Ok(v) => v,
                    Err(_) => 0.0,
                }
            }
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::List(_) => 0.0,
        }
    }

    pub fn to_bool(&self) -> bool {
        match self {
            Value::Number(n) => {
                if n.is_nan() {
                    false
                } else {
                    *n != 0.0
                }
            }
            Value::String(s) => {
                let lower = s.to_lowercase();
                !(s.is_empty() || lower == "0" || lower == "false")
            }
            Value::Bool(b) => *b,
            Value::List(v) => !v.is_empty(),
        }
    }

    pub fn to_scratch_string(&self) -> String {
        match self {
            Value::Number(n) => js_number_to_string(*n),
            Value::String(s) => s.clone(),
            Value::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Value::List(v) => {
                let items: Vec<String> = v.iter().map(|val| val.to_scratch_string()).collect();
                items.join(" ")
            }
        }
    }

    pub fn is_white_space(&self) -> bool {
        match self {
            Value::String(s) => s.trim().is_empty(),
            Value::Number(_) | Value::Bool(_) => false,
            Value::List(_) => false,
        }
    }

    pub fn is_number(&self) -> bool {
        match self {
            Value::Number(_) => true,
            Value::String(s) => s.trim().parse::<f64>().is_ok(),
            _ => false,
        }
    }

    pub fn is_int(&self) -> bool {
        match self {
            Value::Number(n) => {
                if n.is_nan() {
                    true
                } else {
                    *n == n.floor()
                }
            }
            Value::Bool(_) => true,
            Value::String(s) => !s.contains('.'),
            Value::List(_) => false,
        }
    }

    pub fn scratch_compare(&self, other: &Value) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        let mut n1 = self.to_f64_raw();
        let mut n2 = other.to_f64_raw();

        if n1 == Some(0.0) && self.is_white_space() {
            n1 = None;
        }
        if n2 == Some(0.0) && other.is_white_space() {
            n2 = None;
        }

        match (n1, n2) {
            (Some(a), Some(b)) => {
                if a == f64::INFINITY && b == f64::INFINITY {
                    Ordering::Equal
                } else if a == f64::NEG_INFINITY && b == f64::NEG_INFINITY {
                    Ordering::Equal
                } else if a.is_nan() || b.is_nan() {
                    let s1 = self.to_scratch_string().to_lowercase();
                    let s2 = other.to_scratch_string().to_lowercase();
                    s1.cmp(&s2)
                } else {
                    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
                }
            }
            _ => {
                let s1 = self.to_scratch_string().to_lowercase();
                let s2 = other.to_scratch_string().to_lowercase();
                s1.cmp(&s2)
            }
        }
    }

    fn to_f64_raw(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::String(s) => s.trim().parse::<f64>().ok(),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Value::List(_) => None,
        }
    }

    pub fn scratch_equals(&self, other: &Value) -> bool {
        self.scratch_compare(other) == std::cmp::Ordering::Equal
    }

    pub fn add(&self, other: &Value) -> Value {
        Value::Number(self.to_f64() + other.to_f64())
    }

    pub fn subtract(&self, other: &Value) -> Value {
        Value::Number(self.to_f64() - other.to_f64())
    }

    pub fn multiply(&self, other: &Value) -> Value {
        Value::Number(self.to_f64() * other.to_f64())
    }

    pub fn divide(&self, other: &Value) -> Value {
        let a = self.to_f64();
        let b = other.to_f64();
        if b == 0.0 {
            if a == 0.0 {
                Value::Number(f64::NAN)
            } else if a > 0.0 {
                Value::Number(f64::INFINITY)
            } else {
                Value::Number(f64::NEG_INFINITY)
            }
        } else {
            Value::Number(a / b)
        }
    }

    pub fn modulo(&self, other: &Value) -> Value {
        let a = self.to_f64();
        let b = other.to_f64();
        if b == 0.0 {
            Value::Number(f64::NAN)
        } else {
            Value::Number(a - b * (a / b).floor())
        }
    }

    pub fn as_number(&self) -> Value {
        Value::Number(self.to_f64())
    }

    pub fn is_truthy(&self) -> bool {
        self.to_bool()
    }

    pub fn is_falsy(&self) -> bool {
        !self.to_bool()
    }

    pub fn to_list_index(&self, length: usize, accept_all: bool) -> ListIndex {
        match self {
            Value::String(s) => {
                let lower = s.to_lowercase();
                if lower == "all" {
                    if accept_all {
                        return ListIndex::All;
                    }
                    return ListIndex::Invalid;
                }
                if lower == "last" {
                    if length > 0 {
                        return ListIndex::Index(length);
                    }
                    return ListIndex::Invalid;
                }
                if lower == "random" || lower == "any" {
                    if length > 0 {
                        return ListIndex::Index(1 + (pseudo_random() * length as f64).floor() as usize);
                    }
                    return ListIndex::Invalid;
                }
            }
            _ => {}
        }

        let idx = (self.to_f64().floor()) as isize;
        if idx < 1 || (idx as usize) > length {
            return ListIndex::Invalid;
        }
        ListIndex::Index(idx as usize)
    }
}

pub enum ListIndex {
    Index(usize),
    All,
    Invalid,
}

pub fn pseudo_random() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let ns = crate::wasm_time::time_nanos();
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = ns.wrapping_add(counter.wrapping_mul(0x9E3779B97F4A7C15));
    let x = mixed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (x >> 33) as f64 / (1u64 << 31) as f64
}

/// Format a number to match JS `String(number)` exactly.
/// Implements the ECMAScript Number::toString algorithm.
pub fn js_number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n == f64::INFINITY {
        return "Infinity".to_string();
    }
    if n == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }

    let abs = n.abs();
    // JS uses exponential notation when |n| >= 1e21 or 0 < |n| < 1e-6
    if abs >= 1e21 || abs < 1e-6 {
        // Use Rust's exponential format and convert to JS style.
        // Rust: "1.234e21" or "-1.234e-7" or "1e21"
        // JS:   "1.234e+21" or "-1.234e-7" or "1e+21"
        let rust_exp = format!("{:e}", n);
        if let Some(e_pos) = rust_exp.find('e') {
            let mantissa = &rust_exp[..e_pos];
            let exp_str = &rust_exp[e_pos + 1..];
            let (exp_sign, exp_digits) = if let Some(stripped) = exp_str.strip_prefix('-') {
                ("-", stripped)
            } else if let Some(stripped) = exp_str.strip_prefix('+') {
                ("+", stripped)
            } else {
                ("+", exp_str)
            };
            // JS does not pad exponent with leading zeros
            let exp_num: i64 = exp_digits.parse().unwrap_or(0);
            return format!("{}e{}{}", mantissa, exp_sign, exp_num);
        }
        return rust_exp;
    }

    // For non-exponential cases, Rust's default Display produces the shortest
    // round-trippable decimal representation, which matches JS for this range.
    // Rust does not append ".0" for integer-valued floats, matching JS.
    format!("{}", n)
}

pub fn random_int(from: i32, to: i32) -> i32 {
    let r = pseudo_random();
    let low = from.min(to);
    let high = from.max(to);
    low + (r * (high - low + 1) as f64).floor() as i32
}

pub fn deg_to_rad(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.0
}

pub fn rad_to_deg(rad: f64) -> f64 {
    rad * 180.0 / std::f64::consts::PI
}

pub fn clamp(n: f64, min: f64, max: f64) -> f64 {
    if n < min {
        min
    } else if n > max {
        max
    } else {
        n
    }
}

pub fn wrap_clamp(n: f64, min: f64, max: f64) -> f64 {
    let range = (max - min) + 1.0;
    if range <= 0.0 {
        return min;
    }
    let offset = n - min;
    let wrapped = offset - (offset / range).floor() * range;
    min + wrapped
}

pub fn scratch_tan(angle: f64) -> f64 {
    let angle = angle % 360.0;
    if (angle - 90.0).abs() < 1e-10 || (angle + 270.0).abs() < 1e-10 {
        f64::INFINITY
    } else if (angle + 90.0).abs() < 1e-10 || (angle - 270.0).abs() < 1e-10 {
        f64::NEG_INFINITY
    } else {
        let result = (std::f64::consts::PI * angle / 180.0).tan();
        result
    }
}

pub fn days_since_2000() -> f64 {
    let jan_1_2000: f64 = 946684800.0;
    let now = crate::wasm_time::time_secs();
    (now - jan_1_2000) / 86400.0
}

pub fn inclusive_rand_int_without(lower: i32, upper: i32, excluded: i32) -> i32 {
    let possible = upper - lower + 1;
    if possible <= 0 {
        return lower;
    }
    let mut r = lower + (pseudo_random() * possible as f64).floor() as i32;
    if r >= excluded {
        r += 1;
    }
    if r > upper {
        r = lower;
    }
    r
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_scratch_string())
    }
}

impl Default for Value {
    fn default() -> Self {
        Value::Number(0.0)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Number(v)
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Number(v as f64)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::String(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::String(v.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_js_number_to_string_integer() {
        assert_eq!(js_number_to_string(2.0), "2");
        assert_eq!(js_number_to_string(-5.0), "-5");
        assert_eq!(js_number_to_string(0.0), "0");
        assert_eq!(js_number_to_string(100.0), "100");
    }

    #[test]
    fn test_js_number_to_string_float() {
        // 0.1 + 0.2 = 0.30000000000000004 in both Rust and JS
        let n = 0.1_f64 + 0.2_f64;
        assert_eq!(js_number_to_string(n), "0.30000000000000004");
        assert_eq!(js_number_to_string(0.5), "0.5");
        assert_eq!(js_number_to_string(-0.1), "-0.1");
    }

    #[test]
    fn test_js_number_to_string_special() {
        assert_eq!(js_number_to_string(f64::NAN), "NaN");
        assert_eq!(js_number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(js_number_to_string(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn test_js_number_to_string_large() {
        // 1e21 uses exponential in JS
        assert_eq!(js_number_to_string(1e21), "1e+21");
        assert_eq!(js_number_to_string(-1e21), "-1e+21");
    }

    #[test]
    fn test_js_number_to_string_small() {
        // 1e-6 is the boundary; 1e-7 uses exponential in JS
        assert_eq!(js_number_to_string(1e-6), "0.000001");
        assert_eq!(js_number_to_string(1e-7), "1e-7");
        assert_eq!(js_number_to_string(-1e-7), "-1e-7");
    }

    #[test]
    fn test_scratch_tan_no_rounding() {
        // tan(45°) = 1
        assert!((scratch_tan(45.0) - 1.0).abs() < 1e-15);
        // tan(0) = 0
        assert!((scratch_tan(0.0) - 0.0).abs() < 1e-15);
        // tan(90°) = Infinity
        assert_eq!(scratch_tan(90.0), f64::INFINITY);
        assert_eq!(scratch_tan(-90.0), f64::NEG_INFINITY);
        // Verify no 1e10 rounding: tan(30°) = 0.5773502691896257
        let expected = (std::f64::consts::PI * 30.0 / 180.0).tan();
        assert!((scratch_tan(30.0) - expected).abs() < 1e-15);
    }

    #[test]
    fn test_is_int_nan_returns_true() {
        // Scratch Cast.isInt(NaN) === true (documented quirk)
        assert_eq!(Value::Number(f64::NAN).is_int(), true);
        assert_eq!(Value::Number(2.0).is_int(), true);
        assert_eq!(Value::Number(2.5).is_int(), false);
        assert_eq!(Value::Number(-3.0).is_int(), true);
    }

    #[test]
    fn test_to_scratch_string_via_helper() {
        assert_eq!(Value::Number(2.0).to_scratch_string(), "2");
        assert_eq!(Value::Number(0.1).add(&Value::Number(0.2)).to_scratch_string(), "0.30000000000000004");
        assert_eq!(Value::Number(f64::NAN).to_scratch_string(), "NaN");
        assert_eq!(Value::Number(f64::INFINITY).to_scratch_string(), "Infinity");
    }

    // ===== scratch_equals / scratch_compare =====
    //
    // Mirrors scratch-vm's `Cast.compare` (src/util/cast.js) semantics:
    //   1. Try to coerce both values to numbers via Number(v).
    //   2. If a coercion yields 0 AND the original value is whitespace-only,
    //      treat it as NaN (i.e. fall back to string comparison).
    //   3. If either side is NaN, compare the lowercased String() forms.
    //   4. Infinity === Infinity and -Infinity === -Infinity are treated as
    //      equal (special-cased).
    //   5. Otherwise compare numerically.
    // `equals(v1, v2)` is `compare(v1, v2) === 0`.

    #[test]
    fn test_scratch_equals_nan_equals_nan() {
        // Scratch: Number(NaN) is NaN; both sides fall back to string compare
        // "nan" vs "nan" -> Equal. So NaN equals NaN in Scratch (unlike JS ===).
        assert!(Value::Number(f64::NAN).scratch_equals(&Value::Number(f64::NAN)));
    }

    #[test]
    fn test_scratch_equals_infinity() {
        // Infinity === Infinity is special-cased to Equal.
        assert!(Value::Number(f64::INFINITY).scratch_equals(&Value::Number(f64::INFINITY)));
        assert!(Value::Number(f64::NEG_INFINITY).scratch_equals(&Value::Number(f64::NEG_INFINITY)));
        // +Infinity vs -Infinity are NOT equal numerically.
        assert!(!Value::Number(f64::INFINITY).scratch_equals(&Value::Number(f64::NEG_INFINITY)));
    }

    #[test]
    fn test_scratch_equals_number_vs_numeric_string() {
        // Number 1 vs String "1": both coerce to 1.0 -> Equal.
        assert!(Value::Number(1.0).scratch_equals(&Value::String("1".into())));
        assert!(Value::String("1".into()).scratch_equals(&Value::Number(1.0)));
        assert!(Value::Number(2.5).scratch_equals(&Value::String("2.5".into())));
    }

    #[test]
    fn test_scratch_equals_case_insensitive_strings() {
        // Non-numeric strings compare via toLowerCase(), so "Hello" == "hello".
        assert!(Value::String("Hello".into()).scratch_equals(&Value::String("hello".into())));
        assert!(Value::String("HELLO".into()).scratch_equals(&Value::String("hello".into())));
    }

    #[test]
    fn test_scratch_equals_does_not_trim_whitespace() {
        // Scratch's compare does NOT trim whitespace before string comparison;
        // "  abc  " vs "abc" differ lexicographically (space < 'a').
        assert!(!Value::String("  abc  ".into()).scratch_equals(&Value::String("abc".into())));
        // However, "  abc  " is non-numeric, so it falls to string compare.
        // The two strings differ -> not equal.
    }

    #[test]
    fn test_scratch_equals_whitespace_strings_treated_as_nan() {
        // A whitespace-only string yields Number(" ") === 0 AND isWhiteSpace -> NaN,
        // so it falls back to string comparison. The SAME whitespace string equals
        // itself; different whitespace strings do NOT (no trimming).
        assert!(Value::String("   ".into()).scratch_equals(&Value::String("   ".into())));
        assert!(!Value::String("   ".into()).scratch_equals(&Value::String(" ".into())));
    }

    #[test]
    fn test_scratch_compare_numbers() {
        use std::cmp::Ordering;
        assert_eq!(Value::Number(1.0).scratch_compare(&Value::Number(2.0)), Ordering::Less);
        assert_eq!(Value::Number(2.0).scratch_compare(&Value::Number(1.0)), Ordering::Greater);
        assert_eq!(Value::Number(1.0).scratch_compare(&Value::Number(1.0)), Ordering::Equal);
    }

    #[test]
    fn test_scratch_compare_string_vs_number_falls_back_to_string() {
        use std::cmp::Ordering;
        // "abc" cannot be coerced to a number -> NaN; Number(1.0) is a valid number.
        // Per Cast.compare, if either side is NaN, compare lowercased strings.
        // "abc" vs "1" -> 'a' (97) > '1' (49) -> Greater.
        assert_eq!(
            Value::String("abc".into()).scratch_compare(&Value::Number(1.0)),
            Ordering::Greater
        );
    }

    #[test]
    fn test_scratch_compare_string_vs_string_lexicographic() {
        use std::cmp::Ordering;
        // Two non-numeric strings compare case-insensitively, lexicographically.
        assert_eq!(
            Value::String("apple".into()).scratch_compare(&Value::String("banana".into())),
            Ordering::Less
        );
        assert_eq!(
            Value::String("Banana".into()).scratch_compare(&Value::String("apple".into())),
            Ordering::Greater
        );
        assert_eq!(
            Value::String("Cherry".into()).scratch_compare(&Value::String("cherry".into())),
            Ordering::Equal
        );
    }

    #[test]
    fn test_scratch_compare_numeric_string_vs_number() {
        use std::cmp::Ordering;
        // "2" coerces to 2.0; Number(1.0) is 1.0 -> 2.0 > 1.0 -> Greater.
        assert_eq!(
            Value::String("2".into()).scratch_compare(&Value::Number(1.0)),
            Ordering::Greater
        );
        // "1" coerces to 1.0; Number(2.0) is 2.0 -> 1.0 < 2.0 -> Less.
        assert_eq!(
            Value::String("1".into()).scratch_compare(&Value::Number(2.0)),
            Ordering::Less
        );
    }

    #[test]
    fn test_scratch_equals_bool_vs_number() {
        // true coerces to 1.0; Number(1.0) is 1.0 -> Equal.
        assert!(Value::Bool(true).scratch_equals(&Value::Number(1.0)));
        // false coerces to 0.0; Number(0.0) is 0.0 -> Equal.
        assert!(Value::Bool(false).scratch_equals(&Value::Number(0.0)));
        // true vs 0 -> 1.0 vs 0.0 -> not equal.
        assert!(!Value::Bool(true).scratch_equals(&Value::Number(0.0)));
    }
}
