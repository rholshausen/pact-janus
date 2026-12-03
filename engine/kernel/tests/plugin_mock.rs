//! Staged plan S5.2f3 (ADR 0117): a consumer session whose mock is a pact plugin's own. Its transport kind
//! `hosts` it, so it is started with every variant armed for it, it matches and answers what arrives, and
//! what it found as it stops is the result of each variant it served.
//!
//! The bridge is a stub that answers as `janus-plugin-bridge` does, and whose mock finds what the test says
//! it did. `plugin-bridge/` serves the real plugins' mocks, and the TypeScript SDK's plugin tests run the
//! whole path.

use pact_janus_kernel::component::{
  self, Apply, ApplyResult, ComponentDeclaration, ComponentError, ComponentLoader, Loaded, MatcherComponent,
  SlotValue, TransportComponent,
};
use pact_janus_kernel::protocol::Engine;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

fn ok(engine: &mut Engine, op: &str, body: Value) -> Value {
  let answer = send(engine, op, body);
  assert!(answer.get("ok").is_some(), "{op}: {answer}");
  answer["ok"].clone()
}

/// How the stub's mock answers being stopped.
enum Found {
  Verdict(Value),
  Nothing,
  Fails,
}

struct Stub {
  started: Mutex<Vec<component::Start>>,
  stopped: Mutex<Vec<String>>,
  found: Mutex<Found>,
}

impl Stub {
  fn new(found: Found) -> Arc<Stub> {
    Arc::new(Stub {
      started: Mutex::default(),
      stopped: Mutex::default(),
      found: Mutex::new(found),
    })
  }

  fn stops(&self) -> usize {
    self.stopped.lock().unwrap().len()
  }
}

struct Bridge(Arc<Stub>);

impl TransportComponent for Bridge {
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
  fn hosts(&self, kind: &str) -> bool {
    kind == "grpc"
  }
  fn start(&self, req: component::Start) -> Result<component::StartResult, ComponentError> {
    self.0.started.lock().unwrap().push(req);
    Ok(component::StartResult {
      endpoint: json!({ "host": "127.0.0.1", "port": 4711 }),
    })
  }
  fn stop(&self, req: component::Stop) -> Result<component::StopResult, ComponentError> {
    self.0.stopped.lock().unwrap().push(req.instance);
    match &*self.0.found.lock().unwrap() {
      Found::Fails => Err(ComponentError::transport_failed("the plugin went away")),
      Found::Nothing => Ok(component::StopResult::default()),
      Found::Verdict(verdict) => {
        let verdict = SlotValue {
          content: verdict.clone(),
          encoded: None,
          content_type: None,
        };
        let response = component::Part::from([("verdict".to_string(), verdict)]);
        Ok(component::StopResult {
          reply: Some(component::Parts::from([("response".to_string(), response)])),
        })
      }
    }
  }
  fn send(&self, _: component::Send) -> Result<component::SendResult, ComponentError> {
    unreachable!("a mock sends nothing")
  }
  fn poll_inbound(&self, _: component::PollInbound) -> Result<component::PollInboundResult, ComponentError> {
    unreachable!("a mock its transport hosts is never polled")
  }
  fn reply(&self, _: component::Reply) -> Result<component::ReplyResult, ComponentError> {
    unreachable!("a mock its transport hosts answers its own callers")
  }
  fn dispose(&self, _: component::Dispose) -> Result<component::DisposeResult, ComponentError> {
    unreachable!("a mock its transport hosts answers its own callers")
  }
}

impl MatcherComponent for Bridge {
  fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
    let value = &req.values[0]["content"];
    let result = match req.action.as_str() {
      "pact-plugin-protobuf:configure-contents" => {
        let contents: Vec<Value> = ["request", "response"]
          .iter()
          .filter_map(|part| {
            let text = value[*part].as_str()?;
            let mut contents = json!({
              "part": part,
              "contents": { "content": base64(text), "encoded": "base64",
                            "content-type": "application/protobuf", "hint": "binary" },
              "plugin-configuration": { "interaction": { "service": "Calculator/one" }, "pact": {} }
            });
            if let Some(metadata) = value.get("metadata").filter(|_| *part == "request") {
              contents["metadata"] = metadata.clone();
            }
            Some(contents)
          })
          .collect();
        let descriptors =
          json!({ "interaction": {}, "pact": { "d1": { "descriptors": "a-descriptor-set" } } });
        json!({ "status": "value", "value": { "value": {
          "contents": contents, "plugin-configuration": descriptors } } })
      }
      "pact-plugin-protobuf:verdict" if value["ok"] == json!(true) => json!({ "status": "ok" }),
      "pact-plugin-protobuf:verdict" => {
        let mut mismatches = value["mismatches"].as_array().cloned().unwrap_or_default();
        mismatches.extend(
          value["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|error| json!({ "message": error })),
        );
        json!({ "status": "error", "message": "the plugin failed it", "mismatches": mismatches })
      }
      other => panic!("{other} is not this stub's"),
    };
    Ok(ApplyResult {
      results: vec![result],
    })
  }
}

fn base64(text: &str) -> String {
  use base64::Engine as _;
  base64::engine::general_purpose::STANDARD.encode(text)
}

struct Loader(Arc<Stub>);

impl ComponentLoader for Loader {
  fn name(&self) -> &str {
    "stub"
  }
  fn sources(&self) -> &[&str] {
    &["stub"]
  }
  fn load(&self, _: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    let bridge = Arc::new(Bridge(self.0.clone()));
    let types = json!(["application/grpc", "application/protobuf"]);
    Ok(Loaded {
      hello: json!({
        "component-protocol-version": 1,
        "component": { "name": "pact-plugin-protobuf", "version": "0.8.1" },
        "interfaces": ["matcher", "transport"],
        "contributes": {
          "actions": [ { "name": "pact-plugin-protobuf:compare-contents" },
                       { "name": "pact-plugin-protobuf:configure-contents" },
                       { "name": "pact-plugin-protobuf:verdict" } ],
          "transports": [ { "kind": "grpc", "roles": ["drive", "serve"], "prepares": true, "hosts": true,
                            "exchange-parts": { "initiating": "request", "answering": "response" } } ]
        },
        "capabilities": { "pact-plugin": {
          "name": "protobuf", "version": "0.8.1", "interface-version": 1,
          "catalogue": [
            { "type": "content-matcher", "key": "protobuf", "content-types": types, "values": {},
              "action": "pact-plugin-protobuf:compare-contents",
              "configure": "pact-plugin-protobuf:configure-contents" },
            { "type": "transport", "key": "grpc", "kind": "grpc", "values": {},
              "action": "pact-plugin-protobuf:verdict" }
          ]
        } }
      }),
      content: None,
      transport: Some(bridge.clone()),
      matcher: Some(bridge),
      hook: None,
      fetched: None,
    })
  }
}

/// An engine that can run nothing in the background: a mock its transport hosts needs nothing to drive it.
fn engine(stub: &Arc<Stub>) -> Engine {
  let mut engine = Engine::with_components(HashMap::new(), None);
  engine.register_component_loader(Arc::new(Loader(stub.clone())));
  ok(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" },
            "capabilities": { "test-verdicts": {} } }),
  );
  engine
}

fn session(engine: &mut Engine) -> Value {
  let config = json!({ "consumer": { "name": "web" }, "provider": { "name": "calculator" },
                       "plugin-bridge": { "source": { "kind": "stub" } } });
  ok(engine, "consumer-session/create", json!({ "config": config }))["session"].clone()
}

fn steps(description: &str, metadata: Value) -> Vec<Value> {
  let definition = json!({ "request": format!("{description}?"), "response": format!("{description}!"),
                           "metadata": metadata });
  vec![
    json!({ "call": "new_sync_message_interaction", "description": description }),
    json!({ "call": "using_plugin", "plugin": "protobuf", "version": "0.8.1" }),
    json!({ "call": "interaction_contents", "part": "request", "content_type": "application/grpc",
            "contents": definition.to_string() }),
    json!({ "call": "create_mock_server_for_transport", "transport": "grpc" }),
  ]
}

fn add(engine: &mut Engine, session: &Value, steps: Vec<Value>) -> Value {
  send(
    engine,
    "consumer-session/add-pact-interaction",
    json!({ "session": session, "pact": { "steps": steps } }),
  )
}

/// Add a call and arm its one variant: its handle, and what `serve-variant` answered.
fn armed(engine: &mut Engine, session: &Value, steps: Vec<Value>) -> (Value, Value) {
  let added = add(engine, session, steps);
  let handle = added["ok"]["handle"].clone();
  assert!(handle.is_string(), "{added}");
  ok(
    engine,
    "consumer-session/variants",
    json!({ "session": session, "handle": handle }),
  );
  let served = ok(engine, "consumer-session/serve-variant", base(session, &handle));
  (handle, served)
}

fn base(session: &Value, handle: &Value) -> Value {
  json!({ "session": session, "handle": handle, "variant": "base" })
}

fn start(engine: &mut Engine, session: &Value) -> Value {
  send(
    engine,
    "consumer-session/start-transport",
    json!({ "session": session, "transport": "grpc", "options": { "host": "127.0.0.1" } }),
  )
}

fn report(engine: &mut Engine, session: &Value, handle: &Value) -> Value {
  let mut body = base(session, handle);
  body["status"] = json!("passed");
  ok(engine, "consumer-session/report-variant", body)["result"].clone()
}

fn finalise(engine: &mut Engine, session: &Value) -> Value {
  ok(engine, "consumer-session/finalise", json!({ "session": session }))
}

fn verdict(ok: bool, mismatches: Value, errors: Value) -> Found {
  Found::Verdict(json!({ "ok": ok, "mismatches": mismatches, "errors": errors }))
}

/// Decisions 2, 3, 6, 7 and 10: the mock is started once with both calls, each the exchange a verifier
/// drives, and judged once, by the first report. The contract records that exchange.
#[test]
fn a_mock_is_started_with_every_armed_variant_and_judged_once() {
  let stub = Stub::new(verdict(true, json!([]), json!([])));
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let (one, served) = armed(&mut engine, &session, steps("one", json!({})));
  let (two, _) = armed(&mut engine, &session, steps("two", json!({})));
  // The test is given the message it configured.
  assert_eq!(
    served["parts"]["request"]["body"]["content"],
    json!(base64("one?"))
  );
  assert_eq!(
    served["parts"]["message"]["body"]["content"],
    json!(base64("one!"))
  );

  let started = start(&mut engine, &session);
  assert_eq!(started["ok"]["endpoint"]["port"], 4711, "{started}");
  {
    let starts = stub.started.lock().unwrap();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].role, "serve");
    assert_eq!(starts[0].options, Some(json!({ "host": "127.0.0.1" })));
    let described: Vec<&Value> = starts[0]
      .exchanges
      .iter()
      .map(|exchange| {
        assert_eq!(
          exchange.keys().collect::<Vec<_>>(),
          ["request"],
          "only what is sent"
        );
        let request = &exchange["request"];
        let pact = &request["pact"].content;
        assert_eq!(pact["consumer"]["name"], "web");
        assert_eq!(pact["provider"]["name"], "calculator");
        assert_eq!(pact["interactions"][0]["transport"], "grpc");
        assert_eq!(pact["interactions"][0]["key"], request["key"].content);
        assert_eq!(
          pact["metadata"]["plugins"][0]["configuration"]["d1"]["descriptors"],
          "a-descriptor-set"
        );
        &pact["interactions"][0]["description"]
      })
      .collect();
    assert_eq!(described, [&json!("one"), &json!("two")]);
  }

  assert_eq!(stub.stops(), 0);
  assert_eq!(report(&mut engine, &session, &one)["status"], "verified");
  assert_eq!(stub.stops(), 1);
  assert_eq!(report(&mut engine, &session, &two)["status"], "verified");
  let finalised = finalise(&mut engine, &session);
  assert_eq!(stub.stops(), 1, "it is judged once");

  let interactions = finalised["contract"]["interactions"].as_array().unwrap();
  assert_eq!(interactions.len(), 2, "{finalised}");
  for interaction in interactions {
    assert_eq!(
      interaction["transport"],
      json!({ "kind": "grpc", "mode": "passive" })
    );
    assert_eq!(
      interaction["parts"]["response"]["verdict"]["shape"],
      "pact-plugin-protobuf:verdict"
    );
    assert_eq!(interaction["plugins"][0]["name"], "protobuf");
  }
}

/// Decision 3: what the mock found is about everything it served, as today it is the whole test's.
#[test]
fn what_a_mock_found_fails_every_variant_it_served() {
  let missing = "Did not receive any requests for path '/Calculator/two'";
  let stub = Stub::new(verdict(
    false,
    json!([{ "message": "Expected 3 but got 4", "at": "$.length" }]),
    json!([missing]),
  ));
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let (one, _) = armed(&mut engine, &session, steps("one", json!({})));
  let (two, _) = armed(&mut engine, &session, steps("two", json!({})));
  start(&mut engine, &session);
  for handle in [&one, &two] {
    let result = report(&mut engine, &session, handle);
    assert_eq!(result["status"], "failed", "{result}");
    assert_eq!(result["mismatches"][0]["at"], "$.length", "{result}");
    assert_eq!(result["mismatches"][0]["message"], "Expected 3 but got 4");
    assert_eq!(result["mismatches"][1]["message"], missing);
  }
  assert_eq!(finalise(&mut engine, &session).get("contract"), None);
}

/// Decision 4: a mock that cannot say what it found verified nothing.
#[test]
fn a_mock_that_cannot_be_judged_verifies_nothing() {
  for (found, why) in [
    (Found::Fails, "the plugin went away"),
    (Found::Nothing, "it stopped without saying"),
  ] {
    let stub = Stub::new(found);
    let mut engine = engine(&stub);
    let session = session(&mut engine);
    let (handle, _) = armed(&mut engine, &session, steps("one", json!({})));
    start(&mut engine, &session);
    let result = report(&mut engine, &session, &handle);
    assert_eq!(result["status"], "failed", "{result}");
    let message = result["mismatches"][0]["message"].as_str().unwrap();
    assert!(message.contains(why), "{message}");
    assert_eq!(finalise(&mut engine, &session).get("contract"), None);
  }
}

/// Decision 2: the mock takes nothing once it runs, and a report that ends it lets the next one start.
/// Decision 3: `finalise` stops one that no report did.
#[test]
fn a_mock_serves_only_what_was_armed_before_it_started() {
  let stub = Stub::new(verdict(true, json!([]), json!([])));
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let (one, _) = armed(&mut engine, &session, steps("one", json!({})));
  armed(&mut engine, &session, steps("two", json!({})));
  ok(
    &mut engine,
    "consumer-session/start-transport",
    json!({ "session": session, "transport": "grpc" }),
  );
  let refused = send(
    &mut engine,
    "consumer-session/serve-variant",
    base(&session, &one),
  );
  assert_eq!(refused["error"]["code"], "operation-unsupported", "{refused}");
  let message = refused["error"]["message"].as_str().unwrap();
  assert!(message.contains("before start-transport"), "{message}");

  report(&mut engine, &session, &one);
  // Nothing it served is armed any longer, reported or not, so another would have nothing to serve.
  let nothing = start(&mut engine, &session);
  assert_eq!(nothing["error"]["code"], "operation-unsupported", "{nothing}");
  let message = nothing["error"]["message"].as_str().unwrap();
  assert!(message.contains("serve-variant"), "{message}");

  ok(
    &mut engine,
    "consumer-session/serve-variant",
    base(&session, &one),
  );
  let again = start(&mut engine, &session);
  assert!(again.get("ok").is_some(), "{again}");
  assert_eq!(stub.stops(), 1);
  finalise(&mut engine, &session);
  assert_eq!(stub.stops(), 2);
}

/// Decision 9: the engine never sees a hosted mock's callers, so a credential one sent is known only by
/// the mismatch that quotes it. The expected one is in the pact the mock was given.
#[test]
fn a_credential_the_plugin_repeats_is_not_reported() {
  let stub = Stub::new(verdict(
    false,
    json!([
      { "message": "Expected 'Bearer expected' but got 'Bearer s3cret'", "at": "Authorization",
        "expected": "Bearer expected", "actual": "Bearer s3cret" },
      { "message": "Expected 3 but got 4", "at": "$.length", "expected": "3", "actual": "4" }
    ]),
    json!(["the call with 'Bearer expected' and 'Bearer s3cret' was refused"]),
  ));
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let metadata = json!({ "authorization": "Bearer expected" });
  let (handle, _) = armed(&mut engine, &session, steps("one", metadata));
  start(&mut engine, &session);
  let result = report(&mut engine, &session, &handle);
  let text = result.to_string();
  assert!(
    !text.contains("s3cret") && !text.contains("Bearer expected"),
    "{text}"
  );
  assert_eq!(result["mismatches"].as_array().unwrap().len(), 3, "{result}");
  assert!(
    text.contains("Expected 3 but got 4"),
    "another mismatch is whole: {text}"
  );
}

/// The expected credential is known from the pact, whatever the plugin says about it.
#[test]
fn a_credential_in_the_mocks_pact_is_not_reported() {
  let error = "no call had 'Bearer expected'";
  let stub = Stub::new(verdict(false, json!([]), json!([error])));
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let metadata = json!({ "authorization": "Bearer expected" });
  let (handle, _) = armed(&mut engine, &session, steps("one", metadata));
  start(&mut engine, &session);
  let result = report(&mut engine, &session, &handle);
  assert_eq!(
    result["mismatches"][0]["message"], "no call had '[redacted]'",
    "{result}"
  );
}

/// Decision 6: a transport none of the interaction's plugins provides is refused by name.
#[test]
fn a_transport_no_plugin_provides_is_refused() {
  let stub = Stub::new(Found::Nothing);
  let mut engine = engine(&stub);
  let session = session(&mut engine);
  let mut kafka = steps("one", json!({}));
  kafka[3]["transport"] = json!("kafka");
  let refused = add(&mut engine, &session, kafka);
  assert_eq!(refused["error"]["code"], "interaction-invalid", "{refused}");
  let problem = &refused["error"]["details"]["problems"][0];
  assert_eq!(problem["pointer"], "/pact/steps/3");
  let message = problem["message"].as_str().unwrap();
  assert!(message.contains("'kafka'"), "{message}");
}
