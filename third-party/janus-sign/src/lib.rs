//! A Pact Janus hook component that signs each request a verification sends.
//!
//! Written from `Documentation/component-author-guide.md` and the specification it links, and nothing
//! else: it speaks component protocol v1 over the frozen `pact:janus-component@1.0.0` pipe, and
//! implements one interface, `hook` (component-interfaces spec §8).
//!
//! # What it does
//!
//! At `before-request` it computes an HMAC-SHA256 over the request's method and path, written as
//! `METHOD\nPATH` (the method upper-cased, the path as the request carries it, without its query),
//! keyed by the `secret` its configuration gives it, and adds the signature as lower-case hex.
//!
//! - In a header, by default `x-signature` (`config.header` names another), merged into the request's
//!   headers so nothing else they carry is lost. This is the change its handshake declares:
//!   `parts.request.headers` at `before-request`.
//! - Or, with `config.in: query`, in a query parameter of the same name. Its handshake deliberately
//!   does not declare `parts.request.query`, so an engine refuses that change, whatever the hook's
//!   entry lists. The option is here to show that refusal, and nothing should use it.
//!
//! The body is not signed: a hook sees a body as its slot carries it, and a provider sees the octets
//! sent, so a signature over it would hold only for bodies whose slot is their octets.
//!
//! # Outcomes
//!
//! - `ok`, with the change, when it signed.
//! - `failed`, with an error coded `sign-config-invalid`, when the configuration has no `secret`, or
//!   names a place to put the signature other than `headers` or `query`.
//! - `skipped` at any other point: the engine calls it only at the points its handshake declares, and a
//!   point it does not know is not for it.
//!
//! The component holds nothing between calls. The WASM binding gives each call a new instance, and
//! nothing here needs another.

use hmac::{Hmac, Mac};
use serde_json::{Map, Value, json};
use sha2::Sha256;

/// The component's name: its namespace, and the name a project declares it under.
pub const NAME: &str = "sign";
/// The component's version, from the crate's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The header, or query parameter, a signature goes in unless the configuration names another.
pub const DEFAULT_HEADER: &str = "x-signature";
/// The component protocol versions this component speaks.
const PROTOCOL_VERSIONS: [u64; 1] = [1];

/// One live copy of the component, as the engine sees it. It remembers only whether it has been
/// greeted: anything before `component/hello` is answered `handshake-required`.
#[derive(Debug, Default)]
pub struct Instance {
  greeted: bool,
}

impl Instance {
  /// A new instance, not yet greeted.
  pub fn new() -> Self {
    Self::default()
  }

  /// One request frame in, one response frame out.
  pub fn call(&mut self, request: &[u8]) -> Vec<u8> {
    serde_json::to_vec(&self.respond(request)).unwrap_or_default()
  }

  fn respond(&mut self, request: &[u8]) -> Value {
    let (id, op, body) = match parse_frame(request) {
      Ok(frame) => frame,
      Err(message) => return error_frame("", error("malformed-frame", "protocol", message)),
    };
    let result = if op == "component/hello" {
      let result = hello(&body);
      self.greeted |= result.is_ok();
      result
    } else if !self.greeted {
      Err(error(
        "handshake-required",
        "protocol",
        format!("'{op}' was sent before component/hello"),
      ))
    } else {
      match op.as_str() {
        "component/shutdown" => Ok(json!({})),
        "hook/invoke" => invoke(&body),
        _ => Err(error(
          "operation-unsupported",
          "protocol",
          format!("the sign component does not implement '{op}'"),
        )),
      }
    };
    match result {
      Ok(ok) => json!({ "type": "response", "id": id, "ok": ok }),
      Err(err) => error_frame(&id, err),
    }
  }
}

/// One request frame in, one response frame out, on a fresh instance.
pub fn call(request: &[u8]) -> Vec<u8> {
  Instance::new().call(request)
}

fn parse_frame(request: &[u8]) -> Result<(String, String, Map<String, Value>), String> {
  let value: Value =
    serde_json::from_slice(request).map_err(|e| format!("the request is not a JSON frame: {e}"))?;
  let Value::Object(mut frame) = value else {
    return Err("the request is not a JSON object".into());
  };
  if frame.get("type").and_then(Value::as_str) != Some("request") {
    return Err("the frame's 'type' is not 'request'".into());
  }
  let id = frame
    .get("id")
    .and_then(Value::as_str)
    .filter(|id| !id.is_empty())
    .ok_or("the request frame has no 'id'")?
    .to_string();
  let op = frame
    .get("op")
    .and_then(Value::as_str)
    .ok_or("the request frame has no 'op'")?
    .to_string();
  let Some(Value::Object(body)) = frame.remove("body") else {
    return Err(format!("the '{op}' request frame has no object 'body'"));
  };
  Ok((id, op, body))
}

fn hello(body: &Map<String, Value>) -> Result<Value, Value> {
  let offered: Vec<u64> = body
    .get("component-protocol-versions")
    .and_then(Value::as_array)
    .map(|versions| versions.iter().filter_map(Value::as_u64).collect())
    .unwrap_or_default();
  let Some(version) = offered.iter().find(|v| PROTOCOL_VERSIONS.contains(v)) else {
    return Err(error(
      "protocol-version-unsupported",
      "protocol",
      format!("the sign component speaks component protocol 1, and the engine offered {offered:?}"),
    ));
  };
  Ok(json!({
    "component-protocol-version": version,
    "component": { "name": NAME, "version": VERSION },
    "interfaces": ["hook"],
    "contributes": {
      "hook-points": [ { "point": "before-request", "changes": ["parts.request.headers"] } ]
    },
    "capabilities": {}
  }))
}

/// `hook/invoke` (component-interfaces spec §8): `{ point, context, config? }` in, the lifecycle-hooks
/// result out. A hook that could not do its job answers `failed`; only a request it cannot read at all
/// is an error frame.
fn invoke(body: &Map<String, Value>) -> Result<Value, Value> {
  let point = body.get("point").and_then(Value::as_str).ok_or_else(|| {
    error(
      "malformed-frame",
      "protocol",
      "'hook/invoke' needs a string 'point'".into(),
    )
  })?;
  let Some(Value::Object(context)) = body.get("context") else {
    return Err(error(
      "malformed-frame",
      "protocol",
      "'hook/invoke' needs an object 'context'".into(),
    ));
  };
  if point != "before-request" {
    return Ok(json!({ "outcome": "skipped" }));
  }
  let config = body.get("config").cloned().unwrap_or_else(|| json!({}));
  let Some(secret) = config
    .get("secret")
    .and_then(Value::as_str)
    .filter(|s| !s.is_empty())
  else {
    return Ok(failed("the configuration has no 'secret' to sign with"));
  };
  let name = config
    .get("header")
    .and_then(Value::as_str)
    .unwrap_or(DEFAULT_HEADER)
    .to_ascii_lowercase();
  let slot = match config.get("in").and_then(Value::as_str).unwrap_or("headers") {
    place @ ("headers" | "query") => place,
    other => {
      return Ok(failed(&format!(
        "'in' is '{other}'; a signature goes in 'headers' or 'query'"
      )));
    }
  };

  let request = context
    .get("parts")
    .and_then(|parts| parts.get("request"))
    .cloned()
    .unwrap_or_else(|| json!({}));
  let text = |slot: &str, default: &str| {
    request
      .get(slot)
      .and_then(|slot| slot.get("content"))
      .and_then(Value::as_str)
      .unwrap_or(default)
      .to_string()
  };
  let signature = sign(secret, &text("method", "GET"), &text("path", "/"));

  let mut values = request
    .get(slot)
    .and_then(|slot| slot.get("content"))
    .and_then(Value::as_object)
    .cloned()
    .unwrap_or_default();
  values.insert(name, json!([signature]));
  Ok(json!({
    "outcome": "ok",
    "changes": { format!("parts.request.{slot}"): { "content": values } }
  }))
}

/// The signature of a request: HMAC-SHA256 over `METHOD\nPATH`, keyed by `secret`, as lower-case hex.
pub fn sign(secret: &str, method: &str, path: &str) -> String {
  let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
  mac.update(method.to_ascii_uppercase().as_bytes());
  mac.update(b"\n");
  mac.update(path.as_bytes());
  mac
    .finalize()
    .into_bytes()
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect()
}

fn failed(message: &str) -> Value {
  json!({ "outcome": "failed", "error": error("sign-config-invalid", "component", message.to_string()) })
}

fn error(code: &str, category: &str, message: String) -> Value {
  json!({ "code": code, "category": category, "message": message })
}

fn error_frame(id: &str, error: Value) -> Value {
  json!({ "type": "response", "id": id, "error": error })
}

// ---------------------------------------------------------------------------------------------
// The WASM binding

#[cfg(target_arch = "wasm32")]
mod bindings {
  wit_bindgen::generate!({ world: "component", path: "wit" });

  use std::cell::RefCell;

  // One instance per WASM instance. A component instance is never called concurrently.
  thread_local! {
    static INSTANCE: RefCell<super::Instance> = RefCell::new(super::Instance::new());
  }

  struct Component;

  impl exports::pact::janus_component::pipe::Guest for Component {
    fn call(request: Vec<u8>) -> Vec<u8> {
      INSTANCE.with(|instance| instance.borrow_mut().call(&request))
    }
  }

  export!(Component);
}
