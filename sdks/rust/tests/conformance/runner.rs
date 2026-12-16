//! Runs one conformance case against this SDK and says what it found. Every check a case can ask for
//! lives here; a case's own JSON says which ones it asks for. A failure is a list of lines, so a
//! report can carry it and the test can print it.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Once, OnceLock};

use pact_janus::engine::SubprocessOptions;
use pact_janus::{Config, Error, Janus, ReceivedMessage, Variant};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::cases::{Case, repo_root};
use crate::compare::{equal, show, subset};
use crate::dsl::{self, Chain, NoSpelling};
use crate::report::CaseResult;
use crate::scripted::{CONSUMER, PROVIDER, ScriptedPipe};

thread_local! {
  /// Set while a refusal is expected: its panic is the answer, not news.
  static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// A panic's message, as text.
pub fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
  panic
    .downcast_ref::<String>()
    .cloned()
    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
    .unwrap_or_else(|| "a panic".to_string())
}

/// Runs `f`, its panic caught and not printed.
pub fn quietly<T>(f: impl FnOnce() -> T) -> std::thread::Result<T> {
  static HOOK: Once = Once::new();
  HOOK.call_once(|| {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
      if !QUIET.with(Cell::get) {
        default(info);
      }
    }));
  });
  QUIET.with(|q| q.set(true));
  let result = catch_unwind(AssertUnwindSafe(f));
  QUIET.with(|q| q.set(false));
  result
}

pub fn run_case(case: &Case) -> CaseResult {
  let mut failures = Vec::new();
  let mut digest = None;
  let ran = catch_unwind(AssertUnwindSafe(|| {
    if case.category == "framework" {
      digest = crate::framework::run(case, &mut failures);
    } else if case.document.get("subjects").is_some() {
      crate::subject::run(case, &mut failures);
    } else if case.document.get("verifier").is_some() {
      crate::provider::run(case, &mut failures);
    } else if case.document.get("recorder").is_some() {
      crate::recorder::run(case, &mut failures);
    } else if case.category == "translation" {
      translation(case, &mut failures);
    } else {
      digest = session(case, &mut failures);
    }
  }));
  if let Err(panic) = ran {
    failures.push(format!("the case did not run: {}", panic_text(&*panic)));
  }
  CaseResult {
    id: case.id.clone(),
    covers: case.covers.clone(),
    detail: (!failures.is_empty()).then(|| failures.join("\n")),
    contract_sha256: digest,
  }
}

/// Category 1: what a DSL chain builds, with no engine anywhere.
fn translation(case: &Case, failures: &mut Vec<String>) {
  let janus = Janus::new(CONSUMER, PROVIDER);
  let script = case.get("interaction");
  let expected = case.get("expect");
  let built = quietly(|| dsl::build(&janus, script).map(|chain| chain.build()));
  if expected["refused"] == true {
    // The chain must not become a document. How it refuses is this language's business; that it
    // refuses is the case's (ADR 0019).
    if let Ok(Ok(document)) = built {
      failures.push(format!(
        "the chain was accepted, and the case expects it refused: {}",
        show(&document)
      ));
    }
    return;
  }
  let built = match built {
    Ok(Ok(document)) => document,
    Ok(Err(NoSpelling(why))) => {
      return failures.push(format!("the case writes {why}, which this SDK refuses"));
    }
    Err(panic) => return failures.push(format!("the SDK refused the chain: {}", panic_text(&*panic))),
  };
  if let Some(spec) = expected.get("spec")
    && !equal(spec, &built)
  {
    failures.push(format!(
      "the built interaction-spec document differs\n  expected: {}\n  actual:   {}",
      show(spec),
      show(&built)
    ));
  }
  for (path, value) in expected["at"].as_object().into_iter().flatten() {
    let actual = built.pointer(path).cloned().unwrap_or(Value::Null);
    if !equal(value, &actual) {
      failures.push(format!(
        "at '{path}'\n  expected: {}\n  actual:   {}",
        show(value),
        show(&actual)
      ));
    }
  }
}

/// The engine a live case runs: `JANUS_ENGINE`, else this tree's, built once.
pub fn engine_command() -> PathBuf {
  static ENGINE: OnceLock<PathBuf> = OnceLock::new();
  ENGINE
    .get_or_init(|| {
      if let Some(named) = std::env::var_os("JANUS_ENGINE").filter(|n| !n.is_empty()) {
        return PathBuf::from(named);
      }
      // The release this SDK pins, fetched and checked against its digest, as a release's suite runs (ADR 0060).
      if std::env::var_os("JANUS_ENGINE_RELEASE").is_some_and(|r| !r.is_empty()) {
        let pin = pact_janus::engine::release::PIN;
        return pact_janus::engine::release::resolve_engine(&pin, &Default::default())
          .unwrap_or_else(|e| panic!("the pinned janus-engine {}: {e}", pin.version));
      }
      let root = repo_root();
      let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
      let status = std::process::Command::new(cargo)
        .args(["build", "-p", "pact_janus_cli", "--bin", "janus-engine"])
        .current_dir(&root)
        .status()
        .expect("cargo build of janus-engine");
      assert!(status.success(), "building janus-engine failed: {status}");
      let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
      target
        .join("debug")
        .join(format!("janus-engine{}", std::env::consts::EXE_SUFFIX))
    })
    .clone()
}

/// What a step did, as the case's language-independent outcome (README §4).
fn outcome(result: Result<(), Error>) -> Result<Value, String> {
  match result {
    Ok(()) => Ok(Value::from("ok")),
    Err(Error::VariantsFailed(failed)) => Ok(
      json!({ "error": "execute-failed", "variants": failed.failures.iter().map(|f| f.variant.id()).collect::<Vec<_>>() }),
    ),
    Err(Error::ContractWithheld(withheld)) => {
      Ok(json!({ "error": "contract-withheld", "interactions": withheld.interactions }))
    }
    Err(Error::Engine(error)) => Ok(json!({ "error": "engine-error", "code": error.code })),
    Err(other) => Err(other.to_string()),
  }
}

fn matches(expected: &Value, actual: &Value) -> bool {
  if expected.is_string() || actual.is_string() {
    return expected == actual;
  }
  expected["error"] == actual["error"]
    && ["code", "variants", "interactions"]
      .iter()
      .all(|m| expected.get(*m).is_none_or(|e| equal(e, &actual[*m])))
}

/// What a step's checks read.
struct Actual {
  outcome: Value,
  calls: Option<Vec<String>>,
  contract: Option<Contract>,
}

struct Contract {
  written: bool,
  text: Option<String>,
  document: Option<Value>,
}

/// Categories 2–4: the SDK driving an engine, the case's scripted one or the real one. For a live case
/// that wrote a contract, answers the SHA-256 of its bytes.
fn session(case: &Case, failures: &mut Vec<String>) -> Option<String> {
  let live = case.category == "live";
  let pipe = (!live).then(|| ScriptedPipe::new(case.get("engine").clone()));
  let contract_dir = tempdir();
  let options = case.get("janus");
  let mut config = Config::default().contract_dir(&contract_dir);
  if let Some(pipe) = &pipe {
    let pipe = pipe.clone();
    config = config.engine(move || Ok(Box::new(pipe.clone())));
  } else {
    config = config.subprocess(SubprocessOptions {
      command: Some(engine_command()),
      env: Vec::new(),
    });
  }
  if let Some(components) = dsl::components(options) {
    config = config.components(components);
  }
  if let Some(overwrite) = options["overwrite-contract"].as_bool() {
    config = config.overwrite_contract(overwrite);
  }
  if let Some(redaction) = options.get("redaction") {
    config = config.redaction(redaction.clone());
  }
  let janus = Janus::with_config(CONSUMER, PROVIDER, config);
  let mut dimensions = BTreeSet::new();
  let mut counts = Vec::new();
  let mut digest = None;

  for (index, step) in case.get("steps").as_array().into_iter().flatten().enumerate() {
    let at = format!("step {}", index + 1);
    if let Some(script) = step.get("build") {
      if let Err(NoSpelling(why)) = dsl::build(&janus, script) {
        failures.push(format!("{at}: the case writes {why}, which this SDK refuses"));
      }
      check(
        &step["expect"],
        &Actual {
          outcome: Value::from("ok"),
          calls: None,
          contract: None,
        },
        &at,
        failures,
      );
    } else if let Some(execute) = step.get("execute") {
      let closure = &execute["closure"];
      let ids = |member: &str| -> Vec<String> {
        closure[member]
          .as_array()
          .into_iter()
          .flatten()
          .filter_map(|v| v.as_str().map(str::to_string))
          .collect()
      };
      let (fail_on, skip_on) = (ids("fail-on"), ids("skip-on"));
      let exchange = closure.get("exchange");
      let chain = match dsl::build(&janus, &execute["interaction"]) {
        Ok(chain) => chain,
        Err(NoSpelling(why)) => {
          failures.push(format!("{at}: the case writes {why}, which this SDK refuses"));
          continue;
        }
      };
      let mut calls = Vec::new();
      let mut handed: Vec<ReceivedMessage> = Vec::new();
      let mut ran = |variant: &Variant| {
        calls.push(variant.id().to_string());
        for point in variant
          .descriptor()
          .extra
          .get("assignment")
          .and_then(Value::as_array)
          .into_iter()
          .flatten()
        {
          if let Some(dimension) = point["dimension"].as_str() {
            dimensions.insert(dimension.to_string());
          }
        }
      };
      let verdict = |variant: &Variant| -> Result<(), String> {
        if fail_on.iter().any(|id| id == variant.id() || id == "*") {
          return Err(format!("the consumer cannot handle variant '{}'", variant.id()));
        }
        Ok(())
      };
      let result = match &chain {
        Chain::Message(message) => janus.execute(message, |received, variant| {
          ran(variant);
          handed.push(received.clone());
          verdict(variant)
        }),
        Chain::Interaction(interaction) => janus.execute(interaction, |mock, variant| {
          ran(variant);
          // The exchange first: a consumer that cannot handle a variant fails on what the mock sent.
          if let Some(exchange) = exchange
            && !skip_on.iter().any(|id| id == variant.id())
          {
            send(mock.url(), exchange)?;
          }
          verdict(variant)
        }),
      };
      counts.push(calls.len() as u64);
      match outcome(result) {
        Ok(outcome) => check(
          &step["expect"],
          &Actual {
            outcome,
            calls: Some(calls),
            contract: None,
          },
          &at,
          failures,
        ),
        Err(error) => failures.push(format!(
          "{at}: execute failed outside the outcomes a case names: {error}"
        )),
      }
      check_received(&step["expect"]["received"], &handed, &at, failures);
    } else if step.get("finalise").is_some() {
      let result = janus.finalise().map(drop);
      let contract = read_contract(&contract_dir);
      if live && let Some(text) = &contract.text {
        digest = Some(
          Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        );
      }
      record(case, contract.document.as_ref());
      match outcome(result) {
        Ok(outcome) => check(
          &step["expect"],
          &Actual {
            outcome,
            calls: None,
            contract: Some(contract),
          },
          &at,
          failures,
        ),
        Err(error) => failures.push(format!(
          "{at}: finalise failed outside the outcomes a case names: {error}"
        )),
      }
    }
  }

  let expected = case.get("expect");
  if let Some(pipe) = &pipe {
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
  }
  for dimension in expected["dimensions"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
  {
    if !dimensions.contains(dimension) {
      failures.push(format!(
        "the engine assigned no '{dimension}' dimension; it assigned {dimensions:?}"
      ));
    }
  }
  if let Some(count) = expected["variant-count"].as_u64()
    && !counts.contains(&count)
  {
    failures.push(format!(
      "the engine selected {counts:?} variants, and the case expects {count}"
    ));
  }
  // Sessions are the only resource (engine-protocol spec §7.1): a case that did not finalise still
  // has an engine to end, and on a live case that is a subprocess.
  let _ = janus.finalise();
  let _ = std::fs::remove_dir_all(&contract_dir);
  digest
}

fn check(expected: &Value, actual: &Actual, at: &str, failures: &mut Vec<String>) {
  if expected.is_null() {
    return;
  }
  if let Some(outcome) = expected.get("outcome")
    && !matches(outcome, &actual.outcome)
  {
    failures.push(format!(
      "{at}: the outcome differs\n  expected: {}\n  actual:   {}",
      show(outcome),
      show(&actual.outcome)
    ));
  }
  if let Some(calls) = expected.get("closure-calls") {
    let ran = json!(actual.calls.clone().unwrap_or_default());
    if !equal(calls, &ran) {
      failures.push(format!(
        "{at}: the closure ran on different variants\n  expected: {}\n  actual:   {}",
        show(calls),
        show(&ran)
      ));
    }
  }
  let (Some(wanted), Some(contract)) = (expected.get("contract"), &actual.contract) else {
    return;
  };
  if let Some(written) = wanted["written"].as_bool()
    && written != contract.written
  {
    let not = |b: bool| if b { "" } else { "not " };
    failures.push(format!(
      "{at}: a contract was {}written, and the case expects it {}to be",
      not(contract.written),
      not(written)
    ));
  }
  if let Some(text) = wanted["text"].as_str()
    && Some(text) != contract.text.as_deref()
  {
    failures.push(format!(
      "{at}: the contract file's text differs\n  expected: {text:?}\n  actual:   {:?}",
      contract.text
    ));
  }
  if let Some(content) = wanted.get("content") {
    check_content(content, contract.document.as_ref(), at, failures);
  }
}

/// Interaction content, and nothing else (ADR 0017): each interaction by description, compared on the
/// members the case names. `metadata` and the parties are facts about the SDK that wrote the file.
pub fn check_content(expected: &Value, actual: Option<&Value>, at: &str, failures: &mut Vec<String>) {
  let recorded = actual
    .and_then(|a| a["interactions"].as_array())
    .cloned()
    .unwrap_or_default();
  let wanted = expected["interactions"].as_array().cloned().unwrap_or_default();
  if recorded.len() != wanted.len() {
    failures.push(format!(
      "{at}: the contract records {} interactions, and the case expects {}",
      recorded.len(),
      wanted.len()
    ));
  }
  for interaction in &wanted {
    let description = &interaction["description"];
    let Some(found) = recorded.iter().find(|r| r["description"] == *description) else {
      failures.push(format!("{at}: the contract records no interaction {description}"));
      continue;
    };
    for (member, value) in interaction.as_object().into_iter().flatten() {
      if !equal(value, &found[member]) {
        failures.push(format!(
          "{at}: {description} recorded a different '{member}'\n  expected: {}\n  actual:   {}",
          show(value),
          show(&found[member])
        ));
      }
    }
  }
}

/// What each message closure call was handed, on the members each expected entry names (README §4).
fn check_received(expected: &Value, handed: &[ReceivedMessage], at: &str, failures: &mut Vec<String>) {
  let Some(expected) = expected.as_array() else {
    return;
  };
  if expected.len() != handed.len() {
    failures.push(format!(
      "{at}: the closure was handed {} messages, and the case expects {}",
      handed.len(),
      expected.len()
    ));
  }
  fn compare(wanted: &Value, message: Option<&ReceivedMessage>, at: &str, failures: &mut Vec<String>) {
    let Some(message) = message else {
      return failures.push(format!("{at}: no message was handed"));
    };
    let mut members = wanted.as_object().cloned().unwrap_or_default();
    let request = members.remove("request");
    let mut actual = serde_json::Map::new();
    if members.contains_key("json") {
      actual.insert("json".into(), message.json().unwrap_or(Value::Null));
    }
    if members.contains_key("text") {
      actual.insert("text".into(), Value::from(message.text()));
    }
    if members.contains_key("content-type") {
      actual.insert(
        "content-type".into(),
        message.content_type().map_or(Value::Null, Value::from),
      );
    }
    if members.contains_key("metadata") {
      actual.insert("metadata".into(), Value::Object(message.metadata().clone()));
    }
    let (members, actual) = (Value::Object(members), Value::Object(actual));
    if !equal(&members, &actual) {
      failures.push(format!(
        "{at}: the message handed differs\n  expected: {}\n  actual:   {}",
        show(&members),
        show(&actual)
      ));
    }
    if let Some(request) = request {
      compare(&request, message.request(), &format!("{at}'s request"), failures);
    }
  }
  for (index, wanted) in expected.iter().enumerate() {
    compare(
      wanted,
      handed.get(index),
      &format!("{at}, call {}", index + 1),
      failures,
    );
  }
}

fn read_contract(dir: &Path) -> Contract {
  match std::fs::read_to_string(dir.join(format!("{CONSUMER}-{PROVIDER}.janus.json"))) {
    Ok(text) => Contract {
      written: true,
      document: serde_json::from_str(&text).ok(),
      text: Some(text),
    },
    Err(_) => Contract {
      written: false,
      text: None,
      document: None,
    },
  }
}

/// Record mode: with `JANUS_CONFORMANCE_RECORD` naming a directory, writes the contract content a case
/// produced, in the form a case's `contract.content` expects (README §6).
fn record(case: &Case, document: Option<&Value>) {
  let (Some(dir), Some(document)) = (std::env::var_os("JANUS_CONFORMANCE_RECORD"), document) else {
    return;
  };
  let interactions: Vec<Value> = document["interactions"]
    .as_array()
    .into_iter()
    .flatten()
    .map(|i| {
      let mut kept = serde_json::Map::new();
      for member in ["description", "states", "parts", "policy", "selection"] {
        if let Some(value) = i.get(member) {
          kept.insert(member.to_string(), value.clone());
        }
      }
      Value::Object(kept)
    })
    .collect();
  let dir = PathBuf::from(dir);
  std::fs::create_dir_all(&dir).expect("the record directory");
  let text = serde_json::to_string_pretty(&json!({ "interactions": interactions })).expect("JSON");
  std::fs::write(
    dir.join(format!("{}.json", case.id.replace('/', "-"))),
    format!("{text}\n"),
  )
  .expect("a record");
}

/// Record mode for a subject's contracts: each file `dir` holds, recorded as [`record`] records a live
/// case's, named `<case>-<file>`.
pub fn record_files(case: &Case, dir: &Path) {
  if std::env::var_os("JANUS_CONFORMANCE_RECORD").is_none() {
    return;
  }
  for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
    let name = entry.file_name().to_string_lossy().to_string();
    let document = std::fs::read_to_string(entry.path())
      .ok()
      .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let named = Case {
      id: format!("{}-{}", case.id, name.trim_end_matches(".json")),
      category: case.category.clone(),
      covers: Vec::new(),
      document: Value::Null,
    };
    record(&named, document.as_ref());
  }
}

/// A live case's consumer: the request the case says to send, and the status it expects back.
fn send(base: &str, exchange: &Value) -> Result<(), String> {
  let method = exchange["method"].as_str().unwrap_or("GET");
  let mut url = format!("{base}{}", exchange["path"].as_str().unwrap_or("/"));
  if let Some(query) = exchange["query"].as_str() {
    url = format!("{url}?{query}");
  }
  let mut request = ureq::http::Request::builder().method(method).uri(&url);
  for (name, value) in exchange["headers"].as_object().into_iter().flatten() {
    request = request.header(name, value.as_str().unwrap_or_default());
  }
  let body = match exchange.get("body") {
    Some(body) => {
      request = request.header("Content-Type", "application/json");
      body.to_string()
    }
    None => String::new(),
  };
  let request = request.body(body).map_err(|e| e.to_string())?;
  let agent = ureq::Agent::config_builder()
    .http_status_as_error(false)
    .build()
    .new_agent();
  let mut response = agent.run(request).map_err(|e| format!("{method} {url}: {e}"))?;
  let status = response.status().as_u16();
  let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
  if let Some(expected) = exchange["expect-status"].as_u64()
    && u64::from(status) != expected
  {
    return Err(format!(
      "{method} {url}: the mock answered {status}, not {expected}: {text}"
    ));
  }
  if let Some(expected) = exchange.get("expect-body") {
    let served: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !equal(&served, expected) {
      return Err(format!("{method} {url}: the mock served {text}, not {expected}"));
    }
  }
  Ok(())
}

/// A directory of the case's own, under the system's temporary one.
pub fn tempdir() -> PathBuf {
  use std::sync::atomic::{AtomicU64, Ordering};
  static NEXT: AtomicU64 = AtomicU64::new(0);
  let dir = std::env::temp_dir().join(format!(
    "janus-conformance-{}-{}",
    std::process::id(),
    NEXT.fetch_add(1, Ordering::Relaxed)
  ));
  std::fs::create_dir_all(&dir).expect("a temporary directory");
  dir
}
