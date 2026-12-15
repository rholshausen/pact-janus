//! The message builder and what a message test is handed (behavioural spec 'message',
//! 'message-contents', 'message-request', and 'execute' for a message; ADR 0068). Building makes no
//! protocol call; reading a delivered message decodes nothing but its octets.

use base64::Engine as _;
use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::generated::protocol::DeliveredSlotValue;
use crate::interaction::{Body, Param, document, exclusion, provider_state};
use crate::shapes::{Content, Template};

/// A message the provider emits and the consumer receives, as its chain has described it so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
  description: String,
  states: Vec<Value>,
  exclusions: Vec<Value>,
  /// Part -> its slots, and its body's media type: `content`'s, else JSON (ADR 0068 decision 2).
  parts: IndexMap<String, (Map<String, Value>, Option<String>)>,
}

impl Message {
  pub(crate) fn new(description: String) -> Message {
    Message {
      description,
      states: Vec::new(),
      exclusions: Vec::new(),
      parts: IndexMap::new(),
    }
  }

  pub fn description(&self) -> &str {
    &self.description
  }

  /// As an interaction's `given`.
  pub fn given(self, name: impl Into<String>) -> Message {
    self.given_with(name, Vec::<(String, Param)>::new())
  }

  /// As an interaction's `given_with`.
  pub fn given_with<K: Into<String>, P: Into<Param>>(
    mut self,
    name: impl Into<String>,
    params: impl IntoIterator<Item = (K, P)>,
  ) -> Message {
    self.states.push(provider_state(name.into(), params));
    self
  }

  /// As an interaction's `exclude`.
  pub fn exclude<D: Into<String>, P: Into<String>>(
    mut self,
    when: impl IntoIterator<Item = (D, P)>,
    reason: impl Into<String>,
  ) -> Message {
    self.exclusions.push(exclusion(when, reason.into()));
    self
  }

  /// `message-contents`: the message delivered, `parts.message`.
  pub fn contents(self, describe: impl FnOnce(MessageSlots) -> MessageSlots) -> Message {
    self.declare("message", describe(MessageSlots::default()))
  }

  /// `message-request`: the request a synchronous message answers, `parts.request`.
  pub fn request(self, describe: impl FnOnce(MessageSlots) -> MessageSlots) -> Message {
    self.declare("request", describe(MessageSlots::default()))
  }

  fn declare(mut self, part: &str, slots: MessageSlots) -> Message {
    let compiled = slots.compiled();
    self.parts.insert(part.to_string(), compiled);
    self
  }

  /// The interaction-spec document this chain describes.
  pub fn build(&self) -> Value {
    let mut parts = Map::new();
    let mut content_types = IndexMap::new();
    for name in ["request", "message"] {
      if let Some((slots, media_type)) = self.parts.get(name) {
        parts.insert(name.to_string(), Value::Object(slots.clone()));
        if let Some(media_type) = media_type {
          content_types.insert(
            name.to_string(),
            [("body".to_string(), Value::from(media_type.clone()))]
              .into_iter()
              .collect(),
          );
        }
      }
    }
    document(
      &self.description,
      json!({ "kind": "message", "mode": "emissive" }),
      &self.states,
      parts,
      &content_types,
      &self.exclusions,
    )
  }
}

/// A message's slots: its metadata, member by member, and its body.
///
/// ```compile_fail
/// use pact_janus::{Janus, shapes::content};
/// // A metadata member is not a slot, so it has no content type of its own.
/// let janus = Janus::new("web-app", "orders-api");
/// janus.message("m").contents(|m| m.metadata("contentType", content("text/plain", "x")));
/// ```
#[derive(Debug, Default)]
pub struct MessageSlots {
  metadata: IndexMap<String, Template>,
  body: Option<Body>,
}

impl MessageSlots {
  /// The slots, compiled: `metadata` an object with a member per name, `body` by the 'literal' rules;
  /// and the body's media type, `content`'s, else JSON (ADR 0068 decision 2).
  pub(crate) fn compiled(self) -> (Map<String, Value>, Option<String>) {
    let mut compiled = Map::new();
    if !self.metadata.is_empty() {
      compiled.insert("metadata".to_string(), Template::Object(self.metadata).compile());
    }
    let mut media_type = None;
    if let Some(body) = self.body {
      let (document, declared) = match body {
        Body::Template(template) => (template, "application/json".to_string()),
        Body::Content(Content { media_type, document }) => (document, media_type),
      };
      compiled.insert("body".to_string(), document.compile());
      media_type = Some(declared);
    }
    (compiled, media_type)
  }

  /// One metadata member, compiled by the 'literal' rules.
  pub fn metadata(mut self, name: impl Into<String>, value: impl Into<Template>) -> MessageSlots {
    self.metadata.insert(name.into(), value.into());
    self
  }

  /// The body: a template, declared JSON, or a [`Content`] naming its type.
  pub fn body(mut self, body: impl Into<Body>) -> MessageSlots {
    self.body = Some(body.into());
    self
  }
}

/// The message a message test is handed: what the engine delivered for the variant (ADR 0068 decision 3).
#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedMessage {
  body: Vec<u8>,
  content_type: Option<String>,
  metadata: Map<String, Value>,
  request: Option<Box<ReceivedMessage>>,
}

impl ReceivedMessage {
  /// Read from `serve-variant`'s parts by `execute`: the `message` part, with a synchronous message's `request`.
  pub(crate) fn received(parts: &IndexMap<String, IndexMap<String, DeliveredSlotValue>>) -> ReceivedMessage {
    let request = parts
      .get("request")
      .map(|part| Box::new(ReceivedMessage::part(Some(part), None)));
    ReceivedMessage::part(parts.get("message"), request)
  }

  fn part(
    part: Option<&IndexMap<String, DeliveredSlotValue>>,
    request: Option<Box<ReceivedMessage>>,
  ) -> ReceivedMessage {
    let body = part.and_then(|p| p.get("body"));
    let metadata = match part.and_then(|p| p.get("metadata")).map(|m| &m.content) {
      Some(Value::Object(metadata)) => metadata.clone(),
      _ => Map::new(),
    };
    ReceivedMessage {
      body: body.map(octets).unwrap_or_default(),
      content_type: body.and_then(|b| b.content_type.clone()),
      metadata,
      request,
    }
  }

  /// The body's octets; empty when the message has none.
  pub fn body(&self) -> &[u8] {
    &self.body
  }

  /// The body's media type, when it is labelled with one.
  pub fn content_type(&self) -> Option<&str> {
    self.content_type.as_deref()
  }

  /// The message's metadata; empty when it has none.
  pub fn metadata(&self) -> &Map<String, Value> {
    &self.metadata
  }

  /// A synchronous message's request: the message the consumer sends.
  pub fn request(&self) -> Option<&ReceivedMessage> {
    self.request.as_deref()
  }

  /// The body as UTF-8 text, with any invalid sequence replaced.
  pub fn text(&self) -> String {
    String::from_utf8_lossy(&self.body).into_owned()
  }

  /// The body read as JSON.
  pub fn json(&self) -> serde_json::Result<Value> {
    serde_json::from_slice(&self.body)
  }
}

/// A slot's octets: base64 decoded, text as its UTF-8 encoding, any other value as its JSON text.
fn octets(slot: &DeliveredSlotValue) -> Vec<u8> {
  match (slot.encoded.as_deref(), &slot.content) {
    (Some("base64"), Value::String(text)) => base64::engine::general_purpose::STANDARD
      .decode(text)
      .unwrap_or_default(),
    (Some("text"), Value::String(text)) => text.as_bytes().to_vec(),
    (_, other) => other.to_string().into_bytes(),
  }
}
