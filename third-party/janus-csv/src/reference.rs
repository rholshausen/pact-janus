//! `csv:reference`: a fresh reference, such as `ORD-4821730956`, for a column that must not repeat one
//! (component-interfaces spec §7.3). `config.prefix` goes before the number.

use crate::error;
use serde_json::{Value, json};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub const GENERATOR: &str = "csv:reference";

pub fn generate(body: &Value) -> Result<Value, Value> {
  let generator = body.get("generator").and_then(Value::as_str).unwrap_or_default();
  if generator != GENERATOR {
    return Err(error(
      "unknown-generator",
      "document",
      &format!("the csv component has no generator '{generator}'"),
      Some(json!({ "generator": generator })),
    ));
  }
  let prefix = match body.pointer("/config/prefix") {
    None => "",
    Some(Value::String(prefix)) => prefix,
    Some(_) => {
      return Err(error(
        "invalid-config",
        "document",
        "a csv:reference's prefix is text",
        Some(json!({ "generator": generator })),
      ));
    }
  };
  // The standard library seeds each `RandomState` from the component's own runtime.
  let number = RandomState::new().build_hasher().finish() % 10_000_000_000;
  Ok(json!({ "value": { "content": format!("{prefix}{number:010}") } }))
}
