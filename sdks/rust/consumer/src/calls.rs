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
use pact_models::pact::Pact;
use pact_models::prelude::ProviderState;
use pact_models::v4::message_parts::MessageContents;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Where a built interaction carries the contents its builders were given for a plugin to set up, by part,
/// to the calls that send them (ADR 0131 decision 3). No plugin is loaded in the test's process, so the
/// builders set them up as no plugin would, and the engine sets them up again when the pact uses one.
const PLUGIN_CONTENTS: &str = "pact-janus:contents";

/// Contents a builder was given: their type, the definition, and for a synchronous message how many
/// responses it had before.
pub(crate) fn plugin_contents(content_type: &str, contents: &Value, responses: Option<usize>) -> Value {
  let mut given = json!({ "content_type": content_type, "contents": contents });
  if let Some(responses) = responses {
    given["responses"] = json!(responses);
  }
  given
}

/// An interaction's plugin configuration carrying each part's contents, when any part has some.
pub(crate) fn carried(parts: &[(&str, Option<Value>)]) -> HashMap<String, HashMap<String, Value>> {
  let given: HashMap<String, Value> = parts
    .iter()
    .filter_map(|(part, contents)| Some((part.to_string(), contents.clone()?)))
    .collect();
  if given.is_empty() {
    HashMap::new()
  } else {
    HashMap::from([(PLUGIN_CONTENTS.to_string(), given)])
  }
}

/// The contents carried for `part`: the caller sends them only when the pact uses a plugin.
fn carried_for<'a>(config: &'a HashMap<String, HashMap<String, Value>>, part: &str) -> Option<&'a Value> {
  config.get(PLUGIN_CONTENTS)?.get(part)
}

/// A `using_plugin` call for each plugin the pact names, with the version `using_plugin` was given.
pub(crate) fn plugins(pact: &dyn Pact) -> Vec<Value> {
  pact
    .plugin_data()
    .iter()
    .map(|plugin| {
      let mut call = json!({ "call": "using_plugin", "plugin": plugin.name });
      if !plugin.version.is_empty() {
        call["version"] = json!(plugin.version);
      }
      call
    })
    .collect()
}

/// After a part's body, the call that has the engine set up the contents it was carried as pact_consumer
/// does, a plugin's when one the pact uses claims their type.
fn set_up(calls: &mut Vec<Value>, name: &str, carried: Option<&Value>) {
  if let Some(given) = carried {
    calls.push(json!({
      "call": "interaction_contents", "part": name, "library": "pact-rust",
      "content_type": given["content_type"], "contents": given["contents"].to_string()
    }));
  }
}

/// The specification the engine builds a pact of `spec` to: V2 at the least, as the FFI's builder.
pub(crate) fn specification(spec: PactSpecification) -> &'static str {
  match spec {
    PactSpecification::V4 => "V4",
    PactSpecification::V3 => "V3",
    _ => "V2",
  }
}

/// The calls for one HTTP interaction of a pact that names `plugins`, or what makes it one this facade
/// cannot submit.
pub(crate) fn http(interaction: &dyn Interaction, plugins: &[Value]) -> Result<Vec<Value>, String> {
  let Some(http) = interaction.as_v4_http() else {
    return Err(format!(
      "'{}' is not an HTTP interaction, and only an HTTP interaction is served by a mock server",
      interaction.description()
    ));
  };
  let mut calls = vec![json!({ "call": "upon_receiving", "description": http.description })];
  calls.extend(plugins.iter().cloned());
  states(&mut calls, &http.provider_states);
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
  let carried = |name: &str| carried_for(&http.plugin_config, name).filter(|_| !plugins.is_empty());
  part(&mut calls, "request", request, carried("request"));
  calls.push(json!({ "call": "response_status_v2", "status": http.response.status.to_string() }));
  part(&mut calls, "response", &http.response, carried("response"));
  Ok(calls)
}

/// The calls for one message of a pact that names `plugins`, asynchronous or synchronous, or what makes
/// it one this facade cannot submit. A synchronous message's first response is the one a contract
/// records (ADR 0068), and the FFI sets no metadata on a synchronous message's request.
pub(crate) fn message(interaction: &dyn Interaction, plugins: &[Value]) -> Result<Vec<Value>, String> {
  if interaction.is_v4_async_message() {
    let message = interaction.as_v4_async_message().expect("it is one");
    let mut calls = vec![json!({ "call": "new_async_message", "description": message.description })];
    calls.extend(plugins.iter().cloned());
    states(&mut calls, &message.provider_states);
    let carried = carried_for(&message.plugin_config, "request").filter(|_| !plugins.is_empty());
    contents(&mut calls, "request", &message.contents, true, carried);
    Ok(calls)
  } else if interaction.is_v4_sync_message() {
    let message = interaction.as_v4_sync_message().expect("it is one");
    let mut calls =
      vec![json!({ "call": "new_sync_message_interaction", "description": message.description })];
    calls.extend(plugins.iter().cloned());
    states(&mut calls, &message.provider_states);
    let carried = carried_for(&message.plugin_config, "request").filter(|_| !plugins.is_empty());
    contents(&mut calls, "request", &message.request, false, carried);
    if let Some(response) = message.response.first() {
      // A response the plugin's contents gave is the engine's to set up: only what was added after goes.
      let before = carried.map(|given| given["responses"].as_u64().unwrap_or_default());
      if before == Some(0) {
        rules_and_generators(
          &mut calls,
          "response",
          &response.matching_rules,
          &response.generators,
        );
      } else {
        contents(&mut calls, "response", response, false, None);
      }
    }
    Ok(calls)
  } else if let Some(message) = interaction.as_message().filter(|_| interaction.is_message()) {
    let mut calls = vec![json!({ "call": "new_message", "description": message.description })];
    states(&mut calls, &message.provider_states);
    contents(&mut calls, "request", &message.as_message_content(), true, None);
    Ok(calls)
  } else {
    Err(format!("'{}' is not a message", interaction.description()))
  }
}

/// Each provider state, with its parameters when it has any.
fn states(calls: &mut Vec<Value>, states: &[ProviderState]) {
  for state in states {
    if state.params.is_empty() {
      calls.push(json!({ "call": "given", "description": state.name }));
    } else {
      let params: Map<String, Value> = state.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
      calls.push(json!({ "call": "given_with_params", "description": state.name, "params": sorted(Value::Object(params)) }));
    }
  }
}

/// A message's contents: its octets typed as the message types them, with no type added to its
/// metadata, which has the one the builder gave it (ADR 0130); the contents a plugin is to set up; its
/// metadata by name when the FFI can set it; then its rules and generators.
fn contents(
  calls: &mut Vec<Value>,
  name: &str,
  contents: &MessageContents,
  metadata: bool,
  carried: Option<&Value>,
) {
  let content_type = contents.message_content_type().map(|t| t.to_string());
  let octets = match &contents.contents {
    OptionalBody::Present(bytes, ..) => Some(BASE64.encode(bytes)),
    OptionalBody::Empty => Some(String::new()),
    _ => None,
  };
  if let Some(octets) = octets {
    calls.push(json!({
      "call": "with_binary_body", "part": name, "content_type": content_type, "content_type_header": false,
      "body": octets
    }));
  }
  set_up(calls, name, carried);
  if metadata {
    let mut entries: Vec<_> = contents.metadata.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    for (key, value) in entries {
      calls.push(json!({ "call": "message_with_metadata_v2", "name": key, "value": sorted(value.clone()).to_string() }));
    }
  }
  rules_and_generators(calls, name, &contents.matching_rules, &contents.generators);
}

/// A part's headers, body, the contents a plugin is to set up, rules and generators.
fn part(calls: &mut Vec<Value>, name: &str, part: &dyn HttpPart, carried: Option<&Value>) {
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
  set_up(calls, name, carried);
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
