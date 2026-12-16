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
