//! Staged plan S5.2f2 (ADR 0115 decision 9, ADR 0116): a consumer session whose steps have a pact plugin
//! configure an interaction. The bridge is loaded when a step names its plugin, its answer becomes the
//! interaction as `pactffi_interaction_contents` makes it, a mock compares and fills the plugin's bodies
//! through it, and the contract names the plugin and verifies through its bridge.
//!
//! The bridge is a stub that answers as `janus-plugin-bridge` does. It serves two plugins: `toy`, which
//! returns configuration and generators, and `matt`, which like the real MATT plugin returns neither.
//! The TypeScript SDK's plugin tests use the real bridge and plugins.

use pact_janus_kernel::component::{
  Apply, ApplyResult, ComponentDeclaration, ComponentError, ComponentLoader, Generate, GenerateResult,
  Loaded, MatcherComponent,
};
use pact_janus_kernel::protocol::{Engine, Threads};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

#[derive(Default)]
struct Stub {
  declared: Mutex<Vec<Vec<String>>>,
  applied: Mutex<Vec<Apply>>,
  generated: Mutex<Vec<Generate>>,
  filled: AtomicUsize,
  fill_fails: AtomicBool,
}

struct StubBridge(Arc<Stub>);

fn base64(text: &str) -> String {
  use base64::Engine as _;
  base64::engine::general_purpose::STANDARD.encode(text)
}

fn text_of(value: &Value) -> String {
  use base64::Engine as _;
  let content = value["content"].as_str().unwrap_or_default();
  match value["encoded"].as_str() {
    Some("base64") => {
      String::from_utf8(base64::engine::general_purpose::STANDARD.decode(content).unwrap()).unwrap()
    }
    _ => content.to_string(),
  }
}

impl MatcherComponent for StubBridge {
  fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
    self.0.applied.lock().unwrap().push(req.clone());
    let argument = req.config.as_ref().map(|config| config["arguments"][0].clone());
    let value = &req.values[0];
    let (plugin, action) = req.action.split_once(':').unwrap();
    let result = match action {
      "configure-contents" if value["content"].get("refuse").is_some() => {
        json!({ "status": "error", "message": "Request to configure interaction failed: no" })
      }
      "configure-contents" => {
        let toy = plugin == "pact-plugin-toy";
        let contents: Vec<Value> = value["content"]
          .as_object()
          .unwrap()
          .iter()
          .map(|(part, text)| {
            let text = text.as_str().unwrap();
            let mut contents = json!({ "part": part, "contents": {
              "content": base64(text), "encoded": "base64",
              "content-type": argument.as_ref().unwrap()["content-type"], "hint": "default" } });
            if toy {
              contents["rules"] = json!({ "$.a": [ { "type": "regex", "values": { "regex": "\\d+" } } ] });
              contents["generators"] =
                json!({ "$.a": { "type": "RandomInt", "values": { "min": 1, "max": 9 } } });
              contents["metadata"] = json!({ "of": part });
              contents["plugin-configuration"] = json!({ "interaction": { "for": text }, "pact": {} });
              // A list, as the protobuf plugin's expectations are, and the type as the plugin spells it.
              if text.starts_with("listed") {
                contents["plugin-configuration"]["interaction"]["each"] = json!([text]);
                contents["contents"]["content-type"] = json!("application/toy;charset=UTF-8");
                contents["metadata-rules"] = json!({ "of": [ { "type": "type" } ] });
              }
            }
            contents
          })
          .collect();
        let mut answer = json!({ "contents": contents });
        if toy {
          let first = value["content"].as_object().unwrap().values().next().unwrap();
          let key = first.as_str().unwrap();
          answer["plugin-configuration"] = json!({ "interaction": {}, "pact": { key: "a-descriptor" } });
        }
        json!({ "status": "value", "value": { "value": answer } })
      }
      "generate-content" if self.0.fill_fails.load(Ordering::SeqCst) => {
        json!({ "status": "error", "message": "nothing to generate" })
      }
      "generate-content" => {
        let count = self.0.filled.fetch_add(1, Ordering::SeqCst) + 1;
        json!({ "status": "value", "value": { "of": "bytes", "encoded": "base64",
                "value": base64(&format!("{} filled {count}", text_of(value))) } })
      }
      // A plugin compares what a body says, so a trailing line break is no difference.
      _ => {
        let expected = text_of(&argument.unwrap()["expected"]);
        let actual = text_of(value);
        if actual.trim_end() == expected {
          json!({ "status": "ok" })
        } else {
          json!({ "status": "error", "message": format!("expected '{expected}' but got '{actual}'") })
        }
      }
    };
    Ok(ApplyResult {
      results: vec![result],
    })
  }

  /// The content generator, as a generator a contract's shape names (ADR 0120 decision 2): asked with the
  /// body's octets, it answers with octets.
  fn generate(&self, req: Generate) -> Result<GenerateResult, ComponentError> {
    self.0.generated.lock().unwrap().push(req.clone());
    if self.0.fill_fails.load(Ordering::SeqCst) {
      return Err(ComponentError::generate_failed(
        &req.generator,
        "nothing to generate",
      ));
    }
    let context = req.context.unwrap_or_default();
    let count = self.0.filled.fetch_add(1, Ordering::SeqCst) + 1;
    Ok(GenerateResult {
      value: json!(base64(&format!(
        "{} filled {count}",
        text_of(&context["example"])
      ))),
      encoded: Some("base64".to_string()),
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
  fn load(&self, declaration: &ComponentDeclaration) -> Result<Loaded, ComponentError> {
    let args: Vec<String> =
      serde_json::from_value(serde_json::to_value(&declaration.source.args).unwrap()).unwrap();
    // With no version, the newest installed.
    let version = args.get(1).cloned().unwrap_or_else(|| "1.0.0".to_string());
    let name = args[0].clone();
    self.0.declared.lock().unwrap().push(args);
    let component = format!("pact-plugin-{name}");
    let action = |action: &str| format!("{component}:{action}");
    let types = json!([format!("application/{name}")]);
    let mut actions = vec![
      json!({ "name": action("compare-contents") }),
      json!({ "name": action("configure-contents") }),
    ];
    let mut catalogue = vec![
      json!({ "type": "content-matcher", "key": name, "content-types": types, "values": {},
              "action": action("compare-contents"), "configure": action("configure-contents") }),
    ];
    let mut generators = Vec::new();
    if name == "toy" {
      actions.push(json!({ "name": action("generate-content") }));
      generators.push(json!({ "name": action("generate-content") }));
      catalogue.push(
        json!({ "type": "content-generator", "key": name, "content-types": types, "values": {},
                "action": action("generate-content"), "generator": action("generate-content") }),
      );
    }
    Ok(Loaded {
      hello: json!({
        "component-protocol-version": 1,
        "component": { "name": component, "version": version },
        "interfaces": ["matcher"],
        "contributes": { "actions": actions, "generators": generators },
        "capabilities": { "pact-plugin": {
          "name": name, "version": version, "interface-version": 1, "catalogue": catalogue } }
      }),
      content: None,
      transport: None,
      matcher: Some(Arc::new(StubBridge(self.0.clone()))),
      hook: None,
      fetched: None,
    })
  }
}

fn engine(stub: &Arc<Stub>) -> Engine {
  let mut engine = Engine::new();
  engine
    .register_component(pact_janus_component_http::component())
    .unwrap();
  engine
    .register_component(pact_janus_component_json::component())
    .unwrap();
  engine.register_background(Arc::new(Threads));
  engine.register_component_loader(Arc::new(StubLoader(stub.clone())));
  ok(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" }, "capabilities": {} }),
  );
  engine
}

fn session(engine: &mut Engine, bridge: bool) -> Value {
  let mut config = json!({ "consumer": { "name": "web" }, "provider": { "name": "svc" } });
  if bridge {
    config["plugin-bridge"] = json!({ "source": { "kind": "stub" } });
  }
  ok(engine, "consumer-session/create", json!({ "config": config }))["session"].clone()
}

fn using(plugin: &str) -> Value {
  json!({ "call": "using_plugin", "plugin": plugin, "version": "1.0.0" })
}

fn contents(part: &str, plugin: &str, definition: Value) -> Value {
  json!({ "call": "interaction_contents", "part": part,
          "content_type": format!("application/{plugin}"), "contents": definition.to_string() })
}

fn http(description: &str, plugin: &str, request: &str, response: &str) -> Vec<Value> {
  vec![
    json!({ "call": "upon_receiving", "description": description }),
    using(plugin),
    json!({ "call": "with_request", "method": "POST", "path": format!("/{request}") }),
    contents("request", plugin, json!({ "request": request })),
    json!({ "call": "response_status_v2", "status": "200" }),
    contents("response", plugin, json!({ "response": response })),
  ]
}

fn add(engine: &mut Engine, session: &Value, steps: Vec<Value>) -> Value {
  send(
    engine,
    "consumer-session/add-pact-interaction",
    json!({ "session": session, "pact": { "steps": steps } }),
  )
}

/// Arm an interaction's one variant, and answer what serving it answered.
fn arm(engine: &mut Engine, session: &Value, handle: &Value) -> Value {
  let named = json!({ "session": session, "handle": handle });
  ok(engine, "consumer-session/variants", named.clone());
  let mut variant = named;
  variant["variant"] = json!("base");
  ok(engine, "consumer-session/serve-variant", variant)
}

fn start_mock(engine: &mut Engine, session: &Value) -> String {
  let started = ok(
    engine,
    "consumer-session/start-transport",
    json!({ "session": session, "transport": "http" }),
  );
  started["endpoint"]["base-url"].as_str().unwrap().to_string()
}

fn post(url: &str, plugin: &str, body: &str) -> (u16, String) {
  let agent: ureq::Agent = ureq::Agent::config_builder()
    .http_status_as_error(false)
    .build()
    .into();
  let mut answer = agent
    .post(url)
    .header("content-type", &format!("application/{plugin}"))
    .send(body)
    .unwrap();
  (
    answer.status().as_u16(),
    answer.body_mut().read_to_string().unwrap(),
  )
}

fn finalise(engine: &mut Engine, session: &Value, handles: &[&Value]) -> Value {
  for handle in handles {
    ok(
      engine,
      "consumer-session/report-variant",
      json!({ "session": session, "handle": handle, "variant": "base", "status": "passed" }),
    );
  }
  ok(engine, "consumer-session/finalise", json!({ "session": session }))
}

/// A bridge loaded after the mock started compares what arrives, through the plugin: pact-js's facade
/// starts its mock before it adds an interaction. MATT gives no configuration, and its body is still its
/// own (ADR 0116 decision 1).
#[test]
fn a_running_mock_compares_through_a_bridge_loaded_after_it_started() {
  let stub = Arc::new(Stub::default());
  let mut engine = engine(&stub);
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let added = add(&mut engine, &session, http("matt", "matt", "hello", "world"));
  let handle = added["ok"]["handle"].clone();
  arm(&mut engine, &session, &handle);

  assert_eq!(
    post(&format!("{mock}/hello"), "matt", "hello\n"),
    (200, "world".to_string())
  );
  assert_eq!(*stub.declared.lock().unwrap(), vec![vec!["matt", "1.0.0"]]);
  let compared = stub.applied.lock().unwrap();
  let compared = compared
    .iter()
    .find(|apply| apply.action.ends_with(":compare-contents"))
    .unwrap();
  let argument = &compared.config.as_ref().unwrap()["arguments"][0];
  assert_eq!(argument["allow-unexpected-keys"], false);

  let finalised = finalise(&mut engine, &session, &[&handle]);
  let interaction = &finalised["contract"]["interactions"][0];
  assert_eq!(
    interaction["plugins"],
    json!([{ "name": "matt", "version": "1.0.0" }])
  );
  for part in ["request", "response"] {
    assert_eq!(
      interaction["parts"][part]["body"]["shape"],
      "pact-plugin-matt:compare-contents"
    );
  }
  assert_eq!(finalised["contract"].get("plugin-configurations"), None);
}

/// What the plugin finds wrong fails the variant, and the contract is withheld.
#[test]
fn a_request_the_plugin_refuses_fails_the_variant() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let added = add(&mut engine, &session, http("matt", "matt", "hello", "world"));
  let handle = added["ok"]["handle"].clone();
  arm(&mut engine, &session, &handle);
  let (status, said) = post(&format!("{mock}/hello"), "matt", "other");
  assert_eq!(status, 500);
  assert!(said.contains("expected 'hello' but got 'other'"), "{said}");
  let finalised = finalise(&mut engine, &session, &[&handle]);
  assert_eq!(finalised["results"][0]["status"], "failed");
  assert!(finalised["contract"].is_null(), "{finalised}");
}

/// ADR 0120 decisions 2 and 7: a body the plugin generates is filled for every reply by the content
/// generator its shape names, from the octets it was written as, which are what the contract records.
/// The request's is recorded too, for a verifier to fill, and nothing is dropped.
#[test]
fn a_plugin_fills_its_response_body_each_time_it_is_served() {
  let stub = Arc::new(Stub::default());
  let mut engine = engine(&stub);
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let added = add(&mut engine, &session, http("toy", "toy", "ask", "answer"));
  let dropped: Vec<&str> = added["ok"]["findings"]
    .as_array()
    .unwrap()
    .iter()
    .filter(|finding| finding["code"] == "generator-dropped")
    .map(|finding| finding["path"].as_str().unwrap())
    .collect();
  assert_eq!(dropped, Vec::<&str>::new());
  let handle = added["ok"]["handle"].clone();
  arm(&mut engine, &session, &handle);
  // Adding the interaction asked each generator once, as it asks every generator a shape names (ADR
  // 0085), so the replies' count from there.
  let asked = stub.filled.load(Ordering::SeqCst);
  let url = format!("{mock}/ask");
  let filled = |n: usize| (200, format!("answer filled {}", asked + n));
  assert_eq!(post(&url, "toy", "ask"), filled(1));
  assert_eq!(post(&url, "toy", "ask"), filled(2));
  // One that cannot be filled is served as it was written, as today's mock serves it.
  stub.fill_fails.store(true, Ordering::SeqCst);
  assert_eq!(post(&url, "toy", "ask"), (200, "answer".to_string()));

  let generated = stub.generated.lock().unwrap();
  let asked = generated
    .iter()
    .find(|generate| generate.generator == "pact-plugin-toy:generate-content")
    .unwrap();
  let config = asked.config.as_ref().unwrap();
  assert_eq!(config["generators"]["$.a"]["type"], "RandomInt");
  assert_eq!(asked.context.as_ref().unwrap()["side"], "consumer");
  drop(generated);

  let finalised = finalise(&mut engine, &session, &[&handle]);
  let interaction = &finalised["contract"]["interactions"][0];
  let recorded = &interaction["selection"]["variants"][0]["parts"];
  assert_eq!(text_of(&recorded["response"]["body"]), "answer");
  for part in ["request", "response"] {
    let generator = &interaction["parts"][part]["body"]["generator"];
    assert_eq!(generator["name"], "pact-plugin-toy:generate-content", "{part}");
    // The pact's half of the configuration is stored once, by its digest (ADR 0120 decision 4).
    assert_eq!(
      generator["config"]["plugin-configuration"].get("pact"),
      None,
      "{part}"
    );
  }
}

/// ADR 0115 decisions 3 and 4: an interaction's configuration is what the plugin gave for it alone,
/// whatever else its session recorded, and is out of the interaction, under its digest.
#[test]
fn an_interactions_configuration_does_not_depend_on_what_else_was_recorded() {
  let record = |names: &[&str]| {
    let mut engine = engine(&Arc::default());
    let session = session(&mut engine, true);
    let mock = start_mock(&mut engine, &session);
    let mut handles = Vec::new();
    for name in names {
      let added = add(&mut engine, &session, http(name, "toy", name, "answer"));
      let handle = added["ok"]["handle"].clone();
      arm(&mut engine, &session, &handle);
      assert_eq!(post(&format!("{mock}/{name}"), "toy", name).0, 200);
      handles.push(handle);
    }
    let handles: Vec<&Value> = handles.iter().collect();
    finalise(&mut engine, &session, &handles)["contract"].clone()
  };
  let alone = record(&["a"]);
  let both = record(&["b", "a"]);
  assert_eq!(alone["interactions"][0], both["interactions"][0]);
  let digest = alone["interactions"][0]["plugins"][0]["configuration"]
    .as_str()
    .unwrap();
  // The request's configuration and the response's, which are one interaction's.
  let stored = json!({ "a": "a-descriptor", "answer": "a-descriptor" });
  assert_eq!(alone["plugin-configurations"][digest], stored);
  assert_eq!(
    both["plugin-configurations"].as_object().map(|all| all.len()),
    Some(2)
  );
  assert!(!both["interactions"].to_string().contains("a-descriptor"));
}

/// The plugin is handed its whole configuration when the mock asks it to compare or fill a body, as a
/// verifier hands it: the protobuf plugin can read nothing without its descriptors.
#[test]
fn a_mock_hands_the_plugin_its_configuration() {
  let stub = Arc::new(Stub::default());
  let mut engine = engine(&stub);
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let added = add(&mut engine, &session, http("toy", "toy", "ask", "answer"));
  arm(&mut engine, &session, &added["ok"]["handle"]);
  assert_eq!(post(&format!("{mock}/ask"), "toy", "ask").0, 200);
  let applied = stub.applied.lock().unwrap();
  let compared = applied
    .iter()
    .find(|apply| apply.action == "pact-plugin-toy:compare-contents")
    .expect("no compare-contents");
  let generated = stub.generated.lock().unwrap();
  let filled = generated
    .iter()
    .find(|generate| generate.generator == "pact-plugin-toy:generate-content")
    .expect("no generate-content");
  for (asked, configured) in [
    (
      "compare-contents",
      &compared.config.as_ref().unwrap()["arguments"][0],
    ),
    ("generate-content", filled.config.as_ref().unwrap()),
  ] {
    // The interaction's is the last the plugin gave for it, as the FFI keeps it.
    assert_eq!(
      configured["plugin-configuration"],
      json!({
        "interaction": { "for": "answer" },
        "pact": { "ask": "a-descriptor", "answer": "a-descriptor" }
      }),
      "{asked}"
    );
  }
}

/// Messages are set up as `pactffi_interaction_contents` sets each kind up, and filled as they are handed
/// to the test.
#[test]
fn a_plugins_messages_are_handed_to_the_test() {
  let stub = Arc::new(Stub::default());
  let mut engine = engine(&stub);
  let session = session(&mut engine, true);
  let synchronous = add(
    &mut engine,
    &session,
    vec![
      json!({ "call": "new_sync_message_interaction", "description": "a call" }),
      using("toy"),
      contents("request", "toy", json!({ "request": "ping", "response": "pong" })),
    ],
  );
  let asynchronous = add(
    &mut engine,
    &session,
    vec![
      json!({ "call": "new_async_message", "description": "an event" }),
      using("toy"),
      contents("request", "toy", json!({ "event": "happened" })),
    ],
  );
  let (call, event) = (
    synchronous["ok"]["handle"].clone(),
    asynchronous["ok"]["handle"].clone(),
  );
  // Every part handed to the test is filled, as any generator's is (ADR 0120 decision 7).
  let parts = arm(&mut engine, &session, &call)["parts"].clone();
  assert!(
    text_of(&parts["request"]["body"]).starts_with("ping filled "),
    "{parts}"
  );
  assert!(
    text_of(&parts["message"]["body"]).starts_with("pong filled "),
    "{parts}"
  );
  let parts = arm(&mut engine, &session, &event)["parts"].clone();
  assert!(
    text_of(&parts["message"]["body"]).starts_with("happened filled "),
    "{parts}"
  );
  assert_eq!(parts["message"]["metadata"]["content"], json!({ "of": "event" }));

  let contract = finalise(&mut engine, &session, &[&call, &event])["contract"].clone();
  for interaction in contract["interactions"].as_array().unwrap() {
    assert_eq!(
      interaction["parts"]["message"]["body"]["shape"],
      "pact-plugin-toy:compare-contents"
    );
    assert_eq!(interaction["plugins"][0]["name"], "toy");
  }
}

/// A type no plugin claims is the core's, and an interaction that has only those is no plugin's.
#[test]
fn a_type_no_plugin_claims_is_set_up_by_the_core() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let added = add(
    &mut engine,
    &session,
    vec![
      json!({ "call": "upon_receiving", "description": "plain" }),
      using("matt"),
      json!({ "call": "with_request", "method": "POST", "path": "/plain" }),
      json!({ "call": "response_status_v2", "status": "200" }),
      json!({ "call": "interaction_contents", "part": "response", "content_type": "application/other",
              "contents": { "contents": { "as": "written" } } }),
    ],
  );
  let handle = added["ok"]["handle"].clone();
  assert!(!handle.is_null(), "{added}");
  arm(&mut engine, &session, &handle);
  assert_eq!(
    post(&format!("{mock}/plain"), "other", ""),
    (200, r#"{"as":"written"}"#.to_string())
  );
  let finalised = finalise(&mut engine, &session, &[&handle]);
  assert_eq!(finalised["contract"]["interactions"][0].get("plugins"), None);
}

/// Each refusal names what is wrong, and withholds the contract as any refused interaction does.
#[test]
fn what_a_session_cannot_do_is_refused_by_name() {
  let mut engine = engine(&Arc::default());
  let bare = session(&mut engine, false);
  let refused = add(&mut engine, &bare, http("matt", "matt", "a", "b"));
  assert_eq!(refused["error"]["code"], "component-unavailable", "{refused}");
  assert_eq!(refused["error"]["details"]["why"], "no-bridge");
  assert_eq!(refused["error"]["details"]["component"], "pact-plugin/matt");

  let session = session(&mut engine, true);
  assert!(add(&mut engine, &session, http("one", "matt", "a", "b"))["ok"].is_object());
  let mut other = http("two", "matt", "c", "d");
  other[1]["version"] = json!("2.0.0");
  let refused = add(&mut engine, &session, other);
  assert_eq!(refused["error"]["details"]["why"], "version", "{refused}");

  let mut steps = http("three", "matt", "e", "f");
  steps[3] = contents("request", "matt", json!({ "refuse": true }));
  steps.push(json!({ "call": "interaction_contents", "part": "response",
                     "content_type": "application/matt", "contents": "not json" }));
  steps.push(json!({ "call": "using_plugin", "version": "1.0.0" }));
  let mut unknown = contents("response", "matt", json!({}));
  unknown["library"] = json!("pact-ruby");
  steps.push(unknown);
  let refused = add(&mut engine, &session, steps);
  assert_eq!(refused["error"]["code"], "interaction-invalid", "{refused}");
  let problems = refused["error"]["details"]["problems"].as_array().unwrap();
  let pointers: Vec<&str> = problems
    .iter()
    .map(|problem| problem["pointer"].as_str().unwrap())
    .collect();
  assert_eq!(
    pointers,
    [
      "/pact/steps/3",
      "/pact/steps/6",
      "/pact/steps/7/plugin",
      "/pact/steps/8/library"
    ]
  );
  let said = problems[0]["message"].as_str().unwrap();
  assert!(
    said.contains("Request to configure interaction failed: no"),
    "{said}"
  );
}

/// `contents`, set up as pact-jvm sets them up.
fn jvm_contents(part: &str, plugin: &str, definition: Value) -> Value {
  let mut step = contents(part, plugin, definition);
  step["library"] = json!("pact-jvm");
  step
}

fn recorded(engine: &mut Engine, session: &Value, handles: &[&Value]) -> Vec<Value> {
  let finalised = finalise(engine, session, handles);
  finalised["contract"]["interactions"]
    .as_array()
    .unwrap_or_else(|| panic!("{finalised}"))
    .clone()
}

/// ADR 0118 decisions 1 and 2, for an HTTP interaction: each body is compared with its own part's
/// configuration, where the FFI's set-up compares both with the last, and its `Content-Type` is the
/// plugin's answer, written as pact-jvm writes one, unless the step says to add none.
#[test]
fn pact_jvms_set_up_keeps_each_http_parts_configuration() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let mut steps = http("both", "toy", "ask", "answer");
  steps[3] = jvm_contents("request", "toy", json!({ "request": "ask" }));
  steps[3]["content_type_header"] = json!(false);
  steps[5] = jvm_contents("response", "toy", json!({ "response": "listed" }));
  let added = add(&mut engine, &session, steps);
  let handle = added["ok"]["handle"].clone();
  assert!(handle.is_string(), "{added}");
  arm(&mut engine, &session, &handle);
  assert_eq!(post(&format!("{mock}/ask"), "toy", "ask").0, 200);
  let interactions = recorded(&mut engine, &session, &[&handle]);
  let parts = &interactions[0]["parts"];
  let configured = |part: &str| parts[part]["body"]["plugin-configuration"]["interaction"].clone();
  assert_eq!(configured("request"), json!({ "for": "ask" }));
  assert_eq!(
    configured("response"),
    json!({ "for": "listed", "each": ["listed"] })
  );
  let values = &interactions[0]["selection"]["variants"][0]["parts"];
  assert_eq!(values["request"].get("headers"), None, "{values}");
  assert_eq!(
    values["response"]["headers"]["content"]["content-type"],
    json!(["application/toy; charset=UTF-8"]),
    "{values}"
  );
}

/// ADR 0118 decision 1, for messages: what the plugin configured for each of a message's parts is shared by
/// them all and merged into itself, which repeats a list, and an asynchronous message keeps its metadata
/// rules.
#[test]
fn pact_jvms_set_up_merges_a_messages_configuration_and_keeps_its_metadata_rules() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mut handles = Vec::new();
  for (call, definition) in [
    (
      "new_sync_message_interaction",
      json!({ "request": "listed?", "response": "listed!" }),
    ),
    ("new_async_message", json!({ "message": "listed" })),
  ] {
    let added = add(
      &mut engine,
      &session,
      vec![
        json!({ "call": call, "description": call }),
        using("toy"),
        jvm_contents("request", "toy", definition),
      ],
    );
    let handle = added["ok"]["handle"].clone();
    assert!(handle.is_string(), "{added}");
    arm(&mut engine, &session, &handle);
    handles.push(handle);
  }
  let interactions = recorded(&mut engine, &session, &[&handles[0], &handles[1]]);
  let [asynchronous, synchronous] = interactions.as_slice() else {
    panic!("{interactions:?}");
  };
  let configured = |interaction: &Value| {
    interaction["parts"]["message"]["body"]["plugin-configuration"]["interaction"].clone()
  };
  // The last part's value, and its list twice, as pact-jvm writes a gRPC interaction's expectations.
  assert_eq!(
    configured(synchronous),
    json!({ "for": "listed!", "each": ["listed!", "listed!"] })
  );
  assert_eq!(
    configured(asynchronous),
    json!({ "for": "listed", "each": ["listed"] })
  );
  let metadata = &asynchronous["parts"]["message"]["metadata"];
  assert_eq!(metadata["members"]["of"]["shape"], "type", "{metadata}");
}

/// ADR 0118 decision 1: a type no plugin claims is read as pact-jvm's core content matchers read it, from
/// the definition's `body`, and with none of them it is the definition itself.
#[test]
fn pact_jvms_set_up_reads_a_core_types_body() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let mut handles = Vec::new();
  for (content_type, definition, served) in [
    ("application/json", json!({ "body": { "a": 1 } }), "{\"a\":1}"),
    ("application/x-other", json!({ "b": 2 }), "{\"b\":2}"),
  ] {
    let path = content_type.replace('/', "-");
    let mut response = jvm_contents("response", "toy", definition);
    response["content_type"] = json!(content_type);
    let added = add(
      &mut engine,
      &session,
      vec![
        json!({ "call": "upon_receiving", "description": content_type }),
        using("toy"),
        json!({ "call": "with_request", "method": "POST", "path": format!("/{path}") }),
        json!({ "call": "response_status_v2", "status": "200" }),
        response,
      ],
    );
    let handle = added["ok"]["handle"].clone();
    assert!(handle.is_string(), "{added}");
    arm(&mut engine, &session, &handle);
    assert_eq!(
      post(&format!("{mock}/{path}"), "toy", ""),
      (200, served.to_string())
    );
    handles.push(handle);
  }
  let handles: Vec<&Value> = handles.iter().collect();
  assert_eq!(recorded(&mut engine, &session, &handles).len(), 2);
}

/// ADR 0118 decision 7: a plugin named with no version is started with none, the contract names the one
/// that was loaded, and a step may name that one too.
#[test]
fn a_plugin_may_be_named_without_its_version() {
  let stub = Arc::new(Stub::default());
  let mut engine = engine(&stub);
  let session = session(&mut engine, true);
  let message = |description: &str, version: Option<&str>| {
    let mut step = json!({ "call": "using_plugin", "plugin": "matt" });
    if let Some(version) = version {
      step["version"] = json!(version);
    }
    vec![
      json!({ "call": "new_async_message", "description": description }),
      step,
      contents("request", "matt", json!({ "message": "hello" })),
    ]
  };
  let mut handles = Vec::new();
  for (description, version) in [("none", None), ("loaded", Some("1.0.0")), ("none again", None)] {
    let added = add(&mut engine, &session, message(description, version));
    let handle = added["ok"]["handle"].clone();
    assert!(handle.is_string(), "{added}");
    arm(&mut engine, &session, &handle);
    handles.push(handle);
  }
  assert_eq!(
    *stub.declared.lock().unwrap(),
    vec![vec!["matt".to_string()]],
    "one bridge"
  );
  let handles: Vec<&Value> = handles.iter().collect();
  for interaction in recorded(&mut engine, &session, &handles) {
    assert_eq!(
      interaction["plugins"],
      json!([{ "name": "matt", "version": "1.0.0" }])
    );
  }

  let session = self::session(&mut engine, true);
  assert!(add(&mut engine, &session, message("none", None))["ok"].is_object());
  let refused = add(&mut engine, &session, message("other", Some("2.0.0")));
  assert_eq!(refused["error"]["details"]["why"], "version", "{refused}");
}

/// `contents`, set up as pact_consumer sets them up.
fn rust_contents(part: &str, plugin: &str, definition: Value) -> Value {
  let mut step = contents(part, plugin, definition);
  step["library"] = json!("pact-rust");
  step
}

/// ADR 0131 decision 2, for an HTTP interaction: a part takes the contents that name it, else the contents
/// that name none; each body is compared with its own part's configuration; and its `Content-Type` is the
/// type the test named, whatever the plugin answered.
#[test]
fn pact_rusts_set_up_keeps_each_http_parts_configuration_and_the_type_the_test_named() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mock = start_mock(&mut engine, &session);
  let mut steps = http("both", "toy", "ask", "answer");
  steps[3] = rust_contents("request", "toy", json!({ "": "ask" }));
  steps[5] = rust_contents(
    "response",
    "toy",
    json!({ "response": "listed", "request": "not this" }),
  );
  let added = add(&mut engine, &session, steps);
  let handle = added["ok"]["handle"].clone();
  assert!(handle.is_string(), "{added}");
  arm(&mut engine, &session, &handle);
  assert_eq!(post(&format!("{mock}/ask"), "toy", "ask").0, 200);
  let interactions = recorded(&mut engine, &session, &[&handle]);
  let parts = &interactions[0]["parts"];
  let configured = |part: &str| parts[part]["body"]["plugin-configuration"]["interaction"].clone();
  assert_eq!(configured("request"), json!({ "for": "ask" }));
  assert_eq!(
    configured("response"),
    json!({ "for": "listed", "each": ["listed"] })
  );
  let values = &interactions[0]["selection"]["variants"][0]["parts"];
  for part in ["request", "response"] {
    assert_eq!(
      values[part]["headers"]["content"]["content-type"],
      json!(["application/toy"]),
      "{values}"
    );
  }
}

/// ADR 0131 decision 2, for messages: a synchronous message records its request's configuration, and an
/// asynchronous message its contents', neither merged with anything; an asynchronous message keeps no
/// metadata rules.
#[test]
fn pact_rusts_set_up_records_a_messages_own_configuration_and_no_asynchronous_metadata_rules() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mut handles = Vec::new();
  for (call, definition) in [
    (
      "new_sync_message_interaction",
      json!({ "request": "listed?", "response": "listed!" }),
    ),
    ("new_async_message", json!({ "message": "listed" })),
  ] {
    let added = add(
      &mut engine,
      &session,
      vec![
        json!({ "call": call, "description": call }),
        using("toy"),
        rust_contents("request", "toy", definition),
      ],
    );
    let handle = added["ok"]["handle"].clone();
    assert!(handle.is_string(), "{added}");
    arm(&mut engine, &session, &handle);
    handles.push(handle);
  }
  let interactions = recorded(&mut engine, &session, &[&handles[0], &handles[1]]);
  let [asynchronous, synchronous] = interactions.as_slice() else {
    panic!("{interactions:?}");
  };
  let configured = |interaction: &Value| {
    interaction["parts"]["message"]["body"]["plugin-configuration"]["interaction"].clone()
  };
  assert_eq!(
    configured(synchronous),
    json!({ "for": "listed?", "each": ["listed?"] })
  );
  assert_eq!(
    configured(asynchronous),
    json!({ "for": "listed", "each": ["listed"] })
  );
  let metadata = &asynchronous["parts"]["message"]["metadata"];
  assert_ne!(metadata["members"]["of"]["shape"], "type", "{metadata}");
}

/// ADR 0131 decision 2: a type no plugin claims is set up as each of pact_consumer's builders sets one up.
/// A message's `contents` is its body, as JSON, and a synchronous message's `request` and `response` are.
#[test]
fn pact_rusts_set_up_reads_a_core_types_message_as_its_builders_do() {
  let mut engine = engine(&Arc::default());
  let session = session(&mut engine, true);
  let mut served = Vec::new();
  let mut handles = Vec::new();
  for (call, definition) in [
    ("new_async_message", json!({ "contents": { "as": "written" } })),
    (
      "new_sync_message_interaction",
      json!({ "request": { "q": 1 }, "response": [ { "r": 2 } ] }),
    ),
  ] {
    let mut step = rust_contents("request", "toy", definition);
    step["content_type"] = json!("application/other");
    let added = add(
      &mut engine,
      &session,
      vec![json!({ "call": call, "description": call }), using("toy"), step],
    );
    let handle = added["ok"]["handle"].clone();
    assert!(handle.is_string(), "{added}");
    served.push(arm(&mut engine, &session, &handle)["parts"].clone());
    handles.push(handle);
  }
  assert_eq!(text_of(&served[0]["message"]["body"]), r#"{"as":"written"}"#);
  assert_eq!(
    served[0]["message"]["metadata"]["content"]["contentType"],
    "application/other"
  );
  assert_eq!(text_of(&served[1]["request"]["body"]), r#"{"q":1}"#);
  assert_eq!(text_of(&served[1]["message"]["body"]), r#"{"r":2}"#);
  let handles: Vec<&Value> = handles.iter().collect();
  for interaction in recorded(&mut engine, &session, &handles) {
    assert_eq!(interaction.get("plugins"), None, "{interaction}");
  }
}
