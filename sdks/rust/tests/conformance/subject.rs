//! A case with a subject (conformance/README.md §3.1, ADR 0076 decision 5): a test written in Rust,
//! beside the case, run as a user's test runs, by `cargo test` in a crate of its own that depends on
//! this SDK, in a process of its own. Its expectation is the case's. A facade's subject depends on the
//! facades as a suite that moved to them does, `pact_consumer = { package = "pact_janus_consumer" }` and
//! `pact_verifier = { package = "pact_janus_verifier" }` (ADR 0132), and
//! writes its contracts where pact_consumer wrote its pacts, `PACT_OUTPUT_DIR`, one directory for all of
//! a case's tests (ADR 0129).
//!
//! Each of the subject's tests is compiled as a test target of its own, with the rest of the file
//! beside it, because in Rust a call can be refused by the compiler: a test whose call does not
//! compile fails, with the compiler's error as its message, and the others still run. That is how a
//! case that a call fails reads in a language whose refusal is a type error (STYLE.md, "Refusals").

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::cases::Case;
use crate::runner::{engine_command, tempdir};

/// The test a case names `patternWithFlags`, as a Rust function names it: `pattern_with_flags`.
fn rust_name(name: &str) -> String {
  let mut snake = String::new();
  for c in name.chars() {
    if c.is_uppercase() {
      snake.push('_');
      snake.extend(c.to_lowercase());
    } else {
      snake.push(c);
    }
  }
  snake
}

/// What one test did: passed, or failed with what it said.
struct Ran {
  passed: bool,
  said: String,
}

pub fn run(case: &Case, failures: &mut Vec<String>) {
  let Some(subject) = case.subject() else {
    // Every language that runs the corpus has a subject for a case with subjects (README §3.1).
    return failures.push(format!("the case has no '{}' subject", crate::cases::LANGUAGE));
  };
  let source = std::fs::read_to_string(&subject).unwrap_or_else(|e| panic!("{}: {e}", subject.display()));
  let file = syn::parse_file(&source).unwrap_or_else(|e| panic!("{}: not Rust: {e}", subject.display()));
  let is_test = |item: &syn::Item| matches!(item, syn::Item::Fn(f) if f.attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| s.ident == "test")));
  let shared: Vec<syn::Item> = file.items.iter().filter(|item| !is_test(item)).cloned().collect();
  let tests: BTreeMap<String, syn::Item> = file
    .items
    .iter()
    .filter(|item| is_test(item))
    .map(|item| match item {
      syn::Item::Fn(f) => (f.sig.ident.to_string(), item.clone()),
      _ => unreachable!(),
    })
    .collect();

  let project = scratch_project();
  let stem = subject
    .file_stem()
    .and_then(|s| s.to_str())
    .expect("a subject's name")
    .replace('-', "_");
  let tests_dir = project.join("tests");
  let _ = std::fs::remove_dir_all(&tests_dir);
  std::fs::create_dir_all(&tests_dir).expect("the subject's tests");
  for (name, test) in &tests {
    let mut items = shared.clone();
    items.push(test.clone());
    let unit = syn::File {
      shebang: None,
      attrs: file.attrs.clone(),
      items,
    };
    std::fs::write(
      tests_dir.join(format!("{stem}__{name}.rs")),
      prettyplease::unparse(&unit),
    )
    .expect("a test target");
  }

  let expected = case.get("expect");
  let mut order: Vec<String> = expected["tests"]
    .as_array()
    .into_iter()
    .flatten()
    .map(|t| rust_name(t["test"].as_str().unwrap_or_default()))
    .filter(|name| tests.contains_key(name))
    .collect();
  let unnamed: Vec<String> = tests
    .keys()
    .filter(|name| !order.contains(name))
    .cloned()
    .collect();
  order.extend(unnamed);
  let contracts = tempdir();
  let ran = build_and_run(&project, &stem, order.iter(), &contracts, failures);
  if expected.get("contracts").is_some() {
    crate::framework::check_contracts(case, &contracts, failures);
    crate::runner::record_files(case, &contracts);
  }
  let _ = std::fs::remove_dir_all(&contracts);
  let mut output = String::new();
  for (name, result) in &ran {
    output.push_str(&format!("== {name}\n{}\n", result.said));
  }

  let named: Vec<String> = expected["tests"]
    .as_array()
    .into_iter()
    .flatten()
    .map(|t| rust_name(t["test"].as_str().unwrap_or_default()))
    .collect();
  for test in expected["tests"].as_array().into_iter().flatten() {
    let name = rust_name(test["test"].as_str().unwrap_or_default());
    let Some(result) = ran.get(&name) else {
      failures.push(format!("the subject has no test '{name}'"));
      continue;
    };
    match test.get("fails").and_then(Value::as_array) {
      None if !result.passed => failures.push(format!(
        "'{name}' failed, and the case expects it to pass:\n{}",
        result.said
      )),
      Some(_) if result.passed => failures.push(format!("'{name}' passed, and the case expects it to fail")),
      Some(strings) => {
        for wanted in strings.iter().filter_map(Value::as_str) {
          if !result.said.contains(wanted) {
            failures.push(format!(
              "'{name}' failed without saying '{wanted}':\n{}",
              result.said
            ));
          }
        }
      }
      None => {}
    }
  }
  for name in tests.keys().filter(|name| !named.contains(name)) {
    failures.push(format!("the subject has a test the case does not name: '{name}'"));
  }
  for wanted in expected["engine-log"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
  {
    if !output.contains(wanted) {
      failures.push(format!("the run's log does not say '{wanted}':\n{output}"));
    }
  }
}

/// A crate depending on this SDK, as a user's does, in the SDK's target directory: built once, and
/// again only for what changed. Its own target directory, since the one running this test is locked.
fn scratch_project() -> PathBuf {
  let sdk = Path::new(env!("CARGO_MANIFEST_DIR"));
  let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| sdk.join("target"), PathBuf::from);
  let project = target.join("conformance-subjects");
  std::fs::create_dir_all(project.join("src")).expect("the subjects' crate");
  let manifest = format!(
    r#"[package]
name = "conformance-subjects"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[dev-dependencies]
pact_janus = {{ path = {sdk:?} }}
pact_consumer = {{ package = "pact_janus_consumer", path = {consumer:?} }}
pact_verifier = {{ package = "pact_janus_verifier", path = {verifier:?} }}
bytes = "1"
pact_models = "1.3"
regex = "1"
serde_json = "1"
tokio = {{ version = "1", features = ["rt", "macros"] }}
tracing-subscriber = {{ version = "0.3", features = ["env-filter", "fmt"] }}
ureq = {{ version = "3", default-features = false }}
"#,
    sdk = sdk.to_string_lossy(),
    consumer = sdk.join("consumer").to_string_lossy(),
    verifier = sdk.join("verifier").to_string_lossy()
  );
  std::fs::write(project.join("Cargo.toml"), manifest).expect("the subjects' manifest");
  std::fs::write(project.join("src/lib.rs"), "").expect("the subjects' library");
  // The SDK's own lockfile, so what a subject builds against is what the SDK's tests did.
  std::fs::copy(sdk.join("Cargo.lock"), project.join("Cargo.lock")).expect("the SDK's lockfile");
  project
}

/// Builds every test target, then runs each that compiled, in a directory of its own with the engine
/// the live cases run. A target that did not compile failed, with the compiler's error.
fn build_and_run<'a>(
  project: &Path,
  stem: &str,
  tests: impl Iterator<Item = &'a String>,
  contracts: &Path,
  failures: &mut Vec<String>,
) -> BTreeMap<String, Ran> {
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let built = Command::new(&cargo)
    .args([
      "build",
      "--tests",
      "--offline",
      "--keep-going",
      "--message-format=json-render-diagnostics",
    ])
    .current_dir(project)
    .env_remove("CARGO_TARGET_DIR")
    .output()
    .expect("cargo build --tests");
  let mut executables = BTreeMap::new();
  let mut errors: BTreeMap<String, String> = BTreeMap::new();
  for line in String::from_utf8_lossy(&built.stdout).lines() {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
      continue;
    };
    let target = message["target"]["name"].as_str().unwrap_or_default().to_string();
    match message["reason"].as_str() {
      Some("compiler-artifact") => {
        if let Some(exe) = message["executable"].as_str() {
          executables.insert(target, PathBuf::from(exe));
        }
      }
      Some("compiler-message") if message["message"]["level"] == "error" => {
        let rendered = message["message"]["rendered"].as_str().unwrap_or_default();
        errors.entry(target).or_default().push_str(rendered);
      }
      _ => {}
    }
  }
  let stderr = String::from_utf8_lossy(&built.stderr);
  let mut ran = BTreeMap::new();
  for name in tests {
    let target = format!("{stem}__{name}");
    let Some(exe) = executables.get(&target) else {
      let said = errors.get(&target).cloned().unwrap_or_else(|| stderr.to_string());
      ran.insert(
        name.clone(),
        Ran {
          passed: false,
          said: format!("it did not compile:\n{said}"),
        },
      );
      continue;
    };
    let dir = tempdir();
    let output = Command::new(exe)
      .args(["--exact", name, "--test-threads=1"])
      .current_dir(&dir)
      .env("JANUS_ENGINE", engine_command())
      .env("PACT_OUTPUT_DIR", contracts)
      .env_remove("RUST_LOG")
      .output()
      .expect("a subject's test");
    let said = format!(
      "{}{}",
      String::from_utf8_lossy(&output.stdout),
      String::from_utf8_lossy(&output.stderr)
    );
    ran.insert(
      name.clone(),
      Ran {
        passed: output.status.success() && said.contains("1 passed"),
        said,
      },
    );
    let _ = std::fs::remove_dir_all(dir);
  }
  if executables.is_empty() && errors.is_empty() {
    failures.push(format!("cargo built none of the subject's tests:\n{stderr}"));
  }
  ran
}
