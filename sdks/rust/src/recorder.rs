//! The recording primitives (behavioural spec 'shape-recorder', 'observe', 'observe-message',
//! 'finish-recording'; ADR 0086, ADR 0090). A recorder is one provider-shape session: each answer the
//! test hands it goes to the engine as the HTTP transport presents one, each message as a message
//! producer answers one, and the engine's host writes the shape. Nothing here decodes a body or
//! decides what the shape is.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde_json::{Map, Value, json};

use crate::engine::{Engine, FramePipe, SubprocessOptions};
use crate::errors::Error;
use crate::generated::protocol::ObserveResponseResult;
use crate::interaction::{Request, request_slots};
use crate::janus::{PipeFactory, absolute, lock, start_engine};
use crate::message::MessageSlots;
use crate::verifier::ProducedMessage;

/// What the provider answered: its status, each header's field lines, and its body's octets. An
/// `http::Response` converts into one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordedResponse {
  status: u16,
  headers: Vec<(String, String)>,
  body: Vec<u8>,
}

impl RecordedResponse {
  pub fn new(status: u16) -> RecordedResponse {
    RecordedResponse {
      status,
      ..RecordedResponse::default()
    }
  }

  /// One field line of a header; a header with several lines is called once for each.
  pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> RecordedResponse {
    self.headers.push((name.into(), value.into()));
    self
  }

  pub fn body(mut self, body: impl Into<Vec<u8>>) -> RecordedResponse {
    self.body = body.into();
    self
  }

  /// The answer as the HTTP transport presents a response (component-interfaces spec §5.9).
  fn slots(&self) -> Value {
    let mut slots = json!({ "status": { "content": self.status } });
    let mut lines = Map::new();
    for (name, value) in &self.headers {
      if let Value::Array(values) = lines.entry(name.to_lowercase()).or_insert_with(|| json!([])) {
        values.push(Value::from(value.clone()));
      }
    }
    let content_type = lines
      .get("content-type")
      .and_then(|l| l[0].as_str())
      .map(str::to_string);
    if !lines.is_empty() {
      slots["headers"] = json!({ "content": lines });
    }
    if !self.body.is_empty() {
      slots["body"] = json!({ "content": base64::engine::general_purpose::STANDARD.encode(&self.body), "encoded": "base64" });
      if let Some(content_type) = content_type {
        slots["body"]["content-type"] = Value::from(content_type);
      }
    }
    slots
  }
}

impl<B: AsRef<[u8]>> From<http::Response<B>> for RecordedResponse {
  fn from(response: http::Response<B>) -> RecordedResponse {
    let headers = response.headers().iter();
    RecordedResponse {
      status: response.status().as_u16(),
      headers: headers
        .map(|(n, v)| (n.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
        .collect(),
      body: response.body().as_ref().to_vec(),
    }
  }
}

/// What an observation says besides the answer: what a report calls its entry, the provider states it
/// was given in, and the request it answered, which the engine checks the operation admits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Observation {
  description: Option<String>,
  states: Option<Vec<String>>,
  request: Option<(String, String)>,
}

impl Observation {
  pub fn new() -> Observation {
    Observation::default()
  }

  /// Default: the operation's method and path, `GET /orders/{id}`.
  pub fn description(mut self, description: impl Into<String>) -> Observation {
    self.description = Some(description.into());
    self
  }

  pub fn states<S: Into<String>>(mut self, states: impl IntoIterator<Item = S>) -> Observation {
    self.states = Some(states.into_iter().map(Into::into).collect());
    self
  }

  pub fn request(mut self, method: impl Into<String>, path: impl Into<String>) -> Observation {
    self.request = Some((method.into(), path.into()));
    self
  }
}

/// What an observed message says besides the message: what a report calls its entry, which is
/// required, the provider states it was produced in, and a synchronous message's request.
///
/// ```compile_fail
/// // A message's operation has no method and path to name its entry by.
/// let options = pact_janus::MessageObservation::default();
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct MessageObservation {
  description: String,
  states: Option<Vec<String>>,
  request: Option<ProducedMessage>,
}

impl MessageObservation {
  pub fn described(description: impl Into<String>) -> MessageObservation {
    MessageObservation {
      description: description.into(),
      states: None,
      request: None,
    }
  }

  pub fn states<S: Into<String>>(mut self, states: impl IntoIterator<Item = S>) -> MessageObservation {
    self.states = Some(states.into_iter().map(Into::into).collect());
    self
  }

  /// The message the provider was asked, which makes this a synchronous message's answer.
  pub fn request(mut self, request: ProducedMessage) -> MessageObservation {
    self.request = Some(request);
    self
  }
}

/// How the engine is reached, until it is started.
struct Reach {
  engine: Option<PipeFactory>,
  subprocess: SubprocessOptions,
}

/// The engine and the session, once the first observation has started them.
#[derive(Default)]
struct Recording {
  started: Option<(Arc<Engine>, String)>,
  finished: bool,
}

/// One provider's recorded shape (behavioural spec 'shape-recorder'). Nothing is sent until the first
/// observation; [`finish`](ShapeRecorder::finish) has the engine write it.
///
/// ```no_run
/// use pact_janus::shapes::path_template_alone;
/// use pact_janus::{Observation, RecordedResponse, ShapeRecorder};
///
/// let recorder = ShapeRecorder::new("orders-api");
/// // The provider's own test, which asked for an order and got this answer.
/// let answer = RecordedResponse::new(200).header("Content-Type", "application/json").body(r#"{"id":"66"}"#);
/// recorder.observe(
///   |r| r.method("GET").path(path_template_alone("/orders/{id}")),
///   answer,
///   Observation::new().request("GET", "/orders/66"),
/// )?;
/// recorder.finish()?;
/// # Ok::<(), pact_janus::Error>(())
/// ```
pub struct ShapeRecorder {
  provider: String,
  shape_dir: PathBuf,
  evidence_dir: Option<PathBuf>,
  source: Option<String>,
  policy: Option<Value>,
  reach: Mutex<Reach>,
  recording: Mutex<Recording>,
}

impl ShapeRecorder {
  /// Records `provider`'s shape. Its source is, unless given, the test running on this thread, as the
  /// test harness names it, under its test target's name: `orders::records_an_order`.
  pub fn new(provider: impl Into<String>) -> ShapeRecorder {
    ShapeRecorder {
      provider: provider.into(),
      shape_dir: PathBuf::from("shapes"),
      evidence_dir: None,
      source: running_test(),
      policy: None,
      reach: Mutex::new(Reach {
        engine: None,
        subprocess: SubprocessOptions::default(),
      }),
      recording: Mutex::new(Recording::default()),
    }
  }

  /// Where the shape is written, as `<provider>.provider-shape.json`. Default: `shapes`.
  pub fn shape_dir(mut self, dir: impl Into<PathBuf>) -> ShapeRecorder {
    self.shape_dir = dir.into();
    self
  }

  /// Where the recorder's counts are kept; not a file to publish. Default: `janus/evidence` in the
  /// build's target directory, so `cargo clean` clears stale counts.
  pub fn evidence_dir(mut self, dir: impl Into<PathBuf>) -> ShapeRecorder {
    self.evidence_dir = Some(dir.into());
    self
  }

  /// Whose evidence this is, replaced when it records again.
  pub fn source(mut self, source: impl Into<String>) -> ShapeRecorder {
    self.source = Some(source.into());
    self
  }

  /// The recorder's judgements, `{ "max-options", "min-evidence" }`, passed as given.
  pub fn policy(mut self, policy: Value) -> ShapeRecorder {
    self.policy = Some(policy);
    self
  }

  /// How `janus-engine` is started, as for [`Config::subprocess`](crate::Config::subprocess).
  pub fn subprocess(self, options: SubprocessOptions) -> ShapeRecorder {
    lock(&self.reach).subprocess = options;
    self
  }

  /// Reach the engine through another frame pipe, as for [`Config::engine`](crate::Config::engine).
  pub fn engine(
    self,
    pipe: impl FnMut() -> Result<Box<dyn FramePipe>, Error> + Send + 'static,
  ) -> ShapeRecorder {
    lock(&self.reach).engine = Some(Box::new(pipe));
    self
  }

  /// Records one answer to the operation `describe` writes, as a request's slots are written:
  /// `|r| r.method("GET").path(path_template_alone("/orders/{id}"))`. Refused, before anything is
  /// sent, when the operation's method and path are not a plain value and a plain value or path
  /// template and no description is given.
  #[track_caller]
  pub fn observe(
    &self,
    describe: impl FnOnce(Request) -> Request,
    response: impl Into<RecordedResponse>,
    options: Observation,
  ) -> Result<ObserveResponseResult, Error> {
    let operation = request_slots(describe);
    let description = match options.description {
      Some(description) => description,
      None => described(&operation).unwrap_or_else(|| {
        panic!(
          "observe: name the entry with Observation::description, since the operation's method and path are \
           not a plain value and a plain value or path template"
        )
      }),
    };
    let mut parts = json!({ "response": response.into().slots() });
    if let Some((method, path)) = options.request {
      parts["request"] = json!({ "method": { "content": method }, "path": { "content": path } });
    }
    let mut observe =
      json!({ "description": description, "operation": { "request": operation }, "parts": parts });
    if let Some(states) = options.states {
      observe["states"] = json!(states);
    }
    self.send(observe)
  }

  /// Records one message the provider produced, as the message of the operation `describe` writes,
  /// as a message's slots are written: `|m| m.metadata("queue", "orders.placed")`. The operation is the
  /// message's own, or with [`MessageObservation::request`] the request's.
  #[track_caller]
  pub fn observe_message(
    &self,
    describe: impl FnOnce(MessageSlots) -> MessageSlots,
    message: &ProducedMessage,
    options: MessageObservation,
  ) -> Result<ObserveResponseResult, Error> {
    let (operation, _) = describe(MessageSlots::default()).compiled();
    let slots = |message: &ProducedMessage| {
      message
        .slots()
        .unwrap_or_else(|why| panic!("observe_message: {why}"))
    };
    let mut parts = json!({ "message": slots(message) });
    let part = match &options.request {
      Some(request) => {
        parts["request"] = slots(request);
        "request"
      }
      None => "message",
    };
    let mut observe = json!({ "kind": "message", "description": options.description, "operation": { (part): operation }, "parts": parts });
    if let Some(states) = options.states {
      observe["states"] = json!(states);
    }
    self.send(observe)
  }

  /// `provider-shape-session/observe`, after starting the engine and the session the first time.
  fn send(&self, mut observe: Value) -> Result<ObserveResponseResult, Error> {
    let (engine, session) = self.started()?;
    observe["session"] = Value::from(session);
    engine.call("provider-shape-session/observe", observe, None)
  }

  fn started(&self) -> Result<(Arc<Engine>, String), Error> {
    if let Some(started) = &lock(&self.recording).started {
      return Ok(started.clone());
    }
    // A failed start is not kept: the next observation tries again and reports its own failure.
    let engine = {
      let mut reach = lock(&self.reach);
      let Reach { engine, subprocess } = &mut *reach;
      Arc::new(start_engine(engine.as_mut(), subprocess)?)
    };
    let mut create = json!({ "provider": { "name": self.provider } });
    if let Some(policy) = &self.policy {
      create["policy"] = policy.clone();
    }
    let created: Result<Value, Error> = engine.call("provider-shape-session/create", create, None);
    let session = match created {
      Ok(created) => created["session"].as_str().unwrap_or_default().to_string(),
      Err(error) => {
        let _ = engine.close();
        return Err(error);
      }
    };
    let mut recording = lock(&self.recording);
    Ok(recording.started.get_or_insert((engine, session)).clone())
  }

  /// Has the engine write the shape, merged with every other source's, and ends the engine. `None`
  /// when nothing was observed, or when it has already finished. Refused, before anything is sent,
  /// with no source given or found.
  #[track_caller]
  pub fn finish(&self) -> Result<Option<PathBuf>, Error> {
    let started = {
      let mut recording = lock(&self.recording);
      let first = !recording.finished;
      recording.finished = true;
      if first { recording.started.take() } else { None }
    };
    let Some((engine, session)) = started else {
      return Ok(None);
    };
    let Some(source) = self.source.clone() else {
      let _ = engine.close();
      panic!("finish: name the recorder's source, since it was not made on a test's thread");
    };
    let evidence = self
      .evidence_dir
      .clone()
      .unwrap_or_else(|| target_dir().join("janus").join("evidence"));
    let write = json!({
      "path": absolute(&self.shape_dir.join(format!("{}.provider-shape.json", self.provider))),
      "evidence": absolute(&evidence.join(format!("{}.json", self.provider))),
      "source": source,
    });
    let finalised: Result<Value, Error> = engine.call(
      "provider-shape-session/finalise",
      json!({ "session": session, "write": write }),
      None,
    );
    let closed = engine.close();
    let written = finalised?["written"].as_str().map(PathBuf::from);
    closed.map(|()| written)
  }
}

impl Drop for ShapeRecorder {
  /// An engine still running is ended, with nothing written: `finish` writes the shape.
  fn drop(&mut self) {
    if let Some((engine, _)) = lock(&self.recording).started.take() {
      let _ = engine.close();
    }
  }
}

/// `GET /orders/{id}`: the operation's plain method, and its plain path or path template.
fn described(operation: &Map<String, Value>) -> Option<String> {
  fn plain(slot: &Value) -> Option<&str> {
    (slot["shape"] == "equality")
      .then(|| slot["example"].as_str())
      .flatten()
  }
  let method = plain(operation.get("method")?)?;
  let path = operation.get("path")?;
  let path = plain(path).or_else(|| {
    (path["shape"] == "http:path")
      .then(|| path["template"].as_str())
      .flatten()
  })?;
  Some(format!("{method} {path}"))
}

/// The test running on this thread, as libtest names the thread it runs it on, under its test
/// target's name (the executable's, without the hash Cargo appends).
fn running_test() -> Option<String> {
  let test = std::thread::current()
    .name()
    .filter(|name| *name != "main")?
    .to_string();
  let executable = std::env::current_exe().ok()?;
  let stem = executable.file_stem()?.to_str()?;
  let target = match stem.rsplit_once('-') {
    Some((target, hash)) if hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit()) => target,
    _ => stem,
  };
  Some(format!("{target}::{test}"))
}

/// The build's target directory: the one above the test executable that Cargo tagged, else `target`.
fn target_dir() -> PathBuf {
  let executable = std::env::current_exe().ok();
  let tagged = executable
    .iter()
    .flat_map(|e| e.ancestors())
    .find(|dir| dir.join("CACHEDIR.TAG").is_file());
  tagged.map_or_else(|| PathBuf::from("target"), PathBuf::from)
}
