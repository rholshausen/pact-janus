//! The engine protocol (design 2.1, plan tasks 4.1/4.3/4.4/4.5): frame dispatch, the
//! `consumer-session/*` session lifecycle (`create`/`add-interaction`/`variants`/`serve-variant`/
//! `start-transport`/`finalise`), the live passive exchange `start-transport` binds
//! ([`exchange`]), and `finalise`'s contract writing (contract-file spec §2.2's honesty rule).
//! Errors are values (spec §10) and sessions are the only resource (spec §7.1) throughout.
//!
//! Also here: the verification run ([`verification`], plan task 5.1) — the same engine driven the
//! other way, replaying a contract's recorded variants at a provider — and the event streams it
//! reports on ([`events`], spec §9), which is the delivery model every reporting operation shares.
//!
//! Also here: the provider-shape recording session ([`provider_shape_session`], plan task 7.2) —
//! the same engine in a third mode, accumulating what a provider's own tests produced into the
//! artifact design 2.8's walk reads.
//!
//! Also here: the subsumption operations ([`subsumption`], plan task 7.4) — the walk design 2.8
//! §3 defines, and the `can-i-deploy` decision over its reports — session-less, like `upgrade`.
//!
//! Also here: `broker/publish-contracts` ([`broker`], staged plan S1.3) — a consumer's contracts
//! published to a Pact Broker through the broker client a native embedding registers, reported on
//! a stream as a verification run is.
//!
//! Also here: `verification/explain` ([`explain`], plan task 5.5) — one interaction compiled to a
//! plan, from whichever of the three documents a plan is ever compiled from — and `upgrade/pact`,
//! the session-less v1–v4 conversion ([`crate::legacy::upgrade`]).
//!
//! Not yet implemented — later tasks, not silently dropped: emissive (message) interactions and routing one inbound request
//! across several concurrently armed interactions (variant-semantics spec §4.1) are also not
//! here — `start-transport` only drives passive HTTP today, one armed exchange at a time per
//! transport instance, which is what a sequential `serve-variant` loop actually needs.

mod background;
mod broker;
mod consumer_session;
mod contributions;
mod display;
mod engine;
mod events;
mod exchange;
mod explain;
pub(crate) mod frame;
mod hello;
mod provider_shape_session;
mod report;
mod scope;
mod session;
mod subsumption;
mod verification;
pub(crate) mod wire;

pub use background::{Background, Panicked, SpawnError, Task, Threads};
pub use contributions::in_tree_actions;
pub use engine::Engine;
pub use events::Event;
pub use frame::{EngineError, RequestFrame, ResponseFrame};
