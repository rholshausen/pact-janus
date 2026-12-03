//! The shape of the document [`crate::document`] decodes a message to (ADR 0123 decision 5), which
//! `janus derive` writes from a `.proto`, and each place that shape admits more than the descriptors
//! say.

use crate::document::well_known;
use prost_reflect::{Cardinality, FieldDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// One place the shape admits more than the descriptors say: a code, where (the field's full name,
/// `.pkg.Message.field`) and why.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Loss {
  pub code: &'static str,
  pub at: String,
  pub message: String,
}

/// What the mapping needs beside the descriptors.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
  /// A `repeated` or `map` field is never empty, rather than possibly empty.
  pub assume_non_empty: bool,
}

/// The shape of `message`'s document, and what it lost.
pub fn of(message: &MessageDescriptor, options: Options) -> (Value, Vec<Loss>) {
  let mut mapping = Mapping {
    options,
    losses: Vec::new(),
    within: Vec::new(),
    oneofs: BTreeSet::new(),
  };
  let shape = mapping.message(message);
  mapping.losses.sort();
  mapping.losses.dedup();
  (shape, mapping.losses)
}

struct Mapping {
  options: Options,
  losses: Vec<Loss>,
  /// The messages being mapped, outermost first: one met again contains itself.
  within: Vec<String>,
  oneofs: BTreeSet<String>,
}

impl Mapping {
  fn lose(&mut self, code: &'static str, at: String, message: String) {
    self.losses.push(Loss { code, at, message });
  }

  fn message(&mut self, message: &MessageDescriptor) -> Value {
    if well_known(message) {
      return well_known_shape(message);
    }
    self.within.push(message.full_name().to_string());
    let mut members = Map::new();
    for field in message.fields() {
      let shape = self.field(&field);
      let shape = match field.containing_oneof().filter(|oneof| !is_synthetic(oneof)) {
        Some(oneof) => {
          if self.oneofs.insert(oneof.full_name().to_string()) {
            self.lose(
              "oneof-unexclusive",
              format!(".{}", oneof.full_name()),
              format!(
                "a shape cannot say that at most one of the fields of oneof '{}' is set, so each is \
                 optional and any number of them are admitted",
                oneof.name()
              ),
            );
          }
          optional(shape)
        }
        None if field.supports_presence() && field.cardinality() != Cardinality::Required => optional(shape),
        None => shape,
      };
      members.insert(field.name().to_string(), shape);
    }
    self.within.pop();
    json!({ "members": members, "shape": "object" })
  }

  fn field(&mut self, field: &FieldDescriptor) -> Value {
    let at = format!(".{}", field.full_name());
    let min = u64::from(self.options.assume_non_empty);
    if field.is_map() {
      let entry = field
        .kind()
        .as_message()
        .cloned()
        .expect("a map field's kind is its entry");
      let keys = key_shape(&entry.map_entry_key_field().kind());
      let values = self.kind(&entry.map_entry_value_field().kind(), &at);
      self.unstated(&at, "map");
      return json!({ "keys": keys, "min": min, "shape": "each-entry", "values": values });
    }
    if field.is_list() {
      let items = self.kind(&field.kind(), &at);
      self.unstated(&at, "repeated field");
      return json!({ "items": items, "min": min, "shape": "each-like" });
    }
    self.kind(&field.kind(), &at)
  }

  fn unstated(&mut self, at: &str, what: &str) {
    let message = if self.options.assume_non_empty {
      format!("a protobuf {what} may be empty, and --assume-non-empty writes it as never empty")
    } else {
      format!(
        "a protobuf {what} cannot say it is never empty, so it is written as possibly empty, which \
         a consumer that needs an element is reported against"
      )
    };
    let code = if self.options.assume_non_empty {
      "cardinality-assumed"
    } else {
      "cardinality-unstated"
    };
    self.lose(code, at.to_string(), message);
  }

  fn kind(&mut self, kind: &Kind, at: &str) -> Value {
    match kind {
      Kind::Double | Kind::Float => json!({ "example": 1.5, "shape": "decimal" }),
      Kind::Int32
      | Kind::Sint32
      | Kind::Sfixed32
      | Kind::Int64
      | Kind::Sint64
      | Kind::Sfixed64
      | Kind::Uint32
      | Kind::Fixed32
      | Kind::Uint64
      | Kind::Fixed64 => json!({ "example": 1, "shape": "integer" }),
      Kind::Bool => json!({ "example": true, "shape": "boolean" }),
      Kind::String => json!({ "example": "text", "shape": "string" }),
      // Base64 text: only a whole document can be bytes on the component pipe.
      Kind::Bytes => json!({ "example": "", "shape": "string" }),
      Kind::Enum(descriptor) => {
        let options: Vec<Value> = descriptor.values().map(|value| json!(value.name())).collect();
        match options.as_slice() {
          [only] => json!({ "example": only, "shape": "equality" }),
          _ => json!({ "example": options[0], "options": options, "shape": "any-of" }),
        }
      }
      Kind::Message(message) => {
        if self.within.iter().any(|name| name == message.full_name()) {
          self.lose(
            "recursion-cut",
            at.to_string(),
            format!(
              "the message .{} contains itself here, so from here any value is admitted",
              message.full_name()
            ),
          );
          return json!({ "shape": "any" });
        }
        self.message(message)
      }
    }
  }
}

/// A proto3 `optional` field's oneof, which only gives it presence.
fn is_synthetic(oneof: &prost_reflect::OneofDescriptor) -> bool {
  oneof.is_synthetic()
}

fn optional(shape: Value) -> Value {
  json!({ "of": shape, "shape": "optional" })
}

/// A map key's text, as the document keys a map.
fn key_shape(kind: &Kind) -> Value {
  match kind {
    Kind::String => json!({ "example": "key", "shape": "string" }),
    Kind::Bool => json!({ "example": "true", "options": ["true", "false"], "shape": "any-of" }),
    Kind::Uint32 | Kind::Fixed32 | Kind::Uint64 | Kind::Fixed64 => {
      json!({ "example": "1", "pattern": "[0-9]+", "shape": "regex" })
    }
    _ => json!({ "example": "1", "pattern": "-?[0-9]+", "shape": "regex" }),
  }
}

/// The shape of a well-known type's JSON mapping.
fn well_known_shape(message: &MessageDescriptor) -> Value {
  let name = message.full_name().trim_start_matches("google.protobuf.");
  match name {
    "Timestamp" => json!({ "example": "1970-01-01T00:00:00Z", "shape": "string" }),
    "Duration" => json!({ "example": "1s", "shape": "string" }),
    "FieldMask" => json!({ "example": "a.b", "shape": "string" }),
    "DoubleValue" | "FloatValue" => json!({ "example": 1.5, "shape": "decimal" }),
    "Int64Value" | "UInt64Value" | "Int32Value" | "UInt32Value" => {
      json!({ "example": 1, "shape": "integer" })
    }
    "BoolValue" => json!({ "example": true, "shape": "boolean" }),
    "StringValue" | "BytesValue" => json!({ "example": "", "shape": "string" }),
    "Struct" => json!({ "keys": { "example": "key", "shape": "string" }, "min": 0, "shape": "each-entry",
                        "values": { "shape": "any" } }),
    "ListValue" => json!({ "items": { "shape": "any" }, "min": 0, "shape": "each-like" }),
    "Empty" => json!({ "members": {}, "shape": "object" }),
    "Any" => json!({ "members": { "@type": { "example": "type.googleapis.com/a.B", "shape": "string" } },
                     "shape": "object" }),
    _ => json!({ "shape": "any" }),
  }
}
