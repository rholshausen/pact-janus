//! The protobuf component through its pipe, as the WASM binding reaches it, natively (ADR 0123).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_component_protobuf::{Component, shape};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::PathBuf;

fn fixtures(name: &str) -> String {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures")
    .join(name)
    .display()
    .to_string()
}

/// A component greeted with `roots` as its `fs` grants.
fn greeted(roots: &[&str]) -> Component {
  let mut component = Component::default();
  let grants: Vec<Value> = roots
    .iter()
    .map(|root| json!({ "path": fixtures(root), "access": "read" }))
    .collect();
  let answer = call(
    &mut component,
    "component/hello",
    json!({ "component-protocol-versions": [1], "grants": { "env": [], "fs": grants, "network": false } }),
  );
  assert!(answer.get("ok").is_some(), "{answer}");
  component
}

fn call(component: &mut Component, op: &str, body: Value) -> Value {
  let frame = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&component.call(&serde_json::to_vec(&frame).unwrap())).unwrap()
}

fn ok(answer: Value) -> Value {
  answer
    .get("ok")
    .cloned()
    .unwrap_or_else(|| panic!("not ok: {answer}"))
}

fn error(answer: Value) -> Value {
  answer
    .get("error")
    .cloned()
    .unwrap_or_else(|| panic!("not an error: {answer}"))
}

fn octets(base64: &str) -> Value {
  json!({ "content": base64, "encoded": "base64" })
}

const INIT: &str = "application/protobuf;message=.io.pact.plugin.InitPluginRequest";
const ORDER: &str = "application/protobuf; message=example.test.Order";

#[test]
fn the_handshake_declares_the_protobuf_types_and_no_matcher() {
  let mut component = Component::default();
  let hello = ok(call(
    &mut component,
    "component/hello",
    json!({ "component-protocol-versions": [1] }),
  ));
  assert_eq!(hello["interfaces"], json!(["content"]));
  let types: Vec<&str> = hello["contributes"]["content-types"]
    .as_array()
    .unwrap()
    .iter()
    .map(|entry| entry["media-type"].as_str().unwrap())
    .collect();
  assert_eq!(
    types,
    vec![
      "application/protobuf",
      "application/x-protobuf",
      "application/vnd.google.protobuf"
    ]
  );
  assert!(hello["contributes"].get("actions").is_none());
  let refused = error(call(
    &mut component,
    "component/hello",
    json!({ "component-protocol-versions": [2] }),
  ));
  assert_eq!(refused["code"], "protocol-version-unsupported");
}

#[test]
fn a_message_is_decoded_by_the_descriptors_its_grant_holds() {
  let mut component = greeted(&["plugin"]);
  // pact-jvm's protobuf example's message, as its pact records it.
  let decoded = ok(call(
    &mut component,
    "content/decode",
    json!({ "content-type": INIT, "value": octets("Cg9wYWN0LWp2bS1kcml2ZXISBTAuMC4w") }),
  ));
  assert_eq!(
    decoded,
    json!({ "document": { "implementation": "pact-jvm-driver", "version": "0.0.0" } })
  );
}

#[test]
fn presence_follows_the_wire_and_integers_stay_numbers() {
  let mut component = greeted(&["orders"]);
  let document = json!({
    "id": "o-1",
    "total_cents": 9_007_199_254_740_993_i64,
    "weight": 2.0,
    "discount": 0.1,
    "signature": "AAEC",
    "status": "SHIPPED",
    "lines": [ { "sku": "a", "count": -2 } ],
    "labels": { "b": "2", "a": "1" },
    "card": "4111",
    "placed": "2026-12-03T10:00:00Z",
    "by_number": { "10": { "sku": "x" }, "2": { "sku": "y" } }
  });
  let encoded = ok(call(
    &mut component,
    "content/encode",
    json!({ "content-type": ORDER, "document": document }),
  ));
  assert_eq!(encoded["value"]["content-type"], ORDER);
  let decoded = ok(call(
    &mut component,
    "content/decode",
    json!({ "content-type": ORDER, "value": encoded["value"] }),
  ));
  // Every field with no presence is a member, holding its default; `customer`, `invoice` and `note`
  // have presence and were not set, so they are not; the map's keys are in key order.
  assert_eq!(
    serde_json::to_string(&decoded["document"]).unwrap(),
    serde_json::to_string(&json!({
      "id": "o-1",
      "total_cents": 9_007_199_254_740_993_i64,
      "quantity": 0,
      "weight": 2.0,
      "discount": 0.1,
      "gift": false,
      "signature": "AAEC",
      "status": "SHIPPED",
      "lines": [ { "sku": "a", "count": -2 } ],
      "labels": { "a": "1", "b": "2" },
      "card": "4111",
      "placed": "2026-12-03T10:00:00Z",
      "by_number": { "2": { "sku": "y", "count": 0 }, "10": { "sku": "x", "count": 0 } }
    }))
    .unwrap()
  );
  assert!(decoded.get("degradations").is_none());

  // decode(encode(d)) = d for what decode produced (spec §6.2).
  let again = ok(call(
    &mut component,
    "content/encode",
    json!({ "content-type": ORDER, "document": decoded["document"] }),
  ));
  let twice = ok(call(
    &mut component,
    "content/decode",
    json!({ "content-type": ORDER, "value": again["value"] }),
  ));
  assert_eq!(twice["document"], decoded["document"]);
}

#[test]
fn a_field_the_descriptors_do_not_name_is_dropped_and_said_so() {
  let mut component = greeted(&["orders"]);
  // Field 1 (`id`) is "a", and field 99 is the varint 1, which Order does not declare.
  let octets_with_unknown = BASE64.encode([0x0a, 0x01, b'a', 0x98, 0x06, 0x01]);
  let decoded = ok(call(
    &mut component,
    "content/decode",
    json!({ "content-type": ORDER, "value": octets(&octets_with_unknown) }),
  ));
  assert_eq!(decoded["document"]["id"], "a");
  assert_eq!(decoded["degradations"][0]["code"], "unknown-fields");
}

#[test]
fn what_cannot_be_read_is_an_error_that_says_why() {
  let mut component = greeted(&["orders"]);
  let no_message = error(call(
    &mut component,
    "content/decode",
    json!({ "content-type": "application/protobuf", "value": octets("") }),
  ));
  assert_eq!(no_message["code"], "decode-failed");
  assert!(
    no_message["message"]
      .as_str()
      .unwrap()
      .contains("names no message")
  );
  let unknown = error(call(
    &mut component,
    "content/decode",
    json!({ "content-type": "application/protobuf; message=example.test.Nothing", "value": octets("") }),
  ));
  assert!(
    unknown["message"]
      .as_str()
      .unwrap()
      .contains("no message '.example.test.Nothing'")
  );
  let garbage = error(call(
    &mut component,
    "content/decode",
    json!({ "content-type": ORDER, "value": octets(&BASE64.encode([0xff, 0xff])) }),
  ));
  assert_eq!(garbage["code"], "decode-failed");
  let misnamed = error(call(
    &mut component,
    "content/encode",
    json!({ "content-type": ORDER, "document": { "lines": [ { "skew": "a" } ] } }),
  ));
  assert_eq!(misnamed["code"], "encode-failed");
  assert_eq!(misnamed["details"]["path"], "$.lines[0].skew");
  let ungranted = error(call(
    &mut greeted(&[]),
    "content/decode",
    json!({ "content-type": ORDER, "value": octets("") }),
  ));
  assert!(
    ungranted["message"]
      .as_str()
      .unwrap()
      .contains("granted no directory")
  );
}

#[test]
fn compile_refuses_a_member_naming_no_field_and_answers_what_the_grant_gave() {
  let mut component = greeted(&["orders"]);
  let shape = json!({ "shape": "object", "members": {
    "id": { "shape": "string" },
    "lines": { "shape": "each-like", "items": { "shape": "object", "members": { "skew": { "shape": "string" } } } }
  } });
  let refused = error(call(
    &mut component,
    "content/compile",
    json!({ "content-type": ORDER, "shape": shape, "path": "$.response.body" }),
  ));
  assert_eq!(refused["code"], "compile-failed");
  assert_eq!(refused["details"]["path"], "$.response.body.lines[*].skew");

  let shape = json!({ "shape": "object", "members": { "customer": { "shape": "optional", "of": {
    "shape": "object", "members": { "referrer": { "shape": "object", "members": { "name": { "shape": "string" } } } } } } } });
  let compiled = ok(call(
    &mut component,
    "content/compile",
    json!({ "content-type": ORDER, "shape": shape, "path": "$.response.body" }),
  ));
  let schemas = compiled["schemas"].as_array().unwrap().clone();
  assert_eq!(schemas.len(), 1);

  // Given what the interaction recorded, it reads with that and needs no grant, and answers nothing new.
  let mut ungranted = greeted(&[]);
  let recompiled = ok(call(
    &mut ungranted,
    "content/compile",
    json!({ "content-type": ORDER, "shape": shape, "path": "$.response.body", "schemas": schemas }),
  ));
  assert_eq!(recompiled, json!({}));
  let decoded = ok(call(
    &mut ungranted,
    "content/decode",
    json!({ "content-type": ORDER, "value": octets(&BASE64.encode([0x0a, 0x01, b'a'])), "schemas": schemas }),
  ));
  assert_eq!(decoded["document"]["id"], "a");
}

#[test]
fn a_recorded_schema_is_the_message_file_and_its_imports_whatever_the_comments_say() {
  let mut component = greeted(&["orders"]);
  let compile = |component: &mut Component| {
    ok(call(
      component,
      "content/compile",
      json!({ "content-type": ORDER, "shape": { "shape": "any" }, "path": "$" }),
    ))["schemas"][0]["content"]
      .clone()
  };
  let first = compile(&mut component);
  assert_eq!(
    compile(&mut greeted(&["orders"])),
    first,
    "the same files give the same schema"
  );
  let set = <prost_types::FileDescriptorSet as prost::Message>::decode(
    BASE64.decode(first.as_str().unwrap()).unwrap().as_slice(),
  )
  .unwrap();
  let names: Vec<&str> = set.file.iter().map(|file| file.name()).collect();
  assert_eq!(names, vec!["google/protobuf/timestamp.proto", "orders.proto"]);
  assert!(set.file.iter().all(|file| file.source_code_info.is_none()));
}

#[test]
fn the_derived_shape_says_what_it_lost() {
  let pool = pact_janus_component_protobuf::descriptors::compile(
    &[PathBuf::from(fixtures("orders"))],
    [PathBuf::from("orders.proto")],
  )
  .unwrap();
  let order = pool.get_message_by_name("example.test.Order").unwrap();
  let (derived, losses) = shape::of(&order, shape::Options::default());
  let members = derived["members"].as_object().unwrap();
  assert_eq!(members["id"], json!({ "example": "text", "shape": "string" }));
  assert_eq!(members["note"]["shape"], "optional");
  assert_eq!(members["customer"]["shape"], "optional");
  assert_eq!(members["card"]["shape"], "optional");
  assert_eq!(members["status"]["options"], json!(["PENDING", "SHIPPED"]));
  assert_eq!(members["lines"]["min"], 0);
  assert_eq!(members["placed"]["of"]["shape"], "string");
  assert_eq!(
    members["customer"]["of"]["members"]["referrer"]["of"],
    json!({ "shape": "any" })
  );
  let codes: Vec<(&str, &str)> = losses.iter().map(|loss| (loss.code, loss.at.as_str())).collect();
  assert_eq!(
    codes,
    vec![
      ("cardinality-unstated", ".example.test.Order.by_number"),
      ("cardinality-unstated", ".example.test.Order.labels"),
      ("cardinality-unstated", ".example.test.Order.lines"),
      ("oneof-unexclusive", ".example.test.Order.payment"),
      ("recursion-cut", ".example.test.Customer.referrer"),
    ]
  );
}

#[test]
fn a_map_is_written_in_key_order_every_time_however_deep() {
  let mut component = greeted(&["orders"]);
  let labels: serde_json::Map<String, Value> =
    (0..40).rev().map(|n| (format!("k{n:02}"), json!("v"))).collect();
  let by_number: serde_json::Map<String, Value> = (0..40)
    .rev()
    .map(|n| (n.to_string(), json!({ "sku": "s" })))
    .collect();
  let document = json!({ "labels": labels, "by_number": by_number, "lines": [ { "sku": "a" } ] });
  let encode = |component: &mut Component| {
    ok(call(
      component,
      "content/encode",
      json!({ "content-type": ORDER, "document": document }),
    ))["value"]["content"]
      .clone()
  };
  let first = encode(&mut component);
  for _ in 0..5 {
    assert_eq!(encode(&mut greeted(&["orders"])), first);
  }
  let octets = BASE64.decode(first.as_str().unwrap()).unwrap();
  // Field 10's entries come first, keys k00 to k39, then field 16's, keys 0 to 39 by number.
  let text = String::from_utf8_lossy(&octets);
  let positions: Vec<usize> = (0..40).map(|n| text.find(&format!("k{n:02}")).unwrap()).collect();
  assert!(
    positions.windows(2).all(|pair| pair[0] < pair[1]),
    "{positions:?}"
  );
}
