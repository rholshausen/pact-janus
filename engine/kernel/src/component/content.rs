//! The content interface's request/result documents and native-binding trait
//! (component-interfaces spec §6, `schemas/v1/content.schema.json`): octets to document and back.
//! "This is the entire content of the rule that the kernel knows nothing about JSON — a shape
//! applies to what a content component decoded, never to a guess."
//!
//! `decode`/`encode`'s document is `plan::RuntimeValue` directly: the wire form tags it
//! (`x-tagged-by: "encoded"`) because JSON text needs a marker to carry bytes losslessly, but the
//! native binding passes in-memory values, and `RuntimeValue` already *is* "the shape language's
//! value model — JSON values plus bytes" (spec §6.1) with no ambiguity to tag.

use super::ComponentError;
use super::parts::SlotValue;
use crate::plan::RuntimeValue;
use serde_json::Value;
use std::collections::BTreeMap;

/// The engine's answers to the embedded content a component asked for (spec §6.6, ADR 0103), by the
/// id the component gave each: what the session's registry made of it, or why it could not.
pub type Embedded<T> = BTreeMap<String, Result<T, ComponentError>>;

#[derive(Debug, Clone)]
pub struct Decode {
  pub content_type: String,
  pub value: SlotValue,
  pub options: Option<Value>,
  /// On the request repeated after this component asked for embedded content (spec §6.6): the
  /// registry's decode of each slot it asked for. `None` on the first request.
  pub embedded: Option<Embedded<DecodeResult>>,
  /// What the interaction recorded for reading its slots as it declared them (spec §6.3, ADR 0123):
  /// the schemas its component's `compile` answered when it was added, such as a protobuf message's
  /// descriptors. Empty when it recorded none.
  pub schemas: Vec<SlotValue>,
}

impl Decode {
  /// The first request for a slot: `value` under `content_type`, with no options, nothing embedded and
  /// no schemas.
  pub fn of(content_type: impl Into<String>, value: SlotValue) -> Self {
    Decode {
      content_type: content_type.into(),
      value,
      options: None,
      embedded: None,
      schemas: Vec::new(),
    }
  }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecodeResult {
  pub document: RuntimeValue,
  /// Value-dependent losses this decode could not preserve (spec §6.4); empty when there are
  /// none, which is every case this task's components produce.
  pub degradations: Vec<Value>,
  /// Content inside these octets of another type, which this component asks the engine to decode
  /// through the session's registry before it answers (spec §6.6, ADR 0103). When it is not empty, the
  /// result is a question, not an answer: `document` is not read, and the engine repeats the request
  /// with [`Decode::embedded`].
  pub embedded: Vec<EmbeddedDecode>,
}

impl DecodeResult {
  /// An answer: `document`, with no degradations.
  pub fn of(document: RuntimeValue) -> Self {
    DecodeResult {
      document,
      degradations: Vec::new(),
      embedded: Vec::new(),
    }
  }

  /// A question: decode each of `embedded` first, and ask again.
  pub fn asking(embedded: Vec<EmbeddedDecode>) -> Self {
    DecodeResult {
      document: RuntimeValue::Absent,
      degradations: Vec::new(),
      embedded,
    }
  }
}

/// Octets of another type inside a slot's, which a component asks the engine to decode for it (spec
/// §6.6): a multipart part's body by the part's own `Content-Type`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedDecode {
  /// The component's own name for it, unique within one result, by which the answer comes back.
  pub id: String,
  pub content_type: String,
  pub value: SlotValue,
}

#[derive(Debug, Clone)]
pub struct Encode {
  pub content_type: String,
  pub document: RuntimeValue,
  pub options: Option<Value>,
  /// The shape the document was produced from, as the interaction declares it for the slot, when the
  /// engine produced it from one: a mock's reply, a verifier's request (spec §6.2, ADR 0101). It is
  /// what a component writes from when the document cannot say: a CSV header for a document with no
  /// rows. It never changes what the document is.
  pub shape: Option<Value>,
  /// On the request repeated after this component asked for embedded content (spec §6.6): the
  /// registry's encode of each document it asked for. `None` on the first request.
  pub embedded: Option<Embedded<EncodeResult>>,
  /// The interaction's schemas, as [`Decode::schemas`].
  pub schemas: Vec<SlotValue>,
}

impl Encode {
  /// The first request for a document: `document` as `content_type`, with no options, no shape,
  /// nothing embedded and no schemas.
  pub fn of(content_type: impl Into<String>, document: RuntimeValue) -> Self {
    Encode {
      content_type: content_type.into(),
      document,
      options: None,
      shape: None,
      embedded: None,
      schemas: Vec::new(),
    }
  }
}

#[derive(Debug, Clone)]
pub struct EncodeResult {
  pub value: SlotValue,
  /// Documents of another type inside this one, which this component asks the engine to encode
  /// through the session's registry before it answers (spec §6.6, ADR 0103). When it is not empty,
  /// `value` is not read, and the engine repeats the request with [`Encode::embedded`].
  pub embedded: Vec<EmbeddedEncode>,
}

impl EncodeResult {
  /// An answer: `value`.
  pub fn of(value: SlotValue) -> Self {
    EncodeResult {
      value,
      embedded: Vec::new(),
    }
  }

  /// A question: encode each of `embedded` first, and ask again.
  pub fn asking(embedded: Vec<EmbeddedEncode>) -> Self {
    EncodeResult {
      value: SlotValue {
        content: Value::Null,
        encoded: None,
        content_type: None,
      },
      embedded,
    }
  }
}

/// A document of another type inside the one a component is encoding, which it asks the engine to
/// encode for it (spec §6.6): a multipart part's body, by the part's own `Content-Type`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedEncode {
  /// The component's own name for it, unique within one result, by which the answer comes back.
  pub id: String,
  pub content_type: String,
  pub document: RuntimeValue,
  /// Where the document sits in the one being encoded, as a JSON pointer, when it sits somewhere a
  /// shape can describe. The engine encodes it with the part of the request's `shape` found there.
  pub at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Compile {
  pub content_type: String,
  pub shape: Value,
  pub path: String,
  /// The interaction's schemas, as [`Decode::schemas`]: empty when it is being added, and what it
  /// recorded then on every later compile.
  pub schemas: Vec<SlotValue>,
}

impl Compile {
  /// `shape` at `path`, under `content_type`, with no schemas.
  pub fn of(content_type: impl Into<String>, shape: Value, path: impl Into<String>) -> Self {
    Compile {
      content_type: content_type.into(),
      shape,
      path: path.into(),
      schemas: Vec::new(),
    }
  }
}

/// `content/compile` answers whether the component can carry the slot's shape under its content
/// type (spec §6.3): failing is how it refuses one, as `compile-failed`. A component contributes no
/// plan (ADR 0100); what a value operator means for its type is the `substitutions` its handshake
/// declares.
///
/// It may also answer `schemas`: what it needs to read the slot as the interaction declares it, which
/// the contract records and every later call for the interaction's slots is given (ADR 0123).
#[derive(Debug, Clone, Default)]
pub struct CompileResult {
  pub schemas: Vec<SlotValue>,
}

#[derive(Debug, Clone)]
pub struct Detect {
  pub value: SlotValue,
  /// The type being asked about (spec §6.5, ADR 0146): octets can be of more than one type, as JSON is
  /// text too, and a component answers this one when it is one they are.
  pub hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetectResult {
  pub media_type: Option<String>,
  pub confidence: Option<f64>,
}

/// What the document `decode` makes of `value` under `content_type` labels the member at `at` with
/// (spec §6.5, ADR 0077): a multipart part's own `Content-Type`, for the part's `body`. `at` is a
/// JSON pointer into that document.
#[derive(Debug, Clone)]
pub struct Label {
  pub content_type: String,
  pub value: SlotValue,
  pub at: String,
  /// The interaction's schemas, as [`Decode::schemas`].
  pub schemas: Vec<SlotValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabelResult {
  /// `None` when the member carries no label of its own.
  pub media_type: Option<String>,
}

/// Native binding (spec §9.1), same shape as [`super::transport::TransportComponent`] —
/// including its `Send + Sync` bound, for the same reason (plan task 4.5's live exchange loop
/// calls `decode`/`encode` from a background thread while the dispatch thread runs concurrently).
pub trait ContentComponent: Send + Sync {
  /// Whether this component handles `content_type` — the native projection of the `content-types`
  /// its handshake declares (spec §3.3), which is what a [`super::ContentRegistry`] routes on. Not an
  /// operation: it answers from the declaration, never from the octets.
  fn handles(&self, content_type: &str) -> bool;
  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError>;
  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError>;
  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError>;
  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError>;
  /// Optional (spec §6.5): a component whose documents carry no labels of their own does not
  /// implement it.
  fn label(&self, _req: Label) -> Result<LabelResult, ComponentError> {
    Err(ComponentError::operation_unsupported("content/label"))
  }
}

/// A content component as one interaction's slots reach it: every `decode`, `encode`, `compile` and
/// `label` it is asked is given the schemas the interaction recorded (spec §6.3, ADR 0123), unless the
/// request already carries some. Detection reads no slot's declaration, so it is passed on as it is.
pub struct WithSchemas<'a> {
  pub content: &'a dyn ContentComponent,
  pub schemas: &'a [SlotValue],
}

impl<'a> WithSchemas<'a> {
  /// `content` for an interaction that recorded `schemas`.
  pub fn new(content: &'a dyn ContentComponent, schemas: &'a [SlotValue]) -> Self {
    WithSchemas { content, schemas }
  }

  fn given(&self, schemas: &mut Vec<SlotValue>) {
    if schemas.is_empty() {
      schemas.extend(self.schemas.iter().cloned());
    }
  }
}

impl ContentComponent for WithSchemas<'_> {
  fn handles(&self, content_type: &str) -> bool {
    self.content.handles(content_type)
  }

  fn decode(&self, mut req: Decode) -> Result<DecodeResult, ComponentError> {
    self.given(&mut req.schemas);
    self.content.decode(req)
  }

  fn encode(&self, mut req: Encode) -> Result<EncodeResult, ComponentError> {
    self.given(&mut req.schemas);
    self.content.encode(req)
  }

  fn compile(&self, mut req: Compile) -> Result<CompileResult, ComponentError> {
    self.given(&mut req.schemas);
    self.content.compile(req)
  }

  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
    self.content.detect(req)
  }

  fn label(&self, mut req: Label) -> Result<LabelResult, ComponentError> {
    self.given(&mut req.schemas);
    self.content.label(req)
  }
}

/// `match:content-type`'s detector (shape-language spec §4.2, staged plan S1.10, ADR 0049, ADR 0146),
/// answered by a content component: on the live paths, the session's registry, which asks each of its
/// components in turn (component-interfaces spec §6.5).
///
/// The operator inspects octets, not a decoded document, so a value resolved from a whole slot is
/// read from the arrival's own `parts`, where its octets and its label still are. The slot's type is
/// the one the interaction declares for it, else the one it arrived labelled with, and detection
/// answers only when neither says one: detection resolves an absent type and never overrides one
/// (§6.5). `application/octet-stream` says none, unless it is the type asked about: it is what octets
/// are called when nobody knows what they are.
///
/// A member of a slot's document is labelled by the component that decoded the slot, when it labels it
/// (`content/label`: a multipart part's body by the part's own `Content-Type`, ADR 0077), and read by
/// the same rule. With no label it is detected as it stands: its text, or the octets its text is the
/// base64 of, which is how a document that has no octets carries them. A pact's `contentType` matcher is
/// not this operator: it is `legacy:content-type` (ADR 0145).
pub struct ContentDetection<'a> {
  pub content: &'a dyn ContentComponent,
  pub parts: Option<&'a super::Parts>,
  pub declared: Option<&'a crate::common::ContentTypes>,
}

/// The type of octets nobody knows the type of (RFC 2046 §4.5.1), which says nothing about them.
const UNKNOWN_OCTETS: &str = "application/octet-stream";

/// Whether `content_type` answers a question about `expected`: any type does, but the one that says no
/// more than that there are octets, unless that is what is asked.
fn says_a_type(content_type: &str, expected: &str) -> bool {
  !super::media_type_matches(UNKNOWN_OCTETS, content_type)
    || super::media_type_matches(expected, content_type)
}

/// Octets as a slot carries them, with nothing saying what they are.
fn unlabelled_octets(octets: &[u8]) -> SlotValue {
  SlotValue {
    content: Value::String(base64::Engine::encode(
      &base64::engine::general_purpose::STANDARD,
      octets,
    )),
    encoded: Some("base64".to_string()),
    content_type: None,
  }
}

impl<'a> ContentDetection<'a> {
  /// Detection of values alone, with no arrival behind them: what a golden corpus case has.
  pub fn of(content: &'a dyn ContentComponent) -> Self {
    ContentDetection {
      content,
      parts: None,
      declared: None,
    }
  }

  fn detected(&self, value: SlotValue, expected: &str) -> Option<String> {
    self
      .content
      .detect(Detect {
        value,
        hint: Some(expected.to_string()),
      })
      .ok()
      .and_then(|result| result.media_type)
  }

  /// What a member's value is detected as: its text, and when that is not what is asked about, the
  /// octets its text is the base64 of.
  fn detected_value(&self, value: &RuntimeValue, expected: &str) -> Option<String> {
    let text = match value {
      RuntimeValue::Bytes(octets) => return self.detected(unlabelled_octets(octets), expected),
      RuntimeValue::String(text) => text,
      _ => return None,
    };
    let as_text = self.detected(
      SlotValue {
        content: Value::String(text.clone()),
        encoded: Some("text".to_string()),
        content_type: None,
      },
      expected,
    );
    let is_expected = |found: &String| super::media_type_matches(expected, found);
    if as_text.as_ref().is_some_and(is_expected) {
      return as_text;
    }
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text)
      .ok()
      .and_then(|octets| self.detected(unlabelled_octets(&octets), expected))
      .filter(is_expected)
      .or(as_text)
  }
}

impl crate::plan::ContentDetector for ContentDetection<'_> {
  fn detect(&self, value: &RuntimeValue, at: Option<&str>, expected: &str) -> Option<String> {
    let slot = at.and_then(|at| {
      let (part, rest) = at.strip_prefix("$.")?.split_once('.')?;
      let end = rest.find(['.', '[']).unwrap_or(rest.len());
      let (slot, member) = rest.split_at(end);
      self
        .parts?
        .get(part)?
        .get(slot)
        .map(|raw| (part, slot, raw, member))
    });
    let Some((part, slot, raw, member)) = slot else {
      return self.detected_value(value, expected);
    };
    let declared = crate::common::declared_type(self.declared, part, slot);
    let labelled = raw.content_type.as_deref();
    if member.is_empty() {
      let says = |content_type: &&str| says_a_type(content_type, expected);
      return declared
        .filter(says)
        .or(labelled.filter(says))
        .map(str::to_string)
        .or_else(|| self.detected(raw.clone(), expected))
        .or_else(|| declared.or(labelled).map(str::to_string));
    }
    let label = declared
      .or(labelled)
      .zip(crate::plan::pointer(member))
      .and_then(|(content_type, at)| {
        self
          .content
          .label(Label {
            content_type: content_type.to_string(),
            value: raw.clone(),
            at,
            schemas: Vec::new(),
          })
          .ok()?
          .media_type
      });
    match label {
      Some(label) if says_a_type(&label, expected) => Some(label),
      label => self.detected_value(value, expected).or(label),
    }
  }
}

#[cfg(test)]
mod detection_tests {
  use super::*;
  use crate::component::Parts;
  use crate::plan::ContentDetector;
  use serde_json::json;

  /// Detects JSON for a string or octets that start with `{`, and nothing else.
  struct Braces;

  impl ContentComponent for Braces {
    fn handles(&self, _content_type: &str) -> bool {
      false
    }
    fn decode(&self, _req: Decode) -> Result<DecodeResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/decode"))
    }
    fn encode(&self, _req: Encode) -> Result<EncodeResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/encode"))
    }
    fn compile(&self, _req: Compile) -> Result<CompileResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/compile"))
    }
    fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
      let text = match req.value.encoded.as_deref() {
        Some("base64") => String::from_utf8(
          base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            req.value.content.as_str().unwrap(),
          )
          .unwrap(),
        )
        .unwrap_or_default(),
        _ => req.value.content.as_str().unwrap_or_default().to_string(),
      };
      Ok(DetectResult {
        media_type: text.starts_with('{').then(|| "application/json".to_string()),
        confidence: None,
      })
    }
  }

  fn reply(label: Option<&str>, body: &str) -> Parts {
    let slot = SlotValue {
      content: json!(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        body
      )),
      encoded: Some("base64".to_string()),
      content_type: label.map(str::to_string),
    };
    Parts::from([(
      "response".to_string(),
      BTreeMap::from([("body".to_string(), slot)]),
    )])
  }

  use std::collections::BTreeMap;

  #[test]
  fn a_whole_slot_is_its_declared_type_else_its_label_else_what_its_octets_are_detected_as() {
    let decoded = RuntimeValue::from_json(&json!({ "decoded": true }));
    let at = Some("$.response.body");
    let declared = BTreeMap::from([(
      "response".to_string(),
      BTreeMap::from([("body".to_string(), "text/csv".to_string())]),
    )]);
    let none = BTreeMap::new();
    let detect = |parts: &Parts, declared: &crate::common::ContentTypes| {
      ContentDetection {
        content: &Braces,
        parts: Some(parts),
        declared: Some(declared),
      }
      .detect(&decoded, at, "application/json")
    };
    let labelled = reply(Some("text/plain"), "{\"a\":1}");
    let unlabelled = reply(None, "{\"a\":1}");
    assert_eq!(detect(&labelled, &declared).as_deref(), Some("text/csv"));
    assert_eq!(detect(&labelled, &none).as_deref(), Some("text/plain"));
    assert_eq!(detect(&unlabelled, &none).as_deref(), Some("application/json"));
    assert_eq!(detect(&reply(None, "plain"), &none), None);
  }

  /// ADR 0146 decision 1: the type of unknown octets says nothing, declared or labelled, unless it is
  /// the one asked about.
  #[test]
  fn a_slot_of_unknown_octets_is_what_it_is_labelled_or_detected_as() {
    let octets = "application/octet-stream";
    let declared = BTreeMap::from([(
      "response".to_string(),
      BTreeMap::from([("body".to_string(), octets.to_string())]),
    )]);
    let none = BTreeMap::new();
    let detect = |parts: &Parts, declared: &crate::common::ContentTypes, expected: &str| {
      ContentDetection {
        content: &Braces,
        parts: Some(parts),
        declared: Some(declared),
      }
      .detect(&RuntimeValue::Null, Some("$.response.body"), expected)
      .unwrap()
    };
    let json = "application/json";
    let labelled = reply(Some("Application/Octet-Stream; q=1"), "{}");
    assert_eq!(detect(&labelled, &none, json), json);
    assert_eq!(detect(&reply(None, "{}"), &declared, json), json);
    assert_eq!(
      detect(&reply(Some("text/plain"), "{}"), &declared, json),
      "text/plain",
      "a label says more than the declaration, and detection does not override it"
    );
    assert_eq!(
      detect(&labelled, &none, octets),
      "Application/Octet-Stream; q=1",
      "asked about, it is the type"
    );
    assert_eq!(
      detect(&reply(Some(octets), "words"), &none, json),
      octets,
      "nothing detected leaves what it was called"
    );
  }

  /// ADR 0146 decision 4: a document with no octets of its own carries them as base64.
  #[test]
  fn a_member_is_detected_from_its_text_and_then_from_the_octets_it_is_the_base64_of() {
    let detect = |text: &str| {
      ContentDetection::of(&Braces).detect(&RuntimeValue::String(text.to_string()), None, "application/json")
    };
    assert_eq!(detect("{}").as_deref(), Some("application/json"));
    assert_eq!(detect("e30=").as_deref(), Some("application/json"));
    assert_eq!(detect("d29yZHM="), None);
    assert_eq!(detect("words"), None);
  }

  /// [`Braces`], labelling two members of any slot: `/file/0/body` as text, `/unknown/0/body` as octets.
  struct Labels;

  impl ContentComponent for Labels {
    fn handles(&self, _content_type: &str) -> bool {
      true
    }
    fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
      Braces.decode(req)
    }
    fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
      Braces.encode(req)
    }
    fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
      Braces.compile(req)
    }
    fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
      Braces.detect(req)
    }
    fn label(&self, req: Label) -> Result<LabelResult, ComponentError> {
      Ok(LabelResult {
        media_type: match req.at.as_str() {
          "/file/0/body" => Some("text/plain".to_string()),
          "/unknown/0/body" => Some("application/octet-stream".to_string()),
          _ => None,
        },
      })
    }
  }

  #[test]
  fn a_member_of_a_slot_is_the_type_its_component_labels_it_else_what_it_is_detected_as() {
    let parts = reply(Some("multipart/form-data; boundary=b"), "--b--");
    let none = BTreeMap::new();
    let detect = |at: &str, value: &str| {
      ContentDetection {
        content: &Labels,
        parts: Some(&parts),
        declared: Some(&none),
      }
      .detect(
        &RuntimeValue::String(value.to_string()),
        Some(at),
        "application/json",
      )
    };
    assert_eq!(
      detect("$.response.body.file[0].body", "{}").as_deref(),
      Some("text/plain"),
      "the label decides, not the content"
    );
    assert_eq!(
      detect("$.response.body.other[0].body", "{}").as_deref(),
      Some("application/json"),
      "a member with no label is detected"
    );
    assert_eq!(
      detect("$.response.body.unknown[0].body", "{}").as_deref(),
      Some("application/json"),
      "and so is one whose label says only that it is octets"
    );
  }

  #[test]
  fn a_path_below_a_slot_is_a_json_pointer_into_its_document() {
    assert_eq!(
      crate::plan::pointer(".file[0].body").as_deref(),
      Some("/file/0/body")
    );
    assert_eq!(crate::plan::pointer("[''][1].body").as_deref(), Some("//1/body"));
    assert_eq!(
      crate::plan::pointer("['a/b~c'][0]").as_deref(),
      Some("/a~1b~0c/0")
    );
    assert_eq!(crate::plan::pointer("").as_deref(), Some(""));
    assert_eq!(crate::plan::pointer("[x]"), None);
  }

  #[test]
  fn a_value_with_no_slot_behind_it_is_detected_as_it_stands() {
    let detection = ContentDetection::of(&Braces);
    assert_eq!(
      detection
        .detect(
          &RuntimeValue::String("{}".to_string()),
          Some("$.response.body.inner"),
          "application/json"
        )
        .as_deref(),
      Some("application/json")
    );
    assert_eq!(
      detection.detect(&RuntimeValue::from_json(&json!(1)), None, "application/json"),
      None
    );
  }
}
