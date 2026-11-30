//! `<component>:configure-contents` (staged plan S5.2f2, ADR 0115 decision 9): a plugin's interaction
//! configuration, which turns what a consumer test wrote into a body, rules and plugin data, as
//! `pactffi_interaction_contents` asks for it.
//!
//! The value under test is what the test wrote, an object, and the action's one argument names the
//! `content-type`. The request is built as pact-plugin-driver's `ContentMatcher::configure_interaction`
//! builds it. The answer is the plugin's as plain data: each content's `part`, its `contents`, its rules
//! and generators as the `type` and `values` the plugin gave, its metadata and its `plugin-configuration`,
//! with the answer's own `plugin-configuration` beside them. What a rule or generator is belongs to the
//! engine's v1–v4 layer, which makes each as the driver does.

use crate::error::ComponentError;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_plugin_driver::proto::{self, body::ContentTypeHint};
use pact_plugin_driver::utils::{proto_struct_to_json, to_proto_struct};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The content type one `configure-contents` application names.
pub fn content_type(config: Option<&Value>) -> Result<String, ComponentError> {
  config
    .and_then(|config| config.pointer("/arguments/0/content-type"))
    .and_then(Value::as_str)
    .map(str::to_string)
    .ok_or_else(|| {
      ComponentError::invalid_config(
        "configure-contents takes one argument, an object naming the 'content-type'",
      )
    })
}

/// The plugin's `ConfigureInteraction` request for what a test wrote.
pub fn request(
  content_type: &str,
  value: &Value,
) -> Result<proto::ConfigureInteractionRequest, ComponentError> {
  let definition: HashMap<String, Value> = value
    .get("content")
    .and_then(Value::as_object)
    .ok_or_else(|| ComponentError::invalid_config("the value configure-contents is given must be an object"))?
    .iter()
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();
  Ok(proto::ConfigureInteractionRequest {
    content_type: content_type.to_string(),
    contents_config: Some(to_proto_struct(&definition)),
  })
}

/// What the plugin answered, as a plan result document: its answer as a `value`, or an `error` in the
/// driver's words.
pub fn result(answer: Result<proto::ConfigureInteractionResponse, anyhow::Error>) -> Value {
  match answer {
    Err(err) => json!({ "status": "error", "message": format!("Call to plugin failed - {err}") }),
    Ok(response) if !response.error.is_empty() => json!({
      "status": "error",
      "message": format!("Request to configure interaction failed: {}", response.error)
    }),
    Ok(response) => {
      let mut answer = json!({
        "contents": response.interaction.iter().map(contents).collect::<Vec<_>>()
      });
      if let Some(configuration) = &response.plugin_configuration {
        answer["plugin-configuration"] = plugin_configuration(configuration);
      }
      json!({ "status": "value", "value": { "value": answer } })
    }
  }
}

fn contents(contents: &proto::InteractionResponse) -> Value {
  let mut described = Map::new();
  described.insert("part".to_string(), json!(contents.part_name));
  if let Some(body) = &contents.contents {
    described.insert(
      "contents".to_string(),
      json!({
        "content": BASE64.encode(body.content.as_deref().unwrap_or_default()),
        "encoded": "base64",
        "content-type": body.content_type,
        "hint": match body.content_type_hint() {
          ContentTypeHint::Text => "text",
          ContentTypeHint::Binary => "binary",
          ContentTypeHint::Default => "default",
        }
      }),
    );
  }
  for (name, rules) in [
    ("rules", &contents.rules),
    ("metadata-rules", &contents.metadata_rules),
  ] {
    if !rules.is_empty() {
      let by_path: Map<String, Value> = sorted(rules)
        .map(|(path, rules)| {
          let rules = rules
            .rule
            .iter()
            .map(|rule| kind(&rule.r#type, &rule.values))
            .collect();
          (path.clone(), Value::Array(rules))
        })
        .collect();
      described.insert(name.to_string(), Value::Object(by_path));
    }
  }
  for (name, generators) in [
    ("generators", &contents.generators),
    ("metadata-generators", &contents.metadata_generators),
  ] {
    if !generators.is_empty() {
      let by_path: Map<String, Value> = sorted(generators)
        .map(|(path, generator)| (path.clone(), kind(&generator.r#type, &generator.values)))
        .collect();
      described.insert(name.to_string(), Value::Object(by_path));
    }
  }
  if let Some(metadata) = &contents.message_metadata {
    described.insert("metadata".to_string(), proto_struct_to_json(metadata));
  }
  if let Some(configuration) = &contents.plugin_configuration {
    described.insert(
      "plugin-configuration".to_string(),
      plugin_configuration(configuration),
    );
  }
  Value::Object(described)
}

/// A map's entries in key order, so the same answer is always the same bytes.
fn sorted<V>(map: &HashMap<String, V>) -> impl Iterator<Item = (&String, &V)> {
  let mut entries: Vec<_> = map.iter().collect();
  entries.sort_by_key(|(key, _)| *key);
  entries.into_iter()
}

fn kind(name: &str, values: &Option<prost_types::Struct>) -> Value {
  json!({ "type": name, "values": values.as_ref().map(proto_struct_to_json).unwrap_or_default() })
}

fn plugin_configuration(configuration: &proto::PluginConfiguration) -> Value {
  let half = |half: &Option<prost_types::Struct>| {
    half
      .as_ref()
      .map(proto_struct_to_json)
      .unwrap_or_else(|| json!({}))
  };
  json!({
    "interaction": half(&configuration.interaction_configuration),
    "pact": half(&configuration.pact_configuration)
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;

  fn structure(value: Value) -> prost_types::Struct {
    let members = value.as_object().unwrap().clone().into_iter().collect();
    to_proto_struct(&members)
  }

  #[test]
  fn the_request_is_what_the_driver_would_send() {
    let config = json!({ "arguments": [{ "content-type": "text/csv;charset=utf-8" }] });
    let content_type = content_type(Some(&config)).unwrap();
    let built = request(&content_type, &json!({ "content": { "csvHeaders": false } })).unwrap();
    assert_eq!(built.content_type, "text/csv;charset=utf-8");
    assert_eq!(
      built.contents_config,
      Some(structure(json!({ "csvHeaders": false })))
    );
  }

  #[test]
  fn an_argument_with_no_type_and_a_definition_that_is_no_object_are_refused() {
    assert!(super::content_type(Some(&json!({ "arguments": [{}] }))).is_err());
    assert!(super::content_type(None).is_err());
    assert!(request("text/csv", &json!({ "content": "a,b" })).is_err());
  }

  #[test]
  fn the_answer_is_the_plugins_as_data() {
    let response = proto::ConfigureInteractionResponse {
      interaction: vec![proto::InteractionResponse {
        part_name: "request".to_string(),
        contents: Some(proto::Body {
          content_type: "application/x".to_string(),
          content: Some(vec![0, 1]),
          content_type_hint: ContentTypeHint::Binary as i32,
        }),
        rules: HashMap::from([(
          "$.a".to_string(),
          proto::MatchingRules {
            rule: vec![proto::MatchingRule {
              r#type: "regex".to_string(),
              values: Some(structure(json!({ "regex": "\\d+" }))),
            }],
          },
        )]),
        generators: HashMap::from([(
          "$.a".to_string(),
          proto::Generator {
            r#type: "RandomInt".to_string(),
            values: Some(structure(json!({ "min": 1 }))),
          },
        )]),
        message_metadata: Some(structure(json!({ "k": "v" }))),
        ..proto::InteractionResponse::default()
      }],
      plugin_configuration: Some(proto::PluginConfiguration {
        interaction_configuration: None,
        pact_configuration: Some(structure(json!({ "d": "x" }))),
      }),
      ..proto::ConfigureInteractionResponse::default()
    };
    assert_eq!(
      result(Ok(response)),
      json!({ "status": "value", "value": { "value": {
        "contents": [ {
          "part": "request",
          "contents": { "content": "AAE=", "encoded": "base64", "content-type": "application/x", "hint": "binary" },
          "rules": { "$.a": [ { "type": "regex", "values": { "regex": "\\d+" } } ] },
          "generators": { "$.a": { "type": "RandomInt", "values": { "min": 1 } } },
          "metadata": { "k": "v" }
        } ],
        "plugin-configuration": { "interaction": {}, "pact": { "d": "x" } }
      } } })
    );
  }

  #[test]
  fn a_plugin_that_refuses_is_an_error_in_the_drivers_words() {
    let refused = proto::ConfigureInteractionResponse {
      error: "no such column".to_string(),
      ..proto::ConfigureInteractionResponse::default()
    };
    assert_eq!(
      result(Ok(refused)),
      json!({ "status": "error", "message": "Request to configure interaction failed: no such column" })
    );
    assert_eq!(
      result(Err(anyhow::anyhow!("aborted"))),
      json!({ "status": "error", "message": "Call to plugin failed - aborted" })
    );
  }
}
