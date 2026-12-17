//! pact_verifier's provider API, over the Pact Janus engine: the compatibility facade for a provider
//! verified with pact-reference's `pact_verifier` (ADR 0132).
//!
//! A suite moves by its manifest alone. Replace its `pact_verifier` dependency with this crate, under
//! the same name, and its `use pact_verifier::...` stand:
//!
//! ```toml
//! [dev-dependencies]
//! pact_verifier = { package = "pact_janus_verifier", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
//! ```
//!
//! Its types are pact_verifier's, with their names and docs, from pact-reference at `e441f98c`
//! (pact_verifier 1.5.0), under its MIT licence (`LICENSE-pact-reference`). What a verification does
//! is the engine's: `verify_provider_async` is one run of the Rust SDK's `Verifier`, its pact sources a
//! `verification/verify` source, its filters and options the run's, a [`ProviderStateExecutor`] a state
//! handler for every state and a [`RequestFilterExecutor`] a request filter, both served on the SDK's
//! loopback endpoint (ADR 0055), and messages asked of the provider as today's verifier asks
//! (ADR 0046). The results are the engine's, in pact_verifier's types. As it runs, it prints the run's
//! report. `Documentation/provider-test-migration.md` gives each spelling's verdict.
//!
//! Like pact_verifier, it has no in-process message producer: a message is POSTed to an endpoint the
//! provider serves. A test that would rather produce the message itself uses the Rust SDK's own
//! `pact_janus::Verifier::message`, which hands each message's request to a closure and reads back a
//! `ProducedMessage`, with no HTTP endpoint:
//!
//! ```no_run
//! use pact_janus::{ProducedMessage, Source, Verifier};
//!
//! let result = Verifier::new("http://127.0.0.1:1", Source::pacts(["orders.janus.json"]))
//!   .message("an order was placed", |_request| ProducedMessage::json(serde_json::json!({ "id": 42 })))
//!   .verify()?;
//! assert_eq!(result.status, "verified");
//! # Ok::<(), pact_janus::Error>(())
//! ```

use std::fmt::{self, Display, Formatter};
use std::panic::RefUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use pact_models::http_utils::HttpAuth;
use pact_models::pact::Pact;

pub use crate::callback_executors::NullRequestFilterExecutor;
use crate::callback_executors::{ProviderStateExecutor, RequestFilterExecutor};
use crate::metrics::VerificationMetrics;
use crate::pact_broker::Link;
pub use crate::pact_broker::{ConsumerVersionSelector, PactsForVerificationRequest};
pub use crate::verification_result::Mismatch;
use crate::verification_result::{VerificationExecutionResult, VerificationResult};

pub mod callback_executors;
pub mod metrics;
pub mod pact_broker;
mod run;
pub mod selectors;
pub mod verification_result;

/// Source for loading pacts
#[derive(Debug, Clone)]
pub enum PactSource {
  /// Unknown pact source
  Unknown,
  /// Load the pact from a pact file
  File(String),
  /// Load all the pacts from a Directory
  Dir(String),
  /// Load the pact from a URL
  URL(String, Option<HttpAuth>),
  /// Load all pacts with the provider name from the pact broker url
  BrokerUrl(String, String, Option<HttpAuth>, Vec<Link>),
  /// Load pacts with the newer pacts for verification API
  BrokerWithDynamicConfiguration {
    /// Name of the provider as named in the Pact Broker
    provider_name: String,
    /// Base URL of the Pact Broker from which to retrieve the pacts
    broker_url: String,
    /// Allow pacts which are in pending state to be verified without causing the overall task to fail. For more information, see https://pact.io/pending
    enable_pending: bool,
    /// Allow pacts that don't match given consumer selectors (or tags) to  be verified, without causing the overall task to fail. For more information, see https://pact.io/wip
    include_wip_pacts_since: Option<String>,
    /// Provider tags to use in determining pending status for return pacts
    provider_tags: Vec<String>,
    /// Provider branch to use when publishing verification results
    provider_branch: Option<String>,
    /// The set of selectors that identifies which pacts to verify
    selectors: Vec<ConsumerVersionSelector>,
    /// HTTP authentication details for accessing the Pact Broker
    auth: Option<HttpAuth>,
    /// Links to the specific Pact resources. Internal field
    links: Vec<Link>,
  },
  /// Load the Pact from some JSON (used for testing purposed)
  String(String),
  /// Load the given pact with the URL via a webhook callback
  WebhookCallbackUrl {
    /// URL to the Pact to verify
    pact_url: String,
    /// Base URL of the Pact Broker
    broker_url: String,
    /// HTTP authentication details for accessing the Pact Broker
    auth: Option<HttpAuth>,
  },
}

impl Display for PactSource {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    match self {
      PactSource::File(file) => write!(f, "File({})", file),
      PactSource::Dir(dir) => write!(f, "Dir({})", dir),
      PactSource::URL(url, _) => write!(f, "URL({})", url),
      PactSource::BrokerUrl(provider_name, broker_url, _, _) => {
        write!(f, "PactBroker({}, provider_name='{}')", broker_url, provider_name)
      }
      PactSource::BrokerWithDynamicConfiguration {
        provider_name,
        broker_url,
        ..
      } => write!(
        f,
        "PactBrokerWithDynamicConfiguration({}, provider_name='{}')",
        broker_url, provider_name
      ),
      PactSource::WebhookCallbackUrl { pact_url, .. } => write!(f, "WebhookCallbackUrl({})", pact_url),
      _ => write!(f, "Unknown"),
    }
  }
}

/// Information about the Provider to verify
#[derive(Debug, Clone)]
pub struct ProviderTransport {
  /// Protocol Transport
  pub transport: String,
  /// Port to use for the transport
  pub port: Option<u16>,
  /// Base path to use for the transport (for protocols that support paths)
  pub path: Option<String>,
  /// Transport scheme to use. Will default to HTTP
  pub scheme: Option<String>,
}

impl ProviderTransport {
  /// Calculate a base URL for the transport
  pub fn base_url(&self, hostname: &str) -> String {
    let scheme = self.scheme.clone().unwrap_or("http".to_string());
    match self.port {
      Some(port) => format!(
        "{}://{}:{}{}",
        scheme,
        hostname,
        port,
        self.path.clone().unwrap_or_default()
      ),
      None => format!(
        "{}://{}{}",
        scheme,
        hostname,
        self.path.clone().unwrap_or_default()
      ),
    }
  }
}

impl Default for ProviderTransport {
  fn default() -> Self {
    ProviderTransport {
      transport: "http".to_string(),
      port: Some(8080),
      path: None,
      scheme: Some("http".to_string()),
    }
  }
}

/// Information about the Provider to verify
#[derive(Debug, Clone)]
pub struct ProviderInfo {
  /// Provider Name
  pub name: String,
  /// Provider protocol, defaults to HTTP
  #[deprecated(note = "Use transports instead")]
  pub protocol: String,
  /// Hostname of the provider
  pub host: String,
  /// Port the provider is running on, defaults to 8080
  #[deprecated(note = "Use transports instead")]
  pub port: Option<u16>,
  /// Base path for the provider, defaults to /
  #[deprecated(note = "Use transports instead")]
  pub path: String,
  /// Transports configured for the provider
  pub transports: Vec<ProviderTransport>,
}

impl Default for ProviderInfo {
  /// Create a default provider info
  #[allow(deprecated)]
  fn default() -> ProviderInfo {
    ProviderInfo {
      name: "provider".to_string(),
      protocol: "http".to_string(),
      host: "localhost".to_string(),
      port: Some(8080),
      path: "/".to_string(),
      transports: vec![],
    }
  }
}

/// Result of performing a match. The engine reports what it found, not the interaction it received, so
/// there is no `expected` and `actual`.
#[derive(Debug, Clone)]
pub enum MismatchResult {
  /// Response mismatches
  Mismatches {
    /// Mismatches that occurred
    mismatches: Vec<Mismatch>,
    /// Interaction ID if fetched from a pact broker
    interaction_id: Option<String>,
  },
  /// Error occurred
  Error(String, Option<String>),
}

impl MismatchResult {
  /// Return the interaction ID associated with the error, if any
  pub fn interaction_id(&self) -> Option<String> {
    match self {
      MismatchResult::Mismatches { interaction_id, .. } => interaction_id.clone(),
      MismatchResult::Error(_, interaction_id) => interaction_id.clone(),
    }
  }
}

/// Filter information used to filter the interactions that are verified by ID
#[derive(Debug, Clone, PartialEq)]
pub enum FilterById {
  /// Filter by matching interaction ID. Refused: the engine filters by description and state.
  InteractionId(String),
  /// Filter by matching interaction key. Refused: the engine filters by description and state.
  InteractionKey(String),
  /// Filter by matching interaction description
  InteractionDesc(String),
}

/// Filter information used to filter the interactions that are verified. The engine applies it
/// (`options.filter`, ADR 0053), and refuses one that admits no interaction.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterInfo {
  /// No filter, all interactions will be verified
  None,
  /// Filter on the interaction description
  Description(String),
  /// Filter on the interaction provider state
  State(String),
  /// Filter on both the interaction description and provider state
  DescriptionAndState(String, String),
  /// Filter on the list of interaction IDs
  InteractionIds(Vec<FilterById>),
}

impl FilterInfo {
  /// If this filter is filtering on description
  pub fn has_description(&self) -> bool {
    matches!(
      self,
      FilterInfo::Description(_) | FilterInfo::DescriptionAndState(_, _)
    )
  }

  /// If this filter is filtering on provider state
  pub fn has_state(&self) -> bool {
    matches!(self, FilterInfo::State(_) | FilterInfo::DescriptionAndState(_, _))
  }

  /// Value of the state to filter
  pub fn state(&self) -> String {
    match self {
      FilterInfo::State(s) | FilterInfo::DescriptionAndState(_, s) => s.clone(),
      _ => String::default(),
    }
  }

  /// Value of the description to filter
  pub fn description(&self) -> String {
    match self {
      FilterInfo::Description(s) | FilterInfo::DescriptionAndState(s, _) => s.clone(),
      _ => String::default(),
    }
  }

  /// If this filter is filtering on interaction IDs
  pub fn is_for_interaction_ids(&self) -> bool {
    matches!(self, FilterInfo::InteractionIds(_))
  }
}

/// Options for publishing results to the Pact Broker
#[derive(Debug, Clone, Default)]
pub struct PublishOptions {
  /// Provider version being published
  pub provider_version: Option<String>,
  /// Build URL to associate with the published results
  pub build_url: Option<String>,
  /// Tags to use when publishing results
  pub provider_tags: Vec<String>,
  /// Provider branch used when publishing results
  pub provider_branch: Option<String>,
}

/// Options to use when running the verification
#[derive(Debug, Clone)]
pub struct VerificationOptions<F>
where
  F: RequestFilterExecutor,
{
  /// Request filter callback
  pub request_filter: Option<Arc<F>>,
  /// Ignore invalid/self-signed SSL certificates
  pub disable_ssl_verification: bool,
  /// Timeout in ms for verification requests and state callbacks
  pub request_timeout: u64,
  /// Custom headers to be added to the requests to the provider
  pub custom_headers: std::collections::HashMap<String, String>,
  /// If coloured output should be used (using ANSI escape codes). The report the engine writes is
  /// printed without colour.
  pub coloured_output: bool,
  /// If no pacts are found to verify, then this should be an error
  pub no_pacts_is_error: bool,
  /// Exit verification run on first failure
  pub exit_on_first_failure: bool,
  /// Only execute the interactions that failed on the previous verifier run. Refused when set.
  pub run_last_failed_only: bool,
  /// If redirects should be automatically followed
  pub follow_redirects: bool,
  /// Number of times to retry failed HTTP requests to the Pact Broker
  /// (retries on 5xx, 408, and 429). Default is 8.
  pub broker_request_retries: u8,
}

impl<F: RequestFilterExecutor> Default for VerificationOptions<F> {
  fn default() -> Self {
    VerificationOptions {
      request_filter: None,
      disable_ssl_verification: false,
      request_timeout: 5000,
      custom_headers: Default::default(),
      coloured_output: true,
      no_pacts_is_error: true,
      exit_on_first_failure: false,
      run_last_failed_only: false,
      follow_redirects: true,
      broker_request_retries: 8,
    }
  }
}

/// Verify the provider with the given pact sources.
#[allow(clippy::too_many_arguments)]
pub fn verify_provider<F: RequestFilterExecutor, S: ProviderStateExecutor>(
  provider_info: ProviderInfo,
  source: Vec<PactSource>,
  filter: FilterInfo,
  consumers: Vec<String>,
  verification_options: &VerificationOptions<F>,
  publish_options: Option<&PublishOptions>,
  provider_state_executor: &Arc<S>,
  metrics_data: Option<VerificationMetrics>,
) -> anyhow::Result<bool> {
  let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
  runtime
    .block_on(verify_provider_async(
      provider_info,
      source,
      filter,
      consumers,
      verification_options,
      publish_options,
      provider_state_executor,
      metrics_data,
    ))
    .map(|result| result.result)
}

/// Verify the provider with the given pact sources (async version): one run of the engine. A run the
/// engine ends before verifying anything, such as a broker it could not fetch from, is `result: false`
/// with its error in `errors`; the engine not starting, or a source or option the facade refuses, is
/// an `Err`.
#[allow(clippy::too_many_arguments)]
pub async fn verify_provider_async<F: RequestFilterExecutor, S: ProviderStateExecutor>(
  provider_info: ProviderInfo,
  source: Vec<PactSource>,
  filter: FilterInfo,
  consumers: Vec<String>,
  verification_options: &VerificationOptions<F>,
  publish_options: Option<&PublishOptions>,
  provider_state_executor: &Arc<S>,
  _metrics_data: Option<VerificationMetrics>,
) -> anyhow::Result<VerificationExecutionResult> {
  let source = run::source(&source, verification_options)?;
  let run = run::Run {
    provider: &provider_info,
    filter: &filter,
    consumers: &consumers,
    options: verification_options,
    publish: publish_options,
  };
  let ran = run.verify(source, provider_state_executor).await?;
  Ok(run::execution_result(ran))
}

/// Internal function, public for testing purposes: verifies one pact, held as pact_models holds it,
/// written out as its JSON and verified as a file is. A result is pending when `pending` says so, the
/// interaction is, or the engine reports it.
#[allow(clippy::too_many_arguments)]
pub async fn verify_pact_internal<'a, F: RequestFilterExecutor, S: ProviderStateExecutor>(
  provider_info: &ProviderInfo,
  filter: &FilterInfo,
  pact: Box<dyn Pact + Send + Sync + RefUnwindSafe + 'a>,
  options: &VerificationOptions<F>,
  provider_state_executor: &Arc<S>,
  pending: bool,
  _pact_source_duration: Duration,
) -> anyhow::Result<VerificationResult> {
  let text = pact.to_json(pact.specification_version())?.to_string();
  let pending_interactions: Vec<String> = pact
    .interactions()
    .iter()
    .filter(|i| pending || i.pending())
    .map(|i| i.description())
    .collect();
  let run = run::Run {
    provider: provider_info,
    filter,
    consumers: &[],
    options,
    publish: None,
  };
  let ran = run
    .verify(run::inline(vec![text]), provider_state_executor)
    .await?;
  let mut results = run::interaction_results(&ran);
  for result in &mut results {
    result.pending |= pending_interactions.contains(&result.interaction_description);
  }
  Ok(VerificationResult {
    results,
    output: vec![],
  })
}
