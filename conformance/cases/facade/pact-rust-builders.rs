// pact_consumer's pact, interaction, request and response builders, as a suite written with
// pact_consumer uses them, its dependency renamed to the facade.

use pact_consumer::builders::InteractionBuilder;
use pact_consumer::prelude::*;
use pact_consumer::*;
use pact_models::generators::Generator;
use pact_models::pact::Pact;
use pact_models::sync_pact::RequestResponsePact;
use pact_models::{Consumer, Provider};
use serde_json::json;

/// A client that reads a 4xx answer as an answer, as a test's client does.
fn client() -> ureq::Agent {
  ureq::Agent::config_builder().http_status_as_error(false).build().into()
}

#[test]
fn sends_each_request() {
  let service = PactBuilder::new("rust-web-app", "orders-api")
    .interaction("get an order", "", |mut i| {
      i.given("an order exists");
      i.given_with_params("a customer exists", &json!({ "id": 7 }));
      i.request
        .get()
        .path(term!("^/orders/[0-9]+$", "/orders/7"))
        .query_param("view", "full")
        .query_param("page", term!("^[0-9]+$", "1"))
        .header("Accept", "application/json");
      i.response
        .ok()
        .content_type("application/json")
        .json_body(json_pattern!({ "id": 7, "status": "open" }));
      i
    })
    .interaction("create an order", "", |mut i| {
      i.request
        .post()
        .path("/orders")
        .json_utf8()
        .json_body(json_pattern!({ "item": "book" }));
      i.response
        .created()
        .header("Location", term!("^/orders/[0-9]+$", "/orders/8"));
      i
    })
    .interaction("replace a note", "", |mut i| {
      i.request.put().path("/notes/1").body2("hello", "text/plain");
      i.response.status(202).html().body("<p>ok</p>");
      i
    })
    .interaction("check a note", "", |mut i| {
      i.request.method("POST").path("/notes/check").body_matching2(term!("^[a-z]+$", "hello"), "text/plain");
      i.response.ok().body_matching(term!("^(yes|no)$", "yes"));
      i
    })
    .interaction("delete an order", "", |mut i| {
      i.request.delete().path("/orders/8");
      i.response.no_content();
      i
    })
    .start_mock_server(None, None);

  let client = client();
  let order = client
    .get(service.path("/orders/7?view=full&page=1").as_str())
    .header("Accept", "application/json")
    .call()
    .expect("get an order");
  assert_eq!(order.status(), 200);
  let body: serde_json::Value = serde_json::from_str(&order.into_body().read_to_string().unwrap()).unwrap();
  assert_eq!(body, json!({ "id": 7, "status": "open" }));

  let created = client
    .post(service.path("/orders").as_str())
    .header("Content-Type", "application/json; charset=utf-8")
    .send(r#"{"item":"book"}"#)
    .expect("create an order");
  assert_eq!(created.status(), 201);
  assert_eq!(created.headers()["location"], "/orders/8");

  let note = client
    .put(service.path("/notes/1").as_str())
    .header("Content-Type", "text/plain")
    .send("hello")
    .expect("replace a note");
  assert_eq!(note.status(), 202);
  assert_eq!(note.into_body().read_to_string().unwrap(), "<p>ok</p>");

  let checked = client
    .post(service.path("/notes/check").as_str())
    .header("Content-Type", "text/plain")
    .send("hello")
    .expect("check a note");
  assert_eq!(checked.into_body().read_to_string().unwrap(), "yes");

  let deleted = client.delete(service.path("/orders/8").as_str()).call().expect("delete an order");
  assert_eq!(deleted.status(), 204);
}

#[test]
fn fills_values_from_provider_state() {
  let service = PactBuilder::new_v4("rust-web-app", "accounts-api")
    .interaction("get an account", "", |mut i| {
      i.given_with_params("an account exists", &json!({ "id": "42" }));
      i.request
        .path_from_provider_state("/accounts/${id}", "/accounts/42")
        .header_from_provider_state("X-Account", "${id}", "42");
      i.response
        .ok()
        .content_type("application/json")
        .json_body(json_pattern!({ "id": "42", "token": "abc" }))
        .body_generator("$.token", Generator::Uuid(None));
      i
    })
    .interaction("get a missing account", "", |mut i| {
      i.request.path("/accounts/0");
      i.response.not_found();
      i
    })
    .interaction("get a forbidden account", "", |mut i| {
      i.request.path("/accounts/1");
      i.response.forbidden();
      i
    })
    .interaction("get an account unauthorised", "", |mut i| {
      i.request.path("/accounts/2");
      i.response.unauthorized();
      i
    })
    .start_mock_server(None, None);

  let client = client();
  let account = client
    .get(service.path("/accounts/42").as_str())
    .header("X-Account", "42")
    .call()
    .expect("get an account");
  assert_eq!(account.status(), 200);
  let body: serde_json::Value = serde_json::from_str(&account.into_body().read_to_string().unwrap()).unwrap();
  assert_eq!(body["id"], "42");
  // The mock fills the token fresh, as a generator says.
  assert_ne!(body["token"], "abc");
  for (path, status) in [("/accounts/0", 404), ("/accounts/1", 403), ("/accounts/2", 401)] {
    let answer = client.get(service.path(path).as_str()).call().expect("an account");
    assert_eq!(answer.status(), status);
  }
}

#[test]
fn builds_the_pact() {
  let mut builder = PactBuilder::new("rust-web-app", "catalogue-api");
  builder.interaction("list the catalogue", "", |mut i| {
    i.request.path("/catalogue");
    i.response.ok().content_type("text/plain").body("books");
    i
  });
  // An interaction built on its own, pushed onto the pact.
  let mut check = InteractionBuilder::new("check the catalogue", "");
  check.request.path("/catalogue/check");
  check.response.no_content();
  builder.push_interaction(&check.build());
  let pact = builder.build();
  assert_eq!(pact.consumer().name, "rust-web-app");
  assert_eq!(pact.interactions().len(), 2);

  // A pact built elsewhere, or read from a file, starts a mock server of its own.
  let pact = RequestResponsePact {
    interactions: pact.interactions().iter().map(|i| i.as_request_response().unwrap()).collect(),
    consumer: Consumer { name: "rust-web-app".to_string() },
    provider: Provider { name: "catalogue-api".to_string() },
    ..RequestResponsePact::default()
  };
  let service = pact.start_mock_server(None, None);
  let catalogue = client().get(service.path("/catalogue").as_str()).call().expect("the catalogue");
  assert_eq!(catalogue.into_body().read_to_string().unwrap(), "books");
  let checked = client().get(service.path("/catalogue/check").as_str()).call().expect("the check");
  assert_eq!(checked.status(), 204);
}
