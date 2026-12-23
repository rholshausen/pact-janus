//! Runs a provider case (README §3): a verifier built from the case's data, its handlers recording each
//! call, `verify` against the case's scripted engine, or, for a live case, the real engine and a
//! provider this driver serves. What this file knows is how Rust spells the primitives; what they must
//! do is the case's.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use pact_janus::engine::SubprocessOptions;
use pact_janus::{Error, ProducedMessage, Source, StateUnsupported, VerificationResult, Verifier};
use serde_json::{Map, Value, json};

use crate::cases::Case;
use crate::compare::{equal, show, subset};
use crate::runner::{engine_command, tempdir};
use crate::scripted::ScriptedPipe;

/// What the child run of a case that expects `printed` writes around `verify`, to find its report in
/// the child's standard output.
pub const PRINTED_FROM: &str = "<<< janus-conformance: verify begins >>>";
pub const PRINTED_TO: &str = "<<< janus-conformance: verify ends >>>";

pub fn run(case: &Case, failures: &mut Vec<String>) {
  let live = case.category == "live";
  let pipe = (!live).then(|| ScriptedPipe::new(case.get("engine").clone()));
  let script = case.get("verifier");
  let expected = case.get("expect");
  let dir = tempdir();
  let provider = live.then(|| serve(case.get("provider")));
  let calls = RefCell::new(Vec::<Value>::new());

  let Some(source) = source(script, &dir) else {
    // Two sources cannot be spelled: `Verifier::new` takes one `Source`. The refusal is the type's.
    check_outcome(expected, &json!({ "error": "refused" }), failures);
    check_engine(expected, pipe.as_ref(), failures);
    return;
  };
  let url = script["provider-url"]
    .as_str()
    .map(str::to_string)
    .or_else(|| provider.as_ref().map(|p| p.0.clone()));
  let mut verifier = Verifier::new(url.unwrap_or_default(), source);
  if let Some(options) = script.get("options") {
    verifier = verifier.options(options.clone());
  }
  if let Some(transport) = script.get("transport") {
    verifier = verifier.transport(transport.clone());
  }
  let config_file = dir.join("verifier.janus.yaml");
  if let Some(config) = script["config"].as_str() {
    std::fs::write(&config_file, config).expect("the configuration");
    // Relative to the working directory, as a test would write it (`config-loaded`).
    verifier = verifier.config(relative(&config_file));
  }
  if let Some(components) = script["components"].as_array() {
    verifier = verifier.components(components.iter().filter_map(|c| c.as_object().cloned()));
  }
  if let Some(bridge) = script["plugin-bridge"].as_str() {
    verifier = verifier.plugin_bridge(bridge);
  }
  verifier = match &pipe {
    Some(pipe) => {
      let pipe = pipe.clone();
      verifier.engine(move || Ok(Box::new(pipe.clone())))
    }
    None => verifier.subprocess(SubprocessOptions {
      command: Some(engine_command()),
      env: Vec::new(),
    }),
  };
  for (index, handler) in script["state-handlers"]
    .as_array()
    .into_iter()
    .flatten()
    .enumerate()
  {
    let name = format!("state-{}", index + 1);
    let (state, setup, teardown) = (
      handler["state"].as_str().unwrap_or_default(),
      &handler["setup"],
      &handler["teardown"],
    );
    let act = |action: &'static str, behaviour: &Value| {
      let (name, behaviour, calls) = (name.clone(), behaviour.clone(), &calls);
      move |params: Map<String, Value>| {
        acted(
          &behaviour,
          calls,
          json!({ "handler": name, "action": action, "params": params }),
        )
      }
    };
    verifier = match teardown.is_object() {
      true => verifier.state_with_teardown(state, act("setup", setup), act("teardown", teardown)),
      false => verifier.state(state, act("setup", setup)),
    };
  }
  for (index, filter) in script["request-filters"]
    .as_array()
    .into_iter()
    .flatten()
    .enumerate()
  {
    let (name, calls, filter) = (format!("request-filter-{}", index + 1), &calls, filter.clone());
    let filtered = move |request: Map<String, Value>| -> Result<Map<String, Value>, String> {
      calls
        .borrow_mut()
        .push(json!({ "handler": name, "request": request }));
      if let Some(message) = filter["throws"].as_str() {
        return Err(message.to_string());
      }
      let mut changed = request;
      changed.extend(filter["set"].as_object().cloned().unwrap_or_default());
      Ok(changed)
    };
    verifier = match script["request-filters"][index]["changes"].as_array() {
      Some(changes) => verifier.request_filter_changing(changes.iter().filter_map(|c| c.as_str()), filtered),
      None => verifier.request_filter(filtered),
    };
  }
  for (index, producer) in script["message-producers"]
    .as_array()
    .into_iter()
    .flatten()
    .enumerate()
  {
    let (name, calls, producer) = (format!("message-{}", index + 1), &calls, producer.clone());
    let description = producer["description"].as_str().unwrap_or_default().to_string();
    verifier = verifier.message(description, move |request| -> Result<ProducedMessage, String> {
      calls
        .borrow_mut()
        .push(json!({ "handler": name, "request": request }));
      match producer["throws"].as_str() {
        Some(message) => Err(message.to_string()),
        None => Ok(message(
          producer.get("returns").unwrap_or(&json!({ "json": null })),
        )),
      }
    });
  }

  if case.get("verify") != &Value::Bool(false) {
    let printing = std::env::var_os(crate::PRINTING).is_some();
    if printing {
      println!("{PRINTED_FROM}");
    }
    let verified = verifier.verify();
    if printing {
      println!("{PRINTED_TO}");
    }
    let (outcome, result) = outcome(verified, &expected["outcome"]["says"]);
    match outcome {
      Ok(outcome) => check_outcome(expected, &outcome, failures),
      Err(error) => failures.push(format!(
        "verify failed outside the outcomes a case names: {error}"
      )),
    }
    check_result(&expected["result"], result.as_ref(), failures);
    if let Some(printed) = expected.get("printed")
      && !printing
    {
      let actual = json!(printed_by_child(case));
      if !equal(printed, &actual) {
        failures.push(format!(
          "what verify printed differs\n  expected: {}\n  actual:   {}",
          show(printed),
          show(&actual)
        ));
      }
    }
  } else {
    drop(verifier);
  }

  check_engine(expected, pipe.as_ref(), failures);
  if expected["config-loaded"] == true {
    let path = pipe
      .as_ref()
      .and_then(|p| p.recorded().body_of("config/load").map(|b| b["path"].clone()));
    let wanted = Value::from(config_file.to_string_lossy().into_owned());
    if path.as_ref() != Some(&wanted) {
      failures.push(format!(
        "config/load carried {path:?}, and the case expects the file's absolute path {wanted}"
      ));
    }
  }
  if let Some(wanted) = expected["handler-calls"].as_array() {
    let calls = calls.borrow();
    if wanted.len() != calls.len() || !wanted.iter().zip(calls.iter()).all(|(w, c)| subset(w, c)) {
      failures.push(format!(
        "the handlers were called differently\n  expected: {}\n  actual:   {}",
        show(&json!(wanted)),
        show(&json!(*calls))
      ));
    }
  }
  if let Some((_, stop)) = provider {
    stop();
  }
  let _ = std::fs::remove_dir_all(&dir);
}

/// The case's source, with each pact written to a file; `None` when it names more than one.
fn source(script: &Value, dir: &Path) -> Option<Source> {
  let given: Vec<&str> = ["pacts", "broker", "urls"]
    .into_iter()
    .filter(|s| script.get(*s).is_some())
    .collect();
  match given[..] {
    ["broker"] => Some(Source::broker(script["broker"].clone())),
    ["urls"] => Some(Source::urls(script["urls"].clone())),
    ["pacts"] => {
      let files = script["pacts"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, document)| {
          let file = dir.join(format!("pact-{}.json", i + 1));
          // A string is the file's exact text (ADR 0063); a document is written compactly.
          let text = document
            .as_str()
            .map_or_else(|| document.to_string(), str::to_string);
          std::fs::write(&file, text).expect("a pact");
          file
        });
      Some(Source::pacts(files.collect::<Vec<_>>()))
    }
    _ => None,
  }
}

/// A state handler's behaviour, after recording the call (README §3).
fn acted(
  behaviour: &Value,
  calls: &RefCell<Vec<Value>>,
  call: Value,
) -> Result<Option<Map<String, Value>>, Box<dyn std::error::Error + Send + Sync>> {
  calls.borrow_mut().push(call);
  if let Some(message) = behaviour["throws"].as_str() {
    return Err(message.into());
  }
  if let Some(reason) = behaviour["unsupported"].as_str() {
    return Err(Box::new(StateUnsupported::new(reason)));
  }
  Ok(behaviour["returns"].as_object().cloned())
}

/// The case's message as this SDK's: bytes, text, or a value written as JSON.
pub fn message(script: &Value) -> ProducedMessage {
  let mut message = match (script["bytes"].as_str(), script["text"].as_str()) {
    (Some(bytes), _) => ProducedMessage::bytes(
      base64::engine::general_purpose::STANDARD
        .decode(bytes)
        .expect("base64"),
    ),
    (None, Some(text)) => ProducedMessage::text(text),
    (None, None) => ProducedMessage::json(&script["json"]),
  };
  if let Some(content_type) = script["content-type"].as_str() {
    message = message.content_type(content_type);
  }
  for (name, value) in script["metadata"].as_object().into_iter().flatten() {
    message = message.metadata(name.clone(), value.clone());
  }
  message
}

/// This SDK's ways of ending `verify`, as the case's outcomes (README §4).
fn outcome(
  verified: Result<VerificationResult, Error>,
  wanted: &Value,
) -> (Result<Value, String>, Option<VerificationResult>) {
  match verified {
    Ok(result) => (Ok(Value::from("ok")), Some(result)),
    Err(Error::VerificationFailed(failed)) => {
      let named: Vec<Value> = failed
        .failures
        .iter()
        .map(|f| json!({ "interaction": f["interaction"], "variant": f["variant"] }))
        .collect();
      let message = failed.to_string();
      let wanted = wanted.as_array().into_iter().flatten().filter_map(Value::as_str);
      let says: Vec<&str> = wanted.filter(|text| message.contains(text)).collect();
      (
        Ok(json!({ "error": "verification-failed", "failed": named, "says": says })),
        Some(failed.result.clone()),
      )
    }
    Err(Error::Engine(error)) => (Ok(json!({ "error": "engine-error", "code": error.code })), None),
    Err(other) => (Err(other.to_string()), None),
  }
}

pub fn check_outcome(expected: &Value, outcome: &Value, failures: &mut Vec<String>) {
  if let Some(wanted) = expected.get("outcome")
    && !(equal(wanted, outcome) || subset(wanted, outcome))
  {
    failures.push(format!(
      "the outcome differs\n  expected: {}\n  actual:   {}",
      show(wanted),
      show(outcome)
    ));
  }
}

fn check_result(expected: &Value, result: Option<&VerificationResult>, failures: &mut Vec<String>) {
  if let Some(status) = expected.get("status") {
    let actual = result.map_or(Value::Null, |r| Value::from(r.status.clone()));
    if *status != actual {
      failures.push(format!(
        "the result's status is {}, and the case expects {}",
        show(&actual),
        show(status)
      ));
    }
  }
  for (member, actual) in [
    ("results", result.map(|r| &r.results)),
    ("warnings", result.map(|r| &r.warnings)),
  ] {
    if let Some(wanted) = expected.get(member) {
      let actual = actual.map_or(Value::Null, |a| json!(a));
      if !equal(wanted, &actual) {
        failures.push(format!(
          "the {member} differ\n  expected: {}\n  actual:   {}",
          show(wanted),
          show(&actual)
        ));
      }
    }
  }
}

/// What a case expects of the scripted engine a run used (README §4): the operations and frames it was
/// sent, whether it was ended, the verify frame's hooks, what the SDK's endpoint answered each
/// `invoke`, and whether the endpoint was closed after.
pub fn check_engine(expected: &Value, pipe: Option<&ScriptedPipe>, failures: &mut Vec<String>) {
  let Some(pipe) = pipe else { return };
  let recorded = pipe.recorded();
  if let Some(ops) = expected.get("ops") {
    let sent = json!(recorded.ops);
    if !equal(ops, &sent) {
      failures.push(format!(
        "the operations sent differ\n  expected: {}\n  actual:   {}",
        show(ops),
        show(&sent)
      ));
    }
  }
  for (op, body) in expected["frames"].as_object().into_iter().flatten() {
    let sent = recorded.body_of(op).cloned().map_or(Value::Null, Value::Object);
    if !subset(body, &sent) {
      failures.push(format!(
        "the '{op}' frame body\n  expected (a subset of): {}\n  actual: {}",
        show(body),
        show(&sent)
      ));
    }
  }
  if let Some(closed) = expected["engine-closed"].as_bool()
    && closed != recorded.closed
  {
    let not = |b: bool| if b { "" } else { "not " };
    failures.push(format!(
      "the engine was {}ended, and the case expects it {}to be",
      not(recorded.closed),
      not(closed)
    ));
  }
  let hooks = recorded
    .body_of("verification/verify")
    .and_then(|v| v["target"].get("hooks"))
    .cloned();
  if let Some(wanted) = expected.get("hooks") {
    let actual = hooks.as_ref().map_or(Value::Null, normalised);
    if !equal(wanted, &actual) {
      failures.push(format!(
        "target.hooks differs\n  expected: {}\n  actual:   {}",
        show(wanted),
        show(&actual)
      ));
    }
  }
  if let Some(wanted) = expected.get("invocations") {
    let actual = json!(recorded.invocations);
    if !equal(wanted, &actual) {
      failures.push(format!(
        "the endpoint's answers differ\n  expected: {}\n  actual:   {}",
        show(wanted),
        show(&actual)
      ));
    }
  }
  if expected["endpoint-closed"] == true {
    match hooks.as_ref().and_then(loopback_url) {
      None => failures.push("the verify frame names no loopback endpoint to check".to_string()),
      Some(url) => {
        let address = url
          .trim_start_matches("http://")
          .split('/')
          .next()
          .unwrap_or_default()
          .to_string();
        if std::net::TcpStream::connect(&address).is_ok() {
          failures.push(format!("the endpoint at {url} still answers after verify ended"));
        }
      }
    }
  }
}

/// target.hooks with each loopback url as `loopback:<path>` and each run token as `<token>` (README §4).
fn normalised(hooks: &Value) -> Value {
  let mut copy = hooks.clone();
  for entries in copy["hooks"]
    .as_object_mut()
    .into_iter()
    .flat_map(|points| points.values_mut())
  {
    for entry in entries.as_array_mut().into_iter().flatten() {
      let run = &mut entry["run"];
      if let Some(url) = run["url"]
        .as_str()
        .and_then(|u| u.strip_prefix("http://127.0.0.1:"))
      {
        let path = url.find('/').map_or("/", |at| &url[at..]);
        run["url"] = Value::from(format!("loopback:{path}"));
      }
      let token = run["headers"]["authorization"]
        .as_str()
        .and_then(|a| a.strip_prefix("Bearer "));
      if token.is_some_and(|t| t.len() >= 32 && t.chars().all(|c| c.is_ascii_hexdigit())) {
        run["headers"]["authorization"] = Value::from("Bearer <token>");
      }
    }
  }
  copy
}

fn loopback_url(hooks: &Value) -> Option<String> {
  let points = hooks["hooks"].as_object()?;
  let mut urls = points
    .values()
    .flat_map(|e| e.as_array().cloned().unwrap_or_default())
    .filter_map(|e| e["run"]["url"].as_str().map(str::to_string));
  urls.find(|url| url.starts_with("http://127.0.0.1:"))
}

/// `path` relative to the working directory, as a test would name a file beside it; the path itself
/// when there is no such path, as between two drives.
fn relative(path: &Path) -> PathBuf {
  let Ok(here) = std::env::current_dir() else {
    return path.to_path_buf();
  };
  let (from, to): (Vec<Component>, Vec<Component>) =
    (here.components().collect(), path.components().collect());
  if from.first() != to.first() {
    return path.to_path_buf();
  }
  let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
  let mut relative: PathBuf = from[common..].iter().map(|_| Component::ParentDir).collect();
  relative.extend(&to[common..]);
  relative
}

/// The lines `verify` wrote to standard output, from a run of the case in a process of its own: the
/// test harness keeps what a test prints, and only a child's standard output can be read whole.
fn printed_by_child(case: &Case) -> Vec<String> {
  let output = std::process::Command::new(std::env::current_exe().expect("the test executable"))
    .args(["--exact", crate::PRINTING_TEST, "--nocapture", "--test-threads=1"])
    .env(crate::PRINTING, &case.id)
    .output()
    .expect("the case run in a process of its own");
  let stdout = String::from_utf8_lossy(&output.stdout);
  let from = stdout.find(PRINTED_FROM).map(|at| at + PRINTED_FROM.len() + 1);
  let to = stdout.find(PRINTED_TO);
  match (from, to) {
    (Some(from), Some(to)) if from <= to => {
      let printed = stdout[from..to].strip_suffix('\n').unwrap_or(&stdout[from..to]);
      if printed.is_empty() {
        Vec::new()
      } else {
        printed.split('\n').map(str::to_string).collect()
      }
    }
    _ => vec![format!("(the child run printed no report: {stdout})")],
  }
}

/// The live case's provider, on the loopback interface: its url, and what stops it.
fn serve(provider: &Value) -> (String, Box<dyn FnOnce()>) {
  let listener = TcpListener::bind("127.0.0.1:0").expect("the provider's port");
  let address = listener.local_addr().expect("the provider's address");
  let routes = provider["routes"].as_array().cloned().unwrap_or_default();
  let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
  let stop = stopping.clone();
  std::thread::spawn(move || {
    for stream in listener.incoming() {
      if stop.load(std::sync::atomic::Ordering::SeqCst) {
        return;
      }
      let Ok(mut stream) = stream else { continue };
      let mut reader = BufReader::new(stream.try_clone().expect("a stream"));
      let (mut line, mut headers) = (String::new(), Map::new());
      let _ = reader.read_line(&mut line);
      let mut words = line.split_whitespace();
      let (method, target) = (
        words.next().unwrap_or_default().to_string(),
        words.next().unwrap_or_default().to_string(),
      );
      loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
          break;
        }
        if let Some((name, value)) = header.split_once(':') {
          headers.insert(name.trim().to_ascii_lowercase(), Value::from(value.trim()));
        }
      }
      let path = target.split('?').next().unwrap_or_default();
      let route = routes
        .iter()
        .find(|r| r["method"] == method.as_str() && r["path"] == path);
      let (status, mut extra, body) = match route {
        None => (404, Map::new(), String::new()),
        Some(route) => {
          let required = route["require-headers"].as_object().cloned().unwrap_or_default();
          if required
            .iter()
            .any(|(name, value)| headers.get(&name.to_ascii_lowercase()) != Some(value))
          {
            (401, Map::new(), String::new())
          } else {
            let body = route.get("body").map_or_else(String::new, Value::to_string);
            (
              route["status"].as_u64().unwrap_or(200),
              route["headers"].as_object().cloned().unwrap_or_default(),
              body,
            )
          }
        }
      };
      extra.insert("content-length".to_string(), Value::from(body.len().to_string()));
      extra.insert("connection".to_string(), Value::from("close"));
      let mut response = format!("HTTP/1.1 {status} Status\r\n");
      for (name, value) in &extra {
        response.push_str(&format!("{name}: {}\r\n", value.as_str().unwrap_or_default()));
      }
      response.push_str("\r\n");
      response.push_str(&body);
      let _ = stream.write_all(response.as_bytes());
    }
  });
  let stopped = Box::new(move || {
    stopping.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::net::TcpStream::connect(address);
  });
  (format!("http://{address}"), stopped)
}
