//! The SDK conformance suite (plan task 6.4, SDK spec §7, ADR 0017), run in Rust: every case under
//! `conformance/cases` this SDK runs, against this SDK, and the `live` ones against the engine
//! `JANUS_ENGINE` names (built from this tree when it names none). The cases are the files every
//! other SDK's driver runs; what is Rust's here is only how the DSL is spelled (`dsl.rs`).
//!
//! The run writes a report the suite checker reads (`target/conformance/rust.json`, or
//! `JANUS_CONFORMANCE_REPORT`), so "this SDK is conformant" is a claim the build makes. The provider
//! side is S6.1a3's: until it is built, the report says which primitives this SDK does not implement,
//! and the checker holds it to every case that covers none of them (ADR 0125).

mod cases;
mod compare;
mod dsl;
mod report;
mod runner;
mod scripted;
mod subject;

/// The primitives this SDK does not implement yet (staged plan S6.1a3): the provider side.
pub const NOT_IMPLEMENTED: &[&str] = &[
  "verifier",
  "state-handler",
  "request-filter",
  "message-producer",
  "verify",
  "shape-recorder",
  "observe",
  "observe-message",
  "finish-recording",
];

#[test]
fn the_sdk_conformance_suite() {
  let cases = cases::load_cases();
  let not_run = cases::primitives_of_ids();
  let mut results = Vec::new();
  for case in &cases {
    if !cases::implemented(case, &not_run) {
      continue;
    }
    let result = runner::run_case(case);
    eprintln!("{} {}", if result.passed() { "✓" } else { "✗" }, result.id);
    results.push(result);
  }
  let file = report::write(&results);
  let failed: Vec<String> = results
    .iter()
    .filter(|r| !r.passed())
    .map(|r| {
      format!(
        "✗ {}\n    {}",
        r.id,
        r.detail.as_deref().unwrap_or_default().replace('\n', "\n    ")
      )
    })
    .collect();
  assert!(
    failed.is_empty(),
    "{} of {} conformance cases failed (report: {}):\n{}",
    failed.len(),
    results.len(),
    file.display(),
    failed.join("\n")
  );
}
