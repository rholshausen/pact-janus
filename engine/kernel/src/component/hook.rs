//! The hook interface's request/result documents and native-binding trait (component-interfaces
//! spec §8, `schemas/v1/hook.schema.json`): one operation, `hook/invoke`, carrying the same two
//! documents every other hook implementation carries (lifecycle-hooks spec §2.3).
//!
//! The *system* around it — which points exist, how they are ordered, what a failure means, how
//! configuration and secrets reach them — is design 2.7's and lives in [`crate::hooks`]. A hook
//! component is one implementation of a hook point, not the only one, and this module is
//! deliberately just the call.

use super::ComponentError;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Invoke {
  pub point: String,
  /// Design 2.7's `HookContext`, assembled by the engine for this point.
  pub context: Value,
  /// The hook entry's own configuration, already interpolated — a component receives values, never
  /// templates (ADR 0014).
  pub config: Option<Value>,
  /// How long this invocation has (lifecycle-hooks spec §5.4). Not in the schema's request body,
  /// which carries it inside `context` as `deadline-ms`; passed alongside here so a native binding
  /// does not have to dig it back out of a document to honour it.
  pub deadline_ms: u64,
}

/// Native binding (spec §9.1). The result document is design 2.7's [`crate::hooks::InvokeResult`],
/// which is where it is parsed and where its changes are governed — a component that answers with
/// a change it did not declare is refused there, by the same code that refuses a script's.
pub trait HookComponent: Send + Sync {
  fn invoke(&self, req: Invoke) -> Result<Value, ComponentError>;
}

/// What a hook component's handshake declares it does (component-interfaces spec §3.3's
/// `contributes.hook-points`, ADR 0121 decision 3): the points it serves, each with the context members
/// it may change there. An entry at a point it does not declare is refused before the run, and a change
/// it does not declare at the point is refused when it is made, whatever its entry lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookPoints(BTreeMap<String, Vec<String>>);

impl HookPoints {
  /// The points `hello` declares. A point listed twice declares the changes of both entries; a point
  /// this engine does not know is kept, because the vocabulary is open (lifecycle-hooks spec §12.2), and
  /// nothing can configure it.
  pub fn read(hello: &Value) -> Result<HookPoints, String> {
    let Some(entries) = hello.pointer("/contributes/hook-points") else {
      return Ok(HookPoints::default());
    };
    let entries = entries
      .as_array()
      .ok_or("'contributes.hook-points' is not an array")?;
    let mut points: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
      let point = entry
        .get("point")
        .and_then(Value::as_str)
        .filter(|point| !point.is_empty())
        .ok_or_else(|| format!("'contributes.hook-points[{index}]' names no point"))?;
      let changes = match entry.get("changes") {
        None => Vec::new(),
        Some(changes) => changes
          .as_array()
          .and_then(|changes| changes.iter().map(|c| c.as_str().map(str::to_string)).collect())
          .ok_or_else(|| format!("'contributes.hook-points[{index}].changes' is not an array of paths"))?,
      };
      let declared = points.entry(point.to_string()).or_default();
      for change in changes {
        if !declared.contains(&change) {
          declared.push(change);
        }
      }
    }
    Ok(HookPoints(points))
  }

  /// One point the component serves, changing `changes` there.
  pub fn with(mut self, point: &str, changes: &[&str]) -> HookPoints {
    self.0.insert(
      point.to_string(),
      changes.iter().map(|change| change.to_string()).collect(),
    );
    self
  }

  pub fn is_empty(&self) -> bool {
    self.0.is_empty()
  }

  /// Whether the component serves `point`.
  pub fn declares(&self, point: &str) -> bool {
    self.0.contains_key(point)
  }

  /// The context members the component may change at `point`: none at a point it does not serve.
  pub fn changes(&self, point: &str) -> &[String] {
    self.0.get(point).map(Vec::as_slice).unwrap_or_default()
  }

  /// The points it serves, in order.
  pub fn points(&self) -> Vec<String> {
    self.0.keys().cloned().collect()
  }
}

/// A hook component a run can call: the interface bound, and what its handshake declares (ADR 0121).
/// A declared component's comes from its loader, an embedding's from its registration.
#[derive(Clone)]
pub struct BoundHook {
  pub component: Arc<dyn HookComponent>,
  pub points: HookPoints,
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use serde_json::json;

  #[test]
  fn hook_points_are_read_from_a_handshake() {
    let points = HookPoints::read(&json!({ "contributes": { "hook-points": [
      { "point": "before-request", "changes": ["parts.request.headers"] },
      { "point": "before-verification" },
      { "point": "before-request", "changes": ["parts.request.metadata", "parts.request.headers"] },
    ] } }))
    .expect("read");
    assert_eq!(points.points(), vec!["before-request", "before-verification"]);
    assert_eq!(
      points.changes("before-request"),
      ["parts.request.headers", "parts.request.metadata"]
    );
    assert!(points.changes("before-verification").is_empty());
    assert!(!points.declares("state-setup"));
    assert!(points.changes("state-setup").is_empty());
  }

  #[test]
  fn malformed_hook_points_are_refused() {
    for (hello, says) in [
      (json!({ "contributes": { "hook-points": {} } }), "not an array"),
      (
        json!({ "contributes": { "hook-points": [ {} ] } }),
        "names no point",
      ),
      (
        json!({ "contributes": { "hook-points": [ { "point": "x", "changes": "y" } ] } }),
        "not an array of paths",
      ),
    ] {
      let refused = HookPoints::read(&hello).expect_err("refused");
      assert!(refused.contains(says), "{refused}");
    }
    assert!(HookPoints::read(&json!({})).expect("none").is_empty());
  }
}
