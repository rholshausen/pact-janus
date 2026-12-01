//! `csv:flag`: a yes or no, which one CSV spells `true` and `false` and another `1` and `0`.
//!
//! `{ "shape": "csv:flag" }` admits both spellings, and `"spelling": "word"` or `"digit"` admits one. A
//! consumer that says it reads either has to show that it does, so the operator's handshake entry declares
//! the facet `spelling`, and an unnarrowed flag contributes a dimension with a point for each spelling
//! (component-interfaces spec §7.4). A point's `members` narrow the operator to its spelling, and its
//! `value` is a field spelt that way.

use crate::error;
use serde_json::{Value, json};

pub const OPERATOR: &str = "csv:flag";
pub const FACET: &str = "spelling";

/// `matcher/apply` of `csv:flag`, for one value and the operator's members.
pub fn apply(value: &Value, members: &Value) -> Value {
  let admitted: &[&str] = match members.get("spelling").and_then(Value::as_str) {
    None => &["true", "false", "1", "0"],
    Some("word") => &["true", "false"],
    Some("digit") => &["1", "0"],
    Some(other) => {
      return json!({ "status": "error",
                     "message": format!("a csv:flag's spelling is word or digit, not '{other}'") });
    }
  };
  if value.as_str().is_some_and(|text| admitted.contains(&text)) {
    json!({ "status": "ok" })
  } else {
    json!({ "status": "error",
            "message": format!("expected one of {}, got {value}", admitted.join(", ")) })
  }
}

/// `matcher/variant-space`: a point for each spelling, unless the shape has already chosen one. The
/// answer depends on the request alone, so it is the same whenever it is asked.
pub fn variant_space(body: &Value) -> Result<Value, Value> {
  let operator = body.get("operator").and_then(Value::as_str).unwrap_or_default();
  if operator != OPERATOR {
    return Err(error(
      "unknown-operator",
      "document",
      &format!("the csv component has no dimensions for '{operator}'"),
      Some(json!({ "operator": operator })),
    ));
  }
  let Some(path) = body.get("path").and_then(Value::as_str) else {
    return Err(error(
      "malformed-frame",
      "protocol",
      "matcher/variant-space needs a 'path'",
      None,
    ));
  };
  if body.pointer("/node/spelling").is_some() {
    return Ok(json!({ "dimensions": [] }));
  }
  Ok(json!({ "dimensions": [ {
    "id": format!("{path}#{FACET}"), "path": path, "facet": FACET, "operator": OPERATOR,
    "points": [
      { "name": "digit", "members": { "spelling": "digit" }, "value": "1" },
      { "name": "word", "members": { "spelling": "word" }, "value": "true" } ],
    "default": "word" } ] }))
}
