//! A framework case (conformance/README.md §3.2, ADR 0078): each of its subjects for a Rust framework
//! is a test file, `#[test]` or `#[tokio::test]`, run as a user's runs, by `cargo test` in a crate of
//! its own that depends on this SDK, with the crate's directory as the tests' working directory. What
//! libtest printed says how each test ended, and what the process wrote beyond its tests is the suite's
//! own failure (ADR 0127). Every run of one case writes the same contract, and its digest goes in the
//! report. This file decides nothing a case means: what the test harness prints is the harness's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::cases::{Case, LANGUAGE, read, suite_root};
use crate::runner::{check_content, engine_command};

/// How one test ended: passed, or failed with what its section of the output says.
struct Ran {
  error: Option<String>,
}

/// What one `cargo test` of a subject did.
struct Run {
  tests: BTreeMap<String, Ran>,
  suite: Option<String>,
  stdout: String,
  stderr: String,
  passed: bool,
}

/// Runs each of the case's subjects for a Rust framework; the digest of the contract they wrote.
pub fn run(case: &Case, failures: &mut Vec<String>) -> Option<String> {
  let frameworks = read(&suite_root().join("frameworks.json"));
  let subjects: Vec<(String, String)> = case.document["subjects"]
    .as_object()
    .into_iter()
    .flatten()
    .filter(|(framework, _)| frameworks["frameworks"][framework.as_str()]["language"] == LANGUAGE)
    .filter_map(|(framework, file)| Some((framework.clone(), file.as_str()?.to_string())))
    .collect();
  if subjects.is_empty() {
    failures.push("the case has no subject for a framework of this language".to_string());
    return None;
  }
  let mut digests = BTreeMap::new();
  for (framework, file) in &subjects {
    let mut own = Vec::new();
    let project = project(case, framework, file);
    if let Some(run) = cargo_test(&project, file, &mut own) {
      check_run(case, &run, &mut own);
      check_contracts(case, &project.join("contracts"), &mut own);
      for (name, digest) in contract_digests(&project.join("contracts")) {
        digests.insert(format!("{framework} {name}"), digest);
      }
    }
    failures.extend(own.into_iter().map(|line| format!("[{framework}] {line}")));
  }
  // ADR 0078 decision 4: one case's subjects write one contract, whichever framework ran them.
  let mut distinct: Vec<&String> = digests.values().collect();
  distinct.sort();
  distinct.dedup();
  if distinct.len() > 1 {
    failures.push(format!("the frameworks wrote different contracts: {digests:?}"));
  }
  (distinct.len() == 1).then(|| distinct[0].clone())
}

/// The case's name for a test, as a Rust function names it: `gets an order` is `gets_an_order`.
fn rust_name(test: &str) -> String {
  test
    .chars()
    .map(|c| {
      if c.is_alphanumeric() {
        c.to_ascii_lowercase()
      } else {
        '_'
      }
    })
    .collect()
}

/// A crate of its own for the subject, as a user's is, with the case's `project` files in it. Every
/// subject's crate builds into one target directory beside them, so each builds only its own test.
fn project(case: &Case, framework: &str, file: &str) -> PathBuf {
  let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
  let root = frameworks_dir();
  let name = case.id.trim_start_matches("framework/");
  let project = root.join(format!("{name}-{framework}"));
  let _ = std::fs::remove_dir_all(&project);
  std::fs::create_dir_all(project.join("src")).expect("the subject's crate");
  std::fs::create_dir_all(project.join("tests")).expect("the subject's tests");
  let manifest = format!(
    r#"[package]
name = "framework-subject"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[dev-dependencies]
pact_janus = {{ path = {sdk:?} }}
serde_json = "1"
ureq = {{ version = "3", default-features = false }}
tokio = {{ version = "1", features = ["rt", "rt-multi-thread", "macros", "net"] }}
axum = {{ version = "0.8", default-features = false, features = ["tokio", "http1", "json"] }}
reqwest = {{ version = "0.13", default-features = false, features = ["json"] }}
"#,
    sdk = sdk.to_string_lossy()
  );
  std::fs::write(project.join("Cargo.toml"), manifest).expect("the subject's manifest");
  std::fs::write(project.join("src/lib.rs"), "").expect("the subject's library");
  // The SDK's own lockfile, so what a subject builds against is what the SDK's tests did.
  std::fs::copy(sdk.join("Cargo.lock"), project.join("Cargo.lock")).expect("the SDK's lockfile");
  std::fs::copy(
    suite_root().join("cases").join(&case.category).join(file),
    project.join("tests").join(file),
  )
  .expect("the subject");
  for (path, content) in case.document["project"].as_object().into_iter().flatten() {
    let at = project.join(path);
    std::fs::create_dir_all(at.parent().expect("a project file's directory")).expect("its directory");
    let text = match content {
      Value::String(text) => text.clone(),
      other => format!("{}\n", serde_json::to_string_pretty(other).expect("JSON")),
    };
    std::fs::write(at, text).expect("a project file");
  }
  project
}

/// Where the subjects' crates go: in the SDK's target directory, with a target directory of their own,
/// since the one running this test is locked.
fn frameworks_dir() -> PathBuf {
  let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
  std::env::var_os("CARGO_TARGET_DIR")
    .map_or_else(|| sdk.join("target"), PathBuf::from)
    .join("conformance-frameworks")
}

/// Builds the subject's test, then runs it with `cargo test`, showing each test's output as a user
/// does to see a passing test's (`--show-output`), with the engine the live cases run.
fn cargo_test(project: &Path, file: &str, failures: &mut Vec<String>) -> Option<Run> {
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let target = file.trim_end_matches(".rs");
  let command = |args: &[&str]| {
    let mut command = Command::new(&cargo);
    command
      .args(["test", "--offline", "--test", target])
      .args(args)
      .current_dir(project)
      .env("CARGO_TARGET_DIR", frameworks_dir().join("target"))
      .env("JANUS_ENGINE", engine_command())
      // What cargo prints is read here, so it is plain text whatever the run's terminal asks for:
      // CI's `CARGO_TERM_COLOR=always` wraps cargo's own lines in escapes `suite` would not know.
      .env("CARGO_TERM_COLOR", "never")
      .env_remove("RUST_LOG");
    command
  };
  let built = command(&["--no-run"]).output().expect("cargo test --no-run");
  if !built.status.success() {
    failures.push(format!(
      "the subject did not build:\n{}",
      String::from_utf8_lossy(&built.stderr)
    ));
    return None;
  }
  let ran = command(&["--", "--show-output"]).output().expect("cargo test");
  let stdout = String::from_utf8_lossy(&ran.stdout).to_string();
  let stderr = String::from_utf8_lossy(&ran.stderr).to_string();
  Some(Run {
    tests: tests(&stdout),
    suite: suite(&stderr),
    passed: ran.status.success(),
    stdout,
    stderr,
  })
}

/// Each test libtest ran, by its `test <name> ... ok|FAILED` line, a failed one with its own section of
/// the output (`---- <name> stdout ----`), where its panic or returned error is.
fn tests(stdout: &str) -> BTreeMap<String, Ran> {
  let mut sections: BTreeMap<String, String> = BTreeMap::new();
  let mut current: Option<String> = None;
  for line in stdout.lines() {
    if let Some(name) = line
      .strip_prefix("---- ")
      .and_then(|l| l.strip_suffix(" stdout ----"))
    {
      current = Some(name.to_string());
      continue;
    }
    if line == "failures:" || line == "successes:" {
      current = None;
    }
    if let Some(name) = &current {
      let section = sections.entry(name.clone()).or_default();
      section.push_str(line);
      section.push('\n');
    }
  }
  stdout
    .lines()
    .filter_map(|line| {
      let (name, outcome) = line.strip_prefix("test ")?.split_once(" ... ")?;
      let error = match outcome {
        "ok" => None,
        _ => Some(sections.get(name).cloned().unwrap_or_else(|| outcome.to_string())),
      };
      Some((name.to_string(), Ran { error }))
    })
    .collect()
}

/// What the run wrote to standard error that is not cargo's own: the test process's, beyond its tests.
fn suite(stderr: &str) -> Option<String> {
  let cargo_says = |line: &str| {
    let word = line.trim_start().split(' ').next().unwrap_or_default();
    matches!(word, "Finished" | "Running" | "Compiling" | "Blocking")
      || line.starts_with("error: test failed, to rerun pass")
  };
  let own: Vec<&str> = stderr.lines().filter(|line| !cargo_says(line)).collect();
  let own = own.join("\n");
  (!own.trim().is_empty()).then(|| own.trim().to_string())
}

/// The run against the case's `tests`, `suite` and `output`, and the run's exit status against both.
fn check_run(case: &Case, run: &Run, failures: &mut Vec<String>) {
  let expected = case.get("expect");
  let wanted: Vec<&Value> = expected["tests"].as_array().into_iter().flatten().collect();
  let names: Vec<String> = wanted
    .iter()
    .map(|t| rust_name(t["test"].as_str().unwrap_or_default()))
    .collect();
  for name in run.tests.keys().filter(|name| !names.contains(name)) {
    failures.push(format!("the subject has a test '{name}' the case does not name"));
  }
  for (test, name) in wanted.iter().zip(&names) {
    let Some(ran) = run.tests.get(name) else {
      failures.push(format!(
        "libtest ran no test '{name}'; it ran {:?}\n{}",
        run.tests.keys().collect::<Vec<_>>(),
        run.stdout
      ));
      continue;
    };
    match (test.get("fails").and_then(Value::as_array), &ran.error) {
      (None, Some(error)) => failures.push(format!(
        "'{name}' failed, and the case expects it to pass:\n{error}"
      )),
      (Some(fails), None) => failures.push(format!(
        "'{name}' passed, and the case expects it to fail with {fails:?}"
      )),
      (Some(fails), Some(error)) => {
        for part in fails
          .iter()
          .filter_map(Value::as_str)
          .filter(|part| !error.contains(part))
        {
          failures.push(format!("'{name}' failed without saying '{part}':\n{error}"));
        }
      }
      (None, None) => {}
    }
  }
  match (expected["suite"]["fails"].as_array(), &run.suite) {
    (None, Some(suite)) => failures.push(format!("the subject failed, beyond its tests:\n{suite}")),
    (Some(fails), None) => failures.push(format!(
      "the subject did not fail beyond its tests, and the case expects it to, with {fails:?}"
    )),
    (Some(fails), Some(suite)) => {
      for part in fails
        .iter()
        .filter_map(Value::as_str)
        .filter(|part| !suite.contains(part))
      {
        failures.push(format!("the subject failed without saying '{part}':\n{suite}"));
      }
    }
    (None, None) => {}
  }
  for (stream, parts) in expected["output"].as_object().into_iter().flatten() {
    let text = if stream == "stdout" {
      &run.stdout
    } else {
      &run.stderr
    };
    for part in parts.as_array().into_iter().flatten().filter_map(Value::as_str) {
      if !text.contains(part) {
        failures.push(format!("the run's {stream} does not hold '{part}':\n{text}"));
      }
    }
  }
  // A failed test or suite fails the run, as a CI job sees it: by cargo's exit status.
  let should_fail = expected["suite"]["fails"].is_array() || wanted.iter().any(|t| t.get("fails").is_some());
  if should_fail == run.passed {
    failures.push(format!(
      "cargo test {}, and the case expects the run to {}",
      if run.passed { "passed" } else { "failed" },
      if should_fail { "fail" } else { "pass" }
    ));
  }
}

/// Each contract the case names, in the project's `contracts`: written or not, and its content.
pub fn check_contracts(case: &Case, dir: &Path, failures: &mut Vec<String>) {
  for (name, wanted) in case.get("expect")["contracts"].as_object().into_iter().flatten() {
    let text = std::fs::read_to_string(dir.join(name)).ok();
    match (wanted["written"].as_bool(), &text) {
      (Some(false), Some(_)) => {
        failures.push(format!("{name} was written, and the case expects it not to be"))
      }
      (Some(true) | None, None) => failures.push(format!("{name} was not written")),
      _ => {}
    }
    if let (Some(content), Some(text)) = (wanted.get("content"), &text) {
      let document: Option<Value> = serde_json::from_str(text).ok();
      check_content(content, document.as_ref(), name, failures);
    }
  }
}

/// Each contract file the run wrote, by name, as the SHA-256 of its bytes.
fn contract_digests(dir: &Path) -> Vec<(String, String)> {
  let mut digests: Vec<(String, String)> = std::fs::read_dir(dir)
    .into_iter()
    .flatten()
    .filter_map(|entry| {
      let path = entry.ok()?.path();
      let name = path.file_name()?.to_str()?.to_string();
      name.ends_with(".json").then(|| {
        let bytes = std::fs::read(&path).expect("a contract");
        (name, format!("{:x}", Sha256::digest(&bytes)))
      })
    })
    .collect();
  digests.sort();
  digests
}
