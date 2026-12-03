//! The built-in HTTP transport component (component-interfaces spec §5): the native binding for a
//! real mock HTTP server in the **serve** role (plan task 4.2) and a real HTTP client in the
//! **drive** role (plan task 5.1), in-tree but through the same interface a third-party transport
//! would use (ADR 0012). It is a matcher too ([`status`], ADR 0057): knowing what a status class is
//! and speaking HTTP are the same knowledge (spec §2.1).
//!
//! One component, two roles, five role-neutral primitives (spec §5.1): a served instance answers
//! `poll-inbound`/`reply`/`dispose`, a driven one answers `send`, and each answers
//! `operation-unsupported` for the other's — spec §5.2's rule that "no reply expected" and "reply
//! expected but absent" are different observations applies to whole operations too, so a driven
//! instance asked to poll says so by name rather than returning "nothing arrived" forever.
//!
//! The two halves are rewritten separately (staged plan §3). The drive half ([`drive`], S1.5) sends
//! through the engine's one HTTP client, which is async behind an executor seam and starts no
//! thread (ADR 0035). The serve half ([`serve`], S2.1) is hyper on a thread and runtime of its own
//! per served instance (ADR 0062 decision 5), serving HTTP/1.1 and HTTP/2.

//!
//! The transport is behind the default `transport` feature; without it the crate is the matcher half
//! and what the kind declares ([`kind`]), which need no runtime and build for `wasm32-wasip2`
//! (ADR 0092, ADR 0094).

mod compare;
#[cfg(feature = "transport")]
mod drive;
pub mod kind;
pub mod list;
mod media_type;
pub mod path;
#[cfg(feature = "transport")]
mod serve;
pub mod status;
#[cfg(feature = "transport")]
mod transport;
pub use list::LIST;
pub use media_type::MEDIA_TYPE;
pub use path::PATH;
#[cfg(feature = "transport")]
pub use transport::HttpTransport;

use pact_janus_kernel::component::{Comparability, NativeComponent, wire};
use serde_json::{Value, json};
use std::sync::Arc;

/// Its handshake (component-interfaces spec §3.2, ADR 0122): the matcher's actions and its operators'
/// comparability, and, `with_transport`, the transport for the kind `http` and what that kind declares.
/// The engine reads all of it from here, and nothing from the component's code. Every fact in it is
/// built from the module that owns it ([`kind`], [`status::ACTIONS`], `compare`), so it cannot drift
/// from what the component does.
pub fn hello(with_transport: bool) -> Value {
  let actions: Vec<Value> = status::ACTIONS
    .iter()
    .map(|name| json!({ "name": name }))
    .collect();
  let operators: Vec<Value> = status::ACTIONS
    .iter()
    .map(|name| {
      let comparability = match compare::comparability(name) {
        Comparability::Exact => "exact",
        Comparability::Conservative => "conservative",
        Comparability::Opaque => "opaque",
      };
      json!({ "name": name, "comparability": comparability })
    })
    .collect();
  let mut contributes = json!({ "actions": actions, "operators": operators });
  let interfaces = if with_transport {
    contributes["transports"] = json!([wire::transport_entry(
      kind::KIND,
      &["serve", "drive"],
      &kind::content_slots(),
      &kind::declarations(),
    )]);
    json!(["transport", "matcher"])
  } else {
    json!(["matcher"])
  };
  json!({
    "component-protocol-version": 1,
    "component": { "name": status::NAME, "version": "1.0.0" },
    "interfaces": interfaces,
    "contributes": contributes,
    "capabilities": {}
  })
}

/// The HTTP component as a native embedding registers it: transport and matcher.
#[cfg(feature = "transport")]
pub fn component() -> NativeComponent {
  NativeComponent::new(hello(true))
    .with_transport(Arc::new(HttpTransport::new()))
    .with_matcher(Arc::new(status::HttpMatcher::new()))
}

/// The HTTP component without its transport, as `janus-engine.wasm` registers it (ADR 0092): the matcher
/// alone. What the kind declares is registered beside it with `Engine::register_kind` (ADR 0094).
pub fn matcher_component() -> NativeComponent {
  NativeComponent::new(hello(false)).with_matcher(Arc::new(status::HttpMatcher::new()))
}
