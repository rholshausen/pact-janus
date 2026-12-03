//! Staged plan S5.2f1 (ADR 0115): a pact plugin's interaction as a Janus contract records it. `upgrade/pact`
//! writes one when the host says how to start the plugin's bridge, and a verification declares the bridge
//! from the contract, its configuration restored, wherever the contract came from.
//!
//! The bridge is a stub whose handshake describes a content matcher for `application/matt` and a `grpc`
//! transport, as `janus-plugin-bridge` does. S1.1's harness runs the real plugins, on each pact and on the
//! contract it upgrades into (`corpora/verifier/plugins/`).

use pact_janus_kernel::broker::{
  BrokerClient, BrokerDescriptor, ContractsPublished, ContractsToPublish, FetchRequest, FetchedPact,
  FetchedShape, PublishRequest, ReportToPublish, ShapeRequest, ShapeToPublish,
};
use pact_janus_kernel::component::{
  self, Apply, ApplyResult, ComponentDeclaration, ComponentError, ComponentLoader, Loaded, MatcherComponent,
  SlotValue, TransportComponent,
};
use pact_janus_kernel::protocol::{Engine, Threads};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap()
}

/// What the bridge was asked to prepare, and how each bridge was declared.
#[derive(Default)]
struct StubBridge {
  prepared: Mutex<Vec<component::Parts>>,
  declared: Mutex<Vec<Vec<String>>>,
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
  fn prepares(&self, _: &str) -> bool {
    true
  }
  fn prepare(&self, req: component::Prepare) -> Result<component::PrepareResult, ComponentError> {
    self.prepared.lock().unwrap().push(req.parts);
    let request = component::Part::from([("metadata".to_string(), slot(json!({})))]);
    Ok(component::PrepareResult {
      parts: component::Parts::from([("request".to_string(), request)]),
    })
  }
  fn start(&self, _: component::Start) -> Result<component::StartResult, ComponentError> {
    Ok(component::StartResult { endpoint: json!({}) })
  }
  fn stop(&self, _: component::Stop) -> Result<component::StopResult, ComponentError> {
    Ok(component::StopResult::default())
  }
  fn send(&self, _: component::Send) -> Result<component::SendResult, ComponentError> {
    let response = component::Part::from([("verdict".to_string(), slot(json!({ "ok": true })))]);
    Ok(component::SendResult {
      reply: Some(component::Parts::from([("response".to_string(), response)])),
      output: Vec::new(),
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
  fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
    Ok(ApplyResult {
      results: req.values.iter().map(|_| json!({ "status": "ok" })).collect(),
    })
  }
}

struct StubLoader(Arc<StubBridge>);

impl ComponentLoader for StubLoader {
  fn name(&self) -> &str {
    "stub"
  }
  fn sources(&self) -> &[&str] {
    &["stub"]
  }
  fn load(&self, declaration: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    let args = serde_json::to_value(&declaration.source.args).unwrap();
    self
      .0
      .declared
      .lock()
      .unwrap()
      .push(serde_json::from_value(args).unwrap_or_default());
    Ok(Loaded {
      hello: json!({
        "component-protocol-version": 1,
        "component": { "name": "pact-plugin-matt", "version": "0.1.1" },
        "interfaces": ["matcher", "transport"],
        "contributes": {
          "actions": [ { "name": "pact-plugin-matt:compare-contents" }, { "name": "pact-plugin-matt:verdict" } ],
          "transports": [ { "kind": "grpc", "roles": ["drive"], "prepares": true,
                            "exchange-parts": { "initiating": "request", "answering": "response" } } ]
        },
        "capabilities": { "pact-plugin": {
          "name": "matt", "version": "0.1.1", "interface-version": 1,
          "catalogue": [
            { "type": "content-matcher", "key": "matt", "content-types": ["application/matt"],
              "action": "pact-plugin-matt:compare-contents", "values": {} },
            { "type": "transport", "key": "grpc", "kind": "grpc", "action": "pact-plugin-matt:verdict", "values": {} }
          ]
        } }
      }),
      content: None,
      transport: Some(self.0.clone()),
      matcher: Some(self.0.clone()),
      hook: None,
      fetched: None,
    })
  }
}

/// A broker that serves one document and publishes nothing.
struct OneDocument(Value);

impl BrokerClient for OneDocument {
  fn fetch_for_verification(&self, _: &FetchRequest) -> Result<Vec<FetchedPact>, ComponentError> {
    Ok(vec![FetchedPact {
      document: self.0.clone(),
      pending: false,
      wip: false,
      notices: Vec::new(),
      handle: json!({}),
      publishable: false,
    }])
  }
  fn fetch_pact(&self, _: &BrokerDescriptor, _: &str) -> Result<FetchedPact, ComponentError> {
    unreachable!("nothing is fetched by its URL")
  }
  fn publish_results(&self, _: &PublishRequest<'_>) -> Result<(), ComponentError> {
    unreachable!("nothing is published")
  }
  fn publish_contracts(&self, _: &ContractsToPublish<'_>) -> Result<ContractsPublished, ComponentError> {
    unreachable!("nothing is published")
  }
  fn publish_provider_shape(&self, _: &ShapeToPublish<'_>) -> Result<ContractsPublished, ComponentError> {
    unreachable!("nothing is published")
  }
  fn fetch_provider_shape(&self, _: &ShapeRequest<'_>) -> Result<Option<FetchedShape>, ComponentError> {
    unreachable!("no shape is fetched")
  }
  fn publish_report(&self, _: &ReportToPublish<'_>) -> Result<(), ComponentError> {
    unreachable!("nothing is published")
  }
}

fn engine(bridge: &Arc<StubBridge>) -> Engine {
  let mut engine = Engine::with_components(HashMap::new(), None);
  engine.register_background(Arc::new(Threads));
  engine.register_component_loader(Arc::new(StubLoader(bridge.clone())));
  send(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" }, "capabilities": {} }),
  );
  engine
}

fn plugin_bridge() -> Value {
  json!({ "source": { "kind": "stub" } })
}

fn configuration() -> Value {
  json!({ "d1": { "descriptors": "a-descriptor-set" } })
}

fn pact(interactions: Value) -> Value {
  json!({
    "consumer": { "name": "web" }, "provider": { "name": "matt" },
    "interactions": interactions,
    "metadata": {
      "pactSpecification": { "version": "4.0" },
      "plugins": [ { "name": "matt", "version": "0.1.1", "configuration": configuration() } ]
    }
  })
}

fn grpc_pact() -> Value {
  pact(json!([ {
    "type": "Synchronous/Messages", "description": "a call", "transport": "grpc", "key": "k1",
    "providerStates": [ { "name": "a calculator", "params": { "units": "cm" } } ],
    "pluginConfiguration": { "matt": { "service": "Calculator/one" } },
    "request": { "contents": { "content": "AAE=", "contentType": "application/matt", "encoded": "base64" } },
    "response": [ { "contents": { "content": "AgM=", "contentType": "application/matt", "encoded": "base64" } } ]
  } ]))
}

fn http_pact() -> Value {
  let body = |text: &str| json!({ "content": text, "contentType": "application/matt", "encoded": false });
  pact(json!([ {
    "type": "Synchronous/HTTP", "description": "a MATT request",
    "pluginConfiguration": { "matt": { "request": { "half": "asked" }, "response": { "half": "answered" } } },
    "request": { "method": "POST", "path": "/matt", "body": body("MATThelloMATT") },
    "response": { "status": 200, "body": body("MATTworldMATT") }
  } ]))
}

fn upgrade(engine: &mut Engine, pact: Value) -> Value {
  let answer = send(
    engine,
    "upgrade/pact",
    json!({ "pact": pact, "options": { "plugin-bridge": plugin_bridge() } }),
  );
  assert_eq!(
    answer["ok"]["contract"]["interactions"].as_array().map(Vec::len),
    Some(1),
    "{answer}"
  );
  answer["ok"]["contract"].clone()
}

/// A verification of `source`, whose provider is the one optional binding this engine holds.
fn verify(engine: &mut Engine, source: Value, options: Value) -> Value {
  send(
    engine,
    "verification/verify",
    json!({ "source": source, "options": options, "target": { "transports": [
      { "transport": "http", "optional": true, "options": { "base-url": "http://127.0.0.1:8222" } }
    ] } }),
  )
}

fn summary(engine: &mut Engine, started: &Value) -> Value {
  let stream = started["ok"]["stream"]
    .as_str()
    .unwrap_or_else(|| panic!("{started}"));
  for _ in 0..100 {
    let polled = send(
      engine,
      "events/poll",
      json!({ "streams": [stream], "wait-ms": 5_000 }),
    );
    for event in polled["ok"]["events"].as_array().unwrap() {
      if event["last"] == json!(true) {
        return event["payload"].clone();
      }
    }
  }
  panic!("the run does not finish");
}

/// ADR 0115 decision 7: with no bridge nothing is loaded, and the interaction is dropped, saying why.
#[test]
fn a_pact_upgraded_with_no_bridge_drops_its_plugin_interaction() {
  let bridge = Arc::new(StubBridge::default());
  let answer = send(
    &mut engine(&bridge),
    "upgrade/pact",
    json!({ "pact": grpc_pact() }),
  );
  assert_eq!(answer["ok"]["contract"]["interactions"], json!([]));
  assert_eq!(answer["ok"]["contract"].get("plugin-configurations"), None);
  let dropped = &answer["ok"]["findings"][0];
  assert_eq!(dropped["code"], "interaction-dropped");
  let message = dropped["message"].as_str().unwrap();
  assert!(
    message.contains("'matt'") && message.contains("no bridge"),
    "{message}"
  );
  assert!(bridge.declared.lock().unwrap().is_empty());
}

/// Decisions 1 to 3: each body is its bridge's operator, the request compared closed and the response open,
/// with that part's configuration, and the pact's is stored once.
#[test]
fn a_plugin_body_upgrades_to_its_bridges_operator() {
  let contract = upgrade(&mut engine(&Arc::default()), http_pact());
  let interaction = &contract["interactions"][0];
  for (part, half, open, octets) in [
    ("request", "asked", false, "TUFUVGhlbGxvTUFUVA=="),
    ("response", "answered", true, "TUFUVHdvcmxkTUFUVA=="),
  ] {
    let body = &interaction["parts"][part]["body"];
    assert_eq!(body["shape"], "pact-plugin-matt:compare-contents");
    assert_eq!(body["content-type"], "application/matt");
    assert_eq!(body["allow-unexpected-keys"], open);
    assert_eq!(
      body["plugin-configuration"],
      json!({ "interaction": { "half": half } })
    );
    assert_eq!(
      (&body["example"], &body["encoded"]),
      (&json!(octets), &json!("base64"))
    );
  }
  assert!(
    interaction["requires"]
      .as_array()
      .unwrap()
      .contains(&json!({ "component": "matcher/pact-plugin-matt" })),
    "{interaction}"
  );
  let plugin = &interaction["plugins"][0];
  assert_eq!(
    (&plugin["name"], &plugin["version"]),
    (&json!("matt"), &json!("0.1.1"))
  );
  assert_eq!(
    contract["plugin-configurations"][plugin["configuration"].as_str().unwrap()],
    configuration()
  );
}

/// Decision 6: a generator in a body the plugin owns is one today's verifier has the plugin apply, so
/// dropping it is reported as a loss, and not as a generator that did nothing.
#[test]
fn a_generator_in_a_plugins_body_is_reported_as_lost() {
  let mut pact = http_pact();
  pact["interactions"][0]["request"]["generators"] =
    json!({ "body": { "$.one": { "type": "RandomInt", "min": 1, "max": 9 } } });
  let answer = send(
    &mut engine(&Arc::default()),
    "upgrade/pact",
    json!({ "pact": pact, "options": { "plugin-bridge": plugin_bridge() } }),
  );
  let findings = answer["ok"]["findings"].as_array().unwrap();
  let dropped: Vec<&Value> = findings
    .iter()
    .filter(|finding| finding["code"] == "generator-dropped")
    .collect();
  assert_eq!(dropped.len(), 1, "{answer}");
  let message = dropped[0]["message"].as_str().unwrap();
  assert!(
    message.contains("a pact plugin's") && !message.contains("ignores"),
    "{message}"
  );
}

/// Decision 5: the bridge is given for a contract what it is given for the pact, its configuration and the
/// exchange's provider-state values included, having been declared at the version the contract names.
#[test]
fn a_contracts_transport_is_driven_as_its_pacts_is() {
  let bridge = Arc::new(StubBridge::default());
  let mut engine = engine(&bridge);
  let contract = upgrade(&mut engine, grpc_pact());
  assert!(!contract["interactions"].to_string().contains("a-descriptor-set"));
  bridge.declared.lock().unwrap().clear();

  for document in [grpc_pact(), contract] {
    let started = verify(
      &mut engine,
      json!({ "kind": "inline", "contracts": [document] }),
      json!({ "plugin-bridge": plugin_bridge() }),
    );
    let summary = summary(&mut engine, &started);
    assert_eq!(summary["status"], "verified", "{summary}");
  }
  let prepared = bridge.prepared.lock().unwrap();
  assert_eq!(prepared.len(), 2);
  assert_eq!(prepared[0], prepared[1]);
  let request = &prepared[1]["request"];
  assert_eq!(
    request["pact"].content["metadata"]["plugins"][0]["configuration"],
    configuration()
  );
  assert_eq!(request["provider-state"].content, json!({ "units": "cm" }));
  assert_eq!(
    *bridge.declared.lock().unwrap(),
    vec![vec!["matt", "0.1.1"], vec!["matt", "0.1.1"]]
  );
}

/// A contract fetched inside the run requires a bridge that is loaded only then.
#[test]
fn a_contract_from_a_broker_is_verified_through_the_bridge_it_names() {
  let mut engine = engine(&Arc::default());
  let contract = upgrade(&mut engine, grpc_pact());
  engine.register_broker_client(Arc::new(OneDocument(contract)));
  let source = json!({ "kind": "broker", "broker": { "url": "http://broker.example" }, "provider": "matt" });
  let started = verify(
    &mut engine,
    source.clone(),
    json!({ "plugin-bridge": plugin_bridge() }),
  );
  let verified = summary(&mut engine, &started);
  assert_eq!(verified["status"], "verified", "{verified}");

  let started = verify(&mut engine, source, json!({}));
  let refused = summary(&mut engine, &started);
  assert_eq!(refused["error"]["code"], "component-unavailable", "{refused}");
}

/// Decision 2: with no bridge, nothing in the contract is verified in part.
#[test]
fn a_contract_with_no_bridge_is_refused_naming_it() {
  let mut engine = engine(&Arc::default());
  let contract = upgrade(&mut engine, http_pact());
  let refused = verify(
    &mut engine,
    json!({ "kind": "inline", "contracts": [contract] }),
    json!({}),
  );
  assert_eq!(refused["error"]["code"], "component-unavailable", "{refused}");
  assert_eq!(
    refused["error"]["details"]["component"],
    "matcher/pact-plugin-matt"
  );
}

/// Decision 3: a configuration that is not its digest's is never handed to a plugin, nor explained.
#[test]
fn a_contract_whose_configuration_was_changed_is_invalid() {
  let mut engine = engine(&Arc::default());
  let mut contract = upgrade(&mut engine, http_pact());
  let digest = contract["interactions"][0]["plugins"][0]["configuration"].clone();
  contract["plugin-configurations"][digest.as_str().unwrap()] = json!({ "d1": "other" });
  let refused = verify(
    &mut engine,
    json!({ "kind": "inline", "contracts": [contract.clone()] }),
    json!({ "plugin-bridge": plugin_bridge() }),
  );
  assert_eq!(refused["error"]["code"], "contract-invalid", "{refused}");
  assert_eq!(
    refused["error"]["details"]["problems"][0]["pointer"],
    "/source/contracts/0/interactions/0/plugins/0/configuration"
  );
  let explained = send(
    &mut engine,
    "verification/explain",
    json!({ "interaction": { "kind": "contract-interaction", "contract": contract, "index": 0 },
            "options": { "plugin-bridge": plugin_bridge() } }),
  );
  assert!(explained.get("error").is_some(), "{explained}");
}

/// A contract is the same bytes whenever it is written (contract-file spec §2.4), or a second run of the
/// same test is a `contract-conflict`. `pact_models` keeps rules and configuration in hash maps, whose order
/// changes from one reading to the next, and writes its own version into a pact's metadata.
#[test]
fn an_interaction_is_recorded_as_the_same_bytes_every_time() {
  let rules: Value = (0..8)
    .map(|field| {
      let rule = json!({ "combine": "AND", "matchers": [ { "match": "type" } ] });
      (format!("$.field{field}"), rule)
    })
    .collect::<serde_json::Map<_, _>>()
    .into();
  let configured: Value = (0..8)
    .map(|key| (format!("key{key}"), json!(key)))
    .collect::<serde_json::Map<_, _>>()
    .into();
  for (mut pact, slots) in [
    (http_pact(), ["/request", "/response"]),
    (grpc_pact(), ["/request", "/response/0"]),
  ] {
    let interaction = &mut pact["interactions"][0];
    interaction["pluginConfiguration"]["matt"] = configured.clone();
    for slot in slots {
      interaction.pointer_mut(slot).unwrap()["matchingRules"] = json!({ "body": rules.clone() });
    }
    pact["metadata"]["plugins"][0]["configuration"] = configured.clone();
    let written = |pact: &Value| upgrade(&mut engine(&Arc::default()), pact.clone()).to_string();
    let first = written(&pact);
    for _ in 0..5 {
      assert_eq!(written(&pact), first);
    }
    assert!(!first.contains("pactRust"), "the engine's own version: {first}");
  }
}
