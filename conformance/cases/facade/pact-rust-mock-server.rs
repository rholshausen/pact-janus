// pact_consumer's mock server: started from a builder, sync or async, at an address it is given,
// checked as it is dropped, as a suite written with pact_consumer uses it.

use pact_consumer::mock_server::StartMockServerAsync;
use pact_consumer::prelude::*;

#[tokio::test]
async fn serves_every_interaction() {
  let mut builder = PactBuilderAsync::new_v4("rust-web-app", "stock-api");
  builder
    .interaction("count the stock", "", |mut i| async move {
      i.request.path("/stock");
      i.response.ok().content_type("text/plain").body("12");
      i
    })
    .await;
  builder
    .interaction("count one item's stock", "", |mut i| async move {
      i.request.path("/stock/book");
      i.response.ok().content_type("text/plain").body("3");
      i
    })
    .await;
  let service = builder.start_mock_server_async(None, None).await;

  // Each interaction as often as the test calls it, and a request to the one it matches.
  for _ in 0..2 {
    assert_eq!(ureq::get(service.path("/stock").as_str()).call().unwrap().into_body().read_to_string().unwrap(), "12");
  }
  let one = ureq::get(format!("{}stock/book", service.url()).as_str()).call().unwrap();
  assert_eq!(one.into_body().read_to_string().unwrap(), "3");
}

#[test]
fn listens_on_the_address_it_is_given() {
  let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
  let config = MockServerConfig {
    address: format!("127.0.0.1:{port}"),
    ..MockServerConfig::default()
  };
  let service = PactBuilder::new("rust-web-app", "stock-api")
    .interaction("count the stock", "", |mut i| {
      i.request.path("/stock");
      i.response.ok().content_type("text/plain").body("12");
      i
    })
    .start_mock_server(None, Some(config));
  assert_eq!(service.url().port(), Some(port));
  ureq::get(service.path("/stock").as_str()).call().unwrap();
}

#[test]
fn a_request_that_does_not_match_fails() {
  let service = PactBuilder::new("rust-web-app", "billing-api")
    .interaction("get an invoice", "", |mut i| {
      i.request.path("/invoices/1");
      i.response.ok();
      i
    })
    .start_mock_server(None, None);
  let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
  let _ = agent.get(service.path("/invoices/2").as_str()).call();
}

#[test]
fn a_test_that_panics_fails() {
  let service = PactBuilder::new("rust-web-app", "billing-api")
    .interaction("get an invoice", "", |mut i| {
      i.request.path("/invoices/1");
      i.response.ok();
      i
    })
    .start_mock_server(None, None);
  ureq::get(service.path("/invoices/1").as_str()).call().unwrap();
  panic!("the client read the invoice wrongly");
}

#[test]
fn an_interaction_never_called_fails() {
  let _service = PactBuilder::new("rust-web-app", "billing-api")
    .interaction("list the invoices", "", |mut i| {
      i.request.path("/invoices");
      i.response.ok();
      i
    })
    .start_mock_server(None, None);
}
