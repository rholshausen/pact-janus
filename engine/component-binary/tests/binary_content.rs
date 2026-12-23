//! What the binary detector says octets are (ADR 0146). The wire form of these answers is
//! `corpora/components/binary/`.

use base64::Engine;
use pact_janus_component_binary::{BinaryContent, component};
use pact_janus_kernel::component::{ContentComponent, Decode, Detect, SlotValue};
use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::json;

fn slot(octets: &[u8]) -> SlotValue {
  SlotValue {
    content: json!(base64::engine::general_purpose::STANDARD.encode(octets)),
    encoded: Some("base64".to_string()),
    content_type: None,
  }
}

fn detected(octets: &[u8], hint: Option<&str>) -> Option<String> {
  let request = Detect {
    value: slot(octets),
    hint: hint.map(str::to_string),
  };
  BinaryContent.detect(request).unwrap().media_type
}

#[rstest]
#[case::png(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", Some("image/png"))]
#[case::jpeg(b"\xff\xd8\xff\xe0", Some("image/jpeg"))]
#[case::pdf(b"%PDF-1.4 an order", Some("application/pdf"))]
#[case::zip(b"PK\x03\x04\0\0", Some("application/zip"))]
#[case::gzip(b"\x1f\x8b\x08\0", Some("application/gzip"))]
#[case::text(b"words", None)]
#[case::html_is_the_text_components(b"<html></html>", None)]
#[case::xml_is_the_xml_components(b"<?xml version='1.0'?><a/>", None)]
#[case::octets_of_no_type(b"\0\x01\x02\x03", None)]
#[case::nothing(b"", None)]
fn octets_are_known_by_their_first_bytes(#[case] octets: &[u8], #[case] expected: Option<&str>) {
  assert_eq!(detected(octets, None).as_deref(), expected);
  assert_eq!(
    detected(octets, Some("audio/mpeg")).as_deref(),
    expected,
    "whatever is asked about"
  );
}

#[rstest]
#[case::of_no_type(b"\0\x01\x02\x03", Some("application/octet-stream"))]
#[case::not_utf8(b"\xc3\x28", Some("application/octet-stream"))]
#[case::text(b"words", None)]
#[case::a_known_type(b"%PDF-1.4", Some("application/pdf"))]
fn asked_about_octets_it_says_so_of_those_that_are_nothing_else(
  #[case] octets: &[u8],
  #[case] expected: Option<&str>,
) {
  assert_eq!(
    detected(octets, Some("application/octet-stream")).as_deref(),
    expected
  );
}

#[test]
fn it_reads_no_content_type() {
  assert!(
    component().resolve().is_ok(),
    "the handshake is one the engine accepts"
  );
  assert!(!BinaryContent.handles("image/png"));
  assert!(
    BinaryContent
      .decode(Decode::of("image/png", slot(b"\x89PNG")))
      .is_err()
  );
}
