//! The built-in form-urlencoded content component (component-interfaces spec §6, ADR 0038):
//! `application/x-www-form-urlencoded` octets to a document and back. In-tree, but bound through the
//! same interface a third-party component uses (ADR 0012), as the JSON and text ones are.
//!
//! A form body's document is the query slot's model: an object whose members are arrays of strings,
//! one member per name in the order the name first appears, its values in order (ADR 0038 decision 2,
//! ADR 0037). It is parsed and written with `serde_urlencoded`, as today's verifier parses and writes
//! one.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use indexmap::IndexMap;
use pact_janus_kernel::component::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, SlotValue, media_type_matches,
};
use pact_janus_kernel::plan::RuntimeValue;
use serde_json::Value;

/// The media type this component declares.
pub const MEDIA_TYPE: &str = "application/x-www-form-urlencoded";

/// Form bodies, `application/x-www-form-urlencoded`.
pub struct FormContent;

impl FormContent {
  pub fn new() -> Self {
    FormContent
  }
}

impl Default for FormContent {
  fn default() -> Self {
    Self::new()
  }
}

/// The component's name, which namespaces what it contributes (component-interfaces spec §2.4).
pub const NAME: &str = "form";

/// Its handshake (component-interfaces spec §3.2, ADR 0122): the content types it is asked about, which
/// the engine reads from here and nowhere else.
pub fn hello() -> serde_json::Value {
  serde_json::json!({
    "component-protocol-version": 1,
    "component": { "name": NAME, "version": "1.0.0" },
    "interfaces": ["content"],
    "contributes": {
      "content-types": [
        { "media-type": "application/x-www-form-urlencoded" }
      ]
    },
    "capabilities": {}
  })
}

/// The form component as an embedding registers it (`Engine::register_component`).
pub fn component() -> pact_janus_kernel::component::NativeComponent {
  pact_janus_kernel::component::NativeComponent::new(hello())
    .with_content(std::sync::Arc::new(FormContent::new()))
}

/// `body` as a form document: each name once, in the order it first appears, with every value it
/// was given, in order. What `serde_urlencoded` decodes — percent-escapes, `+` as a space — is decoded.
pub fn parse(body: &[u8]) -> Result<RuntimeValue, String> {
  let pairs: Vec<(String, String)> = serde_urlencoded::from_bytes(body).map_err(|err| err.to_string())?;
  let mut names: IndexMap<String, Vec<RuntimeValue>> = IndexMap::new();
  for (name, value) in pairs {
    names.entry(name).or_default().push(RuntimeValue::String(value));
  }
  Ok(RuntimeValue::Object(
    names
      .into_iter()
      .map(|(name, values)| (name, RuntimeValue::Array(values)))
      .collect(),
  ))
}

/// A form document as a body: each member's values in order, a member that is one string as one
/// value. Repeated names come out together, whatever order they were parsed in (ADR 0038 decision 2).
pub fn write(document: &RuntimeValue) -> Result<String, String> {
  let RuntimeValue::Object(members) = document else {
    return Err("a form body is an object of names and their values".to_string());
  };
  // A number or a boolean is written as its text, as the XML component writes one: a generator
  // asked for a value in place of a form value's text may answer with a number (ADR 0048).
  let text = |value: &RuntimeValue| match value {
    RuntimeValue::String(value) => Some(value.clone()),
    RuntimeValue::Number(number) => Some(number.to_string()),
    RuntimeValue::Bool(flag) => Some(flag.to_string()),
    _ => None,
  };
  let mut pairs: Vec<(&str, String)> = Vec::new();
  for (name, values) in members {
    match values {
      RuntimeValue::Array(values) => {
        for value in values {
          let value = text(value).ok_or_else(|| format!("the values of '{name}' must be strings"))?;
          pairs.push((name, value));
        }
      }
      value => {
        let value = text(value).ok_or_else(|| format!("'{name}' must be a string or a list of strings"))?;
        pairs.push((name, value));
      }
    }
  }
  serde_urlencoded::to_string(pairs).map_err(|err| err.to_string())
}

fn require_form(content_type: &str) -> Result<(), ComponentError> {
  if media_type_matches(MEDIA_TYPE, content_type) {
    Ok(())
  } else {
    Err(ComponentError::unsupported_content_type(content_type))
  }
}

/// A slot's content as a document: `base64` octets or text are parsed; a document already decoded,
/// as a contract records one, is taken as it is.
fn slot_document(content_type: &str, value: &SlotValue) -> Result<RuntimeValue, ComponentError> {
  let failed = |message: String| ComponentError::decode_failed(content_type, message);
  match (&value.content, value.encoded.as_deref()) {
    (Value::String(content), Some("base64")) => {
      let bytes = BASE64
        .decode(content)
        .map_err(|err| failed(format!("invalid base64: {err}")))?;
      parse(&bytes).map_err(failed)
    }
    (Value::String(content), None | Some("text") | Some("json")) => parse(content.as_bytes()).map_err(failed),
    (Value::Object(_), None | Some("json")) => Ok(RuntimeValue::from_json(&value.content)),
    (_, Some(other)) if !matches!(other, "base64" | "text" | "json") => {
      Err(failed(format!("unrecognised content encoding '{other}'")))
    }
    _ => Err(failed(
      "a form slot's content must be its text or an object of names".to_string(),
    )),
  }
}

impl ContentComponent for FormContent {
  fn handles(&self, content_type: &str) -> bool {
    require_form(content_type).is_ok()
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    require_form(&req.content_type)?;
    Ok(DecodeResult {
      document: slot_document(&req.content_type, &req.value)?,
      degradations: Vec::new(),
      embedded: Vec::new(),
    })
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    require_form(&req.content_type)?;
    let body =
      write(&req.document).map_err(|message| ComponentError::encode_failed(&req.content_type, message))?;
    Ok(EncodeResult {
      value: SlotValue {
        content: Value::String(BASE64.encode(body.as_bytes())),
        encoded: Some("base64".to_string()),
        content_type: Some(req.content_type),
      },
      embedded: Vec::new(),
    })
  }

  /// Nothing to refuse (spec §6.3): a form document is an object of string lists, which any shape
  /// can describe.
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    require_form(&req.content_type)?;
    Ok(CompileResult::default())
  }

  /// A form body has no signature to recognise (spec §6.5).
  fn detect(&self, _req: Detect) -> Result<DetectResult, ComponentError> {
    Err(ComponentError::operation_unsupported("content/detect"))
  }
}
