//! The provider side as an async test writes it (ADR 0126): `verify_async` leaves the test's runtime
//! free, so a provider served on it keeps answering, and each async handler is awaited on the test's
//! task, where that runtime's timers and sockets work. And `verify`, for a test with no runtime.
//! Against the engine `JANUS_ENGINE` names, the pinned release when `JANUS_ENGINE_RELEASE` is set, else
//! this tree's, built once.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pact_janus::engine::SubprocessOptions;
use pact_janus::shapes::path_template_alone;
use pact_janus::{Error, Observation, ProducedMessage, ShapeRecorder, Source, Verifier};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const PACT: &str = r#"{
  "consumer": { "name": "web-app" },
  "provider": { "name": "orders-api" },
  "interactions": [
    {
      "description": "get an order",
      "providerStates": [{ "name": "an order exists", "params": { "id": 42 } }],
      "request": { "method": "GET", "path": "/orders/42" },
      "response": { "status": 200, "headers": { "Content-Type": "application/json" }, "body": { "id": 42 } }
    }
  ],
  "metadata": { "pactSpecification": { "version": "3.0.0" } }
}"#;

const MESSAGES: &str = r#"{
  "consumer": { "name": "web-app" },
  "provider": { "name": "orders-api" },
  "messages": [
    { "description": "an order placed event", "contents": { "id": 7 }, "metadata": { "contentType": "application/json" } }
  ],
  "metadata": { "pactSpecification": { "version": "3.0.0" } }
}"#;

fn engine() -> SubprocessOptions {
  static ENGINE: OnceLock<PathBuf> = OnceLock::new();
  let command = ENGINE.get_or_init(|| {
    if let Some(named) = std::env::var_os("JANUS_ENGINE").filter(|n| !n.is_empty()) {
      return PathBuf::from(named);
    }
    // The release this SDK pins, fetched and checked against its digest, as a release's suite runs (ADR 0060).
    if std::env::var_os("JANUS_ENGINE_RELEASE").is_some_and(|r| !r.is_empty()) {
      let pin = pact_janus::engine::release::PIN;
      return pact_janus::engine::release::resolve_engine(&pin, &Default::default())
        .unwrap_or_else(|e| panic!("the pinned janus-engine {}: {e}", pin.version));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = std::process::Command::new(cargo)
      .args(["build", "-p", "pact_janus_cli", "--bin", "janus-engine"])
      .current_dir(&root)
      .status()
      .expect("cargo build of janus-engine");
    assert!(status.success(), "building janus-engine failed: {status}");
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    target
      .join("debug")
      .join(format!("janus-engine{}", std::env::consts::EXE_SUFFIX))
  });
  SubprocessOptions {
    command: Some(command.clone()),
    env: Vec::new(),
  }
}

/// A pact file of the calling test's own: tests run at once, and one truncating a file another's engine is
/// reading fails it.
fn pact(text: &str) -> Source {
  static WRITTEN: AtomicUsize = AtomicUsize::new(0);
  let file = std::env::temp_dir().join(format!(
    "janus-provider-{}-{}.json",
    std::process::id(),
    WRITTEN.fetch_add(1, Ordering::Relaxed)
  ));
  std::fs::write(&file, text).expect("the pact");
  Source::pacts([file])
}

/// The order service, on the test's own runtime: it answers once the state handler has stocked it.
async fn serve(stock: std::rc::Rc<RefCell<Option<u64>>>) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
    .await
    .expect("a port");
  let url = format!("http://{}", listener.local_addr().expect("an address"));
  tokio::task::spawn_local(async move {
    loop {
      let Ok((mut stream, _)) = listener.accept().await else {
        return;
      };
      let mut request = [0u8; 4096];
      let _ = stream.read(&mut request).await;
      let response = match *stock.borrow() {
        Some(id) => {
          let body = json!({ "id": id }).to_string();
          format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
          )
        }
        None => "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string(),
      };
      let _ = stream.write_all(response.as_bytes()).await;
    }
  });
  url
}

#[tokio::test]
async fn verify_async_awaits_its_handlers_on_the_tests_runtime() {
  tokio::task::LocalSet::new()
    .run_until(async {
      // Not `Send`: a handler runs on the test's task, never on another thread.
      let stock = std::rc::Rc::new(RefCell::new(None));
      let url = serve(stock.clone()).await;
      let result = Verifier::new(url, pact(PACT))
        .subprocess(engine())
        .state_async("an order exists", |params: Map<String, Value>| {
          let stock = stock.clone();
          async move {
            // A timer, which only a task on a runtime can wait on.
            tokio::time::sleep(Duration::from_millis(10)).await;
            *stock.borrow_mut() = params["id"].as_u64();
            json!({ "stocked": true })
          }
        })
        .verify_async()
        .await
        .expect("the provider verified");
      assert_eq!(result.status, "verified");
      assert_eq!(*stock.borrow(), Some(42));
    })
    .await;
}

#[tokio::test]
async fn an_async_producer_is_awaited_and_its_panic_fails_its_interaction() {
  let produced = Verifier::new("http://127.0.0.1:1", pact(MESSAGES))
    .subprocess(engine())
    .message_async("an order placed event", |_| async {
      tokio::task::yield_now().await;
      ProducedMessage::json(json!({ "id": 7 })).content_type("application/json")
    })
    .verify_async()
    .await;
  assert_eq!(produced.expect("the message verified").status, "verified");

  let panicked = Verifier::new("http://127.0.0.1:1", pact(MESSAGES))
    .subprocess(engine())
    .message_async("an order placed event", |_| async {
      tokio::task::yield_now().await;
      if true {
        panic!("the queue is gone");
      }
      ProducedMessage::text("unreachable")
    })
    .verify_async()
    .await;
  let Err(Error::VerificationFailed(failed)) = panicked else {
    panic!("the run passed, or failed otherwise: {panicked:?}");
  };
  assert_eq!(failed.failures.len(), 1, "{failed}");
}

#[test]
fn verify_blocks_and_calls_a_handler_on_the_tests_thread() {
  let test = std::thread::current().id();
  let called_on = RefCell::new(None);
  let failed = Verifier::new("http://127.0.0.1:1", pact(PACT))
    .subprocess(engine())
    .state("an order exists", |_| {
      *called_on.borrow_mut() = Some(std::thread::current().id());
      Err::<(), _>("the database is down")
    })
    .verify();
  assert!(matches!(failed, Err(Error::VerificationFailed(_))), "{failed:?}");
  assert_eq!(*called_on.borrow(), Some(test));
}

#[test]
fn a_recorders_source_is_the_running_test() {
  let dir = std::env::temp_dir().join(format!("janus-recorder-{}", std::process::id()));
  let recorder = ShapeRecorder::new("orders-api")
    .shape_dir(&dir)
    .evidence_dir(&dir)
    .subprocess(engine());
  let answer = http::Response::builder()
    .status(200)
    .header("Content-Type", "application/json")
    .body(br#"{"id":1}"#.to_vec())
    .expect("a response");
  let observed = recorder
    .observe(
      |r| r.method("GET").path(path_template_alone("/orders/{id}")),
      answer,
      Observation::new().request("GET", "/orders/1"),
    )
    .expect("observed");
  assert_eq!(observed.observations.get(), 1);
  let written = recorder.finish().expect("finished").expect("a shape written");
  assert_eq!(written, dir.join("orders-api.provider-shape.json"));
  let evidence = std::fs::read_to_string(dir.join("orders-api.json")).expect("the evidence");
  assert!(
    evidence.contains("provider::a_recorders_source_is_the_running_test"),
    "{evidence}"
  );
  let _ = std::fs::remove_dir_all(&dir);
}
