//! Plan task 5.4: **v1–v4 pacts verify, unchanged, through design 3.5's plan path.**
//!
//! This is B5's migration promise made concrete — "providers upgrade first at no cost". A pact
//! written years ago by some other SDK is handed to `verification/verify` exactly as it sits on
//! disk; the engine identifies it, compiles each interaction with the v1–v4 matching-rule compiler
//! (plan task 3.5), replays the pact's own recorded request, and scores the reply with the same
//! interpreter a Janus contract's variants are scored with. Nothing is upgraded on the way in,
//! because upgrading is lossy (contract-file spec §8) and verifying where the pact stands is not.
//!
//! The evidence is deliberately of two kinds:
//!
//! - **The sample provider (5.6), unchanged**, verified from a v3 pact with the very hooks its own
//!   `verifier.janus.yaml` declares — its existing v3 state endpoint for the states, the oauth2
//!   component for the credential. Nothing about that provider knows which kind of document is
//!   driving it, and the same run verifies a Janus contract and a v3 pact side by side.
//! - **Pacts this project did not write**: pact-jvm's own consumer-test output, and a pact_gem
//!   pact from pact-jvm's provider test resources — a Ruby SDK's v1-era file with a bare
//!   `provider_state` string. Those are verified against scripted stubs, because what is under
//!   test there is the *document*, not the provider.

use pact_janus_hooks_host::{ExecHooks, HttpHooks};
use pact_janus_kernel::hooks::HookInvoker;
use pact_janus_kernel::protocol::Engine;
use pact_janus_sample_order_service::{
  Config as ProviderConfig, DEFAULT_CLIENT_ID, DEFAULT_CLIENT_SECRET, Provider, start as start_provider,
};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------------------------

fn send(engine: &mut Engine, id: &str, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": id, "op": op, "body": body });
  let bytes = engine.dispatch(&serde_json::to_vec(&request).expect("a json! literal serializes"));
  serde_json::from_slice(&bytes).expect("dispatch always returns valid JSON")
}

fn engine_with_everything() -> Engine {
  let mut engine = Engine::new();
  engine
    .register_component(pact_janus_component_http::component())
    .unwrap();
  engine
    .register_component(pact_janus_component_json::component())
    .unwrap();
  engine.register_background(Arc::new(pact_janus_kernel::protocol::Threads));
  // XML before text, so `text/xml` reaches it (ADR 0039), as every embedding registers them.
  engine
    .register_component(pact_janus_component_xml::component())
    .unwrap();
  engine
    .register_component(pact_janus_component_text::component())
    .unwrap();
  engine
    .register_component(pact_janus_component_form::component())
    .unwrap();
  engine
    .register_component(pact_janus_component_multipart::component())
    .unwrap();
  engine.register_hook_invoker("exec", Arc::new(ExecHooks::new()) as Arc<dyn HookInvoker>);
  engine.register_hook_invoker("http", Arc::new(HttpHooks::new()) as Arc<dyn HookInvoker>);
  engine
    .register_component(pact_janus_component_oauth2::Oauth2Hook::component())
    .unwrap();
  send(
    &mut engine,
    "r-1",
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" }, "capabilities": {} }),
  );
  engine
}

/// Long-poll the run's stream until its terminal event arrives (spec §9.2: termination is
/// structural, so this reads `last` and never a kind vocabulary).
fn drain_run(engine: &mut Engine, stream: &str) -> Vec<Value> {
  let mut events: Vec<Value> = Vec::new();
  for poll in 0..100 {
    let response = send(
      engine,
      &format!("p-{poll}"),
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
    );
    let polled = response["ok"]["events"]
      .as_array()
      .unwrap_or_else(|| panic!("events/poll failed: {response}"))
      .clone();
    events.extend(polled);
    if events.last().is_some_and(|event| event["last"] == json!(true)) {
      break;
    }
  }
  assert_eq!(
    events.last().expect("a run always emits events")["last"],
    json!(true),
    "the run terminated structurally"
  );
  events
}

fn verify(engine: &mut Engine, documents: Vec<Value>, base_url: &str, hooks: Option<Value>) -> Vec<Value> {
  let mut target = json!({
    "transports": [ { "transport": "http", "options": { "base-url": base_url } } ]
  });
  if let Some(hooks) = hooks {
    target["hooks"] = hooks;
  }
  let started = send(
    engine,
    "v-1",
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": documents }, "target": target }),
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("verify failed: {started}"))
    .to_string();
  drain_run(engine, &stream)
}

fn payloads<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
  events
    .iter()
    .filter(|e| e["kind"] == json!(kind))
    .map(|e| &e["payload"])
    .collect()
}

fn results(events: &[Value]) -> Vec<&Value> {
  payloads(events, "verification/interaction-result")
}

fn summary(events: &[Value]) -> &Value {
  &events.last().expect("a terminal event")["payload"]
}

fn started(events: &[Value]) -> &Value {
  &events.first().expect("a first event")["payload"]
}

fn assert_all_verified(events: &[Value], expected: usize) {
  let results = results(events);
  assert_eq!(results.len(), expected, "one result per interaction × variant");
  for result in &results {
    assert_eq!(result["status"], json!("verified"), "unverified: {result}");
  }
  assert_eq!(summary(events)["status"], json!("verified"));
}

/// A pact this repo keeps under `tests/fixtures/legacy-pacts/` — files other SDKs wrote.
fn fixture(name: &str) -> Value {
  read_json(&format!(
    "{}/tests/fixtures/legacy-pacts/{name}",
    env!("CARGO_MANIFEST_DIR")
  ))
}

/// The v3 pact a consumer published for the sample provider.
fn order_service_pact() -> Value {
  read_json(&format!(
    "{}/../../samples/order-service/pacts/web-app-order-service.json",
    env!("CARGO_MANIFEST_DIR")
  ))
}

fn read_json(path: &str) -> Value {
  let text = std::fs::read_to_string(path).unwrap_or_else(|err| panic!("reading {path}: {err}"));
  serde_json::from_str(&text).unwrap_or_else(|err| panic!("parsing {path}: {err}"))
}

// ---------------------------------------------------------------------------------------------
// A scripted stub, for the pacts whose providers are not in this repo
// ---------------------------------------------------------------------------------------------

/// One scripted reply: a status, headers, and a body.
struct Canned {
  status: u16,
  headers: Vec<(&'static str, String)>,
  body: Vec<u8>,
}

fn canned(status: u16, body: &str) -> Canned {
  canned_as(status, "application/json", body.as_bytes())
}

fn canned_as(status: u16, content_type: &str, body: &[u8]) -> Canned {
  Canned {
    status,
    headers: vec![("content-type", content_type.to_string())],
    body: body.to_vec(),
  }
}

impl Canned {
  fn with_header(mut self, name: &'static str, value: &str) -> Canned {
    self.headers.push((name, value.to_string()));
    self
  }
}

/// A provider stub answering a scripted sequence, one reply per request, reporting each request
/// line it saw. Scripted rather than routed, for the same reason `verification.rs`'s is: what is
/// under test here is the document, and a router would be a second thing that could be wrong.
fn stub_provider(replies: Vec<Canned>) -> (String, Receiver<String>) {
  let (tx, rx) = mpsc::channel();
  let base_url = serve_canned(replies, move |line, _| {
    let _ = tx.send(line);
  });
  (base_url, rx)
}

/// [`stub_provider`], reporting each request's body too: what a message provider is asked.
fn recording_stub(replies: Vec<Canned>) -> (String, Receiver<(String, Value)>) {
  let (tx, rx) = mpsc::channel();
  let base_url = serve_canned(replies, move |line, body| {
    let _ = tx.send((line, serde_json::from_slice(&body).unwrap_or(Value::Null)));
  });
  (base_url, rx)
}

fn serve_canned(replies: Vec<Canned>, report: impl Fn(String, Vec<u8>) + Send + 'static) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").expect("an OS-assigned port always binds");
  let base_url = format!("http://{}", listener.local_addr().unwrap());
  thread::spawn(move || {
    for canned in replies {
      let Ok((stream, _)) = listener.accept() else {
        return;
      };
      stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
      let mut reader = BufReader::new(stream);
      let mut request_line = String::new();
      if reader.read_line(&mut request_line).is_err() {
        return;
      }
      let mut length = 0usize;
      loop {
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
          return;
        }
        let line = line.trim_end();
        if line.is_empty() {
          break;
        }
        if let Some((name, value)) = line.split_once(':')
          && name.eq_ignore_ascii_case("content-length")
        {
          length = value.trim().parse().unwrap_or(0);
        }
      }
      let mut body = vec![0u8; length];
      let _ = reader.read_exact(&mut body);

      let mut head = format!(
        "HTTP/1.1 {} X\r\ncontent-length: {}\r\n",
        canned.status,
        canned.body.len()
      );
      for (name, value) in &canned.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
      }
      head.push_str("connection: close\r\n\r\n");
      // Reported before the reply: once the client has its answer, a test may read what the stub saw
      // without waiting, and a report sent after the reply could not be there yet.
      report(request_line.trim_end().to_string(), body);
      let stream = reader.get_mut();
      let _ = stream.write_all(head.as_bytes());
      let _ = stream.write_all(&canned.body);
      let _ = stream.flush();
    }
  });
  base_url
}

// ---------------------------------------------------------------------------------------------
// The sample provider, verified from a v3 pact — the headline claim
// ---------------------------------------------------------------------------------------------

/// This provider's own hook configuration, as `verifier.janus.yaml` declares it: its existing v3
/// state endpoint, and the oauth2 component for the credential. **Nothing in here mentions the
/// kind of document being verified**, which is the point — it is the same configuration the Janus
/// contract runs under.
fn verifier_hooks(provider: &Provider) -> Value {
  let credentials = json!({
    "token-url": format!("{}/oauth/token", provider.base_url()),
    "client-id": DEFAULT_CLIENT_ID,
    "client-secret": DEFAULT_CLIENT_SECRET,
  });
  json!({
    "version": 1,
    "hooks": {
      "before-verification": [
        { "name": "auth", "run": { "kind": "component", "component": "oauth2" },
          "config": credentials } ],
      "state-setup": [
        { "name": "fixtures",
          "run": { "kind": "http", "url": format!("{}/_pact/provider-states", provider.base_url()),
                   "format": "pact-state-change" } } ],
      "before-request": [
        { "name": "auth", "run": { "kind": "component", "component": "oauth2" },
          "config": credentials, "changes": ["parts.request.headers"] } ]
    }
  })
}

#[test]
fn a_v3_pact_verifies_against_the_sample_provider_with_no_change_to_either() {
  let provider = start_provider(ProviderConfig::default()).expect("the sample provider binds");
  let mut engine = engine_with_everything();
  let hooks = verifier_hooks(&provider);

  let events = verify(
    &mut engine,
    vec![order_service_pact()],
    provider.base_url(),
    Some(hooks),
  );

  assert_all_verified(&events, 2);

  // The run says what it verified, in its first event and in every result.
  assert_eq!(started(&events)["formats"], json!(["pact/3.0.0"]));
  assert_eq!(started(&events)["providers"], json!(["order-service"]));
  assert_eq!(started(&events)["variants"], json!(2), "one example, one variant");
  for result in results(&events) {
    assert_eq!(result["interaction"]["format"], json!("pact/3.0.0"));
    assert_eq!(
      result["variant"],
      json!("base"),
      "a single example is the base variant (contract-file spec §8.3)"
    );
  }

  // The provider's own state endpoint received exactly what it received before Janus existed:
  // the v3 `{state, params, action}` document, with the pact's own parameters.
  let store = provider.store();
  let log = store.lock().unwrap();
  let setups: Vec<&Value> = log
    .state_log
    .iter()
    .filter(|entry| entry["action"] == json!("setup"))
    .collect();
  assert_eq!(setups.len(), 2, "once per interaction: {setups:?}");
  assert_eq!(setups[0]["state"], json!("an order exists"));
  assert_eq!(setups[0]["params"], json!({ "id": "66", "shipped": true }));
  assert_eq!(setups[1]["state"], json!("no orders exist"));
}

/// The same provider, the same hooks, the same run — one Janus contract and one v3 pact together.
/// If the migration promise holds, a provider cannot tell which of its consumers has moved, and
/// the only difference visible anywhere is the `format` each result names.
#[test]
fn one_run_verifies_a_janus_contract_and_a_v3_pact_against_the_same_provider() {
  let provider = start_provider(ProviderConfig::default()).expect("the sample provider binds");
  let mut engine = engine_with_everything();
  let hooks = verifier_hooks(&provider);
  let contract = janus_contract_for_the_same_order();

  let events = verify(
    &mut engine,
    vec![contract, order_service_pact()],
    provider.base_url(),
    Some(hooks),
  );

  assert_all_verified(&events, 3);
  assert_eq!(
    started(&events)["formats"],
    json!(["janus-contract/1", "pact/3.0.0"])
  );
  assert_eq!(started(&events)["contracts"], json!(2));

  let formats: Vec<&Value> = results(&events)
    .iter()
    .map(|result| &result["interaction"]["format"])
    .collect();
  assert_eq!(
    formats,
    vec![
      &json!("janus-contract/1"),
      &json!("pact/3.0.0"),
      &json!("pact/3.0.0")
    ],
    "every result names the document it came from"
  );
}

/// A hand-written Janus contract for the order the v3 pact above also describes: one recorded
/// variant, the same request, a shape over the same response.
fn janus_contract_for_the_same_order() -> Value {
  json!({
    "$format": "janus-contract/1",
    "consumer": { "name": "mobile-app" },
    "provider": { "name": "order-service" },
    "interactions": [{
      "description": "a request for an order",
      "transport": { "kind": "http", "mode": "passive" },
      "states": [{ "name": "an order exists", "params": { "id": "66", "shipped": true } }],
      "parts": {
        "request": { "method": { "shape": "equality", "example": "GET" },
                     "path": { "shape": "equality", "example": "/orders/66" } },
        "response": { "status": { "shape": "equality", "example": 200 },
                      "body": { "shape": "object", "members": {
                        "id": { "shape": "equality", "example": "66" },
                        "status": { "shape": "string", "example": "SHIPPED" } } } }
      },
      "selection": {
        "strategy": "base-only",
        "report": { "space": { "size": 1, "dimensions": 0 }, "selected": 1 },
        "variants": [{
          "id": "base",
          "origin": "base",
          "assignment": [],
          "states": [{ "name": "an order exists", "params": { "id": "66", "shipped": true } }],
          "parts": {
            "request": { "method": { "content": "GET" }, "path": { "content": "/orders/66" } }
          }
        }]
      }
    }]
  })
}

/// The failure this run has without the credential hook, and the reason the sample provider has
/// auth at all: the pact records no `Authorization` header, because the consumer's mock never
/// wanted one. Configuration adds it; the pact stays exactly as its author wrote it.
#[test]
fn without_the_credential_hook_the_same_pact_fails_on_the_providers_auth() {
  let provider = start_provider(ProviderConfig::default()).expect("the sample provider binds");
  let mut engine = engine_with_everything();
  let states_only = json!({
    "version": 1,
    "hooks": {
      "state-setup": [
        { "name": "fixtures",
          "run": { "kind": "http", "url": format!("{}/_pact/provider-states", provider.base_url()),
                   "format": "pact-state-change" } } ]
    }
  });

  let events = verify(
    &mut engine,
    vec![order_service_pact()],
    provider.base_url(),
    Some(states_only),
  );

  let results = results(&events);
  assert_eq!(results.len(), 2);
  assert_eq!(results[0]["status"], json!("failed"));
  let mismatches = serde_json::to_string(&results[0]["mismatches"]).unwrap();
  assert!(
    mismatches.contains("401"),
    "the provider answered 401 and the plan said so: {mismatches}"
  );
  assert_eq!(summary(&events)["status"], json!("failed"));
}

// ---------------------------------------------------------------------------------------------
// Pacts this project did not write
// ---------------------------------------------------------------------------------------------

/// pact-jvm's own consumer-test output, v4, two interactions asserting nothing but a status.
#[test]
fn a_v4_pact_another_sdk_wrote_verifies_through_the_same_path() {
  let (base_url, _requests) = stub_provider(vec![canned(200, "{}"), canned(200, "{}")]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("consumer-provider-v4.json")],
    &base_url,
    None,
  );

  assert_all_verified(&events, 2);
  assert_eq!(started(&events)["formats"], json!(["pact/4.0"]));
}

// ---------------------------------------------------------------------------------------------
// Interactions that need a pact plugin (staged plan S1.8)
// ---------------------------------------------------------------------------------------------

/// Each result's description, status and the component its error names, in order.
fn verdicts(events: &[Value]) -> Vec<(String, String, Option<String>)> {
  results(events)
    .iter()
    .map(|result| {
      (
        result["interaction"]["description"]
          .as_str()
          .unwrap_or("?")
          .to_string(),
        result["status"].as_str().unwrap_or("?").to_string(),
        result["error"]["details"]["component"]
          .as_str()
          .map(str::to_string),
      )
    })
    .collect()
}

/// A pact mixing an interaction the engine verifies with CSV, gRPC and Avro ones: each of those is
/// refused by the plugin it names, before anything runs, and the pact is not reported verified. The
/// provider sees only the plain request, and only the plain interaction is started, so no state is
/// set up for a refused one.
#[test]
fn an_interaction_that_needs_a_pact_plugin_is_refused_by_name_and_counted() {
  let (base_url, requests) = stub_provider(vec![canned(200, r#"{"ok":true}"#)]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("v4-plugins-mixed.json")],
    &base_url,
    None,
  );

  let component = |name: &str| Some(format!("pact-plugin/{name}"));
  assert_eq!(
    verdicts(&events),
    vec![
      ("a plain JSON request".to_string(), "verified".to_string(), None),
      (
        "request for a report".to_string(),
        "failed".to_string(),
        component("csv")
      ),
      (
        "calculate rectangle area request".to_string(),
        "failed".to_string(),
        component("protobuf")
      ),
      (
        "an area response for a circle".to_string(),
        "failed".to_string(),
        component("avro")
      ),
    ]
  );
  let refused = &results(&events)[1]["error"];
  assert_eq!(refused["code"], json!("component-unavailable"));
  assert_eq!(refused["details"]["reason"], json!("pact-plugin"));
  assert_eq!(refused["details"]["plugins"], json!(["csv"]));

  assert_eq!(summary(&events)["status"], json!("failed"));
  assert_eq!(summary(&events)["variants"]["verified"], json!(1));
  assert_eq!(summary(&events)["variants"]["failed"], json!(3));
  assert_eq!(payloads(&events, "verification/interaction-started").len(), 1);
  // The stub answers one request and stops listening, so a second would have failed to connect.
  let seen = requests
    .recv_timeout(Duration::from_secs(5))
    .expect("the plain request reached the provider");
  assert_eq!(seen, "GET /plain HTTP/1.1");
}

/// A plugin that contributes only a matcher (pact-plugins' `creditcard` example) is named in the
/// pact's metadata alone. The interaction using its matcher needs it; the one beside it that does
/// not still verifies.
#[test]
fn an_interaction_using_a_plugins_matcher_needs_the_plugins_the_pact_names() {
  let (base_url, requests) = stub_provider(vec![canned(200, r#"["visa"]"#)]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("v4-plugin-matcher-only.json")],
    &base_url,
    None,
  );

  assert_eq!(
    verdicts(&events),
    vec![
      (
        "a request for a Visa card".to_string(),
        "failed".to_string(),
        Some("pact-plugin/creditcard".to_string())
      ),
      (
        "a request for the card brands".to_string(),
        "verified".to_string(),
        None
      ),
    ]
  );
  // The stub answers one request and stops listening, so a second would have failed to connect.
  let seen = requests
    .recv_timeout(Duration::from_secs(5))
    .expect("the plain request reached the provider");
  assert_eq!(seen, "GET /brands HTTP/1.1");
}

/// A pact_gem pact from pact-jvm's provider test resources — v1-era, five interactions, a bare
/// `provider_state` string rather than v3's list, and a lower-case `get` method. Every one of
/// those is a thing the engine must normalise rather than refuse: the states arrive as one state
/// with no parameters, and `get` matches `GET` because v1–v4 compare methods case-insensitively.
#[test]
fn a_v1_pact_from_another_ecosystem_verifies_and_its_bare_state_string_reaches_the_hook() {
  let (base_url, requests) = stub_provider(vec![
    canned(200, r#"{"alligators":[{"name":"Bob"}]}"#),
    canned(200, r#"{"alligators":[{"name":"Bob"}]}"#),
    canned(201, r#"{"alligators":[{"name":"Mary"}]}"#),
    canned(500, r#"{"error":"Argh!!!"}"#),
    canned(404, ""),
  ]);
  let (states_url, states) = state_recorder(5);
  let mut engine = engine_with_everything();
  let hooks = json!({
    "version": 1,
    "hooks": {
      "state-setup": [
        { "name": "fixtures",
          "run": { "kind": "http", "url": states_url, "format": "pact-state-change" } } ]
    }
  });

  let events = verify(
    &mut engine,
    vec![fixture("zoo_app-animal_service.json")],
    &base_url,
    Some(hooks),
  );

  assert_all_verified(&events, 5);

  let lines: Vec<String> = (0..5).map(|_| requests.recv().expect("five requests")).collect();
  assert_eq!(
    lines[0], "GET /animals HTTP/1.1",
    "a lower-case `get` replays as GET"
  );

  let asked: Vec<String> = (0..5)
    .map(|_| states.recv().expect("five state requests"))
    .collect();
  assert!(
    asked[0].contains("\"there are alligators\"") && asked[0].contains("\"params\":{}"),
    "a v1 pact's bare state string arrives as one state with no parameters: {}",
    asked[0]
  );
}

/// pact-jvm's v3 provider-state pact: `$.userId` carries a `type` matcher and `userName` carries
/// none. That is the whole of design 3.5's claim, observed from the verification side — the plan
/// decides the verdict, not the recorded example, and it decides it per position.
#[test]
fn a_v3_pacts_matching_rules_decide_the_verdict_not_the_recorded_example() {
  let reply = |user_id: &str, name: &str| {
    canned(200, &format!(r#"{{"userId":{user_id},"userName":"{name}"}}"#))
      .with_header("LOCATION", "http://server/users/666")
  };

  // A different number under a `type` matcher passes; the un-ruled name must still be equal.
  let (base_url, _requests) = stub_provider(vec![reply("777", "Test")]);
  let mut engine = engine_with_everything();
  let events = verify(
    &mut engine,
    vec![fixture("V3Consumer-ProviderStateService.json")],
    &base_url,
    None,
  );
  assert_all_verified(&events, 1);

  // Same document, same position, a string where the matcher wants a number.
  let (base_url, _requests) = stub_provider(vec![reply("\"777\"", "Test")]);
  let mut engine = engine_with_everything();
  let events = verify(
    &mut engine,
    vec![fixture("V3Consumer-ProviderStateService.json")],
    &base_url,
    None,
  );
  let results = results(&events);
  assert_eq!(results[0]["status"], json!("failed"));
  let mismatches = serde_json::to_string(&results[0]["mismatches"]).unwrap();
  assert!(
    mismatches.contains("$.response.body.userId"),
    "the failure is located at the position whose rule it broke: {mismatches}"
  );
}

/// pact-jvm's XML pact verifies against a provider whose reply differs only where its rules allow:
/// other text under the regexes, other whitespace, and an attribute and an element the pact does not
/// name, which a response may have (ADR 0039).
#[test]
fn an_xml_pact_verifies_as_todays_verifier_compares_xml() {
  let reply = "<?xml version=\"1.0\"?><Message lang=\"en\"><Head><Server><Name>other</Name>\
    <Version>4.1</Version><Timestamp>2026-10-22T10:00:00Z</Timestamp></Server></Head>\
    <Body><Result state=\"SUCCESS\"/><Extra/></Body></Message>";
  let (base_url, _requests) = stub_provider(vec![canned_as(
    200,
    "application/xml; charset=UTF-8",
    reply.as_bytes(),
  )]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("XMLConsumer-XMLProvider.json")],
    &base_url,
    None,
  );

  let results = results(&events);
  assert_eq!(results.len(), 1);
  assert_eq!(results[0]["status"], json!("verified"), "{}", results[0]);
}

/// The same pact against a reply whose attribute has another value fails, located at the attribute.
#[test]
fn an_xml_mismatch_is_located_at_the_attribute_it_broke() {
  let reply = "<Message><Head><Server><Name>n</Name><Version>v</Version><Timestamp>t</Timestamp>\
    </Server></Head><Body><Result state=\"FAILED\"/></Body></Message>";
  let (base_url, _requests) = stub_provider(vec![canned_as(200, "application/xml", reply.as_bytes())]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("XMLConsumer-XMLProvider.json")],
    &base_url,
    None,
  );

  let results = results(&events);
  assert_eq!(results[0]["status"], json!("failed"));
  let mismatches = serde_json::to_string(&results[0]["mismatches"]).unwrap();
  assert!(
    mismatches.contains("$.response.body.Message.Body[0].Result[0].@state"),
    "{mismatches}"
  );
  assert!(
    mismatches.contains("Expected 'FAILED' to equal 'SUCCESS'"),
    "{mismatches}"
  );
}

/// A one-interaction v1 pact whose response is `body` of `content_type`, as the compatibility suite
/// writes one.
fn v1_pact_with_body(content_type: &str, body: &str) -> Value {
  json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [{
      "description": "a body",
      "request": { "method": "GET", "path": "/body" },
      "response": { "status": 200, "headers": { "content-type": content_type }, "body": body }
    }],
    "metadata": { "pactSpecification": { "version": "1.0.0" } }
  })
}

fn mismatch_messages(events: &[Value]) -> Vec<String> {
  results(events)
    .iter()
    .flat_map(|result| result["mismatches"].as_array().cloned().unwrap_or_default())
    .map(|mismatch| mismatch["message"].as_str().unwrap_or_default().to_string())
    .collect()
}

/// S1.6, ADR 0036: a text body is decoded by the text component and compared as text.
#[test]
fn a_plain_text_body_verifies_as_text() {
  let pact = v1_pact_with_body("text/plain", "Hello World!");
  let (base_url, _requests) = stub_provider(vec![
    canned_as(200, "text/plain", b"Hello World!"),
    canned_as(200, "text/plain", b"Hello Compatibility Suite!"),
  ]);
  let mut engine = engine_with_everything();

  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(summary(&events)["status"], json!("failed"));
  assert_eq!(
    mismatch_messages(&events),
    vec!["Expected 'Hello Compatibility Suite!' to equal 'Hello World!'".to_string()]
  );
}

/// S1.6, ADR 0036: a binary body is its octets, which no component claims, compared byte for byte.
#[test]
fn a_binary_body_verifies_byte_for_byte() {
  let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
  let mut changed = png;
  changed[7] ^= 0xff;
  let pact = v1_pact_with_body("image/png", "iVBORw0KGgo=");
  let (base_url, _requests) = stub_provider(vec![
    canned_as(200, "image/png", &png),
    canned_as(200, "image/png", &changed),
  ]);
  let mut engine = engine_with_everything();

  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(summary(&events)["status"], json!("failed"));
  assert_eq!(
    mismatch_messages(&events),
    vec![
      "Expected BYTES(8, iVBORw0KGvU=) to equal BYTES(8, iVBORw0KGgo=), differing from byte 7".to_string()
    ]
  );
}

/// S1.21, ADR 0038: a form body is decoded by the form component and compared as today's verifier
/// compares one, as a query string: the order of names is not compared, a name's values are, and a
/// name the pact lacks is a mismatch in a response too.
#[test]
fn a_form_body_verifies_as_a_query_string() {
  const FORM: &str = "application/x-www-form-urlencoded";
  let pact = v1_pact_with_body(FORM, "a=1&b=2&b=3");
  let (base_url, _requests) = stub_provider(vec![
    canned_as(200, FORM, b"b=2&b=3&a=1"),
    canned_as(200, FORM, b"a=1&b=3&b=2&c=4"),
  ]);
  let mut engine = engine_with_everything();

  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(summary(&events)["status"], json!("failed"));
  assert_eq!(
    mismatch_messages(&events),
    vec![
      "Expected '3' to equal '2'".to_string(),
      "Expected '2' to equal '3'".to_string(),
      "Unexpected member(s): c".to_string(),
    ]
  );
}

/// S1.6, ADR 0036: a pact with no `Content-Type` header reads its body's type from the body, and a
/// reply labelled with a type that does not agree fails before its body is compared, as today.
#[test]
fn a_reply_of_another_content_type_fails_on_its_type() {
  let mut pact = v1_pact_with_body("text/plain", "Hello World!");
  pact["interactions"][0]["response"]
    .as_object_mut()
    .expect("a response")
    .remove("headers");
  let (base_url, _requests) = stub_provider(vec![canned_as(200, "text/html", b"Hello World!")]);
  let mut engine = engine_with_everything();

  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(summary(&events)["status"], json!("failed"));
  assert_eq!(
    mismatch_messages(&events),
    vec!["Expected a body of 'text/plain' but the actual content type was 'text/html'".to_string()]
  );
}

// ---------------------------------------------------------------------------------------------
// Message pacts (staged plan S1.7)
// ---------------------------------------------------------------------------------------------

/// Today's verifier's way of asking a provider for a message, as a verifier configuration names it:
/// a `produce-message` hook in `pact-message` format.
fn message_hooks(url: &str) -> Value {
  json!({
    "version": 1,
    "hooks": {
      "produce-message": [{
        "name": "provider",
        "run": { "kind": "http", "url": url, "format": "pact-message" },
        "changes": ["parts"],
      }],
    },
  })
}

/// The base64 JSON a message provider sends its metadata in, as today's verifier reads it.
fn message_metadata(metadata: Value) -> String {
  use base64::Engine as _;
  base64::engine::general_purpose::STANDARD.encode(metadata.to_string())
}

/// A message interaction no hook produces was never asked of the provider: it fails before anything
/// is scored, naming the hook that would produce it, rather than being skipped as it was before S1.7.
#[test]
fn a_message_no_hook_produces_fails_naming_the_hook() {
  let (base_url, _requests) = stub_provider(vec![]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("test_consumer_v3-MessageProvider.json")],
    &base_url,
    None,
  );

  assert_eq!(started(&events)["interactions"], json!(3));
  let results = results(&events);
  assert_eq!(results.len(), 3);
  for result in &results {
    assert_eq!(result["status"], json!("failed"), "{result}");
    assert_eq!(
      result["error"]["code"],
      json!("component-unavailable"),
      "{result}"
    );
    assert_eq!(
      result["error"]["details"]["component"],
      json!("hook/produce-message"),
      "{result}"
    );
  }
  assert_eq!(summary(&events)["status"], json!("failed"));
}

/// pact-jvm's v3 message pact, verified as today's verifier verifies one: the provider is asked for
/// each message by a POST of its description and states, and what it answers is the message, its
/// metadata in a `Pact-Message-Metadata` header. The metadata rules decide, not the examples.
#[test]
fn a_v3_message_pact_verifies_through_a_pact_message_hook() {
  let (base_url, requests) =
    recording_stub(vec![
    canned(200, r#"{"testParam1": "value3", "testParam2": "value4"}"#),
    canned(200, r#"{"testParam1": "value1", "testParam2": "value2"}"#)
      .with_header("pact-message-metadata", &message_metadata(json!({ "destination": "Y002" }))),
    canned(200, r#"{"testParam1": "value1", "testParam2": "value2"}"#).with_header(
      "pact-message-metadata",
      &message_metadata(json!({
        "metadata1": "metadataValue1", "metadata2": "metadataValue2", "metadata3": 10, "partitionKey": "abc01"
      })),
    ),
  ]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![fixture("test_consumer_v3-MessageProvider.json")],
    &base_url,
    Some(message_hooks(&base_url)),
  );

  let asked: Vec<(String, Value)> = (0..3)
    .map(|_| {
      requests
        .recv_timeout(Duration::from_secs(5))
        .expect("the provider was asked")
    })
    .collect();
  assert_eq!(asked[0].0, "POST / HTTP/1.1");
  assert_eq!(
    asked[0].1,
    json!({ "description": "a test message", "providerStates": [{ "name": "SomeProviderState2" }] }),
    "today's request for a message, and nothing else"
  );
  let statuses: Vec<&Value> = results(&events).iter().map(|result| &result["status"]).collect();
  assert_eq!(
    statuses,
    vec![&json!("verified"), &json!("verified"), &json!("failed")]
  );
  let failed = &results(&events)[2];
  assert_eq!(
    failed["mismatches"][0]["path"],
    json!("$.message.metadata.partitionKey"),
    "{failed}"
  );
}

/// A producer in a test, a script here, answers a message with no `contentType` in its metadata and
/// no label on its body (ADR 0056 decision 1). The metadata's expected `contentType` is compared with
/// the type read from the octets, as pact-jvm reads a producer's message, so a JSON message verifies
/// and a text one fails on its type; a `contentType` the producer did write is compared as written.
#[test]
fn a_message_with_no_content_type_in_its_metadata_is_read_from_its_octets() {
  let (base_url, _requests) = stub_provider(vec![]);
  let mut engine = engine_with_everything();
  let mut pact = fixture("test_consumer_v3-MessageProvider.json");
  pact["messages"].as_array_mut().unwrap().truncate(1);
  let expected_type = pact["messages"][0]["metaData"]["contentType"].clone();
  assert_eq!(
    expected_type,
    json!("application/json"),
    "the fixture expects a contentType"
  );
  let producing = |body: &str, metadata: &str| {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(body);
    json!({
      "version": 1,
      "hooks": { "produce-message": [{
        "name": "in-test",
        "changes": ["parts"],
        "run": { "kind": "script", "source": format!(
          "function hook(ctx) {{ return {{ outcome: 'ok', changes: {{ parts: {{ message: {{ \
             metadata: {{ content: {metadata} }}, body: {{ content: '{encoded}', encoded: 'base64' }} }} }} }} }}; }}"
        ) },
      }] },
    })
  };

  let json_body = r#"{"testParam1": "value3", "testParam2": "value4"}"#;
  let events = verify(
    &mut engine,
    vec![pact.clone()],
    &base_url,
    Some(producing(json_body, "{}")),
  );
  assert_eq!(
    summary(&events)["status"],
    json!("verified"),
    "{:?}",
    mismatch_messages(&events)
  );

  let events = verify(
    &mut engine,
    vec![pact.clone()],
    &base_url,
    Some(producing("testParam1=value1", "{}")),
  );
  assert_eq!(summary(&events)["status"], json!("failed"));

  let events = verify(
    &mut engine,
    vec![pact],
    &base_url,
    Some(producing(json_body, "{ contentType: 'text/plain' }")),
  );
  assert!(
    mismatch_messages(&events)
      .iter()
      .any(|m| m.contains("text/plain")),
    "a written contentType is compared as written: {:?}",
    mismatch_messages(&events)
  );
}

/// A v4 message whose contents name a type its metadata does not is held to that type as metadata too,
/// as today's verifier holds it (staged plan S1.43). A reply with no `Content-Type` states an empty one,
/// and fails; a producer in a test that gives no type states none, and is held to its contents alone.
#[test]
fn a_v4_message_is_held_to_its_contents_type_as_metadata_only_when_it_states_one() {
  let body = "<a>1</a>";
  let mut engine = engine_with_everything();
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Asynchronous/Messages", "description": "an event",
      "contents": { "content": body, "contentType": "text/xml", "encoded": false },
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let producing = |metadata: &str| {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(body);
    json!({
      "version": 1,
      "hooks": { "produce-message": [{
        "name": "in-test",
        "changes": ["parts"],
        "run": { "kind": "script", "source": format!(
          "function hook(ctx) {{ return {{ outcome: 'ok', changes: {{ parts: {{ message: {{ \
             metadata: {{ content: {metadata} }}, body: {{ content: '{encoded}', encoded: 'base64' }} }} }} }} }}; }}"
        ) },
      }] },
    })
  };
  let mut run = |metadata: &str| {
    let events = verify(
      &mut engine,
      vec![pact.clone()],
      "http://127.0.0.1:1",
      Some(producing(metadata)),
    );
    (summary(&events)["status"].clone(), mismatch_messages(&events))
  };

  // The contents are detected as application/xml, which is the pact's type and not its spelling.
  let (status, messages) = run("{}");
  assert_eq!(status, json!("verified"), "{messages:?}");
  let (status, messages) = run("{ contentType: 'text/xml' }");
  assert_eq!(status, json!("verified"), "{messages:?}");
  // The hook is told which type that is (ADR 0143).
  let (status, messages) = run("{ contentType: ctx.interaction['pact-message']['content-type'] }");
  assert_eq!(status, json!("verified"), "{messages:?}");
  let (status, messages) = run("{ contentType: '' }");
  assert_eq!(status, json!("failed"));
  assert_eq!(messages, ["Expected '' to equal 'text/xml'"]);
  let (status, messages) = run("{ contentType: 'application/xml' }");
  assert_eq!(status, json!("failed"));
  assert_eq!(messages, ["Expected 'application/xml' to equal 'text/xml'"]);
}

/// A message whose contents differ fails on them, and one of another content type fails on its type,
/// as today's verifier fails it before it compares contents.
#[test]
fn a_message_fails_on_its_contents_and_on_its_content_type() {
  let (base_url, _requests) = recording_stub(vec![
    canned(200, r#"{"testParam1": "value3", "testParam2": "other"}"#),
    canned_as(200, "text/plain", b"testParam1=value1"),
  ]);
  let mut engine = engine_with_everything();
  let mut pact = fixture("test_consumer_v3-MessageProvider.json");
  pact["messages"].as_array_mut().unwrap().truncate(2);
  pact["messages"][1]["metaData"]
    .as_object_mut()
    .unwrap()
    .remove("destination");
  pact["messages"][1]
    .as_object_mut()
    .unwrap()
    .remove("matchingRules");

  let events = verify(&mut engine, vec![pact], &base_url, Some(message_hooks(&base_url)));

  let messages = mismatch_messages(&events);
  assert!(
    messages
      .iter()
      .any(|m| m.contains("'other'") && m.contains("'value4'")),
    "{messages:?}"
  );
  assert!(
    messages
      .iter()
      .any(|m| m == "Expected message with content type application/json but was text/plain"),
    "{messages:?}"
  );
  assert_eq!(summary(&events)["status"], json!("failed"));
}

/// A v4 synchronous message: today's verifier sends its request with the description, and compares
/// the provider's answer with its first response.
#[test]
fn a_v4_synchronous_message_sends_its_request_and_compares_the_response() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Synchronous/Messages",
      "description": "a square's area",
      "request": { "contents": { "content": { "side": 3 }, "contentType": "application/json", "encoded": false } },
      "response": [{
        "contents": { "content": { "area": 9 }, "contentType": "application/json", "encoded": false },
        "matchingRules": { "content": { "$.area": { "combine": "AND", "matchers": [{ "match": "integer" }] } } },
      }],
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } },
  });
  let (base_url, requests) = recording_stub(vec![canned(200, r#"{"area": 16}"#)]);
  let mut engine = engine_with_everything();

  let events = verify(&mut engine, vec![pact], &base_url, Some(message_hooks(&base_url)));

  let (_, asked) = requests
    .recv_timeout(Duration::from_secs(5))
    .expect("the provider was asked");
  assert_eq!(asked["description"], json!("a square's area"));
  assert_eq!(asked["request"]["contents"]["content"], json!({ "side": 3 }));
  assert_all_verified(&events, 1);
}

/// A run over a pact that mixes HTTP and message interactions drives the first through the HTTP
/// transport and asks the producer for the second.
#[test]
fn a_mixed_pact_drives_its_requests_and_produces_its_messages() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [
      {
        "type": "Synchronous/HTTP", "description": "a plain request",
        "request": { "method": "GET", "path": "/plain" },
        "response": { "status": 200, "headers": { "Content-Type": ["application/json"] },
                      "body": { "content": { "ok": true }, "contentType": "application/json", "encoded": false } },
      },
      {
        "type": "Asynchronous/Messages", "description": "an order was shipped",
        "contents": { "content": { "id": 42 }, "contentType": "application/json", "encoded": false },
      },
    ],
    "metadata": { "pactSpecification": { "version": "4.0" } },
  });
  let (base_url, requests) =
    recording_stub(vec![canned(200, r#"{"ok": true}"#), canned(200, r#"{"id": 42}"#)]);
  let mut engine = engine_with_everything();

  let events = verify(&mut engine, vec![pact], &base_url, Some(message_hooks(&base_url)));

  let lines: Vec<String> = (0..2)
    .map(|_| requests.recv_timeout(Duration::from_secs(5)).expect("asked").0)
    .collect();
  assert_eq!(lines, vec!["GET /plain HTTP/1.1", "POST / HTTP/1.1"]);
  assert_all_verified(&events, 2);
}

/// A pact's contract, as `janus upgrade` converts it (ADR 0067).
fn upgraded(pact: &Value) -> Value {
  let upgraded = pact_janus_kernel::legacy::upgrade::pact("test", pact).expect("converts");
  serde_json::to_value(&upgraded.contract).expect("a contract serialises")
}

/// ADR 0067 decision 4: the contract a v3 message pact upgrades into is asked for each message as
/// the pact is, by the same POST, and reaches the same verdicts on the same answers.
#[test]
fn an_upgraded_message_contract_verifies_as_its_pact_does() {
  let replies = || {
    vec![
      canned(200, r#"{"testParam1": "value3", "testParam2": "value4"}"#),
      canned(200, r#"{"testParam1": "value1", "testParam2": "value2"}"#)
        .with_header("pact-message-metadata", &message_metadata(json!({ "destination": "Y002" }))),
      canned(200, r#"{"testParam1": "value1", "testParam2": "value2"}"#).with_header(
        "pact-message-metadata",
        &message_metadata(json!({
          "metadata1": "metadataValue1", "metadata2": "metadataValue2", "metadata3": 10, "partitionKey": "abc01"
        })),
      ),
    ]
  };
  let pact = fixture("test_consumer_v3-MessageProvider.json");
  let contract = upgraded(&pact);
  // The contract's interactions are in identity order, and the pact's in its own: the stub answers
  // in turn, so each document is asked in the order its replies are canned.
  let order: Vec<&str> = contract["interactions"]
    .as_array()
    .unwrap()
    .iter()
    .map(|interaction| interaction["description"].as_str().unwrap())
    .collect();
  assert_eq!(
    order,
    vec!["a test message", "a test message", "a test message with metadata"]
  );
  assert_eq!(
    contract["interactions"][0]["states"][0]["name"],
    json!("SomeProviderState"),
    "a missing parameter list sorts first, then by state"
  );
  let mut replies = replies();
  replies.swap(0, 1);
  let (base_url, requests) = recording_stub(replies);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![contract],
    &base_url,
    Some(message_hooks(&base_url)),
  );

  let asked: Vec<Value> = (0..3)
    .map(|_| requests.recv_timeout(Duration::from_secs(5)).expect("asked").1)
    .collect();
  assert_eq!(
    asked[1],
    json!({ "description": "a test message", "providerStates": [{ "name": "SomeProviderState2" }] }),
    "today's request for a message, and nothing else"
  );
  let statuses: Vec<&Value> = results(&events).iter().map(|result| &result["status"]).collect();
  assert_eq!(
    statuses,
    vec![&json!("verified"), &json!("verified"), &json!("failed")]
  );
  assert_eq!(
    results(&events)[2]["mismatches"][0]["path"],
    json!("$.message.metadata.partitionKey")
  );
}

/// ADR 0067 decision 4: a synchronous message's contract asks the provider with its recorded request,
/// written as a v4 message's contents, and with no matching rules, which a contract does not have.
#[test]
fn an_upgraded_synchronous_message_sends_its_recorded_request() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Synchronous/Messages",
      "description": "a square's area",
      "providerStates": [{ "name": "a square", "params": { "side": 3 } }],
      "request": {
        "contents": { "content": { "side": 3 }, "contentType": "application/json", "encoded": false },
        "matchingRules": { "content": { "$.side": { "combine": "AND", "matchers": [{ "match": "integer" }] } } },
      },
      "response": [{
        "contents": { "content": { "area": 9 }, "contentType": "application/json", "encoded": false },
        "matchingRules": { "content": { "$.area": { "combine": "AND", "matchers": [{ "match": "integer" }] } } },
      }],
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } },
  });
  let (base_url, requests) = recording_stub(vec![canned(200, r#"{"area": 16}"#)]);
  let mut engine = engine_with_everything();

  let events = verify(
    &mut engine,
    vec![upgraded(&pact)],
    &base_url,
    Some(message_hooks(&base_url)),
  );

  let (_, asked) = requests
    .recv_timeout(Duration::from_secs(5))
    .expect("the provider was asked");
  assert_eq!(
    asked,
    json!({
      "description": "a square's area",
      "providerStates": [{ "name": "a square", "params": { "side": 3 } }],
      "request": { "contents": { "content": { "side": 3 }, "contentType": "application/json", "encoded": false } },
    })
  );
  assert_all_verified(&events, 1);
}

/// A tiny HTTP endpoint that records the `pact-state-change` documents it is sent and answers
/// `200 {}` — for the pacts whose providers are not in this repo but whose states still have to
/// arrive somewhere.
fn state_recorder(count: usize) -> (String, Receiver<String>) {
  let listener = TcpListener::bind("127.0.0.1:0").expect("an OS-assigned port always binds");
  let url = format!("http://{}/states", listener.local_addr().unwrap());
  let (tx, rx) = mpsc::channel();
  thread::spawn(move || {
    // Setup and teardown both arrive here, so the recorder outlives twice the interaction count.
    for _ in 0..count * 2 {
      let Ok((stream, _)) = listener.accept() else {
        return;
      };
      stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
      let mut reader = BufReader::new(stream);
      let mut line = String::new();
      if reader.read_line(&mut line).is_err() {
        return;
      }
      let mut length = 0usize;
      loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() {
          return;
        }
        let header = header.trim_end();
        if header.is_empty() {
          break;
        }
        if let Some((name, value)) = header.split_once(':')
          && name.eq_ignore_ascii_case("content-length")
        {
          length = value.trim().parse().unwrap_or(0);
        }
      }
      let mut body = vec![0u8; length];
      let _ = reader.read_exact(&mut body);
      let body = String::from_utf8_lossy(&body).to_string();
      let response = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}";
      // Reported before the reply: once the client has its answer, a test may read what the stub saw
      // without waiting, and a report sent after the reply could not be there yet.
      if body.contains("\"setup\"") {
        let _ = tx.send(body);
      }
      let stream = reader.get_mut();
      let _ = stream.write_all(response.as_bytes());
      let _ = stream.flush();
    }
  });
  (url, rx)
}

/// The compatibility suite's multipart body: unnamed parts, the second base64-encoded.
const MIXED_TYPE: &str = "multipart/mixed; boundary=gc0p4Jq0M2Yt08jU534c0p";

fn mixed_body(octets: &str) -> String {
  format!(
    "--gc0p4Jq0M2Yt08jU534c0p\r\nContent-Type: text/plain\r\n\r\nThis is the body of the message.\r\n\
     --gc0p4Jq0M2Yt08jU534c0p\r\nContent-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\n\r\n\
     {octets}\r\n--gc0p4Jq0M2Yt08jU534c0p--"
  )
}

/// S1.23, ADR 0040: the compatibility suite's multipart case passes as today's verifier passes it, text
/// after the closing boundary included, and its negative case fails on the part whose octets differ.
#[test]
fn a_multipart_body_verifies_part_by_part_as_todays_verifier_compares_one() {
  let pact = v1_pact_with_body(MIXED_TYPE, &mixed_body("PGh0bWw+PC9odG1sPg=="));
  let (base_url, _requests) = stub_provider(vec![
    canned_as(200, MIXED_TYPE, mixed_body("PGh0bWw+PC9odG1sPg==").as_bytes()),
    canned_as(
      200,
      MIXED_TYPE,
      format!("{}!", mixed_body("PGh0bWw+PC9odG1sPg==")).as_bytes(),
    ),
    canned_as(200, MIXED_TYPE, mixed_body("eyJib2R5IjogMX0=").as_bytes()),
  ]);
  let mut engine = engine_with_everything();

  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(summary(&events)["status"], json!("failed"));
  let mismatches = serde_json::to_string(&results(&events)[0]["mismatches"]).unwrap();
  assert!(mismatches.contains("$.response.body[''][1].body"), "{mismatches}");
  assert_eq!(mismatch_messages(&events).len(), 1, "{mismatches}");
}

/// A v3 form-data pact: a field under a regex, a JSON file under a type rule, a header the part must
/// carry, and a part the pact does not have, which the reply may (ADR 0040 decision 5).
fn form_data_pact() -> Value {
  let body = "--b\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nMary\r\n\
    --b\r\nContent-Disposition: form-data; name=\"order\"; filename=\"order.json\"\r\nContent-Type: application/json\r\nX-Version: 2\r\n\r\n\
    {\"id\": 1, \"items\": [\"apple\"]}\r\n--b--";
  json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [{
      "description": "an upload",
      "request": { "method": "GET", "path": "/upload" },
      "response": {
        "status": 200,
        "headers": { "Content-Type": "multipart/form-data; boundary=b" },
        "body": body,
        "matchingRules": { "body": {
          "$.name": { "matchers": [{ "match": "regex", "regex": "[A-Z][a-z]+" }] },
          "$.order.id": { "matchers": [{ "match": "integer" }] },
          "$.order.items": { "matchers": [{ "match": "type" }] }
        } }
      }
    }],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  })
}

fn form_data_reply(name: &str, order_type: &str, order: &str, version: &str) -> Vec<u8> {
  format!(
    "--other\r\nContent-Disposition: form-data; name=\"extra\"\r\n\r\nx\r\n\
     --other\r\nContent-Disposition: form-data; name=\"order\"; filename=\"o.json\"\r\nContent-Type: {order_type}\r\nX-Version: {version}\r\n\r\n\
     {order}\r\n--other\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{name}\r\n--other--"
  )
  .into_bytes()
}

#[test]
fn a_form_data_pacts_rules_reach_each_part() {
  let reply_type = "multipart/form-data; boundary=other";
  let (base_url, _requests) = stub_provider(vec![
    canned_as(
      200,
      reply_type,
      &form_data_reply(
        "Ada",
        "application/json",
        r#"{"id": 7, "items": ["pear", "fig"], "more": true}"#,
        "2",
      ),
    ),
    canned_as(
      200,
      reply_type,
      &form_data_reply("ada", "application/json", r#"{"id": "7", "items": []}"#, "3"),
    ),
    canned_as(200, reply_type, &form_data_reply("Ada", "text/plain", "{}", "2")),
  ]);
  let mut engine = engine_with_everything();

  // The pact's Content-Type header names its own boundary, so a rule widens it, as a provider that
  // writes its own boundary needs.
  let mut pact = form_data_pact();
  pact["interactions"][0]["response"]["matchingRules"]["header"] =
    json!({ "Content-Type": { "matchers": [{ "match": "regex", "regex": "multipart/form-data;.*" }] } });

  assert_all_verified(&verify(&mut engine, vec![pact.clone()], &base_url, None), 1);
  let events = verify(&mut engine, vec![pact.clone()], &base_url, None);
  let mut messages = mismatch_messages(&events);
  messages.sort();
  assert_eq!(
    messages,
    vec![
      "Expected '3' to equal '2'".to_string(),
      "Expected 'ada' to match '^(?:[A-Z][a-z]+)$'".to_string(),
      "Expected an integer but got '7'".to_string(),
    ]
  );
  // A file of another type: its header and its type fail, and its body is not compared, as today.
  let events = verify(&mut engine, vec![pact], &base_url, None);
  assert_eq!(
    mismatch_messages(&events),
    vec![
      "Expected 'text/plain' to equal 'application/json'".to_string(),
      "Expected a body of 'application/json' but the actual content type was 'text/plain'".to_string(),
    ]
  );
}

/// A part the reply lacks, and a file where the pact has a field, fail with today's messages.
#[test]
fn a_missing_part_or_one_of_the_wrong_kind_fails_as_today() {
  let reply = "--b\r\nContent-Disposition: form-data; name=\"name\"; filename=\"n.txt\"\r\n\r\nMary\r\n--b--";
  let (base_url, _requests) = stub_provider(vec![canned_as(
    200,
    "multipart/form-data; boundary=b",
    reply.as_bytes(),
  )]);
  let mut engine = engine_with_everything();

  let events = verify(&mut engine, vec![form_data_pact()], &base_url, None);
  let mut messages = mismatch_messages(&events);
  messages.sort();
  assert_eq!(
    messages,
    vec![
      "Expected a MIME field 'name' but was file".to_string(),
      "Expected a MIME part 'order' but was missing".to_string(),
    ]
  );
}

/// Staged plan S1.10, ADR 0049: a v1–v4 `contentType` matcher sniffs the reply's octets whatever they
/// are labelled, as today's verifier does, through the session's content components.
#[test]
fn a_content_type_matcher_sniffs_the_replys_octets() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "description": "a document sent as text",
      "request": { "method": "GET", "path": "/doc" },
      "response": {
        "status": 200,
        "headers": { "Content-Type": "text/plain" },
        "body": "{\"a\":1}",
        "matchingRules": { "body": { "$": { "matchers": [{ "match": "contentType", "value": "application/json" }] } } }
      }
    }],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  });
  for (reply, expected) in [(r#"{"b":2}"#, "verified"), ("not a document", "failed")] {
    let (base_url, _requests) = stub_provider(vec![canned_as(200, "text/plain", reply.as_bytes())]);
    let mut engine = engine_with_everything();
    let events = verify(&mut engine, vec![pact.clone()], &base_url, None);
    let results = results(&events);
    assert_eq!(results[0]["status"], json!(expected), "{reply}: {}", results[0]);
  }
}

// ---------------------------------------------------------------------------------------------
// Filtering by interaction (staged plan S1.13, ADR 0053): today's --filter-* options
// ---------------------------------------------------------------------------------------------

/// A v3 pact for `consumer`: two interactions with a provider state and one with none.
fn pact_to_filter(consumer: &str) -> Value {
  json!({
    "consumer": { "name": consumer }, "provider": { "name": "orders" },
    "interactions": [
      { "description": "get order 1", "providerStates": [{ "name": "an order exists" }],
        "request": { "method": "GET", "path": "/orders/1" }, "response": { "status": 200 } },
      { "description": "get order 2", "providerStates": [{ "name": "no orders" }],
        "request": { "method": "GET", "path": "/orders/2" }, "response": { "status": 200 } },
      { "description": "health check",
        "request": { "method": "GET", "path": "/health" }, "response": { "status": 200 } }
    ],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  })
}

fn verify_filtered(engine: &mut Engine, documents: Vec<Value>, base_url: &str, filter: Value) -> Value {
  send(
    engine,
    "v-1",
    "verification/verify",
    json!({
      "source": { "kind": "inline", "contracts": documents },
      "target": { "transports": [ { "transport": "http", "options": { "base-url": base_url } } ] },
      "options": { "filter": filter },
    }),
  )
}

/// Each of today's filters, as `options.filter`, over two pacts of three interactions each: a
/// description or a provider-state name searched for by regular expression, no provider state at
/// all, both together, and the consumers whose pacts are verified. What it leaves out is skipped,
/// and the run says it was filtered.
#[rstest::rstest]
#[case::description(json!({ "description": "order" }), &["GET /orders/1", "GET /orders/2"], 4)]
#[case::state(json!({ "state": "exists" }), &["GET /orders/1"], 2)]
#[case::no_state(json!({ "no-state": true }), &["GET /health"], 2)]
#[case::description_and_state(json!({ "description": "^get", "state": "no orders" }), &["GET /orders/2"], 2)]
#[case::consumers(json!({ "consumers": ["mobile"], "description": "health" }), &["GET /health"], 1)]
fn a_filter_replays_the_interactions_it_matches_and_says_the_run_was_filtered(
  #[case] filter: Value,
  #[case] paths: &[&str],
  #[case] replays: usize,
) {
  let mut engine = engine_with_everything();
  let (base_url, requests) = stub_provider((0..replays).map(|_| canned(200, "")).collect());
  let started = verify_filtered(
    &mut engine,
    vec![pact_to_filter("web"), pact_to_filter("mobile")],
    &base_url,
    filter,
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("verify failed: {started}"))
    .to_string();
  let events = drain_run(&mut engine, &stream);

  let seen: Vec<String> = requests.try_iter().collect();
  assert_eq!(seen.len(), replays, "{seen:?}");
  for line in &seen {
    assert!(
      paths.iter().any(|path| line.starts_with(path)),
      "{line} was replayed"
    );
  }
  assert_eq!(results(&events).len(), replays, "{events:#?}");
  let summary = summary(&events);
  assert_eq!(summary["status"], json!("filtered"), "{summary}");
  assert_eq!(summary["filtered"], json!(true));
  assert_eq!(
    summary["variants"],
    json!({ "total": 6, "verified": replays, "failed": 0, "state-unavailable": 0, "skipped": 6 - replays }),
    "{summary}"
  );
}

/// ADR 0053, as ADR 0041 decided for a variant filter: a filter that matches no interaction is a
/// mistake, refused before anything runs. Today's verifiers pass it, having verified nothing.
#[test]
fn a_filter_that_matches_no_interaction_is_refused_before_anything_runs() {
  let mut engine = engine_with_everything();
  let refused = verify_filtered(
    &mut engine,
    vec![pact_to_filter("web")],
    "http://127.0.0.1:1",
    json!({ "description": "nothing is called this" }),
  );
  let error = &refused["error"];
  assert_eq!(error["code"], json!("filter-matches-nothing"), "{refused}");
  assert_eq!(error["category"], json!("session"));
  assert_eq!(
    error["details"]["filter"],
    json!({ "description": "nothing is called this" })
  );
  assert_eq!(error["details"]["interactions"], json!(3));
}

#[rstest::rstest]
#[case::state_and_no_state(json!({ "state": "x", "no-state": true }))]
#[case::not_a_regex(json!({ "description": "(" }))]
#[case::no_consumers(json!({ "consumers": [] }))]
#[case::not_an_object(json!("order"))]
fn a_filter_that_cannot_be_read_is_a_malformed_request(#[case] filter: Value) {
  let mut engine = engine_with_everything();
  let refused = verify_filtered(
    &mut engine,
    vec![pact_to_filter("web")],
    "http://127.0.0.1:1",
    filter,
  );
  assert_eq!(refused["error"]["code"], json!("malformed-frame"), "{refused}");
}

/// ADR 0053: today's `--exit-on-first-error`, as `options.stop-on-first-failure`. The run ends at
/// the first failure; what it did not reach is neither verified nor failed, and the summary says
/// why it stopped.
#[test]
fn a_run_asked_to_stop_on_its_first_failure_replays_nothing_after_it() {
  let mut engine = engine_with_everything();
  // The first interaction expects 200 and gets 500; nothing else is answered.
  let (base_url, requests) = stub_provider(vec![canned(500, "")]);
  let started = send(
    &mut engine,
    "v-1",
    "verification/verify",
    json!({
      "source": { "kind": "inline", "contracts": [pact_to_filter("web")] },
      "target": { "transports": [ { "transport": "http", "options": { "base-url": base_url } } ] },
      "options": { "stop-on-first-failure": true },
    }),
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("verify failed: {started}"))
    .to_string();
  let events = drain_run(&mut engine, &stream);

  assert_eq!(
    requests.try_iter().count(),
    1,
    "nothing after the failure was sent"
  );
  assert_eq!(results(&events).len(), 1);
  let summary = summary(&events);
  assert_eq!(summary["status"], json!("failed"), "{summary}");
  assert_eq!(summary["stopped"], json!("first-failure"));
  assert_eq!(
    summary["variants"],
    json!({ "total": 1, "verified": 0, "failed": 1, "state-unavailable": 0, "skipped": 0, "not-run": 2 }),
    "what it reached, and the two it did not"
  );
  assert!(
    summary.get("aborted").is_none(),
    "a stop is not a hook's abort: {summary}"
  );
}

/// Two interactions, each with a provider state; a script hook sets up only the first's.
fn two_states_and_one_handler() -> (Vec<Value>, Value) {
  let interaction = |description: &str, state: &str, path: &str| {
    json!({ "description": description, "providerStates": [ { "name": state } ],
            "request": { "method": "GET", "path": path }, "response": { "status": 200 } })
  };
  let pact = json!({
    "consumer": { "name": "consumer" }, "provider": { "name": "provider" },
    "interactions": [
      interaction("get an order", "an order exists", "/orders/1"),
      interaction("get a customer", "a customer exists", "/customers/1"),
    ],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  });
  let hooks = json!({ "hooks": { "state-setup": [
    { "name": "orders", "when": { "state": "an order exists" },
      "run": { "kind": "script", "source": "function hook(ctx) { return { outcome: 'ok' }; }" } } ] } });
  (vec![pact], hooks)
}

fn verify_with_options(
  engine: &mut Engine,
  documents: Vec<Value>,
  base_url: &str,
  hooks: Value,
  options: Value,
) -> Vec<Value> {
  let target =
    json!({ "transports": [ { "transport": "http", "options": { "base-url": base_url } } ], "hooks": hooks });
  let started = send(
    engine,
    "v-1",
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": documents }, "target": target, "options": options }),
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("verify failed: {started}"))
    .to_string();
  drain_run(engine, &stream)
}

/// ADR 0058: a state no state-setup hook admits is a warning before its result, and the exchange runs
/// without setup, as pact-js runs it. The verdict is the provider's.
#[test]
fn a_state_no_hook_sets_up_is_a_warning_and_the_exchange_still_runs() {
  let mut engine = engine_with_everything();
  let (base_url, requests) = stub_provider(vec![canned(200, "{}"), canned(200, "{}")]);
  let (pacts, hooks) = two_states_and_one_handler();
  let events = verify(&mut engine, pacts, &base_url, Some(hooks));

  assert_all_verified(&events, 2);
  assert_eq!(requests.try_iter().count(), 2, "both exchanges ran");
  let warnings = payloads(&events, "verification/warning");
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert_eq!(warnings[0]["code"], json!("state-unhandled"));
  assert_eq!(warnings[0]["state"], json!("a customer exists"));
  assert_eq!(warnings[0]["interaction"]["description"], json!("get a customer"));
  assert_eq!(
    warnings[0]["message"],
    json!(
      "no state-setup hook handles the provider state 'a customer exists', so the exchange runs without setting it up"
    )
  );
  let kinds: Vec<&str> = events.iter().filter_map(|e| e["kind"].as_str()).collect();
  let warned = kinds.iter().position(|k| *k == "verification/warning").unwrap();
  let second_result = kinds
    .iter()
    .enumerate()
    .filter(|(_, k)| **k == "verification/interaction-result")
    .nth(1)
    .unwrap()
    .0;
  assert!(
    warned < second_result,
    "the warning comes before the result it qualifies: {kinds:?}"
  );
}

/// ADR 0058: with `unhandled-states: fail`, the interaction fails by name, as a message no hook
/// produces does, and its exchange is not run.
#[test]
fn a_run_asked_to_fail_unhandled_states_fails_the_interaction_without_running_it() {
  let mut engine = engine_with_everything();
  let (base_url, requests) = stub_provider(vec![canned(200, "{}"), canned(200, "{}")]);
  let (pacts, hooks) = two_states_and_one_handler();
  let events = verify_with_options(
    &mut engine,
    pacts,
    &base_url,
    hooks,
    json!({ "unhandled-states": "fail" }),
  );

  let results = results(&events);
  assert_eq!(results[0]["status"], json!("verified"));
  assert_eq!(results[1]["status"], json!("failed"));
  assert_eq!(results[1]["error"]["code"], json!("component-unavailable"));
  assert_eq!(
    results[1]["error"]["details"],
    json!({ "component": "hook/state-setup", "reason": "state-unhandled", "state": "a customer exists" })
  );
  assert_eq!(
    requests.try_iter().count(),
    1,
    "the unhandled interaction's exchange did not run"
  );
  assert!(
    payloads(&events, "verification/warning").is_empty(),
    "the failure says it; no warning repeats it"
  );
  assert_eq!(summary(&events)["status"], json!("failed"));
}
