//! A YAML stream as a document (ADR 0136 decision 2): the parser's events composed into the shape
//! language's model, scalars resolved by YAML 1.2's core schema (§10.3 of the YAML specification).

use indexmap::IndexMap;
use pact_janus_kernel::plan::{RuntimeValue, member_path};
use saphyr_parser::{Event, Parser, ScalarStyle, Tag};
use serde_json::{Number, Value, json};
use std::borrow::Cow;
use std::collections::HashMap;

/// How deeply a document may nest: what `serde_json` allows of a JSON body, so a provider's octets
/// cannot exhaust the stack of anything that walks the document.
const DEEPEST: usize = 128;

/// How much a document's aliases may add to it, in bytes as [`weight`] estimates them: far more than a
/// document a person wrote, and far less than a few lines of nested aliases can ask for.
const MOST_ALIASED: usize = 64 * 1024 * 1024;

/// What a node costs before its text.
const NODE: usize = 64;

/// A YAML body read: its document, and what reading this one lost (spec §6.4).
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
  pub document: RuntimeValue,
  pub degradations: Vec<Value>,
}

/// `text` as one YAML document. A stream of several, a mapping key that is not a scalar, a key given
/// twice, and an alias inside what it names are refused, each with its line.
pub fn parse(text: &str) -> Result<Reading, String> {
  // No octets are no document (component-interfaces spec §6.1); octets that hold only comments are null.
  if text.is_empty() {
    return Err("there is nothing to read".to_string());
  }
  let mut composer = Composer::default();
  let mut parser = Parser::new_from_str(text);
  while let Some(event) = parser.next_event() {
    let (event, span) = event.map_err(|err| err.to_string())?;
    composer
      .event(event)
      .map_err(|message| format!("{message}, at line {}", span.start.line()))?;
  }
  Ok(Reading {
    document: composer.document.unwrap_or(RuntimeValue::Null),
    degradations: composer.degradations,
  })
}

/// A collection being read.
struct Open {
  kind: Collection,
  anchor: usize,
  weight: usize,
  /// Where it is in the document, for a degradation.
  path: String,
}

enum Collection {
  Sequence(Vec<RuntimeValue>),
  Mapping {
    members: IndexMap<String, RuntimeValue>,
    /// The key whose value comes next.
    key: Option<String>,
  },
}

/// What an anchor names, once it has been read whole.
#[derive(Clone)]
struct Anchored {
  value: RuntimeValue,
  /// Its text as written, when it is a scalar: what it is as a key.
  text: Option<String>,
  weight: usize,
}

#[derive(Default)]
struct Composer {
  open: Vec<Open>,
  anchors: HashMap<usize, Anchored>,
  aliased: usize,
  document: Option<RuntimeValue>,
  documents: usize,
  degradations: Vec<Value>,
}

impl Composer {
  fn event(&mut self, event: Event) -> Result<(), String> {
    match event {
      Event::DocumentStart(_) => {
        self.documents += 1;
        if self.documents > 1 {
          return Err("a YAML body is one document, and another starts here".to_string());
        }
      }
      Event::Scalar(text, style, anchor, tag) => self.scalar(text, style, anchor, tag.as_deref())?,
      Event::SequenceStart(anchor, tag) => {
        self.start(Collection::Sequence(Vec::new()), anchor, tag, "seq")?;
      }
      Event::MappingStart(anchor, tag) => {
        let members = IndexMap::new();
        self.start(Collection::Mapping { members, key: None }, anchor, tag, "map")?;
      }
      Event::SequenceEnd | Event::MappingEnd => self.end()?,
      Event::Alias(anchor) => self.alias(anchor)?,
      Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => {}
    }
    Ok(())
  }

  /// Whether the next node is a mapping's key.
  fn at_key(&self) -> bool {
    matches!(
      self.open.last(),
      Some(Open {
        kind: Collection::Mapping { key: None, .. },
        ..
      })
    )
  }

  /// Where the next value goes.
  fn path(&self) -> String {
    match self.open.last() {
      None => "$".to_string(),
      Some(open) => match &open.kind {
        Collection::Sequence(items) => format!("{}[{}]", open.path, items.len()),
        Collection::Mapping { key, .. } => match key {
          Some(key) => member_path(&open.path, key),
          None => open.path.clone(),
        },
      },
    }
  }

  fn degraded(&mut self, code: &str, message: String) {
    let path = self.path();
    self
      .degradations
      .push(json!({ "code": code, "path": path, "message": message }));
  }

  fn start(
    &mut self,
    kind: Collection,
    anchor: usize,
    tag: Option<Cow<'_, Tag>>,
    core: &str,
  ) -> Result<(), String> {
    if self.at_key() {
      return Err("a mapping's key must be a scalar, and this one is a collection".to_string());
    }
    if self.open.len() >= DEEPEST {
      return Err(format!("the document nests more than {DEEPEST} levels deep"));
    }
    match tag.as_deref().map(Named::of) {
      None | Some(Named::NonSpecific) => {}
      Some(Named::Core(name)) if name == core => {}
      Some(Named::Core(name)) if is_core(&name) => {
        return Err(format!("a collection is not a !!{name}"));
      }
      Some(Named::Core(name)) => self.tag_dropped(&format!("!!{name}")),
      Some(Named::Other(name)) => self.tag_dropped(&name),
    }
    let path = self.path();
    self.open.push(Open {
      kind,
      anchor,
      weight: NODE,
      path,
    });
    Ok(())
  }

  fn end(&mut self) -> Result<(), String> {
    let Some(open) = self.open.pop() else {
      return Ok(());
    };
    let value = match open.kind {
      Collection::Sequence(items) => RuntimeValue::Array(items),
      Collection::Mapping { members, .. } => RuntimeValue::Object(members),
    };
    self.put(
      Anchored {
        value,
        text: None,
        weight: open.weight,
      },
      open.anchor,
    )
  }

  fn scalar(
    &mut self,
    text: Cow<'_, str>,
    style: ScalarStyle,
    anchor: usize,
    tag: Option<&Tag>,
  ) -> Result<(), String> {
    let plain = style == ScalarStyle::Plain;
    if self.at_key() && plain && tag.is_none() && text == "<<" {
      self.degraded(
        "merge-key-not-merged",
        "a merge key ('<<') is YAML 1.1's and not YAML 1.2's, so it is read as a member named '<<'"
          .to_string(),
      );
    }
    let value = match tag.map(Named::of) {
      // A key is its text, so what its value could not hold is not lost.
      None if plain && self.at_key() => {
        let known = self.degradations.len();
        let value = self.resolved(&text);
        self.degradations.truncate(known);
        value
      }
      None if plain => self.resolved(&text),
      None | Some(Named::NonSpecific) => RuntimeValue::String(text.to_string()),
      Some(Named::Core(name)) if is_core(&name) => self.tagged(&name, &text)?,
      Some(named) => {
        let name = match named {
          Named::Core(name) => format!("!!{name}"),
          Named::Other(name) => name,
          Named::NonSpecific => "!".to_string(),
        };
        self.tag_dropped(&name);
        if plain {
          self.resolved(&text)
        } else {
          RuntimeValue::String(text.to_string())
        }
      }
    };
    let anchored = Anchored {
      weight: NODE + text.len(),
      text: Some(text.to_string()),
      value,
    };
    self.put(anchored, anchor)
  }

  fn alias(&mut self, anchor: usize) -> Result<(), String> {
    let Some(anchored) = self.anchors.get(&anchor).cloned() else {
      return Err("an alias is inside the node it names".to_string());
    };
    self.aliased += anchored.weight;
    if self.aliased > MOST_ALIASED {
      return Err(format!(
        "the document's aliases expand to more than {} MiB",
        MOST_ALIASED / 1024 / 1024
      ));
    }
    self.put(anchored, 0)
  }

  /// A node read whole, put where the next one goes: the document, an item, a key or a value.
  fn put(&mut self, node: Anchored, anchor: usize) -> Result<(), String> {
    if anchor != 0 {
      self.anchors.insert(anchor, node.clone());
    }
    let Some(open) = self.open.last_mut() else {
      self.document = Some(node.value);
      return Ok(());
    };
    open.weight += node.weight;
    match &mut open.kind {
      Collection::Sequence(items) => items.push(node.value),
      Collection::Mapping { members, key } => match key.take() {
        Some(key) => {
          members.insert(key, node.value);
        }
        None => {
          let Some(text) = node.text else {
            return Err("a mapping's key must be a scalar, and this one is a collection".to_string());
          };
          if members.contains_key(&text) {
            return Err(format!("the key '{text}' is in the mapping twice"));
          }
          *key = Some(text);
        }
      },
    }
    Ok(())
  }

  fn tag_dropped(&mut self, name: &str) {
    self.degraded(
      "tag-dropped",
      format!("the tag '{name}' is not one of YAML's core schema, so the value is read as if it had none"),
    );
  }

  /// A plain scalar with no tag, by the core schema.
  fn resolved(&mut self, text: &str) -> RuntimeValue {
    if is_null(text) {
      return RuntimeValue::Null;
    }
    if let Some(flag) = boolean(text) {
      return RuntimeValue::Bool(flag);
    }
    if is_integer(text) || is_float(text) {
      return self.number(text);
    }
    if is_not_finite(text) {
      return self.unrepresented(text);
    }
    RuntimeValue::String(text.to_string())
  }

  /// Text the core schema reads as a number, as one, or its text when no finite double holds it.
  fn number(&mut self, text: &str) -> RuntimeValue {
    match number(text) {
      Some(number) => RuntimeValue::Number(number),
      None => self.unrepresented(text),
    }
  }

  fn unrepresented(&mut self, text: &str) -> RuntimeValue {
    self.degraded(
      "number-as-text",
      format!("'{text}' is a number no document can hold, so it is read as its text"),
    );
    RuntimeValue::String(text.to_string())
  }

  /// A scalar whose tag says what it is, which its text must be.
  fn tagged(&mut self, tag: &str, text: &str) -> Result<RuntimeValue, String> {
    let not = || format!("'{text}' is not a !!{tag}");
    Ok(match tag {
      "str" => RuntimeValue::String(text.to_string()),
      "null" if is_null(text) => RuntimeValue::Null,
      "bool" => RuntimeValue::Bool(boolean(text).ok_or_else(not)?),
      "int" if is_integer(text) => self.number(text),
      // An integer tagged a float is written `3.0`, so it is a decimal (ADR 0072).
      "float" if is_decimal_digits(text) => self.number(&format!("{text}.0")),
      "float" if is_float(text) => self.number(text),
      "float" if is_not_finite(text) => self.unrepresented(text),
      _ => return Err(not()),
    })
  }
}

/// A tag, as the core schema reads one.
enum Named {
  /// `!`: the node is what its kind is, and a scalar is a string.
  NonSpecific,
  /// `!!<name>`, in the namespace the core schema's tags are in.
  Core(String),
  Other(String),
}

impl Named {
  fn of(tag: &Tag) -> Named {
    const CORE: &str = "tag:yaml.org,2002:";
    let full = format!("{}{}", tag.handle, tag.suffix);
    match full.strip_prefix(CORE) {
      Some(name) => Named::Core(name.to_string()),
      None if full == "!" => Named::NonSpecific,
      None => Named::Other(full),
    }
  }
}

fn is_core(name: &str) -> bool {
  matches!(name, "str" | "null" | "bool" | "int" | "float" | "seq" | "map")
}

fn is_null(text: &str) -> bool {
  matches!(text, "" | "~" | "null" | "Null" | "NULL")
}

fn boolean(text: &str) -> Option<bool> {
  match text {
    "true" | "True" | "TRUE" => Some(true),
    "false" | "False" | "FALSE" => Some(false),
    _ => None,
  }
}

fn unsigned(text: &str) -> &str {
  text.strip_prefix(['-', '+']).unwrap_or(text)
}

fn digits(text: &str) -> bool {
  !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `[-+]? [0-9]+`.
fn is_decimal_digits(text: &str) -> bool {
  digits(unsigned(text))
}

/// `0o [0-7]+` or `0x [0-9a-fA-F]+`: its digits and their base.
fn based(text: &str) -> Option<(&str, u32)> {
  let (digits, radix) = match (text.strip_prefix("0o"), text.strip_prefix("0x")) {
    (Some(digits), _) => (digits, 8),
    (_, Some(digits)) => (digits, 16),
    _ => return None,
  };
  (!digits.is_empty() && digits.chars().all(|c| c.is_digit(radix))).then_some((digits, radix))
}

fn is_integer(text: &str) -> bool {
  is_decimal_digits(text) || based(text).is_some()
}

/// `[-+]? ( \. [0-9]+ | [0-9]+ ( \. [0-9]* )? ) ( [eE] [-+]? [0-9]+ )?`.
fn is_float(text: &str) -> bool {
  let (mantissa, exponent) = split_exponent(unsigned(text));
  let mantissa = match mantissa.split_once('.') {
    Some(("", fraction)) => digits(fraction),
    Some((whole, fraction)) => digits(whole) && (fraction.is_empty() || digits(fraction)),
    None => digits(mantissa),
  };
  mantissa && exponent.is_none_or(is_decimal_digits)
}

fn split_exponent(text: &str) -> (&str, Option<&str>) {
  match text.split_once(['e', 'E']) {
    Some((mantissa, exponent)) => (mantissa, Some(exponent)),
    None => (text, None),
  }
}

fn is_not_finite(text: &str) -> bool {
  matches!(text, ".nan" | ".NaN" | ".NAN") || matches!(unsigned(text), ".inf" | ".Inf" | ".INF")
}

/// Text [`is_integer`] or [`is_float`] accepts, as a number: rewritten as JSON writes it and read as a
/// JSON body's is, so its kind is how it was written whichever of the two carried it (ADR 0072).
/// `None` when it is too large for a finite double.
fn number(text: &str) -> Option<Number> {
  if let Some((digits, radix)) = based(text) {
    return match u64::from_str_radix(digits, radix) {
      Ok(value) => Some(Number::from(value)),
      Err(_) => Number::from_f64(
        digits
          .chars()
          .filter_map(|c| c.to_digit(radix))
          .fold(0.0, |sum, digit| sum * f64::from(radix) + f64::from(digit)),
      ),
    };
  }
  let (mantissa, exponent) = split_exponent(unsigned(text));
  let (whole, fraction) = match mantissa.split_once('.') {
    Some((whole, fraction)) => (whole, Some(fraction)),
    None => (mantissa, None),
  };
  let or_zero = |digits: &str| if digits.is_empty() { "0" } else { digits }.to_string();
  let mut json = String::new();
  if text.starts_with('-') {
    json.push('-');
  }
  json.push_str(&or_zero(whole.trim_start_matches('0')));
  if let Some(fraction) = fraction {
    json.push('.');
    json.push_str(&or_zero(fraction));
  }
  if let Some(exponent) = exponent {
    json.push('e');
    json.push_str(exponent);
  }
  serde_json::from_str(&json).ok()
}
