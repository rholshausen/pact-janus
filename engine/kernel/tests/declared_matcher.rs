//! A declared component's generators and variant dimensions (component-interfaces spec §7.3, §7.4,
//! staged plan S5.9, ADR 0119), through the engine protocol. A stub matcher, loaded by a stub loader,
//! contributes a generator and an operator with a facet. The WASM binding's are the component host's
//! tests.

use pact_janus_kernel::component::{
  self, Apply, ApplyResult, ComponentDeclaration, ComponentError, ComponentLoader, Generate, GenerateResult,
  Loaded, MatcherComponent, TransportComponent, VariantSpaceOf, VariantSpaceResult,
};
use pact_janus_kernel::protocol::{Engine, Threads};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// `box:size` admits a number up to its `max`. `box:next` counts up from 100, and `box:wrong` is text.
struct Boxes {
  next: AtomicU64,
  /// How many times `matcher/variant-space` has been asked.
  asked: AtomicU64,
  dimensions: fn(&str) -> Value,
}

impl MatcherComponent for Boxes {
  fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
    let max = req
      .config
      .as_ref()
      .and_then(|config| config.pointer("/arguments/0/max"))
      .and_then(Value::as_u64)
      .unwrap_or(u64::MAX);
    let results = req
      .values
      .iter()
      .map(|value| match value["content"].as_u64() {
        Some(size) if size <= max => json!({ "status": "ok" }),
        _ => json!({ "status": "error", "message": format!("{} is not at most {max}", value["content"]) }),
      })
      .collect();
    Ok(ApplyResult { results })
  }

  fn variant_space(&self, req: VariantSpaceOf) -> Result<VariantSpaceResult, ComponentError> {
    self.asked.fetch_add(1, Ordering::SeqCst);
    let dimensions = (self.dimensions)(&req.path);
    Ok(VariantSpaceResult {
      dimensions: dimensions.as_array().cloned().unwrap_or_default(),
    })
  }

  fn generate(&self, req: Generate) -> Result<GenerateResult, ComponentError> {
    match req.generator.as_str() {
      "box:next" => Ok(GenerateResult::document(json!(
        100 + self.next.fetch_add(1, Ordering::SeqCst)
      ))),
      "box:wrong" => Ok(GenerateResult::document(json!("not a number"))),
      other => Err(ComponentError::unknown_generator(other)),
    }
  }
}

struct BoxLoader(Arc<Boxes>);

impl ComponentLoader for BoxLoader {
  fn name(&self) -> &str {
    "stub"
  }
  fn sources(&self) -> &[&str] {
    &["stub"]
  }
  fn load(&self, _: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    Ok(Loaded {
      hello: json!({ "component": { "name": "box", "version": "1.0.0" }, "interfaces": ["matcher"],
        "contributes": {
          "actions": [ { "name": "box:size" } ],
          "operators": [ { "name": "box:size", "variant-facet": "size" } ],
          "generators": [ { "name": "box:next" }, { "name": "box:wrong" } ] } }),
      content: None,
      transport: None,
      matcher: Some(self.0.clone()),
      hook: None,
      fetched: None,
    })
  }
}

/// A `line` provider that answers every request with one body.
struct Provider(Value);

impl TransportComponent for Provider {
  fn content_slots(&self) -> component::ContentSlots {
    component::ContentSlots::new()
  }
  fn exchange_parts(&self) -> component::ExchangeParts {
    component::ExchangeParts {
      initiating: "request".to_string(),
      answering: Some("response".to_string()),
    }
  }
  fn start(&self, _: component::Start) -> Result<component::StartResult, ComponentError> {
    Ok(component::StartResult { endpoint: json!({}) })
  }
  fn stop(&self, _: component::Stop) -> Result<component::StopResult, ComponentError> {
    Ok(component::StopResult::default())
  }
  fn send(&self, _: component::Send) -> Result<component::SendResult, ComponentError> {
    let body = component::SlotValue {
      content: self.0.clone(),
      encoded: None,
      content_type: None,
    };
    let part = component::Part::from([("body".to_string(), body)]);
    Ok(component::SendResult {
      reply: Some(component::Parts::from([("response".to_string(), part)])),
      ..Default::default()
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

fn sizes(path: &str) -> Value {
  json!([ { "id": format!("{path}#size"), "path": path, "facet": "size", "default": "large",
            "points": [ { "name": "small", "members": { "max": 5 }, "value": 3 },
                        { "name": "large", "value": 50 } ] } ])
}

fn boxes(dimensions: fn(&str) -> Value) -> Arc<Boxes> {
  Arc::new(Boxes {
    next: AtomicU64::new(0),
    asked: AtomicU64::new(0),
    dimensions,
  })
}

fn engine(dimensions: fn(&str) -> Value, answer: Value) -> Engine {
  engine_with(boxes(dimensions), answer)
}

fn engine_with(boxes: Arc<Boxes>, answer: Value) -> Engine {
  let provider: Arc<dyn TransportComponent> = Arc::new(Provider(answer));
  let mut engine = Engine::new();
  engine.register_component(line(provider)).unwrap();
  engine.register_background(Arc::new(Threads));
  engine.register_component_loader(Arc::new(BoxLoader(boxes)));
  let hello =
    json!({ "protocol-versions": [1], "host": { "name": "test", "version": "0" }, "capabilities": {} });
  call(&mut engine, "engine/hello", hello);
  engine
}

fn call(engine: &mut Engine, op: &str, body: Value) -> Value {
  let frame = json!({ "type": "request", "id": "r", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&frame).unwrap())).unwrap()
}

fn declared() -> Value {
  json!([ { "name": "box", "source": { "kind": "stub" } } ])
}

fn session(engine: &mut Engine) -> String {
  let opened = call(
    engine,
    "consumer-session/create",
    json!({ "config": { "consumer": { "name": "c" }, "provider": { "name": "p" }, "components": declared() } }),
  );
  opened["ok"]["session"]
    .as_str()
    .unwrap_or_else(|| panic!("{opened}"))
    .to_string()
}

/// A message, whose parts `serve-variant` answers with.
fn message(body: Value) -> Value {
  json!({ "description": "a box", "transport": { "kind": "message", "mode": "emissive" },
          "parts": { "message": { "body": body } } })
}

fn add(engine: &mut Engine, session: &str, interaction: Value) -> Value {
  call(
    engine,
    "consumer-session/add-interaction",
    json!({ "session": session, "interaction": interaction }),
  )
}

/// Serve every variant of `interaction` twice: each one's id and the two bodies, and what `finalise` says.
fn run(engine: &mut Engine, interaction: Value) -> (Vec<(String, Value, Value)>, Value) {
  let session = session(engine);
  let added = add(engine, &session, interaction);
  let handle = added["ok"]["handle"]
    .as_str()
    .unwrap_or_else(|| panic!("{added}"));
  let selected = call(
    engine,
    "consumer-session/variants",
    json!({ "session": session, "handle": handle }),
  );
  let variants = selected["ok"]["variants"]
    .as_array()
    .unwrap_or_else(|| panic!("{selected}"));
  let mut served = Vec::new();
  for variant in variants {
    let mut body = || {
      let armed = call(
        engine,
        "consumer-session/serve-variant",
        json!({ "session": session, "handle": handle, "variant": variant["id"] }),
      );
      armed["ok"]["parts"]["message"]["body"]["content"].clone()
    };
    served.push((variant["id"].as_str().unwrap().to_string(), body(), body()));
  }
  let finalised = call(engine, "consumer-session/finalise", json!({ "session": session }));
  (served, finalised)
}

#[test]
fn a_declared_generators_value_is_fresh_in_each_reply_and_the_example_is_recorded() {
  let mut engine = engine(sizes, Value::Null);
  let body = json!({ "shape": "integer", "example": 7, "generator": { "name": "box:next" } });
  let (served, finalised) = run(&mut engine, message(body));
  let [(id, first, second)] = served.as_slice() else {
    panic!("{served:?}");
  };
  assert_eq!(id, "base");
  assert!(
    first.as_u64() >= Some(100) && first != second,
    "{first} then {second}"
  );
  let recorded = finalised["ok"].to_string();
  assert!(recorded.contains("box:next"), "{recorded}");
  assert!(recorded.contains(r#""content":7"#), "{recorded}");
}

#[test]
fn a_value_its_own_shape_rejects_is_not_served() {
  let mut engine = engine(sizes, Value::Null);
  let body = json!({ "shape": "integer", "example": 7, "generator": { "name": "box:wrong" } });
  let (served, _) = run(&mut engine, message(body));
  assert_eq!(served, vec![("base".to_string(), json!(7), json!(7))]);
}

#[test]
fn a_generator_no_component_contributes_is_refused_when_the_interaction_is_added() {
  let mut engine = engine(sizes, Value::Null);
  let session = session(&mut engine);
  let body = json!({ "shape": "integer", "example": 7, "generator": { "name": "box:nxet" } });
  let refused = add(&mut engine, &session, message(body));
  assert_eq!(refused["error"]["code"], "interaction-invalid", "{refused}");
}

#[test]
fn a_contributed_dimensions_points_are_served_as_variants() {
  let mut engine = engine(sizes, Value::Null);
  let (served, _) = run(
    &mut engine,
    message(json!({ "shape": "box:size", "max": 60, "example": 9 })),
  );
  assert_eq!(
    served,
    vec![
      ("base".to_string(), json!(50), json!(50)),
      ("message.body#size=small".to_string(), json!(3), json!(3)),
    ]
  );
}

/// Checking a generated value reads the dimensions its node already has (ADR 0119 decision 3), and
/// still holds the value to the selected point: `box:next` starts at 100.
#[test]
fn a_component_is_asked_for_a_nodes_dimensions_once_however_many_values_are_generated() {
  let boxes = boxes(sizes);
  let mut engine = engine_with(boxes.clone(), Value::Null);
  let body = json!({ "shape": "box:size", "max": 600, "example": 9, "generator": { "name": "box:next" } });
  let (served, _) = run(&mut engine, message(body));
  assert_eq!(boxes.asked.load(Ordering::SeqCst), 1);
  let [(_, first, second), small] = served.as_slice() else {
    panic!("{served:?}");
  };
  assert!(
    first.as_u64() >= Some(100) && first != second,
    "{first} then {second}"
  );
  assert_eq!(
    small,
    &("message.body#size=small".to_string(), json!(3), json!(3))
  );
}

/// A member named `a.b` and a `b` inside `a` have one dimension id. Only a component's dimensions are
/// refused for that (ADR 0119 decision 6): a core shape that has always been accepted still is.
#[rstest::rstest]
#[case::core_operators(json!({ "shape": "optional", "of": { "shape": "integer", "example": 1 } }), true)]
#[case::a_components(json!({ "shape": "box:size", "example": 9 }), false)]
fn only_a_components_dimension_is_refused_for_an_id_already_used(
  #[case] member: Value,
  #[case] accepted: bool,
) {
  let mut engine = engine(sizes, Value::Null);
  let session = session(&mut engine);
  let body = json!({ "shape": "object", "members": {
    "a.b": member, "a": { "shape": "object", "members": { "b": member } } } });
  let added = add(&mut engine, &session, message(body));
  assert_eq!(added["ok"]["handle"].is_string(), accepted, "{added}");
  if !accepted {
    assert_eq!(added["error"]["code"], "interaction-invalid", "{added}");
    assert!(added.to_string().contains("box:size"), "{added}");
  }
}

fn gated_by_itself(path: &str) -> Value {
  let mut dimensions = sizes(path);
  dimensions[0]["gated-by"] = json!([ { "dimension": format!("{path}#size"), "point": "small" } ]);
  dimensions
}

fn of_another_facet(path: &str) -> Value {
  let mut dimensions = sizes(path);
  dimensions[0]["facet"] = json!("width");
  dimensions
}

#[rstest::rstest]
#[case::cycle(gated_by_itself as fn(&str) -> Value)]
#[case::another_facet(of_another_facet as fn(&str) -> Value)]
fn a_dimension_set_that_breaks_a_rule_is_refused(#[case] dimensions: fn(&str) -> Value) {
  let mut engine = engine(dimensions, Value::Null);
  let session = session(&mut engine);
  let refused = add(
    &mut engine,
    &session,
    message(json!({ "shape": "box:size", "example": 9 })),
  );
  assert_eq!(refused["error"]["code"], "interaction-invalid", "{refused}");
  assert!(refused.to_string().contains("box:size"), "{refused}");
}

#[test]
fn a_point_whose_value_it_does_not_admit_is_the_components_error() {
  let dimensions = |path: &str| {
    let mut dimensions = sizes(path);
    dimensions[0]["points"][0]["value"] = json!(6);
    dimensions
  };
  let mut engine = engine(dimensions, Value::Null);
  let session = session(&mut engine);
  let added = add(
    &mut engine,
    &session,
    message(json!({ "shape": "box:size", "example": 9 })),
  );
  let refused = call(
    &mut engine,
    "consumer-session/variants",
    json!({ "session": session, "handle": added["ok"]["handle"] }),
  );
  assert_eq!(refused["error"]["code"], "component-failed", "{refused}");
}

fn contract(point: &str) -> Value {
  json!({
    "$format": pact_janus_kernel::contract::FORMAT,
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [ {
      "description": "a box", "transport": { "kind": "line", "mode": "passive" },
      "parts": { "request": { "line": { "shape": "equality", "example": "box?" } },
                 "response": { "body": { "shape": "box:size", "max": 60, "example": 9 } } },
      "selection": { "report": {}, "variants": [ {
        "id": format!("response.body#size={point}"), "origin": "covering",
        "assignment": [ { "dimension": "response.body#size", "point": point } ],
        "parts": { "request": { "line": { "content": "box?" } },
                   "response": { "body": { "content": 3 } } } } ] } } ] })
}

fn verify(answer: Value, point: &str) -> (String, String) {
  let mut engine = engine(sizes, answer);
  let started = call(
    &mut engine,
    "verification/verify",
    json!({ "source": { "kind": "inline", "contracts": [contract(point)] },
            "target": { "transports": [ { "transport": "line" } ], "components": declared() } }),
  );
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("{started}"))
    .to_string();
  let mut seen = String::new();
  for _ in 0..100 {
    let polled = call(
      &mut engine,
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
    );
    for event in polled["ok"]["events"]
      .as_array()
      .unwrap_or_else(|| panic!("{polled}"))
    {
      seen.push_str(&event.to_string());
      if event["last"] == json!(true) {
        return (
          event["payload"]["status"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
          seen,
        );
      }
    }
  }
  panic!("the run never finished: {seen}");
}

#[rstest::rstest]
#[case::what_the_point_admits(json!(4), "small", "verified")]
#[case::what_only_the_whole_operator_admits(json!(50), "small", "failed")]
#[case::the_wider_point(json!(50), "large", "verified")]
#[case::a_point_no_longer_declared(json!(4), "tiny", "failed")]
fn a_provider_is_held_to_the_point_a_variant_records(
  #[case] answer: Value,
  #[case] point: &str,
  #[case] status: &str,
) {
  let (verdict, seen) = verify(answer, point);
  assert_eq!(verdict, status, "{seen}");
  assert_eq!(seen.contains("does not declare"), point == "tiny", "{seen}");
}

/// The `line` transport as a built-in, its handshake declaring what `transport` does.
fn line(transport: Arc<dyn TransportComponent>) -> component::NativeComponent {
  let entry = component::wire::transport_entry(
    "line",
    &["drive"],
    &transport.content_slots(),
    &component::KindDeclarations::of(transport.as_ref()),
  );
  component::NativeComponent::new(json!({
    "component-protocol-version": 1,
    "component": { "name": "line", "version": "1.0.0" },
    "interfaces": ["transport"],
    "contributes": { "transports": [entry] }
  }))
  .with_transport(transport)
}
