//! Plan task 4.2: the built-in HTTP transport component, mock (serve-role) side
//! (component-interfaces spec §5) — proven with a real socket: a hand-rolled HTTP/1.1 client
//! (no second HTTP dependency just for tests) drives requests at a server this component starts
//! through the transport interface, exactly as the worked example in
//! `Documentation/specs/component-interfaces/examples/http-transport-both-bindings.md` describes.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_component_http::HttpTransport;
use pact_janus_kernel::component::{
  Dispose, Parts, PollInbound, Reply, SlotValue, Start, Stop, TransportComponent,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

fn start_serve(transport: &HttpTransport, instance: &str) -> (String, u16) {
  let result = transport
    .start(Start {
      instance: instance.to_string(),
      kind: "http".to_string(),
      role: "serve".to_string(),
      exchanges: Vec::new(),
      options: Some(json!({ "host": "127.0.0.1", "port": 0 })),
    })
    .expect("a fresh, OS-assigned port always binds");
  let endpoint = result.endpoint;
  (
    endpoint["host"].as_str().unwrap().to_string(),
    endpoint["port"].as_u64().unwrap() as u16,
  )
}

/// A minimal, blocking HTTP/1.1 client: exactly enough to drive the tests below without a second
/// HTTP dependency. Reads headers line by line, then exactly `Content-Length` body bytes.
struct RawResponse {
  status: u16,
  headers: BTreeMap<String, String>,
  body: Vec<u8>,
}

fn raw_http_request(
  host: &str,
  port: u16,
  method: &str,
  path: &str,
  headers: &[(&str, &str)],
  body: &[u8],
) -> RawResponse {
  let mut stream = TcpStream::connect((host, port)).expect("mock server is listening");
  let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\n");
  for (name, value) in headers {
    request.push_str(&format!("{name}: {value}\r\n"));
  }
  request.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
  stream.write_all(request.as_bytes()).unwrap();
  stream.write_all(body).unwrap();
  stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();

  let mut reader = BufReader::new(stream);
  let mut status_line = String::new();
  reader.read_line(&mut status_line).expect("a status line");
  let status: u16 = status_line
    .split_whitespace()
    .nth(1)
    .and_then(|code| code.parse().ok())
    .expect("a numeric status code");

  let mut headers = BTreeMap::new();
  loop {
    let mut line = String::new();
    reader
      .read_line(&mut line)
      .expect("a header line or the blank line ending headers");
    let line = line.trim_end();
    if line.is_empty() {
      break;
    }
    if let Some((name, value)) = line.split_once(':') {
      headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
    }
  }

  let content_length: usize = headers
    .get("content-length")
    .and_then(|v| v.parse().ok())
    .unwrap_or(0);
  let mut body = vec![0u8; content_length];
  if content_length > 0 {
    reader
      .read_exact(&mut body)
      .expect("exactly content-length body bytes");
  }
  RawResponse {
    status,
    headers,
    body,
  }
}

fn response_parts(status: u16, content_type: &str, body: &[u8]) -> Parts {
  let mut response_part = pact_janus_kernel::component::Part::new();
  response_part.insert(
    "status".to_string(),
    SlotValue {
      content: json!(status),
      encoded: None,
      content_type: None,
    },
  );
  response_part.insert(
    "headers".to_string(),
    SlotValue {
      content: json!({ "content-type": [content_type] }),
      encoded: None,
      content_type: None,
    },
  );
  response_part.insert(
    "body".to_string(),
    SlotValue {
      content: Value::String(BASE64.encode(body)),
      encoded: Some("base64".to_string()),
      content_type: Some(content_type.to_string()),
    },
  );
  let mut parts = Parts::new();
  parts.insert("response".to_string(), response_part);
  parts
}

#[test]
fn serves_a_request_and_replies() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-1");

  let client = std::thread::spawn(move || {
    raw_http_request(
      &host,
      port,
      "POST",
      "/orders",
      &[("Content-Type", "application/json")],
      br#"{"id":"o-1"}"#,
    )
  });

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-1".to_string(),
      timeout_ms: 2000,
    })
    .expect("no transport error")
    .inbound
    .expect("the client's request arrived within the timeout");
  assert!(polled.expects_reply);

  let request = &polled.parts["request"];
  assert_eq!(request["method"].content, json!("POST"));
  assert_eq!(request["path"].content, json!("/orders"));
  assert_eq!(
    request["headers"].content["content-type"],
    json!(["application/json"]),
    "headers.content: {}",
    request["headers"].content
  );
  let body = &request["body"];
  assert_eq!(body.encoded.as_deref(), Some("base64"));
  assert_eq!(body.content_type.as_deref(), Some("application/json"));
  assert_eq!(
    BASE64.decode(body.content.as_str().unwrap()).unwrap(),
    br#"{"id":"o-1"}"#
  );

  transport
    .reply(Reply {
      instance: "t-1".to_string(),
      event: polled.event,
      parts: response_parts(201, "application/json", br#"{"id":"o-1","status":"new"}"#),
    })
    .expect("the arrival is still pending a reply");

  let response = client.join().unwrap();
  assert_eq!(response.status, 201);
  assert_eq!(
    response.headers.get("content-type").map(String::as_str),
    Some("application/json")
  );
  assert_eq!(response.body, br#"{"id":"o-1","status":"new"}"#);

  transport
    .stop(Stop {
      instance: "t-1".to_string(),
    })
    .unwrap();
}

#[test]
fn query_and_repeated_headers_are_grouped() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-2");

  let client = std::thread::spawn(move || {
    raw_http_request(
      &host,
      port,
      "GET",
      "/orders?status=new&status=open&customerId=a%20b%26c",
      &[],
      b"",
    )
  });

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-2".to_string(),
      timeout_ms: 2000,
    })
    .unwrap()
    .inbound
    .unwrap();
  let request = &polled.parts["request"];
  assert_eq!(request["path"].content, json!("/orders"));
  // Names keep their case (query parameters are case-sensitive, unlike headers); values arrive
  // decoded, as a pact records them.
  assert_eq!(
    request["query"].content,
    json!({ "customerId": ["a b&c"], "status": ["new", "open"] })
  );

  transport
    .reply(Reply {
      instance: "t-2".to_string(),
      event: polled.event,
      parts: response_parts(200, "application/json", b"{}"),
    })
    .unwrap();
  client.join().unwrap();
  transport
    .stop(Stop {
      instance: "t-2".to_string(),
    })
    .unwrap();
}

#[test]
fn dispose_without_a_reply_still_completes_the_connection() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-3");

  let client = std::thread::spawn(move || raw_http_request(&host, port, "GET", "/health", &[], b""));

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-3".to_string(),
      timeout_ms: 2000,
    })
    .unwrap()
    .inbound
    .unwrap();

  transport
    .dispose(Dispose {
      instance: "t-3".to_string(),
      event: polled.event,
      disposition: "release".to_string(),
      details: None,
    })
    .unwrap();

  // The point of the test: the client does not hang waiting for a reply that will never come.
  let response = client.join().unwrap();
  assert_eq!(response.status, 500);

  transport
    .stop(Stop {
      instance: "t-3".to_string(),
    })
    .unwrap();
}

/// A request the engine rejected because it did not match is answered with a 500 naming every
/// mismatch: how HTTP says "no" (kernel-boundary review finding 9), decided here, not in the kernel.
#[test]
fn a_rejected_arrival_is_answered_with_a_500_naming_its_mismatches() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-9");

  let client = std::thread::spawn(move || raw_http_request(&host, port, "GET", "/orders", &[], b""));
  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-9".to_string(),
      timeout_ms: 2000,
    })
    .unwrap()
    .inbound
    .unwrap();

  let mismatches = json!([{ "path": "$.request.path", "message": "Expected '/orders' to equal '/order'" }]);
  transport
    .dispose(Dispose {
      instance: "t-9".to_string(),
      event: polled.event,
      disposition: "reject".to_string(),
      details: Some(json!({ "mismatches": mismatches })),
    })
    .unwrap();

  let response = client.join().unwrap();
  assert_eq!(response.status, 500);
  assert_eq!(
    serde_json::from_slice::<serde_json::Value>(&response.body).unwrap(),
    mismatches
  );
  transport
    .stop(Stop {
      instance: "t-9".to_string(),
    })
    .unwrap();
}

#[test]
fn poll_inbound_times_out_with_no_arrival() {
  let transport = HttpTransport::new();
  let (_, _) = start_serve(&transport, "t-4");
  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-4".to_string(),
      timeout_ms: 50,
    })
    .unwrap();
  assert!(polled.inbound.is_none());
  transport
    .stop(Stop {
      instance: "t-4".to_string(),
    })
    .unwrap();
}

/// Phase-9 finding 27: a poll waited with the lock over every instance held, so `stop` — and the
/// `consumer-session/finalise` behind it — sat out the rest of the poll's timeout. Now the waiter
/// lets go of the lock, `stop` wakes it, and neither waits.
#[test]
fn stop_does_not_wait_for_a_poll_in_progress() {
  let transport = std::sync::Arc::new(HttpTransport::new());
  start_serve(&transport, "t-5");
  start_serve(&transport, "t-6");

  let poller = {
    let transport = transport.clone();
    std::thread::spawn(move || {
      let started = std::time::Instant::now();
      let polled = transport.poll_inbound(PollInbound {
        instance: "t-5".to_string(),
        timeout_ms: 5_000,
      });
      (polled, started.elapsed())
    })
  };
  std::thread::sleep(Duration::from_millis(50));

  let started = std::time::Instant::now();
  transport
    .stop(Stop {
      instance: "t-6".to_string(),
    })
    .unwrap();
  transport
    .stop(Stop {
      instance: "t-5".to_string(),
    })
    .unwrap();
  assert!(
    started.elapsed() < Duration::from_millis(500),
    "stop waited {:?} behind another instance's poll",
    started.elapsed()
  );

  let (polled, waited) = poller.join().unwrap();
  assert!(polled.unwrap().inbound.is_none());
  assert!(
    waited < Duration::from_millis(2_000),
    "the poll was not woken: {waited:?}"
  );
}

// The drive role's own tests live in `http_drive.rs` (plan task 5.1). What this file used to
// assert here — that `start`/`send` answer `operation-unsupported` for it — has been replaced by
// the role-confusion cases there: a *served* instance still refuses `send` by name, which is the
// part of that assertion that was about the interface rather than about the task order.

/// A client offering an upgrade (`curl --http2`, the JDK's default HttpClient) sends no body and no
/// Content-Length, and waits for an answer. The mock must read nothing more, and answer HTTP/1.1.
#[test]
fn an_upgrade_offer_is_answered_over_http_1_1_without_waiting_for_the_client_to_hang_up() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-upgrade");

  let client = std::thread::spawn(move || {
    let mut stream = TcpStream::connect((host.as_str(), port)).expect("mock server is listening");
    let request = format!(
      "GET /orders/1 HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: h2c\r\nHTTP2-Settings: AAMAAABkAAQAAQAAAAIAAAAA\r\nConnection: Upgrade, HTTP2-Settings\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut status_line = String::new();
    BufReader::new(stream)
      .read_line(&mut status_line)
      .expect("an answer, not a hang");
    status_line
  });

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-upgrade".to_string(),
      timeout_ms: 2000,
    })
    .unwrap()
    .inbound
    .expect("the request arrives while the client is still waiting");
  assert_eq!(polled.parts["request"]["path"].content, json!("/orders/1"));
  transport
    .reply(Reply {
      instance: "t-upgrade".to_string(),
      event: polled.event,
      parts: response_parts(200, "application/json", b"{}"),
    })
    .expect("the reply is delivered");

  assert!(client.join().unwrap().starts_with("HTTP/1.1 200"));
}

/// ADR 0062 decision 5: the mock serves HTTP/2 with prior knowledge, as today's mock server does.
/// The client is this component's own drive role, told to speak HTTP/2 only.
#[test]
fn serves_http_2_with_prior_knowledge() {
  let transport = std::sync::Arc::new(HttpTransport::new());
  let (host, port) = start_serve(&transport, "t-h2-serve");
  transport
    .start(Start {
      instance: "t-h2-drive".to_string(),
      kind: "http".to_string(),
      role: "drive".to_string(),
      exchanges: Vec::new(),
      options: Some(json!({
        "base-url": format!("http://{host}:{port}"),
        "client": { "http-version": "2" },
      })),
    })
    .expect("the drive options are valid");

  let client = {
    let transport = std::sync::Arc::clone(&transport);
    std::thread::spawn(move || {
      let mut request = pact_janus_kernel::component::Part::new();
      for (name, value) in [("method", "GET"), ("path", "/orders/2")] {
        request.insert(
          name.to_string(),
          SlotValue {
            content: json!(value),
            encoded: None,
            content_type: None,
          },
        );
      }
      let mut parts = Parts::new();
      parts.insert("request".to_string(), request);
      transport.send(pact_janus_kernel::component::Send {
        instance: "t-h2-drive".to_string(),
        parts,
        prepared_from: None,
        await_reply: true,
        timeout_ms: Some(5_000),
      })
    })
  };

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-h2-serve".to_string(),
      timeout_ms: 5_000,
    })
    .unwrap()
    .inbound
    .expect("the HTTP/2 request arrives");
  assert_eq!(polled.parts["request"]["path"].content, json!("/orders/2"));
  transport
    .reply(Reply {
      instance: "t-h2-serve".to_string(),
      event: polled.event,
      parts: response_parts(200, "application/json", br#"{"id":2}"#),
    })
    .expect("the reply is delivered");

  let reply = client
    .join()
    .unwrap()
    .expect("the mock answered over HTTP/2")
    .reply
    .expect("a reply");
  assert_eq!(reply["response"]["status"].content, json!(200));
  assert_eq!(
    BASE64
      .decode(reply["response"]["body"].content.as_str().unwrap())
      .unwrap(),
    br#"{"id":2}"#
  );
}

/// ADR 0082 decision 1: a header is presented as its field lines, never split, in every version. An
/// HTTP/2 client may split `Cookie` into crumbs, which are joined with "; " as RFC 9113 §8.2.3 says;
/// any other repeated header stays one line per field line.
#[test]
fn http_2_cookie_crumbs_are_joined_and_other_field_lines_are_kept() {
  let transport = std::sync::Arc::new(HttpTransport::new());
  let (host, port) = start_serve(&transport, "t-h2-crumbs");
  transport
    .start(Start {
      instance: "t-h2-crumbs-drive".to_string(),
      kind: "http".to_string(),
      role: "drive".to_string(),
      exchanges: Vec::new(),
      options: Some(json!({
        "base-url": format!("http://{host}:{port}"),
        "client": { "http-version": "2" },
      })),
    })
    .expect("the drive options are valid");

  let client = {
    let transport = std::sync::Arc::clone(&transport);
    std::thread::spawn(move || {
      let mut request = pact_janus_kernel::component::Part::new();
      for (name, value) in [
        ("method", json!("GET")),
        ("path", json!("/orders")),
        (
          "headers",
          json!({ "cookie": ["a=1", "b=2"], "accept": ["text/plain", "application/json, */*"] }),
        ),
      ] {
        request.insert(
          name.to_string(),
          SlotValue {
            content: value,
            encoded: None,
            content_type: None,
          },
        );
      }
      let mut parts = Parts::new();
      parts.insert("request".to_string(), request);
      transport.send(pact_janus_kernel::component::Send {
        instance: "t-h2-crumbs-drive".to_string(),
        parts,
        prepared_from: None,
        await_reply: true,
        timeout_ms: Some(5_000),
      })
    })
  };

  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-h2-crumbs".to_string(),
      timeout_ms: 5_000,
    })
    .unwrap()
    .inbound
    .expect("the HTTP/2 request arrives");
  let headers = &polled.parts["request"]["headers"].content;
  assert_eq!(headers["cookie"], json!(["a=1; b=2"]));
  assert_eq!(headers["accept"], json!(["text/plain", "application/json, */*"]));
  transport
    .reply(Reply {
      instance: "t-h2-crumbs".to_string(),
      event: polled.event,
      parts: response_parts(200, "application/json", b"{}"),
    })
    .expect("the reply is delivered");
  client.join().unwrap().expect("the mock answered over HTTP/2");
}

/// A recorded `Content-Length` belongs to the recorded body. The body served decides the framing,
/// so a declared one is not repeated.
#[test]
fn a_declared_content_length_does_not_frame_the_reply() {
  let transport = HttpTransport::new();
  let (host, port) = start_serve(&transport, "t-length");
  let client = std::thread::spawn(move || raw_http_request(&host, port, "GET", "/", &[], b""));
  let polled = transport
    .poll_inbound(PollInbound {
      instance: "t-length".to_string(),
      timeout_ms: 2000,
    })
    .unwrap()
    .inbound
    .expect("the request arrives");
  let mut parts = response_parts(200, "text/plain", b"four");
  parts.get_mut("response").unwrap().insert(
    "headers".to_string(),
    SlotValue {
      content: json!({ "content-type": ["text/plain"], "content-length": ["99"] }),
      encoded: None,
      content_type: None,
    },
  );
  transport
    .reply(Reply {
      instance: "t-length".to_string(),
      event: polled.event,
      parts,
    })
    .unwrap();
  let response = client.join().unwrap();
  assert_eq!(
    response.headers.get("content-length").map(String::as_str),
    Some("4")
  );
  assert_eq!(response.body, b"four");
}
