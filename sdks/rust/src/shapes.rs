//! Shape helpers (behavioural spec, category 'shape'): each one maps 1:1 to a shape-language operator
//! and stops there. No helper decides what a value admits, computes a variant dimension, or checks what
//! the engine will check anyway: the engine does all three (SDK spec §2.1).
//!
//! What a helper may be given is the type system's to say where it can (STYLE.md, "Refusals"): a
//! [`Content`] is a body and nothing else, a [`HeaderList`] a header's value and nothing else, and a
//! pattern is text, so none of those has a spelling anywhere else. What a type cannot say, the call
//! refuses by panicking, at the caller's line.

use indexmap::IndexMap;
use serde_json::{Map, Number, Value, json};

/// A shape helper's result. Its own type, so that it can never be mistaken for a plain map that
/// happens to have a `shape` member (behavioural spec 'literal': that distinction MUST NOT be made by
/// looking for the member).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape(Map<String, Value>);

impl Shape {
  /// The shape document this helper produced (shape spec §3).
  pub fn to_json(&self) -> Value {
    Value::Object(self.0.clone())
  }

  fn operator(&self) -> &str {
    self.0.get("shape").and_then(Value::as_str).unwrap_or_default()
  }
}

/// JSON, as a DSL author writes it where a shape is expected: plain values written as themselves, and
/// shape helpers' results anywhere inside. Written with [`template!`](crate::template), or converted
/// from a value, a [`Shape`], or a [`serde_json::Value`].
#[derive(Clone, Debug, PartialEq)]
pub enum Template {
  Shape(Shape),
  /// A scalar or `null`, written as itself.
  Value(Value),
  Array(Vec<Template>),
  /// An object's members, in the order written.
  Object(IndexMap<String, Template>),
}

impl Template {
  /// The behavioural spec's 'literal' rule: a helper is used as authored; a scalar is `equality`; a
  /// map is `object`, one member per key in the order written; a list is `array`, one positional
  /// entry per element.
  pub fn compile(&self) -> Value {
    match self {
      Template::Shape(shape) => shape.to_json(),
      Template::Value(value) => json!({ "shape": "equality", "example": value }),
      Template::Array(entries) => {
        json!({ "shape": "array", "entries": entries.iter().map(Template::compile).collect::<Vec<_>>() })
      }
      Template::Object(members) => {
        let members: Map<String, Value> = members
          .iter()
          .map(|(name, member)| (name.clone(), member.compile()))
          .collect();
        json!({ "shape": "object", "members": members })
      }
    }
  }
}

impl From<Shape> for Template {
  fn from(shape: Shape) -> Template {
    Template::Shape(shape)
  }
}

impl From<&Shape> for Template {
  fn from(shape: &Shape) -> Template {
    Template::Shape(shape.clone())
  }
}

/// Plain JSON is all literal: a member named `shape` in it is a member like any other.
impl From<Value> for Template {
  fn from(value: Value) -> Template {
    match value {
      Value::Array(items) => Template::Array(items.into_iter().map(Template::from).collect()),
      Value::Object(members) => {
        Template::Object(members.into_iter().map(|(k, v)| (k, Template::from(v))).collect())
      }
      scalar => Template::Value(scalar),
    }
  }
}

impl From<&Value> for Template {
  fn from(value: &Value) -> Template {
    Template::from(value.clone())
  }
}

macro_rules! scalar_templates {
  ($($t:ty),*) => {
    $(impl From<$t> for Template {
      #[track_caller]
      fn from(value: $t) -> Template {
        Template::Value(Value::from(value))
      }
    })*
  };
}
scalar_templates!(
  &str, String, bool, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, Number
);

macro_rules! float_templates {
  ($($t:ty),*) => {
    $(impl From<$t> for Template {
      /// A float JSON cannot write (NaN, an infinity) is refused at the call.
      #[track_caller]
      fn from(value: $t) -> Template {
        match Number::from_f64(f64::from(value)) {
          Some(number) => Template::Value(Value::Number(number)),
          None => panic!("{value} is not a number JSON can write"),
        }
      }
    })*
  };
}
float_templates!(f32, f64);

impl From<&String> for Template {
  fn from(value: &String) -> Template {
    Template::Value(Value::from(value.as_str()))
  }
}

impl From<()> for Template {
  fn from((): ()) -> Template {
    Template::Value(Value::Null)
  }
}

impl<T: Into<Template>> From<Option<T>> for Template {
  fn from(value: Option<T>) -> Template {
    value.map_or(Template::Value(Value::Null), Into::into)
  }
}

impl<T: Into<Template>> From<Vec<T>> for Template {
  fn from(items: Vec<T>) -> Template {
    Template::Array(items.into_iter().map(Into::into).collect())
  }
}

impl<T: Into<Template>, const N: usize> From<[T; N]> for Template {
  fn from(items: [T; N]) -> Template {
    Template::Array(items.into_iter().map(Into::into).collect())
  }
}

impl<K: Into<String>, T: Into<Template>> From<IndexMap<K, T>> for Template {
  fn from(members: IndexMap<K, T>) -> Template {
    Template::Object(members.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
  }
}

/// A template written as JSON, with any expression where a value goes: `template!({ "id":
/// integer(1), "items": each_like(template!({ "sku": "SKU-1" })) })`. A key is a string literal or a
/// parenthesised expression; `null`, `true` and `false` are themselves; anything else is an expression
/// converted with [`Template::from`].
#[macro_export]
macro_rules! template {
  (null) => { $crate::Template::Value($crate::__private::Value::Null) };
  ([]) => { $crate::Template::Array(::std::vec::Vec::new()) };
  ([ $($items:tt)+ ]) => {{
    let mut items: ::std::vec::Vec<$crate::Template> = ::std::vec::Vec::new();
    $crate::__template_items!(items () $($items)+);
    $crate::Template::Array(items)
  }};
  ({}) => { $crate::Template::Object($crate::__private::IndexMap::new()) };
  ({ $($members:tt)+ }) => {{
    let mut members: $crate::__private::IndexMap<::std::string::String, $crate::Template> = $crate::__private::IndexMap::new();
    $crate::__template_members!(members $($members)+);
    $crate::Template::Object(members)
  }};
  ($other:expr) => { $crate::Template::from($other) };
}

/// Array elements: tokens up to each top-level comma, each a `template!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __template_items {
  ($items:ident ($($item:tt)*)) => { $items.push($crate::template!($($item)*)); };
  ($items:ident ($($item:tt)*) , ) => { $items.push($crate::template!($($item)*)); };
  ($items:ident ($($item:tt)*) , $($rest:tt)+) => {
    $items.push($crate::template!($($item)*));
    $crate::__template_items!($items () $($rest)+);
  };
  ($items:ident ($($item:tt)*) $next:tt $($rest:tt)*) => { $crate::__template_items!($items ($($item)* $next) $($rest)*); };
}

/// Object members: `key: value` up to each top-level comma, the value a `template!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __template_members {
  ($members:ident) => {};
  ($members:ident $key:literal : $($rest:tt)+) => { $crate::__template_value!($members (::std::string::String::from($key)) () $($rest)+); };
  ($members:ident ($key:expr) : $($rest:tt)+) => { $crate::__template_value!($members (::std::string::String::from($key)) () $($rest)+); };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __template_value {
  ($members:ident ($key:expr) ($($value:tt)*)) => { $members.insert($key, $crate::template!($($value)*)); };
  ($members:ident ($key:expr) ($($value:tt)*) , $($rest:tt)*) => {
    $members.insert($key, $crate::template!($($value)*));
    $crate::__template_members!($members $($rest)*);
  };
  ($members:ident ($key:expr) ($($value:tt)*) $next:tt $($rest:tt)*) => {
    $crate::__template_value!($members ($key) ($($value)* $next) $($rest)*);
  };
}

/// A body of a named media type (behavioural spec 'content'): the slot's shape, and the type the
/// interaction declares for it (contract spec §5.5, ADR 0020). Not a shape (it names a whole slot), so
/// only a body takes one: there is no other place to write it.
///
/// ```compile_fail
/// use pact_janus::{Janus, shapes::content, template};
/// // A member of a document has no content type of its own.
/// let body = template!({ "report": content("text/csv", "a,b") });
/// ```
///
/// ```compile_fail
/// use pact_janus::{Janus, shapes::content};
/// // Nor has a header's value.
/// let janus = Janus::new("web-app", "orders-api");
/// janus.interaction("i").response(|r| r.header("X-Report", content("text/csv", "a,b")));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
  pub(crate) media_type: String,
  pub(crate) document: Template,
}

/// A header whose value is a list, compared as its elements however its field lines frame them
/// (behavioural spec 'header-list', ADR 0082). Not a shape (the list is a fact about a header's field
/// lines), so only a header takes one.
///
/// ```compile_fail
/// use pact_janus::{Janus, shapes::header_list, template};
/// // A body has no field lines.
/// let body = template!({ "accepted": header_list(["a", "b"]) });
/// ```
///
/// ```compile_fail
/// use pact_janus::{Janus, shapes::header_list};
/// // Nor has a query parameter.
/// let janus = Janus::new("web-app", "orders-api");
/// janus.interaction("i").request(|r| r.query("status", header_list(["new", "open"])));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderList {
  pub(crate) elements: Vec<Spellable>,
}

/// A header or query value the rule can spell (ADR 0019): a string, a whole number, or a boolean. A
/// float has no spelling every SDK agrees on, so there is no conversion from one.
///
/// ```compile_fail
/// use pact_janus::Janus;
/// let janus = Janus::new("web-app", "orders-api");
/// janus.interaction("i").request(|r| r.header("X-Ratio", 1.5));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum Spellable {
  Text(String),
  Integer(i128),
  Boolean(bool),
}

impl Spellable {
  /// The one string that spells it: a string is itself; a whole number within ±(2^53 - 1) its shortest
  /// decimal form; a boolean `true` or `false`. A number outside that range is refused, since not
  /// every language can hold it exactly.
  #[track_caller]
  pub(crate) fn spelled(&self, at: &str) -> String {
    const SAFE: i128 = (1 << 53) - 1;
    match self {
      Spellable::Text(text) => text.clone(),
      Spellable::Boolean(value) => value.to_string(),
      Spellable::Integer(value) if (-SAFE..=SAFE).contains(value) => value.to_string(),
      Spellable::Integer(value) => panic!(
        "{at}: {value} has no spelling every Janus SDK agrees on; a header or query value is a string, \
         a whole number up to 2^53 - 1, a boolean, a list of those, or a shape helper — write the string you mean"
      ),
    }
  }
}

macro_rules! spellable {
  ($variant:ident ($convert:expr) : $($t:ty),*) => {
    $(impl From<$t> for Spellable {
      fn from(value: $t) -> Spellable {
        Spellable::$variant($convert(value))
      }
    })*
  };
}
spellable!(Text (String::from): &str, String, &String);
spellable!(Integer (i128::from): i8, i16, i32, i64, u8, u16, u32, u64);
spellable!(Boolean (bool::from): bool);

/// A number an example can be: any of Rust's, or a `serde_json::Number` as it was read.
pub trait IntoNumber {
  fn into_number(self) -> Number;
}

macro_rules! into_number {
  ($($t:ty),*) => {
    $(impl IntoNumber for $t {
      fn into_number(self) -> Number {
        Number::from(self)
      }
    })*
  };
}
into_number!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl IntoNumber for f64 {
  #[track_caller]
  fn into_number(self) -> Number {
    Number::from_f64(self).unwrap_or_else(|| panic!("{self} is not a number JSON can write"))
  }
}

impl IntoNumber for f32 {
  #[track_caller]
  fn into_number(self) -> Number {
    f64::from(self).into_number()
  }
}

impl IntoNumber for Number {
  fn into_number(self) -> Number {
    self
  }
}

fn with_example(operator: &str, example: Value, extra: &[(&str, Value)]) -> Shape {
  let mut node = Map::new();
  node.insert("shape".to_string(), Value::from(operator));
  for (name, value) in extra {
    node.insert((*name).to_string(), value.clone());
  }
  node.insert("example".to_string(), example);
  Shape(node)
}

/// A JSON body. Compiles its argument by the 'literal' rules and adds nothing (behavioural spec 'json').
pub fn json(document: impl Into<Template>) -> Shape {
  match document.into().compile() {
    Value::Object(node) => Shape(node),
    _ => unreachable!("a compiled template is an object"),
  }
}

/// A body of `media_type` (`text/csv`, `application/xml`, whatever a declared component handles):
/// behavioural spec 'content'. The type is written as given; whether anything handles it is the
/// engine's answer, at `execute`.
pub fn content(media_type: impl Into<String>, document: impl Into<Template>) -> Content {
  Content {
    media_type: media_type.into(),
    document: document.into(),
  }
}

/// A header whose value is a list: these elements, in order, however the header frames them, on one
/// field line or several, with any spacing around the commas (behavioural spec 'header-list').
pub fn header_list<T: Into<Spellable>>(elements: impl IntoIterator<Item = T>) -> HeaderList {
  HeaderList {
    elements: elements.into_iter().map(Into::into).collect(),
  }
}

/// A path matching `template`, as OpenAPI and every router write one: each `{name}` stands for one or
/// more characters that are not `/` (behavioural spec 'path-template', ADR 0086). A consumer's request
/// needs its `example`, since a verifier sends it.
pub fn path_template(template: impl Into<String>, example: impl Into<String>) -> Shape {
  with_example(
    "http:path",
    Value::from(example.into()),
    &[("template", Value::from(template.into()))],
  )
}

/// [`path_template`] with the template as its own example: enough to name an operation a shape
/// recorder observes.
pub fn path_template_alone(template: impl Into<String>) -> Shape {
  let template = template.into();
  path_template(template.clone(), template)
}

/// A whole number like `example` (behavioural spec 'integer').
pub fn integer(example: impl IntoNumber) -> Shape {
  with_example("integer", number_value(example), &[])
}

/// Any number like `example`.
pub fn number(example: impl IntoNumber) -> Shape {
  with_example("number", number_value(example), &[])
}

fn number_value(example: impl IntoNumber) -> Value {
  Value::Number(example.into_number())
}

/// A number written with a fraction, like `example` (ADR 0072: `10.0` is a decimal).
pub fn decimal(example: impl IntoNumber) -> Shape {
  with_example("decimal", number_value(example), &[])
}

/// Any string like `example`.
pub fn string(example: impl Into<String>) -> Shape {
  with_example("string", Value::from(example.into()), &[])
}

/// Any boolean.
pub fn boolean(example: bool) -> Shape {
  with_example("boolean", Value::from(example), &[])
}

/// An ISO-8601 date and time like `example`; the SDK never infers a format from the example.
pub fn datetime(example: impl Into<String>) -> Shape {
  with_example("datetime", Value::from(example.into()), &[])
}

/// A date and time in `format`, like `example`.
pub fn datetime_formatted(example: impl Into<String>, format: impl Into<String>) -> Shape {
  with_example(
    "datetime",
    Value::from(example.into()),
    &[("format", Value::from(format.into()))],
  )
}

/// An ISO-8601 date like `example`.
pub fn date(example: impl Into<String>) -> Shape {
  with_example("date", Value::from(example.into()), &[])
}

/// A date in `format`, like `example`.
pub fn date_formatted(example: impl Into<String>, format: impl Into<String>) -> Shape {
  with_example(
    "date",
    Value::from(example.into()),
    &[("format", Value::from(format.into()))],
  )
}

/// An ISO-8601 time like `example`.
pub fn time(example: impl Into<String>) -> Shape {
  with_example("time", Value::from(example.into()), &[])
}

/// A time in `format`, like `example`.
pub fn time_formatted(example: impl Into<String>, format: impl Into<String>) -> Shape {
  with_example(
    "time",
    Value::from(example.into()),
    &[("format", Value::from(format.into()))],
  )
}

/// A pattern's text. A pattern is taken only as text, which carries every option it has: write a
/// flag into it, `(?i)`. A `regex::Regex` may have been built with options its text does not carry,
/// so there is no conversion from one (behavioural spec 'regex': dropping an option would change
/// what the pattern means).
///
/// ```compile_fail
/// let pattern = regex::RegexBuilder::new("ord-[0-9]+").case_insensitive(true).build().unwrap();
/// pact_janus::shapes::regex(&pattern, "ORD-42");
/// ```
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not a pattern's text, and a pattern is taken only as text",
  label = "a pattern built with flags would lose them here",
  note = "a regex::Regex may carry flags (case-insensitive, multi-line, ...) that its text does not, and \
          a shape's pattern is text alone: write the flags into the pattern, as `(?i)`, and pass the text"
)]
pub trait Pattern {
  fn text(self) -> String;
}

impl Pattern for &str {
  fn text(self) -> String {
    self.to_string()
  }
}

impl Pattern for String {
  fn text(self) -> String {
    self
  }
}

impl Pattern for &String {
  fn text(self) -> String {
    self.clone()
  }
}

/// A string matching `pattern`, unanchored: write `^…$` for a full match (behavioural spec 'regex').
pub fn regex(pattern: impl Pattern, example: impl Into<String>) -> Shape {
  with_example(
    "regex",
    Value::from(example.into()),
    &[("pattern", Value::from(pattern.text()))],
  )
}

/// One of these literal values; the first is the example. At least one is needed.
#[track_caller]
pub fn any_of<T: Into<Value>>(options: impl IntoIterator<Item = T>) -> Shape {
  let options: Vec<Value> = options.into_iter().map(Into::into).collect();
  let Some(first) = options.first().cloned() else {
    panic!("any_of: at least one option is needed, and the first is the example");
  };
  with_example("any-of", first, &[("options", Value::Array(options))])
}

/// A discriminated union: each alternative, a map, binds `discriminator` to its own literal.
pub fn one_of<K: Into<String>, T: Into<Template>>(
  discriminator: impl Into<String>,
  alternatives: impl IntoIterator<Item = (K, T)>,
) -> Shape {
  let compiled: Map<String, Value> = alternatives
    .into_iter()
    .map(|(name, alternative)| (name.into(), alternative.into().compile()))
    .collect();
  let mut node = Map::new();
  node.insert("shape".to_string(), Value::from("one-of"));
  node.insert("discriminator".to_string(), Value::from(discriminator.into()));
  node.insert("alternatives".to_string(), Value::Object(compiled));
  Shape(node)
}

/// A value that may be absent.
pub fn optional(of: impl Into<Template>) -> Shape {
  wrapping("optional", of.into())
}

/// A value that may be `null`.
pub fn nullable(of: impl Into<Template>) -> Shape {
  wrapping("nullable", of.into())
}

fn wrapping(operator: &str, of: Template) -> Shape {
  let mut node = Map::new();
  node.insert("shape".to_string(), Value::from(operator));
  node.insert("of".to_string(), of.compile());
  Shape(node)
}

/// A member that must be absent. It takes no argument and carries no example, so the node is bare.
/// Where it may be written is the engine's to check: a misplaced one comes back from `execute` as the
/// engine's error.
pub fn forbidden() -> Shape {
  let mut node = Map::new();
  node.insert("shape".to_string(), Value::from("forbidden"));
  Shape(node)
}

/// The operators a node for one value compiles to: what `generated` may name a generator on.
const ONE_VALUE: [&str; 10] = [
  "equality", "integer", "number", "decimal", "string", "boolean", "datetime", "date", "time", "regex",
];

/// A value the engine produces fresh, from the generator `generator` names, wherever it is produced: a
/// mock's reply, each time it serves one, and a verifier's request. The contract records `of`'s
/// example (behavioural spec 'generated', ADR 0048, ADR 0085). `of` is a plain scalar or a value
/// helper's result; whether the generator exists is the engine's answer, at `execute`.
#[track_caller]
pub fn generated(of: impl Into<Template>, generator: impl Into<String>) -> Shape {
  generating(of.into(), generator.into(), None)
}

/// [`generated`], with the generator's configuration, as the generator reads it.
#[track_caller]
pub fn generated_with(
  of: impl Into<Template>,
  generator: impl Into<String>,
  config: Map<String, Value>,
) -> Shape {
  generating(of.into(), generator.into(), Some(config))
}

#[track_caller]
fn generating(of: Template, generator: String, config: Option<Map<String, Value>>) -> Shape {
  let Value::Object(mut node) = of.compile() else {
    unreachable!("a compiled template is an object")
  };
  if let Some(existing) = node.get("generator") {
    let name = existing.get("name").and_then(Value::as_str).unwrap_or_default();
    panic!(
      "generated(..., '{generator}'): the value is already generated by '{name}', and a value has one generator"
    );
  }
  let operator = Shape(node.clone()).operator().to_string();
  if !ONE_VALUE.contains(&operator.as_str()) {
    let hint = if operator == "optional" || operator == "nullable" {
      format!("; write {operator}(generated(...))")
    } else {
      String::new()
    };
    panic!(
      "generated(..., '{generator}'): a generator produces one value, so it is named on a plain value or a \
       value helper's result, not on '{operator}'{hint}"
    );
  }
  let mut named = Map::new();
  named.insert("name".to_string(), Value::from(generator));
  if let Some(config) = config {
    named.insert("config".to_string(), Value::Object(config));
  }
  node.insert("generator".to_string(), Value::Object(named));
  Shape(node)
}

/// How many elements an [`each_like_bounded`] admits; each bound only when given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
  min: Option<u64>,
  max: Option<u64>,
}

impl Bounds {
  /// At least `min` elements.
  pub fn min(self, min: u64) -> Bounds {
    Bounds {
      min: Some(min),
      ..self
    }
  }

  /// At most `max` elements.
  pub fn max(self, max: u64) -> Bounds {
    Bounds {
      max: Some(max),
      ..self
    }
  }
}

/// An array of elements like `items`: at least one, and unbounded (behavioural spec 'each-like', ADR 0079).
pub fn each_like(items: impl Into<Template>) -> Shape {
  each_like_bounded(items, Bounds::default())
}

/// [`each_like`] within `bounds`: `each_like_bounded(item, Bounds::default().min(0))` may be empty.
pub fn each_like_bounded(items: impl Into<Template>, bounds: Bounds) -> Shape {
  let mut node = Map::new();
  node.insert("shape".to_string(), Value::from("each-like"));
  node.insert("items".to_string(), items.into().compile());
  if let Some(min) = bounds.min {
    node.insert("min".to_string(), Value::from(min));
  }
  if let Some(max) = bounds.max {
    node.insert("max".to_string(), Value::from(max));
  }
  Shape(node)
}
