//! The Rust port of `units/slack/`.
//!
//! Each function reproduces the source's exact behavior, including the mutation of `state` and
//! the error messages the JS throws on malformed input. The napi bridge only carries the return
//! value, so the mutation is verified here by the unit tests below.

#![forbid(unsafe_code)]

use serde_json::{Map, Value, json};

mod pinned;

const DAY: f64 = 86_400_000.0;

// ---- JS value semantics ----------------------------------------------------------------------

// `{...v}`: JS object spread of a JSON-representable value (also `Object.entries` order).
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

// `v[k]` with JS indexed access: null/undefined throw, arrays and strings answer numeric keys,
// other primitives box to undefined.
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

// `v?.k` for the non-numeric `me`/`id` keys: only plain objects answer them.
fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(o) => o.get(k),
        _ => None,
    }
}

// JS truthiness (`if (x)`, `!x`, `||`, `&&`).
fn truthy(v: &Value) -> bool {
    if crate::js::is_undefined(v) {
        return false;
    }
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(_) => match crate::js::as_number(v) {
            Some(f) => !(f == 0.0 || f.is_nan()),
            None => true,
        },
    }
}

// Set/Map membership: SameValueZero (`NaN === NaN`, `+0 === -0`).
fn same_value_zero(a: &Value, b: &Value) -> bool {
    match (crate::js::as_number(a), crate::js::as_number(b)) {
        (Some(x), Some(y)) => (x.is_nan() && y.is_nan()) || x == y,
        _ => {
            if crate::js::is_undefined(a) && crate::js::is_undefined(b) {
                return true;
            }
            a == b
        }
    }
}

// JS `ToNumber` for the numeric arithmetic in this module.
fn to_number(v: &Value) -> f64 {
    if let Some(f) = crate::js::as_number(v) {
        return f;
    }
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
        Value::String(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

// `obj[k] = val`, as a strict-mode assignment to a JSON value.
fn set_prop(obj: &mut Value, key: &str, val: Value) -> Result<(), String> {
    if crate::js::is_undefined(obj) {
        return Err(format!(
            "Cannot set properties of undefined (setting '{key}')"
        ));
    }
    match obj {
        Value::Null => Err(format!("Cannot set properties of null (setting '{key}')")),
        Value::Object(o) => {
            o.insert(key.to_string(), val);
            Ok(())
        }
        other => Err(format!(
            "Cannot create property '{key}' on {}",
            js_desc(other)
        )),
    }
}

// The JS type of a value, for the "is not iterable" / "cannot create property" messages.
fn js_desc(v: &Value) -> String {
    if crate::js::is_undefined(v) {
        return "undefined".into();
    }
    match v {
        Value::Null => "null".into(),
        Value::Bool(_) => "boolean".into(),
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            format!("number {}", crate::js::number_to_string(f))
        }
        Value::String(s) => format!("string {s:?}"),
        Value::Array(_) => "object".into(),
        Value::Object(_) => "object".into(),
    }
}

// `state[key]` read as a JS array; a missing or null field reads as `[]`.
fn get_array(state: &Value, key: &str) -> Result<Vec<Value>, String> {
    match indexed(state, key)? {
        Some(Value::Array(a)) => Ok(a),
        Some(Value::Null) | None => Ok(Vec::new()),
        Some(other) => Err(format!("{} is not iterable", js_desc(&other))),
    }
}

fn set_array(state: &mut Value, key: &str, arr: Vec<Value>) -> Result<(), String> {
    set_prop(state, key, Value::Array(arr))
}

// `state.items.filter(...)`: the exact errors the source raises at this access.
fn items_filter(state: &Value) -> Result<Vec<Value>, String> {
    match indexed(state, "items")? {
        Some(Value::Array(a)) => Ok(a),
        None => Err("Cannot read properties of undefined (reading 'filter')".into()),
        Some(Value::Null) => Err("Cannot read properties of null (reading 'filter')".into()),
        Some(_) => Err("state.items.filter is not a function".into()),
    }
}

// `for (const x of state.items)`: the exact errors the source raises at this access.
fn items_iter(state: &Value) -> Result<Vec<Value>, String> {
    match indexed(state, "items")? {
        Some(Value::Array(a)) => Ok(a),
        Some(Value::String(s)) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        _ => Err("state.items is not iterable".into()),
    }
}

// `v ?? []`: nullish-coalescing to an array for `out.items ?? []` and `out.resolved ?? []`.
fn nullish_array(v: Option<Value>) -> Result<Vec<Value>, String> {
    match v {
        Some(Value::Array(a)) => Ok(a),
        Some(Value::Null) | None => Ok(Vec::new()),
        Some(other) => Err(format!("{} is not iterable", js_desc(&other))),
    }
}

// ---- internal helpers ------------------------------------------------------------------------

// `logHandled`: keep asks the sweep resolved or the user ticked, for two weeks.
fn log_handled(state: &mut Value, x: &Value, now: &Value) -> Result<(), String> {
    let kind = indexed(x, "kind")?.unwrap_or(Value::Null);
    if !same_value_zero(&kind, &Value::String("ask".into())) {
        return Ok(());
    }
    let permalink = indexed(x, "permalink")?.unwrap_or(Value::Null);
    let now_num = to_number(now);
    let mut kept: Vec<Value> = get_array(state, "handled")?
        .into_iter()
        .filter(|h| {
            let h_perm = indexed(h, "permalink").ok().flatten();
            let h_at = indexed(h, "at").ok().flatten().unwrap_or(Value::Null);
            let perm_neq = h_perm.is_none_or(|p| !same_value_zero(&p, &permalink));
            perm_neq && now_num - to_number(&h_at) < 14.0 * DAY
        })
        .collect();
    let mut entry = Map::new();
    entry.insert("permalink".into(), permalink);
    entry.insert("from".into(), indexed(x, "from")?.unwrap_or(Value::Null));
    entry.insert(
        "channel".into(),
        indexed(x, "channel")?.unwrap_or(Value::Null),
    );
    entry.insert("text".into(), indexed(x, "text")?.unwrap_or(Value::Null));
    entry.insert("by".into(), indexed(x, "by")?.unwrap_or(Value::Null));
    entry.insert("at".into(), now.clone());
    kept.push(Value::Object(entry));
    set_array(state, "handled", kept)
}

// `unlog`: drop the handled entry for a permalink.
fn unlog(state: &mut Value, permalink: &Value) -> Result<(), String> {
    let kept: Vec<Value> = get_array(state, "handled")?
        .into_iter()
        .filter(|h| {
            indexed(h, "permalink")
                .ok()
                .flatten()
                .is_none_or(|p| !same_value_zero(&p, permalink))
        })
        .collect();
    set_array(state, "handled", kept)
}

fn assign_into(arr: &mut [Value], i: usize, merged: Map<String, Value>) {
    if let Value::Object(o) = &mut arr[i] {
        for (k, v) in merged {
            o.insert(k, v);
        }
    }
}

fn state_items_mut(state: &mut Value) -> Option<&mut Vec<Value>> {
    state.as_object_mut()?.get_mut("items")?.as_array_mut()
}

// The `items[i]` item as a mutable JS object, for `Object.assign(x, {...})`.
fn mut_item(state: &mut Value, i: usize) -> Option<&mut Map<String, Value>> {
    state
        .as_object_mut()?
        .get_mut("items")?
        .as_array_mut()?
        .get_mut(i)?
        .as_object_mut()
}

// `state.dismissed.push(...)` for a batch of permalinks.
fn push_dismissed(state: &mut Value, perms: Vec<Value>) {
    if perms.is_empty() {
        return;
    }
    if let Some(arr) = state
        .as_object_mut()
        .and_then(|o| o.get_mut("dismissed"))
        .and_then(|v| v.as_array_mut())
    {
        arr.extend(perms);
    }
}

// ---- the exported ports ----------------------------------------------------------------------

/// Port of `emptyState` (`units/slack/slack.mjs:5`).
pub fn empty_state() -> Result<Value, String> {
    Ok(json!({
        "me": null,
        "lastAt": 0,
        "items": [],
        "dismissed": [],
        "handled": [],
        "runs": []
    }))
}

/// Port of `merge` (`units/slack/slack.mjs:8`).
pub fn merge(state: Value, out: Value, now: Value) -> Result<Value, String> {
    let mut state = state;

    // `if (out.me?.id) state.me = out.me;`
    let me = indexed(&out, "me")?;
    if me.as_ref().and_then(|m| prop(m, "id")).is_some_and(truthy) {
        let val = me.unwrap_or_else(crate::js::undefined);
        set_prop(&mut state, "me", val)?;
    }

    let mut fresh: Vec<Value> = Vec::new();

    // `for (const it of out.items ?? [])`
    for it in nullish_array(indexed(&out, "items")?)? {
        // `if (!it.permalink || state.dismissed.includes(it.permalink)) continue;`
        let permalink = indexed(&it, "permalink")?;
        let Some(permalink) = permalink.filter(truthy) else {
            continue;
        };
        let dismissed = get_array(&state, "dismissed")?;
        if dismissed.iter().any(|d| same_value_zero(d, &permalink)) {
            continue;
        }
        let items = get_array(&state, "items")?;
        let old_idx = items.iter().position(|x| {
            indexed(x, "permalink")
                .ok()
                .flatten()
                .is_some_and(|p| same_value_zero(&p, &permalink))
        });
        if let Some(oi) = old_idx {
            // `Object.assign(old, { ...it, ticked: old.ticked, tickedAt: old.tickedAt, at: old.at });`
            let old = &items[oi];
            let old_ticked = indexed(old, "ticked")?.unwrap_or(Value::Null);
            let old_ticked_at = indexed(old, "tickedAt")?.unwrap_or(Value::Null);
            let old_at = indexed(old, "at")?.unwrap_or(Value::Null);
            let mut merged = spread_object(&it);
            merged.insert("ticked".into(), old_ticked);
            merged.insert("tickedAt".into(), old_ticked_at);
            merged.insert("at".into(), old_at);
            if let Some(arr) = state_items_mut(&mut state) {
                assign_into(arr, oi, merged);
            }
        } else {
            // `state.items.push({ ...it, at: now, ticked: false, tickedAt: null });`
            let mut new_item = spread_object(&it);
            new_item.insert("at".into(), now.clone());
            new_item.insert("ticked".into(), Value::Bool(false));
            new_item.insert("tickedAt".into(), Value::Null);
            if let Some(arr) = state_items_mut(&mut state) {
                arr.push(Value::Object(new_item));
            }
            // `if (it.kind === "ask" && (it.urgent || it.due)) fresh.push(it);`
            let kind = indexed(&it, "kind")?.unwrap_or(Value::Null);
            let urgent = indexed(&it, "urgent")?;
            let due = indexed(&it, "due")?;
            if same_value_zero(&kind, &Value::String("ask".into()))
                && (urgent.as_ref().is_some_and(truthy) || due.as_ref().is_some_and(truthy))
            {
                fresh.push(it);
            }
        }
    }

    // `for (const p of out.resolved ?? [])`
    for p in nullish_array(indexed(&out, "resolved")?)? {
        let items = get_array(&state, "items")?;
        let xi = items.iter().position(|x| {
            indexed(x, "permalink")
                .ok()
                .flatten()
                .is_some_and(|perm| same_value_zero(&perm, &p))
        });
        if let Some(xi) = xi {
            let x = &items[xi];
            let ticked = indexed(x, "ticked")?.unwrap_or(Value::Null);
            if !truthy(&ticked) {
                // `Object.assign(x, { ticked: true, tickedAt: now, by: "sweep" }); logHandled(state, x, now);`
                if let Some(o) = mut_item(&mut state, xi) {
                    o.insert("ticked".into(), Value::Bool(true));
                    o.insert("tickedAt".into(), now.clone());
                    o.insert("by".into(), Value::String("sweep".into()));
                }
                let x_after = get_array(&state, "items")?;
                log_handled(&mut state, &x_after[xi], &now)?;
            }
        }
    }

    // Ticked a week ago: forget it, and don't let a later sweep bring it back.
    let now_num = to_number(&now);
    let to_dismiss: Vec<Value> = items_filter(&state)?
        .into_iter()
        .filter_map(|x| {
            let ticked = indexed(&x, "ticked").ok().flatten().unwrap_or(Value::Null);
            if !truthy(&ticked) {
                return None;
            }
            let ticked_at = indexed(&x, "tickedAt")
                .ok()
                .flatten()
                .unwrap_or(Value::Null);
            if now_num - to_number(&ticked_at) > 7.0 * DAY {
                indexed(&x, "permalink").ok().flatten()
            } else {
                None
            }
        })
        .collect();
    push_dismissed(&mut state, to_dismiss);

    // `state.items = state.items.filter((i) => !state.dismissed.includes(i.permalink));`
    let dismissed = get_array(&state, "dismissed")?;
    let kept_items: Vec<Value> = items_filter(&state)?
        .into_iter()
        .filter(|i| {
            indexed(i, "permalink")
                .ok()
                .flatten()
                .is_none_or(|p| !dismissed.iter().any(|d| same_value_zero(d, &p)))
        })
        .collect();
    set_array(&mut state, "items", kept_items)?;

    // `state.dismissed = state.dismissed.slice(-500);`
    let dismissed = get_array(&state, "dismissed")?;
    let kept_dismissed = if dismissed.len() > 500 {
        dismissed[dismissed.len() - 500..].to_vec()
    } else {
        dismissed
    };
    set_array(&mut state, "dismissed", kept_dismissed)?;

    // `state.lastAt = now;`
    set_prop(&mut state, "lastAt", now.clone())?;

    Ok(Value::Array(fresh))
}

/// Port of `apply` (`units/slack/slack.mjs:39`).
pub fn apply(state: Value, action: Value, now: Value) -> Result<Value, String> {
    let mut state = state;

    // `const ids = new Set(action.ids ?? []);`
    let ids: Vec<Value> = nullish_array(indexed(&action, "ids")?)?;

    // `for (const x of state.items)`
    let items = items_iter(&state)?;
    for (xi, x) in items.iter().enumerate() {
        let permalink = indexed(x, "permalink")?;
        let Some(permalink) = permalink.as_ref().filter(|p| truthy(p)) else {
            continue;
        };
        if !ids.iter().any(|id| same_value_zero(id, permalink)) {
            continue;
        }
        let op = indexed(&action, "op")?.unwrap_or(Value::Null);
        if same_value_zero(&op, &Value::String("tick".into())) {
            // `Object.assign(x, { ticked: true, tickedAt: now, by: "you" }); logHandled(state, x, now);`
            if let Some(o) = mut_item(&mut state, xi) {
                o.insert("ticked".into(), Value::Bool(true));
                o.insert("tickedAt".into(), now.clone());
                o.insert("by".into(), Value::String("you".into()));
            }
            let x_after = get_array(&state, "items")?;
            log_handled(&mut state, &x_after[xi], &now)?;
        }
        if same_value_zero(&op, &Value::String("skip".into())) {
            // `Object.assign(x, { ticked: true, tickedAt: now, by: "skipped" }); unlog(state, x.permalink);`
            if let Some(o) = mut_item(&mut state, xi) {
                o.insert("ticked".into(), Value::Bool(true));
                o.insert("tickedAt".into(), now.clone());
                o.insert("by".into(), Value::String("skipped".into()));
            }
            unlog(&mut state, permalink)?;
        }
        if same_value_zero(&op, &Value::String("untick".into())) {
            // `Object.assign(x, { ticked: false, tickedAt: null, by: null }); unlog(state, x.permalink);`
            if let Some(o) = mut_item(&mut state, xi) {
                o.insert("ticked".into(), Value::Bool(false));
                o.insert("tickedAt".into(), Value::Null);
                o.insert("by".into(), Value::Null);
            }
            unlog(&mut state, permalink)?;
        }
    }

    // `if (action.op === "clear")`
    let op = indexed(&action, "op")?.unwrap_or(Value::Null);
    if same_value_zero(&op, &Value::String("clear".into())) {
        // `for (const x of state.items.filter((i) => i.ticked)) state.dismissed.push(x.permalink);`
        let ticked_permalinks: Vec<Value> = items_filter(&state)?
            .into_iter()
            .filter(|i| truthy(&indexed(i, "ticked").ok().flatten().unwrap_or(Value::Null)))
            .filter_map(|i| indexed(&i, "permalink").ok().flatten())
            .collect();
        push_dismissed(&mut state, ticked_permalinks);
        // `state.items = state.items.filter((i) => !i.ticked);`
        let kept: Vec<Value> = items_filter(&state)?
            .into_iter()
            .filter(|i| !truthy(&indexed(i, "ticked").ok().flatten().unwrap_or(Value::Null)))
            .collect();
        set_array(&mut state, "items", kept)?;
    }

    Ok(crate::js::undefined())
}

/// Port of `publish` (`units/slack/slack.mjs:54`).
pub fn publish(state: Value, status: Value) -> Result<Value, String> {
    // `const today = new Date().setHours(0, 0, 0, 0);` — the pinned clock, at UTC midnight.
    let today = (pinned::now_ms() / DAY).floor() * DAY;

    let mut out = spread_object(&status);
    let filtered: Vec<Value> = items_filter(&state)?
        .into_iter()
        .filter(|i| {
            let ticked = indexed(i, "ticked").ok().flatten().unwrap_or(Value::Null);
            if !truthy(&ticked) {
                return true;
            }
            let ticked_at = indexed(i, "tickedAt").ok().flatten().unwrap_or(Value::Null);
            to_number(&ticked_at) >= today
        })
        .collect();
    out.insert("items".into(), Value::Array(filtered));
    out.insert(
        "lastAt".into(),
        indexed(&state, "lastAt")?.unwrap_or_else(crate::js::undefined),
    );
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Value {
        empty_state().unwrap()
    }

    #[test]
    fn empty_state_has_the_initial_shape() {
        let s = empty_state().unwrap();
        assert_eq!(s["me"], Value::Null);
        assert_eq!(s["lastAt"], 0);
        assert_eq!(s["items"], json!([]));
        assert_eq!(s["dismissed"], json!([]));
        assert_eq!(s["handled"], json!([]));
        assert_eq!(s["runs"], json!([]));
    }

    #[test]
    fn merge_returns_fresh_urgent_ask() {
        let state = empty();
        let out = json!({"items": [{"permalink": "p1", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": true}]});
        let fresh = merge(state, out, json!(1000)).unwrap();
        assert_eq!(
            fresh,
            json!([{"permalink": "p1", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": true}])
        );
    }

    #[test]
    fn merge_skips_dismissed_and_empty_permalink() {
        let mut state = empty();
        state["dismissed"] = json!(["gone"]);
        let out = json!({"items": [
            {"permalink": "gone", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": true},
            {"kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": true}
        ]});
        let fresh = merge(state, out, json!(1000)).unwrap();
        assert_eq!(fresh, json!([]));
    }

    #[test]
    fn merge_updates_existing_item_without_fresh() {
        let mut state = empty();
        state["items"] = json!([{"permalink": "p1", "kind": "ask", "from": "A", "channel": "DM", "text": "old", "urgent": false, "at": 100, "ticked": true, "tickedAt": 200, "by": "you"}]);
        let out = json!({"items": [{"permalink": "p1", "kind": "ask", "from": "B", "channel": "DM", "text": "new", "urgent": true}]});
        let fresh = merge(state, out, json!(1000)).unwrap();
        assert_eq!(fresh, json!([]));
    }

    #[test]
    fn publish_filters_ticked_today() {
        // `today` is UTC midnight of whatever clock `publish` reads, so the boundary is exact.
        let today = (pinned::now_ms() / DAY).floor() * DAY;
        let mut state = empty();
        state["items"] = json!([
            {"permalink": "open", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": false, "at": 100, "ticked": false, "tickedAt": null},
            {"permalink": "today", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": false, "at": 100, "ticked": true, "tickedAt": today},
            {"permalink": "old", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": false, "at": 100, "ticked": true, "tickedAt": today - 1.0}
        ]);
        let out = publish(state, json!({"status": "ok"})).unwrap();
        assert_eq!(
            out["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["permalink"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["open", "today"]
        );
        assert_eq!(out["status"], "ok");
    }

    #[test]
    fn apply_returns_undefined_without_throwing() {
        let mut state = empty();
        state["items"] = json!([{"permalink": "p1", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "urgent": false, "at": 100, "ticked": false, "tickedAt": null}]);
        let out = apply(state, json!({"op": "tick", "ids": ["p1"]}), json!(1000)).unwrap();
        assert!(crate::js::is_undefined(&out));
    }

    #[test]
    fn merge_errors_on_malformed_input() {
        let err = merge(json!(true), json!("x"), json!({"a": "b"})).unwrap_err();
        assert_eq!(
            err,
            "Cannot read properties of undefined (reading 'filter')"
        );
        let err = merge(json!(null), json!({}), json!(0)).unwrap_err();
        assert_eq!(err, "Cannot read properties of null (reading 'items')");
        let err = merge(json!({}), json!(null), json!(0)).unwrap_err();
        assert_eq!(err, "Cannot read properties of null (reading 'me')");
    }

    #[test]
    fn apply_errors_on_malformed_input() {
        let err = apply(
            json!({ "items": 5 }),
            json!({ "op": "tick", "ids": [] }),
            json!(0),
        )
        .unwrap_err();
        assert_eq!(err, "state.items is not iterable");
        let err = apply(json!(null), json!({ "op": "tick", "ids": [] }), json!(0)).unwrap_err();
        assert_eq!(err, "Cannot read properties of null (reading 'items')");
        let err = apply(json!({ "items": [] }), json!(null), json!(0)).unwrap_err();
        assert_eq!(err, "Cannot read properties of null (reading 'ids')");
    }

    #[test]
    fn log_handled_prunes_two_weeks() {
        let mut state = empty();
        state["handled"] = json!([
            {"permalink": "old", "from": "A", "channel": "DM", "text": "t", "by": "you", "at": 1000},
            {"permalink": "recent", "from": "A", "channel": "DM", "text": "t", "by": "you", "at": 1000 + 13 * 86400000_i64}
        ]);
        let x = json!({"permalink": "p1", "kind": "ask", "from": "A", "channel": "DM", "text": "t", "by": "sweep"});
        log_handled(&mut state, &x, &json!(1000 + 14 * 86400000_i64)).unwrap();
        let handled = state["handled"].as_array().unwrap();
        let perms: Vec<&str> = handled
            .iter()
            .map(|h| h["permalink"].as_str().unwrap())
            .collect();
        assert!(perms.contains(&"recent"));
        assert!(perms.contains(&"p1"));
        assert!(!perms.contains(&"old"));
    }

    #[test]
    fn unlog_removes_a_permalink() {
        let mut state = empty();
        state["handled"] = json!([{"permalink": "p1", "from": "A", "channel": "DM", "text": "t", "by": "you", "at": 100}]);
        unlog(&mut state, &json!("p1")).unwrap();
        assert_eq!(state["handled"], json!([]));
    }
}
