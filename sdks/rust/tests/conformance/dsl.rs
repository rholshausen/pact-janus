//! A case's DSL usage, replayed through this SDK's own surface. This is the whole of what makes the
//! suite language-independent: a case names a behavioural-spec primitive and its arguments, and this
//! file knows only how that primitive is spelled in Rust: `each-like` is `each_like`, and with
//! bounds `each_like_bounded`. Nothing here decides what a primitive *means*.
//!
//! One thing is Rust's own: a call the SDK's types have no spelling for. A `Content` has no conversion
//! to a template or a header's value, a `HeaderList` none to a template or a query value, a float none
//! to a header's value, and a `serde_json::Value` cannot hold a binding, so a case that writes one of
//! those cannot be written in Rust at all. That is how this SDK refuses it, at the call, by the
//! compiler (STYLE.md, "Refusals"); each is a `compile_fail` example in the SDK's own documentation,
//! so the compiler backs every [`NoSpelling`] here. Everything else is handed to the SDK as the case
//! wrote it, and the SDK refuses what it refuses.

use pact_janus::shapes::{self, Bounds, Content, HeaderList, Shape, Spellable};
use pact_janus::{Body, HeaderValue, Interaction, Janus, Message, MessageSlots, Param, QueryValue, Template};
use serde_json::{Map, Number, Value};

/// A case wrote something this SDK's types cannot express: the compiler refuses it.
#[derive(Debug)]
pub struct NoSpelling(pub String);

type Spelled<T> = Result<T, NoSpelling>;

/// A helper call's result: what the primitive it names produces.
enum Made {
  Shape(Shape),
  Template(Template),
  Content(Content),
  HeaderList(HeaderList),
}

fn is_call(value: &Value) -> bool {
  value.get("$").is_some_and(Value::is_string)
}

fn args(call: &Value) -> &[Value] {
  call["args"].as_array().map_or(&[], Vec::as_slice)
}

fn arg(call: &Value, index: usize) -> &Value {
  args(call).get(index).unwrap_or(&Value::Null)
}

fn text(value: &Value) -> String {
  value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

fn number(value: &Value) -> Number {
  value
    .as_number()
    .cloned()
    .unwrap_or_else(|| panic!("the case gives {value} where a number goes"))
}

fn call(call: &Value) -> Spelled<Made> {
  let name = call["$"].as_str().unwrap_or_default();
  let options = call.get("options").and_then(Value::as_object);
  let shape = |shape: Shape| Ok(Made::Shape(shape));
  match name {
    "literal" => Ok(Made::Template(template(arg(call, 0))?)),
    "json" => shape(shapes::json(template(arg(call, 0))?)),
    "content" => Ok(Made::Content(shapes::content(
      text(arg(call, 0)),
      template(arg(call, 1))?,
    ))),
    "integer" => shape(shapes::integer(number(arg(call, 0)))),
    "number" => shape(shapes::number(number(arg(call, 0)))),
    "decimal" => shape(shapes::decimal(number(arg(call, 0)))),
    "string" => shape(shapes::string(text(arg(call, 0)))),
    "boolean" => shape(shapes::boolean(arg(call, 0).as_bool().unwrap_or_default())),
    "datetime" | "date" | "time" => {
      let example = text(arg(call, 0));
      shape(match (name, args(call).get(1)) {
        ("datetime", None) => shapes::datetime(example),
        ("datetime", Some(format)) => shapes::datetime_formatted(example, text(format)),
        ("date", None) => shapes::date(example),
        ("date", Some(format)) => shapes::date_formatted(example, text(format)),
        (_, None) => shapes::time(example),
        (_, Some(format)) => shapes::time_formatted(example, text(format)),
      })
    }
    "regex" => shape(shapes::regex(text(arg(call, 0)), text(arg(call, 1)))),
    "any-of" => shape(shapes::any_of(args(call).to_vec())),
    "one-of" => {
      let alternatives = arg(call, 1).as_object().cloned().unwrap_or_default();
      let compiled = alternatives
        .iter()
        .map(|(name, alternative)| Ok((name.clone(), template(alternative)?)))
        .collect::<Spelled<Vec<_>>>()?;
      shape(shapes::one_of(text(arg(call, 0)), compiled))
    }
    "optional" => shape(shapes::optional(template(arg(call, 0))?)),
    "nullable" => shape(shapes::nullable(template(arg(call, 0))?)),
    "forbidden" => shape(shapes::forbidden()),
    "each-like" => {
      let items = template(arg(call, 0))?;
      match options {
        None => shape(shapes::each_like(items)),
        Some(options) => {
          let mut bounds = Bounds::default();
          if let Some(min) = options.get("min").and_then(Value::as_u64) {
            bounds = bounds.min(min);
          }
          if let Some(max) = options.get("max").and_then(Value::as_u64) {
            bounds = bounds.max(max);
          }
          shape(shapes::each_like_bounded(items, bounds))
        }
      }
    }
    // The generator's configuration is the case's options bag, given or not, as written.
    "generated" => {
      let of = template(arg(call, 0))?;
      let generator = text(arg(call, 1));
      shape(match options {
        None => shapes::generated(of, generator),
        Some(config) => shapes::generated_with(of, generator, config.clone()),
      })
    }
    "header-list" => Ok(Made::HeaderList(shapes::header_list(
      args(call).iter().map(spellable).collect::<Spelled<Vec<_>>>()?,
    ))),
    "path-template" => shape(match args(call).get(1) {
      None => shapes::path_template_alone(text(arg(call, 0))),
      Some(example) => shapes::path_template(text(arg(call, 0)), text(example)),
    }),
    other => panic!("the case names a shape primitive this SDK does not implement: '{other}'"),
  }
}

/// A case's template: plain JSON as written, an object carrying `$` as the helper call it names.
pub fn template(value: &Value) -> Spelled<Template> {
  if is_call(value) {
    return match call(value)? {
      Made::Shape(shape) => Ok(Template::from(shape)),
      Made::Template(template) => Ok(template),
      Made::Content(_) => Err(NoSpelling(
        "a content() inside a document: a Template has no conversion from a Content".into(),
      )),
      Made::HeaderList(_) => Err(NoSpelling(
        "a header_list() inside a document: a Template has no conversion from a HeaderList".into(),
      )),
    };
  }
  match value {
    Value::Array(items) => Ok(Template::Array(
      items.iter().map(template).collect::<Spelled<_>>()?,
    )),
    Value::Object(members) => Ok(Template::Object(
      members
        .iter()
        .map(|(name, member)| Ok((name.clone(), template(member)?)))
        .collect::<Spelled<_>>()?,
    )),
    scalar => Ok(Template::from(scalar.clone())),
  }
}

/// A body: a `content` call is a [`Content`]; anything else a template.
fn body(value: &Value) -> Spelled<Body> {
  if is_call(value)
    && value["$"] == "content"
    && let Made::Content(content) = call(value)?
  {
    return Ok(Body::from(content));
  }
  Ok(Body::from(template(value)?))
}

/// A header or query value the SDK can be handed: a string, a whole number, a boolean. A float has
/// no conversion to one.
fn spellable(value: &Value) -> Spelled<Spellable> {
  match value {
    Value::String(text) => Ok(Spellable::from(text.as_str())),
    Value::Bool(value) => Ok(Spellable::from(*value)),
    Value::Number(n) if n.is_i64() => Ok(Spellable::from(n.as_i64().expect("an i64"))),
    Value::Number(n) if n.is_u64() => Ok(Spellable::from(n.as_u64().expect("a u64"))),
    other => Err(NoSpelling(format!(
      "{other} as a header or query value: there is no conversion from it"
    ))),
  }
}

/// A header's value as the case wrote it, a helper call resolved.
fn header_value(value: &Value) -> Spelled<HeaderValue> {
  if is_call(value) {
    return match call(value)? {
      Made::Shape(shape) => Ok(HeaderValue::from(shape)),
      Made::HeaderList(list) => Ok(HeaderValue::from(list)),
      Made::Content(_) => Err(NoSpelling(
        "a content() as a header's value: a HeaderValue has no conversion from a Content".into(),
      )),
      Made::Template(_) => Err(NoSpelling(
        "a literal() as a header's value: a HeaderValue has no conversion from a Template".into(),
      )),
    };
  }
  match value {
    Value::Array(values) => Ok(HeaderValue::Many(
      values.iter().map(spellable).collect::<Spelled<_>>()?,
    )),
    one => Ok(HeaderValue::One(spellable(one)?)),
  }
}

/// A query parameter's value: a header's, but for a header list, which has no conversion to one.
fn query_value(value: &Value) -> Spelled<QueryValue> {
  match header_value(value)? {
    HeaderValue::One(one) => Ok(QueryValue::One(one)),
    HeaderValue::Many(many) => Ok(QueryValue::Many(many)),
    HeaderValue::Shape(shape) => Ok(QueryValue::from(shape)),
    HeaderValue::List(_) => Err(NoSpelling(
      "a header_list() as a query value: a QueryValue has no conversion from a HeaderList".into(),
    )),
  }
}

/// A `given` parameter: a binding call is the binding; anything else is a value, which cannot hold one.
fn param(value: &Value) -> Spelled<Param> {
  if is_call(value) {
    let name = value["$"].as_str().unwrap_or_default();
    match name {
      "when-variant" => {
        return Ok(Param::from(pact_janus::when_variant(
          text(arg(value, 0)),
          text(arg(value, 1)),
        )));
      }
      "variant-cases" => {
        let cases: Vec<(String, Value)> = arg(value, 1)
          .as_object()
          .cloned()
          .unwrap_or_default()
          .into_iter()
          .collect();
        return Ok(Param::from(match args(value).get(2) {
          None => pact_janus::variant_cases(text(arg(value, 0)), cases),
          Some(fallback) => pact_janus::variant_cases_or(text(arg(value, 0)), cases, fallback.clone()),
        }));
      }
      _ => {}
    }
  }
  if holds_binding(value) {
    return Err(NoSpelling(
      "a binding nested inside a given() parameter: a serde_json::Value cannot hold a VariantBinding".into(),
    ));
  }
  Ok(Param::from(value.clone()))
}

fn holds_binding(value: &Value) -> bool {
  match value {
    Value::Object(members) => {
      matches!(value["$"].as_str(), Some("when-variant" | "variant-cases"))
        || members.values().any(holds_binding)
    }
    Value::Array(items) => items.iter().any(holds_binding),
    _ => false,
  }
}

fn params(params: &Value) -> Spelled<Vec<(String, Param)>> {
  params
    .as_object()
    .into_iter()
    .flatten()
    .map(|(name, value)| Ok((name.clone(), param(value)?)))
    .collect()
}

fn exclusions(script: &Value) -> Vec<(Vec<(String, String)>, String)> {
  script["exclude"]
    .as_array()
    .into_iter()
    .flatten()
    .map(|exclusion| {
      let when = exclusion["when"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|pair| (text(&pair[0]), text(&pair[1])))
        .collect();
      (when, text(&exclusion["reason"]))
    })
    .collect()
}

/// The chain a case scripts, built with this SDK's builder.
pub enum Chain {
  Interaction(Interaction),
  Message(Message),
}

impl Chain {
  pub fn build(&self) -> Value {
    match self {
      Chain::Interaction(interaction) => interaction.build(),
      Chain::Message(message) => message.build(),
    }
  }
}

/// The chain a case scripts, one call per member: a message chain when it has `message` or
/// `message-request` (ADR 0068). The SDK's refusals panic, which the caller catches.
pub fn build(janus: &Janus, script: &Value) -> Spelled<Chain> {
  if script.get("message").is_some() || script.get("message-request").is_some() {
    build_message(janus, script).map(Chain::Message)
  } else {
    build_http(janus, script).map(Chain::Interaction)
  }
}

fn build_http(janus: &Janus, script: &Value) -> Spelled<Interaction> {
  let mut interaction = janus.interaction(text(&script["description"]));
  for state in script["given"].as_array().into_iter().flatten() {
    interaction = match state.get("params") {
      None => interaction.given(text(&state["name"])),
      Some(given) => interaction.given_with(text(&state["name"]), params(given)?),
    };
  }
  for (when, reason) in exclusions(script) {
    interaction = interaction.exclude(when, reason);
  }
  if let Some(request) = script.get("request") {
    let method = request.get("method").map(template).transpose()?;
    let path = request.get("path").map(template).transpose()?;
    let query = members(request.get("query"), query_value)?;
    let headers = members(request.get("headers"), header_value)?;
    let body = request.get("body").map(body).transpose()?;
    interaction = interaction.request(|mut r| {
      if let Some(method) = method {
        r = r.method(method);
      }
      if let Some(path) = path {
        r = r.path(path);
      }
      for (name, value) in query {
        r = r.query(name, value);
      }
      for (name, value) in headers {
        r = r.header(name, value);
      }
      if let Some(body) = body {
        r = r.body(body);
      }
      r
    });
  }
  if let Some(response) = script.get("response") {
    let status = response.get("status").map(template).transpose()?;
    let headers = members(response.get("headers"), header_value)?;
    let body = response.get("body").map(body).transpose()?;
    interaction = interaction.response(|mut r| {
      if let Some(status) = status {
        r = r.status(status);
      }
      for (name, value) in headers {
        r = r.header(name, value);
      }
      if let Some(body) = body {
        r = r.body(body);
      }
      r
    });
  }
  Ok(interaction)
}

fn members<T>(object: Option<&Value>, read: impl Fn(&Value) -> Spelled<T>) -> Spelled<Vec<(String, T)>> {
  object
    .and_then(Value::as_object)
    .into_iter()
    .flatten()
    .map(|(name, value)| Ok((name.clone(), read(value)?)))
    .collect()
}

/// A message part's metadata members and body, as the case wrote them.
type Slots = (Vec<(String, Template)>, Option<Body>);

/// A message chain: message, given*, exclude*, message-request, message-contents.
fn build_message(janus: &Janus, script: &Value) -> Spelled<Message> {
  let mut message = janus.message(text(&script["description"]));
  for state in script["given"].as_array().into_iter().flatten() {
    message = match state.get("params") {
      None => message.given(text(&state["name"])),
      Some(given) => message.given_with(text(&state["name"]), params(given)?),
    };
  }
  for (when, reason) in exclusions(script) {
    message = message.exclude(when, reason);
  }
  let slots = |script: &Value| -> Spelled<Slots> {
    let metadata = members(script.get("metadata"), template)?;
    Ok((metadata, script.get("body").map(body).transpose()?))
  };
  let fill = |(metadata, body): Slots| {
    move |mut m: MessageSlots| {
      for (name, value) in metadata {
        m = m.metadata(name, value);
      }
      if let Some(body) = body {
        m = m.body(body);
      }
      m
    }
  };
  if let Some(request) = script.get("message-request") {
    message = message.request(fill(slots(request)?));
  }
  if let Some(contents) = script.get("message") {
    message = message.contents(fill(slots(contents)?));
  }
  Ok(message)
}

/// The members of a case's `janus` options, as `Config` takes them.
pub fn components(janus: &Value) -> Option<Vec<Map<String, Value>>> {
  janus["components"]
    .as_array()
    .map(|c| c.iter().filter_map(Value::as_object).cloned().collect())
}
