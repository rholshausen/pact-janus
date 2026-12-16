//! The `pact_ffi` calls that build an interaction pact_consumer built: its example, its rules and its
//! generators as `pact_models` writes them into a pact, each sent as it stands (ADR 0129 decision 3,
//! as ADR 0070 decision 2 decided for pact-jvm's). The engine makes the calls and converts what they
//! build as `janus upgrade` converts a pact.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::PactSpecification;
use pact_models::bodies::OptionalBody;
use pact_models::generators::{Generators, generators_to_json};
use pact_models::http_parts::HttpPart;
use pact_models::interaction::Interaction;
use pact_models::matchingrules::{MatchingRules, matchers_to_json};
use serde_json::{Map, Value, json};

/// The specification the engine builds a pact of `spec` to: V2 at the least, as the FFI's builder.
pub(crate) fn specification(spec: PactSpecification) -> &'static str {
  match spec {
    PactSpecification::V4 => "V4",
    PactSpecification::V3 => "V3",
    _ => "V2",
  }
}

/// The calls for one HTTP interaction, or what makes it one this facade cannot submit.
pub(crate) fn http(interaction: &dyn Interaction) -> Result<Vec<Value>, String> {
  let Some(http) = interaction.as_v4_http() else {
    return Err(format!(
      "'{}' is not an HTTP interaction, and only an HTTP interaction is served by a mock server",
      interaction.description()
    ));
  };
  let mut calls = vec![json!({ "call": "upon_receiving", "description": http.description })];
  for state in &http.provider_states {
    if state.params.is_empty() {
      calls.push(json!({ "call": "given", "description": state.name }));
    } else {
      let params: Map<String, Value> = state.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
      calls.push(json!({ "call": "given_with_params", "description": state.name, "params": sorted(Value::Object(params)) }));
    }
  }
  let request = &http.request;
  calls.push(json!({ "call": "with_request", "method": request.method, "path": request.path }));
  let mut query: Vec<_> = request.query.iter().flatten().collect();
  query.sort_by(|a, b| a.0.cmp(b.0));
  for (name, values) in query {
    for (index, value) in values.iter().enumerate() {
      calls.push(json!({
        "call": "with_query_parameter", "name": name, "index": index, "value": value.clone().unwrap_or_default()
      }));
    }
  }
  part(&mut calls, "request", request);
  calls.push(json!({ "call": "response_status_v2", "status": http.response.status.to_string() }));
  part(&mut calls, "response", &http.response);
  Ok(calls)
}

/// A part's headers, body, rules and generators.
fn part(calls: &mut Vec<Value>, name: &str, part: &dyn HttpPart) {
  let mut headers: Vec<_> = part.headers().iter().flatten().collect();
  headers.sort_by(|a, b| a.0.cmp(b.0));
  for (header, values) in headers {
    for (index, value) in values.iter().enumerate() {
      calls.push(
        json!({ "call": "with_header_v2", "part": name, "name": header, "index": index, "value": value }),
      );
    }
  }
  body(calls, name, part);
  rules_and_generators(calls, name, part.matching_rules(), part.generators());
}

/// The body's octets as they stand, typed as the part types it: by its `Content-Type`, else as the body
/// was given, else as detected, which is the type a pact is written with. No `Content-Type` header is
/// added, since the part has every header the test gave it.
fn body(calls: &mut Vec<Value>, name: &str, part: &dyn HttpPart) {
  let content_type = part.content_type().map(|t| t.to_string());
  let octets = match part.body() {
    OptionalBody::Present(bytes, ..) => bytes.to_vec(),
    OptionalBody::Empty if content_type.is_some() => Vec::new(),
    _ => return,
  };
  calls.push(json!({
    "call": "with_binary_body", "part": name, "content_type": content_type, "content_type_header": false,
    "body": BASE64.encode(octets)
  }));
}

/// The rules and generators by category, as a V3 or V4 pact writes them.
pub(crate) fn rules_and_generators(
  calls: &mut Vec<Value>,
  name: &str,
  rules: &MatchingRules,
  generators: &Generators,
) {
  if rules.is_not_empty() {
    calls.push(json!({ "call": "with_matching_rules", "part": name, "rules": sorted(matchers_to_json(rules, &PactSpecification::V3)) }));
  }
  if !generators.is_empty() {
    calls.push(json!({ "call": "with_generators", "part": name, "generators": sorted(generators_to_json(generators, &PactSpecification::V3)) }));
  }
}

/// `value` with each object's members in name order. `pact_models` keeps them in hash maps, so they would
/// otherwise reach the engine, and the contract, in a different order on each run.
pub(crate) fn sorted(value: Value) -> Value {
  match value {
    Value::Object(object) => {
      let mut members: Vec<(String, Value)> = object.into_iter().collect();
      members.sort_by(|a, b| a.0.cmp(&b.0));
      Value::Object(members.into_iter().map(|(k, v)| (k, sorted(v))).collect())
    }
    Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
    other => other,
  }
}
