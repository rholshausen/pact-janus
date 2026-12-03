//! `content/compile` (spec §6.3, ADR 0123 decision 3): refusing a shape the message cannot carry. An
//! `object` member that names no field is a misspelling, which is better found while the author looks
//! at the interaction than when a mock fails to encode its reply.

use crate::document::{member_path, well_known};
use prost_reflect::{Kind, MessageDescriptor};
use serde_json::Value;

/// The first place `shape` names a field `message` does not have, as a path from `path` and why.
pub fn refusal(message: &MessageDescriptor, shape: &Value, path: &str) -> Option<(String, String)> {
  walk(&Kind::Message(message.clone()), shape, path)
}

fn walk(kind: &Kind, shape: &Value, path: &str) -> Option<(String, String)> {
  let operator = shape.get("shape").and_then(Value::as_str).unwrap_or_default();
  match operator {
    "optional" | "nullable" => walk(kind, shape.get("of")?, path),
    "one-of" => shape
      .get("alternatives")
      .and_then(Value::as_object)?
      .values()
      .find_map(|alternative| walk(kind, alternative, path)),
    "object" => {
      let message = match kind {
        Kind::Message(message) if !well_known(message) => message,
        _ => return None,
      };
      for (name, member) in shape.get("members").and_then(Value::as_object)? {
        let at = member_path(path, name);
        let Some(field) = message.get_field_by_name(name) else {
          return Some((
            at,
            format!("the message .{} has no field '{name}'", message.full_name()),
          ));
        };
        // An element's or a value's shape is under `each-like` or `each-entry`; the field's kind is
        // the element's or the map entry's.
        let found = if field.is_map() {
          let entry = field.kind().as_message().cloned()?;
          walk_collection(&entry.map_entry_value_field().kind(), member, &at)
        } else if field.is_list() {
          walk_collection(&field.kind(), member, &at)
        } else {
          walk(&field.kind(), member, &at)
        };
        if found.is_some() {
          return found;
        }
      }
      None
    }
    _ => None,
  }
}

fn walk_collection(element: &Kind, shape: &Value, path: &str) -> Option<(String, String)> {
  match shape.get("shape").and_then(Value::as_str).unwrap_or_default() {
    "optional" | "nullable" => walk_collection(element, shape.get("of")?, path),
    "each-like" => walk(element, shape.get("items")?, &format!("{path}[*]")),
    "each-entry" => walk(element, shape.get("values")?, &format!("{path}[*]")),
    "array" | "contains" => shape
      .get("entries")
      .and_then(Value::as_array)?
      .iter()
      .enumerate()
      .find_map(|(index, entry)| walk(element, entry, &format!("{path}[{index}]"))),
    "object" => shape
      .get("members")
      .and_then(Value::as_object)?
      .iter()
      .find_map(|(key, member)| walk(element, member, &member_path(path, key))),
    _ => None,
  }
}
