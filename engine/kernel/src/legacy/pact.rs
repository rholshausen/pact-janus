//! v1–v4 pact reading (plan task 3.1), via `pact_models` — the Phase 0.4 reuse decision
//! (`Documentation/prototype/reuse-inventory.md`).
//!
//! `pact_models::pact::load_pact_from_json` takes an already-parsed [`serde_json::Value`], not a
//! file path: no filesystem access, which is what the kernel needs on the WASM path (spike 1.2
//! finding: the engine is a guest with no ambient file system). Converting a v1–v4 pact's
//! matching rules into shapes is task 5.5's job, not this module's — this only proves the
//! document can be read, and (below) hands its HTTP interactions to design 3.5's compiler in the
//! form that compiler already speaks, which is a much smaller step than an upgrade.
//!
//! **Plan task 5.4 is why that distinction matters.** A v1–v4 pact verifies *without* being
//! upgraded: the verification run (`protocol::verification`) reads a pact here, compiles each
//! interaction with design 3.5's compiler, and replays the pact's own recorded request at the
//! provider. Nothing on that path invents a shape, so nothing on it can lose one — which is what
//! "providers upgrade first at no cost" has to mean to be worth claiming. The two extra pieces
//! that path needs live here too, because both are v1–v4-shaped and this module is the kernel's
//! v1–v4 adapter (kernel-boundary-review.md findings 3 and 6): [`request_parts`], the recorded
//! request in the wire vocabulary a transport's `send` consumes, and [`header_captures`], the
//! reply's headers in the single-valued form design 3.5's plans resolve against. A request with
//! generators to apply is kept as a [`RequestTemplate`], so the verification path never holds a
//! `pact_models` type (the module docs of [`crate::legacy`]).

use super::compile::{
  DETECTED_TYPE, LegacyBody, LegacyMessage, LegacyPart, LegacyRequest, LegacyResponse, PluginBody,
  STATED_TYPE,
};
use crate::common::ContentTypes;
use crate::component::{
  ComponentError, Generate, GeneratorComponent, PactGenerators, Part, Parts, SlotValue,
};
use crate::contract::{ContractError, Problem, canonical};
use crate::plan::{ActionApplier, CapturedValues, NodeResult, RuntimeValue};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::{ContentType, detect_content_type_from_string};
use pact_models::generators::form_urlencoded::FormUrlEncodedHandler;
use pact_models::generators::xml::XmlHandler;
use pact_models::generators::{
  ContentTypeHandler, GenerateValue, Generator, GeneratorCategory, GeneratorTestMode, Generators,
  JsonHandler, NoopVariantMatcher, VariantMatcher,
};
use pact_models::http_parts::HttpPart;
use pact_models::matchingrules::{MatchingRule, MatchingRules};
use pact_models::pact::Pact;
use pact_models::path_exp::DocPath;
use pact_models::provider_states::ProviderState;
use pact_models::v4::http_parts::{HttpRequest, HttpResponse};
use pact_models::v4::message_parts::MessageContents;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::panic::RefUnwindSafe;

/// Parse a v1–v4 pact document already read into a [`Value`].
///
/// `source` is a diagnostic label (a file name, a URL, `"inline"`) that `pact_models` echoes back
/// into its own error messages; it is never used for I/O here.
pub fn read(
  source: &str,
  json: &Value,
) -> Result<Box<dyn Pact + Send + Sync + RefUnwindSafe>, ContractError> {
  if !looks_like_a_pact(json) {
    return Err(ContractError::Invalid {
      problems: vec![Problem {
        pointer: String::new(),
        message:
          "not a v1–v4 pact: a pact has consumer and provider objects, and an interactions or messages array"
            .to_string(),
      }],
    });
  }
  pact_models::pact::load_pact_from_json(source, json).map_err(|err| ContractError::Invalid {
    problems: vec![Problem {
      pointer: String::new(),
      message: err.to_string(),
    }],
  })
}

/// Whether a document carries the members the pact specification requires of every pact file.
///
/// `pact_models` is deliberately lenient — it reads `{}` as an empty pact — so identification
/// happens here, before it parses, rather than being delegated to a parser whose tolerance would
/// turn "this is not a pact" into "a pact with nothing in it" (ADR 0011).
pub fn looks_like_a_pact(doc: &Value) -> bool {
  let has = |name: &str| doc.get(name).is_some_and(Value::is_object);
  has("consumer")
    && has("provider")
    && (doc.get("interactions").is_some_and(Value::is_array)
      || doc.get("messages").is_some_and(Value::is_array))
}

/// One HTTP interaction of a v1–v4 pact, in the terms every caller here needs: what it is called,
/// which provider states it declares, and the request/response pair itself.
///
/// `provider_states` is the v3 list even when the pact is v1/v2 — `as_v4_http` below normalises a
/// single `providerState` string into a one-element list with no parameters, so nothing
/// downstream branches on the pact's version to find out what state an interaction needs.
#[derive(Clone)]
pub struct LegacyInteraction {
  pub description: String,
  /// The interaction's id (`_id`): a Pact Broker adds one to every interaction it serves, and a
  /// published result is keyed by it (engine-protocol spec §8.3).
  pub id: Option<String>,
  /// A v4 interaction marked pending: its failure is reported and does not fail the run, as a
  /// pending pact's does.
  pub pending: bool,
  pub provider_states: Vec<ProviderState>,
  pub request: HttpRequest,
  pub response: HttpResponse,
  /// Its response body, when a pact plugin compares it (ADR 0110 decision 3): set by
  /// [`super::plugins::bridged`] for an interaction that needs a plugin, and read by [`interaction_response`].
  pub plugin_body: Option<PluginBody>,
  /// Its request body's generators, when a pact plugin's content generator applies them (ADR 0110
  /// decision 7): set by [`super::plugins::bridged`].
  pub request_generator: Option<PluginGenerate>,
  /// Each request generator a plugin provides at the field level, by name, and the bridge action that
  /// applies it (ADR 0113 decision 3): set by [`super::plugins::bridged`].
  pub field_generators: BTreeMap<String, String>,
}

/// A v4 interaction that needs a pact-plugins plugin (protobuf, gRPC, Avro, CSV…). It is verified
/// through the plugin's bridge when the run has one that can verify all of it, and refused by name
/// otherwise ([`super::plugins::bridged`], ADR 0110 decision 5), rather than verified with the built-in
/// components, which would compare a body the plugin owns as text or bytes and so verify half of it.
#[derive(Clone)]
pub struct PluginInteraction {
  pub description: String,
  pub id: Option<String>,
  pub pending: bool,
  pub provider_states: Vec<ProviderState>,
  /// The plugins it needs, by the names the pact gives them, sorted. Empty when it names none, until
  /// [`super::plugins::settle`] has asked the bridges.
  pub plugins: Vec<String>,
  /// Every plugin the pact's metadata names, sorted: any may own one of its bodies or its transport,
  /// which only that plugin's bridge can say (ADR 0116 decision 1).
  pub named: Vec<String>,
  /// The interaction as it is verified once its plugin bodies are its bridges' to compare: HTTP or a
  /// message. `None` for a kind that is neither.
  pub inner: Option<Box<PactInteraction>>,
  /// Its `pluginConfiguration`: each plugin's configuration for it, as the plugin wrote it.
  pub configuration: BTreeMap<String, Value>,
  /// The transport a v4 interaction names, which may be a plugin's (gRPC).
  pub transport: Option<String>,
  /// When it names a transport: the v4 pact holding this interaction alone, with the pact's metadata, and
  /// the interaction's key there, which a plugin's transport builds and verifies the exchange from (ADR
  /// 0111 decision 2).
  pub transport_pact: Option<Box<(Value, String)>>,
  /// Whether one of its matching rules or request generators is a plugin's, a field-level one (ADR 0113).
  pub plugin_rules: bool,
}

/// A plugin a pact's metadata names (`metadata.plugins`): what a run declares its bridge with, and the
/// configuration its content matcher is handed for every interaction of the pact.
#[derive(Debug, Clone, PartialEq)]
pub struct PactPlugin {
  pub name: String,
  pub version: String,
  pub configuration: Value,
}

/// The plugins `pact`'s metadata names, in the order it names them.
pub fn pact_plugins(pact: &dyn Pact) -> Vec<PactPlugin> {
  pact
    .plugin_data()
    .into_iter()
    .map(|plugin| PactPlugin {
      name: plugin.name,
      version: plugin.version,
      configuration: Value::Object(plugin.configuration.into_iter().collect()),
    })
    .collect()
}

/// The part a v1–v4 message is produced as (staged plan S1.7): what a `produce-message` hook in
/// `pact-message` format answers with, and what a message's plan is rooted at. Its slots are
/// `metadata`, the message's metadata as one object, and `body`, its contents as octets labelled
/// with their content type.
pub const MESSAGE_PART: &str = crate::hooks::points::PRODUCED_PART;

/// A v3 message, or a v4 asynchronous or synchronous message, that needs no plugin (staged plan
/// S1.7). Verified as today's verifier verifies one: the provider is asked for the message, and what
/// it produces is compared with the one the pact expects.
#[derive(Clone)]
pub struct MessageInteraction {
  pub description: String,
  pub id: Option<String>,
  pub pending: bool,
  pub provider_states: Vec<ProviderState>,
  /// The transport the pact names for it, a v4 interaction's `transport`: today's verifier sends the
  /// request for it to the provider transport of that name.
  pub transport: Option<String>,
  /// Whether it is a v4 synchronous message: a request the provider answers with a message.
  pub synchronous: bool,
  /// What today's verifier POSTs to ask for the message: its `description`, its `providerStates`,
  /// and a synchronous message's `request`, as `pact_verifier`'s `messages.rs` writes them.
  pub request: Value,
  /// The message expected back: an asynchronous message, or a synchronous message's first response.
  /// `None` for a synchronous message with no response, which expects nothing.
  pub expected: Option<MessageContents>,
  /// A synchronous message's request: the message the consumer sends, which `janus upgrade` records
  /// as the contract's `request` part (ADR 0067 decision 2). `None` for an asynchronous message.
  pub sent: Option<MessageContents>,
  /// How many responses a synchronous message expects; 1 for an asynchronous one. Today's verifier
  /// compares one, so a synchronous message expecting more always fails, as it does today.
  pub responses: usize,
  /// The type its contents name, which today's verifier copies into the metadata it expects
  /// ([`copied_type`]). `None` when it copies none.
  pub copied_type: Option<String>,
  /// Its expected contents, when a pact plugin compares them (ADR 0110 decision 3): set by
  /// [`super::plugins::bridged`], and read by [`interaction_message`].
  pub plugin_body: Option<PluginBody>,
}

/// One interaction of a v1–v4 pact that the engine takes on: one it verifies, or one it refuses by
/// name.
#[derive(Clone)]
pub enum PactInteraction {
  Http(Box<LegacyInteraction>),
  Message(Box<MessageInteraction>),
  NeedsPlugins(PluginInteraction),
}

impl PactInteraction {
  /// Whether it is marked pending: a v4 interaction can be.
  pub fn pending(&self) -> bool {
    match self {
      PactInteraction::Http(http) => http.pending,
      PactInteraction::Message(message) => message.pending,
      PactInteraction::NeedsPlugins(needs) => needs.pending,
    }
  }

  pub fn description(&self) -> &str {
    match self {
      PactInteraction::Http(http) => &http.description,
      PactInteraction::Message(message) => &message.description,
      PactInteraction::NeedsPlugins(needs) => &needs.description,
    }
  }

  pub fn provider_states(&self) -> &[ProviderState] {
    match self {
      PactInteraction::Http(http) => &http.provider_states,
      PactInteraction::Message(message) => &message.provider_states,
      PactInteraction::NeedsPlugins(needs) => &needs.provider_states,
    }
  }
}

/// Every interaction in `pact` the engine takes on, in the pact's order. An interaction that needs a
/// plugin ([`plugins_needed`]) is [`PactInteraction::NeedsPlugins`], whatever its kind, and so is any in
/// a pact that names plugins, until [`super::plugins::settle`] has asked their bridges (ADR 0116). Of the rest,
/// HTTP ones are [`PactInteraction::Http`]: `Interaction::as_v4_http` is `pact_models`' one downcast
/// that is uniform across every pact spec version (v1–v3's `RequestResponseInteraction` converts
/// itself on the call; a genuine v4 `SynchronousHttp` is a passthrough). Messages are
/// [`PactInteraction::Message`] (staged plan S1.7): a v3 message converts itself to a v4
/// asynchronous one, so both versions read alike.
pub fn interactions(pact: &dyn Pact) -> Vec<PactInteraction> {
  let mut named: Vec<String> = pact.plugin_data().into_iter().map(|plugin| plugin.name).collect();
  named.sort();
  named.dedup();
  pact
    .interactions()
    .into_iter()
    .filter_map(|interaction| {
      let plain = plain_interaction(interaction.as_ref());
      let plugins = plugins_needed(interaction.as_ref(), &named);
      // In a pact that names plugins, one that says nothing of needing any may still (ADR 0116).
      if plugins.is_empty() && (named.is_empty() || plain.is_none()) {
        return plain;
      }
      let v4 = interaction.as_v4();
      Some(PactInteraction::NeedsPlugins(PluginInteraction {
        description: interaction.description(),
        id: interaction.id(),
        pending: interaction.pending(),
        provider_states: interaction.provider_states(),
        plugins,
        named: named.clone(),
        inner: plain.map(Box::new),
        configuration: v4
          .as_ref()
          .map(|v4| {
            v4.plugin_config()
              .into_iter()
              .map(|(name, config)| (name, Value::Object(config.into_iter().collect())))
              .collect()
          })
          .unwrap_or_default(),
        transport: v4.as_ref().and_then(|v4| v4.transport()),
        transport_pact: v4
          .as_ref()
          .filter(|v4| v4.transport().is_some())
          .and_then(|v4| alone_in(pact, v4.as_ref()))
          .map(Box::new),
        plugin_rules: has_plugin_rules(interaction.as_ref()),
      }))
    })
    .collect()
}

/// `pact` holding `interaction` alone, keyed, as a v4 pact document, and its key: what pact-plugin-driver
/// hands a plugin's transport, which looks the interaction up by its key in the pact it is given. A
/// contract records it, so it is the same document every time: its members are in name order, where
/// `pact_models` has them in a hash map's, and its `pactRust` is the pact's own, which `pact_models`
/// replaces with its version.
fn alone_in(
  pact: &dyn Pact,
  interaction: &(dyn pact_models::v4::interaction::V4Interaction + Send + Sync + RefUnwindSafe),
) -> Option<(Value, String)> {
  let mut v4 = pact.as_v4_pact().ok()?;
  let keyed = interaction.with_unique_key();
  let key = keyed.unique_key();
  v4.interactions = vec![keyed];
  let mut document = v4.to_json(pact_models::PactSpecification::V4).ok()?;
  if let Some(metadata) = document.get_mut("metadata").and_then(Value::as_object_mut) {
    match v4.metadata.get("pactRust") {
      Some(own) => metadata.insert("pactRust".to_string(), own.clone()),
      None => metadata.remove("pactRust"),
    };
  }
  Some((canonical::sorted(&document), key))
}

/// An interaction as it is verified when it needs no plugin, or once its plugin bodies are its bridges'.
fn plain_interaction(
  interaction: &(dyn pact_models::interaction::Interaction + Send + Sync + RefUnwindSafe),
) -> Option<PactInteraction> {
  if let Some(http) = interaction.as_v4_http() {
    return Some(PactInteraction::Http(Box::new(LegacyInteraction {
      description: http.description,
      id: http.id,
      pending: http.pending,
      provider_states: http.provider_states,
      request: http.request,
      response: http.response,
      plugin_body: None,
      request_generator: None,
      field_generators: BTreeMap::new(),
    })));
  }
  message_interaction(interaction).map(|message| PactInteraction::Message(Box::new(message)))
}

/// A message interaction as [`MessageInteraction`] holds one, and the request today's verifier
/// sends for it (`pact_verifier`'s `verify_message_from_provider` and
/// `verify_sync_message_from_provider`).
fn message_interaction(
  interaction: &(dyn pact_models::interaction::Interaction + Send + Sync + RefUnwindSafe),
) -> Option<MessageInteraction> {
  let states: Vec<Value> = interaction
    .provider_states()
    .iter()
    .map(ProviderState::to_json)
    .collect();
  let mut request = Map::new();
  request.insert("description".to_string(), json!(interaction.description()));
  if let Some(sync) = interaction.as_v4_sync_message() {
    request.insert("request".to_string(), sync.request.to_json());
    if !states.is_empty() {
      request.insert("providerStates".to_string(), Value::Array(states));
    }
    return Some(MessageInteraction {
      description: sync.description.clone(),
      id: sync.id.clone(),
      pending: sync.pending,
      provider_states: sync.provider_states.clone(),
      transport: sync.transport.clone(),
      synchronous: true,
      request: Value::Object(request),
      expected: sync.response.first().cloned(),
      sent: Some(sync.request.clone()),
      responses: sync.response.len(),
      copied_type: None,
      plugin_body: None,
    });
  }
  let message = interaction.as_v4_async_message()?;
  if !states.is_empty() {
    request.insert("providerStates".to_string(), Value::Array(states));
  }
  Some(MessageInteraction {
    copied_type: copied_type(interaction.is_v4(), &message.contents),
    description: message.description,
    id: message.id,
    pending: message.pending,
    provider_states: message.provider_states,
    transport: message.transport,
    synchronous: false,
    request: Value::Object(request),
    expected: Some(message.contents),
    sent: None,
    responses: 1,
    plugin_body: None,
  })
}

/// The type today's verifier copies from an asynchronous message's contents into the metadata it
/// expects, as `contentType`, when the metadata has none (staged plan S1.43): it reads a v4 message as
/// a v3 one to compare it, and that is how the type is carried over (`AsynchronousMessage::as_message`).
/// A v3 message is not converted, and a synchronous message's response is compared as it is.
fn copied_type(is_v4: bool, message: &MessageContents) -> Option<String> {
  (is_v4 && !message.metadata.contains_key("contentType"))
    .then(|| message.contents.content_type())
    .flatten()
    .map(|content_type| content_type.to_string())
}

/// Every HTTP interaction in `pact` that needs no plugin, as a run with no bridges settles it.
pub fn http_interactions(pact: &dyn Pact) -> Vec<LegacyInteraction> {
  let bridges = super::plugins::Bridges::default();
  interactions(pact)
    .into_iter()
    .filter_map(
      |interaction| match super::plugins::settle(&interaction, &bridges) {
        PactInteraction::Http(http) => Some(*http),
        PactInteraction::Message(_) | PactInteraction::NeedsPlugins(_) => None,
      },
    )
    .collect()
}

/// The plugins an interaction needs, sorted. A v4 interaction a plugin built names it in its
/// `pluginConfiguration`, which is how a gRPC, protobuf, Avro or CSV interaction says so. A plugin
/// that contributes only a matcher or a generator (the `creditcard` example) leaves no configuration
/// there: the pact names it in its metadata's `plugins`, and the interaction carries a rule
/// `pact_models` does not know, which it reads as `MatchingRule::Plugin` (or a request generator, a
/// `Generator::Plugin`). Which of the pact's
/// plugins provides that rule the pact does not say, so such an interaction needs every one it
/// names, as today's verifier loads every one before it verifies anything. A rule nobody names a
/// plugin for is not a plugin's: it compiles to an error node, as an unknown rule always has.
fn plugins_needed(
  interaction: &(dyn pact_models::interaction::Interaction + Send + Sync + RefUnwindSafe),
  named: &[String],
) -> Vec<String> {
  let mut plugins: Vec<String> = interaction
    .as_v4()
    .map(|v4| v4.plugin_config().into_keys().collect())
    .unwrap_or_default();
  if plugins.is_empty() && !named.is_empty() && has_plugin_rules(interaction) {
    plugins = named.to_vec();
  }
  plugins.sort();
  plugins.dedup();
  plugins
}

/// Whether one of an interaction's rules is a plugin's, one `pact_models` reads as `MatchingRule::Plugin`,
/// or one of its generators is, a `Generator::Plugin`: a request's, which a provider-side run applies (ADR
/// 0113), or any other part's, which a contract records and a mock fills (ADR 0120 decision 6).
fn has_plugin_rules(
  interaction: &(dyn pact_models::interaction::Interaction + Send + Sync + RefUnwindSafe),
) -> bool {
  interaction.as_v4_http().is_some_and(|http| {
    has_plugin_rule(&http.request.matching_rules)
      || has_plugin_rule(&http.response.matching_rules)
      || has_plugin_generator(&http.request.generators)
      || has_plugin_generator(&http.response.generators)
  }) || interaction.as_v4_async_message().is_some_and(|message| {
    has_plugin_rule(&message.contents.matching_rules) || has_plugin_generator(&message.contents.generators)
  }) || interaction.as_v4_sync_message().is_some_and(|message| {
    has_plugin_rule(&message.request.matching_rules)
      || has_plugin_generator(&message.request.generators)
      || message.response.iter().any(|response| {
        has_plugin_rule(&response.matching_rules) || has_plugin_generator(&response.generators)
      })
  })
}

/// Whether one of `generators` is a plugin's: one `pact_models` reads as `Generator::Plugin`.
fn has_plugin_generator(generators: &pact_models::generators::Generators) -> bool {
  generators
    .categories
    .values()
    .flat_map(|generators| generators.values())
    .any(|generator| matches!(generator, Generator::Plugin { .. }))
}

fn has_plugin_rule(rules: &MatchingRules) -> bool {
  rules.rules.values().any(|category| {
    category.rules.values().any(|list| {
      list
        .rules
        .iter()
        .any(|rule| matches!(rule, MatchingRule::Plugin { .. }))
    })
  })
}

/// A v1–v4 provider state, as the verification path reads one without naming `pact_models`.
pub trait StateLike {
  /// The state as a variant needs it: its name, and its parameters when it has any.
  fn resolved(&self) -> crate::contract::ResolvedState;
}

impl StateLike for ProviderState {
  fn resolved(&self) -> crate::contract::ResolvedState {
    crate::contract::ResolvedState {
      name: self.name.clone(),
      params: (!self.params.is_empty())
        .then(|| self.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    }
  }
}

/// Why a v1–v4 part could not be handed to design 3.5's compiler: a body that did not parse as the
/// type it claimed — JSON, a form, XML or multipart — which is a problem with the *document*. Every
/// body kind today's verifier compares is read (ADR 0040), so none is refused for its type.
#[derive(Debug, Clone)]
pub enum Unsupported {
  /// What went wrong, naming the type.
  Malformed(String),
}

impl std::fmt::Display for Unsupported {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Unsupported::Malformed(message) => write!(f, "legacy_pact: {message}"),
    }
  }
}

/// [`HttpRequest`] to design 3.5's own input type. The only fallible part is the body, read by its
/// content type ([`legacy_body`]); `Err` names what content type defeated it rather than guessing.
pub fn legacy_request(request: &HttpRequest) -> Result<LegacyRequest, Unsupported> {
  Ok(LegacyRequest {
    method: request.method.clone(),
    path: request.path.clone(),
    query: convert_query(request.query.as_ref()),
    headers: convert_headers(request.headers.as_ref()),
    body: legacy_body(request)?,
    content_type: body_type(request),
    matching_rules: request.matching_rules.clone(),
  })
}

/// [`HttpResponse`] to design 3.5's own input type. See [`legacy_request`] for the body note.
pub fn legacy_response(response: &HttpResponse) -> Result<LegacyResponse, Unsupported> {
  Ok(LegacyResponse {
    status: response.status as u64,
    headers: convert_headers(response.headers.as_ref()),
    body: legacy_body(response)?,
    content_type: body_type(response),
    matching_rules: response.matching_rules.clone(),
  })
}

/// An HTTP interaction's response as the compiler reads it: [`legacy_response`], but a body a pact
/// plugin compares is its bridge's (ADR 0110 decision 3), never read by its type here.
pub fn interaction_response(interaction: &LegacyInteraction) -> Result<LegacyResponse, Unsupported> {
  let Some(plugin) = &interaction.plugin_body else {
    return legacy_response(&interaction.response);
  };
  let response = &interaction.response;
  Ok(LegacyResponse {
    status: response.status as u64,
    headers: convert_headers(response.headers.as_ref()),
    body: Some(LegacyBody::Plugin(Box::new(plugin.clone()))),
    content_type: body_type(response),
    matching_rules: response.matching_rules.clone(),
  })
}

/// A message interaction's expected message as the compiler reads it: [`legacy_message`], but contents
/// a pact plugin compares are its bridge's (ADR 0110 decision 3).
pub fn interaction_message(message: &MessageInteraction) -> Result<LegacyMessage, Unsupported> {
  let mut expected = match &message.plugin_body {
    // The contents are not read by their type: the plugin owns them.
    Some(_) => legacy_message(
      message
        .expected
        .as_ref()
        .map(|contents| MessageContents {
          contents: OptionalBody::Missing,
          ..contents.clone()
        })
        .as_ref(),
      message.responses,
    )?,
    None => {
      let expected = legacy_message(message.expected.as_ref(), message.responses)?;
      return Ok(LegacyMessage {
        copied_type: message.copied_type.clone(),
        ..expected
      });
    }
  };
  expected.copied_type = message.copied_type.clone();
  expected.body = message
    .plugin_body
    .clone()
    .map(|plugin| LegacyBody::Plugin(Box::new(plugin)));
  expected.content_type = message
    .expected
    .as_ref()
    .and_then(MessageContents::message_content_type)
    .map(|content_type| content_type.to_string());
  Ok(expected)
}

/// A message to design 3.5's own input type (staged plan S1.7): its metadata, its contents read by
/// their content type as a body is, and its rules (`body` and `metadata`). The content type is
/// the one today's verifier takes (`MessageContents::message_content_type`): the contents' own, else
/// the metadata's `contentType`, else one detected from the contents. `responses` is
/// [`MessageInteraction::responses`].
pub fn legacy_message(
  message: Option<&MessageContents>,
  responses: usize,
) -> Result<LegacyMessage, Unsupported> {
  let Some(message) = message else {
    return Ok(LegacyMessage {
      metadata: BTreeMap::new(),
      body: None,
      content_type: None,
      copied_type: None,
      matching_rules: MatchingRules::default(),
      responses,
    });
  };
  let content_type = message.message_content_type();
  let body = match &message.contents {
    OptionalBody::Present(bytes, _, _) if !bytes.is_empty() => Some(read_body(
      bytes,
      &content_type.clone().unwrap_or_default(),
      "contents",
    )?),
    _ => None,
  };
  Ok(LegacyMessage {
    metadata: message
      .metadata
      .iter()
      .map(|(k, v)| (k.clone(), v.clone()))
      .collect(),
    body,
    content_type: content_type.map(|content_type| content_type.to_string()),
    copied_type: None,
    matching_rules: message.matching_rules.clone(),
    responses,
  })
}

/// A message interaction's whole plan, as `explain` and the golden corpus show it (staged plan S1.7):
/// the produced message's plan ([`super::compile::compile_message`], rooted at [`MESSAGE_PART`])
/// under a root named for the interaction. There is no request half: what asks the provider for the
/// message is a hook, not a part of the interaction.
pub fn message_plan(message: &MessageInteraction) -> Result<crate::plan::Plan, Unsupported> {
  let expected = interaction_message(message)?;
  let plan = super::compile::compile_message(&expected, MESSAGE_PART);
  Ok(crate::plan::Plan {
    root: crate::plan::Node::container(Some(message.description.clone()), vec![plan.root]),
    ..plan
  })
}

/// A message's own example as the slots of a contract's message part (ADR 0067 decision 1): its
/// metadata as one object, when it has any, and its contents as their octets, labelled with the type
/// today's verifier reads them by. What `janus upgrade` records as the variant's evidence.
pub fn message_parts(message: &MessageContents) -> Part {
  let mut part = Part::new();
  if !message.metadata.is_empty() {
    // By name: `pact_models` keeps them in a hash map, and a contract is the same bytes whenever it is
    // written (contract-file spec §2.4).
    let metadata: BTreeMap<&String, &Value> = message.metadata.iter().collect();
    part.insert(
      "metadata".to_string(),
      SlotValue {
        content: Value::Object(
          metadata
            .into_iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
        ),
        encoded: None,
        content_type: None,
      },
    );
  }
  if let OptionalBody::Present(bytes, _, _) = &message.contents {
    part.insert(
      "body".to_string(),
      SlotValue {
        content: Value::String(BASE64.encode(bytes)),
        encoded: Some("base64".to_string()),
        content_type: message
          .message_content_type()
          .map(|content_type| content_type.to_string()),
      },
    );
  }
  part
}

/// What today's verifier POSTs to ask for a **contract's** message (ADR 0067 decision 4), as
/// [`MessageInteraction::request`] is for a pact's: its `description`, its `providerStates` when it
/// has any, and a synchronous message's `request`, written as a v4 message's `contents` and
/// `metadata` from the variant's recorded `request` part. A contract has no matching rules, so the
/// request carries none. The `http` hook's `pact-message` format sends it, and an SDK's message
/// producer receives it, so neither knows which document the message came from.
pub fn contract_message_request(
  description: &str,
  states: &[crate::contract::ResolvedState],
  request: Option<&Part>,
  declared: Option<&BTreeMap<String, String>>,
) -> Value {
  let mut asked = Map::new();
  asked.insert("description".to_string(), json!(description));
  if let Some(request) = request {
    let mut sent = Map::new();
    let metadata = request.get("metadata").map(|slot| slot.content.clone());
    if let Some(body) = request.get("body") {
      let content_type = body
        .content_type
        .clone()
        .or_else(|| declared.and_then(|slots| slots.get("body")).cloned())
        .or_else(|| {
          metadata
            .as_ref()
            .and_then(|metadata| metadata.get("contentType"))
            .and_then(Value::as_str)
            .map(str::to_string)
        });
      // As a v4 pact writes contents: JSON as its value, text as a string, anything else as base64.
      let octets = match (body.encoded.as_deref(), &body.content) {
        (Some("base64"), Value::String(text)) => BASE64.decode(text).ok(),
        (Some("text"), Value::String(text)) => Some(text.as_bytes().to_vec()),
        _ => None,
      };
      let kind = content_type
        .as_deref()
        .and_then(|content_type| ContentType::parse(content_type).ok())
        .map(|content_type| BodyKind::of(&content_type));
      let (content, encoded) = match octets {
        // A document recorded as itself is already the value a v4 pact writes.
        None => (body.content.clone(), json!(false)),
        Some(octets) => match (kind, serde_json::from_slice::<Value>(&octets)) {
          (Some(BodyKind::Json), Ok(document)) => (document, json!(false)),
          _ => match String::from_utf8(octets) {
            Ok(text) if kind != Some(BodyKind::Bytes) => (Value::String(text), json!(false)),
            Ok(text) => (Value::String(BASE64.encode(text)), json!("base64")),
            Err(err) => (Value::String(BASE64.encode(err.into_bytes())), json!("base64")),
          },
        },
      };
      let mut contents = Map::new();
      contents.insert("content".to_string(), content);
      contents.insert("encoded".to_string(), encoded);
      if let Some(content_type) = content_type {
        contents.insert("contentType".to_string(), json!(content_type));
      }
      sent.insert("contents".to_string(), Value::Object(contents));
    }
    if let Some(metadata) = metadata {
      sent.insert("metadata".to_string(), metadata);
    }
    asked.insert("request".to_string(), Value::Object(sent));
  }
  let states: Vec<Value> = states
    .iter()
    .map(|state| match &state.params {
      Some(params) => json!({ "name": state.name, "params": params }),
      None => json!({ "name": state.name }),
    })
    .collect();
  if !states.is_empty() {
    asked.insert("providerStates".to_string(), Value::Array(states));
  }
  Value::Object(asked)
}

/// The content types a produced message is decoded under (ADR 0036 decision 4, as a response's
/// are): the pact's own for its contents, whatever the provider labelled them. Whether the label
/// agrees is the plan's to check (`legacy:message-type`).
pub fn message_types(message: &LegacyMessage) -> ContentTypes {
  let mut types = ContentTypes::new();
  if let (Some(content_type), Some(body)) = (&message.content_type, &message.body)
    && !matches!(body, LegacyBody::Multipart(_))
  {
    let is_text =
      ContentType::parse(content_type.as_str()).is_ok_and(|parsed| BodyKind::of(&parsed) == BodyKind::Text);
    let declared = match body {
      LegacyBody::Document(RuntimeValue::Bytes(_)) if is_text => "application/octet-stream".to_string(),
      // A plugin compares the octets as they arrived (ADR 0110 decision 3): nothing decodes them first.
      LegacyBody::Plugin(_) => "application/octet-stream".to_string(),
      _ => content_type.clone(),
    };
    types.insert(
      MESSAGE_PART.to_string(),
      BTreeMap::from([("body".to_string(), declared)]),
    );
  }
  types
}

/// A produced message's content type, as today's verifier takes the one a provider sent
/// (`calc_content_type` over what `verify_message_from_provider` read back): the label on its
/// contents, which is the reply's `Content-Type`, else its metadata's `contentType`, else one
/// detected from the contents. Captured at `$.message.content-type`, where `legacy:message-type`
/// reads it; absent when none is found.
///
/// A message whose metadata has no `contentType` member at all is read as carrying that type there
/// too (ADR 0056 decision 1). Today's verifier never sees one: it reads a message from a reply, and
/// writes the reply's `Content-Type`, or an empty string, into the metadata. A producer in a test
/// has no reply, and pact-jvm, whose producers those are, does not hold a message to a `contentType`
/// it was never given. A `contentType` the metadata does have is captured at `$.message.stated-type`
/// too: the type a pact's contents name is held to it only then (ADR 0138).
pub fn message_captures(resolver: CapturedValues, parts: &Parts) -> CapturedValues {
  let Some(message) = parts.get(MESSAGE_PART) else {
    return resolver;
  };
  let body = message.get("body");
  let bytes = body.and_then(body_octets);
  let labelled = body
    .and_then(|slot| slot.content_type.as_deref())
    .and_then(|label| ContentType::parse(label).ok());
  let in_metadata = message
    .get("metadata")
    .and_then(|slot| slot.content.get("contentType"));
  let resolver = match in_metadata {
    Some(stated) => resolver.capture(
      format!("$.{MESSAGE_PART}.{STATED_TYPE}"),
      RuntimeValue::from_json(stated),
    ),
    None => resolver,
  };
  let from_metadata = in_metadata.and_then(|value| ContentType::parse(header_text(value).as_str()).ok());
  let detected = bytes.and_then(|bytes| pact_models::content_types::detect_content_type_from_bytes(&bytes));
  let Some(content_type) = labelled.or(from_metadata).or(detected) else {
    return resolver;
  };
  let resolver = resolver.capture(
    format!("$.{MESSAGE_PART}.content-type"),
    RuntimeValue::String(content_type.to_string()),
  );
  if in_metadata.is_some() {
    return resolver;
  }
  resolver.capture(
    format!("$.{MESSAGE_PART}.metadata.contentType"),
    RuntimeValue::String(content_type.to_string()),
  )
}

/// A body slot's octets; `None` when it has none.
fn body_octets(slot: &SlotValue) -> Option<Vec<u8>> {
  match (slot.encoded.as_deref(), &slot.content) {
    (Some("base64"), Value::String(text)) => BASE64.decode(text).ok(),
    (Some("text"), Value::String(text)) => Some(text.as_bytes().to_vec()),
    (_, Value::Null) => None,
    (_, value) => serde_json::to_vec(value).ok(),
  }
  .filter(|bytes| !bytes.is_empty())
}

/// The type today's verifier takes a body with no label to have (`HttpPart::detect_content_type`):
/// JSON, XML or HTML when its text starts as one does, else text, octets that are not UTF-8 included.
pub(super) fn detected_type(body: &[u8]) -> Option<ContentType> {
  detect_content_type_from_string(std::str::from_utf8(body).unwrap_or_default())
}

/// Each received part's detected body type, captured at `$.<part>.detected-type`, where
/// `legacy:body-type` reads it (staged plan S1.42): only for a body with content whose `Content-Type` is
/// missing or is not a type, as `HttpPart::content_type` detects one. Every other body has the type it
/// is labelled with, and an empty one has none.
pub fn detected_types(resolver: CapturedValues, parts: &Parts) -> CapturedValues {
  let mut resolver = resolver;
  for (part_name, slots) in parts {
    let Some(bytes) = slots.get("body").and_then(body_octets) else {
      continue;
    };
    let label = slots
      .get("headers")
      .and_then(|slot| slot.content.as_object())
      .and_then(|headers| {
        headers
          .iter()
          .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
      })
      .map(|(_, value)| match value {
        Value::Array(lines) => lines.iter().map(header_text).collect::<Vec<_>>().join(", "),
        other => header_text(other),
      });
    if label.is_some_and(|label| ContentType::parse(label.as_str()).is_ok()) {
      continue;
    }
    if let Some(detected) = detected_type(&bytes) {
      resolver = resolver.capture(
        format!("$.{part_name}.{DETECTED_TYPE}"),
        RuntimeValue::String(detected.to_string()),
      );
    }
  }
  resolver
}

/// Whether `content_type` is one today's verifier reads as JSON.
pub(super) fn is_json_type(content_type: &str) -> bool {
  ContentType::parse(content_type).is_ok_and(|parsed| BodyKind::of(&parsed) == BodyKind::Json)
}

/// How today's verifier compares a body of a content type (`pact_matching::compare_bodies`'
/// `BODY_MATCHERS`, in its order), which is how the legacy layer reads one (ADR 0036 decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BodyKind {
  Json,
  /// `application/x-www-form-urlencoded`: compared as a query string (ADR 0038).
  Form,
  /// An XML type: compared element by element (ADR 0039).
  Xml,
  /// Multipart: split into parts, each compared by its own type (ADR 0040).
  Multipart,
  /// A binary type (`image`, `audio`, `video`, `font`, `application/octet-stream`, and anything
  /// `pact_models` does not count as text): compared as octets.
  Bytes,
  /// Every other type: compared as text.
  Text,
}

impl BodyKind {
  pub(super) fn of(content_type: &ContentType) -> BodyKind {
    if content_type.is_json() {
      BodyKind::Json
    } else if content_type.base_type() == FORM {
      BodyKind::Form
    } else if content_type.is_xml() {
      BodyKind::Xml
    } else if content_type.main_type == "multipart" {
      BodyKind::Multipart
    } else if content_type.is_binary() || content_type.base_type() == "application/octet-stream" {
      BodyKind::Bytes
    } else {
      BodyKind::Text
    }
  }
}

/// Whether the engine's YAML component claims `content_type` (ADR 0136 decision 1), which v1–v4 compare
/// as text or octets: a body to declare as text in a converted contract, or its slot would hold a
/// document where the pact has text.
pub(super) fn is_yaml(content_type: &ContentType) -> bool {
  matches!(content_type.main_type.as_str(), "application" | "text")
    && (content_type.suffix.as_deref() == Some("yaml")
      || matches!(content_type.sub_type.as_str(), "yaml" | "x-yaml"))
}

/// The form media type, which today's verifier compares as a query string.
const FORM: &str = "application/x-www-form-urlencoded";

/// A form body's names and values, as the built-in form component decodes one (ADR 0038 decision 2):
/// each name once, in the order it first appears, with its values in order. Parsed with
/// `serde_urlencoded`, as today's verifier parses it.
fn form_document(body: &[u8]) -> Result<RuntimeValue, serde_urlencoded::de::Error> {
  let pairs: Vec<(String, String)> = serde_urlencoded::from_bytes(body)?;
  let mut names: indexmap::IndexMap<String, Vec<RuntimeValue>> = indexmap::IndexMap::new();
  for (name, value) in pairs {
    names.entry(name).or_default().push(RuntimeValue::String(value));
  }
  Ok(RuntimeValue::Object(
    names
      .into_iter()
      .map(|(name, values)| (name, RuntimeValue::Array(values)))
      .collect(),
  ))
}

/// The part's content type as today's verifier takes it (`HttpPart::content_type`): the body's own,
/// else the `Content-Type` header, else one detected from the body; unknown (`*/*`) when none is.
pub(super) fn part_content_type(part: &dyn HttpPart) -> ContentType {
  part.content_type().unwrap_or_default()
}

/// [`OptionalBody`]'s three "nothing here" variants collapse to design 3.5's two-state model
/// (`LegacyRequest::body`'s own doc comment): `Missing` (the interaction never mentioned a body)
/// is `None`; `Null` and `Empty` (a body was declared — explicitly null, or present with zero
/// bytes) both become [`LegacyBody::Empty`], which design 3.5's compiler treats as "assert the
/// actual body is absent too". A present body is read by its content type ([`read_body`]).
pub(super) fn legacy_body(part: &dyn HttpPart) -> Result<Option<LegacyBody>, Unsupported> {
  let bytes = match part.body() {
    OptionalBody::Missing => return Ok(None),
    OptionalBody::Null | OptionalBody::Empty => return Ok(Some(LegacyBody::Empty)),
    OptionalBody::Present(bytes, _, _) => bytes,
  };
  read_body(bytes, &framing_type(part), "body").map(Some)
}

/// The type a body's octets are split by: [`part_content_type`], but a multipart type that names no
/// `boundary` takes the one its `Content-Type` header names, when that header is the same type with
/// one. `pact_ffi` writes a multipart body's type without its boundary, which only the header names,
/// and today's verifier splits the body at the header's boundary (`get_multipart_boundary`), so the
/// boundary frames the octets and is not part of what the body's type declares (ADR 0047, staged
/// plan S2.20).
fn framing_type(part: &dyn HttpPart) -> ContentType {
  let declared = part_content_type(part);
  if BodyKind::of(&declared) != BodyKind::Multipart || declared.attributes.contains_key("boundary") {
    return declared;
  }
  part
    .lookup_content_type()
    .and_then(|header| ContentType::parse(header.as_str()).ok())
    .filter(|header| header.base_type() == declared.base_type() && header.attributes.contains_key("boundary"))
    .unwrap_or(declared)
}

/// Octets read by their content type ([`BodyKind`]) into a document: JSON is parsed, a form is its
/// names and values, XML is its elements (ADR 0039), multipart is its parts (ADR 0040), text is a
/// string, a binary body is its octets. `what` names the body in an error: the body, or one part.
fn read_body(bytes: &[u8], content_type: &ContentType, what: &str) -> Result<LegacyBody, Unsupported> {
  match BodyKind::of(content_type) {
    BodyKind::Json => serde_json::from_slice::<Value>(bytes)
      .map(|document| LegacyBody::Document(RuntimeValue::from_json(&document)))
      .map_err(|err| Unsupported::Malformed(format!("{what} is not valid JSON: {err}"))),
    BodyKind::Form => form_document(bytes)
      .map(LegacyBody::Form)
      .map_err(|err| Unsupported::Malformed(format!("{what} is not a valid form: {err}"))),
    BodyKind::Xml => super::xml::document(bytes)
      .map(LegacyBody::Xml)
      .map_err(|err| Unsupported::Malformed(format!("{what} is not valid XML: {err}"))),
    BodyKind::Multipart => read_multipart(bytes, &content_type.to_string())
      .map(LegacyBody::Multipart)
      .map_err(|err| Unsupported::Malformed(format!("{what} is not a valid multipart body: {err}"))),
    BodyKind::Bytes => Ok(LegacyBody::Document(RuntimeValue::Bytes(bytes.to_vec()))),
    BodyKind::Text => Ok(text_or_bytes(bytes)),
  }
}

fn text_or_bytes(bytes: &[u8]) -> LegacyBody {
  LegacyBody::Document(match String::from_utf8(bytes.to_vec()) {
    Ok(text) => RuntimeValue::String(text),
    Err(err) => RuntimeValue::Bytes(err.into_bytes()),
  })
}

/// A multipart body's parts (ADR 0040 decision 5), split at the boundary its content type names, each
/// read by its own type as a body is. A part with no type is text, or bytes when it is not UTF-8; a
/// part that is itself multipart is bytes, since no boundary reaches today's parser for one.
pub fn read_multipart(bytes: &[u8], content_type: &str) -> Result<Vec<LegacyPart>, String> {
  let boundary = super::multipart::boundary(content_type)?;
  super::multipart::split(bytes, &boundary)?
    .into_iter()
    .enumerate()
    .map(|(index, part)| {
      let field = part.is_field();
      let declared = part.headers.get("content-type").cloned();
      let what = format!("part '{}'", part.name);
      let body = match declared.as_deref().map(ContentType::parse) {
        None => text_or_bytes(&part.data),
        Some(Ok(content_type)) if BodyKind::of(&content_type) == BodyKind::Multipart => {
          LegacyBody::Document(RuntimeValue::Bytes(part.data.clone()))
        }
        Some(Ok(content_type)) => {
          read_body(&part.data, &content_type, &what).map_err(|err| err.to_string())?
        }
        Some(Err(_)) => LegacyBody::Document(RuntimeValue::Bytes(part.data.clone())),
      };
      Ok(LegacyPart {
        name: part.name,
        index,
        filename: part.filename,
        field,
        headers: part.headers.into_iter().collect(),
        content_type: declared,
        body,
      })
    })
    .collect()
}

/// The content type of a part's body, when it has one with content: the type a received body's
/// must agree with, and the one it is decoded as.
fn body_type(part: &dyn HttpPart) -> Option<String> {
  part
    .body()
    .is_present()
    .then(|| part_content_type(part).to_string())
}

/// The content types a provider's reply is decoded under (ADR 0036 decision 4): the pact's own for
/// its response body, which a verification declares as a contract declares a slot's
/// (contract-file spec §5.5), whatever the reply labels it. Whether the label agrees is the plan's
/// to check (`legacy:body-type`). A text body that is not UTF-8 was read as octets, so its reply is
/// declared as octets too, which no component claims. Empty when the response has no body, or a
/// multipart one.
pub fn response_types(response: &LegacyResponse) -> ContentTypes {
  let mut types = ContentTypes::new();
  // A multipart reply is read under its own label, which names its own boundary (ADR 0040 decision 5).
  if matches!(response.body, Some(LegacyBody::Multipart(_))) {
    return types;
  }
  if let Some(content_type) = &response.content_type {
    let is_text =
      ContentType::parse(content_type.as_str()).is_ok_and(|parsed| BodyKind::of(&parsed) == BodyKind::Text);
    let declared = match &response.body {
      Some(LegacyBody::Document(RuntimeValue::Bytes(_))) if is_text => "application/octet-stream".to_string(),
      // A plugin compares the octets as they arrived (ADR 0110 decision 3): nothing decodes them first.
      Some(LegacyBody::Plugin(_)) => "application/octet-stream".to_string(),
      _ => content_type.clone(),
    };
    types.insert(
      "response".to_string(),
      BTreeMap::from([("body".to_string(), declared)]),
    );
  }
  types
}

/// A query value is `Vec<Option<String>>` in `pact_models` — `None` is a bare `?flag` with no
/// `=value` — mapped to an empty string: [`LegacyRequest::query`] has no term for "present but
/// valueless" either, and an empty value is what such a flag would resolve to on the wire anyway.
fn convert_query(query: Option<&HashMap<String, Vec<Option<String>>>>) -> BTreeMap<String, Vec<String>> {
  query
    .map(|map| {
      map
        .iter()
        .map(|(k, values)| {
          (
            k.clone(),
            values.iter().map(|v| v.clone().unwrap_or_default()).collect(),
          )
        })
        .collect()
    })
    .unwrap_or_default()
}

/// `pact_models` headers are `Vec<String>` (repeated headers); [`LegacyRequest::headers`] takes
/// the single-valued form design 3.5 already documented as its scope, so repeats join with `", "`
/// — the same textual form the wire itself would carry for a repeated header.
fn convert_headers(headers: Option<&HashMap<String, Vec<String>>>) -> BTreeMap<String, String> {
  headers
    .map(|map| {
      map
        .iter()
        .map(|(k, values)| (k.clone(), values.join(", ")))
        .collect()
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The replay side (plan task 5.4): a recorded request out, a reply's headers back in.
// ---------------------------------------------------------------------------------------------

/// The pact's own recorded request, in the wire vocabulary a transport's `send` consumes
/// (component-interfaces spec §4) — method, path, query, headers, body.
///
/// **Nothing here re-derives the request from a shape**, because a v1–v4 pact has none: the
/// provider sees the bytes the consumer recorded, which is the same rule variant-semantics spec
/// §5.2 fixes for a Janus contract's recorded variant. The body travels base64-tagged with its
/// declared media type, exactly as a transport carries every other body (spec §4's "transports
/// carry octets, not documents"), so a non-JSON body replays unchanged even though design 3.5
/// cannot compile a plan for it.
///
/// Header and query names are lower-cased and grouped the way the HTTP transport's own serve side
/// records them, so a replayed request is indistinguishable from a recorded one.
pub fn request_parts(request: &HttpRequest) -> Parts {
  let mut part: Part = Part::new();
  part.insert("method".to_string(), text_slot(&request.method));
  part.insert("path".to_string(), text_slot(&request.path));

  let query = convert_query(request.query.as_ref());
  if !query.is_empty() {
    part.insert("query".to_string(), multi_map_slot(query.into_iter()));
  }
  let headers: BTreeMap<String, Vec<String>> = request
    .headers
    .as_ref()
    .map(|map| {
      map
        .iter()
        .map(|(name, values)| (name.to_ascii_lowercase(), values.clone()))
        .collect()
    })
    .unwrap_or_default();
  if !headers.is_empty() {
    part.insert("headers".to_string(), multi_map_slot(headers.into_iter()));
  }
  if let OptionalBody::Present(bytes, content_type, _) = &request.body {
    part.insert(
      "body".to_string(),
      SlotValue {
        content: Value::String(BASE64.encode(bytes)),
        encoded: Some("base64".to_string()),
        content_type: content_type.as_ref().map(ToString::to_string),
      },
    );
  }

  let mut parts: Parts = Parts::new();
  parts.insert("request".to_string(), part);
  parts
}

/// The request categories a provider-side run generates into, in the order today's verifier applies
/// them.
const REQUEST_CATEGORIES: [GeneratorCategory; 4] = [
  GeneratorCategory::PATH,
  GeneratorCategory::HEADER,
  GeneratorCategory::QUERY,
  GeneratorCategory::BODY,
];

/// Whether `request` has a generator a provider-side run applies (ADR 0034): any but the consumer
/// side's own (`MockServerURL`).
fn has_request_generators(request: &HttpRequest) -> bool {
  REQUEST_CATEGORIES.iter().any(|category| {
    request
      .build_generators(category)
      .values()
      .any(|generator| generator.corresponds_to_mode(&GeneratorTestMode::Provider))
  })
}

/// A pact's recorded request, kept because it has generators to apply when it is sent (ADR 0034):
/// a `ProviderState` generator reads what the exchange's states returned, so the request is
/// generated after they are set up. Opaque outside the v1–v4 boundary.
#[derive(Debug, Clone)]
pub struct RequestTemplate {
  request: HttpRequest,
  /// Its body's generators are a pact plugin's to apply, through this action (ADR 0110 decision 7).
  plugin: Option<PluginGenerate>,
  /// The generators a plugin provides at the field level, by name, and the action each is applied
  /// through (ADR 0113 decision 3).
  fields: BTreeMap<String, String>,
}

/// A request body a pact plugin's content generator fills (ADR 0110 decision 7): the action its bridge
/// contributes, and the argument the pact gives it, to which the exchange's provider-state values are
/// added as `test-context` when it is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginGenerate {
  pub action: String,
  pub argument: Value,
}

impl RequestTemplate {
  /// The request, when it has a generator the provider side runs; `None` replays it as recorded.
  pub fn of(request: &HttpRequest) -> Option<RequestTemplate> {
    has_request_generators(request).then(|| RequestTemplate {
      request: request.clone(),
      plugin: None,
      fields: BTreeMap::new(),
    })
  }

  /// This template, its body's generators applied through `plugin` when one is given, and each
  /// field-level generator a plugin provides through its action in `fields`.
  pub fn with_plugin(
    self,
    plugin: Option<PluginGenerate>,
    fields: BTreeMap<String, String>,
  ) -> RequestTemplate {
    RequestTemplate {
      plugin,
      fields,
      ..self
    }
  }

  /// The request with its generators applied, as the parts a transport sends, and every generator
  /// that produced nothing. A plugin's content generator is applied through `actions`.
  pub fn generate(
    &self,
    provider_state: &Map<String, Value>,
    generators: &dyn GeneratorComponent,
    actions: Option<&dyn ActionApplier>,
  ) -> (Parts, Vec<GeneratorFailure>) {
    let plugins = PluginGenerators {
      content: self.plugin.as_ref(),
      fields: &self.fields,
      actions,
    };
    let (generated, failures) = generate_request(&self.request, provider_state, generators, &plugins);
    (request_parts(&generated), failures)
  }
}

/// The body generators of `request`, in the v4 pact form keyed by path, which a pact plugin's content
/// generator is handed (every one, as today's verifier hands them); `None` when it has none.
pub fn body_generators(generators: &Generators) -> Option<Value> {
  let generators = generators.categories.get(&GeneratorCategory::BODY)?;
  if generators.is_empty() {
    return None;
  }
  let mut by_path: Vec<(String, Value)> = generators
    .iter()
    .filter_map(|(path, generator)| Some((path.to_string(), generator.to_json()?)))
    .collect();
  by_path.sort_by(|a, b| a.0.cmp(&b.0));
  Some(Value::Object(by_path.into_iter().collect()))
}

/// One generator that produced no value, so the recorded one was sent (ADR 0034 decision 5).
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratorFailure {
  /// Where the value would have gone, as a plan path: `$.request.path`,
  /// `$.request.headers.x-trace`, `$.request.body.items[0].id`.
  pub target: String,
  /// The generator, qualified: `pact:ProviderState`.
  pub generator: String,
  pub message: String,
}

/// `request` with its generators applied, as today's verifier applies them before sending
/// (`pact_matching::generate_request` in provider mode; ADR 0034 decision 2): the path, each
/// header and query parameter, and every JSON body value a generator's path resolves to. Values
/// come from `generators`, asked once per target with the recorded value as `example` and
/// `provider_state` as the exchange's provider-state values. A target whose generator fails keeps
/// its recorded value and is reported, not fatal: today's verifier keeps it silently.
fn generate_request(
  request: &HttpRequest,
  provider_state: &Map<String, Value>,
  generators: &dyn GeneratorComponent,
  plugins: &PluginGenerators<'_>,
) -> (HttpRequest, Vec<GeneratorFailure>) {
  let mut request = request.clone();
  let mut failures = Vec::new();
  let state = Value::Object(provider_state.clone());
  // A generator a plugin provides at the field level goes to its bridge (ADR 0113 decision 3), handed
  // the path a pact writes for the value; every other one to the generator component.
  let ask = |generator: &Generator, example: Value, path: &str| match generator {
    Generator::Plugin { name, values } if plugins.fields.contains_key(name) => {
      generate_field(plugins, name, values, example, path, &state)
    }
    _ => generate_one(generators, generator, example, &state),
  };

  for (_, generator) in provider_side(&request, &GeneratorCategory::PATH) {
    match ask(&generator, Value::String(request.path.clone()), "") {
      Ok(value) => request.path = text_of(&value),
      Err(err) => failures.push(failure("$.request.path", &generator, err)),
    }
  }

  for (key, generator) in provider_side(&request, &GeneratorCategory::HEADER) {
    let Some(name) = key.first_field() else { continue };
    let target = format!("$.request.headers.{}", name.to_ascii_lowercase());
    let headers = request.headers.get_or_insert_with(HashMap::new);
    let existing = headers.keys().find(|k| k.eq_ignore_ascii_case(name)).cloned();
    // A header generates one value from its first, as `GenerateValue<Vec<String>>` does.
    let example = existing
      .as_ref()
      .and_then(|k| headers.get(k))
      .and_then(|values| values.first().cloned())
      .unwrap_or_default();
    match ask(&generator, Value::String(example), &key.to_string()) {
      Ok(value) => {
        headers.insert(
          existing.unwrap_or_else(|| name.to_string()),
          vec![text_of(&value)],
        );
      }
      Err(err) => failures.push(failure(&target, &generator, err)),
    }
  }

  for (key, generator) in provider_side(&request, &GeneratorCategory::QUERY) {
    let Some(name) = key.first_field() else { continue };
    let target = format!("$.request.query.{name}");
    let query = request.query.get_or_insert_with(HashMap::new);
    let values = query
      .get(name)
      .cloned()
      .unwrap_or_else(|| vec![Some(String::new())]);
    let mut generated = Vec::with_capacity(values.len());
    for value in values {
      match ask(
        &generator,
        Value::String(value.clone().unwrap_or_default()),
        &key.to_string(),
      ) {
        Ok(new) => generated.push(Some(text_of(&new))),
        Err(err) => {
          failures.push(failure(&target, &generator, err));
          generated.push(value);
        }
      }
    }
    query.insert(name.to_string(), generated);
  }

  // ADR 0110 decision 7: a plugin's content generator fills the whole body, as today's verifier has it.
  if let Some(plugin) = plugins.content
    && let OptionalBody::Present(bytes, content_type, encoding) = &request.body
  {
    let mut argument = plugin.argument.clone();
    argument["test-context"] = state.clone();
    let applied = plugins.actions.and_then(|actions| {
      actions.apply(
        &plugin.action,
        &[
          RuntimeValue::Bytes(bytes.to_vec()),
          RuntimeValue::from_json(&argument),
        ],
        Some("$.request.body"),
      )
    });
    let generated = match applied {
      Some(NodeResult::Value(RuntimeValue::Bytes(body))) => Ok(body),
      Some(NodeResult::Value(RuntimeValue::String(body))) => Ok(body.into_bytes()),
      Some(NodeResult::Error { message, .. }) => Err(message),
      Some(_) => Err(format!(
        "'{}' answered with something that is not a body",
        plugin.action
      )),
      None => Err(format!(
        "no component in this run contributes '{}'",
        plugin.action
      )),
    };
    match generated {
      Ok(body) => request.body = OptionalBody::Present(body.into(), content_type.clone(), *encoding),
      Err(message) => failures.push(GeneratorFailure {
        target: "$.request.body".to_string(),
        generator: plugin.action.clone(),
        message: format!("{message}; the recorded body was sent"),
      }),
    }
    return (request, failures);
  }

  let body_generators = provider_side(&request, &GeneratorCategory::BODY);
  if !body_generators.is_empty()
    && let OptionalBody::Present(bytes, content_type, encoding) = &request.body
  {
    let kind = request.content_type().map(|ct| BodyKind::of(&ct));
    let matcher: Box<dyn VariantMatcher + Send + Sync> = NoopVariantMatcher.boxed();
    // Each generator is asked through `pact_models`' own handler for the body's type, which resolves
    // its path as today's verifier does, and the failures it would drop are kept.
    let mut apply = |apply_key: &mut dyn FnMut(&DocPath, &Asking<'_, _>)| {
      for (key, generator) in &body_generators {
        let asking = Asking {
          ask: &ask,
          generator,
          path: key.to_string(),
          failures: RefCell::new(Vec::new()),
        };
        apply_key(key, &asking);
        let target = body_target(key);
        failures.extend(
          asking
            .failures
            .into_inner()
            .into_iter()
            .map(|err| failure(&target, generator, err)),
        );
      }
    };
    let generated: Option<Vec<u8>> = match kind {
      Some(BodyKind::Json) => serde_json::from_slice::<Value>(bytes).ok().map(|document| {
        let mut handler = JsonHandler { value: document };
        apply(&mut |key, asking| handler.apply_key(key, asking, &HashMap::new(), &matcher));
        handler.value.to_string().into_bytes()
      }),
      // A form body is its pairs, each generator applied to one occurrence of its name, and written
      // back as today's verifier writes it (ADR 0038 decision 5).
      Some(BodyKind::Form) => serde_urlencoded::from_bytes::<Vec<(String, String)>>(bytes)
        .ok()
        .and_then(|params| {
          let mut handler = FormUrlEncodedHandler { params };
          apply(&mut |key, asking| handler.apply_key(key, asking, &HashMap::new(), &matcher));
          serde_urlencoded::to_string(&handler.params).ok()
        })
        .map(String::into_bytes),
      // An XML body's generators go to its attributes and text, by today's handler, and the document
      // is written back as today's verifier writes it (ADR 0039 decision 6).
      Some(BodyKind::Xml) => pact_models::xml_utils::parse_bytes(bytes)
        .ok()
        .and_then(|package| {
          let mut handler = XmlHandler {
            value: package.as_document(),
          };
          apply(&mut |key, asking| handler.apply_key(key, asking, &HashMap::new(), &matcher));
          let mut written = Vec::new();
          sxd_document::writer::format_document(&handler.value, &mut written)
            .ok()
            .map(|()| written)
        }),
      _ => None,
    };
    match generated {
      Some(body) => request.body = OptionalBody::Present(body.into(), content_type.clone(), *encoding),
      None => {
        // A multipart body, or one that is not what it says it is, is sent as recorded and every
        // generator on it says so.
        let media_type = request
          .content_type()
          .map(|ct| ct.to_string())
          .unwrap_or_else(|| "an unknown content type".to_string());
        for (key, generator) in &body_generators {
          failures.push(GeneratorFailure {
            target: body_target(key),
            generator: PactGenerators::qualified(&generator.name()),
            message: format!(
              "a body generator applies to a JSON, form or XML body, and this body is {media_type}; the recorded value was sent"
            ),
          });
        }
      }
    }
  }

  (request, failures)
}

/// A category's generators that run on the provider side, in a stable order so the same pact
/// generates in the same order every run.
fn provider_side(request: &HttpRequest, category: &GeneratorCategory) -> Vec<(DocPath, Generator)> {
  let mut generators: Vec<(DocPath, Generator)> = request
    .build_generators(category)
    .into_iter()
    .filter(|(_, generator)| generator.corresponds_to_mode(&GeneratorTestMode::Provider))
    .collect();
  generators.sort_by_key(|(path, _)| path.to_string());
  generators
}

/// What a pact plugin's bridge applies to a request (ADR 0110 decision 7, ADR 0113 decision 3): a
/// content generator for its whole body, the field-level generators by name, and the run's actions,
/// which reach the bridges.
struct PluginGenerators<'a> {
  content: Option<&'a PluginGenerate>,
  fields: &'a BTreeMap<String, String>,
  actions: Option<&'a dyn ActionApplier>,
}

/// Ask a plugin's field-level generator for one value through its bridge's `generate-field` action
/// (ADR 0113 decision 3): the example is the value under test, and the argument names the generator as
/// the pact records it, the path a pact writes for the value, and the provider-state values as the test
/// context, as today's verifier hands them to the plugin.
fn generate_field(
  plugins: &PluginGenerators<'_>,
  name: &str,
  values: &Value,
  example: Value,
  path: &str,
  provider_state: &Value,
) -> Result<Value, ComponentError> {
  let action = &plugins.fields[name];
  let argument = json!({
    "generator": { "type": name, "values": values },
    "path": path,
    "test-context": provider_state,
  });
  let applied = plugins.actions.and_then(|actions| {
    actions.apply(
      action,
      &[
        RuntimeValue::from_json(&example),
        RuntimeValue::from_json(&argument),
      ],
      None,
    )
  });
  match applied {
    Some(NodeResult::Value(value)) => Ok(value.to_json()),
    Some(NodeResult::Error { message, .. }) => Err(ComponentError::generate_failed(action, message)),
    Some(_) => Err(ComponentError::generate_failed(
      action,
      format!("'{action}' answered with no value"),
    )),
    None => Err(ComponentError::generate_failed(
      action,
      format!("no component in this run contributes '{action}'"),
    )),
  }
}

/// Ask the generator component for one value (component-interfaces spec §7.3).
fn generate_one(
  generators: &dyn GeneratorComponent,
  generator: &Generator,
  example: Value,
  provider_state: &Value,
) -> Result<Value, ComponentError> {
  let mut config = generator
    .to_json()
    .and_then(|json| json.as_object().cloned())
    .unwrap_or_default();
  config.remove("type");
  generators
    .generate(Generate {
      generator: PactGenerators::qualified(&generator.name()),
      config: Some(Value::Object(config)),
      context: Some(json!({ "example": example, "provider-state": provider_state })),
    })
    .map(|result| result.value)
}

/// The generator component, in the form `pact_models`' body handler asks for a value: it resolves
/// the generator's path to every value it names, and this answers for each of them, keeping what
/// went wrong, which the handler would otherwise drop.
struct Asking<'a, F: Fn(&Generator, Value, &str) -> Result<Value, ComponentError>> {
  ask: &'a F,
  generator: &'a Generator,
  /// The generator's path as the pact writes it.
  path: String,
  failures: RefCell<Vec<ComponentError>>,
}

/// A form value is text, so it is asked for as a string and the answer taken as text.
impl<F: Fn(&Generator, Value, &str) -> Result<Value, ComponentError>> GenerateValue<String>
  for Asking<'_, F>
{
  fn generate_value(
    &self,
    value: &String,
    _context: &HashMap<&str, Value>,
    _matcher: &Box<dyn VariantMatcher + Send + Sync>,
  ) -> anyhow::Result<String> {
    (self.ask)(self.generator, Value::String(value.clone()), &self.path)
      .map(|value| text_of(&value))
      .map_err(|err| {
        let message = err.message.clone();
        self.failures.borrow_mut().push(err);
        anyhow::anyhow!(message)
      })
  }
}

impl<F: Fn(&Generator, Value, &str) -> Result<Value, ComponentError>> GenerateValue<Value> for Asking<'_, F> {
  fn generate_value(
    &self,
    value: &Value,
    _context: &HashMap<&str, Value>,
    _matcher: &Box<dyn VariantMatcher + Send + Sync>,
  ) -> anyhow::Result<Value> {
    (self.ask)(self.generator, value.clone(), &self.path).map_err(|err| {
      let message = err.message.clone();
      self.failures.borrow_mut().push(err);
      anyhow::anyhow!(message)
    })
  }
}

fn failure(target: &str, generator: &Generator, err: ComponentError) -> GeneratorFailure {
  GeneratorFailure {
    target: target.to_string(),
    generator: PactGenerators::qualified(&generator.name()),
    message: err.message,
  }
}

/// A body generator's path as a plan path: `$.items[0].id` is `$.request.body.items[0].id`.
fn body_target(key: &DocPath) -> String {
  let path = key.to_string();
  format!("$.request.body{}", path.strip_prefix('$').unwrap_or(&path))
}

/// A generated value as the text a path, header or query parameter carries.
fn text_of(value: &Value) -> String {
  match value {
    Value::String(text) => text.clone(),
    other => other.to_string(),
  }
}

/// The pact's own recorded response, in the same wire vocabulary [`request_parts`] uses — status,
/// headers, body. What a contract's recorded variant carries alongside the request (contract-file
/// spec §8.3: "its `parts` are the pact's request and response examples"), so an upgraded contract
/// holds the same evidence the pact did.
pub fn response_parts(response: &HttpResponse) -> Parts {
  let mut part: Part = Part::new();
  part.insert(
    "status".to_string(),
    SlotValue {
      content: Value::from(response.status),
      encoded: None,
      content_type: None,
    },
  );
  let headers: BTreeMap<String, Vec<String>> = response
    .headers
    .as_ref()
    .map(|map| {
      map
        .iter()
        .map(|(name, values)| (name.to_ascii_lowercase(), values.clone()))
        .collect()
    })
    .unwrap_or_default();
  if !headers.is_empty() {
    part.insert("headers".to_string(), multi_map_slot(headers.into_iter()));
  }
  if let OptionalBody::Present(bytes, content_type, _) = &response.body {
    part.insert(
      "body".to_string(),
      SlotValue {
        content: Value::String(BASE64.encode(bytes)),
        encoded: Some("base64".to_string()),
        content_type: content_type.as_ref().map(ToString::to_string),
      },
    );
  }

  let mut parts: Parts = Parts::new();
  parts.insert("response".to_string(), part);
  parts
}

/// A reply's header slots as design 3.5's compiled plans resolve them: `$.<part>.headers.<lower-cased
/// name>`, the header's values as today's verifier reads them (`pact_verifier`'s `extract_headers`):
/// each field line the transport presented, split on commas when `pact_models` knows the header to be
/// a list (`parse_header`), and trimmed.
///
/// The wire form is `{name: [line, …]}` (component-interfaces spec §4's own worked example), and a line
/// may hold several of a list header's values. A header's rule applies to each value, as today's
/// (ADR 0082 decision 6), and `legacy:header-value` or `legacy:header-text` compares their join.
/// Layered over the generic [`parts_resolver`](crate::protocol) captures rather than replacing them:
/// `CapturedValues` resolves against the longest captured prefix, so these win for header paths and
/// change nothing else.
///
/// Permanently HTTP-shaped, like the rest of this module — v1–v4 pacts are HTTP documents by
/// specification, and the compiler that reads them says so in its own module docs.
pub fn header_captures(resolver: CapturedValues, parts: &Parts) -> CapturedValues {
  let mut resolver = resolver;
  for (part_name, slots) in parts {
    let Some(slot) = slots.get("headers") else {
      continue;
    };
    let Value::Object(headers) = &slot.content else {
      continue;
    };
    for (name, value) in headers {
      let lines = match value {
        Value::Array(lines) => lines.iter().map(header_text).collect::<Vec<_>>(),
        other => vec![header_text(other)],
      };
      let values = lines
        .iter()
        .flat_map(|line| pact_models::headers::parse_header(name, line))
        .map(RuntimeValue::String)
        .collect();
      resolver = resolver.capture(
        format!("$.{part_name}.headers.{}", name.to_ascii_lowercase()),
        RuntimeValue::Array(values),
      );
    }
  }
  resolver
}

/// A header value's text. A JSON string is its own contents; anything else a transport put in a
/// header slot is rendered rather than dropped, so a malformed slot produces a readable mismatch
/// instead of a silent absence.
fn header_text(value: &Value) -> String {
  match value {
    Value::String(text) => text.clone(),
    other => other.to_string(),
  }
}

fn text_slot(text: &str) -> SlotValue {
  SlotValue {
    content: Value::String(text.to_string()),
    encoded: None,
    content_type: None,
  }
}

/// `{name: [values…]}`, the shape the HTTP transport reads back for headers and query parameters.
fn multi_map_slot(entries: impl Iterator<Item = (String, Vec<String>)>) -> SlotValue {
  SlotValue {
    content: Value::Object(
      entries
        .map(|(name, values)| {
          (
            name,
            Value::Array(values.into_iter().map(Value::String).collect()),
          )
        })
        .collect(),
    ),
    encoded: None,
    content_type: None,
  }
}
