//! The bridge's answers, one request frame at a time (component-interfaces spec §3.1): the engine is the
//! only caller, and calls are serial, so the bridge holds one plugin and answers in order.
//!
//! - `component/hello` loads the plugin through pact-plugin-driver, as today's verifier would, installing
//!   it from the plugin index if it is missing (ADR 0106 decision 2), and answers with its catalogue
//!   translated ([`crate::catalogue`]). A plugin that cannot be loaded is `unavailable`, so the engine
//!   reports the declaration as one that did not load.
//! - `matcher/apply` of `<component>:compare-contents` compares a body through the plugin's content
//!   matcher ([`crate::compare`]), and of `<component>:generate-content` fills one through its content
//!   generator ([`crate::generate`]), and of `<component>:configure-contents` has the plugin configure an
//!   interaction's contents from what a test wrote ([`crate::configure`]). A plugin the call cannot reach is `unavailable`, and the bridge leaves
//!   once it has answered, so the engine's next call starts a new bridge and a new plugin (ADR 0108
//!   decision 3: out of process, the process is what is recreated).
//! - `matcher/apply` of `<component>:match-field` applies an interface version 2 plugin's field-level
//!   matching rule to one value, and of `<component>:generate-field` asks its field-level generator for one
//!   ([`crate::field`], ADR 0113).
//! - `generator/generate` of `<component>:generate-content` or `<component>:generate-field` is the same
//!   action asked as a generator a contract's shape names (ADR 0120): its `config` is the action's
//!   argument but for what the request's `context` gives, the provider-state values and the side asking.
//! - `transport/start`, `transport/prepare`, `transport/send` and `transport/stop` drive the plugin's
//!   transport (ADR 0111, ADR 0114): the plugin prepares the request, which the engine's hooks may change,
//!   and the send has it verify the interaction. The reply is its verdict, which `matcher/apply` of
//!   `<component>:verdict` reads ([`crate::transport`]).
//! - `transport/start` in the serve role starts the plugin's own mock with the interactions it serves, and
//!   `transport/stop` asks the plugin what the mock found, shuts it down, and replies with the verdict
//!   ([`crate::transport`], ADR 0117).
//! - `component/shutdown` is answered and changes nothing: the plugin lives as long as the bridge's
//!   stdin, the binding's lease on life, because the engine may start another instance at any time.

use crate::catalogue::{self, Entry, Plugin};
use crate::compare::{self, Arguments};
use crate::configure;
use crate::error::ComponentError;
use crate::field;
use crate::generate;
use crate::transport::{self, Endpoint, Exchange};
use itertools::Either;
use pact_models::pact::Pact;
use pact_models::v4::interaction::V4Interaction;
use pact_models::v4::pact::V4Pact;
use pact_plugin_driver::call_chain;
use pact_plugin_driver::catalogue_manager::{
  self, CatalogueEntry, CatalogueEntryProviderType, CatalogueEntryType,
};
use pact_plugin_driver::mock_server::{MockServerConfig, MockServerDetails};
use pact_plugin_driver::plugin_manager;
use pact_plugin_driver::plugin_models::PluginDependency;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::panic::RefUnwindSafe;
use tokio::runtime::Runtime;

/// The plugin a bridge was started for: its arguments (ADR 0106 decision 3).
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
  pub name: String,
  /// `None` is the newest installed (ADR 0118 decision 7).
  pub version: Option<String>,
}

pub struct Bridge {
  wanted: Result<Wanted, String>,
  runtime: Runtime,
  loaded: Option<Loaded>,
  /// Set when the plugin could not be reached: the bridge answers that call, and then leaves.
  gone: Cell<bool>,
  /// Each drive instance the engine started, by its id: the plugin transport's kind, and where it sends.
  instances: RefCell<BTreeMap<String, (String, Endpoint)>>,
  /// Each serve instance, by its id: the plugin transport's kind, and the plugin's mock.
  mocks: RefCell<BTreeMap<String, (String, MockServerDetails)>>,
}

struct Loaded {
  plugin: Plugin,
  entries: Vec<CatalogueEntry>,
  hello: Value,
}

impl Bridge {
  /// `wanted` is what the command line named, or why it named nothing usable: an error the handshake
  /// answers with, so the engine reports it against the declaration rather than as a process that died.
  pub fn new(wanted: Result<Wanted, String>, runtime: Runtime) -> Bridge {
    Bridge {
      wanted,
      runtime,
      loaded: None,
      gone: Cell::new(false),
      instances: RefCell::new(BTreeMap::new()),
      mocks: RefCell::new(BTreeMap::new()),
    }
  }

  /// Whether the plugin is gone, so the bridge should leave after the answer it has just given.
  pub fn gone(&self) -> bool {
    self.gone.get()
  }

  /// The response frame for one request frame's bytes.
  pub fn answer(&mut self, bytes: &[u8]) -> Value {
    let frame: Value = match serde_json::from_slice(bytes) {
      Ok(frame) => frame,
      Err(err) => {
        return response(
          "",
          Err(ComponentError::protocol(
            "malformed-frame",
            format!("the frame is not JSON: {err}"),
          )),
        );
      }
    };
    let id = frame.get("id").and_then(Value::as_str).unwrap_or_default();
    let op = frame.get("op").and_then(Value::as_str);
    let body = frame.get("body").filter(|body| body.is_object());
    match (frame.get("type").and_then(Value::as_str), op, body) {
      (Some("request"), Some(op), Some(body)) => response(id, self.call(op, body)),
      _ => response(
        id,
        Err(ComponentError::protocol(
          "malformed-frame",
          "a request frame needs type 'request', a string 'op' and an object 'body'",
        )),
      ),
    }
  }

  fn call(&mut self, op: &str, body: &Value) -> Result<Value, ComponentError> {
    if op == "component/hello" {
      return self.hello(body);
    }
    let Some(loaded) = &self.loaded else {
      return Err(ComponentError::protocol(
        "handshake-required",
        format!("'{op}' before component/hello"),
      ));
    };
    match op {
      "component/shutdown" => Ok(json!({})),
      "matcher/apply" => self.apply(loaded, body),
      "generator/generate" => self.generate(loaded, body),
      "transport/start" => self.start(loaded, body),
      "transport/stop" => self.stop(loaded, body),
      "transport/prepare" => self.prepare(loaded, body),
      "transport/send" => self.send(loaded, body),
      _ => Err(
        ComponentError::protocol(
          "operation-unsupported",
          format!(
            "the bridge for the pact plugin '{}' does not implement '{op}'",
            loaded.plugin.name
          ),
        )
        .with("op", op),
      ),
    }
  }

  fn hello(&mut self, body: &Value) -> Result<Value, ComponentError> {
    let offered = body
      .get("component-protocol-versions")
      .and_then(Value::as_array)
      .is_some_and(|versions| {
        versions
          .iter()
          .any(|v| v.as_u64() == Some(catalogue::PROTOCOL_VERSION))
      });
    if !offered {
      return Err(
        ComponentError::protocol(
          "protocol-version-unsupported",
          "janus-plugin-bridge speaks component protocol 1 only",
        )
        .with("supported", json!([catalogue::PROTOCOL_VERSION])),
      );
    }
    if let Some(loaded) = &self.loaded {
      return Ok(loaded.hello.clone());
    }
    let wanted = self.wanted.clone().map_err(ComponentError::unavailable)?;
    let dependency = PluginDependency {
      name: wanted.name.clone(),
      version: wanted.version.clone(),
      dependency_type: Default::default(),
    };
    let plugin = self
      .runtime
      .block_on(plugin_manager::load_plugin(&dependency))
      .map_err(|err| {
        let error = match &wanted.version {
          Some(version) => ComponentError::unavailable(format!(
            "the pact plugin '{}' version {version} could not be loaded",
            wanted.name
          ))
          .with("version", version.as_str()),
          None => {
            ComponentError::unavailable(format!("the pact plugin '{}' could not be loaded", wanted.name))
          }
        };
        error.with("plugin", wanted.name.as_str()).caused_by(&err)
      })?;
    let manifest = plugin.manifest;
    let entries: Vec<CatalogueEntry> = catalogue_manager::all_entries()
      .into_iter()
      .filter(|entry| {
        entry.provider_type == CatalogueEntryProviderType::PLUGIN
          && entry.plugin.as_ref().is_some_and(|p| p.name == manifest.name)
      })
      .collect();
    let plugin = Plugin {
      name: manifest.name.clone(),
      version: manifest.version.clone(),
      interface_version: manifest.plugin_interface_version,
    };
    let translated: Vec<Entry> = entries
      .iter()
      .map(|entry| Entry {
        kind: entry.entry_type.to_string(),
        key: entry.key.clone(),
        values: entry
          .values
          .iter()
          .map(|(k, v)| (k.clone(), v.clone()))
          .collect::<BTreeMap<_, _>>(),
      })
      .collect();
    let hello = catalogue::handshake(&plugin, &translated);
    tracing::debug!(plugin = %plugin.name, version = %plugin.version, %hello, "plugin loaded");
    self.loaded = Some(Loaded {
      plugin,
      entries,
      hello: hello.clone(),
    });
    Ok(hello)
  }

  /// `transport/start` (spec §5.1): a drive instance of one of the plugin's transports, sending where its
  /// options say (ADR 0111 decision 4), or a serve instance, the plugin's own mock.
  fn start(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let id = instance(body)?;
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or_default();
    if transport_entry(loaded, kind).is_none() {
      return Err(
        ComponentError::invalid_config(format!(
          "the pact plugin '{}' has no transport '{kind}'",
          loaded.plugin.name
        ))
        .with("kind", kind),
      );
    }
    match body.get("role").and_then(Value::as_str).unwrap_or_default() {
      "drive" => {}
      "serve" => return self.serve(loaded, id, kind, body),
      role => {
        return Err(
          ComponentError::invalid_config(format!("a transport has no '{role}' role")).with("role", role),
        );
      }
    }
    let endpoint = Endpoint::read(body.get("options"))?;
    let descriptor = endpoint.descriptor();
    self
      .instances
      .borrow_mut()
      .insert(id.to_string(), (kind.to_string(), endpoint));
    Ok(json!({ "endpoint": descriptor }))
  }

  /// Starts the plugin's mock for what a serve instance serves (ADR 0117 decision 5), as `pact_ffi`'s mock
  /// server manager starts one: the whole pact and no TLS, with any `transport-config` as the test context's,
  /// as pact-jvm starts one (ADR 0118 decision 8). It is the plugin process that configured the
  /// interactions, since a plugin may serve what it remembers of them.
  fn serve(&self, loaded: &Loaded, id: &str, kind: &str, body: &Value) -> Result<Value, ComponentError> {
    let pact = transport::mock_pact(body.get("exchanges"))?;
    let address = transport::listen(body.get("options"))?;
    let context = transport::mock_context(body.get("options"))?;
    let entry = transport_entry(loaded, kind)
      .ok_or_else(|| ComponentError::internal(format!("the transport '{kind}' left the catalogue")))?;
    let config = MockServerConfig {
      output_path: None,
      host_interface: Some(address.ip().to_string()),
      port: address.port().into(),
      tls: false,
    };
    let plugin = &loaded.plugin;
    let started = self.runtime.block_on(plugin_manager::start_mock_server_v2(
      entry,
      pact.boxed(),
      config,
      context,
    ));
    match started {
      Ok(mock) => {
        let endpoint = json!({
          "host": address.ip().to_string(), "port": mock.port, "base-url": mock.base_url
        });
        self
          .mocks
          .borrow_mut()
          .insert(id.to_string(), (kind.to_string(), mock));
        Ok(json!({ "endpoint": endpoint }))
      }
      Err(err) if compare::unreachable(&err) => Err(self.lost(plugin, err)),
      Err(err) => Err(failed(plugin, kind, "Failed to start the mock server", &err)),
    }
  }

  /// `transport/stop`: a serve instance's mock is asked what it found, and then shut down (ADR 0117 decision
  /// 5). Some plugins forget it once they are, and some say so only then, so what either answers counts.
  fn stop(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let id = instance(body)?;
    self.instances.borrow_mut().remove(id);
    let Some((kind, mock)) = self.mocks.borrow_mut().remove(id) else {
      return Ok(json!({}));
    };
    let plugin = &loaded.plugin;
    let found = self
      .runtime
      .block_on(plugin_manager::get_mock_server_results(&mock));
    // Whatever it answered, the mock is not left running.
    let shutdown = self.runtime.block_on(plugin_manager::shutdown_mock_server(&mock));
    let results = found.and_then(|found| {
      let shutdown = shutdown?;
      Ok(if found.is_empty() { shutdown } else { found })
    });
    match results {
      Ok(results) => Ok(transport::replied(transport::mock_verdict(&results))),
      Err(err) if compare::unreachable(&err) => Err(self.lost(plugin, err)),
      Err(err) => Err(failed(
        plugin,
        &kind,
        "Failed to get the mock server's results",
        &err,
      )),
    }
  }

  /// `transport/prepare` (ADR 0114): the plugin prepares the request from the pact, handed the context
  /// today's verifier builds, and the instance's headers are added to its metadata. What it answers is what
  /// the engine's `before-request` hooks see.
  fn prepare(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let driven = self.driven(loaded, body, "parts")?;
    let plugin = &loaded.plugin;
    match self
      .runtime
      .block_on(plugin_manager::prepare_validation_for_interaction(
        driven.entry,
        &driven.pact,
        driven.interaction.as_ref(),
        &driven.context,
      )) {
      Ok(data) => Ok(transport::request_parts(&data, &driven.endpoint.headers)),
      Err(err) if compare::unreachable(&err) => Err(self.lost(plugin, err)),
      Err(err) => Err(failed(
        plugin,
        &driven.kind,
        "Failed to prepare interaction for verification",
        &err,
      )),
    }
  }

  /// `transport/send`: the plugin verifies the interaction with the prepared request, as the hooks left
  /// it, against the pact `prepare` was given, which comes with it as `prepared-from`. Its verdict is the
  /// reply (ADR 0111 decision 3), and its output the send's.
  fn send(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let driven = self.driven(loaded, body, "prepared-from")?;
    let data = transport::request_data(body.get("parts"))?;
    let plugin = &loaded.plugin;
    match self.runtime.block_on(plugin_manager::verify_interaction(
      driven.entry,
      &data,
      &driven.context,
      &driven.pact,
      driven.interaction.as_ref(),
    )) {
      Ok(result) => Ok(transport::reply(&result)),
      Err(err) if compare::unreachable(&err) => Err(self.lost(plugin, err)),
      Err(err) => Err(failed(
        plugin,
        &driven.kind,
        "Verification failed with an error",
        &err,
      )),
    }
  }

  /// The exchange a `prepare` or a `send` is for: its instance, and what the plugin builds it from and
  /// compares it with, read from the operation's `member`.
  fn driven<'a>(&self, loaded: &'a Loaded, body: &Value, member: &str) -> Result<Driven<'a>, ComponentError> {
    let id = instance(body)?;
    let Some((kind, endpoint)) = self.instances.borrow().get(id).cloned() else {
      return Err(
        ComponentError::invalid_config(format!("no transport instance '{id}' was started"))
          .with("instance", id),
      );
    };
    let entry = transport_entry(loaded, &kind)
      .ok_or_else(|| ComponentError::internal(format!("the transport '{kind}' left the catalogue")))?;
    let exchange = Exchange::read(body.get(member), member)?;
    let pact = exchange.v4_pact()?;
    let interaction = pact
      .interactions
      .iter()
      .find(|interaction| interaction.unique_key() == exchange.key)
      .map(|interaction| interaction.boxed_v4())
      .ok_or_else(|| {
        ComponentError::invalid_config(format!(
          "the request's pact has no interaction with the key '{}'",
          exchange.key
        ))
      })?;
    let context = endpoint.context(exchange.provider_state);
    Ok(Driven {
      kind,
      endpoint,
      entry,
      pact,
      interaction,
      context,
    })
  }

  fn apply(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let plugin = &loaded.plugin;
    let action = body.get("action").and_then(Value::as_str).unwrap_or_default();
    // A transport's verdict, read as one result per value (ADR 0111 decision 3).
    if action == plugin.verdict()
      && loaded
        .entries
        .iter()
        .any(|entry| entry.entry_type == CatalogueEntryType::TRANSPORT)
    {
      let values = body
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| ComponentError::invalid_config("matcher/apply has no 'values'"))?;
      let results = values
        .iter()
        .map(transport::verdict_result)
        .collect::<Result<Vec<_>, _>>()?;
      return Ok(json!({ "results": results }));
    }
    // A field-level rule or generator, one value at a time (ADR 0113).
    if plugin.field_level() && (action == plugin.match_field() || action == plugin.generate_field()) {
      return self.apply_field(loaded, action, body);
    }
    // Which catalogue entries the action is served by: a content matcher's or a content generator's.
    let configures = action == plugin.configure_contents();
    let (kind, served) = if configures || action == plugin.compare_contents() {
      ("content-matcher", "content matcher")
    } else if action == plugin.generate_content() {
      ("content-generator", "content generator")
    } else {
      ("", "")
    };
    let entries: Vec<Entry> = loaded
      .entries
      .iter()
      .filter(|entry| !kind.is_empty() && entry.entry_type.to_string() == kind)
      .map(|entry| Entry {
        kind: entry.entry_type.to_string(),
        key: entry.key.clone(),
        values: entry.values.clone().into_iter().collect(),
      })
      .collect();
    if entries.is_empty() {
      return Err(
        ComponentError::document(
          "unknown-action",
          format!(
            "the bridge for the pact plugin '{}' contributes no action '{action}'",
            plugin.name
          ),
        )
        .with("action", action),
      );
    }
    let values = body
      .get("values")
      .and_then(Value::as_array)
      .ok_or_else(|| ComponentError::invalid_config("matcher/apply has no 'values'"))?;
    let config = body.get("config");
    let content_type = if configures {
      configure::content_type(config)?
    } else if kind == "content-matcher" {
      Arguments::read(config)?.content_type
    } else {
      generate::Arguments::read(config)?.content_type
    };
    let entry = entries
      .iter()
      .find(|entry| {
        entry
          .content_types()
          .iter()
          .any(|pattern| catalogue::claims(pattern, &content_type))
      })
      .ok_or_else(|| {
        ComponentError::document(
          "unsupported-content-type",
          format!(
            "the pact plugin '{}' has no {served} for '{content_type}'",
            plugin.name
          ),
        )
        .with("content-type", content_type.as_str())
      })?;
    tracing::debug!(entry = %entry.key, %content_type, %action, "applying");
    let dependency = PluginDependency {
      name: plugin.name.clone(),
      version: Some(plugin.version.clone()),
      dependency_type: Default::default(),
    };
    let Some(instance) = plugin_manager::lookup_plugin(&dependency) else {
      return Err(self.lost(
        plugin,
        anyhow::anyhow!("the plugin driver no longer has it registered"),
      ));
    };
    let mut results = Vec::with_capacity(values.len());
    for value in values {
      let result = if configures {
        let request = configure::request(&content_type, value)?;
        match self.runtime.block_on(instance.configure_interaction(request)) {
          Err(err) if compare::unreachable(&err) => return Err(self.lost(plugin, err)),
          answer => configure::result(answer),
        }
      } else if kind == "content-matcher" {
        let arguments = Arguments::read(config)?;
        let request = arguments.request(&arguments.actual(value)?);
        match self.runtime.block_on(instance.compare_contents_with_chain(
          request,
          &call_chain::new_call_chain_id(),
          call_chain::default_deadline_ms(),
        )) {
          Err(err) if compare::unreachable(&err) => return Err(self.lost(plugin, err)),
          answer => compare::result(&compare::mismatches(answer)),
        }
      } else {
        let request = generate::Arguments::read(config)?.request(value)?;
        match self.runtime.block_on(instance.generate_content_with_chain(
          request,
          &call_chain::new_call_chain_id(),
          call_chain::default_deadline_ms(),
        )) {
          Err(err) if compare::unreachable(&err) => return Err(self.lost(plugin, err)),
          answer => generate::result(answer),
        }
      };
      results.push(result);
    }
    Ok(json!({ "results": results }))
  }

  /// `generator/generate` (component-interfaces spec §7.3, ADR 0120): one of the plugin's generators, asked
  /// as its action is. The example is the value under test: a body's octets, which the engine sends as a
  /// `MatchValue` (ADR 0120 decision 3), or a field's value, which it sends as itself. The action's argument
  /// is the generator's `config` with the exchange's provider-state values as its `test-context`, and for a
  /// field the side asking, which sets the plugin's test mode.
  fn generate(&self, loaded: &Loaded, body: &Value) -> Result<Value, ComponentError> {
    let plugin = &loaded.plugin;
    let generator = body.get("generator").and_then(Value::as_str).unwrap_or_default();
    let has = |kind: CatalogueEntryType| loaded.entries.iter().any(|entry| entry.entry_type == kind);
    let content = generator == plugin.generate_content() && has(CatalogueEntryType::CONTENT_GENERATOR);
    let field =
      plugin.field_level() && generator == plugin.generate_field() && has(CatalogueEntryType::GENERATOR);
    if !content && !field {
      return Err(
        ComponentError::document(
          "unknown-generator",
          format!(
            "the bridge for the pact plugin '{}' contributes no generator '{generator}'",
            plugin.name
          ),
        )
        .with("generator", generator),
      );
    }
    let context = body.get("context");
    let example = context
      .and_then(|context| context.get("example"))
      .cloned()
      .unwrap_or(Value::Null);
    let mut argument = match body.get("config") {
      None | Some(Value::Null) => serde_json::Map::new(),
      Some(Value::Object(config)) => config.clone(),
      Some(_) => {
        return Err(ComponentError::invalid_config(
          "a generator's config must be an object",
        ));
      }
    };
    if let Some(state) = context.and_then(|context| context.get("provider-state")) {
      argument.insert("test-context".to_string(), state.clone());
    }
    let value = if content {
      example
    } else {
      if let Some(side) = context.and_then(|context| context.get("side")) {
        argument.insert("side".to_string(), side.clone());
      }
      json!({ "content": example })
    };
    let applied = self.apply(
      loaded,
      &json!({
        "action": generator,
        "values": [value],
        "config": { "arguments": [Value::Object(argument)] },
      }),
    )?;
    let result = applied.pointer("/results/0").cloned().unwrap_or(Value::Null);
    match result.get("status").and_then(Value::as_str) {
      Some("value") => {
        let produced = &result["value"];
        let mut value = json!({ "content": produced.get("value").cloned().unwrap_or(Value::Null) });
        if let Some(encoded) = produced.get("encoded") {
          value["encoded"] = encoded.clone();
        }
        Ok(json!({ "value": value }))
      }
      _ => Err(
        ComponentError::document(
          "generate-failed",
          result
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the plugin generated nothing")
            .to_string(),
        )
        .with("generator", generator),
      ),
    }
  }

  /// `match-field` or `generate-field` (ADR 0113): each value through the plugin's `MatchField` or
  /// `GenerateField`, its catalogue entry the one the rule or generator names.
  fn apply_field(&self, loaded: &Loaded, action: &str, body: &Value) -> Result<Value, ComponentError> {
    let plugin = &loaded.plugin;
    let matching = action == plugin.match_field();
    let (kind, entry_type) = if matching {
      ("matcher", CatalogueEntryType::MATCHER)
    } else {
      ("generator", CatalogueEntryType::GENERATOR)
    };
    let values = body
      .get("values")
      .and_then(Value::as_array)
      .ok_or_else(|| ComponentError::invalid_config("matcher/apply has no 'values'"))?;
    let config = body.get("config");
    let keys = loaded
      .entries
      .iter()
      .filter(|entry| entry.entry_type == entry_type)
      .map(|entry| entry.key.as_str());
    let (name, arguments) = if matching {
      let arguments = field::MatchArguments::read(config)?;
      (arguments.rule.clone(), Either::Left(arguments))
    } else {
      let arguments = field::GenerateArguments::read(config)?;
      (arguments.generator.clone(), Either::Right(arguments))
    };
    let Some(key) = field::entry_key(plugin, kind, keys, &name) else {
      // As today's verifier reports a rule no catalogue entry names: the value's failure, in its words.
      let message = format!(
        "Could not apply the '{name}' {} - the pact plugin '{}' registers no {kind} '{name}'",
        if matching { "matching rule" } else { "generator" },
        plugin.name
      );
      let result = json!({ "status": "error", "message": message });
      return Ok(json!({ "results": vec![result; values.len()] }));
    };
    tracing::debug!(%key, %action, "applying");
    let dependency = PluginDependency {
      name: plugin.name.clone(),
      version: Some(plugin.version.clone()),
      dependency_type: Default::default(),
    };
    let Some(instance) = plugin_manager::lookup_plugin(&dependency) else {
      return Err(self.lost(
        plugin,
        anyhow::anyhow!("the plugin driver no longer has it registered"),
      ));
    };
    let mut results = Vec::with_capacity(values.len());
    for value in values {
      let result = match &arguments {
        Either::Left(arguments) => {
          let request = arguments.request(key, value)?;
          let path = request.path.clone();
          match self.runtime.block_on(instance.match_field_with_chain(
            request,
            &call_chain::new_call_chain_id(),
            call_chain::default_deadline_ms(),
          )) {
            Err(err) if compare::unreachable(&err) => return Err(self.lost(plugin, err)),
            answer => field::match_result(&path, answer),
          }
        }
        Either::Right(arguments) => {
          let request = arguments.request(key, value)?;
          match self.runtime.block_on(instance.generate_field_with_chain(
            request,
            &call_chain::new_call_chain_id(),
            call_chain::default_deadline_ms(),
          )) {
            Err(err) if compare::unreachable(&err) => return Err(self.lost(plugin, err)),
            answer => field::generate_result(&name, answer),
          }
        }
      };
      results.push(result);
    }
    Ok(json!({ "results": results }))
  }

  /// The plugin could not be reached: the bridge's failure, never the provider's (ADR 0109 decision 6).
  fn lost(&self, plugin: &Plugin, err: anyhow::Error) -> ComponentError {
    self.gone.set(true);
    tracing::error!(plugin = %plugin.name, "the pact plugin could not be reached ({err:#}); the bridge will exit");
    ComponentError::unavailable(format!(
      "the pact plugin '{}' version {} could not be reached",
      plugin.name, plugin.version
    ))
    .with("plugin", plugin.name.as_str())
    .with("version", plugin.version.as_str())
    .caused_by(&err)
  }

  /// stdin has ended: the plugin goes with the bridge.
  pub fn shutdown(self) {
    if self.loaded.is_some() {
      plugin_manager::shutdown_plugins();
    }
    self.runtime.shutdown_background();
  }
}

/// One exchange of a plugin's transport ([`Bridge::driven`]).
struct Driven<'a> {
  kind: String,
  endpoint: Endpoint,
  entry: &'a CatalogueEntry,
  pact: V4Pact,
  interaction: Box<dyn V4Interaction + Send + Sync + RefUnwindSafe>,
  /// The context today's verifier hands the plugin.
  context: HashMap<String, Value>,
}

/// The instance a transport operation names (spec §3.4).
fn instance(body: &Value) -> Result<&str, ComponentError> {
  body
    .get("instance")
    .and_then(Value::as_str)
    .ok_or_else(|| ComponentError::invalid_config("a transport operation names its 'instance'"))
}

/// The plugin's catalogue entry for the transport `kind`.
fn transport_entry<'a>(loaded: &'a Loaded, kind: &str) -> Option<&'a CatalogueEntry> {
  loaded
    .entries
    .iter()
    .find(|entry| entry.entry_type == CatalogueEntryType::TRANSPORT && entry.key == kind)
}

/// The plugin answered a transport's exchange with a failure: the send's error, in today's verifier's
/// words, as a provider the HTTP transport cannot reach is its send's (ADR 0111 decision 2).
fn failed(plugin: &Plugin, kind: &str, what: &str, err: &anyhow::Error) -> ComponentError {
  ComponentError::transport_failed(what)
    .with("plugin", plugin.name.as_str())
    .with("kind", kind)
    .caused_by(err)
}

fn response(id: &str, result: Result<Value, ComponentError>) -> Value {
  match result {
    Ok(ok) => json!({ "type": "response", "id": id, "ok": ok }),
    Err(error) => json!({ "type": "response", "id": id, "error": error.to_json() }),
  }
}
