//! The Pact Janus SDK for Rust (staged plan S6.1a, ADR 0124).
//!
//! `generated` is the engine protocol's, shapes', variants', contracts' and hooks' types, generated
//! from the specification's schemas by `tools/bindings` and never edited by hand. Regenerate them with
//! `cargo run -p pact_janus_bindings -- generate --only rust` from the repository's root.

pub mod generated;
