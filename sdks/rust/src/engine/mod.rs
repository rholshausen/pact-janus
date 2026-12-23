//! The engine as the idiomatic layer sees it: operations over a frame pipe (ADR 0002, ADR 0023). The
//! frames and every result are the generated bindings' types; this module pairs a request with its
//! answer and turns an error frame into a [`JanusError`](crate::JanusError).
//!
//! The subprocess embedding is the primary one (ADR 0124 decision 1): [`SubprocessPipe`] runs
//! `janus-engine`, the one [`release`] resolves unless told which. Anything else that carries frames,
//! a test double or a linked engine (staged plan S6.1a7), implements [`FramePipe`].

mod log;
// Written by tools/engine-pin, as it writes it.
#[rustfmt::skip]
mod pin;
pub mod release;
mod subprocess;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

pub use self::subprocess::{SubprocessOptions, SubprocessPipe};
use crate::errors::{Error, JanusError};
use crate::generated::protocol::{HelloResult, RequestFrame, RequestFrameType, ResponseFrame};

/// One frame in, one frame back: everything above this speaks frames, everything below it is one
/// embedding's way of carrying them.
pub trait FramePipe: Send {
  /// Sends one request frame and answers the response frame carrying the same `id`, or an error whose
  /// `id` is empty, when the engine could not read the frame (engine-protocol spec §4.4).
  fn exchange(&mut self, frame: RequestFrame) -> Result<ResponseFrame, Error>;
  /// Ends the embedding (engine-protocol spec §6): for a subprocess, closing its stdin.
  fn close(&mut self) -> Result<(), Error>;
}

/// The only protocol version this SDK speaks (engine-protocol spec §5).
const PROTOCOL_VERSION: u64 = 1;

/// What this SDK calls itself in `engine/hello`.
pub(crate) const SDK_NAME: &str = "pact-janus-rust";

/// An engine over a pipe, after its handshake. Shared by a test and the thread draining its stream.
pub(crate) struct Engine {
  pipe: Mutex<Box<dyn FramePipe>>,
  next_id: AtomicU64,
}

impl Engine {
  /// Opens an engine over `pipe`: the handshake, then nothing until the first operation.
  pub(crate) fn start(pipe: Box<dyn FramePipe>) -> Result<Engine, Error> {
    let engine = Engine {
      pipe: Mutex::new(pipe),
      next_id: AtomicU64::new(0),
    };
    let hello = engine.call::<HelloResult>(
      "engine/hello",
      json!({
        "protocol-versions": [PROTOCOL_VERSION],
        "host": { "name": SDK_NAME, "version": env!("CARGO_PKG_VERSION") },
        // ADR 0063: contracts cross the boundary as their text, so this SDK writes the engine's bytes.
        // ADR 0064: this SDK reports every variant it runs, so the engine holds the suite's verdict.
        "capabilities": { "contract-text": {}, "test-verdicts": {} },
      }),
      None,
    );
    let agreed = hello.and_then(|hello| match hello.protocol_version.get() {
      PROTOCOL_VERSION => Ok(()),
      other => Err(Error::Embedding(format!(
        "the engine agreed protocol version {other}; this SDK speaks only {PROTOCOL_VERSION}"
      ))),
    });
    if let Err(error) = agreed {
      let _ = engine.close();
      return Err(error);
    }
    Ok(engine)
  }

  /// Sends `op` with `body`, and reads its answer as `R`. `context` says what the SDK was doing, in
  /// an engine error's text.
  pub(crate) fn call<R: DeserializeOwned>(
    &self,
    op: &str,
    body: Value,
    context: Option<&str>,
  ) -> Result<R, Error> {
    let id = format!("r-{}", self.next_id.fetch_add(1, Ordering::Relaxed) + 1);
    let body = match body {
      Value::Object(body) => body,
      _ => Map::new(),
    };
    let frame = RequestFrame {
      body,
      id: id
        .parse()
        .map_err(|e| Error::Embedding(format!("a request id: {e}")))?,
      op: op.to_string(),
      type_: RequestFrameType::Request,
      extra: Map::new(),
    };
    let response = self
      .pipe
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .exchange(frame)?;
    let ok = match response {
      ResponseFrame::Variant0 { ok, .. } => ok,
      ResponseFrame::Variant1 { error, .. } => {
        return Err(Error::Engine(Box::new(JanusError::new(
          error,
          context.map(str::to_string),
        ))));
      }
    };
    serde_json::from_value(Value::Object(ok)).map_err(|e| {
      Error::Embedding(format!(
        "the engine's answer to '{op}' is not what the protocol says: {e}"
      ))
    })
  }

  pub(crate) fn close(&self) -> Result<(), Error> {
    self
      .pipe
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .close()
  }
}
