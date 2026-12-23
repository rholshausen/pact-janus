//! How engine outcomes become Rust errors (STYLE.md, "The error surface"). One variant per kind of
//! failure a user has to act on differently; the engine's own words (code, category, details,
//! problems) are carried verbatim, never summarised away (SDK spec §3.2, `errors`).

use std::fmt;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::generated::protocol::{EngineError, InteractionResult, RefusedInteraction, VariantResult};
use crate::janus::Variant;
use crate::verifier::VerificationResult;

/// Everything `execute`, `finalise`, `verify`, `observe` and `finish` can fail with.
#[non_exhaustive]
pub enum Error {
  /// The engine answered an operation with an error (engine-protocol spec §10).
  Engine(Box<JanusError>),
  /// `execute` ran every selected variant, and the engine did not verify at least one.
  VariantsFailed(VariantsFailed),
  /// `finalise` wrote no contract, because the engine withheld it (ADR 0064).
  ContractWithheld(ContractWithheld),
  /// `verify` ran, and the run's status was `failed`.
  VerificationFailed(Box<VerificationFailed>),
  /// A file the SDK reads could not be read: a pact named to `verify`, before any engine is started.
  Read { path: PathBuf, error: std::io::Error },
  /// `janus-engine` could not be started or fetched: why, and how to get one.
  EngineNotStarted(String),
  /// The engine stopped answering: it exited, or broke the framing (engine-protocol spec §3.2).
  Embedding(String),
}

impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Error::Engine(error) => error.fmt(f),
      Error::VariantsFailed(failed) => failed.fmt(f),
      Error::ContractWithheld(withheld) => withheld.fmt(f),
      Error::VerificationFailed(failed) => failed.fmt(f),
      Error::Read { path, error } => write!(f, "could not read {}: {error}", path.display()),
      Error::EngineNotStarted(text) | Error::Embedding(text) => f.write_str(text),
    }
  }
}

/// The same text as `Display`: a test that returns `Result<(), Error>` prints its error's `Debug`, and
/// that is what a failing test should say. Each variant's own type keeps a derived `Debug`.
impl fmt::Debug for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

impl std::error::Error for Error {}

/// One problem the engine found in a submitted document: where, and what.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
  /// A JSON pointer into the interaction specification, e.g. `/parts/response/body`.
  pub pointer: Option<String>,
  pub message: String,
  /// Everything else the engine said about it, as it said it.
  pub details: Map<String, Value>,
}

/// A structured error from the engine (engine-protocol spec §10), carried verbatim.
#[derive(Clone, Debug)]
pub struct JanusError {
  pub code: String,
  /// Absent or unknown means `internal` (engine-protocol spec §10.2).
  pub category: String,
  pub message: String,
  pub details: Map<String, Value>,
  /// For `interaction-invalid` and `contract-invalid`: every problem the engine found.
  pub problems: Vec<Problem>,
  /// What the SDK was doing: the interaction it was adding, say.
  pub context: Option<String>,
}

impl JanusError {
  pub(crate) fn new(error: EngineError, context: Option<String>) -> JanusError {
    let problems = match error.details.get("problems") {
      Some(Value::Array(problems)) => problems
        .iter()
        .filter_map(Value::as_object)
        .map(|problem| {
          let mut details = problem.clone();
          let pointer = details
            .remove("pointer")
            .and_then(|p| p.as_str().map(str::to_string));
          let message = details
            .remove("message")
            .map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_string));
          Problem {
            pointer,
            message: message.unwrap_or_default(),
            details,
          }
        })
        .collect(),
      _ => Vec::new(),
    };
    JanusError {
      code: error.code,
      category: error.category.unwrap_or_else(|| "internal".to_string()),
      message: error.message,
      details: error.details,
      problems,
      context,
    }
  }
}

impl fmt::Display for JanusError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Some(context) = &self.context {
      write!(f, "{context}: ")?;
    }
    write!(f, "{} [{}]", self.message, self.code)?;
    for problem in &self.problems {
      write!(
        f,
        "\n  {}: {}",
        problem.pointer.as_deref().unwrap_or("(document)"),
        problem.message
      )?;
    }
    Ok(())
  }
}

impl std::error::Error for JanusError {}

/// One variant the engine did not verify: its closure failed, or the engine found it failed or unexercised.
#[derive(Clone, Debug)]
pub struct VariantFailure {
  pub variant: Variant,
  /// The variant's result, as the engine answered the closure's report (ADR 0064).
  pub result: VariantResult,
  /// What the closure failed with, as text, when it failed: its error, or its panic's message.
  pub cause: Option<String>,
}

/// `execute` ran every selected variant, and the engine did not verify at least one.
#[derive(Clone, Debug)]
pub struct VariantsFailed {
  pub interaction: String,
  pub failures: Vec<VariantFailure>,
  /// How many variants the engine selected.
  pub selected: usize,
}

impl fmt::Display for VariantsFailed {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "{} of {} variants failed for '{}':",
      self.failures.len(),
      self.selected,
      self.interaction
    )?;
    for VariantFailure {
      variant,
      result,
      cause,
    } in &self.failures
    {
      write!(f, "\n  ✗ {}", label(variant))?;
      let said = match cause {
        Some(cause) => cause.clone(),
        None if result.status == "not-exercised" => {
          "nothing exercised the mock under this variant".to_string()
        }
        None => format!("the engine found this variant {}", result.status),
      };
      for line in said
        .lines()
        .chain(mismatch_lines(&result.mismatches).iter().map(String::as_str))
      {
        write!(f, "\n      {line}")?;
      }
    }
    Ok(())
  }
}

impl std::error::Error for VariantsFailed {}

/// `finalise` wrote no contract, because the engine withheld it: an interaction did not verify on a
/// variant it required (its request did not match, nothing exercised it, or its test failed), or the
/// engine refused an interaction the suite added (ADR 0064).
#[derive(Clone, Debug)]
pub struct ContractWithheld {
  pub results: Vec<InteractionResult>,
  /// The interactions the engine refused when the suite added them.
  pub refused: Vec<RefusedInteraction>,
  /// The descriptions of the interactions that did not verify, then of the ones the engine refused.
  pub interactions: Vec<String>,
}

impl ContractWithheld {
  pub(crate) fn new(
    results: Vec<InteractionResult>,
    refused: Vec<RefusedInteraction>,
    description: impl Fn(&str) -> Option<String>,
  ) -> ContractWithheld {
    let failed = results.iter().filter(|r| r.status != "verified");
    let interactions = failed
      .map(|r| description(&r.handle).unwrap_or_else(|| r.handle.clone()))
      .chain(refused.iter().map(|r| {
        r.description
          .clone()
          .unwrap_or_else(|| "an interaction".to_string())
      }))
      .collect();
    ContractWithheld {
      results,
      refused,
      interactions,
    }
  }
}

impl fmt::Display for ContractWithheld {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("No contract written:")?;
    let mut names = self.interactions.iter();
    for result in self.results.iter().filter(|r| r.status != "verified") {
      write!(
        f,
        "\n  {}: {}",
        names.next().map_or("", String::as_str),
        result.status
      )?;
      for variant in result.variants.iter().filter(|v| v.status != "verified") {
        write!(f, "\n    ✗ {}: {}", variant.variant, variant.status)?;
        let reason = variant.test.as_ref().and_then(|t| t.reason.as_ref());
        for line in reason
          .map(|r| format!("its test failed: {r}"))
          .into_iter()
          .chain(mismatch_lines(&variant.mismatches))
        {
          write!(f, "\n        {line}")?;
        }
      }
    }
    for refusal in &self.refused {
      write!(
        f,
        "\n  {}: refused, {} [{}]",
        names.next().map_or("", String::as_str),
        refusal.message,
        refusal.code
      )?;
    }
    Ok(())
  }
}

impl std::error::Error for ContractWithheld {}

/// `verify`'s run failed: its result, and each failed result that is not pending (behavioural spec 'verify').
/// Its text also says why a run ended early.
#[derive(Clone, Debug)]
pub struct VerificationFailed {
  pub result: VerificationResult,
  pub failures: Vec<Map<String, Value>>,
}

impl VerificationFailed {
  pub(crate) fn new(result: VerificationResult) -> VerificationFailed {
    let failures = result
      .results
      .iter()
      .filter(|r| {
        r.get("status").and_then(Value::as_str) == Some("failed")
          && r.get("pending") != Some(&Value::Bool(true))
      })
      .cloned()
      .collect();
    VerificationFailed { result, failures }
  }
}

impl fmt::Display for VerificationFailed {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("The provider verification failed")?;
    let ended = ended(&self.result.summary);
    if !self.failures.is_empty() || !ended.is_empty() {
      f.write_str(":")?;
    }
    for failure in &self.failures {
      let interaction = &failure["interaction"];
      let described = interaction["description"]
        .as_str()
        .map_or_else(|| interaction.to_string(), str::to_string);
      write!(f, "\n  ✗ {described} ({})", text(&failure["variant"]))?;
      // Why it was never compared, or a hook that failed it: a handler's own error, after which it was.
      if let Some(error) = failure.get("error").filter(|error| error.is_object()) {
        let hook = failure.get("hook").and_then(Value::as_str);
        let hook = hook.map_or_else(String::new, |hook| format!("{hook}: "));
        write!(f, "\n      {hook}{}", reason(error))?;
      }
      let mismatches: Vec<Map<String, Value>> = failure
        .get("mismatches")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_object().cloned())
        .collect();
      for line in mismatch_lines(&mismatches) {
        write!(f, "\n      {line}")?;
      }
    }
    for line in ended {
      write!(f, "\n  {line}")?;
    }
    Ok(())
  }
}

impl std::error::Error for VerificationFailed {}

/// Why a run ended before it was done: the engine's error, or the hook that aborted it. No result says so.
fn ended(summary: &Map<String, Value>) -> Vec<String> {
  let object = |member: &str| summary.get(member).filter(|value| value.is_object());
  let mut lines: Vec<String> = object("error").map(reason).into_iter().collect();
  if let Some(aborted) = object("aborted") {
    let why = match &aborted["error"] {
      error @ Value::Object(_) => format!(": {}", reason(error)),
      _ => String::new(),
    };
    lines.push(format!(
      "The run was aborted by the '{}' hook at {}{why}",
      text(&aborted["hook"]),
      text(&aborted["point"])
    ));
  }
  lines
}

fn reason(error: &Value) -> String {
  let code = error.get("code").map(|code| format!("[{}]", text(code)));
  let said = error.get("message").map(text).into_iter().chain(code);
  said.collect::<Vec<String>>().join(" ")
}

fn mismatch_lines(mismatches: &[Map<String, Value>]) -> Vec<String> {
  mismatches
    .iter()
    .map(|m| {
      let path = m.get("path").map(|p| format!("{} ", text(p))).unwrap_or_default();
      let message = m
        .get("message")
        .map_or_else(|| Value::Object(m.clone()).to_string(), text);
      format!("{path}{message}")
    })
    .collect()
}

/// A JSON string as itself, anything else as its JSON text.
pub(crate) fn text(value: &Value) -> String {
  value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// `label (id)`, or just the id when the engine gave no separate label.
fn label(variant: &Variant) -> String {
  if variant.label() == variant.id() {
    variant.id().to_string()
  } else {
    format!("{} ({})", variant.label(), variant.id())
  }
}
