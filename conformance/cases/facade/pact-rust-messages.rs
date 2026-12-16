// pact_consumer's messages: built with its message builders, asynchronous and synchronous, V3 and V4,
// and handed to the test by its iterators, as a suite written with pact_consumer processes them.

use bytes::Bytes;
use pact_consumer::builders::MessageInteractionBuilder;
use pact_consumer::prelude::*;
use pact_consumer::*;
use pact_models::generators::{Generator, GeneratorCategory};
use pact_models::path_exp::DocPath;
use serde_json::{Value, json};

fn json_of(bytes: Option<Bytes>) -> Value {
  serde_json::from_slice(&bytes.expect("the message has contents")).expect("JSON contents")
}

#[test]
fn hands_each_message_to_the_test() {
  let mut builder = PactBuilder::new_v4("rust-worker", "orders-events");
  builder
    .message_interaction("an order was shipped", |mut i| {
      i.given_with_params("an order exists", &json!({ "id": 42 }));
      i.metadata("topic", "orders");
      i.json_body(json_pattern!({
        "id": like!(42),
        "status": term!("^(SHIPPED|DELIVERED)$", "SHIPPED"),
        "lines": each_like!({ "sku": like!("book") }),
      }));
      i
    })
    .message_interaction("an order was noted", |mut i| {
      i.given("an order exists");
      i.body("deliver after six", Some("text/plain".to_string()));
      i
    });
  let mut seen = Vec::new();
  for message in builder.messages() {
    seen.push(message.description.clone());
    if message.description == "an order was shipped" {
      let body = json_of(message.contents.contents.value());
      assert_eq!(body["id"], 42);
      assert_eq!(body["status"], "SHIPPED");
      assert_eq!(body["lines"][0]["sku"], "book");
      assert_eq!(message.contents.metadata["topic"], "orders");
    } else {
      assert_eq!(
        message.contents.contents.value_as_string().as_deref(),
        Some("deliver after six")
      );
      assert_eq!(message.contents.metadata["contentType"], "text/plain");
    }
  }
  seen.sort();
  assert_eq!(seen, ["an order was noted", "an order was shipped"]);
}

#[test]
fn hands_a_synchronous_message_its_request_and_response() {
  let mut builder = PactBuilder::new_v4("rust-worker", "orders-rpc");
  builder.synchronous_message_interaction("ask for an order", |mut i| {
    i.given("an order exists");
    i.request_json_body(json_pattern!({ "id": like!(42) }));
    i.response_json_body(json_pattern!({ "id": like!(42), "status": like!("SHIPPED") }));
    i
  });
  for message in builder.synchronous_messages() {
    assert_eq!(json_of(message.request.contents.value())["id"], 42);
    assert_eq!(message.response.len(), 1);
    assert_eq!(
      json_of(message.response[0].contents.value())["status"],
      "SHIPPED"
    );
  }
}

#[test]
fn reads_a_v3_message_pact() {
  let mut builder = PactBuilder::new_v3_message("rust-worker", "legacy-events");
  builder.message_interaction("a customer was renamed", |mut i| {
    i.given("a customer exists");
    i.metadata("topic", "customers");
    i.json_body(json_pattern!({ "name": like!("Mai") }));
    i
  });
  let mut count = 0;
  for message in builder.v3_messages() {
    count += 1;
    assert_eq!(json_of(message.contents.value())["name"], "Mai");
    assert_eq!(message.metadata["topic"], "customers");
  }
  assert_eq!(count, 1);
}

#[tokio::test]
async fn builds_messages_with_the_async_builder() {
  let mut builder = PactBuilderAsync::new_v4("rust-worker", "stock-events");
  builder
    .message_interaction("stock was counted", |mut i| async move {
      i.contents_from(json!({ "pact:content-type": "application/json", "contents": { "count": 12 } }))
        .await;
      i
    })
    .await;
  builder
    .synchronous_message_interaction("ask for the stock", |mut i| async move {
      i.request_json_body(json_pattern!({ "sku": like!("book") }));
      i.response_json_body(json_pattern!({ "count": like!(12) }));
      i
    })
    .await;
  for message in builder.messages() {
    assert_eq!(json_of(message.contents.contents.value())["count"], 12);
  }
  for message in builder.synchronous_messages() {
    assert_eq!(json_of(message.response[0].contents.value())["count"], 12);
  }
}

#[test]
fn hands_the_test_a_generated_value() {
  let mut message = MessageInteractionBuilder::new("an invoice was raised")
    .json_body(json_pattern!({ "id": "00000000-0000-4000-8000-000000000000", "total": like!(10) }))
    .build();
  message.contents.generators.add_generator_with_subcategory(
    &GeneratorCategory::BODY,
    DocPath::new_unwrap("$.id"),
    Generator::Uuid(None),
  );
  let mut builder = PactBuilder::new_v4("rust-worker", "billing-events");
  builder.push_interaction(&message);
  for message in builder.messages() {
    let id = json_of(message.contents.contents.value())["id"]
      .as_str()
      .expect("an id")
      .to_string();
    assert_ne!(id, "00000000-0000-4000-8000-000000000000");
    assert_eq!(id.len(), 36);
  }
}

#[test]
fn a_message_the_test_did_not_take_fails() {
  let mut builder = PactBuilder::new_v4("rust-worker", "audit-events");
  builder
    .message_interaction("an order was audited", |mut i| {
      i.json_body(json_pattern!({ "id": like!(42) }));
      i
    })
    .message_interaction("an order was archived", |mut i| {
      i.json_body(json_pattern!({ "id": like!(42) }));
      i
    });
  let mut messages = builder.messages();
  messages.next().expect("a message");
}

#[test]
fn a_test_that_panics_fails() {
  let mut builder = PactBuilder::new_v4("rust-worker", "audit-events");
  builder.message_interaction("an order was audited", |mut i| {
    i.json_body(json_pattern!({ "id": like!(42) }));
    i
  });
  for message in builder.messages() {
    let body = json_of(message.contents.contents.value());
    assert_eq!(body["id"], 7, "the worker read the audit wrongly");
  }
}
