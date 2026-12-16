// pact_verifier's provider API: pacts from files, a directory and JSON, verified against a provider, its
// states set up through a state change URL, its options reaching the provider, a message asked of it,
// and a failed interaction failing the run. Each provider is a pact_consumer mock server, as in
// pact_verifier's own tests.

use std::sync::Arc;

use pact_consumer::prelude::*;
use pact_verifier::callback_executors::HttpRequestProviderStateExecutor;
use pact_verifier::*;

/// A provider on the mock's port, as a suite names one.
fn provider(port: Option<u16>) -> ProviderInfo {
  ProviderInfo {
    name: "orders-api".to_string(),
    host: "127.0.0.1".to_string(),
    transports: vec![ProviderTransport {
      port,
      ..ProviderTransport::default()
    }],
    ..ProviderInfo::default()
  }
}

/// A pact between `web-app` and `orders-api` with these interactions.
fn pact(interactions: &str) -> String {
  format!(
    r#"{{ "consumer": {{ "name": "web-app" }}, "provider": {{ "name": "orders-api" }},
         "interactions": [{interactions}], "metadata": {{ "pactSpecification": {{ "version": "3.0.0" }} }} }}"#
  )
}

const GET_ORDER: &str = r#"{ "description": "get an order", "request": { "method": "GET", "path": "/orders/42" },
  "response": { "status": 200, "headers": { "Content-Type": "application/json" }, "body": { "id": 42 } } }"#;

const LIST_ORDERS: &str = r#"{ "description": "list the orders", "request": { "method": "GET", "path": "/orders" },
  "response": { "status": 200, "headers": { "Content-Type": "application/json" }, "body": [] } }"#;

fn options() -> VerificationOptions<NullRequestFilterExecutor> {
  VerificationOptions::default()
}

fn no_states() -> Arc<HttpRequestProviderStateExecutor> {
  Arc::new(HttpRequestProviderStateExecutor::default())
}

#[tokio::test]
async fn verifies_pacts_from_files_a_directory_and_json() {
  let service = PactBuilder::new("pact-rust-verifier", "orders-api")
    .interaction("get an order", "", |mut i| {
      i.request.path("/orders/42");
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 42 }));
      i
    })
    .interaction("list the orders", "", |mut i| {
      i.request.path("/orders");
      i.response.ok().content_type("application/json").json_body(json_pattern!([]));
      i
    })
    .start_mock_server(None, None);
  let dir = std::env::current_dir().unwrap().join("pacts");
  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(dir.join("web-app-orders-api.json"), pact(GET_ORDER)).unwrap();
  let file = std::env::current_dir().unwrap().join("list.json");
  std::fs::write(&file, pact(LIST_ORDERS)).unwrap();

  let result = verify_provider_async(
    provider(service.url().port()),
    vec![
      PactSource::Dir(dir.to_string_lossy().to_string()),
      PactSource::File(file.to_string_lossy().to_string()),
      PactSource::String(pact(GET_ORDER)),
    ],
    FilterInfo::None,
    vec![],
    &options(),
    None,
    &no_states(),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
  let described: Vec<&str> = result.interaction_results.iter().map(|r| r.description.as_str()).collect();
  assert_eq!(
    described,
    [
      "Verifying a pact between web-app and orders-api - get an order",
      "Verifying a pact between web-app and orders-api - list the orders",
      "Verifying a pact between web-app and orders-api - get an order",
    ]
  );
}

#[tokio::test]
async fn a_failed_interaction_fails_the_run() {
  let service = PactBuilder::new("pact-rust-verifier", "orders-api")
    .interaction("get another order", "", |mut i| {
      i.request.path("/orders/42");
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 7 }));
      i
    })
    .start_mock_server(None, None);
  let result = verify_provider_async(
    provider(service.url().port()),
    // The second interaction is never reached: the first failure ends the run.
    vec![PactSource::String(pact(&format!("{GET_ORDER}, {LIST_ORDERS}")))],
    FilterInfo::None,
    vec![],
    &VerificationOptions {
      exit_on_first_failure: true,
      ..options()
    },
    None,
    &no_states(),
    None,
  )
  .await
  .unwrap();

  assert!(!result.result);
  assert_eq!(result.interaction_results.len(), 1);
  let (described, failure) = &result.errors[0];
  assert_eq!(described, "Verifying a pact between web-app and orders-api - get an order");
  let failure: serde_json::Value = failure.into();
  assert_eq!(failure["type"], "mismatches");
  assert_eq!(failure["mismatches"][0]["path"], "$.response.body.id");
}

#[tokio::test]
async fn state_change_requests_go_to_the_url() {
  let states = PactBuilder::new("pact-rust-verifier", "orders-api-states")
    .interaction("set up an order", "", |mut i| {
      i.request
        .post()
        .path("/states")
        .json_body(json_pattern!({ "state": "an order exists", "params": { "id": 42 }, "action": "setup" }));
      i.response.ok();
      i
    })
    .start_mock_server(None, None);
  let service = PactBuilder::new("pact-rust-verifier", "orders-api")
    .interaction("get an order that exists", "", |mut i| {
      i.request.path("/orders/42");
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 42 }));
      i
    })
    .start_mock_server(None, None);
  let given = r#"{ "description": "get an order", "providerStates": [{ "name": "an order exists", "params": { "id": 42 } }],
    "request": { "method": "GET", "path": "/orders/42" },
    "response": { "status": 200, "headers": { "Content-Type": "application/json" }, "body": { "id": 42 } } }"#;
  let executor = HttpRequestProviderStateExecutor {
    state_change_url: Some(states.path("/states").to_string()),
    ..HttpRequestProviderStateExecutor::default()
  };

  let result = verify_provider_async(
    provider(service.url().port()),
    vec![PactSource::String(pact(given))],
    FilterInfo::None,
    vec![],
    &options(),
    None,
    &Arc::new(executor),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
  assert_eq!(result.interaction_results[0].provider_states, ["an order exists"]);
}

#[tokio::test]
async fn the_options_reach_the_provider() {
  let service = PactBuilder::new("pact-rust-verifier", "orders-api")
    .interaction("get an order with a key", "", |mut i| {
      i.request.path("/orders/42").header("X-Api-Key", "k-1");
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 42 }));
      i
    })
    .interaction("get a moved order", "", |mut i| {
      i.request.path("/orders/7");
      i.response.status(301).header("Location", "/orders/42");
      i
    })
    .start_mock_server(None, None);
  let moved = r#"{ "description": "get a moved order", "request": { "method": "GET", "path": "/orders/7" },
    "response": { "status": 301, "headers": { "Location": "/orders/42" } } }"#;

  let result = verify_provider_async(
    provider(service.url().port()),
    vec![PactSource::String(pact(&format!("{GET_ORDER}, {moved}")))],
    FilterInfo::None,
    vec![],
    &VerificationOptions {
      custom_headers: [("X-Api-Key".to_string(), "k-1".to_string())].into(),
      follow_redirects: false,
      request_timeout: 2000,
      ..options()
    },
    None,
    &no_states(),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
}

#[tokio::test]
async fn a_message_is_asked_of_the_provider() {
  let service = PactBuilder::new("pact-rust-verifier", "orders-api-messages")
    .interaction("ask for an order placed event", "", |mut i| {
      i.request
        .post()
        .path("/")
        .json_body(json_pattern!({ "description": "an order placed event" }));
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 42 }));
      i
    })
    .start_mock_server(None, None);
  let message = r#"{ "consumer": { "name": "web-app" }, "provider": { "name": "orders-api" },
    "messages": [{ "description": "an order placed event", "contents": { "id": 42 },
                   "metadata": { "contentType": "application/json" } }],
    "metadata": { "pactSpecification": { "version": "3.0.0" } } }"#;
  // A message the pact names no transport for is asked for at the HTTP base URL, as today.
  let result = verify_provider_async(
    provider(service.url().port()),
    vec![PactSource::String(message.to_string())],
    FilterInfo::None,
    vec![],
    &options(),
    None,
    &no_states(),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
}
