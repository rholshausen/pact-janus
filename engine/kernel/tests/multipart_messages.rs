//! ADR 0133: a message whose body is multipart, recorded with one boundary and produced with another,
//! as the Drift team's bundle contract was (Documentation/feedback/drift-pact-8291.md, item 11). The
//! boundary frames the octets it labels, so a produced message is split at its own; one with no label
//! is split at the recorded boundary, and a failure says which boundary that was and which the body has.

use pact_janus_kernel::protocol::Engine;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::sync::Arc;

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "r", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

fn ok<'a>(response: &'a Value, op: &str) -> &'a Value {
  response
    .get("ok")
    .unwrap_or_else(|| panic!("{op} failed: {response}"))
}

/// An engine with the built-in components a multipart message needs, registered as every embedding
/// registers them.
fn engine() -> Engine {
  let mut engine = Engine::new();
  for component in [
    pact_janus_component_http::component(),
    pact_janus_component_json::component(),
    pact_janus_component_text::component(),
    pact_janus_component_multipart::component(),
  ] {
    engine.register_component(component).unwrap();
  }
  engine.register_background(Arc::new(pact_janus_kernel::protocol::Threads));
  ok(
    &send(
      &mut engine,
      "engine/hello",
      json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" },
              "capabilities": { "test-verdicts": {} } }),
    ),
    "engine/hello",
  );
  engine
}

const RECORDED: &str = "multipart/form-data; boundary=RECORDED";

/// The contract a consumer's test of a bundle message records: one `testcase` part, its file name and
/// a marker in its body pinned, declared with the boundary the consumer's parser expects, and, when
/// `pinned`, that type pinned on the message's `contentType` too (ADR 0133 decision 3).
fn contract(engine: &mut Engine, pinned: bool) -> Value {
  let metadata = if pinned {
    json!({ "contentType": { "shape": "equality", "example": RECORDED } })
  } else {
    json!({})
  };
  let created = send(
    engine,
    "consumer-session/create",
    json!({ "config": { "consumer": { "name": "reader" }, "provider": { "name": "bundler" } } }),
  );
  let session = ok(&created, "create")["session"].clone();
  let added = send(
    engine,
    "consumer-session/add-interaction",
    json!({ "session": session, "interaction": {
      "description": "a bundle",
      "transport": { "kind": "message", "mode": "emissive" },
      "content-types": { "message": { "body": RECORDED } },
      "parts": { "message": {
        "metadata": { "shape": "object", "members": metadata },
        "body": { "shape": "object", "members": {
          "testcase": { "shape": "array", "entries": [{ "shape": "object", "members": {
            "filename": { "shape": "equality", "example": "cases.yaml" },
            "body": { "shape": "regex", "pattern": "marker: v1", "example": "marker: v1" } } }] } } } } } } }),
  );
  let handle = ok(&added, "add-interaction")["handle"].clone();
  ok(
    &send(
      engine,
      "consumer-session/variants",
      json!({ "session": session, "handle": handle }),
    ),
    "variants",
  );
  for op in [
    "consumer-session/serve-variant",
    "consumer-session/report-variant",
  ] {
    let body = json!({ "session": session, "handle": handle, "variant": "base", "status": "passed" });
    ok(&send(engine, op, body), op);
  }
  let finalised = send(engine, "consumer-session/finalise", json!({ "session": session }));
  ok(&finalised, "finalise")["contract"].clone()
}

/// The `interaction-result` of verifying `contract` against a producer whose body is split at
/// `boundary`, labelled `label` when it is one.
fn verified(engine: &mut Engine, contract: &Value, boundary: &str, label: Option<&str>) -> Value {
  let events = run(engine, contract, boundary, label, "testcase");
  events
    .into_iter()
    .find(|event| event["kind"] == json!("verification/interaction-result"))
    .map(|event| event["payload"].clone())
    .expect("an interaction result")
}

/// Every event of verifying `contract`, with its report, against a producer whose one part is named
/// `part`, its body split at `boundary` and labelled `label` when it is one.
fn run(engine: &mut Engine, contract: &Value, boundary: &str, label: Option<&str>, part: &str) -> Vec<Value> {
  let label = label.map_or_else(String::new, |label| format!(", 'content-type': '{label}'"));
  let source = format!(
    "function hook(ctx) {{ \
       const body = '--{boundary}\\r\\nContent-Disposition: form-data; name=\"{part}\"; filename=\"cases.yaml\"\\r\\n\
Content-Type: text/plain\\r\\n\\r\\nmarker: v1\\r\\n--{boundary}--\\r\\n'; \
       return {{ outcome: 'ok', changes: {{ parts: {{ message: {{ \
         metadata: {{ content: {{}} }}, body: {{ content: body, encoded: 'text'{label} }} }} }} }} }}; \
     }}"
  );
  let hooks = json!({ "version": 1, "hooks": { "produce-message": [{
    "name": "in-test", "changes": ["parts"], "run": { "kind": "script", "source": source },
  }] } });
  let started = send(
    engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [contract] },
            "target": { "transports": [], "hooks": hooks }, "options": { "report": true } }),
  );
  let stream = ok(&started, "verify")["stream"].as_str().unwrap().to_string();
  let mut events: Vec<Value> = Vec::new();
  while events.last().is_none_or(|event| event["last"] != json!(true)) {
    let polled = send(
      engine,
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
    );
    events.extend(ok(&polled, "events/poll")["events"].as_array().unwrap().clone());
  }
  events
}

#[test]
fn a_produced_message_is_split_at_the_boundary_it_is_labelled_with() {
  let mut engine = engine();
  let contract = contract(&mut engine, false);
  for boundary in ["RECORDED", "PRODUCED"] {
    let label = format!("multipart/form-data; boundary={boundary}");
    let result = verified(&mut engine, &contract, boundary, Some(&label));
    assert_eq!(result["status"], "verified", "{boundary}: {result}");
  }
}

#[test]
fn an_unlabelled_message_is_split_at_the_recorded_boundary_and_a_failure_says_which_it_has() {
  let mut engine = engine();
  let contract = contract(&mut engine, false);
  assert_eq!(
    verified(&mut engine, &contract, "RECORDED", None)["status"],
    "verified"
  );
  let result = verified(&mut engine, &contract, "PRODUCED", None);
  assert_eq!(result["status"], "failed", "{result}");
  let message = result["mismatches"][0]["message"].as_str().unwrap_or_default();
  assert!(
    message.starts_with(&format!("could not be decoded as '{RECORDED}': ")),
    "{result}"
  );
  assert!(
    message.ends_with("split at the boundary 'RECORDED', but the body's first delimiter names 'PRODUCED'"),
    "{result}"
  );
}

/// ADR 0133 decision 3: a consumer that relies on one boundary pins the type on the message's
/// `contentType`, which a produced message's label is read as (ADR 0067 decision 3).
#[test]
fn a_boundary_pinned_on_the_content_type_fails_a_message_with_another() {
  let mut engine = engine();
  let contract = contract(&mut engine, true);
  assert_eq!(
    verified(&mut engine, &contract, "RECORDED", Some(RECORDED))["status"],
    "verified"
  );
  let result = verified(
    &mut engine,
    &contract,
    "PRODUCED",
    Some("multipart/form-data; boundary=PRODUCED"),
  );
  assert_eq!(result["status"], "failed", "{result}");
  assert_eq!(
    result["mismatches"].as_array().map(|m| m.len()),
    Some(1),
    "{result}"
  );
  assert_eq!(
    result["mismatches"][0]["path"], "$.message.metadata.contentType",
    "{result}"
  );
}

/// ADR 0134, the Drift team's item 12: a part left out is one mismatch, which counts the checks under it
/// that found it absent too, and the report says it in one line.
#[test]
fn a_missing_part_is_one_mismatch_and_one_line_of_the_report() {
  let mut engine = engine();
  let contract = contract(&mut engine, false);
  let events = run(&mut engine, &contract, "RECORDED", Some(RECORDED), "coverage");
  let result = events
    .iter()
    .find(|event| event["kind"] == json!("verification/interaction-result"))
    .map(|event| &event["payload"])
    .expect("an interaction result");
  assert_eq!(
    result["mismatches"],
    json!([{ "path": "$.message.body.testcase", "message": "Expected an array but got <absent>",
             "action": "expect:array", "folded": 4 }])
  );
  let report: String = events
    .iter()
    .filter(|event| event["kind"] == json!("verification/report"))
    .filter_map(|event| event["payload"]["text"].as_str())
    .collect();
  assert!(
    report.contains(
      "$.message.body.testcase: Expected an array but got <absent> (4 more checks under it failed for the same reason)"
    ),
    "{report}"
  );
}
