//! ADR 0123 decision 2: a content component's `compile` may answer the schemas it read a slot with. The
//! engine records them in the contract, once each by digest, and gives them to every later content call
//! for that interaction's slots, in the consumer's session and in a verification of the contract. A
//! stub component stands in for the protobuf one (`cli/tests/protobuf.rs` runs the real thing).

use pact_janus_kernel::component::{
  self, Compile, CompileResult, ComponentDeclaration, ComponentError, ComponentLoader, ContentComponent,
  Decode, DecodeResult, Detect, DetectResult, Encode, EncodeResult, Loaded,
};
use pact_janus_kernel::plan::RuntimeValue;
use pact_janus_kernel::protocol::Engine;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Content for `x/schema`: its JSON content is the document. `compile` answers `granted` as its schemas
/// unless it was given some, and every call notes the schemas it was given.
struct Stub {
  granted: &'static str,
  given: Mutex<Vec<(&'static str, Vec<Value>)>>,
}

impl Stub {
  fn note(&self, op: &'static str, schemas: &[component::SlotValue]) {
    let schemas = schemas.iter().map(|schema| schema.content.clone()).collect();
    self.given.lock().unwrap().push((op, schemas));
  }
}

impl ContentComponent for Stub {
  fn handles(&self, content_type: &str) -> bool {
    content_type == "x/schema"
  }
  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    self.note("decode", &req.schemas);
    let text = req.value.content.as_str().unwrap_or("null");
    Ok(DecodeResult {
      document: RuntimeValue::from_json(&serde_json::from_str(text).unwrap_or(Value::Null)),
      degradations: Vec::new(),
      embedded: Vec::new(),
    })
  }
  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    self.note("encode", &req.schemas);
    Ok(EncodeResult {
      value: component::SlotValue {
        content: json!(req.document.to_json().to_string()),
        encoded: None,
        content_type: Some(req.content_type),
      },
      embedded: Vec::new(),
    })
  }
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    self.note("compile", &req.schemas);
    if !req.schemas.is_empty() {
      return Ok(CompileResult::default());
    }
    Ok(CompileResult {
      schemas: vec![component::SlotValue {
        content: json!(self.granted),
        encoded: None,
        content_type: None,
      }],
    })
  }
  fn detect(&self, _: Detect) -> Result<DetectResult, ComponentError> {
    Ok(DetectResult {
      media_type: None,
      confidence: None,
    })
  }
}

struct StubLoader(Arc<Stub>);

impl ComponentLoader for StubLoader {
  fn name(&self) -> &str {
    "stub"
  }
  fn sources(&self) -> &[&str] {
    &["stub"]
  }
  fn load(&self, _: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    Ok(Loaded {
      hello: json!({ "component-protocol-version": 1, "component": { "name": "schema", "version": "1.0.0" },
                     "interfaces": ["content"],
                     "contributes": { "content-types": [ { "media-type": "x/schema" } ] } }),
      content: Some(self.0.clone()),
      transport: None,
      matcher: None,
      hook: None,
      fetched: None,
    })
  }
}

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

fn ok(response: Value, op: &str) -> Value {
  response
    .get("ok")
    .cloned()
    .unwrap_or_else(|| panic!("{op}: {response}"))
}

fn engine(stub: &Arc<Stub>) -> Engine {
  let mut engine = Engine::new();
  engine.register_background(Arc::new(pact_janus_kernel::protocol::Threads));
  engine.register_component_loader(Arc::new(StubLoader(stub.clone())));
  ok(
    send(
      &mut engine,
      "engine/hello",
      json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" },
              "capabilities": { "test-verdicts": {} } }),
    ),
    "engine/hello",
  );
  engine
}

const DECLARED: &str = r#"[{ "name": "schema", "source": { "kind": "stub", "reference": "-" } }]"#;

fn declared() -> Value {
  serde_json::from_str(DECLARED).unwrap()
}

/// A message whose body is `x/schema`, with one variant, recorded by a consumer session whose test
/// passes it.
fn recorded(engine: &mut Engine) -> Value {
  let session = ok(
    send(
      engine,
      "consumer-session/create",
      json!({ "config": { "consumer": { "name": "c" }, "provider": { "name": "p" }, "components": declared() } }),
    ),
    "create",
  )["session"]
    .clone();
  let handle = ok(
    send(
      engine,
      "consumer-session/add-interaction",
      json!({ "session": session, "interaction": {
        "description": "a schema'd message",
        "transport": { "kind": "message", "mode": "emissive" },
        "parts": { "message": { "body": { "shape": "object", "members": {
          "id": { "shape": "type", "example": 1 } } } } },
        "content-types": { "message": { "body": "x/schema" } } } }),
    ),
    "add-interaction",
  )["handle"]
    .clone();
  let variants = ok(
    send(
      engine,
      "consumer-session/variants",
      json!({ "session": session, "handle": handle }),
    ),
    "variants",
  )["variants"]
    .clone();
  for variant in variants.as_array().unwrap() {
    for (op, status) in [
      ("consumer-session/serve-variant", None),
      ("consumer-session/report-variant", Some("passed")),
    ] {
      let mut body = json!({ "session": session, "handle": handle, "variant": variant["id"] });
      if let Some(status) = status {
        body["status"] = json!(status);
      }
      ok(send(engine, op, body), op);
    }
  }
  ok(
    send(engine, "consumer-session/finalise", json!({ "session": session })),
    "finalise",
  )["contract"]
    .clone()
}

/// The statuses of a verification of `contract` whose producer answers `{"id": 7}`, or why it did
/// not start.
fn verify(engine: &mut Engine, contract: &Value) -> Result<Vec<Value>, Value> {
  let producer = json!({ "version": 1, "hooks": { "produce-message": [{
    "name": "in-test", "changes": ["parts"], "run": { "kind": "script", "source":
      "function hook(ctx) { return { outcome: 'ok', changes: { parts: { message: { \
         body: { content: '{\"id\": 7}', encoded: 'text', 'content-type': 'x/schema' } } } } }; }" } }] } });
  let started = send(
    engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [contract] },
            "target": { "transports": [], "hooks": producer, "components": declared() } }),
  );
  let stream = match started.get("ok") {
    Some(ok) => ok["stream"].as_str().unwrap().to_string(),
    None => return Err(started["error"].clone()),
  };
  let mut events: Vec<Value> = Vec::new();
  while events.last().is_none_or(|event| event["last"] != json!(true)) {
    let polled = ok(
      send(
        engine,
        "events/poll",
        json!({ "streams": [stream], "wait-ms": 5_000 }),
      ),
      "poll",
    );
    events.extend(polled["events"].as_array().unwrap().clone());
  }
  Ok(
    events
      .into_iter()
      .filter(|event| event["kind"] == json!("verification/interaction-result"))
      .map(|event| event["payload"]["status"].clone())
      .collect(),
  )
}

#[test]
fn the_schemas_compile_answers_are_recorded_once_and_given_to_every_later_call() {
  let stub = Arc::new(Stub {
    granted: "descriptor",
    given: Mutex::new(Vec::new()),
  });
  let mut engine = engine(&stub);
  let contract = recorded(&mut engine);

  // Stored as its octets' base64, under their digest, which `contract::read` checks.
  let stored = contract["content-schemas"]
    .as_object()
    .expect("the contract has content-schemas");
  assert_eq!(stored.len(), 1, "{contract}");
  let (named, value) = stored.iter().next().unwrap();
  assert_eq!(
    value,
    &json!({ "content": "ZGVzY3JpcHRvcg==", "encoded": "base64" })
  );
  assert_eq!(
    contract["interactions"][0]["content-schemas"],
    json!([named]),
    "{contract}"
  );

  // The first compile was given nothing; everything after it, the schemas it answered, as stored.
  let given = std::mem::take(&mut *stub.given.lock().unwrap());
  assert_eq!(given[0], ("compile", vec![]));
  assert!(given.len() > 1, "{given:?}");
  for (op, schemas) in &given[1..] {
    assert_eq!(schemas, &vec![json!("ZGVzY3JpcHRvcg==")], "{op}");
  }

  // A verification reads the contract's schemas and gives them to the component, whose own would differ.
  let verifier = Arc::new(Stub {
    granted: "the verifier's own",
    given: Mutex::new(Vec::new()),
  });
  let mut engine = self::engine(&verifier);
  assert_eq!(verify(&mut engine, &contract), Ok(vec![json!("verified")]));
  let given = verifier.given.lock().unwrap().clone();
  assert!(given.iter().any(|(op, _)| *op == "decode"), "{given:?}");
  for (op, schemas) in &given {
    assert_eq!(schemas, &vec![json!("ZGVzY3JpcHRvcg==")], "{op}");
  }
}

#[test]
fn a_contract_whose_schemas_do_not_match_their_digests_is_invalid() {
  let stub = Arc::new(Stub {
    granted: "descriptor",
    given: Mutex::new(Vec::new()),
  });
  let mut engine = engine(&stub);
  let contract = recorded(&mut engine);
  let named = contract["content-schemas"]
    .as_object()
    .unwrap()
    .keys()
    .next()
    .unwrap()
    .clone();

  let mut tampered = contract.clone();
  tampered["content-schemas"][&named] = json!({ "content": "b3RoZXI=", "encoded": "base64" });
  let refused = verify(&mut engine, &tampered).unwrap_err();
  assert_eq!(refused["code"], "contract-invalid", "{refused}");

  let mut missing = contract.clone();
  missing.as_object_mut().unwrap().remove("content-schemas");
  let refused = verify(&mut engine, &missing).unwrap_err();
  assert_eq!(refused["code"], "contract-invalid", "{refused}");
}
