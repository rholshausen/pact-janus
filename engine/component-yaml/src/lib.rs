//! The built-in YAML content component (component-interfaces spec §6, ADR 0136): YAML octets to a
//! document and back. In-tree, but bound through the same interface a third-party component uses
//! (ADR 0012), as the JSON and XML ones are.
//!
//! A YAML body is one document, read by YAML 1.2's core schema into the shape language's model
//! ([`read`]) and written back in block style ([`write()`]).

mod read;
mod write;

pub use read::{Reading, parse};
pub use write::write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_kernel::component::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, SlotValue, media_type_matches,
};
use pact_janus_kernel::plan::RuntimeValue;
use serde_json::{Value, json};

/// The media types this component declares: RFC 9512's `application/yaml`, the names it deprecates,
/// and its structured syntax suffix.
pub const MEDIA_TYPES: [&str; 6] = [
  "application/yaml",
  "application/x-yaml",
  "text/yaml",
  "text/x-yaml",
  "application/*+yaml",
  "text/*+yaml",
];

/// YAML bodies ([`MEDIA_TYPES`]).
pub struct YamlContent;

impl YamlContent {
  pub fn new() -> Self {
    YamlContent
  }
}

impl Default for YamlContent {
  fn default() -> Self {
    Self::new()
  }
}

/// The component's name, which namespaces what it contributes (component-interfaces spec §2.4).
pub const NAME: &str = "yaml";

/// Its handshake (component-interfaces spec §3.2, ADR 0122): the content types it is asked about, which
/// the engine reads from here and nowhere else, and what a document drops from every YAML body.
pub fn hello() -> Value {
  let degradations = json!([
    { "code": "comments-dropped",
      "message": "Comments, styles, anchors and layout are not part of the document." }
  ]);
  json!({
    "component-protocol-version": 1,
    "component": { "name": NAME, "version": "1.0.0" },
    "interfaces": ["content"],
    "contributes": {
      "content-types": MEDIA_TYPES
        .iter()
        .map(|media_type| json!({ "media-type": media_type, "degradations": degradations }))
        .collect::<Vec<_>>()
    },
    "capabilities": {}
  })
}

/// The YAML component as an embedding registers it (`Engine::register_component`): before the text
/// component, which claims all of `text/*`.
pub fn component() -> pact_janus_kernel::component::NativeComponent {
  pact_janus_kernel::component::NativeComponent::new(hello())
    .with_content(std::sync::Arc::new(YamlContent::new()))
}

fn require_yaml(content_type: &str) -> Result<(), ComponentError> {
  if MEDIA_TYPES
    .iter()
    .any(|media_type| media_type_matches(media_type, content_type))
  {
    Ok(())
  } else {
    Err(ComponentError::unsupported_content_type(content_type))
  }
}

/// A slot read: `base64` octets or `text` are parsed; a document already decoded, as a contract
/// records one, is taken as it is.
fn slot_reading(content_type: &str, value: &SlotValue) -> Result<Reading, ComponentError> {
  let failed = |message: String| ComponentError::decode_failed(content_type, message);
  match (value.encoded.as_deref(), value.content.as_str()) {
    (None | Some("json"), _) => Ok(Reading {
      document: RuntimeValue::from_json(&value.content),
      degradations: Vec::new(),
    }),
    (Some("base64"), Some(content)) => {
      let octets = BASE64
        .decode(content)
        .map_err(|err| failed(format!("invalid base64: {err}")))?;
      let text = String::from_utf8(octets).map_err(|err| failed(format!("not valid UTF-8: {err}")))?;
      parse(&text).map_err(failed)
    }
    (Some("text"), Some(content)) => parse(content).map_err(failed),
    (Some("base64" | "text"), None) => Err(failed("a YAML slot's octets must be a string".to_string())),
    (Some(other), _) => Err(failed(format!("unrecognised content encoding '{other}'"))),
  }
}

impl ContentComponent for YamlContent {
  fn handles(&self, content_type: &str) -> bool {
    require_yaml(content_type).is_ok()
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    require_yaml(&req.content_type)?;
    let reading = slot_reading(&req.content_type, &req.value)?;
    Ok(DecodeResult {
      document: reading.document,
      degradations: reading.degradations,
      embedded: Vec::new(),
    })
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    require_yaml(&req.content_type)?;
    let text =
      write(&req.document).map_err(|message| ComponentError::encode_failed(&req.content_type, message))?;
    Ok(EncodeResult {
      value: SlotValue {
        content: Value::String(BASE64.encode(text.as_bytes())),
        encoded: Some("base64".to_string()),
        content_type: Some(req.content_type),
      },
      embedded: Vec::new(),
    })
  }

  /// Nothing to refuse (spec §6.3): YAML can carry any shape JSON can.
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    require_yaml(&req.content_type)?;
    Ok(CompileResult::default())
  }

  /// Almost any text is a YAML document, so there is no signature to recognise (spec §6.5).
  fn detect(&self, _req: Detect) -> Result<DetectResult, ComponentError> {
    Err(ComponentError::operation_unsupported("content/detect"))
  }
}
