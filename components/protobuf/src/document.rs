//! A protobuf message as a document and back (ADR 0123 decision 3): the proto3 JSON mapping, but with
//! each field named as the `.proto` names it, presence as the wire has it, and 64-bit integers as
//! numbers.
//!
//! - A message is an object with a member per field, in declaration order. A field with no presence (a
//!   proto3 scalar, enum, `repeated` or `map` field) is always a member, holding its default when the
//!   wire omits it, since the wire cannot tell the two apart. A field with presence (a message field,
//!   `optional`, a `oneof` member) is a member only when it is set.
//! - Integers of every width are numbers. A `float` is written at its own shortest precision. A
//!   non-finite float is `"NaN"`, `"Infinity"` or `"-Infinity"`. `bytes` is base64 text, because only a
//!   whole document can be bytes on the component pipe.
//! - An enum is its value's name, or its number when the descriptors name none. A `map` is an object
//!   keyed by the key's text, in key order. A `repeated` field is an array.
//! - A well-known type is its JSON mapping, which `prost-reflect` writes.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD as BASE64, URL_SAFE as BASE64_URL};
use prost::Message as _;
use prost_reflect::ReflectMessage as _;
use prost_reflect::{
  DeserializeOptions, DynamicMessage, FieldDescriptor, Kind, MapKey, MessageDescriptor, SerializeOptions,
  Value as Proto,
};
use serde_json::{Map, Number, Value, json};
use std::collections::HashMap;

/// The well-known types' package: a message in it is written as its JSON mapping.
const WELL_KNOWN: &str = "google.protobuf.";

/// Whether `message` is one of the well-known types the JSON mapping writes in a form of its own.
pub fn well_known(message: &MessageDescriptor) -> bool {
  message.full_name().starts_with(WELL_KNOWN)
}

/// A decoded message, and whether any message in it carried fields its descriptors do not name.
pub struct Decoded {
  pub document: Value,
  pub unknown_fields: bool,
}

/// `octets` as the message `message` describes.
pub fn decode(message: &MessageDescriptor, octets: &[u8]) -> Result<Decoded, String> {
  let decoded = DynamicMessage::decode(message.clone(), octets).map_err(|err| err.to_string())?;
  let mut unknown_fields = false;
  let document = message_document(&decoded, &mut unknown_fields)?;
  Ok(Decoded {
    document,
    unknown_fields,
  })
}

fn message_document(message: &DynamicMessage, unknown: &mut bool) -> Result<Value, String> {
  let descriptor = message.descriptor();
  if well_known(&descriptor) {
    return mapped(message);
  }
  *unknown |= message.unknown_fields().next().is_some();
  let mut members = Map::new();
  for field in descriptor.fields() {
    if field.supports_presence() && !message.has_field(&field) {
      continue;
    }
    let value = message.get_field(&field);
    members.insert(field.name().to_string(), field_document(&field, &value, unknown)?);
  }
  Ok(Value::Object(members))
}

fn field_document(field: &FieldDescriptor, value: &Proto, unknown: &mut bool) -> Result<Value, String> {
  let kind = field.kind();
  match value {
    Proto::List(items) => items
      .iter()
      .map(|item| scalar_document(&kind, item, unknown))
      .collect::<Result<Vec<_>, _>>()
      .map(Value::Array),
    Proto::Map(entries) => {
      let entry = kind
        .as_message()
        .cloned()
        .ok_or("a map field with no entry type")?;
      let value_kind = entry.map_entry_value_field().kind();
      let mut sorted: Vec<(&MapKey, &Proto)> = entries.iter().collect();
      sorted.sort_by_key(|(key, _)| *key);
      let mut members = Map::new();
      for (key, value) in sorted {
        members.insert(key_text(key), scalar_document(&value_kind, value, unknown)?);
      }
      Ok(Value::Object(members))
    }
    value => scalar_document(&kind, value, unknown),
  }
}

fn key_text(key: &MapKey) -> String {
  match key {
    MapKey::Bool(value) => value.to_string(),
    MapKey::I32(value) => value.to_string(),
    MapKey::I64(value) => value.to_string(),
    MapKey::U32(value) => value.to_string(),
    MapKey::U64(value) => value.to_string(),
    MapKey::String(value) => value.clone(),
  }
}

fn scalar_document(kind: &Kind, value: &Proto, unknown: &mut bool) -> Result<Value, String> {
  Ok(match value {
    Proto::Bool(value) => Value::Bool(*value),
    Proto::I32(value) => json!(value),
    Proto::I64(value) => json!(value),
    Proto::U32(value) => json!(value),
    Proto::U64(value) => json!(value),
    // At its own precision: 0.1f32 is 0.1, not the 0.10000000149011612 it widens to.
    Proto::F32(value) => float(*value as f64, value.to_string().parse().ok()),
    Proto::F64(value) => float(*value, Some(*value)),
    Proto::String(value) => Value::String(value.clone()),
    Proto::Bytes(value) => Value::String(BASE64.encode(value)),
    Proto::EnumNumber(number) => match kind.as_enum().and_then(|e| e.get_value(*number)) {
      Some(named) => Value::String(named.name().to_string()),
      None => json!(number),
    },
    Proto::Message(message) => message_document(message, unknown)?,
    Proto::List(_) | Proto::Map(_) => return Err("a list or map where a single value belongs".to_string()),
  })
}

fn float(value: f64, shortest: Option<f64>) -> Value {
  if value.is_nan() {
    Value::String("NaN".to_string())
  } else if value.is_infinite() {
    Value::String(if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string())
  } else {
    Number::from_f64(shortest.unwrap_or(value))
      .map(Value::Number)
      .unwrap_or(Value::Null)
  }
}

/// A well-known type as its JSON mapping, 64-bit integers as numbers.
fn mapped(message: &DynamicMessage) -> Result<Value, String> {
  let options = SerializeOptions::new()
    .stringify_64_bit_integers(false)
    .skip_default_fields(false);
  message
    .serialize_with_options(serde_json::value::Serializer, &options)
    .map_err(|err| format!("writing a {}: {err}", message.descriptor().full_name()))
}

/// Why a document could not be encoded, and where: a path into the document, `$` for its root.
#[derive(Debug)]
pub struct EncodeError {
  pub path: String,
  pub message: String,
}

fn encode_error(path: &str, message: impl Into<String>) -> EncodeError {
  EncodeError {
    path: path.to_string(),
    message: message.into(),
  }
}

/// `document` as the octets of the message `message` describes.
pub fn encode(message: &MessageDescriptor, document: &Value) -> Result<Vec<u8>, EncodeError> {
  let octets = message_of(message, document, "$")?.encode_to_vec();
  Ok(ordered(message, &octets).unwrap_or(octets))
}

/// `octets` with each map's entries in key order, in every message they hold. A dynamic message keeps
/// a map in a hash map, so the order it writes entries in is not the same twice; the wire allows any
/// order, and a component's answer is the same every time. Only entries move, so every length stays as
/// it was. `None` for octets that are not a well-formed message, which the encoder never writes.
fn ordered(message: &MessageDescriptor, mut octets: &[u8]) -> Option<Vec<u8>> {
  let mut fields: Vec<(u32, Vec<u8>, &[u8])> = Vec::new();
  while !octets.is_empty() {
    let start = octets;
    let tag = varint(&mut octets)?;
    let payload = match tag & 7 {
      0 => {
        varint(&mut octets)?;
        &start[..0]
      }
      1 => {
        octets = octets.get(8..)?;
        &start[..0]
      }
      2 => {
        let length = usize::try_from(varint(&mut octets)?).ok()?;
        let payload = octets.get(..length)?;
        octets = &octets[length..];
        payload
      }
      5 => {
        octets = octets.get(4..)?;
        &start[..0]
      }
      _ => return None,
    };
    let consumed = start.len() - octets.len();
    let whole = &start[..consumed];
    let number = u32::try_from(tag >> 3).ok()?;
    let field = message.get_field(number).filter(|_| tag & 7 == 2);
    let mut written = whole[..consumed - payload.len()].to_vec();
    match field.as_ref().map(|field| (field.is_map(), field.kind())) {
      Some((true, Kind::Message(entry))) => written.extend(ordered(&entry, payload)?),
      Some((false, Kind::Message(inner))) if !well_known(&inner) => written.extend(ordered(&inner, payload)?),
      _ => written.extend_from_slice(payload),
    }
    fields.push((number, written, payload));
  }
  let mut out = Vec::new();
  let mut index = 0;
  while index < fields.len() {
    let number = fields[index].0;
    let run = fields[index..]
      .iter()
      .take_while(|(other, _, _)| *other == number)
      .count();
    let group = &mut fields[index..index + run];
    if let Some(field) = message.get_field(number).filter(FieldDescriptor::is_map)
      && let Kind::Message(entry) = field.kind()
    {
      let key = |payload: &[u8]| {
        DynamicMessage::decode(entry.clone(), payload)
          .ok()
          .and_then(|decoded| {
            decoded
              .get_field(&entry.map_entry_key_field())
              .as_ref()
              .clone()
              .into_map_key()
          })
      };
      group.sort_by_cached_key(|(_, _, payload)| key(payload));
    }
    for (_, written, _) in group.iter() {
      out.extend_from_slice(written);
    }
    index += run;
  }
  Some(out)
}

fn varint(octets: &mut &[u8]) -> Option<u64> {
  let mut value = 0u64;
  for (index, byte) in octets.iter().enumerate().take(10) {
    value |= u64::from(byte & 0x7f) << (7 * index);
    if byte & 0x80 == 0 {
      *octets = &octets[index + 1..];
      return Some(value);
    }
  }
  None
}

fn message_of(
  descriptor: &MessageDescriptor,
  document: &Value,
  path: &str,
) -> Result<DynamicMessage, EncodeError> {
  if well_known(descriptor) {
    return DynamicMessage::deserialize_with_options(
      descriptor.clone(),
      document,
      &DeserializeOptions::new(),
    )
    .map_err(|err| encode_error(path, format!("not a {}: {err}", descriptor.full_name())));
  }
  let members = document
    .as_object()
    .ok_or_else(|| encode_error(path, format!("a .{} is an object", descriptor.full_name())))?;
  let mut message = DynamicMessage::new(descriptor.clone());
  for (name, member) in members {
    let at = member_path(path, name);
    let field = descriptor.get_field_by_name(name).ok_or_else(|| {
      encode_error(
        &at,
        format!("the message .{} has no field '{name}'", descriptor.full_name()),
      )
    })?;
    if member.is_null() {
      continue;
    }
    let value = field_value(&field, member, &at)?;
    message.set_field(&field, value);
  }
  Ok(message)
}

fn field_value(field: &FieldDescriptor, member: &Value, path: &str) -> Result<Proto, EncodeError> {
  let kind = field.kind();
  if field.is_map() {
    let entry = kind
      .as_message()
      .cloned()
      .expect("a map field's kind is its entry");
    let (key_field, value_field) = (entry.map_entry_key_field(), entry.map_entry_value_field());
    let members = member
      .as_object()
      .ok_or_else(|| encode_error(path, "a map is an object"))?;
    let mut entries = HashMap::new();
    for (key, value) in members {
      let at = member_path(path, key);
      let key = map_key(&key_field.kind(), key).ok_or_else(|| encode_error(&at, "not a key of this map"))?;
      entries.insert(key, scalar_value(&value_field.kind(), value, &at)?);
    }
    return Ok(Proto::Map(entries));
  }
  if field.is_list() {
    let items = member
      .as_array()
      .ok_or_else(|| encode_error(path, "a repeated field is an array"))?;
    return items
      .iter()
      .enumerate()
      .map(|(index, item)| scalar_value(&kind, item, &format!("{path}[{index}]")))
      .collect::<Result<Vec<_>, _>>()
      .map(Proto::List);
  }
  scalar_value(&kind, member, path)
}

fn map_key(kind: &Kind, key: &str) -> Option<MapKey> {
  Some(match kind {
    Kind::Bool => MapKey::Bool(key.parse().ok()?),
    Kind::Int32 | Kind::Sint32 | Kind::Sfixed32 => MapKey::I32(key.parse().ok()?),
    Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 => MapKey::I64(key.parse().ok()?),
    Kind::Uint32 | Kind::Fixed32 => MapKey::U32(key.parse().ok()?),
    Kind::Uint64 | Kind::Fixed64 => MapKey::U64(key.parse().ok()?),
    Kind::String => MapKey::String(key.to_string()),
    _ => return None,
  })
}

fn scalar_value(kind: &Kind, value: &Value, path: &str) -> Result<Proto, EncodeError> {
  let wrong = |what: &str| encode_error(path, format!("{what}, not {}", describe(value)));
  Ok(match kind {
    Kind::Double => Proto::F64(floating(value).ok_or_else(|| wrong("a double is a number"))?),
    Kind::Float => Proto::F32(floating(value).ok_or_else(|| wrong("a float is a number"))? as f32),
    Kind::Int32 | Kind::Sint32 | Kind::Sfixed32 => Proto::I32(
      integer(value)
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| wrong("a 32-bit integer"))?,
    ),
    Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 => Proto::I64(
      integer(value)
        .and_then(|value| i64::try_from(value).ok())
        .ok_or_else(|| wrong("a 64-bit integer"))?,
    ),
    Kind::Uint32 | Kind::Fixed32 => Proto::U32(
      integer(value)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| wrong("an unsigned 32-bit integer"))?,
    ),
    Kind::Uint64 | Kind::Fixed64 => Proto::U64(
      integer(value)
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| wrong("an unsigned 64-bit integer"))?,
    ),
    Kind::Bool => Proto::Bool(value.as_bool().ok_or_else(|| wrong("a bool is true or false"))?),
    Kind::String => Proto::String(
      value
        .as_str()
        .ok_or_else(|| wrong("a string is text"))?
        .to_string(),
    ),
    Kind::Bytes => {
      let text = value.as_str().ok_or_else(|| wrong("bytes are base64 text"))?;
      Proto::Bytes(
        BASE64
          .decode(text)
          .or_else(|_| BASE64_URL.decode(text))
          .map_err(|_| wrong("bytes are base64 text"))?
          .into(),
      )
    }
    Kind::Enum(descriptor) => match value {
      Value::String(name) => Proto::EnumNumber(
        descriptor
          .get_value_by_name(name)
          .ok_or_else(|| {
            encode_error(
              path,
              format!("the enum .{} has no value '{name}'", descriptor.full_name()),
            )
          })?
          .number(),
      ),
      value => Proto::EnumNumber(
        integer(value)
          .and_then(|value| i32::try_from(value).ok())
          .ok_or_else(|| wrong("an enum is a value's name or number"))?,
      ),
    },
    Kind::Message(descriptor) => Proto::Message(message_of(descriptor, value, path)?),
  })
}

/// A number as a float, or a non-finite float's name.
fn floating(value: &Value) -> Option<f64> {
  match value {
    Value::Number(number) => number.as_f64(),
    Value::String(text) => match text.as_str() {
      "NaN" => Some(f64::NAN),
      "Infinity" => Some(f64::INFINITY),
      "-Infinity" => Some(f64::NEG_INFINITY),
      _ => None,
    },
    _ => None,
  }
}

/// A whole number, written as a number or, as the JSON mapping writes a 64-bit one, as text.
fn integer(value: &Value) -> Option<i128> {
  match value {
    Value::Number(number) => number
      .as_i64()
      .map(i128::from)
      .or_else(|| number.as_u64().map(i128::from))
      .or_else(|| {
        number
          .as_f64()
          .filter(|float| float.fract() == 0.0 && float.abs() < 2f64.powi(63))
          .map(|float| float as i128)
      }),
    Value::String(text) => text.parse().ok(),
    _ => None,
  }
}

fn describe(value: &Value) -> String {
  match value {
    Value::Null => "null".to_string(),
    Value::Bool(_) => "a boolean".to_string(),
    Value::Number(_) => "a number".to_string(),
    Value::String(_) => "a string".to_string(),
    Value::Array(_) => "an array".to_string(),
    Value::Object(_) => "an object".to_string(),
  }
}

/// `path` and then `name`: `.name` where that reads unambiguously, `['name']` otherwise.
pub fn member_path(path: &str, name: &str) -> String {
  if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
    format!("{path}.{name}")
  } else {
    format!("{path}['{}']", name.replace('\'', "\\'"))
  }
}
