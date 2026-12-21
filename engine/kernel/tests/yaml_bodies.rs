//! ADR 0136 on the consumer side: a Janus contract declares a YAML body and shapes the document it
//! holds, a mock serves it as YAML and reads a request's, a verifier reads a produced message's YAML part
//! by its members, and a v1–v4 pact's YAML body stays the text
//! its verifier compares, whichever component reads YAML.

use pact_janus_kernel::protocol::Engine;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

fn send(engine: &mut Engine, op: &str, mut body: Value, session: Option<&str>) -> Value {
  if let Some(session) = session {
    body["session"] = json!(session);
  }
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

/// An engine with the built-ins in the order every embedding registers them, and a session.
fn engine() -> (Engine, String) {
  let mut engine = Engine::new();
  for component in [
    pact_janus_component_http::component(),
    pact_janus_component_json::component(),
    pact_janus_component_yaml::component(),
    pact_janus_component_text::component(),
    pact_janus_component_multipart::component(),
  ] {
    engine.register_component(component).unwrap();
  }
  engine.register_background(Arc::new(pact_janus_kernel::protocol::Threads));
  send(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" }, "capabilities": {} }),
    None,
  );
  let created = send(
    &mut engine,
    "consumer-session/create",
    json!({ "config": { "consumer": { "name": "c" }, "provider": { "name": "p" } } }),
    None,
  );
  let session = created["ok"]["session"].as_str().unwrap().to_string();
  (engine, session)
}

/// The mock's address, with the interaction's one variant armed.
fn serve(engine: &mut Engine, session: &str, added: &Value) -> String {
  let handle = added["ok"]["handle"].clone();
  assert!(handle.is_string(), "{added}");
  let selected = send(
    engine,
    "consumer-session/variants",
    json!({ "handle": handle }),
    Some(session),
  );
  let started = send(
    engine,
    "consumer-session/start-transport",
    json!({ "transport": "http" }),
    Some(session),
  );
  let armed = send(
    engine,
    "consumer-session/serve-variant",
    json!({ "handle": handle, "variant": selected["ok"]["variants"][0]["id"] }),
    Some(session),
  );
  assert!(armed["ok"].is_object(), "{armed}");
  let endpoint = &started["ok"]["endpoint"];
  format!("{}:{}", endpoint["host"].as_str().unwrap(), endpoint["port"])
}

/// One request to the mock: its status line and headers, and its body as text.
fn ask(addr: &str, method: &str, path: &str, body: Option<(&str, &str)>) -> (String, String) {
  let mut stream = TcpStream::connect(addr).unwrap();
  stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
  let body = body.map_or(String::from("\r\n"), |(content_type, body)| {
    format!(
      "Content-Type: {content_type}\r\nContent-Length: {}\r\n\r\n{body}",
      body.len()
    )
  });
  stream
    .write_all(format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{body}").as_bytes())
    .unwrap();
  let mut response = Vec::new();
  let _ = stream.read_to_end(&mut response);
  let response = String::from_utf8(response).unwrap();
  let (head, body) = response.split_once("\r\n\r\n").unwrap();
  (head.to_ascii_lowercase(), body.to_string())
}

/// A session whose mock takes one YAML request and answers with YAML.
fn cases() -> (Engine, String, String) {
  let (mut engine, session) = engine();
  let shape = |id: &str| {
    json!({ "shape": "object", "members": {
      "marker": { "shape": "regex", "pattern": "^v[0-9]+$", "example": "v1" },
      "steps": { "shape": "array", "entries": [{ "shape": "object", "members": {
        "id": { "shape": id, "example": 1 } } }] } } })
  };
  let added = send(
    &mut engine,
    "consumer-session/add-interaction",
    json!({ "interaction": {
      "description": "a test case",
      "transport": { "kind": "http", "mode": "passive" },
      "content-types": { "request": { "body": "application/vnd.thing+yaml" }, "response": { "body": "application/yaml" } },
      "parts": {
        "request": { "method": { "shape": "equality", "example": "POST" },
                     "path": { "shape": "equality", "example": "/cases" },
                     "body": shape("integer") },
        "response": { "status": { "shape": "equality", "example": 200 }, "body": shape("number") } } } }),
    Some(&session),
  );
  let addr = serve(&mut engine, &session, &added);
  (engine, session, addr)
}

const CASE: &str = "application/vnd.thing+yaml";

#[test]
fn the_mock_reads_a_yaml_request_and_serves_a_yaml_body_by_the_document_each_holds() {
  let (mut engine, session, addr) = cases();
  // Written as no example was: another style, a comment, another value, an extra member.
  let request = "# mine\n{marker: 'v7', steps: [{id: 7, name: x}]}\n";
  let (head, body) = ask(&addr, "POST", "/cases", Some((CASE, request)));
  assert!(head.starts_with("http/1.1 200"), "{head}\n{body}");
  assert!(head.contains("content-type: application/yaml"), "{head}");
  assert_eq!(body, "marker: v1\nsteps:\n  - id: 1\n");

  let finalised = send(
    &mut engine,
    "consumer-session/finalise",
    json!({}),
    Some(&session),
  );
  let interaction = &finalised["ok"]["contract"]["interactions"][0];
  assert_eq!(
    interaction["selection"]["variants"][0]["parts"]["response"]["body"],
    json!({ "content": { "marker": "v1", "steps": [{ "id": 1 }] }, "content-type": "application/yaml" }),
    "the contract records the document, and its type: {finalised}"
  );
}

/// `1.0` is not an integer in YAML either (ADR 0072), and what is not YAML is no document.
#[test]
fn the_mock_refuses_a_yaml_request_whose_document_does_not_match() {
  for (request, why) in [
    ("marker: v1\nsteps:\n- id: 1.0\n", "$.request.body.steps[0].id"),
    (
      "marker: [v1\n",
      "could not be decoded as 'application/vnd.thing+yaml'",
    ),
  ] {
    let (_engine, _session, addr) = cases();
    let (head, body) = ask(&addr, "POST", "/cases", Some((CASE, request)));
    assert!(!head.starts_with("http/1.1 200"), "{request}: {head}");
    assert!(body.contains(why), "{request}: {body}");
  }
}

/// A facade's interaction is a pact's, whose YAML is text (ADR 0136 decision 5): the mock serves it as
/// the test wrote it, comment and all, under the type it named, and a request is compared as text.
#[test]
fn a_pact_interactions_yaml_body_is_served_and_compared_as_its_text() {
  let written = "# from the test\nmarker: v1\n";
  for (content_type, header) in [
    ("application/yaml", true),
    ("application/yaml", false),
    ("text/yaml", true),
    ("application/vnd.thing+yaml", true),
  ] {
    let (mut engine, session) = engine();
    let mut steps = vec![
      json!({ "call": "upon_receiving", "description": "a test case" }),
      json!({ "call": "with_request", "method": "POST", "path": "/cases" }),
      json!({ "call": "with_body", "part": "request", "content_type": content_type, "body": written }),
      json!({ "call": "response_status_v2", "status": "200" }),
      json!({ "call": "with_body", "part": "response", "content_type": content_type, "body": written }),
    ];
    if header {
      steps.push(
        json!({ "call": "with_header_v2", "part": "response", "name": "Content-Type", "index": 0,
                         "value": content_type }),
      );
    }
    let added = send(
      &mut engine,
      "consumer-session/add-pact-interaction",
      json!({ "pact": { "specification": "V4", "steps": steps } }),
      Some(&session),
    );
    let addr = serve(&mut engine, &session, &added);
    let (head, body) = ask(&addr, "POST", "/cases", Some((content_type, written)));
    assert!(head.starts_with("http/1.1 200"), "{content_type}: {head}\n{body}");
    assert!(head.contains(&format!("content-type: {content_type}")), "{head}");
    assert_eq!(body, written);
    let (head, _) = ask(&addr, "POST", "/cases", Some((content_type, "marker: v1\n")));
    assert!(
      !head.starts_with("http/1.1 200"),
      "{content_type}: the same document, other text: {head}"
    );
  }
}

/// Every event of verifying `contract` against a producer whose bundle's one part is `part`.
fn verified(engine: &mut Engine, contract: &Value, part: &str) -> Vec<Value> {
  let body = format!(
    "--B\r\nContent-Disposition: form-data; name=\"testcase\"; filename=\"cases.yaml\"\r\n\
     Content-Type: application/vnd.thing+yaml\r\n\r\n{part}\r\n--B--\r\n"
  );
  let source = format!(
    "function hook(ctx) {{ return {{ outcome: 'ok', changes: {{ parts: {{ message: {{ metadata: {{ content: {{}} }}, \
       body: {{ content: {}, encoded: 'text', 'content-type': 'multipart/form-data; boundary=B' }} }} }} }} }}; }}",
    json!(body)
  );
  let hooks = json!({ "version": 1, "hooks": { "produce-message": [{
    "name": "in-test", "changes": ["parts"], "run": { "kind": "script", "source": source },
  }] } });
  let started = send(
    engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [contract] },
            "target": { "transports": [], "hooks": hooks } }),
    None,
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("{started}"))
    .to_string();
  let mut events: Vec<Value> = Vec::new();
  while events.last().is_none_or(|event| event["last"] != json!(true)) {
    let polled = send(
      engine,
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
      None,
    );
    events.extend(polled["ok"]["events"].as_array().unwrap().clone());
  }
  events
}

fn payload<'a>(events: &'a [Value], kind: &str) -> &'a Value {
  events
    .iter()
    .find(|event| event["kind"] == json!(kind))
    .map(|event| &event["payload"])
    .unwrap_or_else(|| panic!("no {kind}: {events:?}"))
}

/// The Drift team's item 2 (Documentation/feedback/drift-pact-8291.md): a bundle's test case is a YAML
/// part, whose members the shape describes and a mismatch names.
#[test]
fn a_verifier_checks_a_yaml_parts_members() {
  let (mut engine, session) = engine();
  let added = send(
    &mut engine,
    "consumer-session/add-interaction",
    json!({ "interaction": {
      "description": "a bundle",
      "transport": { "kind": "message", "mode": "emissive" },
      "content-types": { "message": { "body": "multipart/form-data" } },
      "parts": { "message": { "body": { "shape": "object", "members": {
        "testcase": { "shape": "array", "entries": [{ "shape": "object", "members": {
          "headers": { "shape": "object", "members": {
            "content-type": { "shape": "equality", "example": "application/vnd.thing+yaml" } } },
          "filename": { "shape": "equality", "example": "cases.yaml" },
          "body": { "shape": "object", "members": {
            "marker": { "shape": "regex", "pattern": "^v[0-9]+$", "example": "v1" },
            "retries": { "shape": "integer", "example": 1 } } } } }] } } } } } } }),
    Some(&session),
  );
  let handle = added["ok"]["handle"].clone();
  assert!(handle.is_string(), "{added}");
  send(
    &mut engine,
    "consumer-session/variants",
    json!({ "handle": handle }),
    Some(&session),
  );
  let served = send(
    &mut engine,
    "consumer-session/serve-variant",
    json!({ "handle": handle, "variant": "base" }),
    Some(&session),
  );
  assert!(served["ok"].is_object(), "{served}");
  let finalised = send(
    &mut engine,
    "consumer-session/finalise",
    json!({}),
    Some(&session),
  );
  let contract = finalised["ok"]["contract"].clone();
  assert!(contract.is_object(), "{finalised}");

  let result = "verification/interaction-result";
  let events = verified(
    &mut engine,
    &contract,
    "retries: 3 # and\nmarker: \"v2\"\nmore: true\n",
  );
  assert_eq!(payload(&events, result)["status"], "verified", "{events:?}");

  let events = verified(&mut engine, &contract, "marker: v1\nretries: \"3\"\n");
  let failed = payload(&events, result);
  assert_eq!(failed["status"], "failed", "{failed}");
  assert_eq!(
    failed["mismatches"][0]["path"], "$.message.body.testcase[0].body.retries",
    "{failed}"
  );

  // What the document lost is a warning, at its place in the message (ADR 0101).
  let events = verified(
    &mut engine,
    &contract,
    "marker: v1\nretries: 3\nregion: !Ref here\n",
  );
  assert_eq!(payload(&events, result)["status"], "verified", "{events:?}");
  let warning = payload(&events, "verification/warning");
  assert_eq!(warning["code"], "content-degraded", "{warning}");
  assert_eq!(warning["degradation"]["code"], "tag-dropped", "{warning}");
  assert_eq!(
    warning["degradation"]["path"], "$.testcase[0].body.region",
    "{warning}"
  );
}
