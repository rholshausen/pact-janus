//! What a v1–v4 pact's reply is read through (ADR 0136 decision 4): the run's content components, but
//! a type today's verifier has no body matcher for is text or octets whatever component claims it.
//!
//! Today's verifier compares JSON, XML, form and multipart bodies as what they are, and every other
//! body as text or octets ([`super::pact::BodyKind`]). [`super::pact`] reads the pact's body so, and the
//! reply's has to be read alike: a component that claims YAML, or a declared one that claims CSV, would
//! give the plan a document to compare with the pact's text.

use super::pact::BodyKind;
use crate::component::{
  Compile, CompileResult, ComponentError, ContentComponent, ContentRegistry, Decode, DecodeResult, Detect,
  DetectResult, Encode, EncodeResult, SlotValue,
};
use crate::plan::RuntimeValue;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::content_types::ContentType;
use std::sync::Arc;

/// `registry`, as a v1–v4 pact is verified through it: the same components, a multipart body's parts
/// included, with [`Uncompared`] ahead of them.
pub fn as_compared(registry: &ContentRegistry) -> ContentRegistry {
  ContentRegistry::new()
    .with(Arc::new(Uncompared {
      text: registry.route(TEXT).cloned(),
    }))
    .then(registry)
}

const TEXT: &str = "text/plain";

/// The types today's verifier compares as text or octets.
struct Uncompared {
  /// The component that reads text, which reads every type compared as text.
  text: Option<Arc<dyn ContentComponent>>,
}

fn kind(content_type: &str) -> Option<BodyKind> {
  ContentType::parse(content_type)
    .ok()
    .map(|parsed| BodyKind::of(&parsed))
}

impl ContentComponent for Uncompared {
  fn handles(&self, content_type: &str) -> bool {
    match kind(content_type) {
      Some(BodyKind::Text) => self.text.is_some(),
      Some(BodyKind::Bytes) => true,
      _ => false,
    }
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    match (kind(&req.content_type), &self.text) {
      (Some(BodyKind::Text), Some(text)) => text.decode(Decode {
        content_type: TEXT.to_string(),
        ..req
      }),
      _ => octets(&req.content_type, &req.value).map(DecodeResult::of),
    }
  }

  // A reply is only ever decoded: a v1–v4 request is sent as the octets the pact holds.
  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    Err(ComponentError::unsupported_content_type(&req.content_type))
  }

  fn compile(&self, _req: Compile) -> Result<CompileResult, ComponentError> {
    Ok(CompileResult::default())
  }

  fn detect(&self, _req: Detect) -> Result<DetectResult, ComponentError> {
    Err(ComponentError::operation_unsupported("content/detect"))
  }
}

/// A slot as octets, as one no component claims is read (ADR 0036 decision 2).
fn octets(content_type: &str, value: &SlotValue) -> Result<RuntimeValue, ComponentError> {
  match (value.encoded.as_deref(), value.content.as_str()) {
    (Some("base64"), Some(content)) => BASE64
      .decode(content)
      .map(RuntimeValue::Bytes)
      .map_err(|err| ComponentError::decode_failed(content_type, format!("invalid base64: {err}"))),
    _ => Ok(RuntimeValue::from_json(&value.content)),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use rstest::rstest;
  use serde_json::{Value, json};

  /// Answers every type `claims` names with a document, and text with its text.
  struct Claims(&'static [&'static str]);

  impl ContentComponent for Claims {
    fn handles(&self, content_type: &str) -> bool {
      self
        .0
        .iter()
        .any(|claimed| crate::component::media_type_matches(claimed, content_type))
    }
    fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
      Ok(DecodeResult::of(if self.0 == ["text/*"] {
        RuntimeValue::from_json(&req.value.content)
      } else {
        RuntimeValue::from_json(&json!({ "decoded-as": req.content_type }))
      }))
    }
    fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
      Err(ComponentError::unsupported_content_type(&req.content_type))
    }
    fn compile(&self, _req: Compile) -> Result<CompileResult, ComponentError> {
      Ok(CompileResult::default())
    }
    fn detect(&self, _req: Detect) -> Result<DetectResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/detect"))
    }
  }

  fn slot(content: Value, encoded: &str) -> SlotValue {
    SlotValue {
      content,
      encoded: Some(encoded.to_string()),
      content_type: None,
    }
  }

  /// A type today's verifier compares as text or octets is read so, even when a component, built in or
  /// declared, claims it; one it has a body matcher for goes to the component that claims it.
  #[rstest]
  #[case("text/yaml", RuntimeValue::String("aGk=".to_string()))]
  #[case("text/csv", RuntimeValue::String("aGk=".to_string()))]
  #[case("application/yaml", RuntimeValue::Bytes(b"hi".to_vec()))]
  #[case("application/vnd.thing+yaml; v=1", RuntimeValue::Bytes(b"hi".to_vec()))]
  #[case("application/json", RuntimeValue::from_json(&json!({ "decoded-as": "application/json" })))]
  #[case("text/xml", RuntimeValue::from_json(&json!({ "decoded-as": "text/xml" })))]
  fn a_body_is_read_as_today_compares_it(#[case] content_type: &str, #[case] expected: RuntimeValue) {
    let claims_all = &[
      "application/yaml",
      "application/*+yaml",
      "text/yaml",
      "text/csv",
      "application/json",
      "text/xml",
    ];
    let registry = ContentRegistry::new()
      .with(Arc::new(Claims(claims_all)))
      .with(Arc::new(Claims(&["text/*"])));
    let decoded = as_compared(&registry)
      .decode(Decode::of(content_type, slot(json!("aGk="), "base64")))
      .unwrap();
    assert_eq!(decoded.document, expected);
  }

  /// With no component for text, text is what it was without this view: nothing's.
  #[test]
  fn text_needs_a_component_that_reads_it() {
    let view = as_compared(&ContentRegistry::new());
    assert!(!view.handles("text/plain"));
    assert!(view.handles("image/png"));
  }
}
