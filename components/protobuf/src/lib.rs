//! `protobuf` — the protobuf content component ([ADR 0123]).
//!
//! A declared component, not a built-in: a built-in has no grants, and this one reads `.proto` files
//! from the directories its declaration grants it. It speaks the component pipe and nothing else, so
//! the same code is `janus-protobuf.wasm` (the `cdylib`, for `wasm32-wasip2`) and the library `janus
//! derive` links ([`shape`]), whose shapes describe exactly what [`document`] decodes.
//!
//! - **The message** is the content type's `message` parameter: `application/protobuf;
//!   message=.io.pact.plugin.InitPluginRequest`, as today's protobuf plugin writes it ([`content_type`]).
//! - **The descriptors** are those the interaction recorded, when a request carries `schemas`, and
//!   otherwise the `.proto` files under its `fs` grants, compiled here ([`descriptors`]). `compile`
//!   answers the descriptors it read from the grant, which the contract records, so a provider's
//!   verifier reads the provider's octets with the consumer's descriptors.
//! - **The document** is the proto3 JSON mapping, with `.proto` field names, presence as the wire has
//!   it and 64-bit integers as numbers ([`document`]).
//!
//! [ADR 0123]: https://github.com/rholshausen/pact-janus/blob/main/Documentation/decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use prost_reflect::MessageDescriptor;
use serde_json::{Value, json};
use std::path::PathBuf;

pub mod compile;
pub mod content_type;
pub mod descriptors;
pub mod document;
pub mod shape;

use content_type::{ContentType, MEDIA_TYPES};
use descriptors::Descriptors;

pub const NAME: &str = "protobuf";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROTOCOL_VERSION: u64 = 1;

/// One instance's state: whether it has been greeted, and the directories its grants preopened, which
/// the handshake tells it. Nothing outlives the instance (spec §3.4).
#[derive(Default)]
pub struct Component {
  greeted: bool,
  roots: Vec<PathBuf>,
}

type OpResult = Result<Value, Value>;

impl Component {
  /// One request frame in, exactly one response frame out (spec §9.2). Never panics by design: a frame
  /// that cannot be read is answered with `malformed-frame` and an empty id.
  pub fn call(&mut self, request: &[u8]) -> Vec<u8> {
    let frame: Value = match serde_json::from_slice(request) {
      Ok(frame) => frame,
      Err(err) => {
        return response(
          "",
          Err(error(
            "malformed-frame",
            "protocol",
            &format!("frame is not JSON: {err}"),
            None,
          )),
        );
      }
    };
    let id = frame.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if frame.get("type").and_then(Value::as_str) != Some("request") {
      return response(
        &id,
        Err(error(
          "malformed-frame",
          "protocol",
          "frame 'type' must be 'request' on this pipe",
          None,
        )),
      );
    }
    let (Some(op), Some(body)) = (
      frame.get("op").and_then(Value::as_str),
      frame.get("body").filter(|body| body.is_object()),
    ) else {
      return response(
        &id,
        Err(error(
          "malformed-frame",
          "protocol",
          "a request frame needs a string 'op' and an object 'body'",
          None,
        )),
      );
    };
    response(&id, self.dispatch(op, body))
  }

  fn dispatch(&mut self, op: &str, body: &Value) -> OpResult {
    if op == "component/hello" {
      return self.hello(body);
    }
    if !self.greeted {
      return Err(error(
        "handshake-required",
        "protocol",
        &format!("'{op}' before component/hello"),
        None,
      ));
    }
    if op.starts_with("content/") {
      let content_type = body
        .get("content-type")
        .and_then(Value::as_str)
        .unwrap_or_default();
      if !ContentType::parse(content_type).is_ours() {
        return Err(error(
          "unsupported-content-type",
          "document",
          &format!("the protobuf component does not handle '{content_type}'"),
          Some(json!({ "content-type": content_type })),
        ));
      }
    }
    match op {
      "component/shutdown" => Ok(json!({})),
      "content/decode" => self.decode(body),
      "content/encode" => self.encode(body),
      "content/compile" => self.compile(body),
      _ => Err(error(
        "operation-unsupported",
        "protocol",
        &format!("the protobuf component does not implement '{op}'"),
        Some(json!({ "op": op })),
      )),
    }
  }

  fn hello(&mut self, body: &Value) -> OpResult {
    let offered = body
      .get("component-protocol-versions")
      .and_then(Value::as_array)
      .cloned()
      .unwrap_or_default();
    if !offered.iter().any(|v| v.as_u64() == Some(PROTOCOL_VERSION)) {
      return Err(error(
        "protocol-version-unsupported",
        "protocol",
        "the protobuf component speaks component protocol 1 only",
        Some(json!({ "supported": [PROTOCOL_VERSION] })),
      ));
    }
    // A preopened directory is reached at the path its grant names (spec §9.2).
    self.roots = body
      .pointer("/grants/fs")
      .and_then(Value::as_array)
      .into_iter()
      .flatten()
      .filter_map(|grant| grant.get("path").and_then(Value::as_str))
      .map(PathBuf::from)
      .collect();
    self.greeted = true;
    let degradations = json!([
      { "code": "presence-implicit",
        "message": "A field with no presence that holds its default is not on the wire, so the document always has it, holding its default: absent and default are one value." },
      { "code": "unknown-fields",
        "message": "Fields the descriptors do not name are dropped from the document." } ]);
    Ok(json!({
      "component-protocol-version": PROTOCOL_VERSION,
      "component": { "name": NAME, "version": VERSION },
      "interfaces": ["content"],
      "contributes": {
        "content-types": MEDIA_TYPES
          .iter()
          .map(|media_type| json!({ "media-type": media_type, "degradations": degradations }))
          .collect::<Vec<_>>()
      }
    }))
  }

  /// The descriptors a request is read with: the interaction's schemas, else the grant's files.
  fn descriptors(&self, body: &Value) -> Result<Descriptors, String> {
    let schemas = body.get("schemas").and_then(Value::as_array);
    match schemas.filter(|schemas| !schemas.is_empty()) {
      Some(schemas) => {
        let octets = schemas
          .iter()
          .map(|schema| octets(schema).ok_or("a recorded schema is not base64 octets".to_string()))
          .collect::<Result<Vec<_>, _>>()?;
        descriptors::from_schemas(&octets)
      }
      None => descriptors::from_roots(&self.roots),
    }
  }

  /// The message a request's content type names, from the descriptors it is read with.
  fn message(&self, body: &Value) -> Result<(String, MessageDescriptor, Descriptors), String> {
    let content_type = body
      .get("content-type")
      .and_then(Value::as_str)
      .ok_or("the request names no content-type")?;
    let parsed = ContentType::parse(content_type);
    let name = parsed.message.ok_or_else(|| {
      format!(
        "'{content_type}' names no message: say which, as 'application/protobuf; message=.package.Message'"
      )
    })?;
    let descriptors = self.descriptors(body)?;
    let message = descriptors::message(&descriptors.pool, &name)?;
    Ok((content_type.to_string(), message, descriptors))
  }

  /// `content/decode` (spec §6.1): the octets as the message the content type names.
  fn decode(&self, body: &Value) -> OpResult {
    let content_type = body
      .get("content-type")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let failed = |message: String| decode_failed(content_type, &message);
    let (_, message, _) = self.message(body).map_err(failed)?;
    let value = body
      .get("value")
      .ok_or_else(|| failed("the request has no value".to_string()))?;
    let octets = octets(value).ok_or_else(|| failed("the value is not octets".to_string()))?;
    let decoded = document::decode(&message, &octets)
      .map_err(|err| failed(format!("not a .{}: {err}", message.full_name())))?;
    let mut answer = json!({ "document": decoded.document });
    if decoded.unknown_fields {
      answer["degradations"] = json!([{
        "code": "unknown-fields",
        "message": format!("the .{} carried fields its descriptors do not name, which were dropped", message.full_name())
      }]);
    }
    Ok(answer)
  }

  /// `content/encode` (spec §6.2): the document as the message the content type names.
  fn encode(&self, body: &Value) -> OpResult {
    let content_type = body
      .get("content-type")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let (named, message, _) = self
      .message(body)
      .map_err(|message| encode_failed(content_type, &message, None))?;
    if body.get("encoded").and_then(Value::as_str) == Some("base64") {
      return Err(encode_failed(
        content_type,
        "the document is octets, not a message's members",
        Some("$"),
      ));
    }
    let document = body.get("document").cloned().unwrap_or(Value::Null);
    let octets = document::encode(&message, &document)
      .map_err(|err| encode_failed(content_type, &err.message, Some(&err.path)))?;
    Ok(json!({ "value": {
      "content": BASE64.encode(octets),
      "encoded": "base64",
      "content-type": named
    } }))
  }

  /// `content/compile` (spec §6.3): refuse a shape the message cannot carry, and answer the descriptors
  /// read from the grant, which the interaction records (ADR 0123 decision 4).
  fn compile(&self, body: &Value) -> OpResult {
    let path = body.get("path").and_then(Value::as_str).unwrap_or("$");
    let (_, message, descriptors) = self
      .message(body)
      .map_err(|message| compile_failed(&message, None))?;
    if let Some(shape) = body.get("shape")
      && let Some((at, why)) = compile::refusal(&message, shape, path)
    {
      return Err(compile_failed(&why, Some(&at)));
    }
    if !descriptors.from_grant {
      return Ok(json!({}));
    }
    Ok(json!({ "schemas": [ {
      "content": BASE64.encode(descriptors::schema(&message)),
      "encoded": "base64"
    } ] }))
  }
}

/// A slot value's octets: its base64 decoded, or its text.
fn octets(value: &Value) -> Option<Vec<u8>> {
  let content = value.get("content")?;
  match value.get("encoded").and_then(Value::as_str) {
    Some("base64") => BASE64.decode(content.as_str()?).ok(),
    None | Some("text") => match content {
      Value::String(text) => Some(text.as_bytes().to_vec()),
      Value::Null => Some(Vec::new()),
      _ => None,
    },
    Some(_) => None,
  }
}

fn decode_failed(content_type: &str, message: &str) -> Value {
  error(
    "decode-failed",
    "document",
    message,
    Some(json!({ "content-type": content_type })),
  )
}

fn encode_failed(content_type: &str, message: &str, path: Option<&str>) -> Value {
  let mut details = json!({ "content-type": content_type });
  if let Some(path) = path {
    details["path"] = json!(path);
  }
  error("encode-failed", "document", message, Some(details))
}

fn compile_failed(message: &str, path: Option<&str>) -> Value {
  error(
    "compile-failed",
    "document",
    message,
    path.map(|path| json!({ "path": path })),
  )
}

fn error(code: &str, category: &str, message: &str, details: Option<Value>) -> Value {
  let mut error = json!({ "code": code, "category": category, "message": message });
  if let Some(details) = details {
    error["details"] = details;
  }
  error
}

fn response(id: &str, result: OpResult) -> Vec<u8> {
  let frame = match result {
    Ok(ok) => json!({ "type": "response", "id": id, "ok": ok }),
    Err(error) => json!({ "type": "response", "id": id, "error": error }),
  };
  serde_json::to_vec(&frame).unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
mod wasm {
  use std::cell::RefCell;

  wit_bindgen::generate!({ world: "component", path: "../../Documentation/specs/component-interfaces/wit" });

  thread_local! {
    static INSTANCE: RefCell<super::Component> = RefCell::new(super::Component::default());
  }

  struct Protobuf;

  impl exports::pact::janus_component::pipe::Guest for Protobuf {
    fn call(request: Vec<u8>) -> Vec<u8> {
      INSTANCE.with(|instance| instance.borrow_mut().call(&request))
    }
  }

  export!(Protobuf);
}
