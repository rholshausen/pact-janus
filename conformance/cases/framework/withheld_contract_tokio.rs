//! framework/withheld-contract-fails-the-suite, under `#[tokio::test]`: one test's client fails on the
//! variant without `shippedAt`, so that test fails and the other passes, and the `Janus` the file's
//! tests share fails the run after the last of them with the contract the engine withheld.

use std::sync::LazyLock;

use pact_janus::shapes::*;
use pact_janus::{Error, Interaction, Janus, template};
use serde_json::Value;

static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());

fn get_order() -> Interaction {
  JANUS
    .interaction("get an order")
    .request(|r| r.method("GET").path("/orders/42"))
    .response(|r| r.status(200).body(template!({ "id": integer(42), "shippedAt": optional(string("2026-07-30")) })))
}

fn delete_order() -> Interaction {
  JANUS
    .interaction("delete an order")
    .request(|r| r.method("DELETE").path("/orders/42"))
    .response(|r| r.status(204))
}

#[tokio::test]
async fn reads_when_an_order_shipped() -> Result<(), Error> {
  JANUS
    .execute_async(&get_order(), async |mock, _| -> Result<(), reqwest::Error> {
      let order: Value = reqwest::get(format!("{}/orders/42", mock.url())).await?.json().await?;
      assert_eq!(&order["shippedAt"].as_str().expect("shippedAt is missing")[..4], "2026");
      Ok(())
    })
    .await
}

#[tokio::test]
async fn deletes_an_order() -> Result<(), Error> {
  JANUS
    .execute_async(&delete_order(), async |mock, _| -> Result<(), reqwest::Error> {
      let response = reqwest::Client::new().delete(format!("{}/orders/42", mock.url())).send().await?;
      assert_eq!(response.status(), 204);
      Ok(())
    })
    .await
}
