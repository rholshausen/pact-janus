//! Drives the component frame by frame, as the engine does, through the same `call` the WASM binding
//! exports. The cases in `conformance/` say the same through each binding an engine loads it with.

use janus_sign::{Instance, sign};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

const HELLO: &str = r#"{"type":"request","id":"1","op":"component/hello","body":{"component-protocol-versions":[1],"engine":{"name":"janus-engine","version":"0.8.3"},"grants":{"env":[],"fs":[],"network":false},"capabilities":{}}}"#;

/// The signature of `GET /orders/66` under `s3cret`, as Python's `hmac` computes it.
const GET_ORDER: &str = "151ffbeb439ae6dc92610c672b39a90c71805be007e5ad48de2f2e3ee31e439e";

fn greeted() -> Instance {
  let mut instance = Instance::new();
  let response: Value = serde_json::from_slice(&instance.call(HELLO.as_bytes())).unwrap();
  assert!(response.get("ok").is_some(), "{response}");
  instance
}

fn send(instance: &mut Instance, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "2", "op": op, "body": body });
  let response: Value = serde_json::from_slice(&instance.call(request.to_string().as_bytes())).unwrap();
  assert_eq!(response["id"], "2");
  response
}

fn request(method: &str, path: &str) -> Value {
  json!({ "parts": { "request": {
    "method": { "content": method }, "path": { "content": path },
    "headers": { "content": { "accept": ["application/json"] } } } }, "deadline-ms": 5000 })
}

#[test]
fn the_handshake_declares_one_hook_point_and_the_change_it_makes() {
  let response: Value = serde_json::from_slice(&Instance::new().call(HELLO.as_bytes())).unwrap();
  assert_eq!(
    response["ok"],
    json!({ "component-protocol-version": 1, "component": { "name": "sign", "version": "1.0.0" },
            "interfaces": ["hook"],
            "contributes": { "hook-points": [ { "point": "before-request", "changes": ["parts.request.headers"] } ] },
            "capabilities": {} })
  );
}

#[test]
fn a_request_is_signed_in_a_header_beside_the_ones_it_has() {
  let mut instance = greeted();
  let response = send(
    &mut instance,
    "hook/invoke",
    json!({ "point": "before-request", "context": request("get", "/orders/66"), "config": { "secret": "s3cret" } }),
  );
  assert_eq!(
    response["ok"],
    json!({ "outcome": "ok", "changes": { "parts.request.headers": { "content": {
      "accept": ["application/json"], "x-signature": [GET_ORDER] } } } })
  );
  assert_eq!(sign("s3cret", "GET", "/orders/66"), GET_ORDER);
}

#[test]
fn the_header_may_be_named_and_the_query_may_be_asked_for() {
  let mut instance = greeted();
  let response = send(
    &mut instance,
    "hook/invoke",
    json!({ "point": "before-request", "context": request("GET", "/orders/66"),
            "config": { "secret": "s3cret", "header": "X-Sig" } }),
  );
  assert_eq!(
    response["ok"]["changes"]["parts.request.headers"]["content"]["x-sig"],
    json!([GET_ORDER])
  );
  let response = send(
    &mut instance,
    "hook/invoke",
    json!({ "point": "before-request", "context": request("GET", "/orders/66"),
            "config": { "secret": "s3cret", "in": "query" } }),
  );
  assert_eq!(
    response["ok"]["changes"],
    json!({ "parts.request.query": { "content": { "x-signature": [GET_ORDER] } } })
  );
}

#[test]
fn a_configuration_it_cannot_sign_with_fails_the_hook() {
  let mut instance = greeted();
  for config in [
    json!({}),
    json!({ "secret": "" }),
    json!({ "secret": "s", "in": "body" }),
  ] {
    let response = send(
      &mut instance,
      "hook/invoke",
      json!({ "point": "before-request", "context": request("GET", "/"), "config": config }),
    );
    assert_eq!(response["ok"]["outcome"], "failed", "{response}");
    assert_eq!(response["ok"]["error"]["code"], "sign-config-invalid");
  }
}

#[test]
fn another_point_is_skipped_and_a_malformed_invocation_is_refused() {
  let mut instance = greeted();
  let response = send(
    &mut instance,
    "hook/invoke",
    json!({ "point": "after-response", "context": {}, "config": { "secret": "s" } }),
  );
  assert_eq!(response["ok"], json!({ "outcome": "skipped" }));
  let response = send(&mut instance, "hook/invoke", json!({ "point": "before-request" }));
  assert_eq!(response["error"]["code"], "malformed-frame");
  let response = send(&mut instance, "content/decode", json!({}));
  assert_eq!(response["error"]["code"], "operation-unsupported");
}

#[test]
fn nothing_is_answered_before_the_handshake() {
  let response = send(
    &mut Instance::new(),
    "hook/invoke",
    json!({ "point": "before-request", "context": {} }),
  );
  assert_eq!(response["error"]["code"], "handshake-required");
}
