//! framework/provider-verifies-in-a-test, under libtest's `#[test]`: the provider is served on a
//! runtime of the test's own, and the test verifies it, its state handler called on the test's thread.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use pact_janus::{Error, Source, Verifier};
use serde_json::{Value, json};

type Orders = Arc<Mutex<HashMap<u64, Value>>>;

fn orders_api(orders: Orders) -> Router {
  let order = async |State(orders): State<Orders>, Path(id): Path<u64>| match orders.lock().unwrap().get(&id) {
    Some(order) => Ok(Json(order.clone())),
    None => Err(StatusCode::NOT_FOUND),
  };
  Router::new().route("/orders/{id}", get(order)).with_state(orders)
}

#[test]
fn verifies_the_orders_api() -> Result<(), Error> {
  let orders = Orders::default();
  let runtime = tokio::runtime::Runtime::new().expect("a runtime");
  let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).expect("a port");
  let url = format!("http://{}", listener.local_addr().expect("its address"));
  runtime.spawn(axum::serve(listener, orders_api(orders.clone())).into_future());

  let result = Verifier::new(url, Source::pacts(["pacts/web-app-orders-api.json"]))
    .state("an order exists", |params| {
      let id = params["id"].as_u64().expect("an order's id");
      orders.lock().unwrap().insert(id, json!({ "id": id, "status": "shipped" }));
    })
    .verify()?;
  assert_eq!(result.status, "verified");
  Ok(())
}
