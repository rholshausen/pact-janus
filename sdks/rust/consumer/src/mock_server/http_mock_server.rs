//! A mock server that is an engine session (ADR 0129 decision 4): each interaction added and its one
//! variant armed on the session's HTTP transport, as the JVM facade's `ProviderSession` does; and, as
//! the mock server is dropped, the test's verdict reported for each and the contract merged into its
//! file.

use std::path::PathBuf;

use pact_models::pact::Pact;
use serde_json::json;
use url::Url;

use crate::calls;
use crate::mock_server::{MockServerConfig, ValidatingMockServer};
use crate::session::{Added, Session};

pub(crate) struct ValidatingHttpMockServer {
  url: Url,
  session: Session,
  armed: Vec<Added>,
}

impl ValidatingHttpMockServer {
  /// Opens a session for `pact`, starts its HTTP transport and arms every interaction on it.
  pub(crate) fn start(
    pact: Box<dyn Pact + Send + Sync>,
    output_dir: Option<PathBuf>,
    catalog_entry: Option<&str>,
    config: Option<MockServerConfig>,
  ) -> Box<dyn ValidatingMockServer> {
    if let Some(entry) = catalog_entry {
      panic!(
        "pact-janus: a mock server for the catalogue entry '{entry}' is a plugin's transport, which this facade \
         does not start yet (staged plan S6.1a6c)"
      );
    }
    let mut options = json!({});
    if let Some(config) = config {
      if config.cors_preflight {
        panic!(
          "pact-janus: MockServerConfig's cors_preflight is refused: the engine's mock does not answer CORS pre-flight requests"
        );
      }
      if !config.transport_config.is_empty() {
        panic!("pact-janus: MockServerConfig's transport_config is refused: the HTTP mock takes none");
      }
      if let Some((host, port)) = config.address.rsplit_once(':') {
        let port: u64 = port.parse().unwrap_or_else(|_| {
          panic!(
            "pact-janus: '{}' is not an address, <host>:<port>",
            config.address
          )
        });
        options = json!({ "host": host.trim_start_matches('[').trim_end_matches(']'), "port": port });
      }
    }
    let session = Session::open(&pact.consumer().name, &pact.provider().name, output_dir);
    let started = session.call(
      "consumer-session/start-transport",
      json!({ "session": session.id, "transport": "http", "options": options }),
    );
    let base = started["endpoint"]["base-url"].as_str().unwrap_or_default();
    let url = base
      .parse()
      .unwrap_or_else(|_| panic!("pact-janus: the mock's URL '{base}' is not a URL"));
    let specification = calls::specification(pact.specification_version());
    let armed = pact
      .interactions()
      .iter()
      .map(|interaction| {
        let steps = calls::http(interaction.as_ref()).unwrap_or_else(|e| panic!("pact-janus: {e}"));
        session.add(specification, steps, interaction.description()).0
      })
      .collect();
    Box::new(ValidatingHttpMockServer { url, session, armed })
  }

  /// Reports the test's verdict for every armed variant, then has the engine write the contract.
  /// Answers what the mock found wanting, as pact_consumer says it, when it found anything.
  fn finish(&mut self) -> Result<(), String> {
    let failed = std::thread::panicking();
    let mut problems = String::new();
    for armed in &self.armed {
      let result = self
        .session
        .report(armed, failed.then_some("the test panicked"))?;
      for mismatch in result["mismatches"].as_array().into_iter().flatten() {
        let at = match (mismatch["path"].as_str(), mismatch["at"].as_str()) {
          (Some(path), Some(at)) => format!("{path} ({at}): "),
          (Some(path), None) => format!("{path}: "),
          _ => String::new(),
        };
        let message = mismatch["message"].as_str().unwrap_or_default();
        problems.push_str(&format!(
          "\n  - request '{}':\n\n    - {at}{message}\n",
          armed.description
        ));
      }
      if result["status"] == "not-exercised" || result["exercised"] == false {
        problems.push_str(&format!(
          "\n  - request '{}' expected, but never occurred\n",
          armed.description
        ));
      }
    }
    let written = self.session.finalise()?;
    if !problems.is_empty() {
      return Err(format!(
        "Mock server {} failed verification:\n{problems}",
        self.session.name()
      ));
    }
    if !failed && !written {
      return Err(format!(
        "The engine withheld the contract between {}",
        self.session.name()
      ));
    }
    Ok(())
  }
}

impl ValidatingMockServer for ValidatingHttpMockServer {
  fn url(&self) -> Url {
    self.url.clone()
  }

  fn path(&self, path: &str) -> Url {
    self.url.join(path).expect("could not parse URL")
  }
}

impl Drop for ValidatingHttpMockServer {
  fn drop(&mut self) {
    if let Err(message) = self.finish() {
      crate::util::panic_or_print_error(&message);
    }
  }
}
