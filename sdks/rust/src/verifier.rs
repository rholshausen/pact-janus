//! The provider primitives (behavioural spec 'verifier', 'state-handler', 'request-filter',
//! 'message-producer', 'verify'; ADR 0055, ADR 0056, ADR 0126). A verification is one protocol run:
//! this module reads the pact files the test names, writes the handlers as loopback `http` hook
//! entries, sends one `verification/verify` and polls its stream. It decides no verdict: the run's
//! status is the engine's, and a failed run fails here.
//!
//! The run is driven on a thread of its own, and each hook call the loopback endpoint receives is
//! handed back to the caller, whose thread (`verify`) or task (`verify_async`) runs the handler, so a
//! handler need not be `Send` and an async one is awaited where the test's runtime is (ADR 0126).

use std::any::Any;
use std::collections::VecDeque;
use std::fmt::Display;
use std::future::{Future, ready};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;

use base64::Engine as _;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::engine::{Engine, FramePipe, SubprocessOptions};
use crate::errors::{Error, VerificationFailed};
use crate::generated::protocol::{LoadResult, PollResult, ResolvedConfig, VerifyResult};
use crate::janus::{
  ComponentDeclaration, PipeFactory, absolute, caught, has_root, lock, panicked, resolved, start_engine,
};
use crate::loopback::{Call, Loopback};

/// How long one `events/poll` may wait. An empty answer only means nothing happened within it.
const POLL_WAIT_MS: u64 = 10_000;

/// Which pacts or contracts a verification reads: exactly one source (behavioural spec 'verifier').
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
  /// Janus contracts or v1–v4 pacts, by path: each read as text and sent inline.
  Pacts(Vec<PathBuf>),
  /// A broker source, as engine-protocol spec §8.3 spells it without its `kind`.
  Broker(Map<String, Value>),
  /// A urls source, as engine-protocol spec §8.3 spells it without its `kind`.
  Urls(Map<String, Value>),
}

impl Source {
  pub fn pacts<P: Into<PathBuf>>(paths: impl IntoIterator<Item = P>) -> Source {
    Source::Pacts(paths.into_iter().map(Into::into).collect())
  }

  /// `json!({ "broker-url": .., "provider": .., "consumer-version-selectors": [..] })`.
  #[track_caller]
  pub fn broker(options: Value) -> Source {
    Source::Broker(object("Source::broker", options))
  }

  /// `json!({ "urls": [..] })`.
  #[track_caller]
  pub fn urls(options: Value) -> Source {
    Source::Urls(object("Source::urls", options))
  }

  /// The `source` member: each pact's text as read, unparsed (ADR 0063), or the options with `kind`.
  fn document(&self) -> Result<Value, Error> {
    let (kind, given) = match self {
      Source::Pacts(paths) => {
        let contracts = paths
          .iter()
          .map(|path| {
            std::fs::read_to_string(path).map_err(|error| Error::Read {
              path: path.clone(),
              error,
            })
          })
          .collect::<Result<Vec<_>, _>>()?;
        return Ok(json!({ "kind": "inline", "contracts": contracts }));
      }
      Source::Broker(given) => ("broker", given),
      Source::Urls(given) => ("urls", given),
    };
    let mut document = Map::from_iter([("kind".to_string(), Value::from(kind))]);
    document.extend(given.clone());
    Ok(Value::Object(document))
  }
}

#[track_caller]
fn object(at: &str, value: Value) -> Map<String, Value> {
  match value {
    Value::Object(members) => members,
    other => panic!("{at}: the options are a JSON object, not {other}"),
  }
}

/// What a state handler or request filter returns: `()` or `None` for nothing, a JSON object (a
/// `Map`, or a `Value` that is one) for provider-state values or the changed request, or a `Result` of
/// either, whose `Err` fails the handler with its text, unless it is a [`StateUnsupported`].
pub trait Handled {
  /// The object returned, or `(unsupported, why)` (not API).
  #[doc(hidden)]
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)>;
}

impl Handled for () {
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)> {
    Ok(None)
  }
}

impl Handled for Map<String, Value> {
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)> {
    Ok(Some(self))
  }
}

impl Handled for Value {
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)> {
    Ok(match self {
      Value::Object(members) => Some(members),
      _ => None,
    })
  }
}

impl<T: Handled> Handled for Option<T> {
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)> {
    self.map_or(Ok(None), Handled::handled)
  }
}

impl<T: Handled, E: Display + 'static> Handled for Result<T, E> {
  fn handled(self) -> Result<Option<Map<String, Value>>, (bool, String)> {
    self.map_or_else(|error| Err(classified(&error)), Handled::handled)
  }
}

/// A [`StateUnsupported`], alone or boxed, says the handler cannot reach its state; anything else failed.
fn classified<E: Display + 'static>(error: &E) -> (bool, String) {
  let any = error as &dyn Any;
  let unsupported = any
    .downcast_ref::<StateUnsupported>()
    .or_else(|| {
      any
        .downcast_ref::<Box<dyn std::error::Error + Send + Sync>>()?
        .downcast_ref()
    })
    .or_else(|| any.downcast_ref::<Box<dyn std::error::Error>>()?.downcast_ref());
  match unsupported {
    Some(StateUnsupported(reason)) => (true, reason.clone()),
    None => (false, error.to_string()),
  }
}

/// A state handler's error saying it cannot put the provider in its state: the variant is
/// `state-unavailable`, not failed (behavioural spec 'state-handler').
#[derive(Clone, Debug, PartialEq)]
pub struct StateUnsupported(pub String);

impl StateUnsupported {
  pub fn new(reason: impl Into<String>) -> StateUnsupported {
    StateUnsupported(reason.into())
  }
}

impl Display for StateUnsupported {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(&self.0)
  }
}

impl std::error::Error for StateUnsupported {}

/// A message a producer returns: its body, and what labels it (behavioural spec 'message-producer').
#[derive(Clone, Debug, PartialEq)]
pub struct ProducedMessage {
  body: Result<Vec<u8>, String>,
  content_type: Option<String>,
  metadata: Map<String, Value>,
}

impl ProducedMessage {
  /// A body that is `value`'s JSON text.
  pub fn json(value: impl Serialize) -> ProducedMessage {
    ProducedMessage::with_body(
      serde_json::to_vec(&value).map_err(|e| format!("the message's body as JSON: {e}")),
    )
  }

  /// A body that is `text`'s UTF-8.
  pub fn text(text: impl Into<String>) -> ProducedMessage {
    ProducedMessage::with_body(Ok(text.into().into_bytes()))
  }

  /// A body that is these octets.
  pub fn bytes(bytes: impl Into<Vec<u8>>) -> ProducedMessage {
    ProducedMessage::with_body(Ok(bytes.into()))
  }

  fn with_body(body: Result<Vec<u8>, String>) -> ProducedMessage {
    ProducedMessage {
      body,
      content_type: None,
      metadata: Map::new(),
    }
  }

  /// Labels the body. Without one, the engine reads its type from the metadata, else its octets.
  pub fn content_type(mut self, content_type: impl Into<String>) -> ProducedMessage {
    self.content_type = Some(content_type.into());
    self
  }

  /// One metadata member, written over the `contentType` the content type gives it.
  pub fn metadata(mut self, name: impl Into<String>, value: impl Into<Value>) -> ProducedMessage {
    self.metadata.insert(name.into(), value.into());
    self
  }

  /// The message part as a `produce-message` hook answers it: its metadata, and its octets as base64.
  pub(crate) fn slots(&self) -> Result<Value, String> {
    let octets = self.body.clone()?;
    let mut metadata = Map::new();
    let mut body =
      json!({ "content": base64::engine::general_purpose::STANDARD.encode(octets), "encoded": "base64" });
    if let Some(content_type) = &self.content_type {
      metadata.insert("contentType".to_string(), Value::from(content_type.clone()));
      body["content-type"] = Value::from(content_type.clone());
    }
    metadata.extend(self.metadata.clone());
    Ok(json!({ "metadata": { "content": metadata }, "body": body }))
  }
}

/// What a message producer returns: a [`ProducedMessage`], or a `Result` of one whose `Err` fails it.
pub trait Produced {
  #[doc(hidden)]
  fn produced(self) -> Result<ProducedMessage, String>;
}

impl Produced for ProducedMessage {
  fn produced(self) -> Result<ProducedMessage, String> {
    Ok(self)
  }
}

impl<E: Display> Produced for Result<ProducedMessage, E> {
  fn produced(self) -> Result<ProducedMessage, String> {
    self.map_err(|error| error.to_string())
  }
}

/// What `verify` returns, and what its failure carries (behavioural spec 'verify').
#[derive(Clone, Debug, PartialEq)]
pub struct VerificationResult {
  /// The summary's status: `verified`, or `filtered`, which is not a pass: not every variant was replayed.
  pub status: String,
  /// The terminal event's summary document, as the engine sent it.
  pub summary: Map<String, Value>,
  /// Every `verification/interaction-result` payload, in order.
  pub results: Vec<Map<String, Value>>,
  /// Every `verification/warning` payload, in order: what the run noticed and did not fail on, such as
  /// a provider state no handler sets up (ADR 0058).
  pub warnings: Vec<Map<String, Value>>,
}

type Answer<'h> = Pin<Box<dyn Future<Output = Value> + 'h>>;
pub(crate) type Responder<'h> = Box<dyn Fn(Map<String, Value>) -> Answer<'h> + 'h>;

/// A declared handler: its point, its entry without `run`, and what answers its hook calls.
struct Declared<'h> {
  point: &'static str,
  entry: Map<String, Value>,
  respond: Responder<'h>,
}

/// One provider verification (behavioural spec 'verifier'). Nothing is sent, and no engine started,
/// until `verify`. Its handlers may borrow from the test, for `'h`.
///
/// ```no_run
/// use pact_janus::{ProducedMessage, Source, StateUnsupported, Verifier};
/// use serde_json::json;
///
/// let result = Verifier::new("http://127.0.0.1:8080", Source::pacts(["pacts/web-app-orders-api.json"]))
///   .state("an order exists", |params| json!({ "id": params["id"] }))
///   .state("a deleted order", |_| Err::<(), _>(StateUnsupported::new("orders are never deleted")))
///   .request_filter(|mut request| {
///     request.insert("headers".to_string(), json!({ "authorization": ["Bearer t-1"] }));
///     request
///   })
///   .message("an order placed event", |_| ProducedMessage::json(json!({ "id": 42 })))
///   .verify()?;
/// assert_eq!(result.status, "verified");
/// # Ok::<(), pact_janus::Error>(())
/// ```
///
/// It names exactly one source, so a second cannot be given:
///
/// ```compile_fail
/// use pact_janus::{Source, Verifier};
/// Verifier::new("http://127.0.0.1:8080", Source::pacts(["a.json"])).urls(serde_json::json!({ "urls": [] }));
/// ```
pub struct Verifier<'h> {
  run: Run,
  source: Source,
  declared: Vec<Declared<'h>>,
}

impl<'h> Verifier<'h> {
  /// The provider at `provider_url`, the HTTP transport's `base-url`, verified against `source`.
  pub fn new(provider_url: impl Into<String>, source: Source) -> Verifier<'h> {
    let run = Run {
      provider_url: provider_url.into(),
      source: Value::Null,
      options: Map::new(),
      transport: Map::new(),
      config: None,
      components: Vec::new(),
      plugin_bridge: None,
      engine: None,
      subprocess: SubprocessOptions::default(),
      entries: Vec::new(),
      amend: Vec::new(),
    };
    Verifier {
      run,
      source,
      declared: Vec::new(),
    }
  }

  /// The run's options, as `verification/verify` spells them: `publish`, `filter`, `variant`, …. The
  /// run's report is asked for unless they give `report` themselves (ADR 0059).
  #[track_caller]
  pub fn options(mut self, options: Value) -> Verifier<'h> {
    self.run.options = object("Verifier::options", options);
    self
  }

  /// The HTTP transport's drive options beside `base-url`: `headers`, `client`. Passed as given.
  #[track_caller]
  pub fn transport(mut self, options: Value) -> Verifier<'h> {
    self.run.transport = object("Verifier::transport", options);
    self
  }

  /// A project configuration file (`verifier.janus.yaml`), loaded through the engine.
  pub fn config(mut self, path: impl Into<PathBuf>) -> Verifier<'h> {
    self.run.config = Some(path.into());
    self
  }

  /// The project's declared components, as for [`Config::components`](crate::Config::components).
  pub fn components(mut self, components: impl IntoIterator<Item = ComponentDeclaration>) -> Verifier<'h> {
    self.run.components = components.into_iter().collect();
    self
  }

  /// The `janus-plugin-bridge` program, which verifies a v1–v4 pact that names a pact plugin (ADR 0112).
  /// Default: `JANUS_PLUGIN_BRIDGE`; with neither, no bridge is declared.
  pub fn plugin_bridge(mut self, program: impl Into<PathBuf>) -> Verifier<'h> {
    self.run.plugin_bridge = Some(program.into());
    self
  }

  /// How `janus-engine` is started, as for [`Config::subprocess`](crate::Config::subprocess).
  pub fn subprocess(mut self, options: SubprocessOptions) -> Verifier<'h> {
    self.run.subprocess = options;
    self
  }

  /// Reach the engine through another frame pipe, as for [`Config::engine`](crate::Config::engine).
  pub fn engine(
    mut self,
    pipe: impl FnMut() -> Result<Box<dyn FramePipe>, Error> + Send + 'static,
  ) -> Verifier<'h> {
    self.run.engine = Some(Box::new(pipe));
    self
  }

  /// Declares the handler that puts the provider in `state`: it receives the state's parameters and
  /// may return provider-state values (see [`Handled`]).
  pub fn state<R: Handled>(
    self,
    state: impl Into<String>,
    setup: impl Fn(Map<String, Value>) -> R + 'h,
  ) -> Verifier<'h> {
    self.declare_state(state.into(), synchronous(setup), None)
  }

  /// [`state`](Verifier::state), and the handler that takes the provider out of it again.
  pub fn state_with_teardown<R: Handled, T: Handled>(
    self,
    state: impl Into<String>,
    setup: impl Fn(Map<String, Value>) -> R + 'h,
    teardown: impl Fn(Map<String, Value>) -> T + 'h,
  ) -> Verifier<'h> {
    self.declare_state(state.into(), synchronous(setup), Some(synchronous(teardown)))
  }

  /// [`state`](Verifier::state) with an `async` setup, awaited where `verify_async` is (ADR 0126).
  pub fn state_async<R: Handled, F: Future<Output = R> + 'h>(
    self,
    state: impl Into<String>,
    setup: impl Fn(Map<String, Value>) -> F + 'h,
  ) -> Verifier<'h> {
    self.declare_state(state.into(), asynchronous(setup), None)
  }

  /// [`state_with_teardown`](Verifier::state_with_teardown) with an `async` setup and teardown.
  pub fn state_async_with_teardown<
    R: Handled,
    T: Handled,
    F: Future<Output = R> + 'h,
    G: Future<Output = T> + 'h,
  >(
    self,
    state: impl Into<String>,
    setup: impl Fn(Map<String, Value>) -> F + 'h,
    teardown: impl Fn(Map<String, Value>) -> G + 'h,
  ) -> Verifier<'h> {
    self.declare_state(state.into(), asynchronous(setup), Some(asynchronous(teardown)))
  }

  /// Declares a request filter changing the request's headers: it receives the request, a member per
  /// slot, and returns it changed, or nothing to change nothing.
  pub fn request_filter<R: Handled>(self, filter: impl Fn(Map<String, Value>) -> R + 'h) -> Verifier<'h> {
    self.request_filter_changing(["headers"], filter)
  }

  /// [`request_filter`](Verifier::request_filter), changing the request slots named.
  pub fn request_filter_changing<S: Into<String>, R: Handled>(
    self,
    slots: impl IntoIterator<Item = S>,
    filter: impl Fn(Map<String, Value>) -> R + 'h,
  ) -> Verifier<'h> {
    let slots: Vec<String> = slots.into_iter().map(Into::into).collect();
    let changes: Vec<String> = slots.iter().map(|slot| format!("parts.request.{slot}")).collect();
    let entry = json!({ "name": self.named("before-request", "request-filter"), "changes": changes });
    let respond: Responder<'h> = Box::new(move |context| {
      let request: Map<String, Value> = context
        .get("parts")
        .and_then(|parts| parts.get("request"))
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(slot, value)| (slot.clone(), value.get("content").cloned().unwrap_or(Value::Null)))
        .collect();
      Box::pin(ready(
        match shielded(|| filter(request).handled()).unwrap_or_else(|panic| Err((false, panic))) {
          Ok(Some(returned)) => {
            let changes: Map<String, Value> = slots
              .iter()
              .filter_map(|slot| {
                Some((
                  format!("parts.request.{slot}"),
                  json!({ "content": returned.get(slot)? }),
                ))
              })
              .collect();
            json!({ "outcome": "ok", "changes": changes })
          }
          Ok(None) => json!({ "outcome": "ok" }),
          Err((_, message)) => failed(&message),
        },
      ))
    });
    self.declare("before-request", entry, respond)
  }

  /// Declares the producer of the message interaction `description`: it receives today's request for
  /// the message (its description, provider states and any request) and returns the message.
  pub fn message<R: Produced>(
    self,
    description: impl Into<String>,
    produce: impl Fn(Map<String, Value>) -> R + 'h,
  ) -> Verifier<'h> {
    self.declare_message(
      description.into(),
      Box::new(move |request| {
        Box::pin(ready(produced(
          shielded(|| produce(request).produced()).and_then(|m| m),
        )))
      }),
    )
  }

  /// [`message`](Verifier::message) with an `async` producer, awaited where `verify_async` is (ADR 0126).
  pub fn message_async<R: Produced, F: Future<Output = R> + 'h>(
    self,
    description: impl Into<String>,
    produce: impl Fn(Map<String, Value>) -> F + 'h,
  ) -> Verifier<'h> {
    self.declare_message(
      description.into(),
      Box::new(move |request| match shielded(|| produce(request)) {
        Ok(running) => Box::pin(async move {
          produced(
            caught(running)
              .await
              .map_err(|panic| panicked("the handler", &*panic))
              .and_then(Produced::produced),
          )
        }),
        Err(message) => Box::pin(ready(failed(&message))),
      }),
    )
  }

  fn declare_state(
    mut self,
    state: String,
    setup: Responder<'h>,
    teardown: Option<Responder<'h>>,
  ) -> Verifier<'h> {
    let entry = json!({ "name": self.named("state-setup", "state"), "when": { "state": state } });
    self = self.declare("state-setup", entry.clone(), setup);
    match teardown {
      Some(teardown) => self.declare("state-teardown", entry, teardown),
      None => self,
    }
  }

  fn declare_message(self, description: String, produce: Responder<'h>) -> Verifier<'h> {
    let entry = json!({ "name": self.named("produce-message", "message"), "when": { "interaction": description }, "changes": ["parts"] });
    let respond: Responder<'h> = Box::new(move |context| {
      let request = context["interaction"]["pact-message"]["request"]
        .as_object()
        .cloned()
        .unwrap_or_default();
      produce(request)
    });
    self.declare("produce-message", entry, respond)
  }

  /// `<prefix>-<n>`, the n-th handler declared at `point`, counting from 1.
  /// Changes the `verification/verify` request before it is sent (a facade's, ADR 0132).
  pub(crate) fn amend(mut self, amend: impl Fn(&mut Value) + Send + 'static) -> Verifier<'h> {
    self.run.amend.push(Box::new(amend));
    self
  }

  pub(crate) fn named(&self, point: &str, prefix: &str) -> String {
    format!(
      "{prefix}-{}",
      self.declared.iter().filter(|d| d.point == point).count() + 1
    )
  }

  pub(crate) fn declare(mut self, point: &'static str, entry: Value, respond: Responder<'h>) -> Verifier<'h> {
    let Value::Object(entry) = entry else {
      unreachable!("an entry is an object")
    };
    self.declared.push(Declared {
      point,
      entry,
      respond,
    });
    self
  }

  /// Runs the verification, blocking the thread until it ends, with the handlers called on it. A test
  /// whose provider or handlers run on an async runtime calls [`verify_async`](Verifier::verify_async).
  pub fn verify(self) -> Result<VerificationResult, Error> {
    block_on(self.verify_async())
  }

  /// Runs the verification without blocking the caller's runtime, so a provider it serves keeps
  /// answering, with each handler called, and each async one awaited, on the caller's task.
  /// [`Error::VerificationFailed`] when the run failed.
  pub async fn verify_async(self) -> Result<VerificationResult, Error> {
    let mut run = self.run;
    run.source = self.source.document()?;
    let (entries, responders): (Vec<_>, Vec<_>) = self
      .declared
      .into_iter()
      .map(|d| ((d.point, d.entry), d.respond))
      .unzip();
    run.entries = entries;
    let shared = Arc::new(Shared::default());
    let running = shared.clone();
    let thread = std::thread::Builder::new()
      .name("pact-janus-verify".to_string())
      .spawn(move || {
        let result = run.run(&running);
        running.push(|state| state.done = Some(result));
      })
      .map_err(|error| Error::Embedding(format!("could not start the verification's thread: {error}")))?;
    // A caller that stops awaiting leaves the run to end on its own, every later hook call unanswered.
    let _abandoned = Abandon(&shared);
    loop {
      match std::future::poll_fn(|context| shared.next(context)).await {
        Next::Call(mut call) => {
          let (route, context) = (call.route, std::mem::take(&mut call.context));
          call.answer(responders[route](context).await);
        }
        Next::Done(result) => {
          let _ = thread.join();
          return result;
        }
      }
    }
  }
}

/// A synchronous handler's responder: its parameters in, its invoke result out.
fn synchronous<'h, R: Handled>(handler: impl Fn(Map<String, Value>) -> R + 'h) -> Responder<'h> {
  Box::new(move |context| {
    let outcome =
      shielded(|| handler(params(&context)).handled()).unwrap_or_else(|panic| Err((false, panic)));
    Box::pin(ready(answered(outcome)))
  })
}

/// An async handler's responder: the future it returns is awaited, a panic while it is polled caught.
fn asynchronous<'h, R: Handled, F: Future<Output = R> + 'h>(
  handler: impl Fn(Map<String, Value>) -> F + 'h,
) -> Responder<'h> {
  responder(move |context| handler(params(&context)))
}

/// The same, `handler` given the whole hook context.
pub(crate) fn responder<'h, R: Handled, F: Future<Output = R> + 'h>(
  handler: impl Fn(Map<String, Value>) -> F + 'h,
) -> Responder<'h> {
  Box::new(move |context| match shielded(|| handler(context)) {
    Ok(running) => Box::pin(async move {
      answered(
        caught(running)
          .await
          .map_err(|panic| (false, panicked("the handler", &*panic)))
          .and_then(Handled::handled),
      )
    }),
    Err(message) => Box::pin(ready(failed(&message))),
  })
}

/// Calls `handler`, a panic's message its error.
fn shielded<T>(handler: impl FnOnce() -> T) -> Result<T, String> {
  catch_unwind(AssertUnwindSafe(handler)).map_err(|panic| panicked("the handler", &*panic))
}

/// The context's `state.params`, or an empty object.
fn params(context: &Map<String, Value>) -> Map<String, Value> {
  context
    .get("state")
    .and_then(|s| s.get("params"))
    .and_then(Value::as_object)
    .cloned()
    .unwrap_or_default()
}

/// A state handler's invoke result (behavioural spec 'state-handler').
fn answered(outcome: Result<Option<Map<String, Value>>, (bool, String)>) -> Value {
  match outcome {
    Ok(Some(values)) => json!({ "outcome": "ok", "values": values }),
    Ok(None) => json!({ "outcome": "ok" }),
    Err((true, reason)) => {
      json!({ "outcome": "unsupported", "error": { "code": "state-unsupported", "message": reason } })
    }
    Err((false, message)) => failed(&message),
  }
}

/// A message producer's invoke result: the whole message part (behavioural spec 'message-producer').
fn produced(outcome: Result<ProducedMessage, String>) -> Value {
  match outcome.and_then(|message| message.slots()) {
    Ok(message) => json!({ "outcome": "ok", "changes": { "parts": { "message": message } } }),
    Err(message) => failed(&message),
  }
}

fn failed(message: &str) -> Value {
  json!({ "outcome": "failed", "error": { "code": "handler-failed", "message": message } })
}

/// What the run's thread and the caller share: hook calls waiting for a handler, and the run's end.
#[derive(Default)]
struct Shared(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
  abandoned: bool,
  calls: VecDeque<Call>,
  done: Option<Result<VerificationResult, Error>>,
  waker: Option<Waker>,
}

/// Marks the run abandoned when `verify_async` ends: a call queued after is dropped, and so answered 503.
struct Abandon<'a>(&'a Shared);

impl Drop for Abandon<'_> {
  fn drop(&mut self) {
    let mut waiting = lock(&self.0.0);
    waiting.abandoned = true;
    waiting.calls.clear();
  }
}

enum Next {
  Call(Call),
  Done(Result<VerificationResult, Error>),
}

impl Shared {
  fn push(&self, add: impl FnOnce(&mut Waiting)) {
    let mut waiting = lock(&self.0);
    add(&mut waiting);
    if let Some(waker) = waiting.waker.take() {
      waker.wake();
    }
  }

  fn next(&self, context: &mut Context<'_>) -> Poll<Next> {
    let mut waiting = lock(&self.0);
    if let Some(call) = waiting.calls.pop_front() {
      return Poll::Ready(Next::Call(call));
    }
    if let Some(done) = waiting.done.take() {
      return Poll::Ready(Next::Done(done));
    }
    waiting.waker = Some(context.waker().clone());
    Poll::Pending
  }
}

/// Polls `future` to its end on this thread, parking it while nothing is ready.
fn block_on<F: Future>(future: F) -> F::Output {
  struct Unpark(Thread);
  impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
      self.0.unpark();
    }
  }
  let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
  let mut context = Context::from_waker(&waker);
  let mut future = std::pin::pin!(future);
  loop {
    if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
      return output;
    }
    std::thread::park();
  }
}

type Amend = Box<dyn Fn(&mut Value) + Send>;

/// Everything the run's thread needs: the verification, its handlers' entries but not the handlers.
struct Run {
  provider_url: String,
  source: Value,
  options: Map<String, Value>,
  transport: Map<String, Value>,
  config: Option<PathBuf>,
  components: Vec<ComponentDeclaration>,
  plugin_bridge: Option<PathBuf>,
  engine: Option<PipeFactory>,
  subprocess: SubprocessOptions,
  entries: Vec<(&'static str, Map<String, Value>)>,
  /// Changes to the `verification/verify` request before it is sent: a facade's (ADR 0132).
  pub(crate) amend: Vec<Amend>,
}

impl Run {
  /// Starts the engine, runs the verification, and ends the engine however it ended.
  fn run(mut self, shared: &Arc<Shared>) -> Result<VerificationResult, Error> {
    let engine = start_engine(self.engine.as_mut(), &self.subprocess)?;
    let result = self.verify(&engine, shared);
    let closed = engine.close();
    let result = result?;
    closed.map(|()| result)
  }

  fn verify(&self, engine: &Engine, shared: &Arc<Shared>) -> Result<VerificationResult, Error> {
    let config = match &self.config {
      Some(path) => {
        let path = normalised(&resolved_path(path));
        let loaded: LoadResult = engine.call("config/load", json!({ "path": path }), None)?;
        Some(loaded.config)
      }
      None => None,
    };
    let loopback = match self.entries.is_empty() {
      true => None,
      false => {
        let paths = self
          .entries
          .iter()
          .map(|(point, entry)| format!("/{point}/{}", text(&entry["name"])))
          .collect();
        let shared = shared.clone();
        let started = Loopback::start(paths, move |call| {
          shared.push(|waiting| {
            if !waiting.abandoned {
              waiting.calls.push_back(call);
            }
          })
        });
        Some(started.map_err(|error| {
          Error::Embedding(format!(
            "could not serve the handlers on the loopback interface: {error}"
          ))
        })?)
      }
    };
    let result = self.send(engine, config.as_ref(), loopback.as_ref());
    if let Some(loopback) = loopback {
      loopback.stop();
    }
    result
  }

  /// `verification/verify`, then its stream polled to its last event.
  fn send(
    &self,
    engine: &Engine,
    config: Option<&ResolvedConfig>,
    loopback: Option<&Loopback>,
  ) -> Result<VerificationResult, Error> {
    let mut options = self.transport.clone();
    options.insert("base-url".to_string(), Value::from(self.provider_url.clone()));
    let mut target = json!({ "transports": [{ "transport": "http", "options": options }] });
    let components: Vec<Value> = config
      .map(|c| c.components.clone())
      .unwrap_or_default()
      .into_iter()
      .chain(self.components.iter().cloned().map(resolved))
      .map(Value::Object)
      .collect();
    if !components.is_empty() {
      target["components"] = Value::Array(components);
    }
    if config.is_some() || loopback.is_some() {
      target["hooks"] = self.hooks(config, loopback);
    }
    let mut options = Map::from_iter([("report".to_string(), json!({}))]);
    options.extend(self.options.clone());
    if !options.contains_key("plugin-bridge")
      && let Some(bridge) = plugin_bridge(self.plugin_bridge.clone())
    {
      options.insert("plugin-bridge".to_string(), bridge);
    }
    let mut request = json!({ "source": self.source, "target": target, "options": options });
    self.amend.iter().for_each(|amend| amend(&mut request));
    let started: VerifyResult = engine.call("verification/verify", request, None)?;
    poll(engine, &started.stream)
  }

  /// The configuration's entries at each point, then the handlers', each served by `loopback`.
  fn hooks(&self, config: Option<&ResolvedConfig>, loopback: Option<&Loopback>) -> Value {
    let mut points = config.map(|c| c.hooks.clone()).unwrap_or_default();
    for (point, entry) in &self.entries {
      let mut entry = entry.clone();
      if let Some(loopback) = loopback {
        let url = loopback.url(&format!("/{point}/{}", text(&entry["name"])));
        entry.insert(
          "run".to_string(),
          json!({ "kind": "http", "url": url, "headers": { "authorization": loopback.authorization() } }),
        );
      }
      let at = points.entry(point.to_string()).or_insert_with(|| json!([]));
      if let Value::Array(entries) = at {
        entries.push(Value::Object(entry));
      }
    }
    json!({ "version": config.and_then(|c| c.version).unwrap_or(1), "hooks": points })
  }
}

/// Polls the run's stream to its terminal event, collecting every result and warning, and printing
/// the run's report as it arrives (ADR 0059).
fn poll(engine: &Engine, stream: &str) -> Result<VerificationResult, Error> {
  let (mut results, mut warnings, mut reported) = (Vec::new(), Vec::new(), false);
  loop {
    let polled: PollResult = engine.call(
      "events/poll",
      json!({ "streams": [stream], "wait-ms": POLL_WAIT_MS }),
      None,
    )?;
    for event in polled.events {
      match event.kind.as_str() {
        "verification/interaction-result" => results.push(event.payload.clone()),
        "verification/warning" => warnings.push(event.payload.clone()),
        "verification/report" => {
          println!("{}", event.payload.get("text").map(text).unwrap_or_default());
          reported = true;
        }
        _ => {}
      }
      if event.last == Some(true) {
        if reported {
          println!(); // sets the report apart from what the test harness prints next
        }
        let result = VerificationResult {
          status: event.payload.get("status").map(text).unwrap_or_default(),
          summary: event.payload,
          results,
          warnings,
        };
        return match result.status.as_str() {
          "failed" => Err(Error::VerificationFailed(Box::new(VerificationFailed::new(
            result,
          )))),
          _ => Ok(result),
        };
      }
    }
  }
}

fn text(value: &Value) -> String {
  value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// `path` against the working directory when it has no root (the rule `janus` states for a component).
/// How the engine starts `janus-plugin-bridge` (ADR 0112): `program`, else `JANUS_PLUGIN_BRIDGE`, as a
/// subprocess component that may read the plugins' directory and nothing else of the environment.
pub(crate) fn plugin_bridge(program: Option<PathBuf>) -> Option<Value> {
  let program = program.or_else(|| {
    std::env::var_os("JANUS_PLUGIN_BRIDGE")
      .filter(|p| !p.is_empty())
      .map(PathBuf::from)
  })?;
  let reference = resolved_path(&program).to_string_lossy().into_owned();
  Some(json!({
    "source": { "kind": "subprocess", "reference": reference },
    "grants": { "env": ["PACT_PLUGIN_DIR", "HOME", "USERPROFILE", "PACT_DO_NOT_TRACK", "RUST_LOG"] },
    "limits": { "deadline-ms": 30_000 },
  }))
}

fn resolved_path(path: &Path) -> PathBuf {
  if has_root(&path.to_string_lossy()) {
    path.to_path_buf()
  } else {
    absolute(path)
  }
}

/// `path` with no `.` or `..` segment left in it.
fn normalised(path: &Path) -> PathBuf {
  let mut normal = PathBuf::new();
  for component in path.components() {
    match component {
      Component::CurDir => {}
      Component::ParentDir => {
        normal.pop();
      }
      other => normal.push(other),
    }
  }
  normal
}
