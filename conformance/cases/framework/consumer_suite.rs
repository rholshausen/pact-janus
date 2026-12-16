//! framework/consumer-suite, under libtest's `#[test]`: the file's tests share one `Janus` in a
//! `static`, `execute` in each test, and `finalise_at_exit` finalises it after the last of them.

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
fn gets_an_order() -> Result<(), Error> {
  JANUS.execute(&get_order(), |mock, _| -> Result<(), Box<dyn std::error::Error>> {
    let body = ureq::get(format!("{}/orders/42", mock.url())).call()?.body_mut().read_to_string()?;
    let order: Value = serde_json::from_str(&body)?;
    assert_eq!(order["id"], 42);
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
