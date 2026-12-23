//! The built-in detector of binary types (component-interfaces spec §6.5, ADR 0146): it says what octets
//! are by their first bytes, for the shape language's `content-type` operator, and reads nothing.
//!
//! It declares no content type, so no slot is decoded by it and a binary body is bytes, as ADR 0036
//! decision 2 has it. A project's own component for one of these types is asked first, since a session's
//! declared components come before every built-in one.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_kernel::component::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, SlotValue, media_type_matches,
};

/// The type of octets that are of no known type and are not text.
const UNKNOWN_OCTETS: &str = "application/octet-stream";

/// Recognises binary types by their first bytes.
pub struct BinaryContent;

/// The component's name, which namespaces what it contributes (component-interfaces spec §2.4).
pub const NAME: &str = "binary";

/// Its handshake (component-interfaces spec §3.2, ADR 0122). It claims no content type: detection asks
/// every component, and everything else is routed by the types one declares.
pub fn hello() -> serde_json::Value {
  serde_json::json!({
    "component-protocol-version": 1,
    "component": { "name": NAME, "version": "1.0.0" },
    "interfaces": ["content"],
    "contributes": { "content-types": [] },
    "capabilities": {}
  })
}

/// The component as an embedding registers it (`Engine::register_component`).
pub fn component() -> pact_janus_kernel::component::NativeComponent {
  pact_janus_kernel::component::NativeComponent::new(hello()).with_content(std::sync::Arc::new(BinaryContent))
}

/// The octets of a slot that is still octets, or text: `None` for a document, or base64 that is not.
fn octets(value: &SlotValue) -> Option<Vec<u8>> {
  let content = value.content.as_str()?;
  match value.encoded.as_deref() {
    Some("base64") => BASE64.decode(content).ok(),
    _ => Some(content.as_bytes().to_vec()),
  }
}

impl ContentComponent for BinaryContent {
  fn handles(&self, _content_type: &str) -> bool {
    false
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    Err(ComponentError::unsupported_content_type(&req.content_type))
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    Err(ComponentError::unsupported_content_type(&req.content_type))
  }

  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    Err(ComponentError::unsupported_content_type(&req.content_type))
  }

  /// A type with a signature that is not a text type, which are the text and XML components'. Asked about
  /// `application/octet-stream`, octets with no signature that are not text are that.
  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
    let asked_about_octets = req
      .hint
      .as_deref()
      .is_some_and(|hint| media_type_matches(UNKNOWN_OCTETS, hint));
    let media_type = octets(&req.value).and_then(|octets| match infer::get(&octets) {
      Some(kind) => (kind.matcher_type() != infer::MatcherType::Text).then(|| kind.mime_type().to_string()),
      None => {
        let is_text = std::str::from_utf8(&octets).is_ok_and(|text| !text.contains('\0'));
        (asked_about_octets && !is_text).then(|| UNKNOWN_OCTETS.to_string())
      }
    });
    Ok(DetectResult {
      media_type,
      confidence: None,
    })
  }
}
