//! A Rust SDK release, depended on and used as a user would (staged plan S6.1a5, ADR 0128): a consumer
//! test records a contract against the engine's mock, and a provider test verifies that contract against
//! a provider it serves. Nothing names an engine, so the SDK fetches the one it was released with.
//! release-sdk.yml runs this outside the repository, with an empty `JANUS_ENGINE_CACHE`, before anything
//! is published, and again against the published tag.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Mutex;

use pact_janus::shapes::*;
use pact_janus::{Config, Error, Janus, Param, Source, Verifier, template};
use serde_json::{Value, json};

#[test]
fn a_consumer_test_records_a_contract_and_a_provider_test_verifies_it() -> Result<(), Error> {
  assert_eq!(
    std::env::var("JANUS_ENGINE").unwrap_or_default(),
    "",
    "nothing names an engine"
  );
  let contracts = std::env::temp_dir().join(format!("pact-janus-release-check-{}", std::process::id()));

  let janus = Janus::with_config(
    "release-check-web",
    "release-check-orders",
    Config::default().contract_dir(&contracts),
  );
  let get_order = janus
    .interaction("get an order")
    .given_with("an order exists", [("id", Param::from(42))])
    .request(|r| r.method("GET").path("/orders/42"))
    .response(|r| {
      r.status(200)
        .body(template!({ "id": integer(42), "status": string("SHIPPED") }))
    });
  janus.execute(&get_order, |mock, _| -> Result<(), Box<dyn std::error::Error>> {
    let body = ureq::get(format!("{}/orders/42", mock.url()))
      .call()?
      .body_mut()
      .read_to_string()?;
    let order: Value = serde_json::from_str(&body)?;
    assert!(order["id"].is_i64());
    Ok(())
  })?;
  let contract = janus.finalise()?.contract_file.expect("a contract was written");

  let provider = TcpListener::bind("127.0.0.1:0").expect("a port");
  let url = format!("http://{}", provider.local_addr().expect("its address"));
  std::thread::spawn(move || {
    for stream in provider.incoming().flatten() {
      let mut reader = BufReader::new(&stream);
      let mut request = String::new();
      let _ = reader.read_line(&mut request);
      let body = r#"{"id":42,"status":"PENDING"}"#;
      let answer = match request.starts_with("GET /orders/42 ") {
        true => format!(
          "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
          body.len()
        ),
        false => "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string(),
      };
      let _ = (&stream).write_all(answer.as_bytes());
    }
  });
  let states = Mutex::new(Vec::new());
  let result = Verifier::new(url, Source::pacts([contract]))
    .state("an order exists", |params| {
      states.lock().unwrap().push(Value::Object(params))
    })
    .verify()?;
  assert_eq!(result.status, "verified");
  assert_eq!(*states.lock().unwrap(), [json!({ "id": 42 })]);

  // The engine it ran is the one the release pins, fetched into the cache it was given.
  if let Some(cache) = std::env::var_os("JANUS_ENGINE_CACHE") {
    let versions: Vec<_> = std::fs::read_dir(&cache).expect("the cache").flatten().collect();
    assert_eq!(versions.len(), 1, "one engine version in the cache");
    let engines = std::fs::read_dir(versions[0].path())
      .expect("its version's directory")
      .flatten()
      .filter(|e| e.file_name().to_string_lossy().starts_with("janus-engine-"))
      .count();
    assert_eq!(engines, 1, "one engine in the cache");
  }
  Ok(())
}
