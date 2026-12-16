//! Executor abstraction for executing callbacks to user code (request filters, provider state change
//! callbacks), as pact_verifier's. The engine calls them through the Rust SDK's loopback hooks
//! (ADR 0055): a state executor at `state-setup` and `state-teardown`, a request filter at
//! `before-request` (ADR 0132).

use std::collections::HashMap;
use std::fmt::{Debug, Display, Formatter};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use itertools::Either;
use pact_models::bodies::OptionalBody;
use pact_models::provider_states::ProviderState;
use pact_models::v4::http_parts::HttpRequest;
use serde_json::Value;

/// Trait for executors that call request filters
pub trait RequestFilterExecutor: Debug {
  /// Mutates HTTP requests based on some criteria.
  fn call(self: Arc<Self>, request: &HttpRequest) -> HttpRequest;

  /// Callback to mutate request data. This form is used by plugins. Not called: a plugin transport's
  /// request is filtered as its slots, by a request filter of the Rust SDK's `Verifier` (ADR 0114).
  fn call_non_http(
    &self,
    request_body: &OptionalBody,
    metadata: &HashMap<String, Either<Value, Bytes>>,
  ) -> (OptionalBody, HashMap<String, Either<Value, Bytes>>);
}

/// A "null" request filter executor, which does nothing, but permits
/// bypassing of typechecking issues where no filter should be applied.
#[derive(Debug, Clone)]
pub struct NullRequestFilterExecutor {
  // Private, so that it is never instantiated, and only used for type-level programming.
  _private_field: (),
}

impl RequestFilterExecutor for NullRequestFilterExecutor {
  fn call(self: Arc<Self>, _request: &HttpRequest) -> HttpRequest {
    unimplemented!("NullRequestFilterExecutor should never be called")
  }

  fn call_non_http(
    &self,
    _body: &OptionalBody,
    _metadata: &HashMap<String, Either<Value, Bytes>>,
  ) -> (OptionalBody, HashMap<String, Either<Value, Bytes>>) {
    unimplemented!("NullRequestFilterExecutor should never be called")
  }
}

/// Struct for returning errors from executing a provider state
#[derive(Debug, Clone)]
pub struct ProviderStateError {
  /// Description of the error
  pub description: String,
  /// Interaction ID of the interaction that the error occurred
  pub interaction_id: Option<String>,
}

impl Display for ProviderStateError {
  fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
    write!(
      f,
      "Provider state failed: {}{}",
      self
        .interaction_id
        .as_ref()
        .map(|id| format!("(interaction_id: {}) ", id))
        .unwrap_or_default(),
      self.description
    )
  }
}

impl std::error::Error for ProviderStateError {}

/// Trait for executors that call provider state callbacks
#[async_trait]
pub trait ProviderStateExecutor: Debug {
  /// Invoke the callback for the given provider state, returning an optional Map of values. Called
  /// once for each of an interaction's provider states, and not for an interaction with none. The
  /// interaction's ID and an HTTP client are not given: `None` for both.
  async fn call(
    self: Arc<Self>,
    interaction_id: Option<String>,
    provider_state: &ProviderState,
    setup: bool,
    client: Option<&reqwest::Client>,
  ) -> anyhow::Result<HashMap<String, Value>>;

  /// If a teardown call for the Executor should be performed
  fn teardown(&self) -> bool;

  /// The state change requests the engine sends itself, in place of calling this executor: an
  /// [`HttpRequestProviderStateExecutor`]'s, which with no URL sends none. Not API.
  #[doc(hidden)]
  fn state_change_requests(&self) -> Option<StateChangeRequests> {
    None
  }
}

/// Where and how the engine sends state change requests, as an `http` hook in `pact-state-change`
/// format (ADR 0053). Not API.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct StateChangeRequests {
  pub url: Option<String>,
  pub teardown: bool,
  pub body: bool,
  pub retries: u8,
}

/// Default provider state callback executor, which executes an HTTP request. The engine sends the
/// request itself, as `janus verify --state-change-url` has it send one, so `verify_provider` never
/// calls it.
#[derive(Debug, Clone)]
pub struct HttpRequestProviderStateExecutor {
  /// URL to post state change requests to
  pub state_change_url: Option<String>,
  /// If teardown state change requests should be made (default is false)
  pub state_change_teardown: bool,
  /// If state change request data should be sent in the body (true) or as query parameters (false)
  pub state_change_body: bool,
  /// Number of times to retry the provider state request, zero means none
  pub retries: u8,
}

impl Default for HttpRequestProviderStateExecutor {
  /// Create a default executor
  fn default() -> HttpRequestProviderStateExecutor {
    HttpRequestProviderStateExecutor {
      state_change_url: None,
      state_change_teardown: false,
      state_change_body: true,
      retries: 8,
    }
  }
}

#[async_trait]
impl ProviderStateExecutor for HttpRequestProviderStateExecutor {
  async fn call(
    self: Arc<Self>,
    _interaction_id: Option<String>,
    provider_state: &ProviderState,
    _setup: bool,
    _client: Option<&reqwest::Client>,
  ) -> anyhow::Result<HashMap<String, Value>> {
    match &self.state_change_url {
      Some(url) => Err(anyhow::anyhow!(
        "the state change request for '{}' to {url} is the engine's to send: pass this executor to verify_provider",
        provider_state.name
      )),
      None => Ok(HashMap::new()),
    }
  }

  fn teardown(&self) -> bool {
    self.state_change_teardown
  }

  fn state_change_requests(&self) -> Option<StateChangeRequests> {
    Some(StateChangeRequests {
      url: self.state_change_url.clone(),
      teardown: self.state_change_teardown,
      body: self.state_change_body,
      retries: self.retries,
    })
  }
}
