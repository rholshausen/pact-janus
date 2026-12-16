//! The calls a consumer library makes to have a pact plugin configure an interaction (staged plan S5.2f2,
//! ADR 0115 decision 9), `using_plugin` and `interaction_contents`, and what
//! `create_mock_server_for_transport` does to one (S5.2f3, ADR 0117 decision 6).
//!
//! Ported from `pact_ffi` 0.5.6's `src/plugins/mod.rs` (`pactffi_using_plugin`,
//! `pactffi_interaction_contents`, `setup_contents`, `setup_sync_message_contents`, `setup_core_matcher`)
//! and pact-plugin-driver 1.2.7's `ContentMatcher::build_interaction_contents`, which makes a plugin's rules
//! and generators. The plugin is asked through its bridge's `configure-contents`. Three things differ. A
//! content type is a plugin's when one this interaction uses claims it, where the FFI asks every plugin the
//! process has loaded. A plugin's claim comes before the core's (ADR 0116 decision 3). And a pact's
//! configuration is merged over this interaction alone (ADR 0115 decision 4).

use super::{Building, CONTENT_TYPE, Part, pact_jvm, pact_rust};
use crate::legacy::plugins::Bridges;
use crate::plan::{ActionApplier, NodeResult, RuntimeValue};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::{ContentType, ContentTypeHint};
use pact_models::generators::{Generator, GeneratorCategory, Generators};
use pact_models::http_parts::HttpPart;
use pact_models::json_utils::body_from_json;
use pact_models::matchingrules::{Category, MatchingRule, MatchingRuleCategory, RuleList, RuleLogic};
use pact_models::pact::Pact;
use pact_models::path_exp::DocPath;
use pact_models::v4::message_parts::MessageContents;
use pact_models::v4::pact::V4Pact;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// What the plugins a session has loaded can be asked while an interaction is built.
pub struct Plugins<'a> {
  pub bridges: &'a Bridges,
  /// What runs a bridge's actions; `None` where nothing can be asked.
  pub actions: Option<&'a dyn ActionApplier>,
  /// The session's consumer and provider, which a plugin's transport is told (ADR 0117 decision 10).
  pub consumer: &'a str,
  pub provider: &'a str,
}

/// The plugins `pact`'s `using_plugin` steps name, with any version each names, in order, for a session to
/// load before the steps are applied. A step that cannot be read is left for [`super::interaction`] to report.
pub fn wanted(pact: &Value) -> Vec<(String, Option<String>)> {
  pact
    .get("steps")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter(|step| step.get("call").and_then(Value::as_str) == Some("using_plugin"))
    .filter_map(|step| {
      let text = |name: &str| step.get(name).and_then(Value::as_str).map(str::to_string);
      Some((text("plugin")?, text("version")))
    })
    .collect()
}

/// `pactffi_using_plugin`: the interaction's pact names the plugin, at the version that was loaded.
pub(super) fn using(used: &mut V4Pact, name: &str, plugins: &Plugins<'_>) -> Result<(), String> {
  let version = plugins
    .bridges
    .version(name)
    .ok_or_else(|| format!("the pact plugin '{name}' has no bridge in this session"))?;
  used
    .add_plugin(name, version, None)
    .map_err(|err| format!("Could not add plugin to pact - {err}"))
}

/// What `pactffi_create_mock_server_for_transport` does to an interaction of its pact: the mock server
/// manager gives it the transport when it has none. The transport is one of its own plugins', as for a
/// content type: for one that nothing provides, the FFI logs an error and starts no mock.
pub(super) fn transport(
  built: &mut Building,
  used: &V4Pact,
  plugins: &Plugins<'_>,
  transport: &str,
) -> Result<(), String> {
  let names: Vec<String> = used.plugin_data().into_iter().map(|data| data.name).collect();
  if !plugins.bridges.provides_transport(&names, transport) {
    return Err(format!(
      "no pact plugin this interaction uses provides a '{transport}' transport"
    ));
  }
  built.transport().get_or_insert_with(|| transport.to_string());
  Ok(())
}

/// Whose set-up `interaction_contents` asks for (ADR 0118 decision 1).
#[derive(Clone, Copy, PartialEq)]
pub enum Library {
  Ffi,
  /// [`pact_jvm`]'s.
  PactJvm,
  /// [`pact_rust`]'s: pact_consumer's.
  PactRust,
}

/// What an `interaction_contents` step asks for.
pub(super) struct Asked {
  pub part: Part,
  pub content_type: String,
  /// What the test wrote, JSON text.
  pub contents: String,
  pub library: Library,
  /// Whether an HTTP part with no `Content-Type` is given one.
  pub header: bool,
}

/// `pactffi_interaction_contents`: `asked`'s contents set up as its part's, or as pact-jvm sets them up.
pub(super) fn contents(
  built: &mut Building,
  used: &mut V4Pact,
  plugins: &Plugins<'_>,
  asked: &Asked,
) -> Result<(), String> {
  let part = asked.part;
  let content_type = ContentType::parse(asked.content_type.as_str())
    .map_err(|err| format!("'{}' is not a valid content type - {err}", asked.content_type))?;
  let definition: Value =
    serde_json::from_str(&asked.contents).map_err(|err| format!("Contents is not a valid JSON - {err}"))?;
  let names: Vec<String> = used.plugin_data().into_iter().map(|data| data.name).collect();
  let Some((plugin, action)) = plugins.bridges.configures(&names, &content_type.to_string()) else {
    return match asked.library {
      Library::PactJvm => {
        pact_jvm::core(built, part, &asked.content_type, &content_type, &definition);
        Ok(())
      }
      Library::PactRust => pact_rust::core(built, part, &content_type, &definition),
      Library::Ffi => core(built, part, &content_type, &definition),
    };
  };
  let action = action.ok_or_else(|| {
    format!(
      "the bridge for the pact plugin '{plugin}' cannot configure an interaction: a janus-plugin-bridge \
       from before staged plan S5.2f2"
    )
  })?;
  if !definition.is_object() {
    return Err(format!("{definition} is not a valid value for contents"));
  }
  let applied = plugins.actions.and_then(|actions| {
    actions.apply(
      action,
      &[
        RuntimeValue::from_json(&definition),
        RuntimeValue::from_json(&json!({ "content-type": content_type.to_string() })),
      ],
      None,
    )
  });
  let answer = match applied {
    Some(NodeResult::Value(answer)) => answer.to_json(),
    Some(NodeResult::Error { message, .. }) => {
      return Err(format!("Failed to call out to plugin - {message}"));
    }
    _ => {
      return Err(format!(
        "'{action}' did not answer with an interaction's contents"
      ));
    }
  };
  let configured = answer
    .get("contents")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .map(Configured::read)
    .collect::<anyhow::Result<Vec<_>>>()
    .map_err(|err| format!("Failed to call out to plugin - {err}"))?;
  let version = plugins.bridges.version(plugin).unwrap_or_default();
  if asked.library == Library::PactJvm {
    let pact = answer
      .get("plugin-configuration")
      .map(|configuration| members(configuration, "pact"))
      .unwrap_or_default();
    pact_jvm::set_up(
      built,
      used,
      part,
      asked.header,
      (plugin, version),
      configured,
      pact,
    );
    return Ok(());
  }
  if asked.library == Library::PactRust {
    let top = answer
      .get("plugin-configuration")
      .map(|configuration| pact_rust::Configurations {
        interaction: members(configuration, "interaction"),
        pact: members(configuration, "pact"),
      });
    pact_rust::set_up(
      built,
      used,
      part,
      asked.header,
      &content_type,
      (plugin, version),
      configured,
      top,
    );
    return Ok(());
  }
  set_up(built, part, asked.header, &content_type, plugin, configured);
  if let Some(configuration) = answer.get("plugin-configuration") {
    used
      .add_plugin(plugin, version, Some(members(configuration, "pact")))
      .map_err(|err| format!("Failed to add plugin configuration to pact - {err}"))?;
  }
  Ok(())
}

/// One of the contents a plugin set up, as the driver's `InteractionContents` holds it, but for its
/// markup, which a contract does not record.
pub(super) struct Configured {
  pub part: String,
  pub body: OptionalBody,
  /// The type the plugin gave the body, empty or not, as it wrote it.
  pub content_type: Option<String>,
  pub rules: Option<MatchingRuleCategory>,
  pub metadata_rules: Option<MatchingRuleCategory>,
  pub generators: Option<Generators>,
  pub metadata: HashMap<String, Value>,
  pub interaction: HashMap<String, Value>,
  pub pact: HashMap<String, Value>,
  /// Whether the plugin gave a configuration, whether or not it holds any.
  pub described: bool,
  /// Whether the plugin gave any configuration, for the interaction or for the pact.
  pub configured: bool,
}

impl Configured {
  fn read(contents: &Value) -> anyhow::Result<Configured> {
    let body = match contents.get("contents") {
      None => OptionalBody::Missing,
      Some(body) => {
        let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
        let octets = BASE64.decode(text("content"))?;
        if octets.is_empty() {
          OptionalBody::Empty
        } else {
          let hint = match text("hint") {
            "text" => ContentTypeHint::TEXT,
            "binary" => ContentTypeHint::BINARY,
            _ => ContentTypeHint::DEFAULT,
          };
          OptionalBody::Present(
            octets.into(),
            ContentType::parse(text("content-type")).ok(),
            Some(hint),
          )
        }
      }
    };
    let mut categories = HashMap::new();
    for (member, category) in [
      ("generators", GeneratorCategory::BODY),
      ("metadata-generators", GeneratorCategory::METADATA),
    ] {
      if let Some(generators) = contents.get(member).and_then(Value::as_object) {
        categories.insert(category, read_generators(generators)?);
      }
    }
    let content_type = contents
      .pointer("/contents/content-type")
      .and_then(Value::as_str)
      .filter(|named| !named.is_empty())
      .map(str::to_string);
    let described = contents.get("plugin-configuration");
    let configuration = described.cloned().unwrap_or_else(|| json!({}));
    let interaction = members(&configuration, "interaction");
    let pact = members(&configuration, "pact");
    Ok(Configured {
      part: contents
        .get("part")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string(),
      body,
      content_type,
      rules: read_rules(contents.get("rules"))?,
      metadata_rules: read_rules(contents.get("metadata-rules"))?,
      generators: (!categories.is_empty()).then_some(Generators { categories }),
      metadata: members(contents, "metadata"),
      configured: !interaction.is_empty() || !pact.is_empty(),
      described: described.is_some(),
      interaction,
      pact,
    })
  }

  pub(super) fn message(&self) -> MessageContents {
    let mut contents = MessageContents {
      contents: self.body.clone(),
      metadata: self.metadata.clone(),
      ..MessageContents::default()
    };
    if let Some(rules) = &self.rules {
      contents.matching_rules.add_rules("body", rules.clone());
    }
    if let Some(rules) = &self.metadata_rules {
      contents.matching_rules.add_rules("metadata", rules.clone());
    }
    if let Some(generators) = &self.generators {
      contents.generators.add_generators(generators.clone());
    }
    contents
  }
}

fn members(value: &Value, name: &str) -> HashMap<String, Value> {
  value
    .get(name)
    .and_then(Value::as_object)
    .map(|members| members.clone().into_iter().collect())
    .unwrap_or_default()
}

/// A rule or generator as the plugin gave it: its type, and its values.
fn kind(given: &Value) -> (&str, Value) {
  (
    given.get("type").and_then(Value::as_str).unwrap_or_default(),
    given.get("values").cloned().unwrap_or_default(),
  )
}

/// Rules by path, each path's all required, as the driver makes them. It names every category `body`, and
/// what they are added to decides where they go.
fn read_rules(rules: Option<&Value>) -> anyhow::Result<Option<MatchingRuleCategory>> {
  let Some(by_path) = rules.and_then(Value::as_object) else {
    return Ok(None);
  };
  let mut category = MatchingRuleCategory::empty(Category::BODY);
  for (path, given) in by_path {
    let rules = given
      .as_array()
      .into_iter()
      .flatten()
      .map(|rule| {
        let (name, values) = kind(rule);
        MatchingRule::create(name, &values)
      })
      .collect::<anyhow::Result<Vec<_>>>()?;
    category.rules.insert(
      DocPath::new(path)?,
      RuleList {
        rules,
        rule_logic: RuleLogic::And,
        cascaded: false,
      },
    );
  }
  Ok(Some(category))
}

fn read_generators(by_path: &Map<String, Value>) -> anyhow::Result<HashMap<DocPath, Generator>> {
  by_path
    .iter()
    .map(|(path, given)| {
      let (name, values) = kind(given);
      Ok((DocPath::new(path)?, Generator::create(name, &values)?))
    })
    .collect()
}

/// What `pactffi_interaction_contents` does with a plugin's answer, for each kind of interaction.
fn set_up(
  built: &mut Building,
  part: Part,
  header: bool,
  content_type: &ContentType,
  plugin: &str,
  configured: Vec<Configured>,
) {
  match built {
    Building::Http(http) => {
      let Some(first) = configured.into_iter().next() else {
        return;
      };
      if first.configured {
        http
          .plugin_config
          .insert(plugin.to_string(), first.interaction.clone());
      }
      match part {
        Part::Request => set_up_http(&mut http.request, header, content_type, first),
        Part::Response => set_up_http(&mut http.response, header, content_type, first),
      }
    }
    Building::Asynchronous(message) => {
      let Some(first) = configured.into_iter().next() else {
        return;
      };
      if first.configured {
        message
          .plugin_config
          .insert(plugin.to_string(), first.interaction.clone());
      }
      // The contents and metadata are the plugin's. Rules and generators add to what is there, and the
      // FFI reads no metadata rules for an asynchronous message.
      let contents = &mut message.contents;
      contents.contents = first.body;
      contents.metadata = first.metadata;
      if let Some(rules) = first.rules {
        contents.matching_rules.add_rules("body", rules);
      }
      if let Some(generators) = first.generators {
        contents.generators.add_generators(generators);
      }
    }
    Building::Synchronous(message) => {
      if let Some(request) = configured.iter().find(|contents| contents.part == "request") {
        let set = request.message();
        message.request.contents = set.contents;
        message.request.metadata = set.metadata;
        message.request.matching_rules.merge(&set.matching_rules);
        message.request.generators.add_generators(set.generators);
        if !request.interaction.is_empty() {
          message
            .plugin_config
            .insert(plugin.to_string(), request.interaction.clone());
        }
      }
      for response in configured.iter().filter(|contents| contents.part == "response") {
        message.response.push(response.message());
        if response.configured {
          message
            .plugin_config
            .insert(plugin.to_string(), response.interaction.clone());
        }
      }
    }
  }
}

fn set_up_http<P: HttpPart>(http: &mut P, header: bool, content_type: &ContentType, configured: Configured) {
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

/// `setup_core_matcher`, for a type no plugin claims: text is the body, and an object's `contents` is.
pub(super) fn core(
  built: &mut Building,
  part: Part,
  content_type: &ContentType,
  definition: &Value,
) -> Result<(), String> {
  let body = match definition {
    Value::String(text) => OptionalBody::Present(text.clone().into(), Some(content_type.clone()), None),
    Value::Object(members) if members.contains_key("contents") => {
      body_from_json(definition, "contents", &None)
    }
    _ => return Ok(()),
  };
  match (built, part) {
    (Building::Http(http), Part::Request) => http.request.body = body,
    (Building::Http(http), Part::Response) => http.response.body = body,
    (Building::Asynchronous(message), _) => message.contents.contents = body,
    (Building::Synchronous(message), Part::Request) => message.request.contents = body,
    (Building::Synchronous(message), Part::Response) => {
      message
        .response
        .first_mut()
        .ok_or_else(|| "the message has no response to set the contents of".to_string())?
        .contents = body
    }
  }
  Ok(())
}
