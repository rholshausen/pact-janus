// pact_verifier's provider API against a Pact Broker: its pacts fetched by selectors and their results
// published, a selection of no pacts passing when asked, and a broker that refuses the request failing
// the run in its own words. The broker and the provider are pact_consumer mock servers, as in
// pact_verifier's own tests.

use std::sync::Arc;

use pact_consumer::prelude::*;
use pact_verifier::callback_executors::HttpRequestProviderStateExecutor;
use pact_verifier::*;

const PACT: &str = r#"{ "consumer": { "name": "web-app" }, "provider": { "name": "orders-api" },
  "interactions": [{ "_id": "i-1", "description": "get an order", "request": { "method": "GET", "path": "/orders/42" },
    "response": { "status": 200, "headers": { "Content-Type": "application/json" }, "body": { "id": 42 } } }],
  "metadata": { "pactSpecification": { "version": "3.0.0" } },
  "_links": { "pb:publish-verification-results": { "href": "/pacts/web-app/results" } } }"#;

/// The broker's index, as each test's broker answers it.
fn index(i: &mut pact_consumer::builders::InteractionBuilder) {
  i.request.path("/");
  i.response.header("Content-Type", "application/hal+json").json_body(json_pattern!({
    "_links": {
      "pb:provider-pacts-for-verification": {
        "href": like!("http://localhost/pacts/provider/{provider}/for-verification"),
        "templated": true
      }
    }
  }));
}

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

fn source(broker: &str, selectors: Vec<ConsumerVersionSelector>) -> PactSource {
  PactSource::BrokerWithDynamicConfiguration {
    provider_name: "orders-api".to_string(),
    broker_url: broker.to_string(),
    enable_pending: true,
    include_wip_pacts_since: None,
    provider_tags: vec![],
    provider_branch: Some("main".to_string()),
    selectors,
    auth: None,
    links: vec![],
  }
}

fn main_branch() -> Vec<ConsumerVersionSelector> {
  vec![ConsumerVersionSelector {
    main_branch: Some(true),
    ..ConsumerVersionSelector::default()
  }]
}

#[tokio::test]
async fn verifies_and_publishes_a_brokers_pacts() {
  let broker = PactBuilder::new("pact-rust-verifier", "pact-broker")
    .interaction("the index, to fetch", "", |mut i| {
      index(&mut i);
      i
    })
    .interaction("the pacts for orders-api from the main branch", "", |mut i| {
      i.request
        .post()
        .path("/pacts/provider/orders-api/for-verification")
        .json_body(json_pattern!({
          "consumerVersionSelectors": [{ "mainBranch": true }],
          "includePendingStatus": true,
          "providerVersionBranch": "main"
        }));
      i.response.header("Content-Type", "application/hal+json").json_body(json_pattern!({
        "_embedded": { "pacts": [{
          "shortDescription": "web-app",
          "_links": { "self": { "href": "/pacts/web-app", "name": "web-app" } },
          "verificationProperties": { "pending": false, "notices": [] }
        }] }
      }));
      i
    })
    .interaction("web-app's pact", "", |mut i| {
      i.request.path("/pacts/web-app");
      i.response.header("Content-Type", "application/json").body(PACT);
      i
    })
    .interaction("web-app's result", "", |mut i| {
      i.request.post().path("/pacts/web-app/results").json_body(json_pattern!({
        "providerApplicationVersion": "1.2.3",
        "success": true,
        "testResults": [{ "interactionId": "i-1", "success": true }],
        "verifiedBy": { "implementation": "Pact Janus" }
      }));
      i.response.status(201);
      i
    })
    .start_mock_server(None, None);
  let service = PactBuilder::new("pact-rust-verifier", "orders-api")
    .interaction("get an order from the broker's pact", "", |mut i| {
      i.request.path("/orders/42");
      i.response.ok().content_type("application/json").json_body(json_pattern!({ "id": 42 }));
      i
    })
    .start_mock_server(None, None);

  let result = verify_provider_async(
    provider(service.url().port()),
    vec![source(broker.url().as_str(), main_branch())],
    FilterInfo::None,
    vec![],
    &VerificationOptions::<NullRequestFilterExecutor>::default(),
    Some(&PublishOptions {
      provider_version: Some("1.2.3".to_string()),
      ..PublishOptions::default()
    }),
    &Arc::new(HttpRequestProviderStateExecutor::default()),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
  assert_eq!(result.interaction_results[0].interaction_id.as_deref(), Some("i-1"));
}

#[tokio::test]
async fn a_selection_of_no_pacts_passes_when_asked() {
  let broker = PactBuilder::new("pact-rust-verifier", "pact-broker")
    .interaction("the index, to find nothing", "", |mut i| {
      index(&mut i);
      i
    })
    .interaction("no pacts for orders-api", "", |mut i| {
      i.request.post().path("/pacts/provider/orders-api/for-verification");
      i.response
        .header("Content-Type", "application/hal+json")
        .json_body(json_pattern!({ "_embedded": { "pacts": [] } }));
      i
    })
    .start_mock_server(None, None);

  let result = verify_provider_async(
    provider(Some(1)),
    vec![source(broker.url().as_str(), main_branch())],
    FilterInfo::None,
    vec![],
    &VerificationOptions::<NullRequestFilterExecutor> {
      no_pacts_is_error: false,
      broker_request_retries: 0,
      ..VerificationOptions::default()
    },
    None,
    &Arc::new(HttpRequestProviderStateExecutor::default()),
    None,
  )
  .await
  .unwrap();

  assert!(result.result, "{:?}", result.errors);
  assert!(result.interaction_results.is_empty());
}

#[tokio::test]
async fn a_broker_that_refuses_fails_the_run_in_its_own_words() {
  let broker = PactBuilder::new("pact-rust-verifier", "pact-broker")
    .interaction("the index, to be refused", "", |mut i| {
      index(&mut i);
      i
    })
    .interaction("a selection the broker refuses", "", |mut i| {
      i.request.post().path("/pacts/provider/orders-api/for-verification");
      i.response
        .status(400)
        .header("Content-Type", "application/json")
        .json_body(json_pattern!({ "errors": { "consumerVersionSelectors.0": ["mainBranch must be true"] } }));
      i
    })
    .start_mock_server(None, None);
  let selectors = vec![ConsumerVersionSelector {
    main_branch: Some(false),
    ..ConsumerVersionSelector::default()
  }];

  let result = verify_provider_async(
    provider(Some(1)),
    vec![source(broker.url().as_str(), selectors)],
    FilterInfo::None,
    vec![],
    &VerificationOptions::<NullRequestFilterExecutor>::default(),
    None,
    &Arc::new(HttpRequestProviderStateExecutor::default()),
    None,
  )
  .await
  .unwrap();

  assert!(!result.result);
  let (failed, error) = &result.errors[0];
  assert_eq!(failed, "Failed to load pact");
  let error: serde_json::Value = error.into();
  let said = error["message"].as_str().unwrap();
  assert!(said.contains("consumerVersionSelectors.0: mainBranch must be true"), "{said}");
}
