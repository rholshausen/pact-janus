//! The Rust SDK's pact_consumer facade, depended on as a suite that moved to it does (ADR 0129): under
//! pact_consumer's name, from the same commit or tag as the SDK. A consumer test written with
//! pact_consumer's builders records a contract where pact_consumer wrote its pact.

use pact_consumer::prelude::*;
use pact_consumer::*;

#[test]
fn a_pact_consumer_test_records_a_contract() {
  let contracts = std::env::temp_dir().join(format!("pact-janus-release-check-facade-{}", std::process::id()));
  {
    let service = PactBuilder::new("release-check-cli", "release-check-orders")
      .interaction("get an order", "", |mut i| {
        i.given("an order exists");
        i.request.path("/orders/42");
        i.response
          .ok()
          .content_type("application/json")
          .json_body(json_pattern!({ "id": like!(42) }));
        i
      })
      .with_output_dir(&contracts)
      .start_mock_server(None, None);
    let body = ureq::get(service.path("/orders/42").as_str())
      .call()
      .expect("the mock answers")
      .body_mut()
      .read_to_string()
      .expect("a body");
    assert_eq!(body, r#"{"id":42}"#);
  }
  let contract = contracts.join("release-check-cli-release-check-orders.janus.json");
  let text = std::fs::read_to_string(&contract).expect("the contract is written as the mock server is dropped");
  let contract: serde_json::Value = serde_json::from_str(&text).expect("JSON");
  assert_eq!(contract["interactions"][0]["description"], "get an order");
  let _ = std::fs::remove_dir_all(&contracts);
}
