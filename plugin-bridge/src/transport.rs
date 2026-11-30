//! A plugin's transport, driven as a Janus transport kind (ADR 0111, ADR 0114): `transport/start` in the
//! drive role names where the provider is, and the exchange is the two calls today's verifier makes of the
//! plugin (`pact_verifier`'s `verify_interaction_using_transport`), with the engine's `before-request` hooks
//! between them, where today's request filter is.
//!
//! `transport/prepare` is given what the plugin builds the request from, in its `request` part: `pact`, the
//! v4 pact holding the one interaction, `key`, its key there, and `provider-state`, the exchange's
//! provider-state values ([`Exchange`]). It answers with the request the plugin prepared, the instance's
//! headers in its metadata, as the slots `metadata`, `binary-metadata` and `body` ([`request_parts`]). The
//! hooks see and may change those. `transport/send` is given that request back ([`request_data`]), with
//! what `prepare` was given as `prepared-from`, so nothing is kept here between the two. It asks the plugin
//! to verify the interaction with it, and replies with the plugin's verdict as the `response` part's
//! `verdict` slot, which the bridge's `<component>:verdict` action reads ([`verdict_result`]). The plugin's
//! output is the send's.

use crate::compare::octets;
use crate::error::ComponentError;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use bytes::Bytes;
use itertools::Either;
use pact_models::content_types::ContentType;
use pact_models::prelude::OptionalBody;
use pact_plugin_driver::verification::{
  InteractionVerificationData, InteractionVerificationDetails, InteractionVerificationResult,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The part a plugin transport's exchange starts with, and the one its reply is (spec §5.7).
pub const INITIATING: &str = "request";
pub const ANSWERING: &str = "response";
/// The reply's one slot: the plugin's verdict.
pub const VERDICT: &str = "verdict";

/// The prepared request's slots (ADR 0114 decision 3): the metadata values that are JSON, by name; those
/// that are octets, by name, as base64 text; and the body's octets.
pub const METADATA: &str = "metadata";
pub const BINARY_METADATA: &str = "binary-metadata";
pub const BODY: &str = "body";

/// The metadata members that carry credentials, whatever the plugin: HTTP's, which gRPC's metadata is
/// sent as (spec §5.8, ADR 0114 decision 6).
pub const CREDENTIALS: [&str; 3] = ["authorization", "proxy-authorization", "cookie"];

/// Where a drive instance sends: the provider's host and port, and the headers today's `--header`s add to
/// the request's metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Endpoint {
  pub host: String,
  pub port: Option<u16>,
  pub headers: BTreeMap<String, String>,
}

impl Endpoint {
  /// Reads a drive instance's options: `host` and `port`, else the host and port of `base-url`, the HTTP
  /// transport's spelling a host binds the provider with, which is where today's verifier reaches a plugin
  /// transport with no `--transports` entry of its own; and `headers`, names to values.
  pub fn read(options: Option<&Value>) -> Result<Endpoint, ComponentError> {
    let options = match options {
      None | Some(Value::Null) => &Value::Object(Map::new()),
      Some(options @ Value::Object(_)) => options,
      Some(_) => {
        return Err(ComponentError::invalid_config(
          "a transport's options must be an object",
        ));
      }
    };
    let (mut host, mut port) = (None, None);
    if let Some(url) = options.get("base-url") {
      let url = url
        .as_str()
        .ok_or_else(|| ComponentError::invalid_config("'base-url' must be a string"))?;
      let uri: http::Uri = url
        .parse()
        .map_err(|err| ComponentError::invalid_config(format!("'base-url' {url} is not a URL: {err}")))?;
      host = uri.host().map(|host| host.trim_matches(['[', ']']).to_string());
      port = uri.port_u16();
    }
    if let Some(named) = options.get("host") {
      host = Some(
        named
          .as_str()
          .ok_or_else(|| ComponentError::invalid_config("'host' must be a string"))?
          .to_string(),
      );
    }
    if let Some(named) = options.get("port") {
      port = Some(
        named
          .as_u64()
          .and_then(|port| u16::try_from(port).ok())
          .ok_or_else(|| ComponentError::invalid_config("'port' must be a port number"))?,
      );
    }
    let mut headers = BTreeMap::new();
    match options.get("headers") {
      None | Some(Value::Null) => {}
      Some(Value::Object(named)) => {
        for (name, value) in named {
          let value = value.as_str().ok_or_else(|| {
            ComponentError::invalid_config(format!("the header '{name}' must have a string value"))
          })?;
          headers.insert(name.clone(), value.to_string());
        }
      }
      Some(_) => return Err(ComponentError::invalid_config("'headers' must be an object")),
    }
    Ok(Endpoint {
      // Today's verifier's `--hostname` defaults to localhost.
      host: host.unwrap_or_else(|| "localhost".to_string()),
      port,
      headers,
    })
  }

  /// The descriptor `transport/start` answers with (spec §4).
  pub fn descriptor(&self) -> Value {
    let mut descriptor = json!({ "host": self.host });
    if let Some(port) = self.port {
      descriptor["port"] = json!(port);
    }
    descriptor
  }

  /// The context today's verifier hands the plugin: `host`, `port` when it has one, and `providerState`.
  pub fn context(&self, provider_state: Map<String, Value>) -> std::collections::HashMap<String, Value> {
    let mut context = std::collections::HashMap::new();
    context.insert("host".to_string(), json!(self.host));
    if let Some(port) = self.port {
      context.insert("port".to_string(), json!(port));
    }
    context.insert("providerState".to_string(), Value::Object(provider_state));
    context
  }
}

/// What the plugin builds an exchange from and compares it with: the `request` part `prepare` is given,
/// and `send` is given again as `prepared-from`.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
  pub pact: Value,
  pub key: String,
  pub provider_state: Map<String, Value>,
}

impl Exchange {
  /// Reads the `request` part of `parts`, the operation's `member`. Each slot is a slot value, its
  /// `content` plain JSON.
  pub fn read(parts: Option<&Value>, member: &str) -> Result<Exchange, ComponentError> {
    let request = request_part(parts, member)?;
    let slot = |name: &str| request.get(name).map(|slot| slot.get("content").unwrap_or(slot));
    let pact = slot("pact")
      .filter(|pact| pact.is_object())
      .cloned()
      .ok_or_else(|| ComponentError::invalid_config("the request's 'pact' slot must hold a v4 pact"))?;
    let key = slot("key")
      .and_then(Value::as_str)
      .ok_or_else(|| {
        ComponentError::invalid_config("the request's 'key' slot must hold the interaction's key")
      })?
      .to_string();
    let provider_state = match slot("provider-state") {
      None | Some(Value::Null) => Map::new(),
      Some(Value::Object(values)) => values.clone(),
      Some(_) => {
        return Err(ComponentError::invalid_config(
          "the request's 'provider-state' slot must hold an object",
        ));
      }
    };
    Ok(Exchange {
      pact,
      key,
      provider_state,
    })
  }
}

/// The request part of `parts`, the operation's `member`.
fn request_part<'a>(
  parts: Option<&'a Value>,
  member: &str,
) -> Result<&'a Map<String, Value>, ComponentError> {
  parts
    .and_then(|parts| parts.get(INITIATING))
    .and_then(Value::as_object)
    .ok_or_else(|| {
      ComponentError::invalid_config(format!(
        "a plugin transport's '{member}' needs a '{INITIATING}' part"
      ))
    })
}

/// The request the plugin prepared, as `prepare` answers it (ADR 0114 decision 3), with `headers` added
/// to its metadata first, as today's verifier adds its custom headers before its request filter. Both
/// metadata slots are always there, so a hook has both to add to.
pub fn request_parts(data: &InteractionVerificationData, headers: &BTreeMap<String, String>) -> Value {
  let (mut metadata, mut binary) = (Map::new(), Map::new());
  for (name, value) in &data.metadata {
    match value {
      Either::Left(value) => metadata.insert(name.clone(), value.clone()),
      Either::Right(octets) => binary.insert(name.clone(), json!(BASE64.encode(octets))),
    };
  }
  for (name, value) in headers {
    binary.remove(name);
    metadata.insert(name.clone(), json!(value));
  }
  let mut request = json!({ METADATA: { "content": metadata }, BINARY_METADATA: { "content": binary } });
  if let OptionalBody::Present(octets, content_type, _) = &data.request_data {
    let mut body = json!({ "content": BASE64.encode(octets), "encoded": "base64" });
    if let Some(content_type) = content_type {
      body["content-type"] = json!(content_type.to_string());
    }
    request[BODY] = body;
  }
  json!({ "parts": { INITIATING: request } })
}

/// The request a `send` carries, as the plugin is handed it: the prepared one, as the hooks left it. A
/// slot a prepared request does not have is ignored: it is a filter's for another kind of request, the
/// `headers` of HTTP's (ADR 0114 decision 4).
pub fn request_data(parts: Option<&Value>) -> Result<InteractionVerificationData, ComponentError> {
  let request = request_part(parts, "parts")?;
  let named = |slot: &str| match request
    .get(slot)
    .map(|value| value.get("content").unwrap_or(value))
  {
    None | Some(Value::Null) => Ok(Map::new()),
    Some(Value::Object(values)) => Ok(values.clone()),
    Some(_) => Err(ComponentError::invalid_config(format!(
      "the request's '{slot}' slot must hold an object of names to values"
    ))),
  };
  let mut metadata = std::collections::HashMap::new();
  for (name, value) in named(METADATA)? {
    metadata.insert(name, Either::Left(value));
  }
  for (name, value) in named(BINARY_METADATA)? {
    let value = value
      .as_str()
      .and_then(|text| BASE64.decode(text).ok())
      .ok_or_else(|| {
        ComponentError::invalid_config(format!(
          "the request's '{BINARY_METADATA}' value '{name}' must be base64 text"
        ))
      })?;
    if metadata
      .insert(name.clone(), Either::Right(Bytes::from(value)))
      .is_some()
    {
      return Err(ComponentError::invalid_config(format!(
        "the request has '{name}' in both '{METADATA}' and '{BINARY_METADATA}', and a plugin takes one value"
      )));
    }
  }
  let body = match request.get(BODY) {
    None | Some(Value::Null) => OptionalBody::Missing,
    Some(slot) => {
      let content_type = match slot.get("content-type").and_then(Value::as_str) {
        None => None,
        Some(named) => Some(ContentType::parse(named).map_err(|err| {
          ComponentError::invalid_config(format!(
            "the request's '{BODY}' slot has the content type '{named}', which is not one: {err}"
          ))
        })?),
      };
      OptionalBody::Present(
        Bytes::from(octets(slot, "the request's 'body' slot")?),
        content_type,
        None,
      )
    }
  };
  Ok(InteractionVerificationData::new(body, metadata))
}

/// The plugin's verdict, as the reply's `verdict` slot carries it: `ok`, each mismatch with the plugin's
/// path as `at`, and each error. The plugin's output is the send's own ([`reply`]).
pub fn verdict(result: &InteractionVerificationResult) -> Value {
  let mut mismatches = Vec::new();
  let mut errors = Vec::new();
  for detail in &result.details {
    match detail {
      InteractionVerificationDetails::Mismatch {
        expected,
        actual,
        mismatch,
        path,
      } => {
        let mut described = Map::new();
        described.insert("message".to_string(), json!(mismatch));
        for (key, value) in [
          ("at", path.clone()),
          ("expected", String::from_utf8_lossy(expected).into_owned()),
          ("actual", String::from_utf8_lossy(actual).into_owned()),
        ] {
          if !value.is_empty() {
            described.insert(key.to_string(), json!(value));
          }
        }
        mismatches.push(Value::Object(described));
      }
      InteractionVerificationDetails::Error(error) => errors.push(json!(error)),
    }
  }
  json!({ "ok": result.ok, "mismatches": mismatches, "errors": errors })
}

/// What a `send` answers: the verdict as the `response` part's one slot, and the plugin's output, as the
/// plugin wrote it. The engine makes it plain (ADR 0114 decision 5).
pub fn reply(result: &InteractionVerificationResult) -> Value {
  let mut answer = json!({ "reply": { ANSWERING: { VERDICT: { "content": verdict(result) } } } });
  if !result.output.is_empty() {
    answer["output"] = json!(result.output);
  }
  answer
}

/// What `<component>:verdict` makes of a verdict (ADR 0111 decision 3), as a plan result document
/// (plan-grammar spec §2.3): `ok`, or one `error` whose `mismatches` are the plugin's mismatches, located
/// `at` its path, and its errors, unlocated. A verdict that is not `ok` and names nothing still fails, as
/// today's verifier fails it.
pub fn verdict_result(value: &Value) -> Result<Value, ComponentError> {
  let verdict = value.get("content").unwrap_or(value);
  let ok = verdict
    .get("ok")
    .and_then(Value::as_bool)
    .ok_or_else(|| ComponentError::invalid_config("a verdict has a boolean 'ok'"))?;
  if ok {
    return Ok(json!({ "status": "ok" }));
  }
  let mut found: Vec<Value> = Vec::new();
  for mismatch in verdict
    .get("mismatches")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let mut described = Map::new();
    let message = mismatch
      .get("message")
      .and_then(Value::as_str)
      .unwrap_or_default();
    described.insert("message".to_string(), json!(message));
    for key in ["at", "expected", "actual"] {
      if let Some(value) = mismatch
        .get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
      {
        described.insert(key.to_string(), json!(value));
      }
    }
    found.push(Value::Object(described));
  }
  for error in verdict
    .get("errors")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
  {
    found.push(json!({ "message": error }));
  }
  if found.is_empty() {
    found.push(json!({ "message": "the plugin failed the interaction and said nothing about why" }));
  }
  let message = found
    .iter()
    .map(|found| match found.get("at").and_then(Value::as_str) {
      Some(at) => format!("{at}: {}", found["message"].as_str().unwrap_or_default()),
      None => found["message"].as_str().unwrap_or_default().to_string(),
    })
    .collect::<Vec<_>>()
    .join("; ");
  Ok(json!({ "status": "error", "message": message, "mismatches": found }))
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;

  #[test]
  fn an_endpoint_is_named_by_host_and_port_or_by_a_base_url() {
    assert_eq!(
      Endpoint::read(Some(&json!({ "host": "127.0.0.1", "port": 8222 }))).unwrap(),
      Endpoint {
        host: "127.0.0.1".into(),
        port: Some(8222),
        headers: BTreeMap::new()
      }
    );
    let endpoint = Endpoint::read(Some(&json!({
      "base-url": "http://127.0.0.1:37757/base",
      "headers": { "x-trace": "1" },
      "client": { "timeouts": { "request-ms": 100 } }
    })))
    .unwrap();
    assert_eq!(endpoint.host, "127.0.0.1");
    assert_eq!(endpoint.port, Some(37757));
    assert_eq!(endpoint.headers["x-trace"], "1");
    assert_eq!(
      endpoint.descriptor(),
      json!({ "host": "127.0.0.1", "port": 37757 })
    );
    let context = endpoint.context(Map::from_iter([("id".to_string(), json!(7))]));
    assert_eq!(context["port"], json!(37757));
    assert_eq!(context["providerState"], json!({ "id": 7 }));
    assert_eq!(
      Endpoint::read(None).unwrap().host,
      "localhost",
      "today's --hostname default"
    );
    for options in [
      json!("x"),
      json!({ "port": "x" }),
      json!({ "base-url": 1 }),
      json!({ "headers": [] }),
    ] {
      assert_eq!(
        Endpoint::read(Some(&options)).unwrap_err().code,
        "invalid-config",
        "{options}"
      );
    }
  }

  #[test]
  fn an_exchange_is_read_from_the_request_parts_slots() {
    let parts = json!({ "request": {
      "pact": { "content": { "interactions": [] } },
      "key": { "content": "1234" },
      "provider-state": { "content": { "id": 1 } }
    } });
    let exchange = Exchange::read(Some(&parts), "parts").unwrap();
    assert_eq!(exchange.key, "1234");
    assert_eq!(exchange.provider_state["id"], json!(1));
    let no_pact = json!({ "request": { "key": { "content": "1" } } });
    assert!(Exchange::read(Some(&no_pact), "parts").is_err());
    let missing = Exchange::read(None, "prepared-from").unwrap_err();
    assert!(missing.message.contains("'prepared-from'"), "{}", missing.message);
  }

  #[test]
  fn a_prepared_request_is_its_metadata_and_body_and_is_read_back_as_the_hooks_left_it() {
    let prepared = InteractionVerificationData::new(
      OptionalBody::Present(
        Bytes::from_static(&[0, 255]),
        ContentType::parse("application/grpc").ok(),
        None,
      ),
      std::collections::HashMap::from([
        ("request-path".to_string(), Either::Left(json!("/Calculator/one"))),
        ("trace-bin".to_string(), Either::Right(Bytes::from_static(&[1]))),
        ("x-token".to_string(), Either::Left(json!("from the pact"))),
      ]),
    );
    let headers = BTreeMap::from([("x-token".to_string(), "from --header".to_string())]);
    let mut answer = request_parts(&prepared, &headers);
    assert_eq!(
      answer,
      json!({ "parts": { "request": {
        "metadata": { "content": { "request-path": "/Calculator/one", "x-token": "from --header" } },
        "binary-metadata": { "content": { "trace-bin": "AQ==" } },
        "body": { "content": "AP8=", "encoded": "base64", "content-type": "application/grpc" }
      } } })
    );

    // What a filter does: adds a value, and answers for a slot only HTTP has.
    let request = &mut answer["parts"]["request"];
    request["metadata"]["content"]["authorization"] = json!("Bearer t");
    request["headers"] = json!({ "content": { "accept": ["*/*"] } });
    let sent = request_data(Some(&answer["parts"])).unwrap();
    assert_eq!(sent.request_data, prepared.request_data);
    assert_eq!(sent.metadata.len(), 4, "{:?}", sent.metadata);
    assert_eq!(sent.metadata["authorization"], Either::Left(json!("Bearer t")));
    assert_eq!(
      sent.metadata["trace-bin"],
      Either::Right(Bytes::from_static(&[1]))
    );

    // Nothing to say is still two slots to add to, and no body.
    let empty = request_parts(&InteractionVerificationData::default(), &BTreeMap::new());
    assert_eq!(
      empty["parts"]["request"],
      json!({ "metadata": { "content": {} }, "binary-metadata": { "content": {} } })
    );
    assert_eq!(
      request_data(Some(&empty["parts"])).unwrap().request_data,
      OptionalBody::Missing
    );
  }

  #[test]
  fn a_request_the_plugin_cannot_be_handed_is_refused() {
    for (request, named) in [
      (json!({ "metadata": { "content": [] } }), "'metadata'"),
      (
        json!({ "binary-metadata": { "content": { "a-bin": "!" } } }),
        "'a-bin'",
      ),
      (
        json!({ "metadata": { "content": { "a": "1" } }, "binary-metadata": { "content": { "a": "AQ==" } } }),
        "'a' in both",
      ),
      (
        json!({ "body": { "content": "!", "encoded": "base64" } }),
        "'body'",
      ),
    ] {
      let err = request_data(Some(&json!({ "request": request }))).unwrap_err();
      assert_eq!(err.code, "invalid-config");
      assert!(err.message.contains(named), "{}", err.message);
    }
    assert!(request_data(Some(&json!({}))).is_err());
  }

  #[test]
  fn a_verdict_keeps_each_mismatch_and_error_and_is_read_as_one_result() {
    let result = InteractionVerificationResult {
      ok: false,
      details: vec![
        InteractionVerificationDetails::Mismatch {
          expected: Bytes::from_static(b"12.0"),
          actual: Bytes::from_static(b"0.0"),
          mismatch: "Expected 0.0 to be equal to 12.0".into(),
          path: "$.value[0]".into(),
        },
        InteractionVerificationDetails::Error("the call failed".into()),
      ],
      output: vec!["Verifying a gRPC call".into()],
    };
    let verdict = verdict(&result);
    assert_eq!(
      verdict,
      json!({
        "ok": false,
        "mismatches": [{ "message": "Expected 0.0 to be equal to 12.0", "at": "$.value[0]", "expected": "12.0", "actual": "0.0" }],
        "errors": ["the call failed"]
      })
    );
    assert_eq!(
      reply(&result),
      json!({ "reply": { "response": { "verdict": { "content": verdict } } },
              "output": ["Verifying a gRPC call"] })
    );
    assert_eq!(
      verdict_result(&json!({ "content": verdict })).unwrap(),
      json!({
        "status": "error",
        "message": "$.value[0]: Expected 0.0 to be equal to 12.0; the call failed",
        "mismatches": [
          { "message": "Expected 0.0 to be equal to 12.0", "at": "$.value[0]", "expected": "12.0", "actual": "0.0" },
          { "message": "the call failed" }
        ]
      })
    );
    assert_eq!(
      verdict_result(&json!({ "content": { "ok": true } })).unwrap(),
      json!({ "status": "ok" })
    );
    assert_eq!(
      verdict_result(&json!({ "content": { "ok": false } })).unwrap()["status"],
      "error",
      "a failure that says nothing still fails"
    );
    assert_eq!(
      verdict_result(&json!({ "content": "nonsense" }))
        .unwrap_err()
        .code,
      "invalid-config"
    );
  }
}
