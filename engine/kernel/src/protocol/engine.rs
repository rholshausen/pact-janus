//! The top-level dispatcher: one `Engine` per pipe (engine-protocol spec §3), owning handshake
//! state and the session store. `dispatch` is pipe 3.3's entry point (native/in-process — "no
//! additional rules" beyond the call pipe itself) — JSON bytes in, JSON bytes out — deliberately
//! shaped so the subprocess and WASM pipes (§3.1–3.2) can wrap it later without changing it.

use super::background::{Background, SpawnError};
use super::broker::{self as broker_ops, CheckContracts, PublishContracts, PublishProviderShape};
use super::consumer_session::{
  AddInteraction, AddPactInteraction, Create, Finalise, ReportVariant, ServeVariant, StartTransport, Variants,
};
use super::contributions::{check_components, in_tree_actions};
use super::events::{Event, Poll, Stream};
use super::explain::{self, Explain, ExplainError};
use super::frame::{EngineError, RequestFrame, ResponseFrame};
use super::hello::{self, Hello};
use super::provider_shape_session::{
  Create as CreateRecording, DEFAULT_KIND as RECORDING_KIND, Evidence as RecordingEvidence,
  Finalise as FinaliseRecording, Observe, Session as RecordingSession,
};
use super::scope::Scope;
use super::session::{
  AddInteractionError, ServeVariantError, SessionStore, StartTransportError, TestVerdict, VariantsError,
};
use super::subsumption::{
  self as subsumption_ops, Check as SubsumptionCheck, Decide as SubsumptionDecide, SubsumptionError,
};
use super::verification::{self, Run, Target, Verify, VerifyError};
use crate::broker::BrokerClient;
use crate::component::{
  BoundHook, ComponentLoader, ContentComponent, ContentRegistry, HookComponent, HookPoints, InTree,
  InTreeMatcher, KindDeclarations, MatcherComponent, Start, Stop, TransportComponent,
};
use crate::contract::files::{self, ContractWriter};
use crate::hooks::ConfigLoader;
use crate::hooks::{ConfigError, HookInvoker, HookRunner, ScriptHooks};
use crate::legacy::upgrade;
use crate::redaction::{Redaction, SessionRedaction};
use crate::subsumption::CheckError;
use crate::variant::VariantError;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

pub struct Engine {
  hello_done: bool,
  /// Whether the host declared the `segments` capability in its hello (spec §2.7, ADR 0054): display
  /// text is then sent with its segments beside it.
  segments: bool,
  /// Whether the host declared the `contract-text` capability (ADR 0063): `finalise` and
  /// `upgrade/pact` then answer with `contract-text`, the contract's canonical bytes, in place of
  /// `contract`.
  contract_text: bool,
  /// Whether the host declared the `test-verdicts` capability (ADR 0064): the consumer sessions it
  /// creates require a report for every variant, and withhold the contract for a refused interaction.
  test_verdicts: bool,
  /// Set by `engine/shutdown` (spec §6): every later call is `engine-shut-down`, and a subprocess
  /// embedding exits once the shutdown response is written ([`Engine::is_shut_down`]).
  shut_down: bool,
  sessions: SessionStore,
  /// Transport components this embedding registered, by name (component-interfaces spec §3.4,
  /// design 2.6) — empty for a plain [`Engine::new`], which is a legitimate engine that simply
  /// answers `start-transport` with `component-unavailable`.
  transports: HashMap<String, Arc<dyn TransportComponent>>,
  /// What a transport kind declares, for a kind no registered transport serves (ADR 0094): the
  /// kernel's own `message`, and whatever [`Engine::register_kind`] adds, as the WASM engine adds
  /// `http`. A transport registered for a kind is what declares it.
  kinds: HashMap<String, KindDeclarations>,
  /// The content components compiled into this embedding, in precedence order. A session or run
  /// puts the components its project declared ahead of these ([`Scope`], plan task 8.1).
  content: ContentRegistry,
  /// How this embedding loads declared components, by source kind (component-interfaces spec
  /// §10.1, ADR 0013). Empty means `["in-tree"]` only: every declared component is
  /// `component-unavailable`, naming the loaders there are.
  loaders: Vec<Arc<dyn ComponentLoader>>,
  /// The components compiled in, by interface and name: what a requirement can be satisfied by
  /// without a declaration, and what a declaration may not reuse the name of (spec §2.4).
  in_tree: Vec<InTree>,
  /// Matchers compiled into this embedding (ADR 0057), whose actions every scope can run.
  matchers: Vec<InTreeMatcher>,
  next_transport: u64,
  /// Live event streams by id (spec §9.1), each belonging to the session whose work produces it.
  /// Registered when that work starts and removed when its terminal event is *delivered* —
  /// spec §9.1's "a stream ends when its final event has been delivered", which is why the
  /// registry, not the buffer, is where an ended stream stops being findable.
  streams: HashMap<String, Arc<Stream>>,
  next_stream: u64,
  /// Hook implementations this engine can run, by kind (lifecycle-hooks spec §8.5: an
  /// implementation is an embedding capability, exactly as a component loader is — ADR 0013).
  /// `script` is always here because the interpreter compiles with the engine (ADR 0015); `exec`
  /// and `http` are the embedding's to register, and an engine that was handed neither refuses a
  /// configuration naming them by name.
  hook_invokers: HashMap<String, Arc<dyn HookInvoker>>,
  /// Hook components this embedding registered, by name (`run: { kind: component }`).
  hook_components: HashMap<String, BoundHook>,
  /// Verification sessions by id (spec §7.3): one entry per run in flight. A run ends itself at
  /// its terminal event, so nothing here is released by a host operation — [`Engine::handle_poll`]
  /// prunes an entry when its stream's last event is delivered, which is the same edge spec §7.1
  /// makes the session end on.
  verifications: HashMap<String, Run>,
  next_verification: u64,
  /// Provider-shape recording sessions by id (spec §7.3's third kind, plan task 7.2). Ended by
  /// `provider-shape-session/finalise`, which is the only way one ends — there is nothing running
  /// behind it to end it on its own the way a verification run does.
  recordings: HashMap<String, RecordingSession>,
  next_recording: u64,
  /// The Pact Broker client, when this embedding registered one (ADR 0032): a native host
  /// capability, as the hook implementations are. With none, every broker-facing request is
  /// `component-unavailable` naming `broker`, and `engine/hello` declares no `broker` capability.
  broker: Option<Arc<dyn BrokerClient>>,
  /// The configuration loader, when this embedding registered one (ADR 0055): a native host
  /// capability, as the broker client is. With none, `config/load` is `component-unavailable` naming
  /// `config-loader`, and `engine/hello` declares no `config-loading` capability.
  config_loader: Option<Arc<dyn ConfigLoader>>,
  /// The contract file writer, when this embedding registered one (ADR 0065): a native host
  /// capability, as the configuration loader is. With none, `finalise`'s `write` is
  /// `component-unavailable` naming `contract-writer`, and `engine/hello` declares no
  /// `contract-writing` capability.
  contract_writer: Option<Arc<dyn ContractWriter>>,
  /// Broker sessions by id (spec §7.3's fourth kind): one publication each, ended at its terminal
  /// event as a verification session is, and pruned by [`Engine::handle_poll`] on the same edge.
  publications: HashMap<String, Run>,
  next_publication: u64,
  /// What runs work beside the frame stream, when this embedding registered it (ADR 0062): a
  /// transport's exchange loop, a verification run, a broker publication. With none, those three
  /// operations are `component-unavailable` naming `background`, and `engine/hello` declares no
  /// `background` capability.
  background: Option<Arc<dyn Background>>,
}

/// The version an in-tree component answers requirements with. In-tree components ship with the
/// engine and have no release line of their own yet, so they all claim the first major a contract
/// can require (component-interfaces spec §2.3).
const IN_TREE_VERSION: &str = "1.0.0";

impl Default for Engine {
  fn default() -> Self {
    Self::new()
  }
}

/// A `serve-variant` or `report-variant` failure as the engine error it answers with.
fn serve_variant_error(err: ServeVariantError, handle: &str, variant: &str) -> EngineError {
  match err {
    ServeVariantError::HandleNotFound => EngineError::handle_not_found(handle),
    ServeVariantError::VariantNotFound { selection } => EngineError::variant_not_found(variant, &selection),
    ServeVariantError::DeliveryUnsupported { kind } => EngineError {
      message: format!(
        "a '{kind}' transport is started in this session, and delivering an emissive interaction \
         through a transport is not built yet (staged plan S6.2); start none, and serve-variant \
         answers with the message for the test to use (ADR 0067)"
      ),
      ..EngineError::operation_unsupported("consumer-session/serve-variant")
    },
    ServeVariantError::MockStarted { kind } => EngineError {
      message: format!(
        "a '{kind}' mock is running in this session, and serves only the variants that were armed when \
         it started: call serve-variant for each '{kind}' interaction before start-transport, or report \
         one of the mock's variants to end it first (ADR 0117)"
      ),
      ..EngineError::operation_unsupported("consumer-session/serve-variant")
    },
  }
}

impl Engine {
  /// An engine with no components registered — `start-transport` always answers
  /// `component-unavailable`. What every test and the protocol skeleton used before plan task 4.5
  /// needed, and still all `consumer-session/*` operations short of a live exchange need.
  pub fn new() -> Self {
    Engine {
      hello_done: false,
      segments: false,
      contract_text: false,
      test_verdicts: false,
      shut_down: false,
      sessions: SessionStore::default(),
      transports: HashMap::new(),
      kinds: builtin_kinds(),
      content: ContentRegistry::new(),
      loaders: Vec::new(),
      in_tree: Vec::new(),
      matchers: Vec::new(),
      next_transport: 0,
      streams: HashMap::new(),
      next_stream: 0,
      hook_invokers: builtin_hook_invokers(),
      hook_components: HashMap::new(),
      verifications: HashMap::new(),
      next_verification: 0,
      recordings: HashMap::new(),
      next_recording: 0,
      broker: None,
      config_loader: None,
      contract_writer: None,
      publications: HashMap::new(),
      next_publication: 0,
      background: None,
    }
  }

  /// An engine wired to real components (plan task 4.5) — what an embedding (the CLI's subprocess
  /// binary, an SDK's native binding) builds so `start-transport` and the live exchange loop it
  /// drives have something to call. The kernel never depends on `transports`/`content`'s own
  /// crates (AGENTS.md's B3); this is the injection point that keeps it that way. The loop also
  /// needs [`Engine::register_background`], which this does not do (ADR 0062).
  pub fn with_components(
    transports: HashMap<String, Arc<dyn TransportComponent>>,
    content: Option<Arc<dyn ContentComponent>>,
  ) -> Self {
    let in_tree = transports
      .keys()
      .map(|name| InTree {
        interface: "transport".to_string(),
        name: name.clone(),
        version: IN_TREE_VERSION.to_string(),
      })
      .collect();
    let content = content
      .into_iter()
      .fold(ContentRegistry::new(), ContentRegistry::with);
    Engine {
      hello_done: false,
      segments: false,
      contract_text: false,
      test_verdicts: false,
      shut_down: false,
      sessions: SessionStore::default(),
      transports,
      kinds: builtin_kinds(),
      content,
      loaders: Vec::new(),
      in_tree,
      matchers: Vec::new(),
      next_transport: 0,
      streams: HashMap::new(),
      next_stream: 0,
      hook_invokers: builtin_hook_invokers(),
      hook_components: HashMap::new(),
      verifications: HashMap::new(),
      next_verification: 0,
      recordings: HashMap::new(),
      next_recording: 0,
      broker: None,
      config_loader: None,
      contract_writer: None,
      publications: HashMap::new(),
      next_publication: 0,
      background: None,
    }
  }

  /// Register a way of loading declared components (component-interfaces spec §10.1): the WASM
  /// loader lives in `engine/component-host`, because a kernel that builds for `wasm32-wasip2`
  /// cannot host WASM components (ADR 0013). It is listed in `engine/hello`'s `components.loaders`.
  pub fn register_component_loader(&mut self, loader: Arc<dyn ComponentLoader>) {
    self.loaders.push(loader);
  }

  /// Add an in-tree content component after those already registered, which are asked first: the
  /// built-in text component (ADR 0036) comes after JSON. Declare it with [`Self::declare_in_tree`]
  /// too, so `engine/hello` lists it and a requirement can name it.
  pub fn register_content(&mut self, component: Arc<dyn ContentComponent>) {
    self.content = std::mem::take(&mut self.content).with(component);
  }

  /// Name a component compiled into this embedding, so a requirement can be satisfied by it and a
  /// declaration cannot reuse its name (spec §2.3, §2.4). Transports passed to
  /// [`Engine::with_components`] are named already; a content component carries no name there.
  pub fn declare_in_tree(&mut self, interface: &str, name: &str, version: &str) {
    self.in_tree.push(InTree {
      interface: interface.to_string(),
      name: name.to_string(),
      version: version.to_string(),
    });
  }

  /// Add a matcher compiled into this embedding (ADR 0057): what runs `actions` when a plan reaches
  /// one, in every scope, as a declared component's matcher runs its own. It is declared in-tree
  /// under `name`, so a requirement naming it is satisfied and a declaration cannot take the name.
  /// The built-in HTTP component registers `http:status-class` this way.
  pub fn register_matcher(
    &mut self,
    name: &str,
    version: &str,
    actions: &[&str],
    matcher: Arc<dyn MatcherComponent>,
  ) {
    self.declare_in_tree("matcher", name, version);
    self.matchers.push(InTreeMatcher {
      name: name.to_string(),
      actions: actions.iter().map(|action| action.to_string()).collect(),
      matcher,
    });
  }

  /// Hold what a transport of `kind` declares, for an embedding with no transport for it (ADR 0094):
  /// a recording reads an observation of the kind through it, and a session redacts what it names a
  /// credential, as they would through the transport. It is not a transport: nothing is declared
  /// in-tree, and `start-transport` for the kind is still `component-unavailable`. A transport
  /// registered for the kind is what declares it, whatever is registered here.
  pub fn register_kind(&mut self, kind: &str, declarations: KindDeclarations) {
    self.kinds.insert(kind.to_string(), declarations);
  }

  /// What `kind` declares (ADR 0094 decision 2): the transport registered for it, else the kind
  /// registered. `None` for a kind nothing declares.
  fn kind_declarations(&self, kind: &str) -> Option<KindDeclarations> {
    match self.transports.get(kind) {
      Some(transport) => Some(KindDeclarations::of(transport.as_ref())),
      None => self.kinds.get(kind).cloned(),
    }
  }

  /// Load a scope's declared components (spec §10.3 steps 4–5).
  fn scope(&self, declarations: &[Value]) -> Result<Scope, EngineError> {
    Scope::resolve(
      declarations,
      &self.loaders,
      &self.in_tree,
      &self.content,
      &self.matchers,
    )
    .map_err(|unavailable| EngineError::component_unresolved(&unavailable))
  }

  /// Register a hook implementation this embedding can run (lifecycle-hooks spec §8.5). `exec` and
  /// `http` arrive this way because spawning a process and opening a socket are things the
  /// embedding can do and a kernel that must build for `wasm32-wasip2` cannot.
  pub fn register_hook_invoker(&mut self, kind: impl Into<String>, invoker: Arc<dyn HookInvoker>) {
    self.hook_invokers.insert(kind.into(), invoker);
  }

  /// Register the Pact Broker client (spec §8.3, §8.7, ADR 0032): what a `broker` source fetches
  /// with and `options.publish` publishes with. The native embeddings register one; the WASM
  /// artifact cannot, and says so by not declaring the `broker` capability.
  pub fn register_broker_client(&mut self, client: Arc<dyn BrokerClient>) {
    self.broker = Some(client);
  }

  /// Register the configuration loader (spec §8.8, ADR 0055): what `config/load` resolves a
  /// project's configuration file with. The native embeddings register one; the WASM artifact cannot.
  pub fn register_config_loader(&mut self, loader: Arc<dyn ConfigLoader>) {
    self.config_loader = Some(loader);
  }

  /// Register the contract file writer (spec §8.2, ADR 0065): what `finalise`'s `write` writes and
  /// merges through. The native embeddings register one; the WASM artifact cannot.
  pub fn register_contract_writer(&mut self, writer: Arc<dyn ContractWriter>) {
    self.contract_writer = Some(writer);
  }

  /// Register what runs work beside the frame stream (ADR 0062): a native embedding registers
  /// [`super::Threads`]. Without it, `consumer-session/start-transport`, `verification/verify` and
  /// `broker/publish-contracts` are `component-unavailable` naming `background`.
  pub fn register_background(&mut self, background: Arc<dyn Background>) {
    self.background = Some(background);
  }

  /// Register a hook component compiled into this embedding, answering `run: { kind: component,
  /// component: <name> }` at the `points` its handshake would declare (ADR 0121 decision 3): it may run
  /// and change only what they say, as a declared one may. It is declared in-tree under `name`, so a
  /// declaration cannot take the name.
  pub fn register_hook_component(
    &mut self,
    name: &str,
    version: &str,
    points: HookPoints,
    component: Arc<dyn HookComponent>,
  ) {
    self.declare_in_tree("hook", name, version);
    self
      .hook_components
      .insert(name.to_string(), BoundHook { component, points });
  }

  /// One frame in, one frame out (spec §4). Never panics: the dispatch boundary catches panics
  /// and converts them to `internal` (§10.1) — a panic reaching a caller would itself be a bug.
  ///
  /// Traced at `trace` rather than left to whatever byte-pipe binding wraps this (subprocess,
  /// WASM, native): this is the one place every pipe's frames pass through regardless of
  /// encoding, so it is the one place a `RUST_LOG=trace` capture of "what actually crossed the
  /// wire" can live without instrumenting each binding separately. The embedding installs the
  /// subscriber (this crate ships only the `tracing` facade); `janus-engine` is one such embedding.
  pub fn dispatch(&mut self, bytes: &[u8]) -> Vec<u8> {
    if tracing::enabled!(tracing::Level::TRACE) {
      tracing::trace!(frame = %loggable(bytes), "frame in");
    }
    let response = self.dispatch_bytes(bytes);
    let out = serde_json::to_vec(&response).expect("ResponseFrame is always representable as JSON");
    if tracing::enabled!(tracing::Level::TRACE) {
      tracing::trace!(frame = %loggable(&out), "frame out");
    }
    out
  }

  fn dispatch_bytes(&mut self, bytes: &[u8]) -> ResponseFrame {
    let raw: Value = match serde_json::from_slice(bytes) {
      Ok(v) => v,
      Err(err) => {
        return ResponseFrame::err(
          "",
          EngineError::malformed_frame(format!("frame body is not valid JSON ({err})")),
        );
      }
    };
    // Recovered defensively so a schema-violating frame still gets a correlated error where
    // possible (spec §4.4: an empty id means pipe-level, uncorrelatable).
    let id = raw
      .get("id")
      .and_then(Value::as_str)
      .unwrap_or_default()
      .to_string();
    if raw.get("type").and_then(Value::as_str) != Some("request") {
      return ResponseFrame::err(
        id,
        EngineError::malformed_frame("frame 'type' must be 'request' on this pipe"),
      );
    }

    let mut de = serde_json::Deserializer::from_slice(bytes);
    let request: RequestFrame = match serde_path_to_error::deserialize(&mut de) {
      Ok(request) => request,
      Err(err) => return ResponseFrame::err(id, EngineError::malformed_frame(err.to_string())),
    };

    match panic::catch_unwind(AssertUnwindSafe(|| self.dispatch_frame(request))) {
      Ok(response) => response,
      Err(_) => ResponseFrame::err(
        id,
        EngineError::internal("the engine encountered an internal error handling this request"),
      ),
    }
  }

  fn dispatch_frame(&mut self, request: RequestFrame) -> ResponseFrame {
    let RequestFrame { id, op, body, .. } = request;

    if self.shut_down {
      return ResponseFrame::err(id, EngineError::engine_shut_down());
    }
    if op != "engine/hello" && !self.hello_done {
      return ResponseFrame::err(id, EngineError::handshake_required());
    }

    match op.as_str() {
      "engine/hello" => self.handle_hello(id, body),
      "engine/shutdown" => self.handle_shutdown(id),
      "consumer-session/create" => self.handle_create(id, body),
      "consumer-session/add-interaction" => self.handle_add_interaction(id, body),
      "consumer-session/add-pact-interaction" => self.handle_add_pact_interaction(id, body),
      "consumer-session/variants" => self.handle_variants(id, body),
      "consumer-session/start-transport" => self.handle_start_transport(id, body),
      "consumer-session/serve-variant" => self.handle_serve_variant(id, body),
      "consumer-session/report-variant" => self.handle_report_variant(id, body),
      "consumer-session/finalise" => self.handle_finalise(id, body),
      "verification/verify" => self.handle_verify(id, body),
      "broker/publish-contracts" => self.handle_publish_contracts(id, body),
      "broker/publish-provider-shape" => self.handle_publish_provider_shape(id, body),
      "broker/check-contracts" => self.handle_check_contracts(id, body),
      "verification/explain" => self.handle_explain(id, body),
      "provider-shape-session/create" => self.handle_create_recording(id, body),
      "provider-shape-session/observe" => self.handle_observe(id, body),
      "provider-shape-session/finalise" => self.handle_finalise_recording(id, body),
      "subsumption/check" => self.handle_subsumption_check(id, body),
      "subsumption/decide" => self.handle_subsumption_decide(id, body),
      "upgrade/pact" => self.handle_upgrade(id, body),
      "config/load" => self.handle_config_load(id, body),
      "events/poll" => self.handle_poll(id, body),
      other => ResponseFrame::err(id, EngineError::operation_unsupported(other)),
    }
  }

  fn handle_hello(&mut self, id: String, body: Value) -> ResponseFrame {
    let hello: Hello = match parse_body(body) {
      Ok(hello) => hello,
      Err(err) => return ResponseFrame::err(id, err),
    };
    match hello::negotiate(&hello) {
      Some(_version) => {
        self.hello_done = true;
        self.segments = hello.wants_segments();
        self.contract_text = hello.wants_contract_text();
        self.test_verdicts = hello.reports_test_verdicts();
        let loaders: Vec<&str> = std::iter::once("in-tree")
          .chain(self.loaders.iter().map(|loader| loader.name()))
          .collect();
        ResponseFrame::ok(
          id,
          hello::result(
            &loaders,
            self.broker.is_some(),
            self.config_loader.is_some(),
            self.contract_writer.is_some(),
            self.background.is_some(),
          ),
        )
      }
      None => ResponseFrame::err(
        id,
        EngineError::protocol_version_unsupported(&[crate::PROTOCOL_VERSION]),
      ),
    }
  }

  /// `engine/shutdown` (spec §6): release every session, answer `ok: {}`, and go inert. Consumer
  /// sessions end with their transports stopped. A verification run in flight is left to finish on
  /// its own thread with nothing left to deliver its events to — a subprocess embedding's exit ends
  /// it, and a run has no host-visible resource to leak (spec §7.1).
  fn handle_shutdown(&mut self, id: String) -> ResponseFrame {
    self.sessions.end_all();
    self.streams.clear();
    self.verifications.clear();
    self.publications.clear();
    self.recordings.clear();
    self.shut_down = true;
    tracing::info!("engine/shutdown: all sessions released");
    ResponseFrame::ok(id, json!({}))
  }

  /// Whether `engine/shutdown` has been answered: a subprocess embedding exits once it has written
  /// that response (spec §6: "respond `ok: {}`, and then exit").
  pub fn is_shut_down(&self) -> bool {
    self.shut_down
  }

  fn handle_create(&mut self, id: String, body: Value) -> ResponseFrame {
    let create: Create = match parse_body(body) {
      Ok(create) => create,
      Err(err) => return ResponseFrame::err(id, err),
    };
    // Component-interfaces spec §10.3: a component that cannot be loaded fails the `create`, not
    // the first interaction that would have needed it.
    let scope = match self.scope(&create.config.components) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let chosen = match SessionRedaction::parse(create.config.redaction.as_ref(), "/config/redaction") {
      Ok(chosen) => chosen,
      Err(problems) => {
        let said: Vec<String> = problems
          .iter()
          .map(|problem| format!("{}: {}", problem.pointer, problem.message))
          .collect();
        let mut error = EngineError::malformed_frame(format!(
          "'config.redaction' names a path that is not one: {}",
          said.join("; ")
        ));
        error.details = Some(Box::new(json!({ "problems": problems })));
        return ResponseFrame::err(id, error);
      }
    };
    let redaction = self.redaction(Some(&scope), chosen);
    let plugin_bridge = create.config.plugin_bridge;
    let session = self.sessions.create(
      create.config.consumer,
      create.config.provider,
      create.config.policy,
      scope,
      redaction,
      self.test_verdicts,
    );
    if let Some(created) = self.sessions.get_mut(&session) {
      created.bridge_plugins(plugin_bridge);
    }
    if !create.events {
      return ResponseFrame::ok(id, json!({ "session": session }));
    }
    // Each arrival's outcome as an event (spec §9.6, staged plan S3.5), until `finalise`.
    let stream = self.open_stream();
    let stream_id = stream.id().to_string();
    if let Some(created) = self.sessions.get_mut(&session) {
      created.watch(stream);
    }
    ResponseFrame::ok(id, json!({ "session": session, "stream": stream_id }))
  }

  /// What the engine redacts in `scope` (ADR 0074): the credentials each kind declares, a transport
  /// the project declared ahead of the embedding's own, whether or not the embedding has its kind (ADR
  /// 0114 decision 6), a kind with no transport included (ADR 0094), and a session's own choices.
  fn redaction(&self, scope: Option<&Scope>, chosen: SessionRedaction) -> Redaction {
    let declared = scope.map(Scope::transports).unwrap_or_default();
    let kinds: std::collections::BTreeSet<&String> = self
      .transports
      .keys()
      .chain(self.kinds.keys())
      .chain(declared.iter().map(|(kind, _)| kind))
      .collect();
    kinds.into_iter().fold(Redaction::new(chosen), |redaction, kind| {
      let declared = match scope.and_then(|scope| scope.transport(kind)) {
        Some(transport) => Some(KindDeclarations::of(transport.as_ref())),
        None => self.kind_declarations(kind),
      };
      match declared {
        Some(declared) => redaction.with_credentials(kind, &declared.credential_members),
        None => redaction,
      }
    })
  }

  fn handle_add_interaction(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: AddInteraction = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    let error = match session.add_interaction(&req.interaction) {
      Ok(handle) => return ResponseFrame::ok(id, json!({ "handle": handle })),
      Err(AddInteractionError::Invalid(err)) => EngineError::interaction_invalid(&err.problems),
      Err(AddInteractionError::Unavailable(unavailable)) => EngineError::component_unresolved(&unavailable),
      Err(AddInteractionError::Component { component, error }) => {
        EngineError::component_failed(&component, &error)
      }
    };
    // A contract without this interaction would not be the suite's (ADR 0064 decision 4).
    session.record_refusal(&req.interaction, &error.code, &error.message);
    ResponseFrame::err(id, error)
  }

  /// `consumer-session/add-pact-interaction` (ADR 0066): a facade's builder calls, built and
  /// converted into the interaction specification `add-interaction` would have been handed, which
  /// everything after this point handles as one.
  fn handle_add_pact_interaction(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: AddPactInteraction = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    // Each plugin the steps use is loaded first, since they ask it (ADR 0115 decision 9).
    if let Err(error) = session.use_plugins(&crate::legacy::builder::plugin::wanted(&req.pact)) {
      let interaction = built_description(&req.pact);
      session.record_refusal(&interaction, &error.code, &error.message);
      return ResponseFrame::err(id, error);
    }
    let contributions = session.contributions();
    let bridges = crate::legacy::plugins::Bridges::read(contributions.capabilities());
    let plugins = crate::legacy::builder::Plugins {
      bridges: &bridges,
      actions: Some(contributions.as_ref()),
      consumer: &session.consumer.name,
      provider: &session.provider.name,
    };
    let built = crate::legacy::builder::interaction(&req.pact, &plugins);
    let (interaction, error) = match built {
      Err(problems) => (
        built_description(&req.pact),
        EngineError::interaction_invalid(&problems),
      ),
      Ok(built) => match session.add_converted_interaction(&built) {
        Ok(handle) if built.findings.is_empty() => return ResponseFrame::ok(id, json!({ "handle": handle })),
        Ok(handle) => return ResponseFrame::ok(id, json!({ "handle": handle, "findings": built.findings })),
        Err(AddInteractionError::Invalid(err)) => {
          (built.spec, EngineError::interaction_invalid(&err.problems))
        }
        Err(AddInteractionError::Unavailable(unavailable)) => {
          (built.spec, EngineError::component_unresolved(&unavailable))
        }
        Err(AddInteractionError::Component { component, error }) => {
          (built.spec, EngineError::component_failed(&component, &error))
        }
      },
    };
    // A contract without this interaction would not be the suite's (ADR 0064 decision 4).
    session.record_refusal(&interaction, &error.code, &error.message);
    ResponseFrame::err(id, error)
  }

  fn handle_variants(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Variants = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    match session.variants(&req.handle, req.policy.as_ref()) {
      Ok(result) => ResponseFrame::ok(id, result),
      Err(VariantsError::HandleNotFound) => {
        ResponseFrame::err(id, EngineError::handle_not_found(&req.handle))
      }
      Err(VariantsError::Component { component, error }) => {
        ResponseFrame::err(id, EngineError::component_failed(&component, &error))
      }
      Err(VariantsError::Variant(VariantError::InvalidPolicy(problems))) => {
        ResponseFrame::err(id, EngineError::invalid_policy(&problems))
      }
      Err(VariantsError::Variant(VariantError::BudgetExceeded {
        space,
        selected,
        budget,
        dimensions,
      })) => ResponseFrame::err(
        id,
        EngineError::variant_budget_exceeded(space, selected, budget, &dimensions),
      ),
    }
  }

  fn handle_start_transport(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: StartTransport = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    // A transport the session's project declared (plan task 8.3), ahead of the embedding's own.
    let component = session
      .transport(&req.transport)
      .or_else(|| self.transports.get(&req.transport).cloned());
    let hosts = component
      .as_ref()
      .is_some_and(|component| component.hosts(&req.transport));
    // ADR 0062: nothing could drive the transport, whichever one it is, unless it hosts its own mock,
    // which nothing drives (ADR 0117).
    let background = self.background.clone();
    if background.is_none() && !hosts {
      return ResponseFrame::err(id, EngineError::background_unavailable("serve a transport"));
    }
    let Some(component) = component else {
      return ResponseFrame::err(id, EngineError::component_unavailable(&req.transport));
    };
    self.next_transport += 1;
    let instance = format!("t-{}", self.next_transport);
    let started = match background {
      Some(background) if !hosts => session.start_transport(
        &req.transport,
        component,
        instance,
        req.options,
        background.as_ref(),
      ),
      _ => session.start_hosted(&req.transport, component, instance, req.options),
    };
    match started {
      Ok(endpoint) => ResponseFrame::ok(id, json!({ "endpoint": endpoint })),
      Err(StartTransportError::Component(err)) => {
        ResponseFrame::err(id, EngineError::component_failed(&req.transport, &err))
      }
      Err(StartTransportError::Spawn(err)) => ResponseFrame::err(id, EngineError::internal(err.to_string())),
      Err(StartTransportError::NothingArmed) => ResponseFrame::err(
        id,
        EngineError {
          message: format!(
            "a '{0}' mock is started with the variants it serves, and none is armed: call serve-variant \
             for each '{0}' interaction before start-transport (ADR 0117)",
            req.transport
          ),
          ..EngineError::operation_unsupported("consumer-session/start-transport")
        },
      ),
    }
  }

  fn handle_serve_variant(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: ServeVariant = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    match session.serve_variant(&req.handle, &req.variant) {
      Ok(None) => ResponseFrame::ok(id, json!({})),
      // An emissive interaction nothing delivers is handed to the host (ADR 0067 decision 5).
      Ok(Some(parts)) => ResponseFrame::ok(id, json!({ "parts": parts })),
      Err(err) => ResponseFrame::err(id, serve_variant_error(err, &req.handle, &req.variant)),
    }
  }

  /// `consumer-session/report-variant` (spec §8.2, ADR 0064): the test's verdict on one variant,
  /// answered with the variant's result.
  fn handle_report_variant(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: ReportVariant = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.sessions.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    let verdict = TestVerdict::new(req.status, req.reason);
    match session.report_variant(&req.handle, &req.variant, verdict) {
      Ok(result) => ResponseFrame::ok(id, json!({ "result": result })),
      Err(err) => ResponseFrame::err(id, serve_variant_error(err, &req.handle, &req.variant)),
    }
  }

  fn handle_finalise(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Finalise = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let write = match &req.write {
      None => None,
      Some(write) => match files::Mode::parse(write.mode.as_deref()) {
        Ok(mode) => Some((write.path.as_str(), mode)),
        Err(err) => return ResponseFrame::err(id, err),
      },
    };
    let Some(mut session) = self.sessions.end(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    // Closed first, so an exchange waiting for the host to drain the stream does not hold up the
    // transports stopping.
    session.close_events();
    session.stop_transports();
    // The session has ended either way: a `write` with no writer to do it is refused whether or not
    // there is a contract, so a host learns it from its first finalise.
    let writer = match (write, &self.contract_writer) {
      (Some(_), None) => return ResponseFrame::err(id, EngineError::component_unavailable(files::WRITER)),
      (Some((path, mode)), Some(writer)) => Some((path, mode, Arc::clone(writer))),
      (None, _) => None,
    };
    let results = session.results();
    // To a host that declared `test-verdicts`, what the session refused (ADR 0064 decision 4).
    let refused = session.refused().map(<[Value]>::to_vec);
    let answer = |mut answer: Value| {
      if let Some(refused) = &refused {
        answer["refused"] = Value::from(refused.clone());
      }
      answer
    };
    match session.contract() {
      // ADR 0065: the engine's host writes the file, merging into what it holds.
      Ok(Some(contract)) if writer.is_some() => {
        let (path, mode, writer) = writer.expect("matched");
        match writer.update(path, &mut |existing| {
          files::next_bytes(path, existing, &contract, mode)
        }) {
          Ok(()) => ResponseFrame::ok(id, answer(json!({ "results": results, "written": path }))),
          Err(err) => ResponseFrame::err(id, err),
        }
      }
      Ok(Some(contract)) if self.contract_text => match contract_text(&contract) {
        Ok(text) => ResponseFrame::ok(id, answer(json!({ "results": results, "contract-text": text }))),
        Err(err) => ResponseFrame::err(id, contract_error(err)),
      },
      // Serialised from the model, not via `Value`: a `Value` map sorts members, and the contract's
      // order is specified (contract-file spec §2.4 — `$format` first, then schema order).
      Ok(Some(contract)) => {
        #[derive(serde::Serialize)]
        struct Finalised<'a> {
          results: &'a [Value],
          contract: &'a crate::contract::Contract,
          #[serde(skip_serializing_if = "Option::is_none")]
          refused: Option<Vec<Value>>,
        }
        ResponseFrame::ok_serialized(
          id,
          &Finalised {
            results: &results,
            contract: &contract,
            refused,
          },
        )
      }
      Ok(None) => ResponseFrame::ok(id, answer(json!({ "results": results }))),
      Err(problems) => ResponseFrame::err(id, EngineError::contract_invalid(&problems)),
    }
  }

  /// `verification/verify` (spec §8.3): start a run and answer with its session and stream. Every
  /// failure *before* the run starts is an error here; everything after it is an event, which is
  /// spec §10.2's line ("a verification that ran and found mismatches is a successful operation")
  /// drawn in code.
  fn handle_verify(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Verify = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    // Spec §8.3: a broker source, a urls source (ADR 0053) and the publish option need a broker
    // client (ADR 0032), and an engine with none refuses each before anything starts.
    let from_broker = matches!(req.source.kind.as_str(), "broker" | "urls");
    let publish = match req.options.as_ref().and_then(|options| options.get("publish")) {
      None => None,
      Some(publish) => match serde_json::from_value::<verification::PublishOptions>(publish.clone()) {
        Ok(publish) => Some(publish),
        Err(err) => {
          return ResponseFrame::err(
            id,
            EngineError::malformed_frame(format!("options.publish: {err}")),
          );
        }
      },
    };
    let filter = match verification::Filter::from_options(req.options.as_ref()) {
      Ok(filter) => filter,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let client = self.broker.clone();
    if from_broker && client.is_none() {
      let what = match req.source.kind.as_str() {
        "urls" => "fetch pacts by URL",
        _ => "fetch pacts from a broker",
      };
      return ResponseFrame::err(id, EngineError::broker_unavailable(what));
    }
    if publish.is_some() && client.is_none() {
      return ResponseFrame::err(
        id,
        EngineError::broker_unavailable("publish verification results"),
      );
    }
    if publish.is_some() && !from_broker {
      return ResponseFrame::err(
        id,
        EngineError::malformed_frame(
          "options.publish needs a source of kind 'broker' or 'urls': an inline document has no link to publish to",
        ),
      );
    }
    let fetch = match req.source.fetch() {
      Ok(fetch) => fetch,
      Err(err) => return ResponseFrame::err(id, verify_error(err)),
    };
    // A broker's pacts are read and checked in the run, once fetched; an inline source's here.
    let contracts = if from_broker {
      Vec::new()
    } else {
      match verification::read_source(&req.source) {
        Ok(contracts) => contracts,
        Err(err) => return ResponseFrame::err(id, verify_error(err)),
      }
    };
    // ADR 0041: a filter naming an id none of them records is a typo, refused before anything runs.
    if let Err(err) = filter.check(&contracts) {
      return ResponseFrame::err(id, err);
    }

    // ADR 0062: the run goes on after `verify` answers, so nothing is loaded or started without
    // somewhere to run it. The request and its documents were checked first.
    let Some(background) = self.background.clone() else {
      return ResponseFrame::err(id, EngineError::background_unavailable("run a verification"));
    };
    // Component-interfaces spec §2.3: load what the project declared, then collect the union of
    // every interaction's requirements and fail the unsatisfiable ones — before any transport is
    // started and before any exchange runs.
    // ADR 0110 decision 6: a bridge for each pact plugin the documents name, when the host said how to
    // start one. A broker's pacts are declared for once they are fetched.
    let mut declarations = req.target.components.clone();
    declarations.extend(verification::bridge_declarations(
      &contracts,
      &req.target.components,
      req.options.as_ref(),
    ));
    let scope = match self.scope(&declarations) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    for source in &contracts {
      if let Err(unavailable) = source.check(&scope, &[]) {
        return ResponseFrame::err(id, EngineError::component_unresolved(&unavailable));
      }
    }

    // Every target transport is started before the run begins, so an unreachable or
    // misconfigured provider fails the *call* rather than arriving as a run that verified nothing.
    let mut targets = Vec::with_capacity(req.target.transports.len());
    // An optional binding no component provides yet is held, and the run starts it if one it loads does
    // (ADR 0111 decision 4).
    let mut held = Vec::new();
    for binding in &req.target.transports {
      let Some(component) = scope
        .transport(&binding.transport)
        .or_else(|| self.transports.get(&binding.transport).cloned())
      else {
        if binding.optional {
          held.push(binding.clone());
          continue;
        }
        stop_targets(&targets);
        return ResponseFrame::err(
          id,
          EngineError::component_unavailable(&format!("transport/{}", binding.transport)),
        );
      };
      self.next_transport += 1;
      let instance = format!("t-{}", self.next_transport);
      let started = component.start(Start {
        instance: instance.clone(),
        kind: binding.transport.clone(),
        role: "drive".to_string(),
        exchanges: Vec::new(),
        options: binding.options.clone(),
      });
      match started {
        Ok(started) => targets.push(Target {
          kind: binding.transport.clone(),
          component,
          instance,
          endpoint: started.endpoint,
        }),
        Err(error) => {
          stop_targets(&targets);
          return ResponseFrame::err(
            id,
            EngineError::component_failed(&format!("transport/{}", binding.transport), &error),
          );
        }
      }
    }

    self.next_verification += 1;
    let session = format!("vs-{}", self.next_verification);

    // Hooks are resolved and checked **before** the run starts (lifecycle-hooks spec §5.3, §11):
    // a configuration that could not be understood, or that names an implementation this embedding
    // cannot run, has no run to report into. Everything after this point is an outcome.
    let hooks = match &req.target.hooks {
      None => None,
      Some(document) => {
        // A broker source names its provider, and no consumer until the fetch; a urls source names
        // neither.
        let provider = match &fetch {
          Some(fetch) => fetch.provider().map(str::to_string),
          None => contracts.first().map(|source| source.provider().to_string()),
        };
        let run = json!({
          "id": session,
          // The parties as the first contract names them: a run over contracts with different
          // parties is a host's decision to mix them, and a hook that needs to tell them apart
          // reads `interaction` rather than this.
          "consumer": contracts.first().map(|source| json!({ "name": source.consumer() })),
          "provider": provider.map(|name| json!({ "name": name })),
        });
        // The embedding's hook components and the run's declared ones, whose names the scope has
        // already held apart (ADR 0121 decision 2).
        let mut components = self.hook_components.clone();
        components.extend(scope.hooks());
        match HookRunner::new(document, self.hook_invokers.clone(), components, run) {
          Ok(runner) => Some(runner),
          Err(err) => {
            stop_targets(&targets);
            return ResponseFrame::err(id, hook_config_error(err));
          }
        }
      }
    };

    let stream = self.open_stream();
    let targets = verification::Targets::new(
      targets,
      held,
      scope.transports(),
      req
        .target
        .transports
        .first()
        .and_then(|binding| binding.options.clone()),
      session.clone(),
    );
    let components = verification::RunComponents {
      content: scope.content(),
      contributions: scope.contributions(),
      redaction: self.redaction(Some(&scope), SessionRedaction::default()),
      recorded: scope.recorded(),
    };
    let sources = match (fetch, client) {
      (Some(fetch), Some(client)) => verification::Sources::Broker(Box::new(verification::BrokerFetch {
        client,
        fetch,
        require_pacts: req.source.require_pacts,
        scope,
        declared: declarations,
        options: req.options.clone(),
      })),
      _ => verification::Sources::Read(contracts),
    };
    // The run's report (ADR 0059), when its options ask: written as the events arrive.
    if let Some(report) = super::report::ReportOptions::from_options(req.options.as_ref()) {
      stream.observe(Box::new(super::report::Reporter::new(report, self.segments)));
    }
    let run = verification::start(
      sources,
      targets,
      components,
      hooks,
      req.options,
      filter,
      publish,
      Arc::clone(&stream),
      self.segments,
      background.as_ref(),
    );
    let run = match run {
      Ok(run) => run,
      Err(err) => {
        self.streams.remove(stream.id());
        return ResponseFrame::err(id, EngineError::internal(err.to_string()));
      }
    };
    let stream_id = run.stream.id().to_string();
    self.verifications.insert(session.clone(), run);
    ResponseFrame::ok(id, json!({ "session": session, "stream": stream_id }))
  }

  /// `broker/publish-contracts` (spec §8.7): check the contracts, start the publication in a broker
  /// session, and answer with the session and its stream. Every engine knows the operation; one
  /// with no broker client answers it by naming the component.
  fn handle_publish_contracts(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: PublishContracts = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(client) = self.broker.clone() else {
      return ResponseFrame::err(id, EngineError::broker_unavailable("publish contracts"));
    };
    let publication = match req.prepare() {
      Ok(publication) => publication,
      Err(err) => return ResponseFrame::err(id, err),
    };
    self.start_broker_session(id, "publish contracts", |stream, background| {
      broker_ops::start(client, publication, stream, background)
    })
  }

  /// `broker/publish-provider-shape` (spec §8.7, ADR 0093): read the shape, start its publication
  /// in a broker session, and answer with the session and its stream.
  fn handle_publish_provider_shape(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: PublishProviderShape = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(client) = self.broker.clone() else {
      return ResponseFrame::err(id, EngineError::broker_unavailable("publish a provider shape"));
    };
    let publication = match req.prepare() {
      Ok(publication) => publication,
      Err(err) => return ResponseFrame::err(id, err),
    };
    self.start_broker_session(id, "publish a provider shape", |stream, background| {
      broker_ops::start_shape(client, publication, stream, background)
    })
  }

  /// `broker/check-contracts` (spec §8.7, ADR 0093): read the contracts, start the check in a
  /// broker session, and answer with the session and its stream. The walk compares component
  /// operators with what `subsumption/check` compares them with.
  fn handle_check_contracts(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: CheckContracts = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(client) = self.broker.clone() else {
      return ResponseFrame::err(
        id,
        EngineError::broker_unavailable("check contracts against a broker"),
      );
    };
    let scope = match self.scope(&req.components) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let check = match req.prepare() {
      Ok(check) => check,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let comparers = broker_ops::Comparers {
      contributions: scope.contributions(),
      content: scope.registry().clone(),
    };
    self.start_broker_session(id, "check contracts against a broker", |stream, background| {
      broker_ops::start_check(client, check, comparers, stream, background)
    })
  }

  /// A broker session (spec §7.3): its work started in the background on a stream of its own, and
  /// answered with the session and the stream.
  fn start_broker_session(
    &mut self,
    id: String,
    what: &str,
    start: impl FnOnce(Arc<Stream>, &dyn Background) -> Result<Run, SpawnError>,
  ) -> ResponseFrame {
    let Some(background) = self.background.clone() else {
      return ResponseFrame::err(id, EngineError::background_unavailable(what));
    };
    self.next_publication += 1;
    let session = format!("bs-{}", self.next_publication);
    let stream = self.open_stream();
    let run = match start(Arc::clone(&stream), background.as_ref()) {
      Ok(run) => run,
      Err(err) => {
        self.streams.remove(stream.id());
        return ResponseFrame::err(id, EngineError::internal(err.to_string()));
      }
    };
    let stream_id = run.stream.id().to_string();
    self.publications.insert(session.clone(), run);
    ResponseFrame::ok(id, json!({ "session": session, "stream": stream_id }))
  }

  /// Allocate and register a stream for work a session is about to start (spec §9.1: ids are
  /// engine-assigned, opaque and scoped to their session). The caller keeps the returned handle to
  /// emit on; the engine keeps its twin so `events/poll` can find it.
  pub(crate) fn open_stream(&mut self) -> Arc<Stream> {
    self.next_stream += 1;
    let stream = Arc::new(Stream::new(format!("s-{}", self.next_stream)));
    self.streams.insert(stream.id().to_string(), Arc::clone(&stream));
    stream
  }

  /// `verification/explain` (spec §8.3): compile one interaction and return the plan's pretty text
  /// form, optionally the structured plan document.
  ///
  /// **A kernel operation precisely so no SDK builds its own** (the RFC). The three subjects a
  /// host can name are the three documents a plan is ever compiled from — an interaction
  /// specification, a Janus contract's interaction, a v1–v4 pact's interaction — and each is
  /// compiled by the *same* compiler the matching path uses, never a rendering-only imitation of
  /// it. `explain` of an *executed* plan is served by the event stream (spec §9), not here.
  fn handle_explain(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Explain = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    // The components a run would load, and the requirements a run would check (ADR 0050), with a
    // bridge for each pact plugin the subject names when the host said how to start one (ADR 0110).
    let mut declarations = req.components.clone();
    declarations.extend(explain::bridge_declarations(
      &req.interaction,
      &req.components,
      req.options.as_ref(),
    ));
    let scope = match self.scope(&declarations) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let plan = match explain::compile(&req.interaction, &scope) {
      Ok(plan) => plan,
      Err(err) => return ResponseFrame::err(id, explain_error(err)),
    };
    let want_plan = req
      .options
      .as_ref()
      .and_then(|options| options.get("plan"))
      .and_then(Value::as_bool)
      .unwrap_or(false);
    // Nothing an explanation shows repeats a credential (ADR 0074 decision 7).
    let redaction = self.redaction(Some(&scope), SessionRedaction::default());
    let secrets = explain::secrets(&req.interaction, req.values.as_ref(), &redaction);
    let mut result = json!({});
    let mut text = crate::plan::render_pretty_marked(&plan);
    text.map_texts(|text| secrets.scrub(text));
    super::display::put(&mut result, "text", &text, self.segments);
    if want_plan {
      result["plan"] = crate::plan::plan_json(&plan);
      secrets.scrub_json(&mut result["plan"]);
    }
    if let Some(values) = &req.values {
      let mut executed = match explain::execute(&plan, values, req.encoded.as_ref(), &scope) {
        Ok(executed) => executed,
        Err(err) => return ResponseFrame::err(id, explain_error(err)),
      };
      secrets.scrub_executed(&mut executed);
      let (status, mismatches) = crate::plan::outcome(&executed);
      result["executed"] = json!({
        "status": match status {
          crate::plan::Status::Matched => "matched",
          crate::plan::Status::Mismatched => "mismatched",
        },
        "mismatches": mismatches
          .iter()
          .map(|mismatch| super::wire::mismatch_json(mismatch, self.segments))
          .collect::<Vec<_>>(),
      });
      super::display::put(
        &mut result["executed"],
        "text",
        &crate::plan::render_executed_marked(&executed),
        self.segments,
      );
    }
    ResponseFrame::ok(id, result)
  }

  /// `upgrade/pact` (spec §8.4): a v1–v4 pact in, a Janus contract and its findings out.
  ///
  /// **Session-less on purpose** — conversion is pure document-in, document-out, so there is
  /// nothing to allocate and nothing to release. The findings are half the result, not a
  /// diagnostic channel: contract-file spec §8.1 requires the conversion to be honest rather than
  /// lossless, and a caller that ignored them would be reading only half of what it was told.
  /// `provider-shape-session/create` (spec §8.5): a recording session, which holds no transport,
  /// runs nothing, and is released by `finalise`. It reads what its kind declares (ADR 0086 decision
  /// 3, ADR 0094), so a kind nothing declares is `component-unavailable`.
  fn handle_create_recording(&mut self, id: String, body: Value) -> ResponseFrame {
    let create: CreateRecording = match parse_body(body) {
      Ok(create) => create,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let kind = create.kind.as_deref().unwrap_or(RECORDING_KIND).to_string();
    if self.kind_declarations(&kind).is_none() {
      return ResponseFrame::err(id, EngineError::component_unavailable(&kind));
    }
    let policy = create
      .policy
      .as_ref()
      .map(|policy| policy.resolve())
      .unwrap_or_default();
    self.next_recording += 1;
    let session = format!("r-{}", self.next_recording);
    self.recordings.insert(
      session.clone(),
      RecordingSession::new(create.provider, policy, kind),
    );
    ResponseFrame::ok(id, json!({ "session": session }))
  }

  /// `provider-shape-session/observe` (spec §8.5): one answer the provider produced, read as an
  /// arrival (ADR 0086 decision 3).
  fn handle_observe(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Observe = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let actions = in_tree_actions(&self.matchers);
    let Some(kind) = self
      .recordings
      .get(&req.session)
      .map(|session| session.kind_of(&req).to_string())
    else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    let Some(declarations) = self.kind_declarations(&kind) else {
      return ResponseFrame::err(id, EngineError::component_unavailable(&kind));
    };
    let Some(session) = self.recordings.get_mut(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    let warnings = match session.observe(&req, &declarations, Some(&self.content), &actions) {
      Ok(warnings) => warnings,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let (observations, interactions) = session.progress();
    let mut answer = json!({ "observations": observations, "interactions": interactions });
    if !warnings.is_empty() {
      answer["warnings"] = json!(warnings);
    }
    ResponseFrame::ok(id, answer)
  }

  /// `provider-shape-session/finalise` (spec §8.5): the shape the evidence adds up to, and the
  /// end of the session. With `write`, the engine's host writes it, merged with what every other
  /// source recorded (ADR 0086 decision 7).
  ///
  /// Unlike a consumer session's `finalise` there is no honesty rule to apply (contract spec
  /// §2.2): a contract is withheld when a variant failed because it is a claim about a passing
  /// test, while a provider shape claims only that these responses were produced. A recorder that
  /// withheld its document when something failed would be describing the tests, not the provider.
  fn handle_finalise_recording(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: FinaliseRecording = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(session) = self.recordings.remove(&req.session) else {
      return ResponseFrame::err(id, EngineError::session_not_found(&req.session));
    };
    if let Some(write) = &req.write {
      let Some(writer) = self.contract_writer.clone() else {
        return ResponseFrame::err(id, EngineError::component_unavailable(files::WRITER));
      };
      let provider = session.provider().to_string();
      let policy = session.policy();
      let entries = session.evidence();
      // The evidence file's lock is held from reading every source's counts until the shape they
      // add up to is written, so two sessions finishing at once write one after the other.
      let mut written_shape = None;
      let written = writer.update(&write.evidence, &mut |existing| {
        let mut evidence = RecordingEvidence::read(&write.evidence, existing, &provider)?;
        let shape = evidence.replace(&write.source, entries.clone(), policy);
        let mut bytes = serde_json::to_vec(&shape).map_err(|err| EngineError::internal(err.to_string()))?;
        written_shape = Some(shape);
        bytes.push(b'\n');
        writer.update(&write.path, &mut |_| Ok(bytes.clone()))?;
        let mut held = serde_json::to_vec(&evidence).map_err(|err| EngineError::internal(err.to_string()))?;
        held.push(b'\n');
        Ok(held)
      });
      #[derive(serde::Serialize)]
      struct Written<'a> {
        #[serde(rename = "provider-shape")]
        provider_shape: &'a crate::subsumption::ProviderShape,
        written: &'a str,
      }
      return match (written, written_shape) {
        (Ok(()), Some(shape)) => ResponseFrame::ok_serialized(
          id,
          &Written {
            provider_shape: &shape,
            written: &write.path,
          },
        ),
        (Ok(()), None) => ResponseFrame::err(
          id,
          EngineError::internal("the evidence was written and the shape was not"),
        ),
        (Err(err), _) => ResponseFrame::err(id, err),
      };
    }
    // Serialised from the model rather than via `Value`, for the reason `consumer-session/finalise`
    // gives: a `Value` map sorts members, and the document's order is the schema's.
    #[derive(serde::Serialize)]
    struct Finalised<'a> {
      #[serde(rename = "provider-shape")]
      provider_shape: &'a crate::subsumption::ProviderShape,
    }
    ResponseFrame::ok_serialized(
      id,
      &Finalised {
        provider_shape: &session.finish(),
      },
    )
  }

  /// `subsumption/check` (spec §8.6): one consumer contract against one provider shape. Errors
  /// are the document category's throughout — both inputs are documents a person authored or a
  /// tool wrote, and neither the walk nor the pairing has any machinery of its own to fail.
  fn handle_subsumption_check(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: SubsumptionCheck = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    // The components the project declares (ADR 0102), loaded as a run loads them.
    let scope = match self.scope(&req.components) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    match subsumption_ops::check(&req, &check_components(scope.contributions(), scope.registry())) {
      Ok((report, format)) => {
        let report = serde_json::to_value(&report).expect("a report always serializes");
        ResponseFrame::ok(id, json!({ "report": report, "format": format }))
      }
      Err(err) => ResponseFrame::err(id, subsumption_error(err)),
    }
  }

  /// `subsumption/decide` (spec §8.6): the reports, the verification results and the policy, as
  /// one `can-i-deploy` answer — and the text a person reads, rendered here so that two hosts
  /// printing the same decision print the same words (design 2.8 §6.4).
  fn handle_subsumption_decide(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: SubsumptionDecide = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    match subsumption_ops::decide(&req) {
      Ok((report, text)) => {
        let report = serde_json::to_value(&report).expect("a report always serializes");
        let mut result = json!({ "report": report });
        super::display::put(&mut result, "text", &text, self.segments);
        ResponseFrame::ok(id, result)
      }
      Err(err) => ResponseFrame::err(id, subsumption_error(err)),
    }
  }

  fn handle_upgrade(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: UpgradePact = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let pact = match crate::contract::text::document(&req.pact, "/pact") {
      Ok(pact) => pact,
      Err(problem) => return ResponseFrame::err(id, EngineError::document_invalid(&[problem])),
    };
    // ADR 0115 decision 7: which bodies, rules and transports are a plugin's is its bridge's to say, so
    // one is loaded for each plugin the pact names when the host said how to start one, and none otherwise.
    let declarations = req
      .options
      .plugin_bridge
      .as_ref()
      .map(|bridge| crate::legacy::plugins::document_declarations(&pact, &[], bridge))
      .unwrap_or_default();
    let scope = match self.scope(&declarations) {
      Ok(scope) => scope,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let options = upgrade::Options {
      exclude_pending: req.options.exclude_pending,
      redaction: self.redaction(Some(&scope), SessionRedaction::default()),
      bridges: crate::legacy::plugins::Bridges::read(scope.contributions().capabilities()),
    };
    match upgrade::pact_with("pact", &pact, &options) {
      Ok(upgraded) => {
        let findings = serde_json::to_value(&upgraded.findings).expect("Findings always serialize");
        if self.contract_text {
          return match contract_text(&upgraded.contract) {
            Ok(text) => ResponseFrame::ok(id, json!({ "contract-text": text, "findings": findings })),
            Err(err) => ResponseFrame::err(id, contract_error(err)),
          };
        }
        let contract = serde_json::to_value(&upgraded.contract).expect("Contract always serializes");
        ResponseFrame::ok(id, json!({ "contract": contract, "findings": findings }))
      }
      Err(err) => ResponseFrame::err(id, contract_error(err)),
    }
  }

  /// `config/load` (spec §8.8, ADR 0055): the registered loader resolves the file, or there is none
  /// to, and the answer says so by name. Whether `path` is absolute is the loader's to judge, since
  /// what makes a path absolute is the platform's, and the kernel reads no path.
  fn handle_config_load(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: ConfigLoad = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let Some(loader) = &self.config_loader else {
      return ResponseFrame::err(
        id,
        EngineError::component_unavailable(crate::hooks::loading::LOADER),
      );
    };
    match loader.load(&req.path) {
      Ok(config) => ResponseFrame::ok(id, json!({ "config": config })),
      Err(err) => ResponseFrame::err(id, err),
    }
  }

  /// `events/poll` (spec §9.4). Every named stream must be live: an unknown or ended id fails the
  /// whole call with `stream-not-found` rather than being skipped, because a host that mixed a
  /// stale id into its list would otherwise read "no events" as "not yet".
  fn handle_poll(&mut self, id: String, body: Value) -> ResponseFrame {
    let req: Poll = match parse_body(body) {
      Ok(req) => req,
      Err(err) => return ResponseFrame::err(id, err),
    };
    let mut streams = Vec::with_capacity(req.streams.len());
    for name in &req.streams {
      match self.streams.get(name) {
        Some(stream) => streams.push(Arc::clone(stream)),
        None => return ResponseFrame::err(id, EngineError::stream_not_found(name)),
      }
    }

    let max = req.max();
    let mut events: Vec<Event> = Vec::new();
    for stream in &streams {
      if events.len() >= max {
        break;
      }
      events.extend(stream.drain(max - events.len()));
    }

    // Long poll (spec §9.4: the engine MAY hold the response). Waiting on the first named stream
    // rather than all of them keeps this a single wait: a host long-polling several streams at
    // once still gets everything pending from all of them on the next pass below, and the wait is
    // a latency optimisation, never a delivery guarantee.
    if events.is_empty() && req.wait_ms > 0 {
      if let Some(first) = streams.first() {
        first.wait_for_event(Duration::from_millis(req.wait_ms));
      }
      for stream in &streams {
        if events.len() >= max {
          break;
        }
        events.extend(stream.drain(max - events.len()));
      }
    }

    // Delivery is what ends a stream (spec §9.1), so the registry is pruned here and not by the
    // producer — and spec §7.1's "a verification session ends automatically when its run reaches a
    // terminal event" is the same edge, so the session goes with it. Joining the run's thread here
    // is what makes "everything the session allocated is released" true rather than hopeful: by
    // the time a host reads `finished`, the run has already stopped its transports.
    let ended: Vec<String> = self
      .streams
      .iter()
      .filter(|(_, stream)| stream.ended())
      .map(|(id, _)| id.clone())
      .collect();
    for stream_id in &ended {
      self.streams.remove(stream_id);
      let sessions: Vec<String> = self
        .verifications
        .iter()
        .filter(|(_, run)| run.stream.id() == stream_id)
        .map(|(session, _)| session.clone())
        .collect();
      for session in sessions {
        if let Some(run) = self.verifications.remove(&session)
          && run.task.join().is_err()
        {
          tracing::error!(session = %session, "the verification run panicked");
        }
      }
      let publications: Vec<String> = self
        .publications
        .iter()
        .filter(|(_, run)| run.stream.id() == stream_id)
        .map(|(session, _)| session.clone())
        .collect();
      for session in publications {
        if let Some(run) = self.publications.remove(&session)
          && run.task.join().is_err()
        {
          tracing::error!(session = %session, "the publication panicked");
        }
      }
    }

    ResponseFrame::ok(id, json!({ "events": events }))
  }
}

/// A frame as the trace log shows it, with every credential taken out (spec §8.7: the engine never
/// repeats one in a log). A host's broker descriptor and a component declaration's source (ADR
/// 0052) carry them, so an `auth` member keeps its `kind` and nothing else, and a `url` loses any user information. The HTTP client options carry
/// a client certificate's private key, whose `key` is hidden, and a transport binding's options
/// carry headers for every request to the provider, today's `--header`, which is how a token is
/// usually passed, so their values are hidden (ADR 0035). A hook entry's `config`, and its `run`'s
/// `headers` and `env`, are where interpolated secrets land (lifecycle-hooks spec §7.3), so they are
/// hidden too, by the shape of an entry: an object with a `run` object. Bytes that are not JSON are
/// shown by their length, since nothing says what they hold.
fn loggable(bytes: &[u8]) -> String {
  fn redact(value: &mut Value) {
    match value {
      Value::Object(members) => {
        if members.get("run").is_some_and(Value::is_object) {
          if let Some(config) = members.get_mut("config") {
            *config = json!("***");
          }
          if let Some(Value::Object(run)) = members.get_mut("run") {
            for secrets in ["headers", "env"] {
              if let Some(Value::Object(values)) = run.get_mut(secrets) {
                values.values_mut().for_each(|value| *value = json!("***"));
              }
            }
          }
        }
        for (name, member) in members.iter_mut() {
          match (name.as_str(), member) {
            ("auth", Value::Object(auth)) => {
              for (field, secret) in auth.iter_mut() {
                if field != "kind" {
                  *secret = json!("***");
                }
              }
            }
            ("client-certificate", Value::Object(pair)) => {
              if let Some(key) = pair.get_mut("key") {
                *key = json!("***");
              }
            }
            ("transports", Value::Array(bindings)) => {
              for binding in bindings.iter_mut() {
                if let Some(Value::Object(headers)) = binding.pointer_mut("/options/headers") {
                  headers.values_mut().for_each(|value| *value = json!("***"));
                }
                redact(binding);
              }
            }
            ("url", Value::String(url)) => *url = crate::broker::without_userinfo(url),
            (_, member) => redact(member),
          }
        }
      }
      Value::Array(items) => items.iter_mut().for_each(redact),
      _ => {}
    }
  }
  match serde_json::from_slice::<Value>(bytes) {
    Ok(mut frame) => {
      redact(&mut frame);
      frame.to_string()
    }
    Err(_) => format!("<{} bytes that are not JSON>", bytes.len()),
  }
}

/// An operation's request body, governed by the operation's schema (spec §4.1): a body that
/// doesn't match it is `malformed-frame`, same as an envelope violation (§4.4).
fn parse_body<T: DeserializeOwned>(body: Value) -> Result<T, EngineError> {
  serde_path_to_error::deserialize(body).map_err(|err| EngineError::malformed_frame(err.to_string()))
}

/// `config/load`'s request body (spec §8.8, `schemas/v1/config.schema.json`).
#[derive(serde::Deserialize)]
struct ConfigLoad {
  path: String,
}

/// `upgrade/pact`'s request body (spec §8.4, `schemas/v1/upgrade.schema.json`).
#[derive(serde::Deserialize)]
struct UpgradePact {
  pact: Value,
  #[serde(default)]
  options: UpgradeOptions,
}

/// `upgrade/pact`'s `options`. A member this engine does not know is ignored (spec §2.2, rule 2).
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
struct UpgradeOptions {
  /// Leave pending interactions out of the contract (ADR 0051).
  #[serde(default)]
  exclude_pending: bool,
  /// How to start a bridge for each pact plugin the pact names (ADR 0115 decision 7), as a verification's
  /// option says it.
  #[serde(default)]
  plugin_bridge: Option<Value>,
}

/// A document that could not be read at all. Everything a *conversion* could not carry is a
/// finding, not an error (contract-file spec §8.1), so this covers exactly the window before the
/// conversion starts.
/// A contract's canonical bytes as the text `contract-text` carries (ADR 0063 decision 2): the whole
/// file, its trailing LF included. Canonical bytes are UTF-8 (contract-file spec §2.4).
fn contract_text(contract: &crate::contract::Contract) -> Result<String, crate::contract::ContractError> {
  let bytes = crate::contract::write_canonical(contract)?;
  Ok(String::from_utf8(bytes).expect("serde_json writes UTF-8"))
}

fn contract_error(err: crate::contract::ContractError) -> EngineError {
  use crate::contract::ContractError;
  match err {
    ContractError::NotAContract => EngineError::not_a_contract(0, None),
    ContractError::VersionUnsupported { format } => EngineError::not_a_contract(0, Some(&format)),
    ContractError::Invalid { problems } => EngineError::document_invalid(&problems),
  }
}

/// [`SubsumptionError`] as the protocol's error taxonomy (spec §10.2), following design 2.8 §8's
/// own table. Every arm is the `document` category: a subsumption check has no session, no
/// component and no run, so the only thing that can be wrong is one of the documents it was
/// handed — including the policy, which §8 puts under `contract-invalid` with positions.
pub(super) fn subsumption_error(err: SubsumptionError) -> EngineError {
  match err {
    SubsumptionError::Document { member, error } => EngineError::document_error(member, &error),
    SubsumptionError::Check(CheckError::InteractionInvalid { problems }) => {
      EngineError::interaction_invalid(&problems)
    }
    SubsumptionError::MismatchedProvider { contract, shape } => {
      EngineError::documents_mismatched(&contract, &shape)
    }
    SubsumptionError::Invalid { problems } => EngineError::contract_invalid(&problems),
  }
}

/// [`ExplainError`] as the protocol's error taxonomy: a subject kind the engine does not know is
/// an operation it does not have, and a document that will not parse is the user's to fix.
fn explain_error(err: ExplainError) -> EngineError {
  match err {
    ExplainError::KindUnsupported(kind) => {
      EngineError::operation_unsupported(&format!("verification/explain (subject kind: {kind})"))
    }
    ExplainError::Missing(member) => EngineError::malformed_frame(format!(
      "verification/explain: '{member}' is required for this subject kind"
    )),
    ExplainError::NoSuchInteraction { index, count } => EngineError::malformed_frame(format!(
      "verification/explain: no interaction at index {index}; the document has {count}"
    )),
    ExplainError::Invalid(problems) => EngineError::interaction_invalid(&problems),
    ExplainError::DocumentInvalid(problems) => EngineError::document_invalid(&problems),
    ExplainError::VariantNotRecorded { variant, recorded } => {
      EngineError::variant_not_recorded(std::slice::from_ref(&variant), &recorded)
    }
    ExplainError::NotReadable(message) => EngineError::malformed_frame(message),
    ExplainError::NeedsPlugins {
      plugins,
      why,
      message,
    } => EngineError::pact_plugin_refused(&plugins, why, message),
    ExplainError::Component { component, error } => EngineError::component_failed(&component, &error),
    ExplainError::Unavailable(unavailable) => EngineError::component_unresolved(&unavailable),
    ExplainError::Values(message) => EngineError::malformed_frame(format!("verification/explain: {message}")),
  }
}

/// [`VerifyError`] as the protocol's own error taxonomy (spec §10.2). Each arm is a different
/// remedy: a source the engine cannot read is the host using an operation it doesn't have, a
/// document that is not a contract is a user/authoring problem, and a transport is a component.
pub(super) fn verify_error(err: VerifyError) -> EngineError {
  match err {
    VerifyError::SourceUnsupported(kind) => {
      EngineError::operation_unsupported(&format!("verification/verify (source kind: {kind})"))
    }
    VerifyError::SourceIncomplete(message) => EngineError::malformed_frame(message),
    VerifyError::NotAContract { index, found } => EngineError::not_a_contract(index, found.as_deref()),
    VerifyError::ContractInvalid { problems } => EngineError::document_invalid(&problems),
  }
}

/// The kinds every engine declares, whatever embeds it (ADR 0094 decision 2): `message`, as
/// `produce-message` hooks produce one (ADR 0090 decision 3).
fn builtin_kinds() -> HashMap<String, KindDeclarations> {
  HashMap::from([(
    crate::hooks::points::PRODUCED_KIND.to_string(),
    super::provider_shape_session::produced_message(),
  )])
}

/// The implementations every engine has, whatever embeds it: exactly one, `script`, and that is
/// the property ADR 0015 chose QuickJS for — a scripted hook runs in the WASM component, the
/// subprocess and the native embedding alike, so a project's hooks are not a function of how its
/// engine happens to be hosted.
fn builtin_hook_invokers() -> HashMap<String, Arc<dyn HookInvoker>> {
  let mut invokers: HashMap<String, Arc<dyn HookInvoker>> = HashMap::new();
  invokers.insert("script".to_string(), Arc::new(ScriptHooks::new()));
  invokers
}

/// [`ConfigError`] as the protocol's taxonomy (lifecycle-hooks spec §11). Two different remedies:
/// a document the author must fix, and an engine that cannot run what the document asks for.
fn hook_config_error(err: ConfigError) -> EngineError {
  match err {
    ConfigError::Invalid(problems) => EngineError::hook_config_invalid(&problems),
    ConfigError::Unavailable {
      kind,
      hook,
      available,
      component: None,
    } => EngineError::hook_unavailable(&kind, &hook, &available),
    ConfigError::Unavailable {
      hook,
      available,
      component: Some(component),
      ..
    } => EngineError::hook_component_unavailable(&hook, &component, &available),
  }
}

/// Stop whatever was already started when a later target fails to start: a `verify` that returns
/// an error must leave nothing running (spec §7.1 — there is no session yet to release it).
fn stop_targets(targets: &[Target]) {
  for target in targets {
    let _ = target.component.stop(Stop {
      instance: target.instance.clone(),
    });
  }
}

/// The description `add-pact-interaction`'s steps gave the interaction, for naming a refused one (ADR 0064
/// decision 4): the last `upon_receiving`, as the FFI keeps the last.
fn built_description(pact: &Value) -> Value {
  let description = pact
    .get("steps")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter(|step| step.get("call").and_then(Value::as_str) == Some("upon_receiving"))
    .filter_map(|step| step.get("description").cloned())
    .next_back();
  match description {
    Some(description) => json!({ "description": description }),
    None => json!({}),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_logged_frame_carries_no_credential() {
    let frame = json!({
      "type": "request", "id": "r-1", "op": "broker/publish-contracts",
      "body": {
        "broker": { "url": "https://bob:hunter2@broker.example", "auth": { "kind": "basic", "username": "bob", "password": "hunter2" } },
        "nested": [{ "broker": { "url": "https://broker.example", "auth": { "kind": "bearer", "token": "s3cret" } } }]
      }
    });
    let logged = loggable(&serde_json::to_vec(&frame).unwrap());
    assert!(
      !logged.contains("hunter2") && !logged.contains("s3cret") && !logged.contains("bob"),
      "{logged}"
    );
    assert!(
      logged.contains(r#""kind":"basic""#) && logged.contains(r#""kind":"bearer""#),
      "{logged}"
    );
    assert!(logged.contains("https://broker.example"), "{logged}");
    assert_eq!(loggable(b"token=s3cret"), "<12 bytes that are not JSON>");
  }

  /// ADR 0052: a component declaration's registry credential is an `auth` member like a broker's,
  /// so its kind is logged and its secrets are not. The rest of the declaration still is.
  #[test]
  fn a_logged_frame_carries_no_registry_credential() {
    let frame = json!({
      "type": "request", "id": "r-1", "op": "verification/verify",
      "body": { "target": { "transports": [], "components": [
        { "name": "csv", "source": { "kind": "oci", "reference": "ghcr.io/acme/csv:1.0.0",
            "auth": { "kind": "basic", "username": "bob", "password": "hunter2" } } },
        { "name": "xml", "source": { "kind": "oci", "reference": "ghcr.io/acme/xml:1.0.0",
            "auth": { "kind": "bearer", "token": "s3cret" } } }
      ] } }
    });
    let logged = loggable(&serde_json::to_vec(&frame).unwrap());
    for secret in ["bob", "hunter2", "s3cret"] {
      assert!(!logged.contains(secret), "{secret} in {logged}");
    }
    for shown in [
      r#""kind":"basic""#,
      r#""kind":"bearer""#,
      "ghcr.io/acme/csv:1.0.0",
    ] {
      assert!(logged.contains(shown), "{shown} not in {logged}");
    }
  }

  /// ADR 0035: the HTTP client options carry a private key, and a transport binding's headers are
  /// how a provider's token is usually passed. Neither is logged; what is not secret still is.
  #[test]
  fn a_logged_frame_carries_no_client_key_or_provider_header_value() {
    let client = json!({ "tls": {
      "ca-certificates": ["-----BEGIN CERTIFICATE-----ca"],
      "client-certificate": { "certificate": "-----BEGIN CERTIFICATE-----mine", "key": "-----BEGIN PRIVATE KEY-----s3cret" }
    } });
    let frame = json!({
      "type": "request", "id": "r-1", "op": "verification/verify",
      "body": {
        "source": { "kind": "broker", "broker": { "url": "https://broker.example", "client": client } },
        "target": { "transports": [{ "transport": "http", "options": {
          "base-url": "https://provider.example",
          "headers": { "Authorization": "Bearer hunter2" },
          "client": client
        } }] }
      }
    });
    let logged = loggable(&serde_json::to_vec(&frame).unwrap());
    assert!(
      !logged.contains("s3cret") && !logged.contains("hunter2"),
      "{logged}"
    );
    assert!(
      logged.contains(r#""Authorization":"***""#) && logged.contains("BEGIN CERTIFICATE-----mine"),
      "{logged}"
    );
  }

  /// Lifecycle-hooks spec §7.3: a hook entry's `config`, `run.headers` and `run.env` are where the
  /// loader puts a project's secrets, and none is logged, nor the key in an `http` hook's client
  /// options or the user information in its URL (staged plan S1.9). What is not secret still is.
  #[test]
  fn a_logged_frame_carries_no_hook_secret() {
    let frame = json!({
      "type": "request", "id": "r-1", "op": "verification/verify",
      "body": { "target": { "transports": [], "hooks": { "version": 1, "hooks": {
        "before-request": [{
          "name": "sign",
          "run": { "kind": "exec", "command": "./sign", "env": { "SIGNING_KEY": "s3cret-env" } },
          "config": { "secret": "s3cret-config", "nested": { "token": "s3cret-nested" } },
          "changes": ["parts.request.headers"]
        }],
        "state-setup": [{
          "name": "states",
          "run": { "kind": "http", "url": "https://bob:s3cret-userinfo@provider.example/_pact/states",
                   "headers": { "Authorization": "Bearer s3cret-header" },
                   "client": { "tls": { "client-certificate": {
                     "certificate": "-----BEGIN CERTIFICATE-----mine", "key": "s3cret-key" } } } }
        }]
      } } } }
    });
    let logged = loggable(&serde_json::to_vec(&frame).unwrap());
    for secret in [
      "s3cret-env",
      "s3cret-config",
      "s3cret-nested",
      "s3cret-userinfo",
      "s3cret-header",
      "s3cret-key",
      "bob",
    ] {
      assert!(!logged.contains(secret), "{secret} in {logged}");
    }
    for shown in [
      r#""name":"sign""#,
      r#""command":"./sign""#,
      "SIGNING_KEY",
      "provider.example/_pact/states",
      "BEGIN CERTIFICATE-----mine",
    ] {
      assert!(logged.contains(shown), "{shown} not in {logged}");
    }
  }

  /// `events/poll` at the dispatch boundary. The stream's own guarantees (ordering, `seq`,
  /// backpressure) are [`super::events`]'s tests; these cover what only dispatch can show —
  /// the handshake gate, `stream-not-found` on either reason, and a stream id going invalid at
  /// the moment its terminal event is delivered.
  fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
    let request = json!({ "type": "request", "id": "r-1", "op": op, "body": body });
    let bytes = engine.dispatch(&serde_json::to_vec(&request).expect("a json! literal serializes"));
    serde_json::from_slice(&bytes).expect("dispatch always returns valid JSON")
  }

  fn engine_after_hello() -> Engine {
    let mut engine = Engine::new();
    let ok = send(
      &mut engine,
      "engine/hello",
      json!({ "protocol-versions": [1], "host": { "name": "t", "version": "0" }, "capabilities": {} }),
    );
    assert_eq!(ok["ok"]["protocol-version"], 1);
    engine
  }

  #[test]
  fn shutdown_releases_every_session_answers_ok_and_leaves_the_engine_inert() {
    let mut engine = engine_after_hello();
    let created = send(
      &mut engine,
      "consumer-session/create",
      json!({ "config": { "consumer": { "name": "c" }, "provider": { "name": "p" } } }),
    );
    let session = created["ok"]["session"].as_str().expect("session id").to_string();

    let shutdown = send(&mut engine, "engine/shutdown", json!({}));
    assert_eq!(
      shutdown["ok"],
      json!({}),
      "spec §6: respond ok: {{}} before exiting"
    );
    assert!(engine.is_shut_down());

    // Inert: every later call, the handshake included, is engine-shut-down — and the session it
    // released is not reachable through it.
    for (op, body) in [
      ("consumer-session/finalise", json!({ "session": session })),
      ("engine/hello", json!({ "protocol-versions": [1] })),
      ("engine/shutdown", json!({})),
    ] {
      let err = send(&mut engine, op, body);
      assert_eq!(err["error"]["code"], "engine-shut-down", "{op}");
    }
  }

  #[test]
  fn polling_before_the_handshake_is_a_protocol_error() {
    let mut engine = Engine::new();
    let err = send(&mut engine, "events/poll", json!({ "streams": ["s-1"] }));
    assert_eq!(err["error"]["code"], "handshake-required");
  }

  #[test]
  fn polling_an_unknown_stream_names_it() {
    let mut engine = engine_after_hello();
    let err = send(&mut engine, "events/poll", json!({ "streams": ["s-99"] }));
    assert_eq!(err["error"]["code"], "stream-not-found");
    assert_eq!(err["error"]["category"], "session");
    assert_eq!(err["error"]["details"]["stream"], "s-99");
  }

  #[test]
  fn one_stale_id_among_live_ones_fails_the_whole_call() {
    let mut engine = engine_after_hello();
    let stream = engine.open_stream();
    stream.emit("verification/started", json!({}));
    let id = stream.id().to_string();

    let err = send(&mut engine, "events/poll", json!({ "streams": [id, "s-99"] }));
    assert_eq!(err["error"]["code"], "stream-not-found");
    assert_eq!(err["error"]["details"]["stream"], "s-99");
  }

  #[test]
  fn events_are_drained_in_order_and_the_stream_id_dies_with_its_terminal_event() {
    let mut engine = engine_after_hello();
    let stream = engine.open_stream();
    let id = stream.id().to_string();
    stream.emit("verification/started", json!({ "contracts": 1 }));
    stream.emit("verification/interaction-result", json!({ "status": "verified" }));
    stream.finish("verification/finished", json!({ "status": "verified" }));

    let first = send(&mut engine, "events/poll", json!({ "streams": [&id], "max": 2 }));
    let events = first["ok"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["seq"], 1);
    assert_eq!(events[0]["kind"], "verification/started");
    assert_eq!(events[1]["seq"], 2);
    assert_eq!(events[0]["last"], false);

    let second = send(&mut engine, "events/poll", json!({ "streams": [&id] }));
    let events = second["ok"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["kind"], "verification/finished");
    assert_eq!(events[0]["last"], true);

    // Delivered, therefore over (spec §9.1) — the same answer as an id that never existed.
    let third = send(&mut engine, "events/poll", json!({ "streams": [&id] }));
    assert_eq!(third["error"]["code"], "stream-not-found");
  }

  #[test]
  fn an_empty_poll_is_success_not_an_error() {
    let mut engine = engine_after_hello();
    let stream = engine.open_stream();
    let id = stream.id().to_string();
    let ok = send(&mut engine, "events/poll", json!({ "streams": [id] }));
    assert_eq!(ok["ok"]["events"], json!([]));
  }

  #[test]
  fn a_long_poll_collects_what_a_producer_thread_emits_while_it_waits() {
    let mut engine = engine_after_hello();
    let stream = engine.open_stream();
    let id = stream.id().to_string();
    let producer = Arc::clone(&stream);
    let thread = std::thread::spawn(move || {
      std::thread::sleep(std::time::Duration::from_millis(20));
      producer.finish("verification/finished", json!({ "status": "verified" }));
    });

    let ok = send(
      &mut engine,
      "events/poll",
      json!({ "streams": [id], "wait-ms": 5_000 }),
    );
    thread.join().expect("producer thread panicked");
    let events = ok["ok"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["last"], true);
  }

  #[test]
  fn stream_ids_are_distinct_within_the_pipe() {
    let mut engine = engine_after_hello();
    let first = engine.open_stream().id().to_string();
    let second = engine.open_stream().id().to_string();
    assert_ne!(first, second);
  }
}
