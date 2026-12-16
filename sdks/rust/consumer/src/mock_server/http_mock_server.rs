//! A mock server that is an engine session (ADR 0129 decision 4): each interaction added and its one
//! variant armed on the session's HTTP transport, as the JVM facade's `ProviderSession` does; and, as
//! the mock server is dropped, the test's verdict reported for each and the contract merged into its
//! file.

use std::env;
use std::path::{Path, PathBuf};

use pact_janus::__facade::Engine;
use pact_models::pact::Pact;
use serde_json::{Value, json};
use url::Url;

use crate::calls;
use crate::mock_server::{MockServerConfig, ValidatingMockServer};

/// An interaction armed on the mock: its handle, its variant and its description.
struct Armed {
  handle: String,
  variant: String,
  description: String,
}

pub(crate) struct ValidatingHttpMockServer {
  /// `<consumer>/<provider>`, as pact_consumer's message names the mock server.
  description: String,
  contract: String,
  url: Url,
  engine: Engine,
  session: String,
  armed: Vec<Armed>,
  output_dir: Option<PathBuf>,
}

/// What a call the engine refused says, as pact_consumer panics when its mock server cannot start.
fn call(engine: &Engine, op: &str, body: Value) -> Value {
  engine
    .call(op, body)
    .unwrap_or_else(|e| panic!("pact-janus: '{op}' failed: {e}"))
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
    let engine = Engine::start().unwrap_or_else(|e| panic!("pact-janus: the engine did not start: {e}"));
    let (consumer, provider) = (pact.consumer().name, pact.provider().name);
    let created = call(
      &engine,
      "consumer-session/create",
      json!({ "config": { "consumer": { "name": consumer }, "provider": { "name": provider } } }),
    );
    let session = created["session"].as_str().unwrap_or_default().to_string();
    let started = call(
      &engine,
      "consumer-session/start-transport",
      json!({ "session": session, "transport": "http", "options": options }),
    );
    let base = started["endpoint"]["base-url"].as_str().unwrap_or_default();
    let url = base
      .parse()
      .unwrap_or_else(|_| panic!("pact-janus: the mock's URL '{base}' is not a URL"));
    let specification = calls::specification(pact.specification_version());
    let mut armed = Vec::new();
    for interaction in pact.interactions() {
      let steps = calls::http(interaction.as_ref()).unwrap_or_else(|e| panic!("pact-janus: {e}"));
      let description = interaction.description();
      let added = call(
        &engine,
        "consumer-session/add-pact-interaction",
        json!({ "session": session, "pact": { "specification": specification, "steps": steps } }),
      );
      let handle = added["handle"].as_str().unwrap_or_default().to_string();
      for finding in added["findings"].as_array().into_iter().flatten() {
        if finding["kind"] == "lossy" {
          eprintln!(
            "pact-janus: '{description}' {}: {}",
            finding["path"].as_str().unwrap_or_default(),
            finding["message"].as_str().unwrap_or_default()
          );
        }
      }
      // A converted interaction's one variant is its example, `base`, as an upgraded pact's is.
      let variants = call(
        &engine,
        "consumer-session/variants",
        json!({ "session": session, "handle": handle }),
      );
      let variant = variants["variants"][0]["id"]
        .as_str()
        .unwrap_or("base")
        .to_string();
      call(
        &engine,
        "consumer-session/serve-variant",
        json!({ "session": session, "handle": handle, "variant": variant }),
      );
      armed.push(Armed {
        handle,
        variant,
        description,
      });
    }
    Box::new(ValidatingHttpMockServer {
      description: format!("{consumer}/{provider}"),
      contract: format!("{consumer}-{provider}.janus.json"),
      url,
      engine,
      session,
      armed,
      output_dir,
    })
  }

  /// Reports the test's verdict for every armed variant, then has the engine write the contract.
  /// Answers what the mock found wanting, as pact_consumer says it, when it found anything.
  fn finish(&mut self) -> Result<(), String> {
    let failed = std::thread::panicking();
    let mut problems = String::new();
    for armed in &self.armed {
      let mut report = json!({
        "session": self.session, "handle": armed.handle, "variant": armed.variant,
        "status": if failed { "failed" } else { "passed" }
      });
      if failed {
        report["reason"] = json!("the test panicked");
      }
      let reported = self
        .engine
        .call("consumer-session/report-variant", report)
        .map_err(|e| e.to_string())?;
      let result = &reported["result"];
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
    let path = absolute(&self.contract_dir().join(&self.contract));
    let overwrite = env::var("PACT_OVERWRITE").is_ok_and(|v| v == "true");
    let finalised = self
      .engine
      .call(
        "consumer-session/finalise",
        json!({ "session": self.session, "write": { "path": path, "mode": if overwrite { "overwrite" } else { "merge" } } }),
      )
      .map_err(|e| e.to_string())?;
    if !problems.is_empty() {
      return Err(format!(
        "Mock server {} failed verification:\n{problems}",
        self.description
      ));
    }
    if !failed && finalised["written"].is_null() {
      return Err(format!(
        "The engine withheld the contract between {}: {}",
        self.description, finalised["results"]
      ));
    }
    Ok(())
  }

  /// Where the contract is written: the builder's directory, else `PACT_OUTPUT_DIR`, else
  /// `target/pacts`, as pact_consumer writes its pact.
  fn contract_dir(&self) -> PathBuf {
    self
      .output_dir
      .clone()
      .filter(|dir| !dir.as_os_str().is_empty())
      .or_else(|| env::var_os("PACT_OUTPUT_DIR").map(PathBuf::from))
      .unwrap_or_else(|| PathBuf::from("target/pacts"))
  }
}

fn absolute(path: &Path) -> PathBuf {
  if path.is_absolute() {
    path.to_path_buf()
  } else {
    env::current_dir()
      .map(|dir| dir.join(path))
      .unwrap_or_else(|_| path.to_path_buf())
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
