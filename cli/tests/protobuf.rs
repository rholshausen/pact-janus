//! S5.12's exit (ADR 0123 decision 6): a Janus contract with protobuf bodies, recorded by a consumer
//! session with the protobuf component built for WASM, verifies against the protobuf example's
//! provider, and `janus derive` writes the shape `janus check` checks it with.
//!
//! The provider is `corpora/verifier/plugins/protobuf-message`'s: pact-plugins' protobuf example, the
//! messages pact-jvm's consumer test expects, answered to a `produce-message` request. Its descriptors
//! are `plugin.proto`'s, which the consumer is granted and the verifier is not: the contract carries
//! what the consumer compiled.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_kernel::protocol::Engine;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const INIT: &str = "application/protobuf;message=.io.pact.plugin.InitPluginRequest";
const RESPONSE: &str = "application/protobuf;message=.io.pact.plugin.InteractionResponse";

fn repo(path: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)
}

fn temp(name: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("protobuf");
  std::fs::create_dir_all(&dir).expect("a temp dir");
  dir.join(name)
}

/// `janus-protobuf.wasm`, built once per test binary, into a target directory of its own so the build
/// does not wait on the one running these tests.
fn protobuf_wasm() -> &'static PathBuf {
  static WASM: OnceLock<PathBuf> = OnceLock::new();
  WASM.get_or_init(|| {
    let target = repo("target/protobuf-component");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(cargo)
      .current_dir(repo(""))
      .args([
        "build",
        "--release",
        "-p",
        "pact_janus_component_protobuf",
        "--target",
        "wasm32-wasip2",
        "--target-dir",
      ])
      .arg(&target)
      .status()
      .expect("cargo runs");
    assert!(
      status.success(),
      "the protobuf component builds for wasm32-wasip2"
    );
    target.join("wasm32-wasip2/release/pact_janus_component_protobuf.wasm")
  })
}

fn declaration(grant: Option<&Path>) -> Value {
  let mut declaration = json!({
    "name": "protobuf",
    "source": { "kind": "file", "reference": protobuf_wasm() }
  });
  if let Some(grant) = grant {
    declaration["grants"] = json!({ "fs": [ { "path": grant, "access": "read" } ] });
  }
  declaration
}

fn send(engine: &mut Engine, op: &str, body: Value) -> Value {
  let request = json!({ "type": "request", "id": "1", "op": op, "body": body });
  let response: Value =
    serde_json::from_slice(&engine.dispatch(&serde_json::to_vec(&request).unwrap())).unwrap();
  response
    .get("ok")
    .cloned()
    .unwrap_or_else(|| panic!("{op}: {response}"))
}

fn message(description: &str, content_type: &str, body: Value) -> Value {
  json!({
    "description": description,
    "transport": { "kind": "message", "mode": "emissive" },
    "parts": { "message": {
      "metadata": { "shape": "object", "members": {
        "contentType": { "shape": "http:media-type", "type": content_type, "example": content_type } } },
      "body": body
    } },
    "content-types": { "message": { "body": content_type } }
  })
}

/// pact-jvm's protobuf example's two messages, as a Janus consumer would write them: what the pact's
/// matching rules say, as shapes.
fn interactions() -> Vec<Value> {
  let generator = json!({ "shape": "object", "members": {
    "type": { "shape": "not-empty", "example": "DateTime" },
    "values": { "shape": "object", "members": { "format": { "shape": "equality", "example": "YYYY-MM-DD" } } } } });
  vec![
    message(
      "init plugin message",
      INIT,
      json!({ "shape": "object", "members": {
        "implementation": { "shape": "not-empty", "example": "pact-jvm-driver" },
        "version": { "shape": "semver", "example": "0.0.0" } } }),
    ),
    message(
      "Configure Interaction Response",
      RESPONSE,
      json!({ "shape": "object", "members": {
        "contents": { "shape": "object", "members": {
          "contentType": { "shape": "equality", "example": "application/json" },
          "content": { "shape": "type", "example": "e30=" } } },
        "rules": { "shape": "object", "members": {
          "$.test.one": { "shape": "object", "members": {
            "rule": { "shape": "array", "entries": [
              { "shape": "object", "members": { "type": { "shape": "not-empty", "example": "regex" } } } ] } } } } },
        "generators": { "shape": "object", "members": { "$.test.one": generator, "$.test.two": generator } } } }),
    ),
  ]
}

/// The consumer's run: each message handed to its test as the component encodes it, every test
/// passing, and the contract the session writes.
fn recorded_contract() -> Value {
  let mut engine = pact_janus_cli::register::native_engine();
  send(
    &mut engine,
    "engine/hello",
    json!({ "protocol-versions": [1], "host": { "name": "janus-test", "version": "0.0.0" },
            "capabilities": { "test-verdicts": {} } }),
  );
  let grant = repo("components/protobuf/tests/fixtures/plugin");
  let session = send(
    &mut engine,
    "consumer-session/create",
    json!({ "config": { "consumer": { "name": "protobuf-consumer" }, "provider": { "name": "protobuf-provider" },
                        "components": [declaration(Some(&grant))] } }),
  )["session"]
    .as_str()
    .unwrap()
    .to_string();
  for interaction in interactions() {
    let handle = send(
      &mut engine,
      "consumer-session/add-interaction",
      json!({ "session": session, "interaction": interaction }),
    )["handle"]
      .as_str()
      .unwrap()
      .to_string();
    let variants = send(
      &mut engine,
      "consumer-session/variants",
      json!({ "session": session, "handle": handle }),
    )["variants"]
      .as_array()
      .unwrap()
      .clone();
    for variant in variants {
      let served = send(
        &mut engine,
        "consumer-session/serve-variant",
        json!({ "session": session, "handle": handle, "variant": variant["id"] }),
      );
      let body = &served["parts"]["message"]["body"];
      assert_eq!(body["encoded"], "base64", "{body}");
      if interaction["description"] == "init plugin message" {
        // The example, as protobuf: field 1 "pact-jvm-driver", field 2 "0.0.0".
        assert_eq!(body["content"], "Cg9wYWN0LWp2bS1kcml2ZXISBTAuMC4w", "{body}");
      }
      send(
        &mut engine,
        "consumer-session/report-variant",
        json!({ "session": session, "handle": handle, "variant": variant["id"], "status": "passed" }),
      );
    }
  }
  send(
    &mut engine,
    "consumer-session/finalise",
    json!({ "session": session }),
  )["contract"]
    .clone()
}

/// The fixture's provider: each `produce-message` request answered with the route its description
/// names, as the verifier harness's scripted provider answers it.
fn provider(fixture: &str) -> String {
  let fixture: Value = serde_json::from_slice(
    &std::fs::read(repo(&format!("corpora/verifier/plugins/{fixture}/fixture.json"))).unwrap(),
  )
  .unwrap();
  let routes = fixture["provider"]["routes"].as_array().unwrap().clone();
  let server = tiny_http::Server::http("127.0.0.1:0").expect("a port");
  let port = server.server_addr().to_ip().unwrap().port();
  std::thread::spawn(move || {
    for mut request in server.incoming_requests() {
      let mut body = String::new();
      let _ = request.as_reader().read_to_string(&mut body);
      let asked: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
      let route = routes
        .iter()
        .find(|route| route["request"]["body"]["json"]["description"] == asked["description"]);
      let response = match route {
        Some(route) => {
          let answer = &route["response"];
          let octets = BASE64.decode(answer["body"]["base64"].as_str().unwrap()).unwrap();
          let mut response = tiny_http::Response::from_data(octets)
            .with_status_code(answer["status"].as_u64().unwrap() as u16);
          for (name, values) in answer["headers"].as_object().unwrap() {
            for value in values.as_array().unwrap() {
              response.add_header(
                tiny_http::Header::from_bytes(name.as_bytes(), value.as_str().unwrap().as_bytes()).unwrap(),
              );
            }
          }
          response
        }
        None => tiny_http::Response::from_data(Vec::new()).with_status_code(404),
      };
      let _ = request.respond(response);
    }
  });
  format!("http://127.0.0.1:{port}")
}

fn janus(args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_janus"))
    .args(args)
    .env("NO_COLOR", "1")
    .output()
    .expect("janus runs")
}

fn text(output: &Output) -> String {
  format!(
    "{}{}",
    String::from_utf8_lossy(&output.stdout),
    String::from_utf8_lossy(&output.stderr)
  )
}

/// The contract on disk, and a configuration declaring the component with no grant: a verifier needs
/// no `.proto`.
fn written() -> (String, String) {
  static WRITTEN: OnceLock<(String, String)> = OnceLock::new();
  WRITTEN
    .get_or_init(|| {
      let contract = recorded_contract();
      let path = temp("protobuf-consumer-protobuf-provider.json");
      std::fs::write(&path, serde_json::to_vec_pretty(&contract).unwrap()).unwrap();
      let config = temp("verifier.janus.yaml");
      std::fs::write(
        &config,
        format!(
          "version: 1\ncomponents:\n  - name: protobuf\n    source:\n      kind: file\n      reference: {}\n",
          serde_json::to_string(&protobuf_wasm().display().to_string()).unwrap()
        ),
      )
      .unwrap();
      (path.display().to_string(), config.display().to_string())
    })
    .clone()
}

#[test]
fn the_contract_records_the_descriptors_its_consumer_compiled() {
  let contract = recorded_contract();
  let schemas = contract["content-schemas"]
    .as_object()
    .expect("the contract keeps its schemas");
  assert_eq!(
    schemas.len(),
    1,
    "both messages are in one file, so one schema: {schemas:?}"
  );
  let digest = schemas.keys().next().unwrap();
  for interaction in contract["interactions"].as_array().unwrap() {
    assert_eq!(interaction["content-schemas"], json!([digest]), "{interaction}");
  }
  let set = <prost_types_set::FileDescriptorSet as prost_types_set::Decode>::decode(
    &BASE64
      .decode(schemas[digest]["content"].as_str().unwrap())
      .unwrap(),
  );
  assert_eq!(
    set,
    vec![
      "google/protobuf/struct.proto",
      "google/protobuf/wrappers.proto",
      "google/protobuf/empty.proto",
      "plugin.proto"
    ]
  );
}

#[test]
fn the_contract_verifies_against_the_protobuf_examples_provider_with_no_proto_files() {
  let (contract, config) = written();
  let output = janus(&[
    "verify",
    &contract,
    "--provider-url",
    &provider("protobuf-message"),
    "--config",
    &config,
  ]);
  assert_eq!(output.status.code(), Some(0), "{}", text(&output));
}

#[test]
fn a_provider_whose_message_breaks_the_shape_fails_at_the_field() {
  let (contract, config) = written();
  let output = janus(&[
    "verify",
    &contract,
    "--provider-url",
    &provider("protobuf-message-mismatch"),
    "--config",
    &config,
  ]);
  let said = text(&output);
  assert_eq!(output.status.code(), Some(1), "{said}");
  assert!(said.contains("$.message.body.implementation"), "{said}");
  assert!(said.contains("$.message.body.version"), "{said}");
}

#[test]
fn janus_derive_writes_the_shape_janus_check_checks_the_contract_with() {
  let (contract, _) = written();
  let shape = temp("protobuf-provider.shape.json");
  let derived = janus(&[
    "derive",
    &repo("components/protobuf/tests/fixtures/plugin/plugin.proto")
      .display()
      .to_string(),
    "--provider",
    "protobuf-provider",
    "--message",
    ".io.pact.plugin.InitPluginRequest",
    "--message",
    ".io.pact.plugin.InteractionResponse",
    "--write",
    &shape.display().to_string(),
  ]);
  assert_eq!(derived.status.code(), Some(0), "{}", text(&derived));

  let checked = janus(&[
    "check",
    &contract,
    "--provider-shape",
    &shape.display().to_string(),
    "--output",
    "json",
  ]);
  assert_eq!(checked.status.code(), Some(0), "{}", text(&checked));
  let report: Value = serde_json::from_slice(&checked.stdout).unwrap();
  let pair = &report["pairs"][0];
  assert_eq!(
    pair["subsumption"]["matched"], 2,
    "each message selected its entry: {pair}"
  );
  let findings: Vec<(&str, &str, &str)> = pair["findings"]
    .as_array()
    .unwrap()
    .iter()
    .map(|finding| {
      (
        finding["interaction"]["description"].as_str().unwrap(),
        finding["finding"]["path"].as_str().unwrap(),
        finding["finding"]["kind"].as_str().unwrap(),
      )
    })
    .collect();
  // What the `.proto` cannot promise and the consumer relied on: a message field and a wrapper may be
  // absent, a string is any string, and a map is compared with an object no checker decides.
  assert_eq!(
    findings,
    vec![
      (
        "Configure Interaction Response",
        "message.body.contents",
        "weaker-presence"
      ),
      (
        "Configure Interaction Response",
        "message.body.contents.content",
        "weaker-presence"
      ),
      (
        "Configure Interaction Response",
        "message.body.contents.contentType",
        "wider-values"
      ),
      (
        "Configure Interaction Response",
        "message.body.generators",
        "unreviewable"
      ),
      (
        "Configure Interaction Response",
        "message.body.rules",
        "unreviewable"
      ),
      (
        "init plugin message",
        "message.body.implementation",
        "wider-cardinality"
      ),
      ("init plugin message", "message.body.version", "broader-type"),
    ],
    "{report}"
  );
}

/// The file names in a descriptor set, read without a protobuf library: field 1 of each file, the
/// repeated field 1 of the set.
mod prost_types_set {
  pub struct FileDescriptorSet;
  pub trait Decode {
    fn decode(octets: &[u8]) -> Vec<String>;
  }
  impl Decode for FileDescriptorSet {
    fn decode(octets: &[u8]) -> Vec<String> {
      fields(octets)
        .into_iter()
        .filter(|(number, _)| *number == 1)
        .filter_map(|(_, file)| {
          fields(&file)
            .into_iter()
            .find(|(number, _)| *number == 1)
            .map(|(_, name)| String::from_utf8(name).unwrap())
        })
        .collect()
    }
  }

  /// Each length-delimited field, by number; other wire types are skipped.
  fn fields(mut octets: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let mut fields = Vec::new();
    while !octets.is_empty() {
      let (key, rest) = varint(octets);
      octets = rest;
      match key & 7 {
        0 => octets = varint(octets).1,
        1 => octets = &octets[8..],
        2 => {
          let (length, rest) = varint(octets);
          fields.push((key >> 3, rest[..length as usize].to_vec()));
          octets = &rest[length as usize..];
        }
        5 => octets = &octets[4..],
        _ => break,
      }
    }
    fields
  }

  fn varint(octets: &[u8]) -> (u64, &[u8]) {
    let mut value = 0;
    for (index, byte) in octets.iter().enumerate() {
      value |= u64::from(byte & 0x7f) << (7 * index);
      if byte & 0x80 == 0 {
        return (value, &octets[index + 1..]);
      }
    }
    (value, &[])
  }
}

/// The component's own conformance cases, through the WASM binding, as CI runs them.
#[test]
fn the_components_conformance_cases_pass_through_the_wasm_binding() {
  let output = janus(&[
    "component",
    "check",
    &protobuf_wasm().display().to_string(),
    &repo("components/protobuf/conformance").display().to_string(),
  ]);
  assert_eq!(output.status.code(), Some(0), "{}", text(&output));
}
