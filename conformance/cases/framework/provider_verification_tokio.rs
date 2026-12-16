//! framework/provider-verifies-in-a-test, under `#[tokio::test]`: the provider is served on the test's
//! own runtime, which `verify_async` leaves free to answer while it awaits the run.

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

#[tokio::test]
async fn verifies_the_orders_api() -> Result<(), Error> {
  let orders = Orders::default();
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
  let url = format!("http://{}", listener.local_addr().expect("its address"));
  tokio::spawn(axum::serve(listener, orders_api(orders.clone())).into_future());

  let result = Verifier::new(url, Source::pacts(["pacts/web-app-orders-api.json"]))
    .state("an order exists", |params| {
      let id = params["id"].as_u64().expect("an order's id");
      orders.lock().unwrap().insert(id, json!({ "id": id, "status": "shipped" }));
    })
    .verify_async()
    .await?;
  assert_eq!(result.status, "verified");
  Ok(())
}
