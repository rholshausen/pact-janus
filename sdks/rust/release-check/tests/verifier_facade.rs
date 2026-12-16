//! The Rust SDK's pact_verifier facade, depended on as a suite that moved to it does (ADR 0132): under
//! pact_verifier's name, from the same commit or tag as the SDK. A pact is verified against a provider,
//! here a pact_consumer mock server.

use std::sync::Arc;

use pact_consumer::prelude::*;
use pact_verifier::callback_executors::HttpRequestProviderStateExecutor;
use pact_verifier::*;

#[test]
fn a_pact_verifier_test_verifies_a_pact() {
  let contracts = std::env::temp_dir().join(format!("pact-janus-release-check-verifier-{}", std::process::id()));
  {
    let provider = PactBuilder::new("release-check-verifier", "release-check-orders")
      .interaction("get an order", "", |mut i| {
        i.request.path("/orders/42");
        i.response
          .ok()
          .content_type("application/json")
          .json_body(json_pattern!({ "id": 42 }));
        i
      })
      .with_output_dir(&contracts)
      .start_mock_server(None, None);
    let pact = r#"{ "consumer": { "name": "release-check-cli" }, "provider": { "name": "release-check-orders" },
      "interactions": [{ "description": "get an order", "request": { "method": "GET", "path": "/orders/42" },
        "response": { "status": 200, "body": { "id": 42 } } }],
      "metadata": { "pactSpecification": { "version": "3.0.0" } } }"#;
    let info = ProviderInfo {
      name: "release-check-orders".to_string(),
      host: "127.0.0.1".to_string(),
      transports: vec![ProviderTransport {
        port: provider.url().port(),
        ..ProviderTransport::default()
      }],
      ..ProviderInfo::default()
    };
    let verified = verify_provider(
      info,
      vec![PactSource::String(pact.to_string())],
      FilterInfo::None,
      vec![],
      &VerificationOptions::<NullRequestFilterExecutor>::default(),
      None,
      &Arc::new(HttpRequestProviderStateExecutor::default()),
      None,
    )
    .expect("the verification runs");
    assert!(verified);
  }
  let _ = std::fs::remove_dir_all(&contracts);
}
