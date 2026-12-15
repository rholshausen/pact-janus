// live/exchange-events-logged, in Rust: the client asks for the wrong order, and the line the SDK
// logs to `tracing` says so while the test runs.
use pact_janus::Janus;

#[test]
fn a_rejected_request_is_logged() -> Result<(), pact_janus::Error> {
  tracing_subscriber::fmt().with_writer(std::io::stderr).init();
  let janus = Janus::new("web-app", "orders-api");
  let get_order = janus
    .interaction("get an order")
    .request(|r| r.method("GET").path("/orders/42"))
    .response(|r| r.status(200));
  let executed = janus.execute(&get_order, |mock, _| {
    let _ = ureq::get(format!("{}/orders/7", mock.url())).call();
  });
  let _ = janus.finalise();
  executed
}
