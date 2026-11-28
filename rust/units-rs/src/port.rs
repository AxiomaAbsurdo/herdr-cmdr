//! The Rust port of `units/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

use serde_json::{Map, Value, json};

fn is_object(v: &Value) -> bool {
    matches!(v, Value::Object(_))
}

// `{...s}`: JS object spread of a JSON-representable value (also `Object.entries` order).
fn spread_object(v: &Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o.clone(),
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, x)| (i.to_string(), x.clone()))
            .collect(),
        Value::String(s) => s
            .chars()
            .enumerate()
            .map(|(i, c)| (i.to_string(), Value::String(c.to_string())))
            .collect(),
        _ => Map::new(),
    }
}

// `s[k]` with JS indexed access: arrays and strings answer numeric keys; reading a property of
// null/undefined throws, and other primitives box to undefined.
fn indexed(v: &Value, k: &str) -> Result<Option<Value>, String> {
    if crate::js::is_undefined(v) {
        return Err(format!(
            "Cannot read properties of undefined (reading '{k}')"
        ));
    }
    match v {
        Value::Null => Err(format!("Cannot read properties of null (reading '{k}')")),
        Value::Object(o) => Ok(o.get(k).cloned()),
        Value::Array(a) => Ok(k.parse::<usize>().ok().and_then(|i| a.get(i)).cloned()),
        Value::String(s) => Ok(k
            .parse::<usize>()
            .ok()
            .and_then(|i| s.chars().nth(i))
            .map(|c| Value::String(c.to_string()))),
        _ => Ok(None),
    }
}

// `s?.[k]` for the non-numeric DEFAULTS keys: only plain objects answer them.
fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(o) => o.get(k),
        _ => None,
    }
}

fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        ("repoRoots", Value::Null),
        (
            "github",
            json!({ "enabled": true, "everyMin": 3, "reviews": "direct" }),
        ),
        (
            "linear",
            json!({ "enabled": true, "everyMin": 15, "hours": [7, 22], "model": "haiku" }),
        ),
        (
            "slack",
            json!({ "enabled": false, "everyMin": 60, "hours": [9, 19], "model": "sonnet" }),
        ),
        (
            "standup",
            json!({ "enabled": false, "times": [23], "weekdaysOnly": true, "cutover": 18, "model": "sonnet" }),
        ),
        ("usage", json!({ "claude": true, "codex": true })),
        ("demo", Value::Bool(false)),
    ]
}

/// Port of `withDefaults` (`units/settings.mjs:17`).
pub fn with_defaults(s: Value) -> Result<Value, String> {
    let mut out = Map::new();
    for (k, v) in defaults() {
        if is_object(&v) {
            let mut merged = spread_object(&v);
            if let Some(Value::Object(m)) = prop(&s, k).filter(|sv| is_object(sv)) {
                for (kk, vv) in m {
                    merged.insert(kk.clone(), vv.clone());
                }
            }
            out.insert(k.to_string(), Value::Object(merged));
        } else {
            let sv = prop(&s, k).cloned();
            out.insert(k.to_string(), sv.unwrap_or(v));
        }
    }
    Ok(Value::Object(out))
}

/// Port of `patch` (`units/settings.mjs:23`).
pub fn patch(s: Value, p: Value) -> Result<Value, String> {
    let mut out = spread_object(&s);
    for (k, v) in spread_object(&p) {
        if !is_object(&v) {
            out.insert(k, v);
            continue;
        }
        // `isObject(s[k])` runs only when `v` is an object, so `s[k]` (and its null throw) runs here.
        if let Some(sk) = indexed(&s, &k)? {
            if is_object(&sk) {
                let mut merged = spread_object(&sk);
                if let Value::Object(m) = &v {
                    for (kk, vv) in m {
                        merged.insert(kk.clone(), vv.clone());
                    }
                }
                out.insert(k, Value::Object(merged));
            } else {
                out.insert(k, v);
            }
        } else {
            out.insert(k, v);
        }
    }
    Ok(Value::Object(out))
}

// --- inHours: JS relational comparison over JSON values --------------------------------

// JS `Number(String)`: whitespace-trimmed, empty is 0, else a permissive parse.
fn js_string_to_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        "NaN" => return f64::NAN,
        _ => {}
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16)
            .map(|v| v as f64)
            .unwrap_or(f64::NAN);
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

// `Array.prototype.toString`: elements joined with ",", null/undefined as empty.
fn array_to_string(a: &[Value]) -> String {
    let mut parts = Vec::with_capacity(a.len());
    for el in a {
        if crate::js::is_undefined(el) {
            parts.push(String::new());
            continue;
        }
        parts.push(match el {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            Value::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
            Value::Number(n) => crate::js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
            Value::Array(inner) => array_to_string(inner),
            Value::Object(_) => "[object Object]".to_string(),
        });
    }
    parts.join(",")
}

// JS `ToNumber` (via `ToPrimitive`): null/undefined, booleans, strings, arrays, plain objects.
fn to_number(v: &Value) -> f64 {
    if crate::js::is_undefined(v) {
        return f64::NAN;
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
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s),
        Value::Array(a) => js_string_to_number(&array_to_string(a)),
        Value::Object(_) => js_string_to_number("[object Object]"),
    }
}

// The string `ToPrimitive` yields when it yields one; `None` means the value is numeric-ish.
fn to_string_prim(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(array_to_string(a)),
        Value::Object(_) if !crate::js::is_undefined(v) => Some("[object Object]".to_string()),
        _ => None,
    }
}

// JS `<` abstract relational comparison: `None` is the undefined/NaN result, which every
// relational operator folds to `false`.
fn cmp(x: &Value, y: &Value) -> Option<bool> {
    match (to_string_prim(x), to_string_prim(y)) {
        (Some(a), Some(b)) => {
            Some(a.encode_utf16().collect::<Vec<_>>() < b.encode_utf16().collect::<Vec<_>>())
        }
        _ => {
            let (nx, ny) = (to_number(x), to_number(y));
            if nx.is_nan() || ny.is_nan() {
                None
            } else {
                Some(nx < ny)
            }
        }
    }
}

// `[from, to] = iterable`: JS array destructuring of the second argument. Non-iterables throw.
fn destructure_two(v: Value) -> Result<(Value, Value), String> {
    const MSG: &str = " (cannot read property Symbol(Symbol.iterator))";
    let iter: Vec<Value> = match &v {
        Value::Array(a) => a.clone(),
        Value::String(s) => s.chars().map(|c| Value::String(c.to_string())).collect(),
        Value::Null => return Err(format!("object null is not iterable{MSG}")),
        Value::Number(n) => {
            return Err(format!(
                "number {} is not iterable{MSG}",
                crate::js::number_to_string(n.as_f64().unwrap_or(f64::NAN))
            ));
        }
        Value::Bool(b) => return Err(format!("boolean {b} is not iterable{MSG}")),
        Value::Object(_) => return Err(format!("object is not iterable{MSG}")),
    };
    let take = |i: usize| iter.get(i).cloned().unwrap_or_else(crate::js::undefined);
    Ok((take(0), take(1)))
}

/// Port of `inHours` (`units/settings.mjs:30`).
pub fn in_hours(h: Value, arg1: Value) -> Result<Value, String> {
    let (from, to) = destructure_two(arg1)?;
    let cond = matches!(cmp(&to, &from), Some(false)); // from <= to
    let a = matches!(cmp(&h, &from), Some(false)); // h >= from
    let b = cmp(&h, &to).unwrap_or(false); // h < to
    Ok(Value::Bool(if cond { a && b } else { a || b }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_match_source() {
        let d = with_defaults(json!({})).unwrap();
        assert_eq!(d["github"]["everyMin"], 3);
        assert_eq!(d["slack"]["enabled"], false);
        let p = patch(d, json!({"github": {"everyMin": 5}})).unwrap();
        assert_eq!(p["github"]["everyMin"], 5);
        assert_eq!(p["github"]["enabled"], true);
        assert_eq!(
            in_hours(json!(9), json!([7, 22])).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            in_hours(json!(22), json!([7, 22])).unwrap(),
            Value::Bool(false)
        );
        assert_eq!(
            in_hours(json!(23), json!([21, 3])).unwrap(),
            Value::Bool(true)
        );
        assert_eq!(
            in_hours(json!([]), json!(["a", 1])).unwrap(),
            Value::Bool(true)
        );
    }
}
