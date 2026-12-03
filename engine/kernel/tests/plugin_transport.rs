//! Staged plan S5.2e and S5.2i (ADR 0111, ADR 0114): a v1–v4 interaction carried over a pact plugin's
//! transport is one exchange through the transport kind its bridge contributes. The bridge prepares the
//! request, `before-request` hooks may change it, and the plugin's verdict, the send's reply, is read by the
//! bridge's `verdict` action and nothing else. What the plugin says is on the result.
//!
//! The bridge is a stub: a component named `pact-plugin-protobuf` whose handshake describes a `grpc`
//! transport under the `pact-plugin` capability, as `janus-plugin-bridge` does, and which answers each send
//! with the verdict the test gives it. `plugin-bridge/` drives the real protobuf plugin, and S1.1's harness
//! holds the whole path to today's verifier (`corpora/verifier/plugins/grpc-area-calculator*`).

use pact_janus_kernel::component::{
  self, Apply, ApplyResult, ComponentDeclaration, ComponentError, ComponentLoader, Loaded, MatcherComponent,
  SlotValue, TransportComponent,
};
use pact_janus_kernel::protocol::Engine;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

/// The stub bridge's transport and matcher: what each start, prepare and send was given, and the verdict
/// and output it answers with.
#[derive(Default)]
struct StubBridge {
  started: Mutex<Vec<component::Start>>,
  prepared: Mutex<Vec<component::Parts>>,
  sent: Mutex<Vec<component::Send>>,
  verdict: Mutex<Value>,
  output: Mutex<Vec<String>>,
  /// What a prepare, or a send, fails with instead of answering.
  prepare_fails: Mutex<Option<String>>,
  send_fails: Mutex<Option<String>>,
}

fn slot(content: Value) -> SlotValue {
  SlotValue {
    content,
    encoded: None,
    content_type: None,
  }
}

impl TransportComponent for StubBridge {
  fn content_slots(&self) -> component::ContentSlots {
    component::ContentSlots::new()
  }
  fn exchange_parts(&self) -> component::ExchangeParts {
    component::ExchangeParts {
      initiating: "request".to_string(),
      answering: Some("response".to_string()),
    }
  }
  fn credential_members(&self) -> pact_janus_kernel::redaction::CredentialMembers {
    serde_json::from_value(json!({ "request": { "metadata": ["authorization"] } })).unwrap()
  }
  fn prepares(&self, kind: &str) -> bool {
    kind == "grpc"
  }
  fn prepare(&self, req: component::Prepare) -> Result<component::PrepareResult, ComponentError> {
    self.prepared.lock().unwrap().push(req.parts);
    if let Some(message) = self.prepare_fails.lock().unwrap().clone() {
      return Err(ComponentError::transport_failed(message));
    }
    let mut request = component::Part::new();
    request.insert(
      "metadata".to_string(),
      slot(json!({ "request-path": "/Calculator/one" })),
    );
    Ok(component::PrepareResult {
      parts: component::Parts::from([("request".to_string(), request)]),
    })
  }
  fn start(&self, req: component::Start) -> Result<component::StartResult, ComponentError> {
    self.started.lock().unwrap().push(req);
    Ok(component::StartResult { endpoint: json!({}) })
  }
  fn stop(&self, _: component::Stop) -> Result<component::StopResult, ComponentError> {
    Ok(component::StopResult::default())
  }
  fn send(&self, req: component::Send) -> Result<component::SendResult, ComponentError> {
    self.sent.lock().unwrap().push(req);
    if let Some(message) = self.send_fails.lock().unwrap().clone() {
      return Err(ComponentError::transport_failed(message));
    }
    let mut response = component::Part::new();
    response.insert("verdict".to_string(), slot(self.verdict.lock().unwrap().clone()));
    Ok(component::SendResult {
      reply: Some(component::Parts::from([("response".to_string(), response)])),
      output: self.output.lock().unwrap().clone(),
    })
  }
  fn poll_inbound(&self, _: component::PollInbound) -> Result<component::PollInboundResult, ComponentError> {
    Ok(component::PollInboundResult { inbound: None })
  }
  fn reply(&self, _: component::Reply) -> Result<component::ReplyResult, ComponentError> {
    Ok(component::ReplyResult {})
  }
  fn dispose(&self, _: component::Dispose) -> Result<component::DisposeResult, ComponentError> {
    Ok(component::DisposeResult {})
  }
}

impl MatcherComponent for StubBridge {
  /// `verdict`, as the bridge reads one: `ok`, or an error with each mismatch located `at`.
  fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
    assert_eq!(req.action, "pact-plugin-protobuf:verdict");
    let results = req
      .values
      .iter()
      .map(|value| {
        let verdict = &value["content"];
        if verdict["ok"] == json!(true) {
          json!({ "status": "ok" })
        } else {
          json!({ "status": "error", "message": "the plugin failed it", "mismatches": verdict["mismatches"] })
        }
      })
      .collect();
    Ok(ApplyResult { results })
  }
}

struct StubLoader {
  bridge: Arc<StubBridge>,
}

impl ComponentLoader for StubLoader {
  fn name(&self) -> &str {
    "stub"
  }
  fn sources(&self) -> &[&str] {
    &["stub"]
  }
  fn load(&self, _: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    Ok(Loaded {
      hello: json!({
        "component-protocol-version": 1,
        "component": { "name": "pact-plugin-protobuf", "version": "0.8.1" },
        "interfaces": ["matcher", "transport"],
        "contributes": {
          "actions": [ { "name": "pact-plugin-protobuf:verdict" } ],
          "transports": [ { "kind": "grpc", "roles": ["drive"],
                            "exchange-parts": { "initiating": "request", "answering": "response" } } ]
        },
        "capabilities": { "pact-plugin": {
          "name": "protobuf", "version": "0.8.1", "interface-version": 1,
          "catalogue": [ { "type": "transport", "key": "grpc", "kind": "grpc",
                           "action": "pact-plugin-protobuf:verdict", "values": {} } ]
        } }
      }),
      content: None,
      transport: Some(self.bridge.clone()),
      matcher: Some(self.bridge.clone()),
      hook: None,
      fetched: None,
    })
  }
}

fn engine(bridge: &Arc<StubBridge>) -> Engine {
  let mut engine = Engine::with_components(HashMap::new(), None);
  engine.register_background(Arc::new(pact_janus_kernel::protocol::Threads));
  engine.register_component_loader(Arc::new(StubLoader {
    bridge: bridge.clone(),
  }));
  send(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" }, "capabilities": {} }),
  );
  engine
}

/// pact-plugins' area calculator pact, cut down: one gRPC interaction, with a provider state.
fn grpc_pact() -> Value {
  json!({
    "consumer": { "name": "grpc-consumer" }, "provider": { "name": "area-calculator-provider" },
    "interactions": [ {
      "type": "Synchronous/Messages", "description": "calculate rectangle area request",
      "transport": "grpc",
      "providerStates": [ { "name": "a calculator", "params": { "units": "cm" } } ],
      "pluginConfiguration": { "protobuf": { "descriptorKey": "d1", "service": ".area_calculator.Calculator/calculateOne" } },
      "request": { "contents": { "content": "EgoNAABAQBUAAIBA", "contentType": "application/protobuf;message=.area_calculator.ShapeMessage", "encoded": "base64" } },
      "response": [ { "contents": { "content": "CgQAAEBB", "contentType": "application/protobuf;message=.area_calculator.AreaResponse", "encoded": "base64" } } ]
    } ],
    "metadata": {
      "pactSpecification": { "version": "4.0" },
      "plugins": [ { "name": "protobuf", "version": "0.8.1", "configuration": { "d1": { "protoFile": "syntax = \"proto3\";" } } } ]
    }
  })
}

/// Runs a verification of the gRPC pact with these transport bindings, and answers its summary and
/// interaction results.
fn verify(engine: &mut Engine, transports: Value) -> (Value, Vec<Value>) {
  let (summary, events) = verify_with(engine, transports, None);
  let results = events
    .into_iter()
    .filter(|event| event["kind"] == "verification/interaction-result")
    .map(|event| event["payload"].clone())
    .collect();
  (summary, results)
}

/// Runs it with these hooks, its report and its executed plans, and answers its summary and every event.
fn verify_with(engine: &mut Engine, transports: Value, hooks: Option<Value>) -> (Value, Vec<Value>) {
  let mut target = json!({
    "transports": transports,
    "components": [ { "name": "pact-plugin-protobuf", "source": { "kind": "stub" } } ],
  });
  if let Some(hooks) = hooks {
    target["hooks"] = hooks;
  }
  let started = send(
    engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [grpc_pact()] }, "target": target,
            "options": { "report": true, "executed-plan": "always" } }),
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("{started}"))
    .to_string();
  let mut events = Vec::new();
  for _ in 0..100 {
    let polled = send(
      engine,
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
    );
    for event in polled["ok"]["events"].as_array().unwrap() {
      events.push(event.clone());
      if event["last"] == json!(true) {
        return (event["payload"].clone(), events);
      }
    }
  }
  panic!("the run does not finish");
}

/// The provider's binding. This engine has no HTTP transport, so it is optional, and held: its options
/// are still where a plugin transport with no binding of its own is reached.
fn provider() -> Value {
  json!({ "transport": "http", "optional": true,
          "options": { "base-url": "http://127.0.0.1:8222", "headers": { "x-trace": "1" } } })
}

#[test]
fn an_interaction_over_a_plugin_transport_is_prepared_and_sent_once_at_the_provider() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.verdict.lock().unwrap() = json!({ "ok": true, "mismatches": [], "errors": [], "output": [] });
  let mut engine = engine(&bridge);
  let (summary, results) = verify(&mut engine, json!([provider()]));
  assert_eq!(summary["status"], "verified", "{summary}");
  assert_eq!(results.len(), 1);

  // With no binding of its own, started with the provider's options, as today's verifier reaches it.
  let started = bridge.started.lock().unwrap();
  assert_eq!(started.len(), 1);
  assert_eq!(started[0].kind, "grpc");
  assert_eq!(started[0].role, "drive");
  assert_eq!(started[0].options, Some(provider()["options"].clone()));

  // It is prepared from the pact holding the interaction alone, its key, and the provider-state values.
  let prepared = bridge.prepared.lock().unwrap();
  assert_eq!(prepared.len(), 1);
  // One send carries what was prepared, and what it was prepared from.
  let sent = bridge.sent.lock().unwrap();
  assert_eq!(sent.len(), 1);
  assert_eq!(sent[0].prepared_from.as_ref(), Some(&prepared[0]));
  assert_eq!(
    sent[0].parts["request"].keys().collect::<Vec<_>>(),
    ["metadata"],
    "the request is the prepared one, and the pact is not in it"
  );
  let request = &prepared[0]["request"];
  let pact = &request["pact"].content;
  let key = request["key"].content.as_str().expect("a key");
  assert_eq!(pact["interactions"].as_array().map(Vec::len), Some(1));
  assert_eq!(pact["interactions"][0]["key"], key);
  assert_eq!(
    pact["metadata"]["plugins"][0]["configuration"]["d1"]["protoFile"],
    "syntax = \"proto3\";"
  );
  assert_eq!(request["provider-state"].content, json!({ "units": "cm" }));
}

#[test]
fn the_plugins_verdict_fails_the_interaction_with_each_mismatch_it_found() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.verdict.lock().unwrap() = json!({
    "ok": false,
    "mismatches": [
      { "message": "Expected message 'AreaResponse' but was missing or empty", "at": "$" },
      { "message": "Expected 12.0 but got 0.0", "at": "$.value[0]" }
    ],
    "errors": [], "output": []
  });
  let mut engine = engine(&bridge);
  let (summary, results) = verify(&mut engine, json!([provider()]));
  assert_eq!(summary["status"], "failed", "{summary}");
  let mismatches = results[0]["mismatches"].as_array().expect("mismatches");
  assert_eq!(mismatches.len(), 2, "{}", results[0]);
  assert_eq!(mismatches[0]["path"], "$.response.verdict");
  assert_eq!(mismatches[0]["at"], "$");
  assert_eq!(mismatches[1]["at"], "$.value[0]");
}

#[test]
fn an_optional_binding_of_the_plugin_transports_kind_says_where_it_is_reached() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.verdict.lock().unwrap() = json!({ "ok": true });
  let mut engine = engine(&bridge);
  let grpc =
    json!({ "transport": "grpc", "optional": true, "options": { "base-url": "http://127.0.0.1:5555" } });
  let (summary, _) = verify(&mut engine, json!([provider(), grpc]));
  assert_eq!(summary["status"], "verified", "{summary}");
  let started = bridge.started.lock().unwrap();
  assert_eq!(started.len(), 1);
  assert_eq!(
    started[0].options,
    Some(json!({ "base-url": "http://127.0.0.1:5555" }))
  );
}

#[test]
fn an_optional_binding_no_component_provides_is_no_error_and_a_required_one_is() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.verdict.lock().unwrap() = json!({ "ok": true });
  let mut engine = engine(&bridge);
  let kafka = |optional: bool| json!({ "transport": "kafka", "optional": optional });
  let (summary, _) = verify(&mut engine, json!([provider(), kafka(true)]));
  assert_eq!(summary["status"], "verified", "{summary}");

  let refused = send(
    &mut engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [grpc_pact()] },
            "target": { "transports": [provider(), kafka(false)],
                        "components": [ { "name": "pact-plugin-protobuf", "source": { "kind": "stub" } } ] } }),
  );
  assert_eq!(refused["error"]["code"], "component-unavailable", "{refused}");
  assert_eq!(refused["error"]["details"]["component"], "transport/kafka");
}

/// A `before-request` hook whose script is `source`, declaring these changes.
fn filter(changes: Value, source: &str) -> Value {
  json!({ "version": 1, "hooks": { "before-request": [
    { "name": "filter", "changes": changes, "run": { "kind": "script", "source": source } }
  ] } })
}

/// Adds a token to the metadata, as a gRPC provider's request filter does.
const ADD_TOKEN: &str = r#"function hook(context) {
  const metadata = context.parts.request.metadata.content;
  return { changes: { "parts.request.metadata": { content: { ...metadata, authorization: "Bearer tok-1" } } } };
}"#;

#[test]
fn a_request_filter_changes_the_prepared_request_and_not_what_it_is_compared_with() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.verdict.lock().unwrap() = json!({ "ok": true });
  let mut engine = engine(&bridge);
  let hooks = filter(json!(["parts.request.metadata"]), ADD_TOKEN);
  let (summary, _) = verify_with(&mut engine, json!([provider()]), Some(hooks));
  assert_eq!(summary["status"], "verified", "{summary}");
  let sent = bridge.sent.lock().unwrap();
  assert_eq!(
    sent[0].parts["request"]["metadata"].content,
    json!({ "request-path": "/Calculator/one", "authorization": "Bearer tok-1" })
  );
  drop(sent);

  // A hook that writes a pact into the request changes nothing the exchange is compared with.
  let rewrite = r#"function hook() { return { changes: { "parts.request.pact": { content: {} } } }; }"#;
  let hooks = filter(json!(["parts.request.pact"]), rewrite);
  let (summary, _) = verify_with(&mut engine, json!([provider()]), Some(hooks));
  assert_eq!(summary["status"], "verified", "{summary}");
  let (prepared, sent) = (bridge.prepared.lock().unwrap(), bridge.sent.lock().unwrap());
  let from = sent[1].prepared_from.as_ref().expect("what it was prepared from");
  assert_eq!(from, &prepared[1]);
  assert_eq!(
    from["request"]["pact"].content["interactions"]
      .as_array()
      .map(Vec::len),
    Some(1)
  );
}

#[test]
fn what_the_plugin_says_is_on_the_result_and_in_the_report_without_its_colours() {
  let bridge = Arc::new(StubBridge::default());
  let mut engine = engine(&bridge);
  *bridge.output.lock().unwrap() = vec![
    String::new(),
    "  Given a \u{1b}[1mCalculator\u{1b}[0m request\n      with an input message".to_string(),
    "      will return a message [\u{1b}[32mOK\u{1b}[0m]".to_string(),
  ];
  for (ok, tag) in [(true, "ok    "), (false, "FAILED")] {
    *bridge.verdict.lock().unwrap() = json!({ "ok": ok, "mismatches": [{ "message": "it was empty" }] });
    let (_, events) = verify_with(&mut engine, json!([provider()]), None);
    let payload = |kind: &str| {
      let found = events.iter().find(|event| event["kind"] == kind);
      found.unwrap_or_else(|| panic!("no {kind}: {events:?}"))["payload"].clone()
    };
    assert_eq!(
      payload("verification/interaction-result")["output"],
      json!([
        "",
        "  Given a Calculator request",
        "      with an input message",
        "      will return a message [OK]"
      ])
    );
    let report: String = events
      .iter()
      .filter(|event| event["kind"] == "verification/report")
      .map(|event| format!("{}\n", event["payload"]["text"].as_str().unwrap_or_default()))
      .collect();
    let expected = format!(
      "  {tag}  calculate rectangle area request\n          given a calculator\n          \
       Given a Calculator request\n              with an input message\n              \
       will return a message [OK]\n"
    );
    assert!(report.contains(&expected), "{report}");
  }
}

/// ADR 0114 decision 6: the embedding has no `grpc`, so the kind's credentials are only the declared
/// component's to say.
#[test]
fn a_credential_a_filter_adds_is_repeated_nowhere() {
  let bridge = Arc::new(StubBridge::default());
  let mut engine = engine(&bridge);
  *bridge.verdict.lock().unwrap() = json!({
    "ok": false, "errors": [],
    "mismatches": [ { "message": "'Bearer tok-1' is not valid", "at": "metadata" } ],
  });
  // Coloured in the middle, so scrubbing it first would not find it.
  *bridge.output.lock().unwrap() = vec!["sent Bearer \u{1b}[1mtok-1".to_string()];
  let hooks = filter(json!(["parts.request.metadata"]), ADD_TOKEN);
  let (_, events) = verify_with(&mut engine, json!([provider()]), Some(hooks.clone()));
  let result = events
    .iter()
    .find(|event| event["kind"] == "verification/interaction-result")
    .expect("a result");
  assert_eq!(
    result["payload"]["mismatches"][0]["message"],
    "'[redacted]' is not valid"
  );
  assert_eq!(result["payload"]["output"], json!(["sent [redacted]"]));
  assert!(
    events
      .iter()
      .any(|event| event["kind"] == "verification/executed-plan"),
    "the executed plan is checked too: {events:?}"
  );
  let everything = serde_json::to_string(&events).unwrap();
  assert!(!everything.contains("tok-1"), "{everything}");

  *bridge.send_fails.lock().unwrap() = Some("the provider refused 'Bearer tok-1'".to_string());
  let (summary, events) = verify_with(&mut engine, json!([provider()]), Some(hooks));
  assert_eq!(summary["status"], "failed", "{summary}");
  let everything = serde_json::to_string(&events).unwrap();
  assert!(
    everything.contains("the provider refused '[redacted]'"),
    "{everything}"
  );
  assert!(!everything.contains("tok-1"), "{everything}");
}

#[test]
fn a_request_that_cannot_be_prepared_fails_the_interaction_before_any_hook_or_send() {
  let bridge = Arc::new(StubBridge::default());
  *bridge.prepare_fails.lock().unwrap() = Some("no such message".to_string());
  let mut engine = engine(&bridge);
  let hooks = filter(json!(["parts.request.metadata"]), ADD_TOKEN);
  let (summary, events) = verify_with(&mut engine, json!([provider()]), Some(hooks));
  assert_eq!(summary["status"], "failed", "{summary}");
  let result = events
    .iter()
    .find(|event| event["kind"] == "verification/interaction-result")
    .expect("a result");
  let error = &result["payload"]["error"];
  assert_eq!(error["code"], "component-failed", "{result}");
  assert_eq!(error["details"]["component"], "transport/grpc", "{result}");
  assert!(error.to_string().contains("no such message"), "{result}");
  assert!(
    !events.iter().any(|event| event["kind"] == "verification/hook"),
    "{events:?}"
  );
  assert!(bridge.sent.lock().unwrap().is_empty());
}
