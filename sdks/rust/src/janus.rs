//! The session primitives (behavioural spec 'janus', 'execute', 'finalise'). Every step here is one
//! protocol operation with the caller's values substituted in; the only thing this module decides is
//! *when*: one engine and one session per [`Janus`], which is to say per test suite.

use std::collections::HashMap;
use std::fmt::Display;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::engine::{Engine, FramePipe, SubprocessOptions, SubprocessPipe};
use crate::errors::{ContractWithheld, Error, VariantFailure, VariantsFailed};
use crate::generated::protocol::{
  AddInteractionResult, CreateResult, Event, FinaliseResult, InteractionResult, PollResult,
  ReportVariantResult, ServeVariantResult, StartTransportResult, VariantDescriptor, VariantsResult,
};
use crate::interaction::Interaction;
use crate::message::{Message, ReceivedMessage};

/// How often the session's stream is drained while a closure runs (behavioural spec 'execute').
const POLL_EVERY: Duration = Duration::from_millis(100);

/// A selected variant, exactly as `consumer-session/variants` described it (variant semantics spec §5).
#[derive(Clone, Debug, PartialEq)]
pub struct Variant(VariantDescriptor);

impl Variant {
  pub fn id(&self) -> &str {
    &self.0.id
  }

  /// The variant's label, or its id when it has none.
  pub fn label(&self) -> &str {
    self
      .0
      .extra
      .get("label")
      .and_then(Value::as_str)
      .unwrap_or(self.id())
  }

  /// The whole descriptor: its `assignment` and `origin` too (variant semantics spec §3.9).
  pub fn descriptor(&self) -> &VariantDescriptor {
    &self.0
  }

  /// `label [id]`, or the id alone when the label is the id, as a log line names it.
  pub fn display_name(&self) -> String {
    if self.label() == self.id() {
      self.id().to_string()
    } else {
      format!("{} [{}]", self.label(), self.id())
    }
  }
}

/// The started transport, as the closure sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mock {
  url: String,
  endpoint: Map<String, Value>,
}

impl Mock {
  /// The HTTP transport's `base-url`: where the consumer's client should point.
  pub fn url(&self) -> &str {
    &self.url
  }

  /// The transport's whole endpoint descriptor (engine-protocol spec §8.2), for anything beyond `url`.
  pub fn endpoint(&self) -> &Map<String, Value> {
    &self.endpoint
  }
}

/// What a closure's return says about its test: `()` passed, and a `Result` passed when it is `Ok`.
/// A closure that panics failed, as a test that panics does.
pub trait Verdict {
  /// `None` when the test passed; what it failed with otherwise.
  fn failure(self) -> Option<String>;
}

impl Verdict for () {
  fn failure(self) -> Option<String> {
    None
  }
}

impl<E: Display> Verdict for Result<(), E> {
  fn failure(self) -> Option<String> {
    self.err().map(|error| error.to_string())
  }
}

/// What `execute` takes: an [`Interaction`], whose closure is handed the [`Mock`], or a [`Message`],
/// whose closure is handed the [`ReceivedMessage`] (ADR 0068 decision 3).
pub trait Executable: sealed::Sealed {
  /// What each variant's closure is handed.
  type Handed;
  #[doc(hidden)]
  fn document(&self) -> Value;
  #[doc(hidden)]
  fn is_message(&self) -> bool;
  #[doc(hidden)]
  fn handed(begun: &Begun, served: &Value) -> Result<Self::Handed, Error>;
}

mod sealed {
  pub trait Sealed {}
  impl Sealed for crate::Interaction {}
  impl Sealed for crate::Message {}
}

impl Executable for Interaction {
  type Handed = Mock;
  fn document(&self) -> Value {
    self.build()
  }
  fn is_message(&self) -> bool {
    false
  }
  fn handed(begun: &Begun, _: &Value) -> Result<Mock, Error> {
    Ok(
      begun
        .mock
        .clone()
        .expect("an interaction's session has started its transport"),
    )
  }
}

impl Executable for Message {
  type Handed = ReceivedMessage;
  fn document(&self) -> Value {
    self.build()
  }
  fn is_message(&self) -> bool {
    true
  }
  /// An answer with no `parts` comes from an engine older than ADR 0067, and fails `execute` at once.
  fn handed(_: &Begun, served: &Value) -> Result<ReceivedMessage, Error> {
    let Some(parts) = served.get("parts") else {
      return Err(Error::Embedding(
        "the engine served a message with no parts: it predates ADR 0067, which this SDK needs; use the engine this SDK pins"
          .to_string(),
      ));
    };
    let parts: ServeVariantResult = serde_json::from_value(json!({ "parts": parts })).map_err(|e| {
      Error::Embedding(format!(
        "the engine's answer to 'consumer-session/serve-variant': {e}"
      ))
    })?;
    Ok(ReceivedMessage::received(&parts.parts))
  }
}

/// An interaction added to the session: what each of its variants' runs needs.
#[doc(hidden)]
pub struct Begun {
  description: String,
  handle: String,
  session: String,
  variants: Vec<Variant>,
  mock: Option<Mock>,
}

/// What `finalise` answers when it wrote a contract.
#[derive(Clone, Debug)]
pub struct Finalised {
  pub results: Vec<InteractionResult>,
  /// The file the contract was written to; `None` when no interaction was executed.
  pub contract_file: Option<PathBuf>,
}

/// One declared component (component-interfaces `component-config.schema.json`), as written.
pub type ComponentDeclaration = Map<String, Value>;

/// What starts a frame pipe other than the subprocess: [`Config::engine`].
pub(crate) type PipeFactory = Box<dyn FnMut() -> Result<Box<dyn FramePipe>, Error> + Send>;

/// Starts an engine over the pipe `factory` makes, else the subprocess `options` describe, and
/// shakes hands with it.
pub(crate) fn start_engine(
  factory: Option<&mut PipeFactory>,
  options: &SubprocessOptions,
) -> Result<Engine, Error> {
  let pipe = match factory {
    Some(pipe) => pipe()?,
    None => Box::new(SubprocessPipe::start(options)?) as Box<dyn FramePipe>,
  };
  Engine::start(pipe)
}

/// The `Janus` options beyond the consumer and the provider (behavioural spec 'janus').
#[derive(Default)]
pub struct Config {
  contract_dir: Option<PathBuf>,
  overwrite_contract: bool,
  components: Option<Vec<ComponentDeclaration>>,
  redaction: Option<Value>,
  engine: Option<PipeFactory>,
  subprocess: SubprocessOptions,
}

impl Config {
  /// Where the engine writes the contract at `finalise`. Default: `contracts` under the working
  /// directory. Several test binaries recording one consumer and provider merge into its one file.
  pub fn contract_dir(mut self, dir: impl Into<PathBuf>) -> Config {
    self.contract_dir = Some(dir.into());
    self
  }

  /// Replace the contract file rather than merge into it (ADR 0065). Default: merge.
  pub fn overwrite_contract(mut self, overwrite: bool) -> Config {
    self.overwrite_contract = overwrite;
    self
  }

  /// The project's declared components (component-interfaces spec §10.2), handed to the engine as
  /// written, with a `file` source's relative path made absolute against the working directory.
  /// Whether one loads is the engine's answer, at the first `execute`.
  pub fn components(mut self, components: impl IntoIterator<Item = ComponentDeclaration>) -> Config {
    self.components = Some(components.into_iter().collect());
    self
  }

  /// What the contract records redacted (ADR 0074): `{ "add": [...], "keep": [...] }`, paths of
  /// members to redact beyond the transport's credentials, and of credentials to record as they are.
  /// Handed to the engine as written.
  pub fn redaction(mut self, redaction: Value) -> Config {
    self.redaction = Some(redaction);
    self
  }

  /// How `janus-engine` is started: its executable, and environment.
  pub fn subprocess(mut self, options: SubprocessOptions) -> Config {
    self.subprocess = options;
    self
  }

  /// Reach the engine through another frame pipe: a test double, or a later embedding. Called once
  /// per engine started.
  pub fn engine(
    mut self,
    pipe: impl FnMut() -> Result<Box<dyn FramePipe>, Error> + Send + 'static,
  ) -> Config {
    self.engine = Some(Box::new(pipe));
    self
  }
}

/// The session's state: its engine, once started, and what the session has armed.
#[derive(Default)]
struct State {
  engine: Option<Arc<Engine>>,
  session: Option<String>,
  /// The session's stream, when `create` answered one (engine-protocol spec §9.6).
  stream: Option<String>,
  mock: Option<Mock>,
}

/// Handle -> what a log line or a withheld contract names an interaction by.
#[derive(Default)]
struct Names {
  descriptions: HashMap<String, String>,
  selected: HashMap<String, Vec<Variant>>,
}

/// One consumer and provider's tests (behavioural spec 'janus'): one engine, started at the first
/// `execute`, and one session, ended by `finalise`. It may be shared by a suite's tests: held in a
/// `static` with [`finalise_at_exit`](Janus::finalise_at_exit), every test in the file is one suite
/// (ADR 0127).
pub struct Janus(Arc<Session>);

/// What a `Janus` is, shared with the exit hook that finalises it.
struct Session {
  consumer: String,
  provider: String,
  config: Mutex<Config>,
  state: Mutex<State>,
  names: Arc<Mutex<Names>>,
  /// Held while the engine and session are opened, so tests that start together open one of each.
  opening: Mutex<()>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
  mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Janus {
  /// Configures one consumer and provider's tests. Makes no protocol call.
  pub fn new(consumer: impl Into<String>, provider: impl Into<String>) -> Janus {
    Janus::with_config(consumer, provider, Config::default())
  }

  /// As [`Janus::new`], with options.
  pub fn with_config(consumer: impl Into<String>, provider: impl Into<String>, config: Config) -> Janus {
    Janus(Arc::new(Session {
      consumer: consumer.into(),
      provider: provider.into(),
      config: Mutex::new(config),
      state: Mutex::new(State::default()),
      names: Arc::new(Mutex::new(Names::default())),
      opening: Mutex::new(()),
    }))
  }

  /// Finalises this `Janus` when the test process exits, after its last test, unless a test
  /// finalised it first; a `finalise` that fails there is written to standard error and fails the run
  /// (ADR 0127). It is the after-all hook Rust's test harness does not have, for a `Janus` that a
  /// test file's tests share:
  ///
  /// ```no_run
  /// use std::sync::LazyLock;
  /// use pact_janus::Janus;
  ///
  /// static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());
  /// ```
  pub fn finalise_at_exit(self) -> Janus {
    crate::exit::finalise_at_exit(Janus(self.0.clone()));
    self
  }

  /// `consumer and provider`, as a message names the parties.
  pub(crate) fn parties(&self) -> String {
    format!("{} and {}", self.0.consumer, self.0.provider)
  }

  /// Begins an HTTP interaction.
  pub fn interaction(&self, description: impl Into<String>) -> Interaction {
    Interaction::new(description.into())
  }

  /// Begins a message interaction: a message the provider emits and the consumer receives.
  pub fn message(&self, description: impl Into<String>) -> Message {
    Message::new(description.into())
  }

  /// Submits `interaction` and runs `closure` once per variant the engine selects, reporting each
  /// closure's verdict to the engine and failing, once every variant has run, on each variant the
  /// engine did not verify. A message starts no transport, and its closure is handed the variant's
  /// message instead of a mock. An engine error ends it at once.
  pub fn execute<I, F, R>(&self, interaction: &I, mut closure: F) -> Result<(), Error>
  where
    I: Executable,
    F: FnMut(&I::Handed, &Variant) -> R,
    R: Verdict,
  {
    let begun = self.begin(interaction)?;
    let mut failures = Vec::new();
    for variant in &begun.variants {
      let handed = self.serve::<I>(&begun, variant)?;
      let watch = self.watch();
      let verdict = catch_unwind(AssertUnwindSafe(|| closure(&handed, variant)));
      watch.stop();
      if let Some(failure) = self.report(&begun, variant, outcome(verdict))? {
        failures.push(failure);
      }
    }
    failed(begun, failures)
  }

  /// [`execute`](Janus::execute) with an `async` closure, for a test that runs on a runtime of its
  /// own (`#[tokio::test]`). The engine's operations block the runtime's thread while they run, as
  /// short as a frame's round trip; the closure is awaited on it.
  pub async fn execute_async<I, F, R>(&self, interaction: &I, mut closure: F) -> Result<(), Error>
  where
    I: Executable,
    F: AsyncFnMut(&I::Handed, &Variant) -> R,
    R: Verdict,
  {
    let begun = self.begin(interaction)?;
    let mut failures = Vec::new();
    for variant in &begun.variants {
      let handed = self.serve::<I>(&begun, variant)?;
      let watch = self.watch();
      let verdict = caught(closure(&handed, variant)).await;
      watch.stop();
      if let Some(failure) = self.report(&begun, variant, outcome(verdict))? {
        failures.push(failure);
      }
    }
    failed(begun, failures)
  }

  /// `create` if no session is open, `add-interaction`, `start-transport` if none is started (and it
  /// is not a message), then `variants`.
  fn begin<I: Executable>(&self, interaction: &I) -> Result<Begun, Error> {
    let document = interaction.document();
    let description = document["description"].as_str().unwrap_or_default().to_string();
    let quoted = format!("'{description}'");
    let (engine, session) = self.open()?;
    let added: AddInteractionResult = engine.call(
      "consumer-session/add-interaction",
      json!({ "session": session, "interaction": document }),
      Some(&quoted),
    )?;
    let handle = added.handle.to_string();
    lock(&self.0.names)
      .descriptions
      .insert(handle.clone(), description.clone());
    let mock = match interaction.is_message() {
      true => None,
      false => Some(self.mock(&engine, &session)?),
    };
    let selected: VariantsResult = engine.call(
      "consumer-session/variants",
      json!({ "session": session, "handle": handle }),
      Some(&quoted),
    )?;
    let variants: Vec<Variant> = selected.variants.into_iter().map(Variant).collect();
    lock(&self.0.names)
      .selected
      .insert(handle.clone(), variants.clone());
    Ok(Begun {
      description,
      handle,
      session,
      variants,
      mock,
    })
  }

  /// `serve-variant`, and what the variant's closure is handed.
  fn serve<I: Executable>(&self, begun: &Begun, variant: &Variant) -> Result<I::Handed, Error> {
    let engine = self.engine()?;
    let served: Value = engine.call(
      "consumer-session/serve-variant",
      json!({ "session": begun.session, "handle": begun.handle, "variant": variant.id() }),
      None,
    )?;
    I::handed(begun, &served)
  }

  /// `report-variant` with the closure's verdict; the failure, or `None` when the engine verified it (ADR 0064).
  fn report(
    &self,
    begun: &Begun,
    variant: &Variant,
    failure: Option<String>,
  ) -> Result<Option<VariantFailure>, Error> {
    let engine = self.engine()?;
    let mut report = json!({ "session": begun.session, "handle": begun.handle, "variant": variant.id(), "status": "passed" });
    if let Some(reason) = &failure {
      report["status"] = Value::from("failed");
      report["reason"] = Value::from(reason.clone());
    }
    let reported: ReportVariantResult = engine.call("consumer-session/report-variant", report, None)?;
    Ok((reported.result.status != "verified").then(|| VariantFailure {
      variant: variant.clone(),
      result: reported.result,
      cause: failure,
    }))
  }

  /// Ends the session and the engine. The engine's host writes the contract when the engine produced
  /// one (ADR 0065); [`Error::ContractWithheld`] otherwise. Safe to call with nothing executed.
  pub fn finalise(&self) -> Result<Finalised, Error> {
    let (engine, session) = {
      let mut state = lock(&self.0.state);
      let engine = state.engine.take();
      state.stream = None;
      state.mock = None;
      (engine, state.session.take())
    };
    let Some(engine) = engine else {
      return Ok(Finalised {
        results: Vec::new(),
        contract_file: None,
      });
    };
    let finalised = match session {
      None => Ok(Finalised {
        results: Vec::new(),
        contract_file: None,
      }),
      Some(session) => self.write(&engine, &session),
    };
    let closed = engine.close();
    let finalised = finalised?;
    closed.map(|()| finalised)
  }

  fn write(&self, engine: &Engine, session: &str) -> Result<Finalised, Error> {
    let (dir, overwrite) = {
      let config = lock(&self.0.config);
      (
        config
          .contract_dir
          .clone()
          .unwrap_or_else(|| PathBuf::from("contracts")),
        config.overwrite_contract,
      )
    };
    let path = absolute(&dir.join(format!("{}-{}.janus.json", self.0.consumer, self.0.provider)));
    let write = json!({ "path": path, "mode": if overwrite { "overwrite" } else { "merge" } });
    let answer: FinaliseResult = engine.call(
      "consumer-session/finalise",
      json!({ "session": session, "write": write }),
      None,
    )?;
    match answer.written {
      Some(written) => Ok(Finalised { results: answer.results, contract_file: Some(PathBuf::from(written)) }),
      None if !answer.contract.is_empty() || answer.contract_text.is_some() => Err(Error::Embedding(
        "the engine answered finalise with the contract instead of writing it: it predates 'contract-writing' (ADR 0065), \
         which this SDK needs; use the engine this SDK pins"
          .to_string(),
      )),
      None => {
        let names = lock(&self.0.names);
        Err(Error::ContractWithheld(ContractWithheld::new(answer.results, answer.refused, |handle| {
          names.descriptions.get(handle).cloned()
        })))
      }
    }
  }

  fn engine(&self) -> Result<Arc<Engine>, Error> {
    if let Some(engine) = &lock(&self.0.state).engine {
      return Ok(engine.clone());
    }
    // Started outside the state's lock: a handshake is a round trip. A failed start is not kept, so
    // the next execute tries again and reports its own failure.
    let engine = {
      let mut config = lock(&self.0.config);
      let Config {
        engine, subprocess, ..
      } = &mut *config;
      Arc::new(start_engine(engine.as_mut(), subprocess)?)
    };
    let mut state = lock(&self.0.state);
    Ok(state.engine.get_or_insert(engine).clone())
  }

  /// The session's HTTP mock: started the first time.
  fn mock(&self, engine: &Engine, session: &str) -> Result<Mock, Error> {
    let _opening = lock(&self.0.opening);
    if let Some(mock) = &lock(&self.0.state).mock {
      return Ok(mock.clone());
    }
    let started: StartTransportResult = engine.call(
      "consumer-session/start-transport",
      json!({ "session": session, "transport": "http" }),
      None,
    )?;
    let mock = mock_for(started)?;
    lock(&self.0.state).mock = Some(mock.clone());
    Ok(mock)
  }

  /// The engine, and the session: `create`d with the configured parties the first time.
  fn open(&self) -> Result<(Arc<Engine>, String), Error> {
    let _opening = lock(&self.0.opening);
    let engine = self.engine()?;
    if let Some(session) = &lock(&self.0.state).session {
      return Ok((engine, session.clone()));
    }
    let mut config =
      json!({ "consumer": { "name": self.0.consumer }, "provider": { "name": self.0.provider } });
    {
      let options = lock(&self.0.config);
      if let Some(components) = &options.components {
        config["components"] = Value::Array(
          components
            .iter()
            .map(|c| Value::Object(resolved(c.clone())))
            .collect(),
        );
      }
      if let Some(redaction) = &options.redaction {
        config["redaction"] = redaction.clone();
      }
    }
    // `events`: what the mock makes of each request, said while the test runs (engine-protocol spec §9.6).
    let created: CreateResult = engine.call(
      "consumer-session/create",
      json!({ "events": true, "config": config }),
      None,
    )?;
    let mut state = lock(&self.0.state);
    state.session = Some(created.session.to_string());
    state.stream = created.stream.map(|stream| stream.to_string());
    Ok((engine, created.session.to_string()))
  }

  /// Drains the session's stream every [`POLL_EVERY`] until stopped, and once more then, logging each
  /// event (behavioural spec 'execute'), on a thread of its own. A poll never waits, so the engine is
  /// never held; one that fails ends the watch, said at warn, and is not the test's verdict.
  fn watch(&self) -> Watch {
    let (engine, stream) = {
      let state = lock(&self.0.state);
      match (&state.engine, &state.stream) {
        (Some(engine), Some(stream)) => (engine.clone(), stream.clone()),
        _ => return Watch(None),
      }
    };
    let names = self.0.names.clone();
    let (stop, stopped) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("pact-janus-events".to_string()).spawn(move || {
      loop {
        let last = !matches!(stopped.recv_timeout(POLL_EVERY), Err(RecvTimeoutError::Timeout));
        let polled: Result<PollResult, Error> =
          engine.call("events/poll", json!({ "streams": [stream], "wait-ms": 0 }), None);
        match polled {
          Ok(polled) => polled.events.iter().for_each(|event| tell(event, &lock(&names))),
          Err(error) => {
            tracing::warn!(target: "pact_janus", "could not read the mock's exchanges, so they are not logged: {error}");
            return;
          }
        }
        if last {
          return;
        }
      }
    });
    Watch(thread.ok().map(|thread| (stop, thread)))
  }
}

impl Drop for Session {
  /// An engine still running is ended (its stdin closed), with no contract written: `finalise` writes it.
  fn drop(&mut self) {
    if let Some(engine) = lock(&self.state).engine.take() {
      let _ = engine.close();
    }
  }
}

/// A running drain of the session's stream.
struct Watch(Option<(mpsc::Sender<()>, JoinHandle<()>)>);

impl Watch {
  /// Drains once more and ends.
  fn stop(self) {
    if let Some((stop, thread)) = self.0 {
      let _ = stop.send(());
      let _ = thread.join();
    }
  }
}

/// One `consumer-session/exchange` event, as a log line (engine-protocol spec §9.6).
fn tell(event: &Event, names: &Names) {
  if event.kind != "consumer-session/exchange" {
    return;
  }
  let member = |name: &str| {
    event
      .payload
      .get(name)
      .and_then(Value::as_str)
      .unwrap_or_default()
      .to_string()
  };
  let (handle, id, status) = (member("handle"), member("variant"), member("status"));
  if status == "unmatched" {
    tracing::warn!(target: "pact_janus", "a request arrived with no variant armed for it, and the mock refused it");
    return;
  }
  let description = names.descriptions.get(&handle).cloned().unwrap_or(handle.clone());
  let variant = names
    .selected
    .get(&handle)
    .and_then(|selected| selected.iter().find(|v| v.id() == id));
  let name = format!(
    "'{description}' [{}]",
    variant.map_or(id.clone(), Variant::display_name)
  );
  let said = match status.as_str() {
    "matched" => "the request matched".to_string(),
    "mismatched" => "the request did not match".to_string(),
    "undelivered" => "the request matched, but its reply could not be delivered".to_string(),
    other => format!("the request was {other}"),
  };
  let mut line = format!("{name}: {said}");
  for mismatch in event
    .payload
    .get("mismatches")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let path = mismatch
      .get("path")
      .map(|p| format!("{}: ", crate::errors::text(p)))
      .unwrap_or_default();
    let message = mismatch
      .get("message")
      .map(crate::errors::text)
      .unwrap_or_default();
    line.push_str(&format!("\n    {path}{message}"));
  }
  if status == "matched" {
    tracing::debug!(target: "pact_janus", "{line}");
  } else {
    tracing::warn!(target: "pact_janus", "{line}");
  }
}

/// The closure's verdict, or its panic's message.
fn outcome<R: Verdict>(verdict: std::thread::Result<R>) -> Option<String> {
  match verdict {
    Ok(verdict) => verdict.failure(),
    Err(panic) => Some(panicked("the test", &*panic)),
  }
}

/// `<who> panicked: <its message>`, or `<who> panicked` when the payload is not text.
pub(crate) fn panicked(who: &str, panic: &(dyn std::any::Any + Send)) -> String {
  panic
    .downcast_ref::<String>()
    .cloned()
    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
    .map_or_else(
      || format!("{who} panicked"),
      |message| format!("{who} panicked: {message}"),
    )
}

/// Awaits `future`, catching a panic while it is polled, as `catch_unwind` catches one in a call.
pub(crate) async fn caught<F: Future>(future: F) -> std::thread::Result<F::Output> {
  let mut running = std::pin::pin!(future);
  std::future::poll_fn(
    |context| match catch_unwind(AssertUnwindSafe(|| running.as_mut().poll(context))) {
      Ok(Poll::Pending) => Poll::Pending,
      Ok(Poll::Ready(output)) => Poll::Ready(Ok(output)),
      Err(panic) => Poll::Ready(Err(panic)),
    },
  )
  .await
}

fn failed(begun: Begun, failures: Vec<VariantFailure>) -> Result<(), Error> {
  if failures.is_empty() {
    Ok(())
  } else {
    Err(Error::VariantsFailed(VariantsFailed {
      interaction: begun.description,
      failures,
      selected: begun.variants.len(),
    }))
  }
}

fn mock_for(started: StartTransportResult) -> Result<Mock, Error> {
  match started.endpoint.get("base-url").and_then(Value::as_str) {
    Some(url) => Ok(Mock {
      url: url.to_string(),
      endpoint: started.endpoint.clone(),
    }),
    None => Err(Error::Embedding(format!(
      "the http transport's endpoint has no base-url: {}",
      Value::Object(started.endpoint)
    ))),
  }
}

/// A declaration as the engine receives it (lifecycle-hooks spec §7.1: the loader resolves paths, and
/// the engine resolves none against a directory of its own). A `file` source's reference with no root
/// is resolved against the working directory. A reference has a root when it begins with a separator,
/// or on Windows with a drive and a separator or a share; the rule is stated on the text (behavioural
/// spec 'janus'), so a Windows reference that begins with a separator and names no drive has one too.
pub(crate) fn resolved(mut declaration: ComponentDeclaration) -> ComponentDeclaration {
  let Some(Value::Object(source)) = declaration.get_mut("source") else {
    return declaration;
  };
  if source.get("kind").and_then(Value::as_str) != Some("file") {
    return declaration;
  }
  let Some(reference) = source.get("reference").and_then(Value::as_str) else {
    return declaration;
  };
  if !has_root(reference) {
    let resolved = absolute(Path::new(reference));
    source.insert(
      "reference".to_string(),
      Value::from(resolved.to_string_lossy().into_owned()),
    );
  }
  declaration
}

pub(crate) fn has_root(reference: &str) -> bool {
  let bytes = reference.as_bytes();
  let separator = |b: u8| b == b'/' || (cfg!(windows) && b == b'\\');
  match bytes {
    [first, ..] if separator(*first) => true,
    [drive, b':', sep, ..] if cfg!(windows) && drive.is_ascii_alphabetic() && separator(*sep) => true,
    _ => false,
  }
}

/// `path` against the working directory, unless it is already absolute.
pub(crate) fn absolute(path: &Path) -> PathBuf {
  std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}
