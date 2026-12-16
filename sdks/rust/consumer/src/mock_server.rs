//! pact_consumer's mock server traits, served by the engine's HTTP transport (ADR 0129 decision 4).

use std::collections::HashMap;

use async_trait::async_trait;
use pact_models::PactSpecification;
use pact_models::pact::Pact;
use pact_models::sync_pact::RequestResponsePact;
use serde_json::Value;
use url::Url;

use crate::mock_server::http_mock_server::ValidatingHttpMockServer;

pub(crate) mod http_mock_server;

/// A mock server that handles the requests described in a `Pact`, intended for use in tests, and
/// validates that the requests made to that server are correct.
///
/// Because this is intended for use in tests, it will panic if something goes wrong, and when it is
/// dropped it reports the test's verdict to the engine and panics if anything the mock received was
/// wanting, or an interaction was never called. Its contract is written as it is dropped, unless the
/// engine withholds it.
pub trait ValidatingMockServer {
  /// The base URL of the mock server. You can make normal HTTP requests using this as the base URL.
  fn url(&self) -> Url;

  /// Given a path string, return a URL pointing to that path on the mock server. If the `path`
  /// cannot be parsed as URL, **this function will panic**.
  fn path(&self, path: &str) -> Url;
}

/// This trait is implemented by types which allow us to start a mock server.
pub trait StartMockServer {
  /// Start a mock server running in a background thread. If the catalog entry is omitted, then a
  /// standard HTTP mock server will be started.
  fn start_mock_server(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer>;
}

/// This trait is implemented by types which allow us to start a mock server (async version).
#[async_trait]
pub trait StartMockServerAsync {
  /// Start a mock server running in a task (requires a Tokio runtime to be already setup).
  async fn start_mock_server_async(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer>;
}

impl StartMockServer for RequestResponsePact {
  fn start_mock_server(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer> {
    ValidatingHttpMockServer::start(self.boxed(), None, catalog_entry, mock_server_config)
  }
}

#[async_trait]
impl StartMockServerAsync for RequestResponsePact {
  async fn start_mock_server_async(
    &self,
    catalog_entry: Option<&str>,
    mock_server_config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer> {
    ValidatingHttpMockServer::start(self.boxed(), None, catalog_entry, mock_server_config)
  }
}

/// Mock server configuration, as pact_mock_server's, without its TLS configuration: the mock serves
/// plain HTTP.
#[derive(Debug, Clone)]
pub struct MockServerConfig {
  /// If CORS Pre-Flight requests should be responded to. Refused: the engine's mock does not answer
  /// them.
  pub cors_preflight: bool,
  /// Pact specification to use. The facade builds to the pact's own specification.
  pub pact_specification: PactSpecification,
  /// Configuration required for the transport used. Refused when not empty.
  pub transport_config: HashMap<String, Value>,
  /// Address to bind to, `<host>:<port>`. Default: an IPv4 loopback address and a free port.
  pub address: String,
  /// Unique mock server ID to assign. Not read.
  pub mockserver_id: Option<String>,
  /// If connection keep alive should be enabled. Not read.
  pub keep_alive: bool,
}

impl MockServerConfig {
  /// Convert a JSON value into a config struct, as pact_mock_server's: tolerant of invalid formats.
  pub fn from_json(value: &Value) -> MockServerConfig {
    let mut config = MockServerConfig::default();
    for (k, v) in value.as_object().into_iter().flatten() {
      match k.as_str() {
        "corsPreflight" => config.cors_preflight = v.as_bool().unwrap_or_default(),
        "pactSpecification" => {
          config.pact_specification = PactSpecification::from(v.as_str().unwrap_or_default())
        }
        "keepAlive" => config.keep_alive = v.as_bool().unwrap_or_default(),
        _ => {
          config.transport_config.insert(k.clone(), v.clone());
        }
      }
    }
    config
  }

  /// A configuration with keep alive set.
  pub fn with_keep_alive(keep_alive: bool) -> Self {
    MockServerConfig {
      keep_alive,
      ..MockServerConfig::default()
    }
  }
}

impl Default for MockServerConfig {
  fn default() -> Self {
    MockServerConfig {
      cors_preflight: false,
      pact_specification: Default::default(),
      transport_config: Default::default(),
      address: String::new(),
      mockserver_id: None,
      keep_alive: true,
    }
  }
}
