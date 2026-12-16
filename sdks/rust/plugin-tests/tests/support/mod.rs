//! What the ported tests share (ADR 0131): whether the bridge and the plugins are there, and the check that
//! a test's contract records what `janus upgrade` writes from the pact pact_consumer 1.4.11 wrote running the
//! same test, which is under `pacts/`.

use std::path::PathBuf;

use pact_janus::__facade::{Engine, plugin_bridge};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

/// The check that the contract `<name>.janus.json` records the interaction `description` as `janus upgrade`
/// writes it from `pacts/<name>.json`, made when it is dropped, after what the test declared after it.
pub struct Recorded {
  name: &'static str,
  description: &'static str,
}

/// The check for `description`, or `None` when the bridge or the plugins are not named and the test is
/// skipped, which `JANUS_PLUGINS_REQUIRED` makes a failure.
pub fn recorded(name: &'static str, description: &'static str) -> Option<Recorded> {
  let unset: Vec<&str> = ["JANUS_PLUGIN_BRIDGE", "PACT_PLUGIN_DIR"]
    .into_iter()
    .filter(|name| std::env::var_os(name).is_none_or(|value| value.is_empty()))
    .collect();
  if unset.is_empty() {
    return Some(Recorded { name, description });
  }
  if std::env::var_os("JANUS_PLUGINS_REQUIRED").is_some_and(|value| !value.is_empty()) {
    panic!("JANUS_PLUGINS_REQUIRED is set, and {} is not", unset.join(" and "));
  }
  eprintln!("skipped: {} is not set", unset.join(" and "));
  None
}

impl Drop for Recorded {
  fn drop(&mut self) {
    if std::thread::panicking() {
      return;
    }
    let output = std::env::var("PACT_OUTPUT_DIR").unwrap_or_else(|_| "target/pacts".to_string());
    let contract = read(PathBuf::from(output).join(format!("{}.janus.json", self.name)));
    let upgraded = upgrade(read(PathBuf::from("pacts").join(format!("{}.json", self.name))));
    assert_eq!(
      interaction(&contract, self.description),
      interaction(&upgraded, self.description)
    );
    // The configuration the interaction's plugins were given, which the contract keeps by its digest.
    let configurations = |of: &Value| {
      let digests: Vec<String> = interaction(of, self.description)["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|plugin| plugin["configuration"].as_str().map(str::to_string))
        .collect();
      digests
        .iter()
        .map(|digest| of["plugin-configurations"][digest].clone())
        .collect::<Vec<_>>()
    };
    assert_eq!(configurations(&contract), configurations(&upgraded));
  }
}

fn read(path: PathBuf) -> Value {
  let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
  serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `janus upgrade` of `pact`, through the bridge.
fn upgrade(pact: Value) -> Value {
  let engine = Engine::start().expect("the engine starts");
  let answer = engine
    .call(
      "upgrade/pact",
      json!({ "pact": pact, "options": { "plugin-bridge": plugin_bridge() } }),
    )
    .expect("the pact upgrades");
  serde_json::from_str(answer["contract-text"].as_str().expect("a contract's text")).expect("a contract")
}

/// The interaction `description`, without what only the library that wrote a pact decides and no plugin
/// reads: in a plugin transport's pact, the interaction's key, the test's name and its markup, and the pact's
/// own versions.
fn interaction(contract: &Value, description: &str) -> Value {
  let mut found = contract["interactions"]
    .as_array()
    .into_iter()
    .flatten()
    .find(|interaction| interaction["description"] == description)
    .unwrap_or_else(|| panic!("no interaction '{description}' in {contract}"))
    .clone();
  for variant in found["selection"]["variants"].as_array_mut().into_iter().flatten() {
    let request = &mut variant["parts"]["request"];
    if let Some(pact) = request.pointer_mut("/pact/content").filter(|pact| pact.is_object()) {
      if let Some(metadata) = pact["metadata"].as_object_mut() {
        metadata.retain(|name, _| name == "plugins");
      }
      if let Some(first) = pact.pointer_mut("/interactions/0").and_then(Value::as_object_mut) {
        for name in ["key", "comments", "interactionMarkup"] {
          first.remove(name);
        }
      }
      if let Some(request) = request.as_object_mut() {
        request.remove("key");
      }
    }
  }
  found
}
