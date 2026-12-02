//! A pact plugin's interaction as a Janus contract records one (staged plan S5.2f1, ADR 0115).
//!
//! What a plugin compares is its bridge's operator in an interaction's shapes, and what its transport
//! exchanges is the pact its bridge drives. Both need the plugin's *pact* configuration (the protobuf
//! plugin's descriptors), which may be large and is shared by many interactions. A contract stores it once,
//! under its digest, in `plugin-configurations`, and each interaction's `plugins` names the digest, so it is
//! part of the interaction's identity (contract-file spec §3.2). [`record`] takes it out as an interaction
//! is written, and [`restore`] checks it and puts it back as a contract is read.
//!
//! The contract model carries both members unread. This is the only place that knows what they are for
//! (S1.11), with [`super::plugins`], which declares the bridges.

use super::pact::PactPlugin;
use super::plugins::{
  TRANSPORT_REQUEST, TRANSPORT_RESPONSE, TRANSPORT_VERDICT, component_name, is_match_field,
};
use crate::component::Parts;
use crate::contract::{Contract, Interaction, InteractionPlugin, Problem, canonical};
use crate::redaction::{self, Member, Secrets};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The slot of a plugin transport's request that holds the pact (ADR 0111 decision 2).
const TRANSPORT_PACT: &str = "pact";

/// The digest a configuration is stored under: `sha256:` and the digest of its canonical JSON, every
/// object's members by name.
pub fn digest(configuration: &Value) -> String {
  let bytes = serde_json::to_vec(&canonical::sorted(configuration)).expect("a Value always serializes");
  let hex: String = Sha256::digest(&bytes)
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect();
  format!("sha256:{hex}")
}

fn is_empty(configuration: &Value) -> bool {
  match configuration {
    Value::Null => true,
    Value::Object(members) => members.is_empty(),
    _ => false,
  }
}

/// Name `plugins` on `interaction`, in name order, with each one's configuration moved out of the
/// interaction's shapes and recorded values into `configurations`, by its digest.
pub fn record(
  interaction: &mut Interaction,
  plugins: &[PactPlugin],
  configurations: &mut BTreeMap<String, Value>,
) {
  // A pact that names a plugin twice: its last entry's configuration is the one a plugin is handed.
  let by_name: BTreeMap<&str, &PactPlugin> = plugins
    .iter()
    .map(|plugin| (plugin.name.as_str(), plugin))
    .collect();
  let mut named = Vec::with_capacity(by_name.len());
  for plugin in by_name.into_values() {
    each_configuration(interaction, &plugin.name, &mut |holder, member| {
      holder.remove(member);
    });
    let configuration = (!is_empty(&plugin.configuration)).then(|| {
      let digest = digest(&plugin.configuration);
      configurations.insert(digest.clone(), canonical::sorted(&plugin.configuration));
      digest
    });
    named.push(InteractionPlugin {
      name: plugin.name.clone(),
      version: plugin.version.clone(),
      configuration,
    });
  }
  interaction.plugins = (!named.is_empty()).then_some(named);
}

/// Put each plugin's configuration back where [`record`] took it from, having checked that it is there
/// and is what its digest says. A problem points at the `configuration` that names it.
pub fn restore(contract: &mut Contract) -> Result<(), Vec<Problem>> {
  let Contract {
    interactions,
    plugin_configurations,
    ..
  } = contract;
  let mut problems = Vec::new();
  for (index, interaction) in interactions.iter_mut().enumerate() {
    for (at, plugin) in interaction.plugins.clone().into_iter().flatten().enumerate() {
      let mut problem = |message: String| {
        problems.push(Problem {
          pointer: format!("/interactions/{index}/plugins/{at}/configuration"),
          message,
        })
      };
      let configuration = match &plugin.configuration {
        None => json!({}),
        Some(named) => match plugin_configurations.as_ref().and_then(|all| all.get(named)) {
          None => {
            problem(format!(
              "the contract's plugin-configurations has no '{named}', which the pact plugin '{}' is \
               configured with",
              plugin.name
            ));
            continue;
          }
          Some(value) if digest(value) != *named => {
            problem(format!(
              "the configuration of the pact plugin '{}' is not what its digest says: '{named}' is stored, \
               and it is '{}'",
              plugin.name,
              digest(value)
            ));
            continue;
          }
          Some(value) => value.clone(),
        },
      };
      each_configuration(interaction, &plugin.name, &mut |holder, member| {
        holder.insert(member.to_string(), configuration.clone());
      });
    }
  }
  if problems.is_empty() {
    Ok(())
  } else {
    Err(problems)
  }
}

/// Redact `members` in an interaction about to be written, as [`redaction::redact_interaction`] does, and
/// in the two places only a plugin's interaction keeps a value (ADR 0115 decisions 5 and 6). Answers each
/// path redacted.
///
/// - A plugin transport's recorded request holds its pact, whose own request a member's path names the
///   slots of (`request.metadata.authorization`), as it names the prepared request's. The credential's
///   text is replaced wherever else the pact repeats it.
/// - A `match-field` operator repeats its example as `expected`.
pub fn redact(interaction: &mut Interaction, members: &[Member]) -> Vec<String> {
  let before = interaction.parts.clone();
  let mut redacted = redaction::redact_interaction(interaction, members);
  for (part, slots) in interaction.parts.iter_mut() {
    for (slot, shape) in slots.iter_mut() {
      if let Some(before) = before.get(part).and_then(|slots| slots.get(slot)) {
        redact_expected(before, shape);
      }
    }
  }
  let mut nested = Vec::new();
  if interaction.plugins.is_some() {
    for variant in &mut interaction.selection.variants {
      if let Some(slot) = variant
        .parts
        .get_mut(TRANSPORT_REQUEST)
        .and_then(|slots| slots.get_mut(TRANSPORT_PACT))
      {
        redact_pact(&mut slot.content, members, &mut nested);
      }
    }
  }
  redaction::list_redacted(interaction, &nested);
  for path in nested {
    if !redacted.contains(&path) {
      redacted.push(path);
    }
  }
  redacted
}

/// The credentials in the pact a plugin transport's exchange carries, where [`redact`] finds them: the
/// `members` of each interaction's own request.
pub fn exchange_secrets(exchange: &Parts, members: &[Member], secrets: &mut Secrets) {
  let interactions = exchange
    .get(TRANSPORT_REQUEST)
    .and_then(|slots| slots.get(TRANSPORT_PACT))
    .and_then(|slot| slot.content.get("interactions"))
    .and_then(Value::as_array);
  for interaction in interactions.into_iter().flatten() {
    secrets.collect(members, &[], interaction);
  }
}

/// The credentials a plugin's verdict repeats (ADR 0117 decision 9): what a mismatch `at` one of `members`
/// `expected`, and the `actual` value the consumer sent, which the engine saw nowhere else.
pub fn verdict_secrets(found: &Parts, members: &[Member], secrets: &mut Secrets) {
  let mismatches = found
    .get(TRANSPORT_RESPONSE)
    .and_then(|slots| slots.get(TRANSPORT_VERDICT))
    .and_then(|slot| slot.content.get("mismatches"))
    .and_then(Value::as_array);
  for mismatch in mismatches.into_iter().flatten() {
    let Some(at) = mismatch.get("at").and_then(Value::as_str) else {
      continue;
    };
    // A plugin names a metadata value by its key.
    let credential = members
      .iter()
      .filter_map(|member| member.path.last())
      .any(|name| name.eq_ignore_ascii_case(at));
    if credential {
      for name in ["expected", "actual"] {
        secrets.collect_all(mismatch.get(name).unwrap_or(&Value::Null));
      }
    }
  }
}

/// Each `match-field` operator whose example was replaced, its `expected` replaced too.
fn redact_expected(before: &Value, after: &mut Value) {
  match (before, after) {
    (Value::Object(before), Value::Object(after)) => {
      let field_rule = after
        .get("shape")
        .and_then(Value::as_str)
        .is_some_and(is_match_field);
      if field_rule
        && before.get("example") != after.get("example")
        && let Some(example) = after.get("example").cloned()
      {
        after.insert("expected".to_string(), example);
      }
      for (name, child) in after.iter_mut() {
        if let Some(before) = before.get(name) {
          redact_expected(before, child);
        }
      }
    }
    (Value::Array(before), Value::Array(after)) => before
      .iter()
      .zip(after)
      .for_each(|(before, after)| redact_expected(before, after)),
    _ => {}
  }
}

fn redact_pact(pact: &mut Value, members: &[Member], redacted: &mut Vec<String>) {
  let mut secrets = Secrets::default();
  for interaction in pact
    .get_mut("interactions")
    .and_then(Value::as_array_mut)
    .into_iter()
    .flatten()
  {
    for member in members {
      // As a path compares names: a plugin's metadata may be in any case.
      let slot = interaction
        .as_object_mut()
        .and_then(|parts| {
          parts
            .iter_mut()
            .find(|(part, _)| part.eq_ignore_ascii_case(&member.part))
        })
        .and_then(|(_, part)| part.as_object_mut())
        .and_then(|slots| {
          slots
            .iter_mut()
            .find(|(slot, _)| slot.eq_ignore_ascii_case(&member.slot))
        })
        .map(|(_, slot)| slot);
      let Some(slot) = slot else {
        continue;
      };
      secrets.collect(
        members,
        &[Some(member.part.as_str()), Some(member.slot.as_str())],
        slot,
      );
      let path = member.to_path();
      if redaction::redact_value_at(slot, &member.path) && !redacted.contains(&path) {
        redacted.push(path);
      }
    }
  }
  if !secrets.is_empty() {
    secrets.scrub_json(pact);
  }
}

/// Every object in `interaction` that holds `plugin`'s pact configuration, and the member it is under: a
/// `compare-contents` operator's `plugin-configuration` (`pact`), and its content generator's (ADR 0120
/// decision 4), and the plugin's entry in the metadata of the pact a plugin transport's recorded request
/// carries (`configuration`).
fn each_configuration(
  interaction: &mut Interaction,
  plugin: &str,
  visit: &mut dyn FnMut(&mut Map<String, Value>, &str),
) {
  let operator = format!("{}:compare-contents", component_name(plugin));
  let generator = format!("{}:generate-content", component_name(plugin));
  for shape in interaction
    .parts
    .values_mut()
    .flat_map(|slots| slots.values_mut())
  {
    if shape.get("shape").and_then(Value::as_str) != Some(operator.as_str()) {
      continue;
    }
    if let Some(holder) = shape
      .get_mut("plugin-configuration")
      .and_then(Value::as_object_mut)
    {
      visit(holder, "pact");
    }
    if let Some(holder) = shape
      .get_mut(crate::shape::fresh::GENERATOR)
      .filter(|node| node.get("name").and_then(Value::as_str) == Some(generator.as_str()))
      .and_then(|node| node.pointer_mut("/config/plugin-configuration"))
      .and_then(Value::as_object_mut)
    {
      visit(holder, "pact");
    }
  }
  for variant in &mut interaction.selection.variants {
    let entries = variant
      .parts
      .get_mut(TRANSPORT_REQUEST)
      .and_then(|slots| slots.get_mut(TRANSPORT_PACT))
      .and_then(|slot| slot.content.pointer_mut("/metadata/plugins"))
      .and_then(Value::as_array_mut);
    for entry in entries.into_iter().flatten() {
      if entry.get("name").and_then(Value::as_str) == Some(plugin)
        && let Some(holder) = entry.as_object_mut()
      {
        visit(holder, "configuration");
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::contract::{FORMAT, read, write_canonical};
  use pretty_assertions::assert_eq;

  fn protobuf(configuration: Value) -> PactPlugin {
    PactPlugin {
      name: "protobuf".to_string(),
      version: "0.8.1".to_string(),
      configuration,
    }
  }

  fn interaction(description: &str, configuration: &Value) -> Value {
    json!({
      "description": description,
      "parts": { "response": { "body": {
        "shape": "pact-plugin-protobuf:compare-contents",
        "content-type": "application/protobuf",
        "plugin-configuration": { "interaction": { "message": "Order" }, "pact": configuration },
        "example": "AAE=", "encoded": "base64",
        "generator": { "name": "pact-plugin-protobuf:generate-content", "config": {
          "content-type": "application/protobuf",
          "generators": { "$.id": { "type": "RandomInt" } },
          "plugin-configuration": { "interaction": { "message": "Order" }, "pact": configuration }
        } }
      } } },
      "selection": { "variants": [ {
        "id": "base", "origin": "base", "assignment": [],
        "parts": { "request": { "pact": { "content": { "metadata": { "plugins": [
          { "name": "protobuf", "version": "0.8.1", "configuration": configuration },
          { "name": "csv", "version": "0.1.0", "configuration": { "kept": true } }
        ] } } } } } }
      ], "report": {} }
    })
  }

  fn contract(interactions: Vec<Value>) -> Contract {
    serde_json::from_value(json!({
      "$format": FORMAT,
      "consumer": { "name": "web" }, "provider": { "name": "orders" },
      "interactions": interactions
    }))
    .expect("a contract")
  }

  /// Both interactions recorded, as a writer records them.
  fn recorded(configuration: &Value) -> Contract {
    let mut contract = contract(vec![
      interaction("a", configuration),
      interaction("b", configuration),
    ]);
    let mut configurations = BTreeMap::new();
    for interaction in &mut contract.interactions {
      record(
        interaction,
        &[protobuf(configuration.clone())],
        &mut configurations,
      );
    }
    contract.plugin_configurations = (!configurations.is_empty()).then_some(configurations);
    contract
  }

  #[test]
  fn a_digest_does_not_depend_on_the_order_of_members() {
    let one = digest(&json!({ "a": 1, "b": { "c": 2, "d": 3 } }));
    assert_eq!(one, digest(&json!({ "b": { "d": 3, "c": 2 }, "a": 1 })));
    assert_ne!(one, digest(&json!({ "a": 1, "b": { "c": 2, "d": 4 } })));
    // SHA-256 of `{}`, so a digest is what another implementation would compute.
    assert_eq!(
      digest(&json!({})),
      "sha256:44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
    );
  }

  /// ADR 0115 decision 3: two interactions' configuration is written once, and reading the file puts
  /// it back everywhere it was, a content generator's included (ADR 0120 decision 4).
  #[test]
  fn a_configuration_is_stored_once_and_restored_where_it_was() {
    let configuration = json!({ "9f2c": { "protoDescriptors": "a-long-descriptor-set" } });
    let stored = recorded(&configuration);
    let bytes = write_canonical(&stored).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert_eq!(text.matches("a-long-descriptor-set").count(), 1, "{text}");
    for interaction in &stored.interactions {
      let plugins = interaction.plugins.as_ref().unwrap();
      assert_eq!(plugins[0].configuration, Some(digest(&configuration)));
    }

    let mut back = read(&bytes, crate::contract::IdentifyMode::Strict).unwrap();
    restore(&mut back).unwrap();
    let whole = contract(vec![
      interaction("a", &configuration),
      interaction("b", &configuration),
    ]);
    for (restored, original) in back.interactions.iter().zip(&whole.interactions) {
      assert_eq!(restored.parts, original.parts);
      assert_eq!(restored.selection, original.selection);
    }
  }

  /// ADR 0115 decision 5: a credential in a transport's pact is recorded nowhere, wherever the plugin
  /// repeats it, and is listed as the prepared request's member is.
  #[test]
  fn a_credential_in_a_transports_pact_is_redacted_wherever_it_is() {
    let mut whole = interaction("a", &json!({}));
    whole["plugins"] = json!([{ "name": "protobuf", "version": "0.8.1" }]);
    whole["selection"]["variants"][0]["parts"]["request"]["pact"]["content"]["interactions"] = json!([{
      "request": { "metadata": { "Authorization": "Bearer s3cret", "x-trace": "kept" } },
      "interactionMarkup": { "markup": "sent with `Bearer s3cret`" }
    }]);
    let mut contract = contract(vec![whole]);
    let members = [Member::parse("request.metadata.authorization").unwrap()];
    let redacted = redact(&mut contract.interactions[0], &members);
    assert_eq!(redacted, vec!["request.metadata.authorization"]);
    assert_eq!(
      contract.interactions[0].redacted,
      Some(vec!["request.metadata.authorization".to_string()])
    );
    let text = serde_json::to_string(&contract).unwrap();
    assert!(!text.contains("s3cret"), "{text}");
    let pact = &contract.interactions[0].selection.variants[0].parts["request"]["pact"].content;
    assert_eq!(
      pact["interactions"][0]["request"]["metadata"],
      json!({ "Authorization": redaction::PLACEHOLDER, "x-trace": "kept" })
    );
  }

  /// ADR 0115 decision 6: so is one a field-level rule's operator repeats as its `expected`. A rule
  /// elsewhere keeps its own.
  #[test]
  fn a_credential_a_field_rule_expects_is_redacted() {
    let rule = |value: &str| json!({ "shape": "pact-plugin-token:match-field", "rule": "token", "expected": value, "example": value });
    let mut whole = interaction("a", &json!({}));
    whole["parts"]["request"]["headers"] = json!({ "shape": "object", "members": {
      "authorization": { "shape": "each-like", "items": rule("Bearer s3cret"), "min": 1 },
      "x-trace": rule("kept")
    } });
    let mut contract = contract(vec![whole]);
    redact(
      &mut contract.interactions[0],
      &[Member::parse("request.headers.authorization").unwrap()],
    );
    let headers = &contract.interactions[0].parts["request"]["headers"]["members"];
    assert_eq!(
      headers["authorization"]["items"]["expected"],
      json!(redaction::PLACEHOLDER)
    );
    assert_eq!(headers["x-trace"]["expected"], json!("kept"));
    assert!(!serde_json::to_string(&contract).unwrap().contains("s3cret"));
  }

  #[test]
  fn a_plugin_with_no_configuration_stores_none_and_is_handed_an_empty_one() {
    let mut stored = recorded(&json!({}));
    assert_eq!(stored.plugin_configurations, None);
    assert_eq!(
      stored.interactions[0].plugins.as_ref().unwrap()[0].configuration,
      None
    );
    restore(&mut stored).unwrap();
    assert_eq!(
      stored.interactions[0].parts["response"]["body"]["plugin-configuration"]["pact"],
      json!({})
    );
  }

  #[test]
  fn a_configuration_that_is_missing_or_not_its_digests_is_a_problem_where_it_is_named() {
    let configuration = json!({ "k": "v" });
    let mut missing = recorded(&configuration);
    missing.plugin_configurations = None;
    let problems = restore(&mut missing).unwrap_err();
    assert_eq!(
      problems.iter().map(|p| p.pointer.as_str()).collect::<Vec<_>>(),
      vec![
        "/interactions/0/plugins/0/configuration",
        "/interactions/1/plugins/0/configuration"
      ]
    );
    assert!(problems[0].message.contains("has no 'sha256:"), "{problems:?}");

    let mut changed = recorded(&configuration);
    changed
      .plugin_configurations
      .as_mut()
      .unwrap()
      .insert(digest(&configuration), json!({ "k": "other" }));
    let problems = restore(&mut changed).unwrap_err();
    assert!(
      problems[0].message.contains("not what its digest says"),
      "{problems:?}"
    );
  }
}
