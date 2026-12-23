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
use pact_models::content_types::{ContentType, detect_content_type_from_bytes};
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

/// Whether a v1–v4 `contentType` rule finds `octets` to be `expected`, or else the type it finds them to be
/// (ADR 0145). Today's `match_content_type`, step by step: `infer` by their first bytes, whose answer is
/// final; else any octets without a NUL are `text/plain`, and are also what `pact_models` reads their
/// first 32 as; else `application/octet-stream`. Between the first two, today's verifier also asks the
/// MIME database of the machine it runs on, which is left out.
pub(crate) fn octets_are(expected: &str, octets: &[u8]) -> Result<(), String> {
  if let Some(found) = infer::get(octets) {
    let found = found.mime_type();
    return (found == expected).then_some(()).ok_or_else(|| found.to_string());
  }
  if octets.contains(&0) {
    const OCTETS: &str = "application/octet-stream";
    return (expected == OCTETS)
      .then_some(())
      .ok_or_else(|| OCTETS.to_string());
  }
  if expected == TEXT {
    return Ok(());
  }
  // Parsed, so that the two are compared in one case and with their parameters.
  let expected = ContentType::from(expected);
  match detect_content_type_from_bytes(octets) {
    Some(found) if found == expected => Ok(()),
    found => Err(found.map_or_else(|| TEXT.to_string(), |found| found.to_string())),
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

  /// Each step of today's `match_content_type`, and what the machine's MIME database would answer left out:
  /// with one, `[1]` can be `text/x-mpl2`.
  #[rstest]
  #[case::magic(b"\x89PNG\r\n\x1a\n", "image/png", None)]
  #[case::magic_is_final(b"<?xml version='1.0'?><a/>", "application/xml", Some("text/xml"))]
  #[case::text(b"hello", "text/plain", None)]
  #[case::json_is_text(b"{}", "text/plain", None)]
  #[case::json(b"{}", "application/json", None)]
  #[case::a_list(b"[1]", "application/json", None)]
  #[case::a_literal(b"null", "application/json", None)]
  #[case::text_in_another_case(b"hello", "TEXT/PLAIN", None)]
  #[case::parameters_differ(b"{}", "application/json; charset=utf-8", Some("application/json"))]
  #[case::words_are_not_json(b"hello", "application/json", Some("text/plain"))]
  #[case::not_utf8_and_no_nul(b"\xff\xfe", "application/json", Some("text/plain"))]
  #[case::a_nul(b"\xff\x00", "application/octet-stream", None)]
  #[case::a_nul_is_not_text(b"a\x00", "text/plain", Some("application/octet-stream"))]
  #[case::nothing(b"", "text/plain", None)]
  fn octets_are_what_today_detects(
    #[case] octets: &[u8],
    #[case] expected: &str,
    #[case] detected: Option<&str>,
  ) {
    assert_eq!(octets_are(expected, octets).err().as_deref(), detected);
  }

  /// With no component for text, text is what it was without this view: nothing's.
  #[test]
  fn text_needs_a_component_that_reads_it() {
    let view = as_compared(&ContentRegistry::new());
    assert!(!view.handles("text/plain"));
    assert!(view.handles("image/png"));
  }
}
