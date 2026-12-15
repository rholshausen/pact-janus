//! The interaction builder (behavioural spec 'interaction', 'given', 'exclude', 'request',
//! 'response'): builds an interaction-spec document (contract.schema.json#/$defs/InteractionSpec) and
//! makes no protocol call; `execute` submits it.

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::shapes::{Content, HeaderList, Shape, Spellable, Template};

/// A request or response body: a template compiled by the 'literal' rules, or a [`Content`] naming
/// its media type.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
  Template(Template),
  Content(Content),
}

impl<T: Into<Template>> From<T> for Body {
  fn from(template: T) -> Body {
    Body::Template(template.into())
  }
}

impl From<Content> for Body {
  fn from(content: Content) -> Body {
    Body::Content(content)
  }
}

/// A query parameter: one value, several values, or a shape its one value must match.
#[derive(Clone, Debug, PartialEq)]
pub enum QueryValue {
  One(Spellable),
  Many(Vec<Spellable>),
  Shape(Shape),
}

/// A header: a query parameter's values, or a list its field lines frame ([`header_list`](crate::shapes::header_list), ADR 0082).
#[derive(Clone, Debug, PartialEq)]
pub enum HeaderValue {
  One(Spellable),
  Many(Vec<Spellable>),
  Shape(Shape),
  List(HeaderList),
}

macro_rules! multi_values {
  ($($t:ty),*) => {
    $(
      impl From<$t> for QueryValue {
        fn from(value: $t) -> QueryValue { QueryValue::One(value.into()) }
      }
      impl From<$t> for HeaderValue {
        fn from(value: $t) -> HeaderValue { HeaderValue::One(value.into()) }
      }
      impl From<Vec<$t>> for QueryValue {
        fn from(values: Vec<$t>) -> QueryValue { QueryValue::Many(values.into_iter().map(Into::into).collect()) }
      }
      impl From<Vec<$t>> for HeaderValue {
        fn from(values: Vec<$t>) -> HeaderValue { HeaderValue::Many(values.into_iter().map(Into::into).collect()) }
      }
      impl<const N: usize> From<[$t; N]> for QueryValue {
        fn from(values: [$t; N]) -> QueryValue { QueryValue::Many(values.into_iter().map(Into::into).collect()) }
      }
      impl<const N: usize> From<[$t; N]> for HeaderValue {
        fn from(values: [$t; N]) -> HeaderValue { HeaderValue::Many(values.into_iter().map(Into::into).collect()) }
      }
    )*
  };
}
multi_values!(
  &str, String, &String, bool, i8, i16, i32, i64, u8, u16, u32, u64, Spellable
);

impl From<Shape> for QueryValue {
  fn from(shape: Shape) -> QueryValue {
    QueryValue::Shape(shape)
  }
}

impl From<Shape> for HeaderValue {
  fn from(shape: Shape) -> HeaderValue {
    HeaderValue::Shape(shape)
  }
}

impl From<HeaderList> for HeaderValue {
  fn from(list: HeaderList) -> HeaderValue {
    HeaderValue::List(list)
  }
}

impl From<QueryValue> for HeaderValue {
  fn from(value: QueryValue) -> HeaderValue {
    match value {
      QueryValue::One(one) => HeaderValue::One(one),
      QueryValue::Many(many) => HeaderValue::Many(many),
      QueryValue::Shape(shape) => HeaderValue::Shape(shape),
    }
  }
}

/// A provider-state parameter bound to the running variant (behavioural spec 'when-variant',
/// 'variant-cases'; variant semantics spec §6). It has no name of its own: the `given` parameter it is
/// written as names it, and `given` writes it as a `variant-params` binding rather than a parameter,
/// because a binding written in-band as a value would be indistinguishable from user data. It is a
/// parameter's whole value or nothing: a `serde_json::Value` cannot hold one.
///
/// ```compile_fail
/// use pact_janus::{Janus, when_variant};
/// let janus = Janus::new("web-app", "orders-api");
/// janus.interaction("i").given_with("an order exists", [("filter", serde_json::json!({ "shipped": when_variant("shippedAt", "present") }))]);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct VariantBinding {
  dimension: String,
  cases: Vec<(String, Value)>,
  fallback: Option<Value>,
}

impl VariantBinding {
  /// The binding document (variant-params.schema.json's `Binding`) for the parameter `name`.
  fn binding(&self, name: &str) -> Value {
    let cases: Vec<Value> = self
      .cases
      .iter()
      .map(|(point, value)| json!({ "point": point, "value": value }))
      .collect();
    let mut binding = json!({ "name": name, "dimension": self.dimension, "cases": cases });
    if let Some(fallback) = &self.fallback {
      binding["default"] = fallback.clone();
    }
    binding
  }
}

/// True exactly when the running variant is at `point` of `dimension`: the RFC's `whenVariant`.
pub fn when_variant(dimension: impl Into<String>, point: impl Into<String>) -> VariantBinding {
  VariantBinding {
    dimension: dimension.into(),
    cases: vec![(point.into(), Value::Bool(true))],
    fallback: Some(Value::Bool(false)),
  }
}

/// The value the running variant's point for `dimension` selects: `cases` maps point names to values,
/// in the order written. A variant at a point no case names leaves the parameter absent (variant
/// semantics spec §6.4); [`variant_cases_or`] gives it a value instead. At least one case is needed.
#[track_caller]
pub fn variant_cases<P: Into<String>, V: Into<Value>>(
  dimension: impl Into<String>,
  cases: impl IntoIterator<Item = (P, V)>,
) -> VariantBinding {
  binding(dimension.into(), cases, None)
}

/// [`variant_cases`], with the value a variant at a point no case names gives the parameter.
#[track_caller]
pub fn variant_cases_or<P: Into<String>, V: Into<Value>>(
  dimension: impl Into<String>,
  cases: impl IntoIterator<Item = (P, V)>,
  fallback: impl Into<Value>,
) -> VariantBinding {
  binding(dimension.into(), cases, Some(fallback.into()))
}

#[track_caller]
fn binding<P: Into<String>, V: Into<Value>>(
  dimension: String,
  cases: impl IntoIterator<Item = (P, V)>,
  fallback: Option<Value>,
) -> VariantBinding {
  let cases: Vec<(String, Value)> = cases
    .into_iter()
    .map(|(point, value)| (point.into(), value.into()))
    .collect();
  if cases.is_empty() {
    panic!(
      "variant_cases('{dimension}'): at least one case is needed; with none, it is only ever its default"
    );
  }
  VariantBinding {
    dimension,
    cases,
    fallback,
  }
}

/// A `given` parameter: a value, written as given, or a [`VariantBinding`].
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
  Value(Value),
  Binding(VariantBinding),
}

impl<T: Into<Value>> From<T> for Param {
  fn from(value: T) -> Param {
    Param::Value(value.into())
  }
}

impl From<VariantBinding> for Param {
  fn from(binding: VariantBinding) -> Param {
    Param::Binding(binding)
  }
}

/// One `given` (behavioural spec 'given'), as the `states` entry it appends, for an interaction or a
/// message. A binding becomes a `variant-params` entry under its parameter's name; every other
/// parameter is passed through as written.
pub(crate) fn provider_state<K: Into<String>, P: Into<Param>>(
  name: String,
  params: impl IntoIterator<Item = (K, P)>,
) -> Value {
  let mut literal = Map::new();
  let mut bindings = Vec::new();
  for (key, param) in params {
    let key = key.into();
    match param.into() {
      Param::Value(value) => {
        literal.insert(key, value);
      }
      Param::Binding(binding) => bindings.push(binding.binding(&key)),
    }
  }
  let mut state = json!({ "name": name });
  if !literal.is_empty() {
    state["params"] = Value::Object(literal);
  }
  if !bindings.is_empty() {
    state["variant-params"] = Value::Array(bindings);
  }
  state
}

/// One `exclude` call, as the `policy.exclude` entry it appends. The engine checks it, not the SDK (ADR 0080).
pub(crate) fn exclusion<D: Into<String>, P: Into<String>>(
  when: impl IntoIterator<Item = (D, P)>,
  reason: String,
) -> Value {
  let when: Vec<Value> = when
    .into_iter()
    .map(|(dimension, point)| json!({ "dimension": dimension.into(), "point": point.into() }))
    .collect();
  json!({ "when": when, "reason": reason })
}

/// The interaction-spec members every chain shares: states, a policy when it excludes anything,
/// and content types when a body names one.
pub(crate) fn document(
  description: &str,
  transport: Value,
  states: &[Value],
  parts: Map<String, Value>,
  content_types: &IndexMap<String, Map<String, Value>>,
  exclusions: &[Value],
) -> Value {
  let mut document = json!({ "description": description, "transport": transport });
  if !states.is_empty() {
    document["states"] = Value::Array(states.to_vec());
  }
  document["parts"] = Value::Object(parts);
  if !content_types.is_empty() {
    let types: Map<String, Value> = content_types
      .iter()
      .map(|(part, slots)| (part.clone(), Value::Object(slots.clone())))
      .collect();
    document["content-types"] = Value::Object(types);
  }
  if !exclusions.is_empty() {
    document["policy"] = json!({ "exclude": exclusions });
  }
  document
}

/// An HTTP interaction, as its chain has described it so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Interaction {
  description: String,
  states: Vec<Value>,
  exclusions: Vec<Value>,
  request: Option<Part>,
  response: Option<Part>,
}

impl Interaction {
  pub(crate) fn new(description: String) -> Interaction {
    Interaction {
      description,
      states: Vec::new(),
      exclusions: Vec::new(),
      request: None,
      response: None,
    }
  }

  pub fn description(&self) -> &str {
    &self.description
  }

  /// Appends a provider state with no parameters.
  pub fn given(self, name: impl Into<String>) -> Interaction {
    self.given_with(name, Vec::<(String, Param)>::new())
  }

  /// Appends a provider state: `given_with("an order exists", [("id", Param::from(42))])`. A parameter
  /// given as [`when_variant`] or [`variant_cases`] becomes a `variant-params` binding under its name.
  pub fn given_with<K: Into<String>, P: Into<Param>>(
    mut self,
    name: impl Into<String>,
    params: impl IntoIterator<Item = (K, P)>,
  ) -> Interaction {
    self.states.push(provider_state(name.into(), params));
    self
  }

  /// Leaves a combination the provider cannot produce out of the variants exercised, saying why
  /// (ADR 0080): `.exclude([("status", "SHIPPED"), ("shippedAt", "absent")], "the service dates a
  /// shipped order")`. Each call is one exclusion; calls accumulate. The contract still admits it.
  pub fn exclude<D: Into<String>, P: Into<String>>(
    mut self,
    when: impl IntoIterator<Item = (D, P)>,
    reason: impl Into<String>,
  ) -> Interaction {
    self.exclusions.push(exclusion(when, reason.into()));
    self
  }

  /// The request the consumer sends: `.request(|r| r.method("GET").path("/orders/1"))`.
  #[track_caller]
  pub fn request(mut self, describe: impl FnOnce(Request) -> Request) -> Interaction {
    self.request = Some(describe(Request(Part::default())).0);
    self
  }

  /// The response the provider gives: `.response(|r| r.status(200).body(...))`.
  #[track_caller]
  pub fn response(mut self, describe: impl FnOnce(Response) -> Response) -> Interaction {
    self.response = Some(describe(Response(Part::default())).0);
    self
  }

  /// The interaction-spec document this chain describes.
  pub fn build(&self) -> Value {
    let mut parts = Map::new();
    let mut content_types = IndexMap::new();
    for (name, part) in [("request", &self.request), ("response", &self.response)] {
      if let Some(part) = part {
        parts.insert(name.to_string(), Value::Object(part.slots.clone()));
        if let Some(media_type) = &part.content_type {
          content_types.insert(
            name.to_string(),
            [("body".to_string(), Value::from(media_type.clone()))]
              .into_iter()
              .collect(),
          );
        }
      }
    }
    document(
      &self.description,
      json!({ "kind": "http", "mode": "passive" }),
      &self.states,
      parts,
      &content_types,
      &self.exclusions,
    )
  }
}

/// One part's slots, as compiled, and its body's declared media type.
#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
  slots: Map<String, Value>,
  content_type: Option<String>,
}

impl Part {
  fn slot(&mut self, name: &str, template: Template) {
    self.slots.insert(name.to_string(), template.compile());
  }

  fn body(&mut self, body: Body) {
    match body {
      Body::Template(template) => {
        self.content_type = None;
        self.slot("body", template);
      }
      Body::Content(Content { media_type, document }) => {
        self.content_type = Some(media_type);
        self.slot("body", document);
      }
    }
  }

  /// A `{ name: [values…] }` slot member (shape spec §3.6). Header names are lower-cased, the only
  /// spelling the HTTP transport presents them under; query names are kept as written. Two names that
  /// collide once spelled are refused, rather than one of them being dropped where nobody can see it
  /// (ADR 0019).
  #[track_caller]
  fn multi_value(&mut self, slot: &str, name: &str, value: HeaderValue) {
    let spelled = if slot == "headers" {
      name.to_lowercase()
    } else {
      name.to_string()
    };
    let members = self
      .slots
      .entry(slot.to_string())
      .or_insert_with(|| json!({ "shape": "object", "members": {} }));
    let members = members["members"]
      .as_object_mut()
      .expect("a multi-value slot is an object");
    if members.contains_key(&spelled) {
      panic!(
        "{slot}: '{name}' is already declared as '{spelled}': HTTP header names are case-insensitive, so the \
         SDK writes them lower-cased; give one name a list of values instead of declaring it twice"
      );
    }
    let at = format!("{slot}.{spelled}");
    let node = match value {
      HeaderValue::One(one) => json!({ "shape": "equality", "example": [one.spelled(&at)] }),
      HeaderValue::Many(many) => {
        json!({ "shape": "equality", "example": many.iter().map(|v| v.spelled(&at)).collect::<Vec<_>>() })
      }
      HeaderValue::Shape(shape) => listed(shape.to_json()),
      HeaderValue::List(list) => {
        let elements: Vec<String> = list
          .elements
          .iter()
          .enumerate()
          .map(|(i, element)| element.spelled(&format!("{at}[{i}]")))
          .collect();
        json!({ "shape": "http:list", "example": [elements.join(", ")], "elements": elements })
      }
    };
    members.insert(spelled, node);
  }
}

/// The one-element list treatment, applied where the value actually is: a shape describes the one
/// value, bounded at exactly one, since an unbounded `each-like` would add a variant sending the header
/// twice. `forbidden` admits only absence, so there is no value to carry a list and the node stands
/// as the member's shape; `optional` carries the treatment into its `of`. The two are named rather
/// than detected, because which nodes admit absence is the shape language's question (shape spec §3.5).
fn listed(node: Value) -> Value {
  match node.get("shape").and_then(Value::as_str) {
    Some("forbidden") => node,
    Some("optional") => {
      let mut node = node;
      let of = node["of"].take();
      node["of"] = listed(of);
      node
    }
    _ => json!({ "shape": "each-like", "items": node, "min": 1, "max": 1 }),
  }
}

/// The request's slots, as `request` describes them.
#[derive(Debug)]
pub struct Request(Part);

/// The slots `describe` writes, compiled: an operation a shape recorder names (ADR 0086).
pub(crate) fn request_slots(describe: impl FnOnce(Request) -> Request) -> Map<String, Value> {
  describe(Request(Part::default())).0.slots
}

impl Request {
  pub fn method(mut self, method: impl Into<Template>) -> Request {
    self.0.slot("method", method.into());
    self
  }

  pub fn path(mut self, path: impl Into<Template>) -> Request {
    self.0.slot("path", path.into());
    self
  }

  /// A query parameter, its name as written: a value, a list of values, or a shape its one value matches.
  #[track_caller]
  pub fn query(mut self, name: impl AsRef<str>, value: impl Into<QueryValue>) -> Request {
    self
      .0
      .multi_value("query", name.as_ref(), HeaderValue::from(value.into()));
    self
  }

  /// A header, its name lower-cased: a value, a list of values, a shape its one value matches, or a
  /// [`header_list`](crate::shapes::header_list).
  #[track_caller]
  pub fn header(mut self, name: impl AsRef<str>, value: impl Into<HeaderValue>) -> Request {
    self.0.multi_value("headers", name.as_ref(), value.into());
    self
  }

  pub fn body(mut self, body: impl Into<Body>) -> Request {
    self.0.body(body.into());
    self
  }
}

/// The response's slots, as `response` describes them.
#[derive(Debug)]
pub struct Response(Part);

impl Response {
  pub fn status(mut self, status: impl Into<Template>) -> Response {
    self.0.slot("status", status.into());
    self
  }

  /// A header, as a request's.
  #[track_caller]
  pub fn header(mut self, name: impl AsRef<str>, value: impl Into<HeaderValue>) -> Response {
    self.0.multi_value("headers", name.as_ref(), value.into());
    self
  }

  pub fn body(mut self, body: impl Into<Body>) -> Response {
    self.0.body(body.into());
    self
  }
}
