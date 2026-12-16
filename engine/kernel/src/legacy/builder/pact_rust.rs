//! What pact_consumer's builders make of a plugin's answer, where `pact_ffi` and pact-jvm make something else
//! (staged plan S6.1a6c, ADR 0131): `interaction_contents` with `library: pact-rust`.
//!
//! Ported from pact-reference at e441f98c (pact_consumer 1.4.11): `RequestBuilder::contents` and
//! `ResponseBuilder::contents`, `InteractionBuilder::plugin_config` and `pact_plugin_config`,
//! `MessageInteractionBuilder::contents_from`, `build` and `plugin_config`,
//! `SyncMessageInteractionBuilder::contents_from`, `add_plugin_config`, `build` and `plugin_config`, and each
//! builder's `setup_core_matcher`, with `pact_models`' `json_deep_merge`.

use super::plugin::Configured;
use super::{Building, CONTENT_TYPE, Part};
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::http_parts::HttpPart;
use pact_models::json_utils::json_deep_merge;
use pact_models::matchingrules::MatchingRules;
use pact_models::pact::Pact;
use pact_models::v4::message_parts::MessageContents;
use pact_models::v4::pact::V4Pact;
use serde_json::{Value, json};
use std::collections::HashMap;

type Configuration = HashMap<String, Value>;

/// A plugin's configuration, as the driver's `PluginConfiguration` holds it: the interaction's and the pact's.
#[derive(Default)]
pub(super) struct Configurations {
  pub interaction: Configuration,
  pub pact: Configuration,
}

/// Set up `configured`, the answer of `plugin`, at `version`, which configured the interaction as `top`
/// when the answer gave a configuration of its own.
#[allow(clippy::too_many_arguments)]
pub(super) fn set_up(
  built: &mut Building,
  used: &mut V4Pact,
  part: Part,
  header: bool,
  content_type: &ContentType,
  (plugin, version): (&str, &str),
  configured: Vec<Configured>,
  top: Option<Configurations>,
) {
  match built {
    Building::Http(http) => {
      let name = match part {
        Part::Request => "request",
        Part::Response => "response",
      };
      // The contents that name the part, else the contents that name none.
      let chosen = configured
        .iter()
        .position(|contents| contents.part == name)
        .or_else(|| configured.iter().position(|contents| contents.part.is_empty()));
      let mut entry = None;
      if let Some(index) = chosen {
        let contents = configured.into_iter().nth(index).expect("it was found");
        if contents.configured {
          entry = Some(Configurations {
            interaction: Configuration::from([(name.to_string(), json!(contents.interaction))]),
            pact: contents.pact.clone(),
          });
        }
        match part {
          Part::Request => http_part(&mut http.request, header, content_type, contents),
          Part::Response => http_part(&mut http.response, header, content_type, contents),
        }
      }
      let Some(entry) = with_top(entry, top) else {
        return;
      };
      // The interaction builder merges the request's configuration and the response's.
      let merged = http.plugin_config.entry(plugin.to_string()).or_default();
      for (name, value) in entry.interaction {
        match merged.get_mut(&name) {
          Some(current) => *current = json_deep_merge(current, &value),
          None => {
            merged.insert(name, value);
          }
        }
      }
      // Added to the pact only for a plugin it already names, which `using_plugin` did.
      if used.plugin_data.iter().any(|data| data.name == plugin) {
        let _ = used.add_plugin(plugin, version, Some(entry.pact));
      }
    }
    Building::Asynchronous(message) => {
      let mut entry = None;
      let mut interaction = Configuration::new();
      if let Some(first) = configured.first() {
        message.contents = contents(first, false, None);
        interaction = first.interaction.clone();
        if first.configured {
          entry = Some(Configurations {
            interaction: first.interaction.clone(),
            pact: first.pact.clone(),
          });
        }
      }
      // The message records the configuration of the contents it took, and the pact the plugin's.
      message.plugin_config.insert(plugin.to_string(), interaction);
      let pact = with_top(entry, top).map(|entry| entry.pact).unwrap_or_default();
      let _ = used.add_plugin(plugin, version, Some(pact));
    }
    Building::Synchronous(message) => {
      let mut interaction = Configuration::new();
      if let Some(request) = configured.iter().find(|contents| contents.part == "request") {
        message.request = contents(request, true, None);
        interaction = request.interaction.clone();
      }
      // Each response takes the request's generators, as pact_consumer's `build` gives them.
      let generators = message.request.generators.clone();
      let responses = configured.iter().filter(|contents| contents.part == "response");
      message
        .response
        .extend(responses.map(|response| contents(response, true, Some(&generators))));
      message.plugin_config.insert(plugin.to_string(), interaction);
      let pact = top.map(|top| top.pact).unwrap_or_default();
      let _ = used.add_plugin(plugin, version, Some(pact));
    }
  }
}

/// A part's configuration, with the answer's own: its pact configuration when the part has one, else all
/// of it.
fn with_top(entry: Option<Configurations>, top: Option<Configurations>) -> Option<Configurations> {
  match (entry, top) {
    (Some(mut entry), Some(top)) => {
      entry.pact.extend(top.pact);
      Some(entry)
    }
    (entry, None) => entry,
    (None, top) => top,
  }
}

/// The body, its rules and its generators, and the type the test named as its `Content-Type`.
fn http_part<P: HttpPart>(http: &mut P, header: bool, content_type: &ContentType, configured: Configured) {
  *http.body_mut() = configured.body;
  if header && !http.has_header(CONTENT_TYPE) {
    http
      .headers_mut()
      .insert("content-type".to_string(), vec![content_type.to_string()]);
  }
  if let Some(rules) = configured.rules {
    http.matching_rules_mut().add_rules("body", rules);
  }
  if let Some(generators) = configured.generators {
    http.generators_mut().add_generators(generators);
  }
}

/// A message's contents as its builder's `build` writes them: the body's rules, the metadata's too when
/// `metadata_rules`, and the generators, else `generators`.
fn contents(
  configured: &Configured,
  metadata_rules: bool,
  generators: Option<&pact_models::generators::Generators>,
) -> MessageContents {
  let mut matching_rules = MatchingRules::default();
  matching_rules
    .add_category("body")
    .add_rules(configured.rules.clone().unwrap_or_default());
  if metadata_rules {
    matching_rules
      .add_category("metadata")
      .add_rules(configured.metadata_rules.clone().unwrap_or_default());
  }
  MessageContents {
    contents: configured.body.clone(),
    metadata: configured.metadata.clone(),
    matching_rules,
    generators: match generators {
      Some(generators) => generators.clone(),
      None => configured.generators.clone().unwrap_or_default(),
    },
  }
}

/// Contents of a type no plugin claims, as each builder's `setup_core_matcher` sets them up. An HTTP part's
/// are the FFI's: text, or an object's `contents`, is the body. A message's `contents`, written as JSON, is
/// its body, and nothing else of it is kept. A synchronous message's `request` is its request's body, and
/// its `response`, or each element of it, a response's.
pub(super) fn core(
  built: &mut Building,
  part: Part,
  content_type: &ContentType,
  definition: &Value,
) -> Result<(), String> {
  match built {
    Building::Http(_) => super::plugin::core(built, part, content_type, definition),
    Building::Asynchronous(message) => {
      message.contents = MessageContents {
        contents: match definition.get("contents") {
          Some(contents) => {
            OptionalBody::Present(contents.to_string().into(), Some(content_type.clone()), None)
          }
          None => OptionalBody::Missing,
        },
        ..MessageContents::default()
      };
      Ok(())
    }
    Building::Synchronous(message) => {
      let body = |value: &Value| {
        let mut body = OptionalBody::from(value);
        body.set_content_type(content_type);
        MessageContents {
          contents: body,
          ..MessageContents::default()
        }
      };
      if let Some(request) = definition.get("request") {
        message.request = body(request);
      }
      match definition.get("response") {
        Some(Value::Array(responses)) => message.response.extend(responses.iter().map(body)),
        Some(response) => message.response.push(body(response)),
        None => {}
      }
      Ok(())
    }
  }
}
