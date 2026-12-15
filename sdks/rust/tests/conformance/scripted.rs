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
  /// What the SDK's endpoint answered each of the script's `invoke` calls (provider cases).
  pub invocations: Vec<Value>,
  handles: usize,
  polled: bool,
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
      "config/load" => {
        json!({ "config": script.get("config").cloned().unwrap_or_else(|| json!({ "version": 1, "hooks": {} })) })
      }
      "verification/verify" => json!({ "session": "vs-1", "stream": "s-1" }),
      "events/poll" => self.poll(recorded),
      "provider-shape-session/create" => json!({ "session": "r-1" }),
      "provider-shape-session/observe" => {
        let observations = recorded
          .ops
          .iter()
          .filter(|op| *op == "provider-shape-session/observe")
          .count();
        json!({ "observations": observations, "interactions": 1 })
      }
      "provider-shape-session/finalise" => {
        // As the engine's host would (ADR 0086 decision 7): the shape to the file the request names.
        let shape = json!({ "$format": "janus-provider-shape/1", "provider": { "name": PROVIDER }, "provenance": "recorded", "interactions": [] });
        match body.get("write").and_then(|w| w["path"].as_str()) {
          Some(path) => {
            let path = std::path::Path::new(path);
            std::fs::create_dir_all(path.parent().expect("a shape's directory"))
              .expect("the shape's directory");
            std::fs::write(path, format!("{shape}\n")).expect("the shape");
            json!({ "provider-shape": shape, "written": path.to_string_lossy() })
          }
          None => json!({ "provider-shape": shape }),
        }
      }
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

  /// The run's stream, all at once: the script's hooks are called first, as the engine would call them
  /// during the run, then its events and the terminal one (README §3).
  fn poll(&self, recorded: &mut Recorded) -> Value {
    if recorded.polled {
      return json!({ "events": [] });
    }
    recorded.polled = true;
    for invoke in self.script["invoke"].as_array().into_iter().flatten() {
      let answered = invoked(recorded.body_of("verification/verify"), invoke);
      recorded.invocations.push(answered);
    }
    let mut events: Vec<Value> = self.script.get("events").and_then(Value::as_array).cloned().unwrap_or_else(|| {
      vec![json!({
        "kind": "verification/interaction-result",
        "payload": {
          "interaction": { "contract": { "consumer": CONSUMER, "provider": PROVIDER }, "index": 0, "description": "get an order" },
          "variant": "base",
          "status": "verified",
        },
      })]
    });
    let summary = self
      .script
      .get("summary")
      .cloned()
      .unwrap_or_else(|| json!({ "status": "verified", "variants": { "verified": 1, "failed": 0 } }));
    events.push(json!({ "kind": "verification/finished", "payload": summary }));
    let count = events.len();
    let events: Vec<Value> = events
      .into_iter()
      .enumerate()
      .map(|(i, mut event)| {
        event["stream"] = Value::from("s-1");
        event["seq"] = Value::from(i + 1);
        if i + 1 == count {
          event["last"] = Value::Bool(true);
        }
        event
      })
      .collect();
    json!({ "events": events })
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

/// POSTs `invoke`'s context to the hook entry the `verify` frame names, with its headers.
fn invoked(verify: Option<&Map<String, Value>>, invoke: &Value) -> Value {
  let entries = verify.and_then(|v| {
    v["target"]["hooks"]["hooks"][invoke["point"].as_str().unwrap_or_default()]
      .as_array()
      .cloned()
  });
  let entry = entries
    .into_iter()
    .flatten()
    .find(|e| e["name"] == invoke["hook"])
    .unwrap_or_else(|| {
      panic!(
        "the verify frame has no '{}' hook at '{}'",
        invoke["hook"], invoke["point"]
      )
    });
  let url = entry["run"]["url"].as_str().expect("an http hook's url");
  let mut request = ureq::http::Request::builder()
    .method("POST")
    .uri(url)
    .header("content-type", "application/json");
  for (name, value) in entry["run"]["headers"].as_object().into_iter().flatten() {
    if !(name == "authorization" && invoke["authorised"] == false) {
      request = request.header(name, value.as_str().unwrap_or_default());
    }
  }
  let request = request
    .body(invoke["context"].to_string())
    .expect("a hook request");
  let agent = ureq::Agent::config_builder()
    .http_status_as_error(false)
    .build()
    .new_agent();
  let mut response = agent.run(request).unwrap_or_else(|e| panic!("POST {url}: {e}"));
  let text = response
    .body_mut()
    .read_to_string()
    .expect("the endpoint's answer");
  let mut answered = json!({ "status": response.status().as_u16() });
  if !text.is_empty() {
    answered["result"] = serde_json::from_str(&text).unwrap_or(Value::String(text));
  }
  answered
}
