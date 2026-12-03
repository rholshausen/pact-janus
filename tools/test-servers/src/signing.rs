//! A provider that answers only requests signed with a secret it shares (staged plan S5.13, ADR 0121):
//! what a signing hook is verified against. A request is signed when its `x-signature` header is the
//! lower-case hex HMAC-SHA256 over `METHOD\nPATH` (the path without its query), keyed by the secret,
//! which is what `third-party/janus-sign` and `third-party/janus-sign-js` write. It computes the
//! signature itself, with `ring`, so a test observes a signature the hook wrote, not the hook's own
//! view of one.

use ring::hmac;
use std::sync::{Arc, Mutex};

/// A running signing provider. It serves until the test process ends.
pub struct SigningProvider {
  pub url: String,
  seen: Arc<Mutex<Vec<Seen>>>,
}

/// One request it received, and whether its signature held.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
  pub method: String,
  pub path: String,
  pub signed: bool,
}

impl SigningProvider {
  /// A provider sharing `secret`. A signed request is answered `200` with `{"signed":true}`, and
  /// anything else `401`.
  pub fn start(secret: &str) -> SigningProvider {
    let server = tiny_http::Server::http("127.0.0.1:0").expect("the signing provider binds");
    let url = format!("http://{}", server.server_addr().to_ip().expect("an IP address"));
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let record = Arc::clone(&seen);
    std::thread::spawn(move || {
      for mut request in server.incoming_requests() {
        let mut body = Vec::new();
        let _ = request.as_reader().read_to_end(&mut body);
        let method = request.method().as_str().to_string();
        let path = request.url().split('?').next().unwrap_or("/").to_string();
        let expected = signature(&key, &method, &path);
        let signed = request
          .headers()
          .iter()
          .any(|header| header.field.equiv("x-signature") && header.value.as_str() == expected);
        record
          .lock()
          .expect("the provider's record")
          .push(Seen { method, path, signed });
        let (status, answer) = if signed {
          (200, r#"{"signed":true}"#)
        } else {
          (401, r#"{"error":"unsigned"}"#)
        };
        let _ = request.respond(
          tiny_http::Response::from_string(answer)
            .with_status_code(status)
            .with_header(
              tiny_http::Header::from_bytes("Content-Type", "application/json").expect("a header"),
            ),
        );
      }
    });
    SigningProvider { url, seen }
  }

  /// Every request it has received, in order.
  pub fn seen(&self) -> Vec<Seen> {
    self.seen.lock().expect("the provider's record").clone()
  }
}

/// The signature of a request: HMAC-SHA256 over `METHOD\nPATH`, as lower-case hex.
pub fn signature(key: &hmac::Key, method: &str, path: &str) -> String {
  let tag = hmac::sign(key, format!("{}\n{path}", method.to_ascii_uppercase()).as_bytes());
  tag.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The value `third-party/janus-sign`'s tests pin, from Python's `hmac`.
  #[test]
  fn the_signature_is_the_one_the_hooks_write() {
    let key = hmac::Key::new(hmac::HMAC_SHA256, b"s3cret");
    assert_eq!(
      signature(&key, "get", "/orders/66"),
      "151ffbeb439ae6dc92610c672b39a90c71805be007e5ad48de2f2e3ee31e439e"
    );
  }
}
