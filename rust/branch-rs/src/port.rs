//! The Rust port of `units/branch/`.
//!
//! Each function reproduces the matching logic shared by cc-board, cc-linear, cc-tabs,
//! cc-tasks and cc-task.mjs over plain JSON branch/issue data. `Err` is returned where the
//! source throws. The team regex in `key_of` is built at runtime from the issue list, exactly
//! as the source builds it.

#![forbid(unsafe_code)]

use regex::Regex;
use serde_json::Value;

fn is_nullish(v: &Value) -> bool {
    v.is_null() || crate::js::is_undefined(v)
}

// JS `v[k]`: throws on null/undefined, boxes primitives and missing properties to `undefined`.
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

// JS `v.toLowerCase()` on the result of a property access (`None` = `undefined`). Throws the
// same message the source's `err.message` carries.
fn to_lowercase(v: Option<Value>, source: &str) -> Result<String, String> {
    match v {
        Some(Value::String(s)) => Ok(s.to_lowercase()),
        Some(Value::Null) => Err("Cannot read properties of null (reading 'toLowerCase')".into()),
        None => Err("Cannot read properties of undefined (reading 'toLowerCase')".into()),
        Some(v) if crate::js::is_undefined(&v) => {
            Err("Cannot read properties of undefined (reading 'toLowerCase')".into())
        }
        Some(_) => Err(format!("{source}.toLowerCase is not a function")),
    }
}

// `(issues ?? [])` (or `(branches ?? [])`) as an array; the JS not-a-function message otherwise.
fn coalesce_array<'a>(v: &'a Value, source: &str, method: &str) -> Result<&'a [Value], String> {
    if is_nullish(v) {
        return Ok(&[]);
    }
    match v {
        Value::Array(a) => Ok(a),
        _ => Err(format!("{source}.{method} is not a function")),
    }
}

// The predicate shared by `issueFor` and `keyOf`, on the already-lowercased branch `b`:
// `b === (i.branchName ?? "").toLowerCase() || b.includes(i.identifier.toLowerCase())`.
fn branch_matches_issue(b: &str, i: &Value) -> Result<bool, String> {
    let branch_name = match indexed(i, "branchName")? {
        Some(Value::Null) | None => Value::String(String::new()),
        Some(v) => v,
    };
    let bn = to_lowercase(Some(branch_name), "(i.branchName ?? \"\")")?;
    if b == bn {
        return Ok(true);
    }
    let id = to_lowercase(indexed(i, "identifier")?, "i.identifier")?;
    Ok(b.contains(&id))
}

// JS `v.split("-")[0].toLowerCase()` on the identifier: throws when `v` is not a string.
fn split_prefix(identifier: Option<Value>) -> Result<String, String> {
    match identifier {
        Some(Value::String(s)) => Ok(s.split('-').next().unwrap_or("").to_lowercase()),
        Some(Value::Null) => Err("Cannot read properties of null (reading 'split')".into()),
        None => Err("Cannot read properties of undefined (reading 'split')".into()),
        Some(v) if crate::js::is_undefined(&v) => {
            Err("Cannot read properties of undefined (reading 'split')".into())
        }
        Some(_) => Err("i.identifier.split is not a function".into()),
    }
}

// The team prefixes, deduped in first-seen order and lowercased.
fn teams_of_impl(issues: &Value) -> Result<Vec<String>, String> {
    let list = coalesce_array(issues, "(issues ?? [])", "map")?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for i in list {
        let prefix = split_prefix(indexed(i, "identifier")?)?;
        if seen.insert(prefix.clone()) {
            out.push(prefix);
        }
    }
    Ok(out)
}

/// Port of `teamsOf` (`units/branch/branch.mjs:7`).
pub fn teams_of(issues: Value) -> Result<Value, String> {
    Ok(Value::Array(
        teams_of_impl(&issues)?
            .into_iter()
            .map(Value::String)
            .collect(),
    ))
}

/// Port of `issueFor` (`units/branch/branch.mjs:12`).
pub fn issue_for(branch: Value, issues: Value) -> Result<Value, String> {
    let bv = if is_nullish(&branch) {
        Value::String(String::new())
    } else {
        branch
    };
    let b = to_lowercase(Some(bv), "(branch ?? \"\")")?;
    if b.is_empty() {
        return Ok(Value::Null);
    }
    let list = coalesce_array(&issues, "(issues ?? [])", "find")?;
    for i in list {
        if branch_matches_issue(&b, i)? {
            return Ok(i.clone());
        }
    }
    Ok(Value::Null)
}

/// Port of `linkOf` (`units/branch/branch.mjs:20`).
pub fn link_of(issue: Value, branches: Value) -> Result<Value, String> {
    let id = to_lowercase(indexed(&issue, "identifier")?, "issue.identifier")?;
    let branch_name = indexed(&issue, "branchName")?;
    let list = coalesce_array(&branches, "(branches ?? [])", "find")?;
    for b in list {
        if branch_name.as_ref() == Some(b) {
            return Ok(b.clone());
        }
        let bl = to_lowercase(Some(b.clone()), "b")?;
        if bl.contains(&id) {
            return Ok(b.clone());
        }
    }
    Ok(Value::Null)
}

/// Port of `keyOf` (`units/branch/branch.mjs:27`).
pub fn key_of(branch: Value, issues: Value) -> Result<Value, String> {
    let bv = if is_nullish(&branch) {
        Value::String(String::new())
    } else {
        branch
    };
    let b = to_lowercase(Some(bv), "(branch ?? \"\")")?;
    if !b.is_empty() {
        let list = coalesce_array(&issues, "(issues ?? [])", "find")?;
        for i in list {
            if branch_matches_issue(&b, i)? {
                // `if (hit) return hit.identifier`: a missing identifier is `undefined`.
                return Ok(indexed(i, "identifier")?.unwrap_or_else(crate::js::undefined));
            }
        }
    }
    let teams = teams_of_impl(&issues)?;
    if b.is_empty() || teams.is_empty() {
        return Ok(Value::Null);
    }
    let pattern = format!("(?:^|[^a-z])({})-(\\d+)", teams.join("|"));
    let re = Regex::new(&pattern).map_err(|e| format!("Invalid regular expression: {e}"))?;
    match re.captures(&b) {
        Some(caps) => {
            let team = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let digits = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            Ok(Value::String(format!("{}-{}", team.to_uppercase(), digits)))
        }
        None => Ok(Value::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!([
            { "identifier": "ENG-412", "branchName": "feature/eng-412-auth", "title": "Add auth" },
            { "identifier": "INFRA-7", "branchName": null, "title": "Scale CI" },
            { "identifier": "ENG-99", "branchName": "fix/eng-99", "title": "Fix leak" },
        ])
    }

    #[test]
    fn ports_match_source() {
        assert_eq!(teams_of(sample()).unwrap(), json!(["eng", "infra"]));
        assert_eq!(
            issue_for(json!("feature/eng-412-auth"), sample()).unwrap()["identifier"],
            "ENG-412"
        );
        assert_eq!(issue_for(json!("main"), sample()).unwrap(), Value::Null);
        assert_eq!(key_of(json!("eng-500-fix"), sample()).unwrap(), "ENG-500");
        assert_eq!(key_of(json!("main"), sample()).unwrap(), Value::Null);
        assert_eq!(
            link_of(
                sample()[0].clone(),
                json!(["other", "feature/eng-412-auth"])
            )
            .unwrap(),
            "feature/eng-412-auth"
        );
        assert_eq!(
            link_of(sample()[0].clone(), json!(["main", "dev"])).unwrap(),
            Value::Null
        );
    }
}
