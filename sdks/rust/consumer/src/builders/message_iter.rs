//! The messages a `PactBuilder` built, handed to the test as pact_consumer's iterator hands them, each
//! as the engine serves it (ADR 0068): its contents and metadata the engine's, generated values
//! included, and the rest as the builder built it. Dropping the iterator reports the test's verdict
//! for each message and has the engine write the contract (ADR 0129).

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use bytes::Bytes;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::interaction::Interaction;
use pact_models::message::Message;
use pact_models::pact::Pact;
use pact_models::prelude::MessagePact;
use pact_models::prelude::v4::V4Pact;
use pact_models::v4::V4InteractionType;
use pact_models::v4::async_message::AsynchronousMessage;
use pact_models::v4::message_parts::MessageContents;
use pact_models::v4::sync_message::SynchronousMessage;
use serde_json::Value;

use crate::calls;
use crate::session::{Added, Session};

/// Iterator over the messages build with the PactBuilder
pub struct MessageIterator<MT> {
  session: Session,
  /// The messages the test has not taken yet.
  messages: VecDeque<(Added, MT)>,
  /// The messages the test took.
  taken: Vec<Added>,
}

/// Construct a new iterator over the asynchronous messages in the pact
pub fn asynchronous_messages_iter(
  pact: V4Pact,
  output_dir: &Option<PathBuf>,
) -> MessageIterator<AsynchronousMessage> {
  let messages = pact
    .filter_interactions(V4InteractionType::Asynchronous_Messages)
    .iter()
    .filter_map(|item| item.as_v4_async_message())
    .collect();
  serve(&pact, output_dir, messages, |mut message, parts| {
    message.contents = served(message.contents, &parts["message"]);
    message
  })
}

/// Construct a new iterator over the synchronous messages in the pact. Each has the one response a
/// contract records, its first.
pub fn synchronous_messages_iter(
  pact: V4Pact,
  output_dir: &Option<PathBuf>,
) -> MessageIterator<SynchronousMessage> {
  let messages = pact
    .filter_interactions(V4InteractionType::Synchronous_Messages)
    .iter()
    .filter_map(|item| item.as_v4_sync_message())
    .collect();
  serve(&pact, output_dir, messages, |mut message, parts| {
    message.request = served(message.request, &parts["request"]);
    let response = message.response.first().cloned().unwrap_or_default();
    message.response = vec![served(response, &parts["message"])];
    message
  })
}

/// Construct a new iterator over the messages in the Message Pact
pub fn messages_iter(pact: MessagePact, output_dir: &Option<PathBuf>) -> MessageIterator<Message> {
  let messages = pact.messages.clone();
  serve(&pact, output_dir, messages, |mut message, parts| {
    let contents = served(message.as_message_content(), &parts["message"]);
    message.contents = contents.contents;
    message.metadata = contents.metadata;
    message
  })
}

/// Opens a session for `pact` and adds each message to it, each as the engine served it.
fn serve<MT: Interaction>(
  pact: &dyn Pact,
  output_dir: &Option<PathBuf>,
  messages: Vec<MT>,
  configure: impl Fn(MT, &Value) -> MT,
) -> MessageIterator<MT> {
  let session = Session::open(&pact.consumer().name, &pact.provider().name, output_dir.clone());
  let specification = calls::specification(pact.specification_version());
  let plugins = calls::plugins(pact);
  let messages = messages
    .into_iter()
    .map(|message| {
      if message.as_v4_sync_message().is_some_and(|m| m.response.len() > 1) {
        eprintln!(
          "pact-janus: '{}' has {} responses, and a contract records the first",
          message.description(),
          message
            .as_v4_sync_message()
            .map(|m| m.response.len())
            .unwrap_or_default()
        );
      }
      let steps = calls::message(&message, &plugins).unwrap_or_else(|e| panic!("pact-janus: {e}"));
      let (added, served) = session.add(specification, steps, message.description());
      let message = configure(message, &served["parts"]);
      (added, message)
    })
    .collect();
  MessageIterator {
    session,
    messages,
    taken: Vec::new(),
  }
}

/// `contents` with the body and metadata the engine served in `part`, a part of `serve-variant`'s
/// answer.
fn served(mut contents: MessageContents, part: &Value) -> MessageContents {
  if let Some(body) = part.get("body") {
    let octets = body["content"]
      .as_str()
      .and_then(|text| BASE64.decode(text).ok())
      .unwrap_or_default();
    contents.contents = if octets.is_empty() {
      OptionalBody::Empty
    } else {
      let content_type = body["content-type"]
        .as_str()
        .and_then(|text| ContentType::parse(text).ok());
      OptionalBody::Present(Bytes::from(octets), content_type, None)
    };
  }
  if let Some(metadata) = part["metadata"]["content"].as_object() {
    contents.metadata = metadata
      .iter()
      .map(|(k, v)| (k.clone(), v.clone()))
      .collect::<HashMap<_, _>>();
  }
  contents
}

impl<MT> MessageIterator<MT> {
  /// Reports the test's verdict for every message, failing one the test did not take, then has the
  /// engine write the contract.
  fn finish(&mut self) -> Result<(), String> {
    let panicking = std::thread::panicking();
    for added in &self.taken {
      self
        .session
        .report(added, panicking.then_some("the test panicked"))?;
    }
    let mut problems = String::new();
    for (added, _) in &self.messages {
      self
        .session
        .report(added, Some("the test did not take it from the iterator"))?;
      problems.push_str(&format!(
        "\n  - message '{}' was not taken from the iterator\n",
        added.description
      ));
    }
    let written = self.session.finalise()?;
    if !problems.is_empty() && !panicking {
      return Err(format!(
        "Messages {} failed verification:\n{problems}",
        self.session.name()
      ));
    }
    if !panicking && !written {
      return Err(format!(
        "The engine withheld the contract between {}",
        self.session.name()
      ));
    }
    Ok(())
  }
}

impl<MT> Iterator for MessageIterator<MT> {
  type Item = MT;

  fn next(&mut self) -> Option<Self::Item> {
    let (added, message) = self.messages.pop_front()?;
    self.taken.push(added);
    Some(message)
  }
}

impl<MT> Drop for MessageIterator<MT> {
  fn drop(&mut self) {
    if let Err(message) = self.finish() {
      crate::util::panic_or_print_error(&message);
    }
  }
}
