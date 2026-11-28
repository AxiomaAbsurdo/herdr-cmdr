//! The Rust port of `units/usage/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]
#![allow(dead_code)]

use serde_json::Value;

const USAGE_EVERY: f64 = 3.0 * 60_000.0;
const MAX_WAIT: f64 = 15.0 * 60_000.0;

// --- JS coercion helpers -------------------------------------------------------------

fn js_string_to_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        0.0
    } else {
        t.parse().unwrap_or(f64::NAN)
    }
}

fn array_to_string(a: &[Value]) -> String {
    let mut parts = Vec::with_capacity(a.len());
    for el in a {
        parts.push(if crate::js::is_undefined(el) {
            String::new()
        } else {
            match el {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                Value::Bool(b) => (if *b { "true" } else { "false" }).into(),
                Value::Number(n) => crate::js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
                Value::Array(inner) => array_to_string(inner),
                Value::Object(_) => "[object Object]".into(),
            }
        });
    }
    parts.join(",")
}

// JS `ToString` (also `ToPropertyKey` for `label`'s lookup, and what `Date.parse` reads).
fn to_string(v: &Value) -> String {
    if let Some(x) = crate::js::as_number(v) {
        return crate::js::number_to_string(x);
    }
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => (if *b { "true" } else { "false" }).into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => array_to_string(a),
        _ if crate::js::is_undefined(v) => "undefined".into(),
        _ => "[object Object]".into(),
    }
}

// JS `ToNumber`.
fn to_number(v: &Value) -> f64 {
    if let Some(x) = crate::js::as_number(v) {
        return x;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::String(s) => js_string_to_number(s),
        Value::Array(a) => js_string_to_number(&array_to_string(a)),
        _ => js_string_to_number("[object Object]"),
    }
}

// JS truthiness.
fn to_boolean(v: &Value) -> bool {
    if crate::js::is_undefined(v) {
        return false;
    }
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        _ => crate::js::as_number(v).is_none_or(|x| x != 0.0 && !x.is_nan()),
    }
}

// --- the four ports -------------------------------------------------------------------

/// Port of `label` (`units/usage/usage.mjs:7`).
pub fn label(minutes: Value) -> Result<Value, String> {
    match to_string(&minutes).as_str() {
        "300" => return Ok(Value::String("5-hour".into())),
        "10080" => return Ok(Value::String("Weekly".into())),
        _ => {}
    }
    if to_boolean(&minutes) {
        let h = crate::js::math_round(to_number(&minutes) / 60.0);
        Ok(Value::String(format!(
            "{}h",
            crate::js::number_to_string(h)
        )))
    } else {
        Ok(Value::String("Limit".into()))
    }
}

/// Port of `clamp` (`units/usage/usage.mjs:8`).
pub fn clamp(n: Value) -> Result<Value, String> {
    Ok(crate::js::number(to_number(&n).clamp(0.0, 100.0) + 0.0))
}

/// Port of `ms` (`units/usage/usage.mjs:9`).
pub fn ms(v: Value) -> Result<Value, String> {
    if let Some(x) = crate::js::as_number(&v) {
        return Ok(crate::js::number(if x < 1e12 { x * 1000.0 } else { x }));
    }
    if to_boolean(&v) {
        Ok(crate::js::number(date_parse(&to_string(&v))))
    } else {
        Ok(Value::Null)
    }
}

/// Port of `backoff` (`units/usage/usage.mjs:12`).
pub fn backoff(failures: Value, retry_after: Option<f64>) -> Result<Value, String> {
    let f = to_number(&failures);
    let retry = retry_after.unwrap_or(0.0);
    if f.is_nan() || retry.is_nan() {
        return Ok(crate::js::number(f64::NAN));
    }
    let base = (USAGE_EVERY * 2f64.powf((f - 1.0).max(0.0))).min(MAX_WAIT);
    let retry_ms = retry.min(3600.0) * 1000.0;
    Ok(crate::js::number(base.max(retry_ms)))
}

// --- Date.parse: ISO 8601 (what `resets_at` holds) + V8's lenient number fallback -------

fn is_digit(c: u32) -> bool {
    (0x30..=0x39).contains(&c)
}
fn is_alpha(c: u32) -> bool {
    c >= 0x41
}
fn is_ws(c: u32) -> bool {
    matches!(c, 0x09..=0x0D | 0x20 | 0xA0)
}
fn finish(ms: f64) -> f64 {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        f64::NAN
    } else {
        ms.trunc()
    }
}

// The formats `resets_at` holds (ISO 8601): a date-only string is UTC; a date-time with a
// zone uses that zone; a date-time without a zone is local. `chrono` parses the same set.
fn date_parse(s: &str) -> f64 {
    use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return finish(
            d.and_hms_opt(0, 0, 0)
                .map(|n| n.and_utc().timestamp_millis() as f64)
                .unwrap_or(f64::NAN),
        );
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return finish(dt.timestamp_millis() as f64);
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return match Local.from_local_datetime(&naive) {
            chrono::LocalResult::Single(dt) => finish(dt.timestamp_millis() as f64),
            _ => f64::NAN,
        };
    }
    legacy(s)
}

// V8's lenient legacy date: numbers fill day/month/year (MDY, or YMD when the first number
// is not a valid day); any word before the first number is ignored, after it the parse fails.
// Local time.
fn legacy(s: &str) -> f64 {
    use chrono::{Local, NaiveDate, TimeZone};
    let cs: Vec<u32> = s.chars().map(|c| c as u32).collect();
    let mut comp = [0i64; 3];
    let mut n = 0usize;
    let mut has = false;
    let mut i = 0usize;
    while i < cs.len() {
        let c = cs[i];
        if is_digit(c) {
            has = true;
            if n >= 3 {
                return f64::NAN;
            }
            let mut v = 0i64;
            while i < cs.len() && is_digit(cs[i]) {
                v = v * 10 + (cs[i] - '0' as u32) as i64;
                i += 1;
            }
            comp[n] = v;
            n += 1;
            if cs.get(i) == Some(&('-' as u32)) {
                i += 1;
            }
        } else if is_alpha(c) && !is_ws(c) {
            while i < cs.len() && is_alpha(cs[i]) && !is_ws(cs[i]) {
                i += 1;
            }
            if has || cs.get(i).is_some_and(|&x| is_digit(x)) {
                return f64::NAN;
            }
        } else if (c == '+' as u32 || c == '-' as u32 || c == ')' as u32) && has {
            return f64::NAN;
        } else {
            i += 1;
        }
    }
    if n < 1 {
        return f64::NAN;
    }
    while n < 3 {
        comp[n] = 1;
        n += 1;
    }
    let (year, month, day) = if !(1..=31).contains(&comp[0]) {
        (comp[0], comp[1], comp[2])
    } else {
        (comp[2], comp[0], comp[1])
    };
    let year = if (0..=49).contains(&year) {
        year + 2000
    } else if (50..=99).contains(&year) {
        year + 1900
    } else {
        year
    };
    let Some(naive) = NaiveDate::from_ymd_opt(year as i32, month as u32, day as u32)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
    else {
        return f64::NAN;
    };
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(dt) => finish(dt.timestamp_millis() as f64),
        _ => f64::NAN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_match_source() {
        assert_eq!(
            label(Value::from(300)).unwrap(),
            Value::String("5-hour".into())
        );
        assert_eq!(
            label(Value::from(10080)).unwrap(),
            Value::String("Weekly".into())
        );
        assert_eq!(label(Value::from(360)).unwrap(), Value::String("6h".into()));
        assert_eq!(
            label(Value::from(0)).unwrap(),
            Value::String("Limit".into())
        );
        assert_eq!(clamp(Value::from(-5)).unwrap(), Value::from(0));
        assert_eq!(clamp(Value::from(150)).unwrap(), Value::from(100));
        assert_eq!(ms(Value::from(300)).unwrap(), Value::from(300000));
        assert_eq!(backoff(Value::from(0), None).unwrap(), Value::from(180000));
        assert_eq!(backoff(Value::from(3), None).unwrap(), Value::from(720000));
        assert_eq!(
            backoff(Value::from(0), Some(4000.0)).unwrap(),
            Value::from(3600000)
        );
    }
}
