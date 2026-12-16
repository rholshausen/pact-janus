//! What a compatibility facade built on this SDK reaches the engine through (ADR 0129 decision 4): the
//! engine the SDK would start, and the protocol's operations by name. Its own layer, `facade`, in
//! thinness.json, with the facades it serves.

use serde_json::Value;

use crate::Error;

/// One `janus-engine`, resolved and started as a [`Janus`](crate::Janus)'s is; ended when dropped.
pub struct Engine(crate::engine::Engine);

impl Engine {
  pub fn start() -> Result<Engine, Error> {
    crate::janus::start_engine(None, &Default::default()).map(Engine)
  }

  /// Sends `op` with `body`, and answers the result's body.
  pub fn call(&self, op: &str, body: Value) -> Result<Value, Error> {
    self.0.call(op, body, None)
  }
}

impl Drop for Engine {
  fn drop(&mut self) {
    let _ = self.0.close();
  }
}

/// How the engine starts `janus-plugin-bridge`, from `JANUS_PLUGIN_BRIDGE`, as this SDK's verifier declares
/// it: a session's `config.plugin-bridge`, or `None` when the variable names no program.
pub fn plugin_bridge() -> Option<Value> {
  crate::verifier::plugin_bridge(None)
}

/// A verifier whose `verification/verify` request has `document` as its source, so a facade can send pacts
/// it holds as text (ADR 0132).
pub fn verifier<'h>(provider_url: impl Into<String>, document: Value) -> crate::Verifier<'h> {
  crate::Verifier::new(provider_url, crate::Source::Pacts(Vec::new()))
    .amend(move |request| request["source"] = document.clone())
}

/// Adds `entry`, a hook entry with its own `run`, at `point`, after the verifier's handlers there.
pub fn hook<'h>(verifier: crate::Verifier<'h>, point: &'static str, entry: Value) -> crate::Verifier<'h> {
  verifier.amend(move |request| {
    let hooks = &mut request["target"]["hooks"];
    if hooks.is_null() {
      *hooks = serde_json::json!({ "version": 1, "hooks": {} });
    }
    let at = &mut hooks["hooks"][point];
    if at.is_null() {
      *at = Value::Array(Vec::new());
    }
    if let Value::Array(entries) = at {
      entries.push(entry.clone());
    }
  })
}

/// Adds a transport binding, as `verification/verify`'s target spells one, after the HTTP transport's.
pub fn binding(verifier: crate::Verifier<'_>, binding: Value) -> crate::Verifier<'_> {
  verifier.amend(move |request| {
    if let Value::Array(bindings) = &mut request["target"]["transports"] {
      bindings.push(binding.clone());
    }
  })
}

/// A state handler for every provider state: `handler` is called with whether it sets the state up and
/// the hook context, at `state-setup` and, with `teardown`, at `state-teardown`.
pub fn every_state<'h, R: crate::Handled, F: std::future::Future<Output = R> + 'h>(
  verifier: crate::Verifier<'h>,
  teardown: bool,
  handler: impl Fn(bool, serde_json::Map<String, Value>) -> F + 'h,
) -> crate::Verifier<'h> {
  let handler = std::rc::Rc::new(handler);
  let entry = serde_json::json!({ "name": verifier.named("state-setup", "state") });
  let at = |setup: bool| {
    let handler = handler.clone();
    crate::verifier::responder(move |context| handler(setup, context))
  };
  let verifier = verifier.declare("state-setup", entry.clone(), at(true));
  match teardown {
    true => verifier.declare("state-teardown", entry, at(false)),
    false => verifier,
  }
}
