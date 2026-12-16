//! framework/withheld-contract-fails-the-suite, under libtest's `#[test]`: one test's client fails on
//! the variant without `shippedAt`, so that test fails and the other passes, and the `Janus` the file's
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

#[test]
fn reads_when_an_order_shipped() -> Result<(), Error> {
  JANUS.execute(&get_order(), |mock, _| -> Result<(), Box<dyn std::error::Error>> {
    let body = ureq::get(format!("{}/orders/42", mock.url())).call()?.body_mut().read_to_string()?;
    let order: Value = serde_json::from_str(&body)?;
    assert_eq!(&order["shippedAt"].as_str().expect("shippedAt is missing")[..4], "2026");
    Ok(())
  })
}

#[test]
fn deletes_an_order() -> Result<(), Error> {
  JANUS.execute(&delete_order(), |mock, _| -> Result<(), ureq::Error> {
    let response = ureq::delete(format!("{}/orders/42", mock.url())).call()?;
    assert_eq!(response.status(), 204);
    Ok(())
  })
}
