//! framework/consumer-suite, under `#[tokio::test]`: the file's tests share one `Janus` in a `static`,
//! `execute_async` in each test, and `finalise_at_exit` finalises it after the last of them.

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
async fn gets_an_order() -> Result<(), Error> {
  JANUS
    .execute_async(&get_order(), async |mock, _| -> Result<(), reqwest::Error> {
      let order: Value = reqwest::get(format!("{}/orders/42", mock.url())).await?.json().await?;
      assert_eq!(order["id"], 42);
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
