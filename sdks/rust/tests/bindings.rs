//! The generated bindings read what the engine and the specifications write, and write it back
//! unchanged (staged plan S6.1a1, ADR 0124): every frame in the engine protocol's worked examples
//! through its envelope type, the `engine/hello` bodies among them through `Hello` and `HelloResult`,
//! and every contract in the corpus through `Contract`.
//!
//! The documents are the specification's. They are read from `JANUS_SPEC` when it names a directory (an
//! unpacked `janus-spec.tar.gz`, whose paths are the repository's), and from this repository otherwise.

use pact_janus::generated::{contract, protocol};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn spec() -> PathBuf {
  std::env::var_os("JANUS_SPEC")
    .map(PathBuf::from)
    .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn files(dir: &Path, suffix: &str) -> Vec<PathBuf> {
  let mut found = Vec::new();
  for entry in std::fs::read_dir(dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display())) {
    let path = entry.unwrap().path();
    if path.is_dir() {
      found.extend(files(&path, suffix));
    } else if path.to_string_lossy().ends_with(suffix) {
      found.push(path);
    }
  }
  found.sort();
  found
}

/// Every ```` ```json ```` block in a Markdown file.
fn json_blocks(path: &Path) -> Vec<Value> {
  let text = std::fs::read_to_string(path).unwrap();
  let mut blocks = Vec::new();
  let mut current: Option<String> = None;
  for line in text.lines() {
    match (&mut current, line.trim_start()) {
      (None, "```json") => current = Some(String::new()),
      (Some(block), "```") => {
        blocks.push(
          serde_json::from_str(block).unwrap_or_else(|err| panic!("{}: a json block: {err}", path.display())),
        );
        current = None;
      }
      (Some(block), _) => {
        block.push_str(line);
        block.push('\n');
      }
      _ => {}
    }
  }
  blocks
}

/// `value` read as `T` and written back is `value`.
fn round_trips<T: DeserializeOwned + Serialize>(value: &Value, what: &str) {
  let read: T = serde_json::from_value(value.clone())
    .unwrap_or_else(|err| panic!("{what} is not a {}: {err}\n{value:#}", std::any::type_name::<T>()));
  let written = serde_json::to_value(&read).unwrap();
  let mut changed = Vec::new();
  differences(value, &written, String::new(), &mut changed);
  assert!(
    changed.is_empty(),
    "{what} changed when read as {} and written back:\n  {}",
    std::any::type_name::<T>(),
    changed.join("\n  ")
  );
}

/// Where `written` is not `original`, as JSON pointers.
fn differences(original: &Value, written: &Value, at: String, out: &mut Vec<String>) {
  match (original, written) {
    (Value::Object(a), Value::Object(b)) => {
      for (key, value) in a {
        let path = format!("{at}/{key}");
        match b.get(key) {
          Some(other) => differences(value, other, path, out),
          None => out.push(format!("{path}: dropped (was {value})")),
        }
      }
      for key in b.keys().filter(|key| !a.contains_key(*key)) {
        out.push(format!("{at}/{key}: added ({})", b[key]));
      }
    }
    (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
      for (index, (x, y)) in a.iter().zip(b).enumerate() {
        differences(x, y, format!("{at}/{index}"), out);
      }
    }
    _ if original != written => out.push(format!("{at}: {original} became {written}")),
    _ => {}
  }
}

#[test]
fn every_example_frame_round_trips_through_its_envelope() {
  let mut frames = 0;
  let mut hellos = 0;
  for path in files(
    &spec().join("Documentation/specs/engine-protocol/examples"),
    ".md",
  ) {
    for (index, frame) in json_blocks(&path).iter().enumerate() {
      let what = format!("{} block {index}", path.display());
      match frame["type"].as_str() {
        Some("request") => {
          round_trips::<protocol::RequestFrame>(frame, &what);
          if frame["op"] == "engine/hello" {
            round_trips::<protocol::Hello>(&frame["body"], &what);
            hellos += 1;
          }
        }
        Some("response") => {
          round_trips::<protocol::ResponseFrame>(frame, &what);
          if frame["ok"]["engine"].is_object() {
            round_trips::<protocol::HelloResult>(&frame["ok"], &what);
          }
        }
        Some("event") => round_trips::<protocol::EventFrame>(frame, &what),
        other => panic!("{what}: a frame of type {other:?}"),
      }
      frames += 1;
    }
  }
  assert!(frames > 50, "only {frames} example frames found");
  assert!(hellos > 0, "no engine/hello among the examples");
}

#[test]
fn every_corpus_contract_round_trips_through_contract() {
  let contracts = files(&spec().join("corpora/contracts"), ".janus.json");
  assert!(!contracts.is_empty(), "no contracts in the corpus");
  for path in contracts {
    let value: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    round_trips::<contract::Contract>(&value, &path.display().to_string());
  }
}

#[test]
fn vocabularies_are_constants_with_their_known_values() {
  use protocol::vocabulary::request_frame_op;
  assert_eq!(request_frame_op::ENGINE_HELLO, "engine/hello");
  assert!(request_frame_op::KNOWN.contains(&"consumer-session/create"));
}
