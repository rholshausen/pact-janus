//! Ruby's bindings, rendered here rather than by a generator (ADR 0139): one class per type, a view over
//! the document as `JSON.parse` returned it. quicktype's Ruby output was the alternative, and changes the
//! documents it reads.
//!
//! A class names its members and says how each is read. What reading, building and writing mean is the
//! SDK's own `PactJanus::Document` (`sdks/ruby/lib/pact_janus/document.rb`), which every class extends.

use crate::{GENERATED_HEADER, NamedSchema, Vocabulary, keys, literal, pascal, upper_snake, words};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The widest a comment line gets.
const WIDTH: usize = 105;

/// Methods `Document` and Ruby need for themselves. A member read by one of these names would break the
/// class it is on, so it is an error to be named otherwise here, not a reader.
const RESERVED: &[&str] = &[
  "class",
  "dup",
  "eql",
  "equal",
  "freeze",
  "frozen",
  "hash",
  "initialize",
  "inspect",
  "instance_variable_get",
  "member",
  "object_id",
  "raise",
  "respond_to",
  "send",
  "to_h",
  "to_json",
  "to_s",
];

/// How a member's value is read.
#[derive(Debug, Clone, PartialEq)]
enum Reading {
  /// As it was parsed, with the YARD type that says what it is.
  Plain(String),
  /// Through a generated class.
  Class(String),
  List(Box<Reading>),
  Map(Box<Reading>),
}

impl Reading {
  /// The type `Document#member` is given: a class, `[class]` or `{ String => class }`, nested as deeply
  /// as the schema is. `None` for a value with no class anywhere in it.
  fn expression(&self) -> Option<String> {
    match self {
      Reading::Plain(_) => None,
      Reading::Class(name) => Some(name.clone()),
      Reading::List(of) => of.expression().map(|of| format!("[{of}]")),
      Reading::Map(of) => of.expression().map(|of| format!("{{ String => {of} }}")),
    }
  }

  fn yard(&self) -> String {
    match self {
      Reading::Plain(name) | Reading::Class(name) => name.clone(),
      Reading::List(of) => format!("Array<{}>", of.yard()),
      Reading::Map(of) => format!("Hash{{String => {}}}", of.yard()),
    }
  }
}

struct Set<'a> {
  types: BTreeMap<&'a str, &'a Value>,
}

impl Set<'_> {
  /// How a value of `schema` is read, `own` being the type `#` names and `nested` the class an untitled
  /// object that names its members becomes.
  fn reading(&self, schema: &Value, own: &str, nested: &str) -> Result<Reading, String> {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
      let name = if reference == "#" {
        own
      } else {
        reference.trim_end_matches(".json")
      };
      let target = self
        .types
        .get(name)
        .ok_or_else(|| format!("{own}: $ref '{reference}' names no type in this set"))?;
      return if is_class(target) {
        Ok(Reading::Class(name.to_string()))
      } else {
        self.reading(target, name, nested)
      };
    }
    let plain = |name: &str| Ok(Reading::Plain(name.to_string()));
    match schema.get("type") {
      Some(Value::String(kind)) => match kind.as_str() {
        "string" => plain("String"),
        "integer" => plain("Integer"),
        "number" => plain("Numeric"),
        "boolean" => plain("Boolean"),
        "null" => plain("nil"),
        "array" => Ok(Reading::List(Box::new(match schema.get("items") {
          Some(items) => self.reading(items, own, nested)?,
          None => Reading::Plain("Object".to_string()),
        }))),
        "object" if has_members(schema) => Ok(Reading::Class(nested.to_string())),
        "object" => Ok(Reading::Map(Box::new(match schema.get("additionalProperties") {
          Some(values) if values.is_object() => self.reading(values, own, nested)?,
          _ => Reading::Plain("Object".to_string()),
        }))),
        other => Err(format!("{own}: no reading for the type '{other}'")),
      },
      // A choice of types is read as it was parsed: which it is, is the value's to say.
      Some(Value::Array(kinds)) => {
        let mut names = Vec::new();
        for kind in kinds {
          names.push(
            self
              .reading(&serde_json::json!({ "type": kind }), own, nested)?
              .yard(),
          );
        }
        Ok(Reading::Plain(names.join(", ")))
      }
      _ => plain("Object"),
    }
  }

  fn render_class(&self, out: &mut String, name: &str, schema: &Value, indent: usize) -> Result<(), String> {
    let pad = " ".repeat(indent);
    if let Some(description) = schema.get("description").and_then(Value::as_str) {
      comment(out, &pad, description);
    }
    let _ = writeln!(out, "{pad}class {name} < Document");

    let empty = serde_json::Map::new();
    let properties = schema
      .get("properties")
      .and_then(Value::as_object)
      .unwrap_or(&empty);
    let required: Vec<&str> = schema
      .get("required")
      .and_then(Value::as_array)
      .map(|names| names.iter().filter_map(Value::as_str).collect())
      .unwrap_or_default();

    let mut members: BTreeMap<String, &str> = BTreeMap::new();
    for member in properties.keys() {
      let reader = words(member).join("_");
      if RESERVED.contains(&reader.as_str()) || !reader.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Err(format!("{name}.{member}: '{reader}' cannot be a reader's name"));
      }
      if let Some(other) = members.insert(reader.clone(), member) {
        return Err(format!(
          "{name}: members '{other}' and '{member}' both render as '{reader}'"
        ));
      }
    }

    // An untitled object that names its members is a class inside the type that has it.
    let mut nested_classes = String::new();
    let mut readers = String::new();
    for (reader, member) in &members {
      let member_schema = &properties[*member];
      let nested = pascal(member);
      let reading = self.reading(member_schema, name, &nested)?;
      if let Some(object) = untitled_object(member_schema) {
        if self.types.contains_key(nested.as_str()) {
          return Err(format!(
            "{name}.{member}: its class would hide the type '{nested}'"
          ));
        }
        self.render_class(&mut nested_classes, &nested, object, indent + 2)?;
        nested_classes.push('\n');
      }

      readers.push('\n');
      if let Some(description) = member_schema.get("description").and_then(Value::as_str) {
        comment(&mut readers, &format!("{pad}  "), description);
      }
      let yard = reading.yard();
      let absent = if required.contains(member) || yard.ends_with(", nil") {
        ""
      } else {
        ", nil"
      };
      let _ = writeln!(readers, "{pad}  # @return [{yard}{absent}]");
      let typed = reading.expression().map(|t| format!(", {t}")).unwrap_or_default();
      let _ = writeln!(
        readers,
        "{pad}  def {reader} = member({}{typed})",
        ruby_literal(member)
      );
    }

    out.push_str(&nested_classes);
    if members.is_empty() {
      let _ = writeln!(out, "{pad}  MEMBERS = {{}}.freeze");
    } else {
      let _ = writeln!(out, "{pad}  MEMBERS = {{");
      for (reader, member) in &members {
        let _ = writeln!(out, "{pad}    {reader}: {},", ruby_literal(member));
      }
      let _ = writeln!(out, "{pad}  }}.freeze");
    }
    let needed: Vec<String> = members
      .iter()
      .filter(|(_, member)| required.contains(member))
      .map(|(reader, _)| format!(":{reader}"))
      .collect();
    let _ = writeln!(out, "{pad}  REQUIRED = [{}].freeze", needed.join(", "));
    out.push_str(&readers);
    let _ = writeln!(out, "{pad}end");
    Ok(())
  }
}

fn has_members(schema: &Value) -> bool {
  schema
    .get("properties")
    .and_then(Value::as_object)
    .is_some_and(|p| !p.is_empty())
}

/// Is a titled type a class of its own? One that is a string, a list or a map of something is read as
/// that. An object that says nothing of its members is still a class: it has a name, and may gain some.
fn is_class(schema: &Value) -> bool {
  schema.get("type").and_then(Value::as_str) == Some("object")
    && (has_members(schema) || schema.get("additionalProperties").is_none_or(|a| !a.is_object()))
}

/// The untitled object with members of its own that a member is, or is a list or a map of.
fn untitled_object(schema: &Value) -> Option<&Value> {
  if schema.get("$ref").is_some() {
    return None;
  }
  if has_members(schema) {
    return Some(schema);
  }
  ["items", "additionalProperties"]
    .iter()
    .find_map(|key| schema.get(*key).and_then(untitled_object))
}

/// A string literal: JSON's, whose escapes Ruby shares, with nothing left to interpolate.
fn ruby_literal(value: &str) -> String {
  literal(value).replace('#', "\\#")
}

/// `text` as comment lines, wrapped, its own line breaks kept.
fn comment(out: &mut String, pad: &str, text: &str) {
  for paragraph in text.lines() {
    let mut line = format!("{pad}#");
    for word in paragraph.split_whitespace() {
      if line.chars().count() + 1 + word.chars().count() > WIDTH && line.len() > pad.len() + 1 {
        let _ = writeln!(out, "{line}");
        line = format!("{pad}#");
      }
      let _ = write!(line, " {word}");
    }
    let _ = writeln!(out, "{line}");
  }
}

/// The generated header, as every Ruby file starts.
fn header() -> String {
  let mut out = String::from("# frozen_string_literal: true\n\n");
  for line in GENERATED_HEADER.lines() {
    let _ = writeln!(out, "# {line}");
  }
  out.push('\n');
  out
}

/// One set's Ruby file: a module named after the set, a class in it for each type that has members, and
/// the set's open vocabularies.
pub fn render_ruby(
  module: &str,
  schemas: &[NamedSchema],
  vocabularies: &[Vocabulary],
) -> Result<String, String> {
  let set = Set {
    types: schemas.iter().map(|s| (s.name.as_str(), &s.schema)).collect(),
  };
  let mut out = header();
  let _ = write!(
    out,
    "require_relative \"../document\"\n\nmodule PactJanus\n  module Generated\n    module {}\n",
    pascal(module)
  );
  for schema in schemas.iter().filter(|s| is_class(&s.schema)) {
    set.render_class(&mut out, &schema.name, &schema.schema, 6)?;
    out.push('\n');
  }
  out.push_str(&render_ruby_vocabularies(vocabularies)?);
  out.push_str("    end\n  end\nend\n");
  Ok(out)
}

/// A `Vocabulary` module nesting one module of constants per vocabulary, `KNOWN` listing them all, as
/// Java's `Vocabulary` class does.
fn render_ruby_vocabularies(vocabularies: &[Vocabulary]) -> Result<String, String> {
  let mut out = String::from(
    "      # Known values of this module's open vocabularies. Values not listed here may appear and must be\n      # handled by policy, never rejected (engine-protocol spec §2.2 rule 3).\n      module Vocabulary\n",
  );
  for (index, vocabulary) in vocabularies.iter().enumerate() {
    let keys = keys(vocabulary, upper_snake)?;
    if index > 0 {
      out.push('\n');
    }
    let _ = writeln!(
      out,
      "        # Known values of `{}`.\n        module {}",
      vocabulary.source, vocabulary.name
    );
    for (key, value) in &keys {
      let _ = writeln!(out, "          {key} = {}", ruby_literal(value));
    }
    let names: Vec<&str> = keys.iter().map(|(key, _)| key.as_str()).collect();
    let _ = writeln!(
      out,
      "          KNOWN = [{}].freeze\n        end",
      names.join(", ")
    );
  }
  out.push_str("      end\n");
  Ok(out)
}

/// `generated.rb`, which requires every set's file.
pub fn render_ruby_index(modules: &[&str]) -> String {
  let mut out = header();
  for module in modules {
    let _ = writeln!(out, "require_relative \"generated/{module}\"");
  }
  out
}
