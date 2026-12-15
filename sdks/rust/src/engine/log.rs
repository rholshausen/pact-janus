//! The engine's logs, as Rust's own (ADR 0061): with a `tracing` subscriber installed, the engine
//! writes each event as a JSON line on its stderr (`JANUS_LOG_FORMAT=json`) and this logs it to the
//! target `pact_janus::engine` at its own level, reading its level, target and fields and nothing
//! written for a person. How much the engine logs is what the subscriber shows for that target. With
//! no subscriber there is nowhere to send them, so the engine's stderr is the test's, at `warn`. A
//! `RUST_LOG` that is set is passed as given, either way.

use std::io::{BufRead, BufReader};
use std::process::{ChildStderr, Command};
use std::thread::JoinHandle;

use serde_json::Value;
use tracing::Level;

/// Sets the engine's environment for its logs, and answers whether they are forwarded.
pub(super) fn configure(command: &mut Command, given: Option<String>) -> bool {
  let forwarding = tracing::dispatcher::has_been_set();
  if forwarding {
    command.env("JANUS_LOG_FORMAT", "json");
  }
  let given = given
    .or_else(|| std::env::var("RUST_LOG").ok())
    .filter(|level| !level.trim().is_empty());
  if given.is_none() {
    command.env("RUST_LOG", if forwarding { level() } else { "warn" });
  }
  forwarding
}

/// The most detailed level the subscriber shows for `pact_janus::engine`, as `RUST_LOG` spells it.
fn level() -> &'static str {
  if tracing::enabled!(target: "pact_janus::engine", Level::TRACE) {
    "trace"
  } else if tracing::enabled!(target: "pact_janus::engine", Level::DEBUG) {
    "debug"
  } else if tracing::enabled!(target: "pact_janus::engine", Level::INFO) {
    "info"
  } else if tracing::enabled!(target: "pact_janus::engine", Level::WARN) {
    "warn"
  } else if tracing::enabled!(target: "pact_janus::engine", Level::ERROR) {
    "error"
  } else {
    "off"
  }
}

/// Logs every line of the engine's stderr until it ends, on a thread of its own.
pub(super) fn forward(stderr: ChildStderr) -> JoinHandle<()> {
  std::thread::Builder::new()
    .name("janus-engine-log".to_string())
    .spawn(move || {
      for line in BufReader::new(stderr).lines() {
        match line {
          Ok(line) => log(&line),
          // The engine is gone; so is anything it had left to say.
          Err(_) => return,
        }
      }
    })
    .expect("a thread for the engine's log")
}

/// One line of the engine's stderr: an event at its own level, as `target: message key=value …`. A
/// line that is not one goes to stderr as it is, where an inherited stderr would have shown it:
/// something the engine wrote outside its logs, a crash, or an engine older than `JANUS_LOG_FORMAT`.
fn log(line: &str) {
  if line.trim().is_empty() {
    return;
  }
  let event: Option<Value> = serde_json::from_str(line).ok();
  let Some(level) = event
    .as_ref()
    .and_then(|e| e.get("level"))
    .and_then(Value::as_str)
  else {
    eprintln!("{line}");
    return;
  };
  let event = event.as_ref().expect("an event with a level");
  let mut message = String::new();
  if let Some(target) = event
    .get("target")
    .and_then(Value::as_str)
    .filter(|t| !t.is_empty())
  {
    message.push_str(target);
    message.push_str(": ");
  }
  let fields = event.get("fields").and_then(Value::as_object);
  if let Some(text) = fields.and_then(|f| f.get("message")) {
    message.push_str(&crate::errors::text(text));
  }
  for (key, value) in fields.into_iter().flatten() {
    // `log.target`, `log.module_path`, …: where a library logging through `log` wrote the event,
    // which the engine's own text leaves out too.
    if key != "message" && !key.starts_with("log.") {
      message.push_str(&format!(" {key}={}", crate::errors::text(value)));
    }
  }
  match level.to_ascii_uppercase().as_str() {
    "ERROR" => tracing::error!(target: "pact_janus::engine", "{message}"),
    "WARN" => tracing::warn!(target: "pact_janus::engine", "{message}"),
    "DEBUG" => tracing::debug!(target: "pact_janus::engine", "{message}"),
    "TRACE" => tracing::trace!(target: "pact_janus::engine", "{message}"),
    _ => tracing::info!(target: "pact_janus::engine", "{message}"),
  }
}
