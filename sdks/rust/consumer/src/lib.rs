//! pact_consumer's consumer DSL, over the Pact Janus engine: the compatibility facade for a suite
//! written with pact-reference's `pact_consumer` (ADR 0129).
//!
//! A suite moves by its manifest alone. Replace its `pact_consumer` dependency with this crate, under
//! the same name, and its `use pact_consumer::...` stand:
//!
//! ```toml
//! [dev-dependencies]
//! pact_consumer = { package = "pact_janus_consumer", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
//! ```
//!
//! The builders and patterns are pact_consumer's, ported with their names from pact-reference at
//! `e441f98c` (pact_consumer 1.4.11), under its MIT licence (`LICENSE-pact-reference`), and build what
//! pact_consumer's build: a `pact_models` pact.
//! What is new is where it goes. Starting a mock server opens an engine session, which is handed each
//! interaction as the `pact_ffi` calls that build it (`add-pact-interaction`), converts it as `janus
//! upgrade` converts a pact, and serves it. Dropping the mock server reports the test's verdict and
//! writes a Janus contract, `<consumer>-<provider>.janus.json`, where pact_consumer wrote its pact.
//! A message iterator is a session too: it hands the test each message as the engine serves it, and
//! dropping it does the same (ADR 0130). A plugin is loaded by the engine, through `janus-plugin-bridge`,
//! which `JANUS_PLUGIN_BRIDGE` names, and sets up the contents a builder was given as pact_consumer's
//! builders have it set them up (ADR 0131).
//! `Documentation/consumer-test-migration.md` gives each spelling's verdict.

#[macro_use]
pub mod patterns;

pub mod builders;
mod calls;
pub mod mock_server;
mod session;
pub mod util;

/// A module to let `use pact_consumer::prelude::*` import the commonly used items, as
/// pact_consumer's does.
pub mod prelude {
  pub use crate::builders::{HttpPartBuilder, PactBuilder, PactBuilderAsync, PluginInteractionBuilder};
  pub use crate::mock_server::{MockServerConfig, StartMockServer, ValidatingMockServer};
  pub use crate::patterns::{
    DateTime, EachKey, EachLike, EachValue, JsonPattern, Like, ObjectMatching, Pattern, PluginRule,
    StringPattern, Term, each_key, each_value, plugin_rule,
  };
  pub use crate::util::strip_null_fields;
  pub use crate::{each_like, each_like_helper, json_pattern, json_pattern_internal, like, term};
}

/// This facade's version, which a pact's `metadata.pactRust.consumer` named in pact_consumer.
pub const PACT_CONSUMER_VERSION: Option<&'static str> = option_env!("CARGO_PKG_VERSION");
