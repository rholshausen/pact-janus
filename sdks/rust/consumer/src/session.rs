//! An engine session between one consumer and one provider, as a mock server and a message iterator
//! open one (ADR 0129 decision 4): each interaction added as the calls pact_consumer's builders stand
//! for and its one variant armed, the test's verdict reported for each, and the contract merged into
//! its file.

use std::env;
use std::path::{Path, PathBuf};

use pact_janus::__facade::Engine;
use serde_json::{Value, json};

/// An interaction added to the session: its handle, its variant and its description.
pub(crate) struct Added {
  pub(crate) handle: String,
  pub(crate) variant: String,
  pub(crate) description: String,
}

pub(crate) struct Session {
  engine: Engine,
  pub(crate) id: String,
  consumer: String,
  provider: String,
  output_dir: Option<PathBuf>,
}

impl Session {
  /// Starts the engine and opens a session for `consumer` and `provider`.
  pub(crate) fn open(consumer: &str, provider: &str, output_dir: Option<PathBuf>) -> Session {
    let engine = Engine::start().unwrap_or_else(|e| panic!("pact-janus: the engine did not start: {e}"));
    let mut config = json!({ "consumer": { "name": consumer }, "provider": { "name": provider } });
    // The bridge loads a plugin the pact names, as `using_plugin` loaded it in pact_consumer (ADR 0131).
    if let Some(bridge) = pact_janus::__facade::plugin_bridge() {
      config["plugin-bridge"] = bridge;
    }
    let created = call(&engine, "consumer-session/create", json!({ "config": config }));
    Session {
      id: created["session"].as_str().unwrap_or_default().to_string(),
      engine,
      consumer: consumer.to_string(),
      provider: provider.to_string(),
      output_dir,
    }
  }

  /// `<consumer>/<provider>`, as pact_consumer names a mock server.
  pub(crate) fn name(&self) -> String {
    format!("{}/{}", self.consumer, self.provider)
  }

  /// Makes `op`, panicking as pact_consumer does when its mock server cannot start.
  pub(crate) fn call(&self, op: &str, body: Value) -> Value {
    call(&self.engine, op, body)
  }

  /// Adds one interaction, as `steps`, printing what its conversion lost, and arms its variant.
  /// Answers it with what serving it answered.
  pub(crate) fn add(&self, specification: &str, steps: Vec<Value>, description: String) -> (Added, Value) {
    let added = self.call(
      "consumer-session/add-pact-interaction",
      json!({ "session": self.id, "pact": { "specification": specification, "steps": steps } }),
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
    let variants = self.call(
      "consumer-session/variants",
      json!({ "session": self.id, "handle": handle }),
    );
    let variant = variants["variants"][0]["id"]
      .as_str()
      .unwrap_or("base")
      .to_string();
    let served = self.call(
      "consumer-session/serve-variant",
      json!({ "session": self.id, "handle": handle, "variant": variant }),
    );
    (
      Added {
        handle,
        variant,
        description,
      },
      served,
    )
  }

  /// Reports the test's verdict for one interaction, `failed` naming why it failed, and answers the
  /// variant's result.
  pub(crate) fn report(&self, added: &Added, failed: Option<&str>) -> Result<Value, String> {
    let mut report = json!({
      "session": self.id, "handle": added.handle, "variant": added.variant,
      "status": if failed.is_some() { "failed" } else { "passed" }
    });
    if let Some(reason) = failed {
      report["reason"] = json!(reason);
    }
    let reported = self
      .engine
      .call("consumer-session/report-variant", report)
      .map_err(|e| e.to_string())?;
    Ok(reported["result"].clone())
  }

  /// Has the engine write the contract, `<consumer>-<provider>.janus.json`, in the builder's directory,
  /// else `PACT_OUTPUT_DIR`, else `target/pacts`, merged unless `PACT_OVERWRITE` is `true`, as
  /// pact_consumer writes its pact. Answers whether the engine wrote it.
  pub(crate) fn finalise(&self) -> Result<bool, String> {
    let dir = self
      .output_dir
      .clone()
      .filter(|dir| !dir.as_os_str().is_empty())
      .or_else(|| env::var_os("PACT_OUTPUT_DIR").map(PathBuf::from))
      .unwrap_or_else(|| PathBuf::from("target/pacts"));
    let path = absolute(&dir.join(format!("{}-{}.janus.json", self.consumer, self.provider)));
    let overwrite = env::var("PACT_OVERWRITE").is_ok_and(|v| v == "true");
    let finalised = self
      .engine
      .call(
        "consumer-session/finalise",
        json!({ "session": self.id, "write": { "path": path, "mode": if overwrite { "overwrite" } else { "merge" } } }),
      )
      .map_err(|e| e.to_string())?;
    Ok(!finalised["written"].is_null())
  }
}

fn call(engine: &Engine, op: &str, body: Value) -> Value {
  engine
    .call(op, body)
    .unwrap_or_else(|e| panic!("pact-janus: '{op}' failed: {e}"))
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
