//! The engine a `lifecycle` or `variants` case runs against: a frame pipe that records every
//! operation the SDK sends and answers from the case's script (conformance/README.md §3). What these
//! cases check is what the SDK sends and what it does with what comes back, not what an engine decides.

use std::sync::{Arc, Mutex, MutexGuard};

use pact_janus::Error;
use pact_janus::engine::FramePipe;
use pact_janus::generated::protocol::{RequestFrame, ResponseFrame};
use serde_json::{Map, Value, json};

pub const CONSUMER: &str = "web-app";
pub const PROVIDER: &str = "orders-api";

/// What the SDK sent, and whether it ended the engine.
#[derive(Default)]
pub struct Recorded {
  pub ops: Vec<String>,
  pub bodies: Vec<Map<String, Value>>,
  pub closed: bool,
  handles: usize,
}

impl Recorded {
  /// The first frame body sent for `op`.
  pub fn body_of(&self, op: &str) -> Option<&Map<String, Value>> {
    self
      .ops
      .iter()
      .position(|sent| sent == op)
      .map(|at| &self.bodies[at])
  }
}

/// The scripted engine; clones share what it recorded, so a case reads it after the SDK is done.
#[derive(Clone)]
pub struct ScriptedPipe {
  script: Arc<Value>,
  recorded: Arc<Mutex<Recorded>>,
}

impl ScriptedPipe {
  pub fn new(script: Value) -> ScriptedPipe {
    ScriptedPipe {
      script: Arc::new(script),
      recorded: Arc::default(),
    }
  }

  pub fn recorded(&self) -> MutexGuard<'_, Recorded> {
    self.recorded.lock().unwrap_or_else(|p| p.into_inner())
  }

  fn reply(&self, op: &str, body: &Map<String, Value>, recorded: &mut Recorded) -> Value {
    let script = &*self.script;
    match op {
      "engine/hello" => json!({
        "protocol-version": 1,
        "engine": { "name": "scripted", "version": "0.0.0" },
        "capabilities": script.get("capabilities").cloned().unwrap_or_else(|| json!({ "config-loading": {} })),
      }),
      "consumer-session/create" => json!({ "session": "s-1" }),
      "consumer-session/add-interaction" => {
        recorded.handles += 1;
        json!({ "handle": format!("i-{}", recorded.handles) })
      }
      "consumer-session/start-transport" => {
        json!({ "endpoint": { "kind": "http", "base-url": "http://127.0.0.1:1" } })
      }
      "consumer-session/variants" => {
        json!({ "variants": script.get("variants").cloned().unwrap_or_else(|| json!([{ "id": "base", "label": "base" }])) })
      }
      "consumer-session/serve-variant" => {
        let variant = body["variant"].as_str().unwrap_or_default();
        match script["served"].get(variant) {
          Some(parts) => json!({ "parts": parts }),
          None => json!({}),
        }
      }
      "consumer-session/report-variant" => {
        // The case's result for this variant, else the report's own verdict (README §3).
        let variant = body["variant"].as_str().unwrap_or_default();
        let mut test = json!({ "status": body["status"] });
        if let Some(reason) = body.get("reason") {
          test["reason"] = reason.clone();
        }
        let result = script["reports"].get(variant).cloned().unwrap_or_else(|| {
          json!({ "variant": variant, "status": if body["status"] == "passed" { "verified" } else { "failed" }, "test": test })
        });
        json!({ "result": result })
      }
      "consumer-session/finalise" => {
        let results = script.get("results").cloned().unwrap_or_else(|| {
          Value::Array(
            (1..=recorded.handles)
              .map(|i| json!({ "handle": format!("i-{i}"), "status": "verified" }))
              .collect(),
          )
        });
        let mut answer = json!({ "results": results });
        if let Some(refused) = script.get("refused") {
          answer["refused"] = refused.clone();
        }
        if script["withhold-contract"] != true {
          self.contract(body.get("write"), recorded, &mut answer);
        }
        answer
      }
      _ => json!({}),
    }
  }

  /// The contract, as a real engine answers it. Asked to write it (ADR 0065), it writes its text to the
  /// file, as the engine's host would, and answers the path; otherwise its text to a host that declared
  /// 'contract-text' (ADR 0063), else the document. A case's 'contract-text' is that text exactly;
  /// without one, it is the case's document written compactly.
  fn contract(&self, write: Option<&Value>, recorded: &Recorded, answer: &mut Value) {
    let contract = self.script.get("contract").cloned().unwrap_or_else(|| {
      json!({ "$format": "janus-contract/1", "consumer": { "name": CONSUMER }, "provider": { "name": PROVIDER }, "interactions": [] })
    });
    let text = self.script["contract-text"]
      .as_str()
      .map_or_else(|| format!("{contract}\n"), str::to_string);
    if let Some(path) = write.and_then(|w| w["path"].as_str()) {
      let path = std::path::Path::new(path);
      std::fs::create_dir_all(path.parent().expect("a contract's directory"))
        .expect("the contract's directory");
      std::fs::write(path, &text).expect("the contract");
      answer["written"] = Value::from(path.to_string_lossy().into_owned());
      return;
    }
    let declared = recorded
      .body_of("engine/hello")
      .is_some_and(|hello| hello["capabilities"].get("contract-text").is_some());
    if declared {
      answer["contract-text"] = Value::from(text);
    } else {
      answer["contract"] = contract;
    }
  }
}

impl FramePipe for ScriptedPipe {
  fn exchange(&mut self, frame: RequestFrame) -> Result<ResponseFrame, Error> {
    let mut recorded = self.recorded();
    recorded.ops.push(frame.op.clone());
    recorded.bodies.push(frame.body.clone());
    let id = frame.id.to_string();
    // `after` answers that many calls the default way first: the engine that dies mid-loop.
    let before = recorded.ops.iter().filter(|op| **op == frame.op).count() - 1;
    let scripted = &self.script["errors"][&frame.op];
    let answer = if scripted.is_object() && before as u64 >= scripted["after"].as_u64().unwrap_or(0) {
      let mut details = scripted["details"].as_object().cloned().unwrap_or_default();
      if let Some(problems) = scripted.get("problems") {
        details.insert("problems".to_string(), problems.clone());
      }
      json!({
        "type": "response",
        "id": id,
        "error": {
          "code": scripted["code"],
          "message": scripted.get("message").cloned().unwrap_or_else(|| scripted["code"].clone()),
          "category": "request",
          "details": details,
        },
      })
    } else {
      let ok = self.reply(&frame.op, &frame.body, &mut recorded);
      json!({ "type": "response", "id": id, "ok": ok })
    };
    Ok(serde_json::from_value(answer).expect("a response frame"))
  }

  fn close(&mut self) -> Result<(), Error> {
    self.recorded().closed = true;
    Ok(())
  }
}
