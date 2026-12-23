//! The built-in plain-text content component (component-interfaces spec §6, ADR 0036 decision 1):
//! `text/*` octets to a string document and back. In-tree, but bound through the same interface a
//! third-party component uses (ADR 0012), as the JSON one is.
//!
//! Every embedding registers it after JSON, and a session's declared components come before both,
//! so a component for a particular text type (CSV, and S1.22's XML) is asked first and this one
//! answers for the rest.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_kernel::component::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, SlotValue, media_type_matches,
};
use pact_janus_kernel::plan::RuntimeValue;
use serde_json::Value;

/// The media types this component declares.
pub const MEDIA_TYPE: &str = "text/*";

/// The type any text is.
const PLAIN: &str = "text/plain";

/// Text in any `text/` type, read as UTF-8 whatever its `charset` says, as today's verifier reads it.
pub struct TextContent;

impl TextContent {
  pub fn new() -> Self {
    TextContent
  }
}

impl Default for TextContent {
  fn default() -> Self {
    Self::new()
  }
}

/// The component's name, which namespaces what it contributes (component-interfaces spec §2.4).
pub const NAME: &str = "text";

/// Its handshake (component-interfaces spec §3.2, ADR 0122): the content types it is asked about, which
/// the engine reads from here and nowhere else.
pub fn hello() -> serde_json::Value {
  serde_json::json!({
    "component-protocol-version": 1,
    "component": { "name": NAME, "version": "1.0.0" },
    "interfaces": ["content"],
    "contributes": {
      "content-types": [
        { "media-type": "text/*" }
      ]
    },
    "capabilities": {}
  })
}

/// The text component as an embedding registers it (`Engine::register_component`).
pub fn component() -> pact_janus_kernel::component::NativeComponent {
  pact_janus_kernel::component::NativeComponent::new(hello())
    .with_content(std::sync::Arc::new(TextContent::new()))
}

fn require_text(content_type: &str) -> Result<(), ComponentError> {
  if media_type_matches(MEDIA_TYPE, content_type) {
    Ok(())
  } else {
    Err(ComponentError::unsupported_content_type(content_type))
  }
}

/// A slot's content as text: `base64` octets that are UTF-8, or content already carried as a string.
fn slot_text(content_type: &str, value: &SlotValue) -> Result<String, ComponentError> {
  let Some(content) = value.content.as_str() else {
    return Err(ComponentError::decode_failed(
      content_type,
      "a text slot's content must be a string",
    ));
  };
  match value.encoded.as_deref() {
    Some("base64") => {
      let bytes = BASE64
        .decode(content)
        .map_err(|err| ComponentError::decode_failed(content_type, format!("invalid base64: {err}")))?;
      String::from_utf8(bytes)
        .map_err(|err| ComponentError::decode_failed(content_type, format!("not valid UTF-8: {err}")))
    }
    None | Some("text") | Some("json") => Ok(content.to_string()),
    Some(other) => Err(ComponentError::decode_failed(
      content_type,
      format!("unrecognised content encoding '{other}'"),
    )),
  }
}

impl ContentComponent for TextContent {
  fn handles(&self, content_type: &str) -> bool {
    require_text(content_type).is_ok()
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    require_text(&req.content_type)?;
    Ok(DecodeResult {
      document: RuntimeValue::String(slot_text(&req.content_type, &req.value)?),
      degradations: Vec::new(),
      embedded: Vec::new(),
    })
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    require_text(&req.content_type)?;
    let RuntimeValue::String(text) = &req.document else {
      return Err(ComponentError::encode_failed(
        &req.content_type,
        "only a string can be written as text",
      ));
    };
    Ok(EncodeResult {
      value: SlotValue {
        content: Value::String(BASE64.encode(text.as_bytes())),
        encoded: Some("base64".to_string()),
        content_type: Some(req.content_type),
      },
      embedded: Vec::new(),
    })
  }

  /// Spec §6.3: a text body is one string, so a shape that admits no string at all, such as rows of
  /// a `text/csv` body, is refused: this component cannot write it, and the slot needs a component
  /// for its type (ADR 0036).
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    require_text(&req.content_type)?;
    if !admits_a_string(&req.shape) {
      return Err(ComponentError::encode_failed(
        &req.content_type,
        format!(
          "the built-in text component writes a body as one string, and this shape ('{}') admits no string",
          req.shape.get("shape").and_then(Value::as_str).unwrap_or("?")
        ),
      ));
    }
    Ok(CompileResult::default())
  }

  /// Spec §6.5, ADR 0146. A text type with a signature, HTML or a script, is recognised by it; XML is
  /// its own component's. Any other UTF-8 is `text/plain`, which is answered only when it is what is
  /// asked about: every body that is text is that too, so volunteering it would claim them all.
  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
    let asked_about_text = req
      .hint
      .as_deref()
      .is_some_and(|hint| media_type_matches(hint, PLAIN));
    let media_type = slot_text(PLAIN, &req.value)
      .ok()
      .and_then(|text| match infer::get(text.as_bytes()) {
        Some(kind) if kind.matcher_type() == infer::MatcherType::Text && kind.mime_type() != "text/xml" => {
          Some(kind.mime_type().to_string())
        }
        Some(_) => None,
        None => (asked_about_text && !text.contains('\0')).then(|| PLAIN.to_string()),
      });
    Ok(DetectResult {
      media_type,
      confidence: None,
    })
  }
}

/// Whether a shape (shape-language spec §4) admits some string. Conservative: only a shape that can
/// never be a string is refused, and an operator this component does not know is taken to admit one.
fn admits_a_string(shape: &Value) -> bool {
  let example_is_a_string = || shape.get("example").is_none_or(Value::is_string);
  match shape.get("shape").and_then(Value::as_str) {
    Some(
      "object" | "array" | "each-like" | "each-entry" | "contains" | "number" | "integer" | "decimal"
      | "boolean" | "null",
    ) => false,
    Some("equality" | "type") => example_is_a_string(),
    Some("optional" | "nullable") => shape.get("of").is_none_or(admits_a_string),
    Some("any-of") => shape
      .get("options")
      .and_then(Value::as_array)
      .is_none_or(|options| options.iter().any(Value::is_string)),
    Some("one-of") => shape
      .get("alternatives")
      .and_then(Value::as_object)
      .is_none_or(|alternatives| alternatives.values().any(admits_a_string)),
    _ => true,
  }
}
