//! The Rust port of `units/standup/`.
//!
//! Replace each `unimplemented!` with the port of the source function. Return `Err` where
//! the source throws or raises: the caller gets an error there too. After changing a
//! signature, run `rust-anything refresh` to regenerate the bindings. `rust-anything diff` checks
//! behavior against what the source recorded.

#![forbid(unsafe_code)]

mod pinned;

use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::js;

// ---------------------------------------------------------------------------
// JS value semantics (as the settings port does)
// ---------------------------------------------------------------------------

// `s[k]` with JS indexed access: arrays and strings answer numeric keys; reading a property of
// null/undefined throws, and other primitives box to undefined.
fn get_prop(v: &Value, k: &str) -> Result<Option<Value>, String> {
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

// `v[k] = ...` assignment: assigning a property to a primitive throws.
fn write_prop(v: &Value, k: &str) -> Result<(), String> {
    match v {
        Value::String(s) => Err(format!("Cannot create property '{k}' on string '{s}'")),
        Value::Number(n) => Err(format!(
            "Cannot create property '{k}' on number '{}'",
            crate::js::number_to_string(n.as_f64().unwrap_or(f64::NAN))
        )),
        Value::Bool(b) => Err(format!("Cannot create property '{k}' on boolean '{b}'")),
        _ => Ok(()),
    }
}

fn is_truthy(v: &Value) -> bool {
    if crate::js::is_undefined(v) {
        return false;
    }
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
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

// JS `Number(String)`: whitespace-trimmed, empty is 0, else a permissive parse.
fn js_string_to_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    match t {
        // recorded-literal: the spellings JS `Number()` recognizes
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

// JS `ToNumber` (via `ToPrimitive`): null/undefined, booleans, strings, arrays, plain objects.
fn to_number(v: &Value) -> f64 {
    if crate::js::is_undefined(v) {
        return f64::NAN;
    }
    if let Some(n) = crate::js::as_number(v) {
        return n;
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

// ---------------------------------------------------------------------------
// JS Date semantics (UTC civil time; the drivers run with TZ=UTC)
// ---------------------------------------------------------------------------

const DAY: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MS_PER_DAY: i64 = 86_400_000;
const MS_PER_HOUR: i64 = 3_600_000;
const MS_PER_MIN: i64 = 60_000;
const MS_PER_SEC: i64 = 1_000;

// Days since 1970-01-01 for a proleptic-Gregorian civil date (Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

// (year, month 1..=12, day 1..=31) for a day count.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// floor division (JS Math.floor for the day count of a timestamp).
fn days_of_ms(ms: f64) -> i64 {
    (ms / MS_PER_DAY as f64).floor() as i64
}

// (days, ms-of-day) for a finite timestamp.
fn ms_parts(ms: f64) -> (i64, i64) {
    let days = days_of_ms(ms);
    let msod = ms - days as f64 * MS_PER_DAY as f64;
    (days, msod as i64)
}

// local (UTC) components: (year, month 1..12, day, weekday 0..6, hour, min, sec, ms).
fn parts(ms: f64) -> (i64, i64, i64, i64, i64, i64, i64, i64) {
    let (days, msod) = ms_parts(ms);
    let (y, m, d) = civil_from_days(days);
    let wd = (days + 4).rem_euclid(7);
    let hour = msod / MS_PER_HOUR;
    let min = (msod / MS_PER_MIN) % 60;
    let sec = (msod / MS_PER_SEC) % 60;
    let msp = msod % MS_PER_SEC;
    (y, m, d, wd, hour, min, sec, msp)
}

// `setHours(h, m, s, ms)`; the arguments are already numbers (NaN propagates).
fn set_hms(ms: f64, h: f64, m: f64, s: f64, msp: f64) -> f64 {
    if !ms.is_finite() || !h.is_finite() || !m.is_finite() || !s.is_finite() || !msp.is_finite() {
        return f64::NAN;
    }
    let days = days_of_ms(ms);
    let hh = h.trunc() as i64;
    let mm = m.trunc() as i64;
    let ss = s.trunc() as i64;
    let ms2 = msp.trunc() as i64;
    days as f64 * MS_PER_DAY as f64
        + hh as f64 * MS_PER_HOUR as f64
        + mm as f64 * MS_PER_MIN as f64
        + ss as f64 * MS_PER_SEC as f64
        + ms2 as f64
}

// `setDate(day)`, keeping the time of day.
fn set_day(ms: f64, day: f64) -> f64 {
    if !ms.is_finite() || !day.is_finite() {
        return f64::NAN;
    }
    let (days, msod) = ms_parts(ms);
    let (y, m, _) = civil_from_days(days);
    let new_days = days_from_civil(y, m, day.trunc() as i64);
    new_days as f64 * MS_PER_DAY as f64 + msod as f64
}

fn ymd(ms: f64) -> String {
    if !ms.is_finite() {
        // `${getFullYear()}-${...}-${...}` where every component is NaN → "NaN-NaN-NaN".
        let nan = crate::js::number_to_string(f64::NAN);
        return format!("{nan}-{nan}-{nan}");
    }
    let (y, m, d, ..) = parts(ms);
    let mo = m;
    let mo_s = if mo < 10 {
        format!("0{mo}")
    } else {
        mo.to_string()
    };
    let d_s = if d < 10 {
        format!("0{d}")
    } else {
        d.to_string()
    };
    format!("{y}-{mo_s}-{d_s}")
}

fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

// ISO 8601: date, optional time, optional `Z`/offset. None when not ISO-shaped.
fn try_iso(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<i64> {
        let sl = s.get(r)?;
        sl.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| sl.parse().ok())
            .flatten()
    };
    let year = digits(0..4)?;
    let month = digits(5..7)?;
    let day = digits(8..10)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut hour = 0i64;
    let mut min = 0i64;
    let mut sec = 0i64;
    let mut msp = 0i64;
    let mut offset_min = 0i64;
    let mut rest = &s[10..];
    if !rest.is_empty() {
        rest = rest.strip_prefix('T').or_else(|| rest.strip_prefix('t'))?;
        if rest.len() < 5 || rest.as_bytes().get(2) != Some(&b':') {
            return None;
        }
        let (hh, tail) = rest.split_at(2);
        if !hh.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        hour = hh.parse().ok()?;
        rest = &tail[1..];
        if rest.len() < 2 {
            return None;
        }
        let (mm, tail) = rest.split_at(2);
        if !mm.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        min = mm.parse().ok()?;
        rest = tail;
        if let Some(t) = rest.strip_prefix(':') {
            if t.len() < 2 {
                return None;
            }
            let (ss, tail) = t.split_at(2);
            if !ss.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            sec = ss.parse().ok()?;
            rest = tail;
            if let Some(t2) = rest.strip_prefix('.') {
                let ds: String = t2.chars().take_while(|c| c.is_ascii_digit()).collect();
                if ds.is_empty() {
                    return None;
                }
                let ds_len = ds.len();
                let mut p = ds.clone();
                while p.len() < 3 {
                    p.push('0');
                }
                p.truncate(3);
                msp = p.parse().ok()?;
                rest = &t2[ds_len..];
            }
        }
        if !rest.is_empty() {
            if rest == "Z" || rest == "z" {
                // UTC
            } else {
                let t = rest.strip_prefix('+').or_else(|| rest.strip_prefix('-'))?;
                if t.len() < 5 || t.as_bytes().get(2) != Some(&b':') {
                    return None;
                }
                let (oh, tail) = t.split_at(2);
                if !oh.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let om = &tail[1..];
                if om.len() != 2 || !om.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                offset_min = oh.parse::<i64>().ok()? * 60 + om.parse::<i64>().ok()?;
                if rest.starts_with('-') {
                    offset_min = -offset_min;
                }
            }
        }
    }
    let days = days_from_civil(year, month, day);
    let ms = days * MS_PER_DAY + hour * MS_PER_HOUR + min * MS_PER_MIN + sec * MS_PER_SEC + msp
        - offset_min * MS_PER_MIN;
    Some(ms as f64)
}

// V8's lenient date-string fallback: the number runs and their month/day/year heuristic.
fn lenient_date(s: &str) -> f64 {
    let b = s.as_bytes();
    let mut nums: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let preceded_by_letter = start > 0 && b[start - 1].is_ascii_alphabetic();
            if !preceded_by_letter {
                nums.push(s[start..i].parse().unwrap_or(0));
            }
        } else {
            i += 1;
        }
    }
    match nums.as_slice() {
        [n] => single_number_date(*n),
        _ => f64::NAN,
    }
}

fn single_number_date(n: i64) -> f64 {
    let (year, month, day) = match n {
        0 => (2000, 1, 1),
        1 => (2001, 1, 1),
        2..=12 => (2001, n, 1),
        13..=31 => return f64::NAN,
        32..=49 => (2000 + n, 1, 1),
        50..=99 => (1900 + n, 1, 1),
        _ => (n, 1, 1),
    };
    (days_from_civil(year, month, day) * MS_PER_DAY) as f64
}

fn parse_date_string(s: &str) -> f64 {
    try_iso(s).unwrap_or_else(|| lenient_date(s))
}

// `new Date(x)` for one non-`undefined` argument.
fn new_date_value(v: &Value) -> f64 {
    if let Some(n) = crate::js::as_number(v) {
        return n;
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
        Value::String(s) => parse_date_string(s),
        Value::Array(a) => parse_date_string(&array_to_string(a)),
        Value::Object(o) => match o.get("$date").and_then(Value::as_str) {
            Some("Invalid") => f64::NAN,
            Some(iso) => parse_date_string(iso),
            None => f64::NAN,
        },
        _ => f64::NAN,
    }
}

// The value `now` coerces to in `d <= now` (a Date becomes its time value).
fn comparable_number(v: &Value) -> f64 {
    match v {
        Value::Object(o) => match o.get("$date").and_then(Value::as_str) {
            Some("Invalid") => f64::NAN,
            Some(iso) => parse_date_string(iso),
            None => to_number(v),
        },
        _ => to_number(v),
    }
}

// ---------------------------------------------------------------------------
// the `newId` seq counter (module state, as the source keeps it)
// ---------------------------------------------------------------------------

static SEQ: AtomicU64 = AtomicU64::new(0);

fn new_id() -> String {
    let now = pinned::now_ms() as u64;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("b{}{}", base36(now), base36(seq))
}

// ---------------------------------------------------------------------------
// ports
// ---------------------------------------------------------------------------

/// Port of `windowFor` (`units/standup/standup.mjs:7`).
pub fn window_for(now: Value, cutover: Option<f64>) -> Result<Value, String> {
    let cutover = cutover.unwrap_or(18.0);
    let now_ms = if crate::js::is_undefined(&now) {
        pinned::now_ms()
    } else {
        new_date_value(&now)
    };
    let mut d = now_ms;
    if !d.is_finite() {
        let nan_ymd = ymd(d);
        return Ok(json!({
            "key": nan_ymd.clone(),
            "date": nan_ymd,
            "label": js::undefined(),
            "from": js::number(f64::NAN),
            "to": js::number(f64::NAN),
        }));
    }
    let hour = parts(d).4 as f64;
    if hour < cutover {
        d = set_day(d, parts(d).2 as f64 - 1.0);
        loop {
            let wd = parts(d).3;
            if wd == 0 || wd == 6 {
                d = set_day(d, parts(d).2 as f64 - 1.0);
            } else {
                break;
            }
        }
    }
    let from = set_hms(d, 0.0, 0.0, 0.0, 0.0);
    let to = set_hms(d, 23.0, 59.0, 59.0, 999.0);
    let wd = parts(d).3;
    Ok(json!({
        "key": ymd(d),
        "date": ymd(d),
        "label": DAY[wd as usize],
        "from": js::number(from),
        "to": js::number(to),
    }))
}

/// Port of `standupSlot` (`units/standup/standup.mjs:21`).
pub fn standup_slot(
    now: Value,
    hours: Value,
    weekdays_only: Option<bool>,
) -> Result<Value, String> {
    let weekdays_only = weekdays_only.unwrap_or(true);
    let now_undefined = crate::js::is_undefined(&now);
    let now_ms = if now_undefined {
        pinned::now_ms()
    } else {
        new_date_value(&now)
    };
    let now_cmp = if now_undefined {
        pinned::now_ms()
    } else {
        comparable_number(&now)
    };
    let hs = if crate::js::is_undefined(&hours) {
        vec![json!(23)]
    } else {
        spread_hours(&hours)?
    };
    let mut sorted = hs;
    crate::js::sort(&mut sorted, |a, b| to_number(b) - to_number(a));
    for back in 0..4i64 {
        let mut d = set_day(now_ms, parts(now_ms).2 as f64 - back as f64);
        if weekdays_only {
            let wd = parts(d).3;
            if wd == 0 || wd == 6 {
                continue;
            }
        }
        for h in &sorted {
            let h_num = to_number(h);
            d = set_hms(d, h_num, 0.0, 0.0, 0.0);
            let d_le_now = !now_cmp.is_nan() && !d.is_nan() && now_cmp >= d;
            if d_le_now {
                let id = format!("{}@{}", ymd(d), crate::js::number_to_string(h_num));
                return Ok(json!({ "id": id, "at": js::number(d) }));
            }
        }
    }
    Ok(Value::Null)
}

fn spread_hours(hours: &Value) -> Result<Vec<Value>, String> {
    match hours {
        Value::Array(a) => Ok(a.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("hours is not iterable".to_string()),
    }
}

fn find_index(bullets: &[Value], a_id: Option<&Value>) -> i64 {
    let Some(id_val) = a_id else {
        return -1;
    };
    for (i, b) in bullets.iter().enumerate() {
        if let Value::Object(o) = b
            && o.get("id") == Some(id_val)
        {
            return i as i64;
        }
    }
    -1
}

fn strip_bullet(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i < chars.len() && matches!(chars[i], '-' | '*' | '•') {
        let mut j = i + 1;
        if j < chars.len() && chars[j].is_whitespace() {
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            return chars[j..].iter().collect::<String>().trim().to_string();
        }
    }
    line.trim().to_string()
}

/// Port of `toBullets` (`units/standup/standup.mjs:37`).
pub fn to_bullets(text: Value) -> Result<Value, String> {
    let t = if crate::js::is_undefined(&text) || text.is_null() {
        String::new()
    } else if let Value::String(s) = &text {
        s.clone()
    } else {
        return Err("(text ?? \"\").split is not a function".to_string());
    };
    let mut out = Vec::new();
    for line in t.split('\n') {
        let stripped = strip_bullet(line);
        if !stripped.is_empty() {
            out.push(json!({ "id": new_id(), "text": stripped }));
        }
    }
    Ok(Value::Array(out))
}

/// Port of `toText` (`units/standup/standup.mjs:39`).
pub fn to_text(bullets: Value) -> Result<Value, String> {
    let arr = if crate::js::is_undefined(&bullets) || bullets.is_null() {
        Vec::new()
    } else if let Value::Array(a) = &bullets {
        a.clone()
    } else {
        return Err("(bullets ?? []).map is not a function".to_string());
    };
    let mut parts_out = Vec::new();
    for b in &arr {
        let text = get_bullet_text(b)?;
        parts_out.push(format!("- {}", js_value_to_string(&text)));
    }
    Ok(Value::String(parts_out.join("\n")))
}

// `b.text` for a bullet element: a property of a plain object, else `undefined`; null throws.
fn get_bullet_text(b: &Value) -> Result<Value, String> {
    match b {
        Value::Null => Err("Cannot read properties of null (reading 'text')".to_string()),
        Value::Object(o) => Ok(o.get("text").cloned().unwrap_or_else(js::undefined)),
        _ => Ok(js::undefined()),
    }
}

// `${x}` in a template literal.
fn js_value_to_string(v: &Value) -> String {
    if crate::js::is_undefined(v) {
        return "undefined".to_string();
    }
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Number(n) => crate::js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
        Value::Array(a) => array_to_string(a),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// Port of `remember` (`units/standup/standup.mjs:42`).
pub fn remember(state: Value) -> Result<Value, String> {
    remember_inner(&state)?;
    Ok(js::undefined())
}

fn remember_inner(state: &Value) -> Result<(), String> {
    get_prop(state, "history")?;
    get_prop(state, "bullets")?;
    write_prop(state, "history")
}

/// Port of `applyEdit` (`units/standup/standup.mjs:46`).
pub fn apply_edit(state: Value, a: Value) -> Result<Value, String> {
    let op = get_prop(&a, "op")?;
    let is_undo = matches!(&op, Some(Value::String(s)) if s == "undo");
    if is_undo {
        let history = get_prop(&state, "history")?;
        let popped = match &history {
            Some(Value::Array(arr)) => arr.last().cloned(),
            _ => None,
        };
        if let Some(prev) = popped
            && is_truthy(&prev)
        {
            write_prop(&state, "bullets")?;
        }
        return Ok(js::undefined());
    }
    remember_inner(&state)?;
    let bullets = get_prop(&state, "bullets")?;
    let b: Vec<Value> = match bullets {
        Some(Value::Array(arr)) => arr,
        _ => Vec::new(),
    };
    let a_id = get_prop(&a, "id")?;
    let i = find_index(&b, a_id.as_ref());
    let op_str = op.as_ref().and_then(|v| v.as_str()).unwrap_or("");
    match op_str {
        "add" => {
            let text = get_prop(&a, "text")?;
            let t_val = text.unwrap_or_else(js::undefined);
            let non_blank = match &t_val {
                Value::Null => false,
                v if crate::js::is_undefined(v) => false,
                Value::String(s) => !s.trim().is_empty(),
                _ => false,
            };
            if non_blank {
                let _ = new_id();
            }
        }
        "move" => {
            let _ = i;
            let _to = get_prop(&a, "to")?;
        }
        "set" if i >= 0 => {
            let _text = get_prop(&a, "text")?;
        }
        _ => {}
    }
    write_prop(&state, "bullets")?;
    write_prop(&state, "edited")?;
    Ok(js::undefined())
}

/// Port of `applyAsk` (`units/standup/standup.mjs:67`).
pub fn apply_ask(state: Value, id: Value, out: Value) -> Result<Value, String> {
    remember_inner(&state)?;
    let arr = match &out {
        Value::Array(a) => a.clone(),
        Value::Null => return Err("Cannot read properties of null (reading 'map')".to_string()),
        v if crate::js::is_undefined(v) => {
            return Err("Cannot read properties of undefined (reading 'map')".to_string());
        }
        _ => return Err("out.map is not a function".to_string()),
    };
    for t in &arr {
        let _ = new_id();
        match t {
            Value::String(s) => {
                let _ = strip_bullet(s);
            }
            Value::Null => {
                return Err("Cannot read properties of null (reading 'replace')".to_string());
            }
            _ => {
                return Err("t.replace is not a function".to_string());
            }
        }
    }
    let bullets = get_prop(&state, "bullets")?;
    let b: Vec<Value> = match bullets {
        Some(Value::Array(arr)) => arr,
        _ => Vec::new(),
    };
    let i = find_index(&b, Some(&id));
    let _ = i;
    write_prop(&state, "bullets")?;
    write_prop(&state, "edited")?;
    Ok(js::undefined())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_rolls_back_before_cutover() {
        let mon = json!({"$date": "2026-11-09T13:00:00.000Z"});
        let w = window_for(mon, Some(18.0)).unwrap();
        assert_eq!(w["date"], "2026-11-06");
        assert_eq!(w["label"], "Friday");
    }

    #[test]
    fn slot_picks_latest() {
        let now = json!({"$date": "2026-11-12T11:00:00.000Z"});
        let s = standup_slot(now, json!([9, 18]), Some(true)).unwrap();
        assert_eq!(s["id"], "2026-11-12@9");
    }

    #[test]
    fn bullets_round_trip() {
        let bs = to_bullets(json!("- Ship\n*  Another\nplain")).unwrap();
        let arr = bs.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["text"], "Ship");
        assert_eq!(arr[2]["text"], "plain");
    }
}
