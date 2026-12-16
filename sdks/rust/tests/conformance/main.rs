//! The SDK conformance suite (plan task 6.4, SDK spec §7, ADR 0017), run in Rust: every case under
//! `conformance/cases` this SDK runs, against this SDK, and the `live` ones against the engine
//! `JANUS_ENGINE` names, the pinned release when `JANUS_ENGINE_RELEASE` is set, or else this tree's. The cases are the files every
//! other SDK's driver runs; what is Rust's here is only how the DSL is spelled (`dsl.rs`).
//!
//! The run writes a report the suite checker reads (`target/conformance/rust.json`, or
//! `JANUS_CONFORMANCE_REPORT`), so "this SDK is conformant" is a claim the build makes. A report may
//! say which primitives its SDK does not implement, and the checker then holds it to every case that
//! covers none of them (ADR 0125); this SDK implements every one.

mod cases;
mod compare;
mod dsl;
mod framework;
mod provider;
mod recorder;
mod report;
mod runner;
mod scripted;
mod subject;

/// The primitives this SDK does not implement yet: none, since S6.1a3.
pub const NOT_IMPLEMENTED: &[&str] = &[];

/// Names the case [`PRINTING_TEST`] runs, in a process of its own.
pub const PRINTING: &str = "JANUS_CONFORMANCE_PRINTING";
/// The test that runs one provider case whose report the suite reads from standard output.
pub const PRINTING_TEST: &str = "a_provider_case_printing";

/// Runs the provider case [`PRINTING`] names, when it names one, and nothing otherwise: the case's
/// `printed` is what `verify` wrote to standard output, which a test's own output capture keeps from
/// the test, so the suite reads it from this test run in a process of its own (README §4).
#[test]
fn a_provider_case_printing() {
  let Some(id) = std::env::var_os(PRINTING) else {
    return;
  };
  let case = cases::load_cases()
    .into_iter()
    .find(|c| *c.id == *id)
    .expect("the case to print");
  provider::run(&case, &mut Vec::new());
}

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
