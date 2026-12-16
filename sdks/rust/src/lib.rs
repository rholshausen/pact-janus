//! The Pact Janus SDK for Rust (staged plan S6.1a, ADR 0124): consumer and provider tests against the
//! Janus engine, which it runs as `janus-engine`, a process of its own. A provider is verified with a
//! [`Verifier`] and its shape recorded with a [`ShapeRecorder`] (ADR 0126).
//!
//! ```no_run
//! use pact_janus::{Janus, shapes::*, template};
//!
//! let janus = Janus::new("web-app", "orders-api");
//! let get_order = janus
//!   .interaction("get an order")
//!   .given("an order exists")
//!   .request(|r| r.method("GET").path("/orders/42").header("Accept", "application/json"))
//!   .response(|r| {
//!     r.status(200).body(template!({
//!       "id": integer(42),
//!       "status": any_of(["PENDING", "SHIPPED"]),
//!       "items": each_like(template!({ "sku": string("SKU-1"), "quantity": integer(1) })),
//!     }))
//!   });
//! janus.execute(&get_order, |mock, _variant| {
//!   // The consumer's own client, pointed at `mock.url()`.
//! })?;
//! janus.finalise()?;
//! # Ok::<(), pact_janus::Error>(())
//! ```
//!
//! What each primitive of the behavioural specification is called here is `STYLE.md`'s. `generated`
//! is the engine protocol's, shapes', variants', contracts' and hooks' types, generated from the
//! specification's schemas by `tools/bindings` and never edited by hand: regenerate them with
//! `cargo run -p pact_janus_bindings -- generate --only rust` from the repository's root.

pub mod engine;
mod errors;
mod exit;
pub mod generated;
mod interaction;
mod janus;
mod loopback;
mod message;
mod recorder;
pub mod shapes;
mod verifier;

pub use crate::errors::{
  ContractWithheld, Error, JanusError, Problem, VariantFailure, VariantsFailed, VerificationFailed,
};
pub use crate::interaction::{
  Body, HeaderValue, Interaction, Param, QueryValue, Request, Response, VariantBinding, variant_cases,
  variant_cases_or, when_variant,
};
pub use crate::janus::{ComponentDeclaration, Config, Executable, Finalised, Janus, Mock, Variant, Verdict};
pub use crate::message::{Message, MessageSlots, ReceivedMessage};
pub use crate::recorder::{MessageObservation, Observation, RecordedResponse, ShapeRecorder};
pub use crate::shapes::{Shape, Template};
pub use crate::verifier::{
  Handled, Produced, ProducedMessage, Source, StateUnsupported, VerificationResult, Verifier,
};

/// What a compatibility facade built on this SDK reaches the engine through (ADR 0129). Not part of
/// the SDK's surface.
#[doc(hidden)]
#[path = "facade.rs"]
pub mod __facade;

/// What the [`template!`] macro names; not part of the SDK's surface.
#[doc(hidden)]
pub mod __private {
  pub use indexmap::IndexMap;
  pub use serde_json::Value;
}
