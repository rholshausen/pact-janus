//! The conformance report this SDK produces (conformance/README.md §5): one entry per case it ran,
//! and the primitives it does not implement, which the checker reads to decide whether Rust passed
//! every case that is Rust's to run.

use std::path::PathBuf;

use serde_json::{Value, json};

pub struct CaseResult {
  pub id: String,
  pub covers: Vec<String>,
  pub detail: Option<String>,
  /// A live case's written contract, as the SHA-256 of its bytes: the checker compares it across SDKs (ADR 0063).
  pub contract_sha256: Option<String>,
}

impl CaseResult {
  pub fn passed(&self) -> bool {
    self.detail.is_none()
  }
}

pub fn write(cases: &[CaseResult]) -> PathBuf {
  let file = std::env::var_os("JANUS_CONFORMANCE_REPORT")
    .filter(|f| !f.is_empty())
    .map_or_else(
      || crate::cases::repo_root().join("target/conformance/rust.json"),
      PathBuf::from,
    );
  let entries: Vec<Value> = cases
    .iter()
    .map(|case| {
      let mut entry = json!({ "id": case.id, "status": if case.passed() { "passed" } else { "failed" }, "covers": case.covers });
      if let Some(detail) = &case.detail {
        entry["detail"] = Value::from(detail.clone());
      }
      if let Some(digest) = &case.contract_sha256 {
        entry["contract-sha256"] = Value::from(digest.clone());
      }
      entry
    })
    .collect();
  let report = json!({
    "$format": "janus-conformance-report/1",
    "sdk": {
      "name": "pact-janus-rust",
      "version": env!("CARGO_PKG_VERSION"),
      "language": crate::cases::LANGUAGE,
      "not-implemented": crate::NOT_IMPLEMENTED,
    },
    "cases": entries,
  });
  if let Some(dir) = file.parent() {
    std::fs::create_dir_all(dir).expect("the report's directory");
  }
  std::fs::write(
    &file,
    format!("{}\n", serde_json::to_string_pretty(&report).expect("JSON")),
  )
  .expect("the report");
  file
}
