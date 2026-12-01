//! What pact-jvm's `PactBuilder` makes of a plugin's answer, where `pact_ffi` makes something else (staged
//! plan S5.2f4, ADR 0118 decision 1): `interaction_contents` with `library: pact-jvm`.
//!
//! Ported from pact-jvm at 1928f2247 (4.7.8) (`PactBuilder.setupContents`, `setupBodyFromPlugin` and
//! `setupMessageContents`, `V4Interaction.addPluginConfiguration`, `V4HttpParts`' `transformConfig`,
//! `deepMerge`, and `MatchingConfig.coreContentMatcher` with each core matcher's `setupBodyFromConfig`), and
//! pact-plugins' JVM driver at d8d4230 (`configureContentMatcherInteraction`).

use super::plugin::Configured;
use super::{Building, CONTENT_TYPE, Part};
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::http_parts::HttpPart;
use pact_models::v4::pact::V4Pact;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

type Configuration = HashMap<String, Value>;

/// Set up `configured`, the answer of `plugin`, at `version`, whose own pact configuration is `pact`.
/// `header` is whether an HTTP part with no `Content-Type` is given one.
#[allow(clippy::too_many_arguments)]
pub(super) fn set_up(
  built: &mut Building,
  used: &mut V4Pact,
  part: Part,
  header: bool,
  (plugin, version): (&str, &str),
  configured: Vec<Configured>,
  pact: Configuration,
) {
  // The driver copies one configuration for each of the contents that has any, and the copies share its
  // maps. So each has what all of them were given, and the pact's has the answer's own too.
  let mut interaction = Configuration::new();
  let mut pact = pact;
  for contents in configured.iter().filter(|contents| contents.described) {
    interaction.extend(contents.interaction.clone());
    pact.extend(contents.pact.clone());
  }
  // An HTTP part takes the first of the contents, and a message every one of them.
  let described = |taken: usize| {
    configured
      .iter()
      .take(taken)
      .filter(|contents| contents.described)
      .count()
  };
  let times = match built {
    Building::Http(_) => described(1),
    _ => described(configured.len()),
  };
  let interaction = match (&*built, part) {
    _ if interaction.is_empty() => interaction,
    (Building::Http(_), Part::Request) => Configuration::from([("request".to_string(), json!(interaction))]),
    (Building::Http(_), Part::Response) => {
      Configuration::from([("response".to_string(), json!(interaction))])
    }
    _ => interaction,
  };
  // Merged once for each of the contents, into itself after the first, which repeats any list in it.
  for _ in 0..times {
    if !interaction.is_empty() {
      merge(
        built.plugin_config().entry(plugin.to_string()).or_default(),
        &interaction,
      );
    }
    if !pact.is_empty() {
      if !used.plugin_data.iter().any(|data| data.name == plugin) {
        // Naming a plugin cannot fail: it adds an entry.
        let _ = pact_models::pact::Pact::add_plugin(used, plugin, version, None);
      }
      if let Some(data) = used.plugin_data.iter_mut().find(|data| data.name == plugin) {
        merge(&mut data.configuration, &pact);
      }
    }
  }

  match built {
    Building::Http(http) => {
      if let Some(first) = configured.into_iter().next() {
        match part {
          Part::Request => http_part(&mut http.request, header, first),
          Part::Response => http_part(&mut http.response, header, first),
        }
      }
    }
    Building::Asynchronous(message) => {
      if let Some(first) = configured.first() {
        message.contents = first.message();
      }
    }
    Building::Synchronous(message) => {
      if let Some(request) = configured.iter().find(|contents| contents.part == "request") {
        message.request = request.message();
      }
      let responses = configured.iter().filter(|contents| contents.part == "response");
      message.response.extend(responses.map(Configured::message));
    }
  }
}

/// The body, its rules and its generators, and the type the plugin answered with as its `Content-Type`.
fn http_part<P: HttpPart>(http: &mut P, header: bool, configured: Configured) {
  if let Some(content_type) = &configured.content_type
    && header
    && !http.has_header(CONTENT_TYPE)
  {
    http
      .headers_mut()
      .insert("content-type".to_string(), vec![spelled(content_type)]);
  }
  *http.body_mut() = configured.body;
  if let Some(rules) = configured.rules {
    http.matching_rules_mut().add_rules("body", rules);
  }
  if let Some(generators) = configured.generators {
    http.generators_mut().add_generators(generators);
  }
}

/// A content type as pact-jvm writes one: the type and each parameter's name in lower case, and the
/// parameters by name, a space before each. Their values are as they were written, which `pact_models`
/// puts in lower case.
fn spelled(content_type: &str) -> String {
  let mut pieces = content_type.split(';').map(str::trim);
  let base = pieces.next().unwrap_or_default().to_ascii_lowercase();
  let parameters: BTreeMap<String, &str> = pieces
    .filter_map(|parameter| parameter.split_once('='))
    .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim()))
    .collect();
  parameters
    .iter()
    .fold(base, |text, (name, value)| format!("{text}; {name}={value}"))
}

/// pact-jvm's `deepMerge`: objects are merged, lists are joined, and any other value replaces what is there.
fn merge(into: &mut Configuration, from: &Configuration) {
  for (name, value) in from {
    match into.get_mut(name) {
      Some(current) => merge_value(current, value),
      None => {
        into.insert(name.clone(), value.clone());
      }
    }
  }
}

fn merge_value(current: &mut Value, value: &Value) {
  match (current, value) {
    (Value::Object(current), Value::Object(value)) => {
      for (name, value) in value {
        match current.get_mut(name) {
          Some(current) => merge_value(current, value),
          None => {
            current.insert(name.clone(), value.clone());
          }
        }
      }
    }
    (Value::Array(current), Value::Array(value)) => current.extend(value.iter().cloned()),
    (current, value) => *current = value.clone(),
  }
}

/// Contents of a type no plugin claims: the definition's `body`, as the core content matcher for `named`,
/// the type as the test wrote it, reads it. With no core matcher, they are the definition itself, as JSON.
/// A synchronous message takes only contents that name their part, which these never do.
pub(super) fn core(
  built: &mut Building,
  part: Part,
  named: &str,
  content_type: &ContentType,
  definition: &Value,
) {
  let body = definition.get("body").unwrap_or(&Value::Null);
  let (text, content_type) = match core_type(named) {
    Some((core, true)) => (body.to_string(), ContentType::parse(core).ok()),
    Some((core, false)) => (
      body.as_str().map_or_else(|| body.to_string(), str::to_string),
      ContentType::parse(core).ok(),
    ),
    None => (definition.to_string(), Some(content_type.clone())),
  };
  let body = if text.is_empty() {
    OptionalBody::Empty
  } else {
    OptionalBody::Present(text.into(), content_type, None)
  };
  match (built, part) {
    (Building::Http(http), Part::Request) => http.request.body = body,
    (Building::Http(http), Part::Response) => http.response.body = body,
    (Building::Asynchronous(message), _) => message.contents.contents = body,
    (Building::Synchronous(_), _) => {}
  }
}

/// The type of the core content matcher for `named`, and whether it reads a body as JSON. pact-jvm matches
/// its patterns against the whole type as the test wrote it, parameters included, in this order.
fn core_type(named: &str) -> Option<(&'static str, bool)> {
  const REGISTRY: &str = "application/vnd.schemaregistry.v1+json";
  const FORM: &str = "application/x-www-form-urlencoded";
  match named {
    REGISTRY => Some((REGISTRY, true)),
    "text/xml" => Some(("application/xml", false)),
    _ if named.starts_with("application/") && named.ends_with("xml") => Some(("application/xml", false)),
    _ if named.contains("json") => Some(("application/json", true)),
    "text/plain" => Some(("text/plain", false)),
    _ if named.starts_with("multipart/") => Some(("multipart/form-data", false)),
    FORM => Some((FORM, false)),
    _ => None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use rstest::rstest;

  #[test]
  fn merging_joins_lists_and_merges_objects() {
    let configuration = |value: Value| -> Configuration { serde_json::from_value(value).unwrap() };
    let mut merged =
      configuration(json!({ "expectations": { "request": { "a": 1 }, "response": [1] }, "service": "x" }));
    merge(
      &mut merged,
      &configuration(
        json!({ "expectations": { "request": { "b": 2 }, "response": [1] }, "service": "y", "new": true }),
      ),
    );
    assert_eq!(
      json!(merged),
      json!({ "expectations": { "request": { "a": 1, "b": 2 }, "response": [1, 1] }, "service": "y", "new": true })
    );
  }

  #[rstest]
  #[case("text/csv", "text/csv")]
  #[case("text/csv;charset=UTF-8", "text/csv; charset=UTF-8")]
  #[case(
    "application/vnd.a+json;v=1;charset=utf-8",
    "application/vnd.a+json; charset=utf-8; v=1"
  )]
  fn a_content_type_is_spelled_as_pact_jvm_spells_it(#[case] named: &str, #[case] expected: &str) {
    assert_eq!(spelled(named), expected);
  }

  #[rstest]
  #[case("application/json", Some(("application/json", true)))]
  #[case("application/hal+json; charset=utf-8", Some(("application/json", true)))]
  #[case("application/soap+xml", Some(("application/xml", false)))]
  #[case("text/plain", Some(("text/plain", false)))]
  #[case("text/plain; charset=utf-8", None)]
  #[case("multipart/mixed", Some(("multipart/form-data", false)))]
  #[case("application/x-www-form-urlencoded", Some(("application/x-www-form-urlencoded", false)))]
  #[case("text/csv", None)]
  fn a_core_type_is_the_one_pact_jvms_patterns_find(
    #[case] named: &str,
    #[case] expected: Option<(&'static str, bool)>,
  ) {
    assert_eq!(core_type(named), expected);
  }
}
