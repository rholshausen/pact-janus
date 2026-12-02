//! A v1–v4 interaction that needs a pact plugin, verified through the plugin's bridge (staged plan S5.2d,
//! ADR 0110): `janus-plugin-bridge`, a component named `pact-plugin-<name>` whose handshake's
//! `pact-plugin` capability says what the plugin's catalogue holds (component-interfaces spec §9.3.1).
//!
//! The kernel carries a component's capabilities without reading them; this is where the one a bridge
//! declares is read, because a pact plugin is a v1–v4 pact's notion (S1.11). [`Bridges`] is what a run's
//! bridges serve; [`bridged`] decides whether an interaction is verified through them, with each body a
//! plugin's content matcher claims compiled to its bridge's `compare-contents` (ADR 0110 decision 3), or
//! refused by name and why ([`Refused`], decision 5). An interaction carried over a plugin's transport is
//! one send through the transport kind its bridge drives, its verdict read by the bridge's `verdict` action
//! ([`PluginTransport`], ADR 0111). A matching rule or request generator a plugin provides at the field
//! level (a matcher-only plugin's, pact-plugins' `creditcard`) is its bridge's `match-field` or
//! `generate-field` action on the one value it names, as [`bridged`] resolves them (ADR 0113).

use super::compile::PluginBody;
use super::pact::{MessageInteraction, PactInteraction, PactPlugin, PluginGenerate, PluginInteraction};
use crate::component::{Part, Parts, SlotValue};
use crate::contract::{Contract, Interaction, canonical};
use crate::plan::RuntimeValue;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::generators::{Generator, GeneratorCategory, Generators};
use pact_models::matchingrules::{Category, MatchingRule, MatchingRules};
use pact_models::v4::message_parts::MessageContents;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The handshake capability a pact plugin bridge describes its plugin under (component-interfaces spec
/// §9.3.1, ADR 0109 decision 4).
pub const CAPABILITY: &str = "pact-plugin";

/// What each plugin a run has a bridge for serves, by the plugin's name.
#[derive(Debug, Clone, Default)]
pub struct Bridges {
  served: BTreeMap<String, Served>,
}

#[derive(Debug, Clone)]
struct Served {
  component: String,
  /// The version of the plugin that was loaded.
  version: String,
  /// Each content matcher's types, and the action it configures an interaction's contents through, when
  /// its bridge has one (ADR 0115 decision 9).
  configures: Vec<(Vec<String>, Option<String>)>,
  /// Each content matcher: the content types it claims, and the action it is reached through.
  matchers: Vec<(Vec<String>, String)>,
  /// Each content generator, likewise (ADR 0110 decision 7).
  generators: Vec<(Vec<String>, String)>,
  /// Each of the plugin's transport entries: its key, and the kind and verdict action the bridge drives
  /// it as, when it does (ADR 0111 decision 1).
  transports: Vec<(String, Option<(String, String)>)>,
  /// Each field-level matching rule the bridge serves: its catalogue key, and the action (ADR 0113).
  field_matchers: Vec<(String, String)>,
  /// Each field-level generator, likewise.
  field_generators: Vec<(String, String)>,
  /// Each content generator a contract's shape can name, by the generator its catalogue entry names: the
  /// content types it claims, and the generator (ADR 0120 decision 2). Empty from a bridge too old to
  /// contribute generators.
  contributed_content_generators: Vec<(Vec<String>, String)>,
  /// Each field-level generator a contract's shape can name: its catalogue key, and the generator (ADR
  /// 0120 decision 1).
  contributed_field_generators: Vec<(String, String)>,
}

/// The parts and slots of a plugin transport's exchange, as the bridge drives one (ADR 0111 decision 2).
pub const TRANSPORT_REQUEST: &str = "request";
pub const TRANSPORT_RESPONSE: &str = "response";
pub const TRANSPORT_VERDICT: &str = "verdict";
pub const TRANSPORT_PROVIDER_STATE: &str = "provider-state";

/// Whether a component's handshake `capabilities` describe a pact plugin, which makes it a bridge: what
/// it generates is not checked against its node, as the built-in `pact` generators' values are not,
/// because a v1–v4 pact may pair a generator with a rule its values do not meet (ADR 0120 decision 5).
pub fn is_bridge(capabilities: &Value) -> bool {
  capabilities.get(CAPABILITY).is_some()
}

impl Bridges {
  /// The bridges among a run's components: each component's name and handshake capabilities. A component
  /// that declares no `pact-plugin` capability is not one.
  pub fn read<'a>(components: impl IntoIterator<Item = (&'a str, &'a Value)>) -> Bridges {
    let mut served = BTreeMap::new();
    for (component, capabilities) in components {
      let Some(described) = capabilities.get(CAPABILITY) else {
        continue;
      };
      let Some(plugin) = described.get("name").and_then(Value::as_str) else {
        continue;
      };
      let entries = described
        .get("catalogue")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
      let of_type = |kind: &'static str| {
        entries
          .iter()
          .filter(move |entry| entry.get("type").and_then(Value::as_str) == Some(kind))
      };
      let served_by = |entry: &Value| {
        let action = entry.get("action").and_then(Value::as_str)?;
        let patterns = entry
          .get("content-types")
          .and_then(Value::as_array)
          .into_iter()
          .flatten()
          .filter_map(Value::as_str)
          .map(str::to_string)
          .collect();
        Some((patterns, action.to_string()))
      };
      let keyed = |entry: &Value| {
        let key = entry.get("key").and_then(Value::as_str)?;
        let action = entry.get("action").and_then(Value::as_str)?;
        Some((key.to_string(), action.to_string()))
      };
      let contributed = |entry: &Value| entry.get("generator").and_then(Value::as_str).map(str::to_string);
      let contributed_content_generators = of_type("content-generator")
        .filter_map(|entry| Some((served_by(entry)?.0, contributed(entry)?)))
        .collect();
      let contributed_field_generators = of_type("generator")
        .filter_map(|entry| {
          let key = entry.get("key").and_then(Value::as_str)?;
          Some((key.to_string(), contributed(entry)?))
        })
        .collect();
      let field_matchers = of_type("matcher").filter_map(keyed).collect();
      let field_generators = of_type("generator").filter_map(keyed).collect();
      let matchers = of_type("content-matcher").filter_map(served_by).collect();
      let generators = of_type("content-generator").filter_map(served_by).collect();
      let configures = of_type("content-matcher")
        .filter_map(|entry| {
          let (patterns, _) = served_by(entry)?;
          let action = entry.get("configure").and_then(Value::as_str);
          Some((patterns, action.map(str::to_string)))
        })
        .collect();
      let version = described
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
      let transports = of_type("transport")
        .filter_map(|entry| {
          let key = entry.get("key").and_then(Value::as_str)?;
          let driven = entry
            .get("kind")
            .and_then(Value::as_str)
            .zip(entry.get("action").and_then(Value::as_str))
            .map(|(kind, action)| (kind.to_string(), action.to_string()));
          Some((key.to_string(), driven))
        })
        .collect();
      served.insert(
        plugin.to_string(),
        Served {
          component: component.to_string(),
          version,
          configures,
          matchers,
          generators,
          transports,
          field_matchers,
          field_generators,
          contributed_content_generators,
          contributed_field_generators,
        },
      );
    }
    Bridges { served }
  }

  /// The component serving `plugin`, when the run has one.
  pub fn component(&self, plugin: &str) -> Option<&str> {
    self.served.get(plugin).map(|served| served.component.as_str())
  }

  /// The version of `plugin` its bridge loaded.
  pub fn version(&self, plugin: &str) -> Option<&str> {
    self.served.get(plugin).map(|served| served.version.as_str())
  }

  /// Whether one of `plugins`' bridges describes a transport of this name.
  pub fn provides_transport(&self, plugins: &[String], transport: &str) -> bool {
    plugins
      .iter()
      .filter_map(|plugin| self.served.get(plugin))
      .any(|served| served.has_transport(transport))
  }

  /// The first of `plugins` whose bridge has a content matcher claiming `content_type`, and the action it
  /// configures an interaction's contents through, `None` when its bridge is too old to have one.
  pub fn configures<'a>(
    &'a self,
    plugins: &'a [String],
    content_type: &str,
  ) -> Option<(&'a str, Option<&'a str>)> {
    plugins.iter().find_map(|plugin| {
      let served = self.served.get(plugin)?;
      served
        .configures
        .iter()
        .find(|(patterns, _)| patterns.iter().any(|pattern| claims(pattern, content_type)))
        .map(|(_, action)| (plugin.as_str(), action.as_deref()))
    })
  }

  /// The first of `plugins` whose bridge has a content matcher claiming `content_type`, and the action
  /// it is reached through.
  fn matcher<'a>(&'a self, plugins: &'a [String], content_type: &str) -> Option<(&'a str, &'a str)> {
    self.find(plugins, content_type, |served| &served.matchers)
  }

  /// Likewise, a content generator (ADR 0110 decision 7).
  fn generator<'a>(&'a self, plugins: &'a [String], content_type: &str) -> Option<(&'a str, &'a str)> {
    self.find(plugins, content_type, |served| &served.generators)
  }

  /// The action of the one field-level matching rule (`matcher`) or generator (`generator`) among
  /// `plugins`' bridges that `name` names, by its catalogue key or a longer form of it, as
  /// pact-plugin-driver resolves a rule's name. `None` when none does, or when more than one does,
  /// which the driver refuses as ambiguous.
  fn field<'a>(&'a self, plugins: &[String], kind: &str, name: &str) -> Option<&'a str> {
    let mut found = plugins.iter().flat_map(|plugin| {
      let served = self.served.get(plugin);
      let entries = match (served, kind) {
        (Some(served), "matcher") => served.field_matchers.as_slice(),
        (Some(served), _) => served.field_generators.as_slice(),
        (None, _) => &[],
      };
      entries
        .iter()
        .filter(move |(key, _)| names(name, plugin, kind, key))
        .map(|(_, action)| action.as_str())
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
  }

  /// The generator a contract's shape names for the field-level generator `name` (ADR 0120 decision 1):
  /// the one of `plugins`' bridges that registers it and contributes it as a generator, when exactly one
  /// does.
  fn contributed_field_generator<'a>(&'a self, plugins: &[String], name: &str) -> Option<&'a str> {
    let mut found = plugins.iter().flat_map(|plugin| {
      self
        .served
        .get(plugin)
        .map(|served| served.contributed_field_generators.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(move |(key, _)| names(name, plugin, "generator", key))
        .map(|(_, generator)| generator.as_str())
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
  }

  fn find<'a>(
    &'a self,
    plugins: &'a [String],
    content_type: &str,
    entries: impl Fn(&'a Served) -> &'a Vec<(Vec<String>, String)>,
  ) -> Option<(&'a str, &'a str)> {
    plugins.iter().find_map(|plugin| {
      let served = self.served.get(plugin)?;
      entries(served)
        .iter()
        .find(|(patterns, _)| patterns.iter().any(|pattern| claims(pattern, content_type)))
        .map(|(_, action)| (plugin.as_str(), action.as_str()))
    })
  }
}

/// Whether a content-type pattern a plugin registered claims `media_type`, as pact-plugin-driver decides
/// it: a regular expression, anchored at both ends, over the type and subtype with any suffix,
/// parameters stripped (component-interfaces spec §9.3.1).
pub fn claims(pattern: &str, media_type: &str) -> bool {
  let Ok(content_type) = ContentType::parse(media_type) else {
    return false;
  };
  let base = match &content_type.suffix {
    Some(suffix) => format!("{}/{}+{}", content_type.main_type, content_type.sub_type, suffix),
    None => format!("{}/{}", content_type.main_type, content_type.sub_type),
  };
  regex::Regex::new(&format!("^(?:{pattern})$")).is_ok_and(|regex| regex.is_match(&base))
}

/// Whether a rule or generator `name`, as a pact writes it, names a plugin's catalogue entry `key` of
/// type `kind`: its key, or the longer forms pact-plugin-driver's `resolve_capability` also accepts,
/// whole components only (pact-plugins' proposal 006 §2).
fn names(name: &str, plugin: &str, kind: &str, key: &str) -> bool {
  name == key || name == format!("{kind}/{key}") || name == format!("plugin/{plugin}/{kind}/{key}")
}

/// The action a field-level rule's name is resolved to (ADR 0113 decision 2): a bridge's `match-field`.
/// A rule of this name in a compiled interaction is one [`bridged`] resolved, compiled to that action
/// on the value it applies to; any other plugin rule stays one the compiler cannot compile.
pub fn is_match_field(name: &str) -> bool {
  name.starts_with("pact-plugin-") && name.ends_with(":match-field")
}

/// Why an interaction that needs a plugin is not verified (ADR 0110 decision 5).
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
  /// No bridge was declared for these plugins.
  NoBridge(Vec<String>),
  /// It is carried over a plugin's transport, which its bridge does not drive.
  Transport { plugin: String, transport: String },
  /// One of its matching rules or request generators is one no bridge for its plugins provides, by
  /// these names (ADR 0113 decision 4).
  Rules(Vec<String>),
  /// Its kind is neither HTTP nor a message.
  Kind,
}

impl Refused {
  /// What stopped it, as a refusal's `details.why` says.
  pub fn why(&self) -> &'static str {
    match self {
      Refused::NoBridge(_) => "no-bridge",
      Refused::Transport { .. } => "transport",
      Refused::Rules(_) => "rules",
      Refused::Kind => "kind",
    }
  }

  /// Why it is refused, for the reader of a run's report.
  pub fn message(&self) -> String {
    match self {
      Refused::NoBridge(plugins) => format!(
        "this interaction needs the pact {} {}, and no bridge for {} was declared: a run declares \
         janus-plugin-bridge for each plugin a pact names when it is told where the bridge is (janus verify \
         looks where JANUS_PLUGIN_BRIDGE names it, then beside the janus executable)",
        if plugins.len() == 1 { "plugin" } else { "plugins" },
        named(plugins),
        if plugins.len() == 1 { "it" } else { "them" },
      ),
      Refused::Transport { plugin, transport } => format!(
        "this interaction is carried over the pact plugin '{plugin}''s '{transport}' transport, which its \
         bridge does not drive: a janus-plugin-bridge from before staged plan S5.2e"
      ),
      Refused::Rules(rules) => format!(
        "this interaction has a matching rule or generator ({}) that none of the pact plugins it needs \
         provides: a plugin registers one as a field-level matcher or generator, which only a plugin of \
         interface version 2 can",
        named(rules)
      ),
      Refused::Kind => "this interaction needs a pact plugin, and is neither an HTTP interaction nor a \
                        message"
        .to_string(),
    }
  }
}

/// Plugin names as a sentence lists them, each quoted.
pub(super) fn named(plugins: &[String]) -> String {
  plugins
    .iter()
    .map(|plugin| format!("'{plugin}'"))
    .collect::<Vec<_>>()
    .join(", ")
}

/// How an interaction that needs a plugin is verified through the run's bridges.
#[derive(Clone)]
pub enum Bridged {
  /// Its HTTP or message interaction, each body a plugin's content matcher claims compiled to its bridge's
  /// action (ADR 0110).
  Interaction(PactInteraction),
  /// Carried over a plugin's transport: one send through the kind the bridge drives (ADR 0111).
  Transport(PluginTransport),
}

/// An interaction carried over a plugin's transport, as its bridge drives it (ADR 0111): the kind, the
/// action that reads the verdict, and what the plugin builds the exchange from.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginTransport {
  /// The transport kind the bridge contributes for it (`grpc`).
  pub kind: String,
  /// The bridge's `verdict` action.
  pub action: String,
  /// The v4 pact holding the interaction alone, with the pact's metadata.
  pub pact: Value,
  /// The interaction's key in it.
  pub key: String,
}

impl PluginTransport {
  /// The parts the send starts with (ADR 0111 decision 2): `pact` and `key` in the request part. Its
  /// `provider-state` slot is written when the exchange's states have been set up.
  pub fn request(&self) -> Parts {
    let slot = |content: Value| SlotValue {
      content,
      encoded: None,
      content_type: None,
    };
    let mut request = Part::new();
    request.insert("pact".to_string(), slot(self.pact.clone()));
    request.insert("key".to_string(), slot(json!(self.key)));
    Parts::from([(TRANSPORT_REQUEST.to_string(), request)])
  }
}

/// `interaction` with the plugins it needs settled by the bridges a run has (ADR 0116): the ones the pact
/// says it needs, and each the pact names whose bridge claims one of its bodies' types or its transport.
/// One that needs none is the plain interaction. One that says it needs none, where a plugin the pact names
/// has no bridge to ask, needs that plugin unless no plugin is likely to own it, and [`bridged`] then
/// refuses it by name. Every caller of [`bridged`] settles first, so a run, an explanation and a
/// conversion agree.
pub fn settle(interaction: &PactInteraction, bridges: &Bridges) -> PactInteraction {
  let PactInteraction::NeedsPlugins(needs) = interaction else {
    return interaction.clone();
  };
  let stated = !needs.plugins.is_empty();
  let mut plugins = needs.plugins.clone();
  plugins.extend(
    needs
      .named
      .iter()
      .filter(|plugin| {
        bridges
          .served
          .get(*plugin)
          .is_some_and(|served| served.claims(needs))
      })
      .cloned(),
  );
  if plugins.is_empty() && !unlikely_a_plugins(needs) {
    plugins.extend(
      needs
        .named
        .iter()
        .filter(|plugin| !bridges.served.contains_key(*plugin))
        .cloned(),
    );
  }
  plugins.sort();
  plugins.dedup();
  match (&needs.inner, stated || !plugins.is_empty()) {
    (Some(inner), false) => (**inner).clone(),
    _ => PactInteraction::NeedsPlugins(PluginInteraction {
      plugins,
      ..needs.clone()
    }),
  }
}

impl Served {
  fn has_transport(&self, name: &str) -> bool {
    self
      .transports
      .iter()
      .any(|(key, _)| key.eq_ignore_ascii_case(name))
  }

  /// Whether one of `needs`' bodies, or its transport, is this plugin's.
  fn claims(&self, needs: &PluginInteraction) -> bool {
    needs
      .transport
      .as_ref()
      .is_some_and(|transport| self.has_transport(transport))
      || body_types(needs).iter().any(|content_type| {
        self
          .matchers
          .iter()
          .chain(&self.generators)
          .any(|(patterns, _)| patterns.iter().any(|pattern| claims(pattern, content_type)))
      })
  }
}

/// The type of each body an interaction has, whichever part it is in.
fn body_types(needs: &PluginInteraction) -> Vec<String> {
  let message = |contents: &Option<MessageContents>| {
    contents
      .as_ref()
      .filter(|contents| contents.contents.is_present())
      .and_then(MessageContents::message_content_type)
  };
  let types = match needs.inner.as_deref() {
    Some(PactInteraction::Http(http)) => vec![
      http
        .request
        .body
        .is_present()
        .then(|| super::pact::part_content_type(&http.request)),
      http
        .response
        .body
        .is_present()
        .then(|| super::pact::part_content_type(&http.response)),
    ],
    Some(PactInteraction::Message(found)) => vec![message(&found.sent), message(&found.expected)],
    _ => Vec::new(),
  };
  types
    .into_iter()
    .flatten()
    .map(|content_type| content_type.to_string())
    .collect()
}

/// Whether no plugin is likely to own what a verifier compares of `needs`, so it can be verified with a
/// plugin's bridge missing (ADR 0116 decision 2): a body every verifier reads itself, or none, carried as
/// every verifier carries one.
fn unlikely_a_plugins(needs: &PluginInteraction) -> bool {
  let carried = needs
    .transport
    .as_deref()
    .is_none_or(|transport| ["http", "https", "message"].contains(&transport));
  let compared = match needs.inner.as_deref() {
    Some(PactInteraction::Http(http)) => http
      .response
      .body
      .is_present()
      .then(|| super::pact::part_content_type(&http.response)),
    Some(PactInteraction::Message(message)) => message
      .expected
      .as_ref()
      .filter(|contents| contents.contents.is_present())
      .and_then(MessageContents::message_content_type),
    _ => None,
  };
  carried
    && compared.is_none_or(|content_type| {
      let base = format!("{}/{}", content_type.main_type, content_type.sub_type);
      content_type.is_json()
        || content_type.is_xml()
        || content_type.main_type == "multipart"
        || base == "application/x-www-form-urlencoded"
        || base == "text/plain"
    })
}

/// `needs`, [`settle`]d, as it is verified through the run's bridges: carried over a plugin's transport its bridge drives,
/// or its HTTP or message interaction, with the body a plugin's content matcher claims compiled to its
/// bridge's action; or why it cannot be.
pub fn bridged(
  needs: &PluginInteraction,
  bridges: &Bridges,
  pact_plugins: &[PactPlugin],
) -> Result<Bridged, Refused> {
  let missing: Vec<String> = needs
    .plugins
    .iter()
    .filter(|plugin| !bridges.served.contains_key(*plugin))
    .cloned()
    .collect();
  if !missing.is_empty() {
    return Err(Refused::NoBridge(missing));
  }
  // Today's verifier verifies an interaction through a plugin's transport when the plugin registered one
  // of the name the interaction gives, and otherwise as it would with none.
  if let Some(transport) = &needs.transport
    && let Some((plugin, driven)) = needs.plugins.iter().find_map(|plugin| {
      bridges.served[plugin]
        .transports
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(transport))
        .map(|(_, driven)| (plugin, driven))
    })
  {
    let refused = || Refused::Transport {
      plugin: plugin.clone(),
      transport: transport.clone(),
    };
    let (kind, action) = driven.as_ref().ok_or_else(refused)?;
    let (pact, key) = *needs.transport_pact.clone().ok_or_else(refused)?;
    return Ok(Bridged::Transport(PluginTransport {
      kind: kind.clone(),
      action: action.clone(),
      pact,
      key,
    }));
  }
  let configured = |plugin: &str, part: Option<&str>| configuration(needs, pact_plugins, plugin, part);
  match needs.inner.as_deref() {
    Some(PactInteraction::Http(http)) => {
      let mut http = http.clone();
      http.plugin_body = plugin_body(
        &http.response.body,
        &http.response.content_type().map(|ct| ct.to_string()),
        &http.response.matching_rules,
        &needs.plugins,
        bridges,
        |plugin| configured(plugin, Some("response")),
      );
      // A body a content matcher compares keeps its rules: they are that plugin's to read.
      let mut unserved = Vec::new();
      resolve_rules(
        &mut http.response.matching_rules,
        "response",
        http.plugin_body.is_some(),
        &needs.plugins,
        bridges,
        &mut unserved,
      );
      http.request_generator = request_generator(&http.request, &needs.plugins, bridges, |plugin| {
        // The driver hands a content generator the interaction's whole configuration for the plugin.
        configured(plugin, None)
      });
      // A body a content generator fills is filled whole, whatever its generators are called (ADR 0116
      // decision 1), so none of them is a field-level generator.
      http.field_generators = field_generators(
        &http.request,
        http.request_generator.is_some(),
        &needs.plugins,
        bridges,
        &mut unserved,
      );
      if !unserved.is_empty() {
        return Err(Refused::Rules(unserved));
      }
      Ok(Bridged::Interaction(PactInteraction::Http(http)))
    }
    Some(PactInteraction::Message(message)) => {
      let mut message: Box<MessageInteraction> = message.clone();
      if let Some(expected) = &message.expected {
        // A synchronous message's response is compared; an asynchronous message is its contents.
        let part = message.synchronous.then_some("response");
        message.plugin_body = plugin_body(
          &expected.contents,
          &expected.message_content_type().map(|ct| ct.to_string()),
          &expected.matching_rules,
          &needs.plugins,
          bridges,
          |plugin| configured(plugin, part),
        );
      }
      let compared_by_plugin = message.plugin_body.is_some();
      if let Some(expected) = message.expected.as_mut() {
        let mut unserved = Vec::new();
        resolve_rules(
          &mut expected.matching_rules,
          super::pact::MESSAGE_PART,
          compared_by_plugin,
          &needs.plugins,
          bridges,
          &mut unserved,
        );
        if !unserved.is_empty() {
          return Err(Refused::Rules(unserved));
        }
      }
      Ok(Bridged::Interaction(PactInteraction::Message(message)))
    }
    _ => Err(Refused::Kind),
  }
}

/// A body as a contract records it when one of `needs`' plugins compares it (ADR 0115 decision 1): its
/// bridge's action, and the argument a contract's operator has as its members. `part` is the one the plugin
/// may keep its configuration by, `None` for an asynchronous message. A request is compared closed, as
/// `pact_matching` compares one, and anything else open.
pub fn recorded_body(
  needs: &PluginInteraction,
  bridges: &Bridges,
  pact_plugins: &[PactPlugin],
  body: &OptionalBody,
  content_type: &str,
  rules: &MatchingRules,
  part: Option<&str>,
) -> Option<PluginBody> {
  let mut recorded = plugin_body(
    body,
    &Some(content_type.to_string()),
    rules,
    &needs.plugins,
    bridges,
    |plugin| configuration(needs, pact_plugins, plugin, part),
  )?;
  recorded.argument["allow-unexpected-keys"] = json!(part != Some("request"));
  Some(recorded)
}

/// The field-level rules of a request part resolved to their bridges' actions, which [`bridged`] leaves
/// alone because a verifier compares no request. A contract's shapes say what a mock compares (ADR 0115
/// decision 6). A rule no bridge serves is left as it is. A body a plugin compares keeps its own rules.
pub fn resolve_request_rules(
  needs: &PluginInteraction,
  bridges: &Bridges,
  rules: &mut MatchingRules,
  compared_by_plugin: bool,
) {
  resolve_rules(
    rules,
    "request",
    compared_by_plugin,
    &needs.plugins,
    bridges,
    &mut Vec::new(),
  );
}

/// Each field-level matching rule in `rules` resolved to the bridge action that applies it (ADR 0113
/// decision 2): a rule `pact_models` reads as `MatchingRule::Plugin` becomes one whose name is the action
/// and whose values are its argument, the rule's own `name` and `values`, the `mismatch-type` today's
/// verifier hands the plugin for the rule's category, and the `root` of the slot it applies in, from
/// which the bridge works out the path a pact writes. A name no bridge serves is added to `unserved`. The
/// `body` category is left as it is when a plugin's content matcher compares the body (`skip_body`).
fn resolve_rules(
  rules: &mut MatchingRules,
  part: &str,
  skip_body: bool,
  plugins: &[String],
  bridges: &Bridges,
  unserved: &mut Vec<String>,
) {
  for (category, by_path) in rules.rules.iter_mut() {
    if skip_body && *category == Category::BODY {
      continue;
    }
    let (mismatch_type, slot) = match category {
      Category::BODY => ("body", Some("body")),
      Category::HEADER => ("header", Some("headers")),
      Category::QUERY => ("query", Some("query")),
      Category::METADATA => ("metadata", Some("metadata")),
      Category::PATH => ("path", None),
      Category::STATUS => ("status", None),
      Category::METHOD => ("method", None),
      _ => ("body", None),
    };
    for list in by_path.rules.values_mut() {
      for rule in list.rules.iter_mut() {
        let MatchingRule::Plugin { name, values } = rule else {
          continue;
        };
        match bridges.field(plugins, "matcher", name) {
          Some(action) => {
            let mut argument = json!({ "rule": name, "values": values, "mismatch-type": mismatch_type });
            if let Some(slot) = slot {
              argument["root"] = json!(format!("$.{}", crate::shape::path::root(part, slot)));
            }
            *rule = MatchingRule::Plugin {
              name: action.to_string(),
              values: argument,
            };
          }
          None if !unserved.contains(name) => unserved.push(name.clone()),
          None => {}
        }
      }
    }
  }
}

/// Each request generator a plugin provides, by name, resolved to the bridge's `generate-field` action
/// (ADR 0113 decision 3). A name no bridge serves is added to `unserved`. The body's are left alone when
/// a content generator fills the body (`filled_whole`).
fn field_generators(
  request: &pact_models::v4::http_parts::HttpRequest,
  filled_whole: bool,
  plugins: &[String],
  bridges: &Bridges,
  unserved: &mut Vec<String>,
) -> BTreeMap<String, String> {
  let mut resolved = BTreeMap::new();
  for category in [
    GeneratorCategory::PATH,
    GeneratorCategory::HEADER,
    GeneratorCategory::QUERY,
    GeneratorCategory::BODY,
  ] {
    if filled_whole && category == GeneratorCategory::BODY {
      continue;
    }
    let Some(generators) = request.generators.categories.get(&category) else {
      continue;
    };
    for generator in generators.values() {
      let Generator::Plugin { name, .. } = generator else {
        continue;
      };
      match bridges.field(plugins, "generator", name) {
        Some(action) => {
          resolved.insert(name.clone(), action.to_string());
        }
        None if !unserved.contains(name) => unserved.push(name.clone()),
        None => {}
      }
    }
  }
  resolved
}

/// The body a plugin compares, when one of `plugins`' bridges claims its content type. A body no bridge
/// claims is compiled as it would be with no plugin, as today's verifier compares a body no plugin's
/// content matcher claims with its own matchers.
fn plugin_body(
  body: &OptionalBody,
  content_type: &Option<String>,
  rules: &MatchingRules,
  plugins: &[String],
  bridges: &Bridges,
  configured: impl Fn(&str) -> Value,
) -> Option<PluginBody> {
  let OptionalBody::Present(bytes, _, _) = body else {
    return None;
  };
  let content_type = content_type.as_ref()?;
  let (plugin, action) = bridges.matcher(plugins, content_type)?;
  let rules = rules
    .rules_for_category("body")
    .map(|category| category.to_v3_json())
    .unwrap_or_else(|| json!({}));
  Some(PluginBody {
    expected: RuntimeValue::Bytes(bytes.to_vec()),
    action: action.to_string(),
    // `pact_models` keeps rules and configuration in hash maps, and a contract records these, so the
    // members are put in name order for the same interaction to be recorded as the same bytes.
    argument: canonical::sorted(&json!({
      "content-type": content_type,
      "expected": { "content": BASE64.encode(bytes), "encoded": "base64" },
      "rules": rules,
      // Every body a verifier compares, `pact_matching` compares with `AllowUnexpectedKeys`.
      "allow-unexpected-keys": true,
      "plugin-configuration": configured(plugin),
    })),
  })
}

/// A request body's generators as one of `plugins`' content generators applies them (ADR 0110 decision
/// 7): when the body has generators and a bridge's content generator claims its type. A body with none
/// is sent as recorded, as today's verifier sends it.
fn request_generator(
  request: &pact_models::v4::http_parts::HttpRequest,
  plugins: &[String],
  bridges: &Bridges,
  configured: impl Fn(&str) -> Value,
) -> Option<PluginGenerate> {
  if !request.body.is_present() {
    return None;
  }
  let generators = super::pact::body_generators(&request.generators)?;
  let content_type = request.content_type()?.to_string();
  let (plugin, action) = bridges.generator(plugins, &content_type)?;
  Some(PluginGenerate {
    action: action.to_string(),
    argument: json!({
      "content-type": content_type,
      "generators": generators,
      "plugin-configuration": configured(plugin),
    }),
  })
}

/// What today's verifier hands `plugin` for an interaction (`pact_matching`'s `plugin_support.rs`): the
/// interaction's configuration for it, its `part` member's when it keeps one by part, and the
/// configuration the pact's metadata records for it (the last entry naming it, as a map by name keeps).
fn configuration(needs: &PluginInteraction, pact: &[PactPlugin], plugin: &str, part: Option<&str>) -> Value {
  let whole = needs.configuration.get(plugin);
  let interaction = match (whole, part) {
    (Some(config), Some(part)) => match config.get(part) {
      Some(Value::Object(by_part)) => Value::Object(by_part.clone()),
      _ => config.clone(),
    },
    (Some(config), None) => config.clone(),
    (None, _) => Value::Object(Map::new()),
  };
  let pact = pact
    .iter()
    .rev()
    .find(|named| named.name == plugin)
    .map(|named| named.configuration.clone())
    .unwrap_or_else(|| Value::Object(Map::new()));
  json!({ "interaction": interaction, "pact": pact })
}

/// A plugin's field-level generator as a contract's shape names it (ADR 0120 decision 1): the generator
/// its bridge contributes, configured with the pact's own form of it, its `type` and `values`, and the
/// `path` a pact writes, which the plugin is handed as today's verifier hands it. `None` when none of
/// `plugins`' bridges contributes it as a generator.
pub fn recorded_field_generator(
  bridges: &Bridges,
  plugins: &[String],
  name: &str,
  values: &Value,
  path: &str,
) -> Option<Value> {
  let generator = bridges.contributed_field_generator(plugins, name)?;
  Some(json!({
    "name": generator,
    "config": {
      "generator": { "type": name, "values": values },
      "path": path,
    },
  }))
}

/// A plugin body's generators as the content generator a contract's shape names on the body (ADR 0120
/// decision 2): the generator its bridge contributes for the body's type, configured with what its
/// `generate-content` action is given but the test context, which a run supplies. The plugin
/// configuration is the interaction's whole one, as the driver hands a content generator, with the pact's
/// half, which [`super::recorded`] takes out as the interaction is written. `None` when the body has no
/// generators, or no bridge contributes a content generator claiming its type.
pub fn recorded_content_generator(
  needs: &PluginInteraction,
  bridges: &Bridges,
  pact_plugins: &[PactPlugin],
  content_type: &str,
  generators: &Generators,
) -> Option<Value> {
  let generators = super::pact::body_generators(generators)?;
  let (plugin, generator) = needs.plugins.iter().find_map(|plugin| {
    let served = bridges.served.get(plugin)?;
    served
      .contributed_content_generators
      .iter()
      .find(|(patterns, _)| patterns.iter().any(|pattern| claims(pattern, content_type)))
      .map(|(_, generator)| (plugin.as_str(), generator.as_str()))
  })?;
  Some(json!({
    "name": generator,
    "config": {
      "content-type": content_type,
      "generators": generators,
      "plugin-configuration": configuration(needs, pact_plugins, plugin, None),
    },
  }))
}

/// The component a plugin's bridge is declared as (ADR 0106 decision 3).
pub fn component_name(plugin: &str) -> String {
  format!("pact-plugin-{plugin}")
}

/// The bridge declarations a run adds for the plugins `pacts` name (ADR 0110 decision 6): one
/// `pact-plugin-<name>` per plugin, with `bridge`'s `source`, `grants` and `limits` and the plugin's name
/// and version appended to the source's `args`, unless `declared` already names the component. A plugin
/// a pact names twice is declared at the highest version named. A plugin whose name makes no component
/// name (component-interfaces spec §2.1) is not declared, and its interactions are refused as having no
/// bridge.
pub fn declarations<'a>(
  pacts: impl IntoIterator<Item = &'a [PactPlugin]>,
  declared: &[&str],
  bridge: &Value,
) -> Vec<Value> {
  let mut wanted: BTreeMap<String, String> = BTreeMap::new();
  for plugin in pacts.into_iter().flatten() {
    if declared.contains(&component_name(&plugin.name).as_str()) {
      continue;
    }
    wanted
      .entry(plugin.name.clone())
      .and_modify(|version| {
        if newer(&plugin.version, version) {
          *version = plugin.version.clone();
        }
      })
      .or_insert_with(|| plugin.version.clone());
  }
  wanted
    .into_iter()
    .filter_map(|(name, version)| declaration(&name, Some(&version), bridge))
    .collect()
}

/// The declaration of one plugin's bridge, `None` for a plugin whose name no component can have. With no
/// version, which only a test may leave out, the bridge loads the newest installed (ADR 0118 decision 7).
pub fn declaration(plugin: &str, version: Option<&str>, bridge: &Value) -> Option<Value> {
  let usable = !plugin.is_empty()
    && plugin
      .chars()
      .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
  if !usable {
    return None;
  }
  let mut source = bridge.get("source").cloned().unwrap_or_else(|| json!({}));
  let mut args: Vec<Value> = source
    .get("args")
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default();
  args.push(json!(plugin));
  args.extend(version.map(|version| json!(version)));
  source["args"] = Value::Array(args);
  let mut declaration = json!({ "name": component_name(plugin), "source": source });
  for member in ["grants", "limits"] {
    if let Some(value) = bridge.get(member) {
      declaration[member] = value.clone();
    }
  }
  Some(declaration)
}

/// The plugins a contract's interactions name (ADR 0115 decision 2), as a run declares their bridges.
pub fn contract_plugins(contract: &Contract) -> Vec<PactPlugin> {
  contract
    .interactions
    .iter()
    .flat_map(|interaction| interaction.plugins.iter().flatten())
    .map(|plugin| PactPlugin {
      name: plugin.name.clone(),
      version: plugin.version.clone(),
      configuration: Value::Null,
    })
    .collect()
}

/// [`declarations`] for one document, a Janus contract or a v1–v4 pact. One that cannot be read declares
/// nothing: whoever reads it next says why.
pub fn document_declarations(document: &Value, declared: &[&str], bridge: &Value) -> Vec<Value> {
  let plugins = match document.get("$format") {
    Some(_) => serde_json::from_value::<Contract>(document.clone())
      .map(|contract| contract_plugins(&contract))
      .unwrap_or_default(),
    None => super::pact::read("document", document)
      .map(|pact| super::pact::pact_plugins(pact.as_ref()))
      .unwrap_or_default(),
  };
  declarations([plugins.as_slice()], declared, bridge)
}

/// Where a contract's interaction over a plugin's transport takes its provider-state values (ADR 0115
/// decision 5), and `None` for any other: the part and slot the exchange's are written to before its send.
/// It is one whose recorded request is what a bridge drives, a pact and its interaction's key.
pub fn contract_transport(interaction: &Interaction, request: &Parts) -> Option<(String, String)> {
  interaction.plugins.as_ref()?;
  let sent = request.get(TRANSPORT_REQUEST)?;
  (sent.contains_key("pact") && sent.contains_key("key")).then(|| {
    (
      TRANSPORT_REQUEST.to_string(),
      TRANSPORT_PROVIDER_STATE.to_string(),
    )
  })
}

/// Whether `candidate` is a later version than `current`, as semantic versions where both are, and as
/// text otherwise.
fn newer(candidate: &str, current: &str) -> bool {
  match (semver::Version::parse(candidate), semver::Version::parse(current)) {
    (Ok(candidate), Ok(current)) => candidate > current,
    _ => candidate > current,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use rstest::rstest;

  fn plugin(name: &str, version: &str) -> PactPlugin {
    PactPlugin {
      name: name.to_string(),
      version: version.to_string(),
      configuration: json!({ "k": name }),
    }
  }

  fn csv_bridge() -> Value {
    json!({
      "pact-plugin": {
        "name": "csv",
        "version": "0.1.0",
        "catalogue": [
          { "type": "content-matcher", "key": "csv", "content-types": ["text/csv", "application/csv"],
            "action": "pact-plugin-csv:compare-contents" },
          { "type": "content-generator", "key": "csv", "content-types": ["text/csv"] }
        ]
      }
    })
  }

  fn protobuf_bridge() -> Value {
    json!({
      "pact-plugin": {
        "name": "protobuf",
        "catalogue": [
          { "type": "content-matcher", "key": "protobuf", "content-types": ["application/protobuf"],
            "action": "pact-plugin-protobuf:compare-contents" },
          { "type": "transport", "key": "grpc" }
        ]
      }
    })
  }

  #[test]
  fn a_run_declares_a_bridge_for_each_plugin_a_pact_names_at_its_highest_version() {
    let one = [
      plugin("protobuf", "0.8.0"),
      plugin("protobuf", "0.6.0"),
      plugin("csv", "0.1.0"),
    ];
    let two = [plugin("protobuf", "0.10.1"), plugin("Bad_Name", "1.0.0")];
    let bridge = json!({
      "source": { "kind": "subprocess", "reference": "/opt/janus-plugin-bridge", "args": ["--quiet"] },
      "grants": { "env": ["PACT_PLUGIN_DIR"] },
      "limits": { "deadline-ms": 30000 }
    });
    let declared = declarations([&one[..], &two[..]], &["pact-plugin-csv"], &bridge);
    assert_eq!(
      declared,
      vec![json!({
        "name": "pact-plugin-protobuf",
        "source": { "kind": "subprocess", "reference": "/opt/janus-plugin-bridge",
                    "args": ["--quiet", "protobuf", "0.10.1"] },
        "grants": { "env": ["PACT_PLUGIN_DIR"] },
        "limits": { "deadline-ms": 30000 }
      })]
    );
  }

  #[test]
  fn a_bridge_is_read_from_its_capability_and_anything_else_is_not_one() {
    let csv = csv_bridge();
    let other = json!({ "batch-apply": {} });
    let bridges = Bridges::read([("pact-plugin-csv", &csv), ("csv", &other)]);
    assert_eq!(bridges.component("csv"), Some("pact-plugin-csv"));
    assert_eq!(bridges.component("protobuf"), None);
    let plugins = vec!["csv".to_string()];
    assert_eq!(
      bridges.matcher(&plugins, "text/csv;charset=utf-8"),
      Some(("csv", "pact-plugin-csv:compare-contents"))
    );
    assert_eq!(bridges.matcher(&plugins, "application/json"), None);
  }

  #[rstest]
  #[case("text/csv", "text/csv;charset=utf-8", true)]
  #[case("application/.*", "application/grpc", true)]
  #[case("application/json", "application/jwt+json", false)]
  #[case("text/csv", "text/csvx", false)]
  fn a_pattern_claims_a_media_type_as_the_driver_decides(
    #[case] pattern: &str,
    #[case] media_type: &str,
    #[case] claimed: bool,
  ) {
    assert_eq!(claims(pattern, media_type), claimed);
  }

  /// A v4 pact with one interaction of `kind`, needing `plugin`.
  fn needs(interaction: Value, plugins: Value) -> (PluginInteraction, Vec<PactPlugin>) {
    let pact = json!({
      "consumer": { "name": "c" }, "provider": { "name": "p" },
      "interactions": [interaction],
      "metadata": { "pactSpecification": { "version": "4.0" }, "plugins": plugins }
    });
    let read = crate::legacy::pact::read("pact", &pact).expect("a pact");
    let pact_plugins = crate::legacy::pact::pact_plugins(read.as_ref());
    match crate::legacy::pact::interactions(read.as_ref()).remove(0) {
      PactInteraction::NeedsPlugins(needs) => (needs, pact_plugins),
      _ => panic!("the interaction needs a plugin"),
    }
  }

  fn csv_interaction() -> Value {
    json!({
      "type": "Synchronous/HTTP", "description": "request for a report",
      "pluginConfiguration": { "csv": { "response": { "csvHeaders": false } } },
      "request": { "method": "GET", "path": "/reports/report001.csv" },
      "response": {
        "status": 200,
        "headers": { "content-type": ["text/csv"] },
        "body": { "content": "Name,100,2000-01-01\n", "contentType": "text/csv;charset=utf-8", "encoded": false },
        "matchingRules": { "body": { "column:2": { "combine": "AND", "matchers": [{ "match": "number" }] } } }
      }
    })
  }

  #[test]
  fn a_bridged_body_compiles_to_the_bridges_action_with_what_the_pact_says_about_it() {
    let (needs, pact_plugins) = needs(
      csv_interaction(),
      json!([{ "name": "csv", "version": "0.1.0", "configuration": { "global": true } }]),
    );
    let csv = csv_bridge();
    let bridges = Bridges::read([("pact-plugin-csv", &csv)]);
    let Ok(Bridged::Interaction(PactInteraction::Http(http))) = bridged(&needs, &bridges, &pact_plugins)
    else {
      panic!("it is verified through the bridge");
    };
    let body = http.plugin_body.expect("the response body is the plugin's");
    assert_eq!(body.action, "pact-plugin-csv:compare-contents");
    assert_eq!(
      body.expected,
      RuntimeValue::Bytes(b"Name,100,2000-01-01\n".to_vec())
    );
    assert_eq!(
      body.argument,
      json!({
        "content-type": "text/csv;charset=utf-8",
        "expected": { "content": BASE64.encode("Name,100,2000-01-01\n"), "encoded": "base64" },
        "rules": { "column:2": { "combine": "AND", "matchers": [{ "match": "number" }] } },
        "allow-unexpected-keys": true,
        "plugin-configuration": { "interaction": { "csvHeaders": false }, "pact": { "global": true } }
      })
    );
  }

  #[test]
  fn what_a_bridge_cannot_verify_is_refused_and_says_why() {
    let (csv_needs, csv_plugins) = needs(
      csv_interaction(),
      json!([{ "name": "csv", "version": "0.1.0", "configuration": {} }]),
    );
    let none = Bridges::default();
    assert_eq!(
      bridged(&csv_needs, &none, &csv_plugins).err(),
      Some(Refused::NoBridge(vec!["csv".to_string()]))
    );

    // A bridge from before S5.2e describes the plugin's transport and does not drive it.

    let mut over_grpc = csv_interaction();
    over_grpc["pluginConfiguration"] = json!({ "protobuf": {} });
    over_grpc["transport"] = json!("grpc");
    let (grpc_needs, grpc_plugins) = needs(
      over_grpc,
      json!([{ "name": "protobuf", "version": "0.8.1", "configuration": {} }]),
    );
    let protobuf = protobuf_bridge();
    let bridges = Bridges::read([("pact-plugin-protobuf", &protobuf)]);
    let refused = bridged(&grpc_needs, &bridges, &grpc_plugins)
      .err()
      .expect("refused");
    assert_eq!(
      refused,
      Refused::Transport {
        plugin: "protobuf".to_string(),
        transport: "grpc".to_string()
      }
    );
    assert_eq!(refused.why(), "transport");
    assert!(refused.message().contains("S5.2e"), "{}", refused.message());
  }

  fn grpc_interaction() -> Value {
    json!({
      "type": "Synchronous/Messages", "description": "calculate rectangle area request",
      "transport": "grpc",
      "pluginConfiguration": { "protobuf": { "descriptorKey": "d1", "service": ".area_calculator.Calculator/calculateOne" } },
      "request": { "contents": { "content": "EgoNAABAQBUAAIBA", "contentType": "application/protobuf;message=.area_calculator.ShapeMessage", "encoded": "base64" } },
      "response": [ { "contents": { "content": "CgQAAEBB", "contentType": "application/protobuf;message=.area_calculator.AreaResponse", "encoded": "base64" } } ]
    })
  }

  #[test]
  fn an_interaction_over_a_driven_plugin_transport_is_one_send_through_its_kind() {
    let (needs, pact_plugins) = needs(
      grpc_interaction(),
      json!([{ "name": "protobuf", "version": "0.8.1", "configuration": { "d1": { "protoFile": "syntax = \"proto3\";" } } }]),
    );
    let mut protobuf = protobuf_bridge();
    protobuf["pact-plugin"]["catalogue"][1] = json!({
      "type": "transport", "key": "grpc", "kind": "grpc", "action": "pact-plugin-protobuf:verdict"
    });
    let bridges = Bridges::read([("pact-plugin-protobuf", &protobuf)]);
    let Ok(Bridged::Transport(transport)) = bridged(&needs, &bridges, &pact_plugins) else {
      panic!("it is driven through the bridge's transport");
    };
    assert_eq!(transport.kind, "grpc");
    assert_eq!(transport.action, "pact-plugin-protobuf:verdict");
    // The pact holding it alone, keyed, with the pact's metadata: what the plugin builds the request from.
    let interactions = transport.pact["interactions"].as_array().expect("interactions");
    assert_eq!(interactions.len(), 1);
    assert_eq!(interactions[0]["key"], json!(transport.key));
    assert_eq!(interactions[0]["description"], "calculate rectangle area request");
    assert_eq!(
      transport.pact["metadata"]["plugins"][0]["configuration"]["d1"]["protoFile"],
      "syntax = \"proto3\";"
    );
    let request = transport.request();
    assert_eq!(request["request"]["key"].content, json!(transport.key));
    assert_eq!(request["request"]["pact"].content, transport.pact);
    assert!(
      !request["request"].contains_key("provider-state"),
      "written once the states are set up"
    );
  }

  #[test]
  fn a_transport_no_plugin_registered_is_verified_as_with_none() {
    let mut over_message = grpc_interaction();
    over_message["transport"] = json!("message");
    let (needs, pact_plugins) = needs(
      over_message,
      json!([{ "name": "protobuf", "version": "0.8.1", "configuration": {} }]),
    );
    let protobuf = protobuf_bridge();
    let bridges = Bridges::read([("pact-plugin-protobuf", &protobuf)]);
    assert!(matches!(
      bridged(&needs, &bridges, &pact_plugins),
      Ok(Bridged::Interaction(PactInteraction::Message(_)))
    ));
  }
}
