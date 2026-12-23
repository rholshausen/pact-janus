//! The golden-corpus runner (plan task 3.7, plan-grammar spec §6): discovers every case under
//! `corpora/`, compiles and executes its `input` (and `also-compiled-from`, when present) against
//! its `values`, and reports two kinds of red that a reader must be able to tell apart (spec
//! §6.2):
//!
//! - **A `result` diff is a behaviour change** — never auto-fixed, in either mode.
//! - **A `plan.txt`/`executed.txt` diff is a snapshot** — in `accept` mode it is regenerated; in
//!   check mode (what `cargo test` and CI run) it is reported as a failure to review.
//!
//! A case may instead say its input is **refused** (`status: invalid`, spec §6.1, staged plan
//! S0.13): the engine must reject it with the `problems` the case lists, there is no plan, and so
//! there are no snapshots — all of it is assertion, and none of it is ever auto-fixed.
//!
//! [`run_case`] is the one entry point both `src/main.rs` (`cargo run -p pact_janus_corpus
//! [-- accept]`) and `tests/corpus.rs` (`cargo test -p pact_janus_corpus`) call, so the two never
//! drift into checking different things.
//!
//! [`components`] runs the other corpus under `corpora/`, the component conformance cases (spec §9.4 of
//! the component interfaces, ADR 0105), which call a component's operations rather than compile plans.

pub mod components;

use pact_janus_kernel::display::{Kind, Marked};
use pact_janus_kernel::error::Problem;
use pact_janus_kernel::interaction_spec;
use pact_janus_kernel::legacy::compile::compile_interaction;
use pact_janus_kernel::legacy::pact as legacy_pact;
use pact_janus_kernel::plan::{
  self, Assignment, CapturedValues, Mismatch, Plan, RuntimeValue, Status, TokenKind,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// --- case.json (corpus-case.schema.json) ---

#[derive(Deserialize)]
struct CaseFile {
  description: String,
  input: Input,
  values: BTreeMap<String, Value>,
  /// Representation tags for `values`, by path (plan-grammar spec §6, ADR 0036 decision 5):
  /// `base64` means the value is the base64 of an octet sequence.
  #[serde(default)]
  encoded: BTreeMap<String, String>,
  /// The slots whose octets could not be decoded, by path, with what the interpreter reports at each
  /// (plan-grammar spec §2.4, ADR 0101).
  #[serde(default)]
  undecodable: BTreeMap<String, String>,
  result: ExpectedResult,
  #[serde(rename = "also-compiled-from")]
  also_compiled_from: Option<Input>,
}

#[derive(Deserialize)]
struct Input {
  kind: String,
  spec: Option<Value>,
  pact: Option<Value>,
  index: Option<usize>,
  variant: Option<String>,
}

#[derive(Deserialize)]
struct ExpectedResult {
  status: String,
  #[serde(default)]
  mismatches: Vec<ExpectedMismatch>,
  /// For `status: invalid`: the problems the engine must refuse the input with, in order.
  #[serde(default)]
  problems: Vec<ExpectedProblem>,
}

#[derive(Deserialize, Debug)]
struct ExpectedProblem {
  pointer: String,
  /// Words the engine's message must contain — not the whole message.
  message: String,
}

/// Why an input did not compile.
enum Refusal {
  /// The engine refused the document, saying where and why — what `status: invalid` asserts.
  Problems(Vec<Problem>),
  /// Anything else: the case is wrong, or the input could not be read at all.
  Other(String),
}

impl std::fmt::Display for Refusal {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Refusal::Problems(problems) => write!(f, "{problems:?}"),
      Refusal::Other(message) => f.write_str(message),
    }
  }
}

impl From<String> for Refusal {
  fn from(message: String) -> Self {
    Refusal::Other(message)
  }
}

impl From<&str> for Refusal {
  fn from(message: &str) -> Self {
    Refusal::Other(message.to_string())
  }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
struct ExpectedMismatch {
  path: String,
  message: String,
  action: Option<String>,
  /// The errors under it that found the same value absent, which it stands for (ADR 0134).
  #[serde(default)]
  folded: usize,
}

// --- discovery ---

/// Every directory under `root` that holds a `case.json` — recursively, so cases may be grouped
/// into subdirectories (`corpora/shapes/`, `corpora/legacy/`, ...) for readability.
pub fn discover_cases(root: &Path) -> Vec<PathBuf> {
  let mut cases = Vec::new();
  discover_into(root, &mut cases);
  cases.sort();
  cases
}

fn discover_into(dir: &Path, out: &mut Vec<PathBuf>) {
  let Ok(entries) = std::fs::read_dir(dir) else {
    return;
  };
  let mut has_case = false;
  let mut subdirs = Vec::new();
  for entry in entries.flatten() {
    let path = entry.path();
    if path.is_dir() {
      subdirs.push(path);
    } else if path.file_name().and_then(|n| n.to_str()) == Some("case.json") {
      has_case = true;
    }
  }
  if has_case {
    out.push(dir.to_path_buf());
  }
  for subdir in subdirs {
    discover_into(&subdir, out);
  }
}

// --- running one case ---

pub struct CaseReport {
  pub dir: PathBuf,
  pub description: String,
  pub ok: bool,
  pub problems: Vec<String>,
}

/// Run one case. `accept: true` regenerates `plan.txt`/`executed.txt` on a snapshot diff instead
/// of reporting it; a `result` diff is always reported, in both modes (module docs).
pub fn run_case(dir: &Path, accept: bool) -> CaseReport {
  let mut problems = Vec::new();
  let case: CaseFile = match std::fs::read_to_string(dir.join("case.json"))
    .map_err(|e| e.to_string())
    .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
  {
    Ok(case) => case,
    Err(err) => {
      return CaseReport {
        dir: dir.to_path_buf(),
        description: String::new(),
        ok: false,
        problems: vec![format!("case.json: {err}")],
      };
    }
  };

  if case.result.status == "invalid" {
    check_refused(dir, &case, &mut problems);
    return CaseReport {
      dir: dir.to_path_buf(),
      description: case.description,
      ok: problems.is_empty(),
      problems,
    };
  }

  let plan = match compile_input(&case.input) {
    Ok((plan, _)) => Some(plan),
    Err(err) => {
      problems.push(format!("input: {err}"));
      None
    }
  };

  let resolver = match captured_values(&case.values, &case.encoded, &case.undecodable) {
    Ok(resolver) => resolver,
    Err(err) => {
      problems.push(format!("values: {err}"));
      CapturedValues::new()
    }
  };
  let content = content_components();
  let detection = pact_janus_kernel::component::ContentDetection::of(&content);
  let actions = component_actions();
  if let Some(plan) = &plan {
    let executed = plan::execute_with(plan, &resolver, Some(&detection), Some(&actions));
    let (status, mismatches) = plan::outcome(&executed);
    if let Err(err) = check_result(status, &mismatches, &case.result) {
      problems.push(format!("result: {err}"));
    }
    let pretty = plan::render_pretty_marked(plan);
    let executed = plan::render_executed_marked(&executed);
    check_snapshot(&dir.join("plan.txt"), &pretty.text(), accept, &mut problems);
    check_snapshot(&dir.join("executed.txt"), &executed.text(), accept, &mut problems);
    check_segments("plan.txt", &pretty, &mut problems);
    check_segments("executed.txt", &executed, &mut problems);
  }

  if let Some(other_input) = &case.also_compiled_from {
    match compile_input(other_input) {
      Ok((other_plan, _)) => {
        let other_executed = plan::execute_with(&other_plan, &resolver, Some(&detection), Some(&actions));
        let (other_status, other_mismatches) = plan::outcome(&other_executed);
        if let Err(err) = check_result(other_status, &other_mismatches, &case.result) {
          problems.push(format!("also-compiled-from result: {err}"));
        }
      }
      Err(err) => problems.push(format!("also-compiled-from input: {err}")),
    }
  }

  CaseReport {
    dir: dir.to_path_buf(),
    description: case.description,
    ok: problems.is_empty(),
    problems,
  }
}

/// The built-in content components, which `match:content-type` asks what octets are (ADR 0146), as an
/// engine asks them.
fn content_components() -> pact_janus_kernel::component::ContentRegistry {
  components::built_ins()
    .iter()
    .filter_map(|component| component.resolve().ok()?.content)
    .fold(
      pact_janus_kernel::component::ContentRegistry::new(),
      |registry, content| registry.with(content),
    )
}

/// The component actions a case can reach: the built-in HTTP component's, as the native engine
/// registers it (ADR 0057), by its handshake (ADR 0122).
fn component_actions() -> impl plan::ActionApplier {
  let http = pact_janus_component_http::matcher_component()
    .resolve()
    .expect("the HTTP component's handshake is valid");
  pact_janus_kernel::protocol::in_tree_actions(&[http])
}

/// A case's `values` as a resolver, each in the representation `encoded` names for its path: JSON by
/// default, octets for `base64` (spec §6), and each slot `undecodable` names as one that could not be
/// decoded, which has no value.
fn captured_values(
  values: &BTreeMap<String, Value>,
  encoded: &BTreeMap<String, String>,
  undecodable: &BTreeMap<String, String>,
) -> Result<CapturedValues, String> {
  use base64::Engine as _;
  if let Some(path) = encoded.keys().find(|path| !values.contains_key(*path)) {
    return Err(format!("'encoded' names '{path}', which has no value"));
  }
  if let Some(path) = undecodable.keys().find(|path| values.contains_key(*path)) {
    return Err(format!(
      "'undecodable' names '{path}', which 'values' gives a value"
    ));
  }
  let mut resolver = CapturedValues::new();
  for (path, message) in undecodable {
    resolver = resolver.capture_undecodable(path.clone(), message.clone());
  }
  for (path, value) in values {
    let value = match encoded.get(path).map(String::as_str) {
      None => RuntimeValue::from_json(value),
      Some("base64") => value
        .as_str()
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .map(RuntimeValue::Bytes)
        .ok_or_else(|| format!("'{path}' is tagged base64 and is not a base64 string"))?,
      Some(other) => {
        return Err(format!(
          "'{path}' has a representation this runner does not read: '{other}'"
        ));
      }
    };
    resolver = resolver.capture(path.clone(), value);
  }
  Ok(resolver)
}

/// A case whose input must be refused (spec §6.1): the engine's problems are the case's, in order,
/// each at the pointer the case names and saying what the case says it must. Nothing here is a
/// snapshot, so `accept` changes nothing — and a plan file beside such a case is a mistake.
fn check_refused(dir: &Path, case: &CaseFile, problems: &mut Vec<String>) {
  match compile_input(&case.input) {
    Ok(_) => problems.push("result: the case expects its input to be refused, and it compiled".to_string()),
    Err(Refusal::Other(err)) => problems.push(format!("input: {err}")),
    Err(Refusal::Problems(actual)) => {
      let expected = &case.result.problems;
      let agree = actual.len() == expected.len()
        && actual
          .iter()
          .zip(expected)
          .all(|(a, e)| a.pointer == e.pointer && a.message.contains(&e.message));
      if expected.is_empty() {
        problems.push("result: an 'invalid' case must list the 'problems' it expects".to_string());
      } else if !agree {
        problems.push(format!(
          "result: problems differ from case.json:\n  expected: {expected:?}\n  actual:   {actual:?}"
        ));
      }
    }
  }
  if case.also_compiled_from.is_some() {
    problems.push("'also-compiled-from' has no meaning for a case whose input is refused".to_string());
  }
  if !case.values.is_empty() || !case.encoded.is_empty() || !case.undecodable.is_empty() {
    problems.push(
      "a refused input is never executed: 'values', 'encoded' and 'undecodable' must be empty".to_string(),
    );
  }
  for snapshot in ["plan.txt", "executed.txt"] {
    if dir.join(snapshot).exists() {
      problems.push(format!(
        "{snapshot} sits beside a case whose input is refused; there is no plan to snapshot"
      ));
    }
  }
}

/// The renderer's segments (ADR 0054 decision 7) are what the tokenizer reads back from its text: one
/// writer for the text and its segments, checked against the reader every host had before. Plain
/// text the tokenizer splits is joined first, as the renderer joins it.
fn check_segments(snapshot: &str, marked: &Marked, problems: &mut Vec<String>) {
  let text = marked.text();
  let mut read: Vec<(Option<Kind>, String)> = Vec::new();
  for token in plan::tokens(&text) {
    let kind = token_kind(token.kind);
    match read.last_mut() {
      Some((last, joined)) if *last == kind => joined.push_str(token.text),
      _ => read.push((kind, token.text.to_string())),
    }
  }
  let written: Vec<(Option<Kind>, String)> = marked
    .segments()
    .iter()
    .map(|segment| (segment.kind, segment.text.clone()))
    .collect();
  if let Some(at) = (0..written.len().max(read.len())).find(|&at| written.get(at) != read.get(at)) {
    problems.push(format!(
      "{snapshot}: the renderer's segments are not what the tokenizer reads, from segment {at}: \
       written {:?}, read {:?}",
      written.get(at),
      read.get(at)
    ));
  }
}

/// What the tokenizer's kind is in the protocol's vocabulary: an error and a `false` verdict are
/// both a failure.
fn token_kind(kind: TokenKind) -> Option<Kind> {
  match kind {
    TokenKind::Container => Some(Kind::Label),
    TokenKind::Action => Some(Kind::Action),
    TokenKind::Resolve => Some(Kind::Path),
    TokenKind::Operator => Some(Kind::Operator),
    TokenKind::Annotation => Some(Kind::Annotation),
    TokenKind::String => Some(Kind::String),
    TokenKind::Number => Some(Kind::Number),
    TokenKind::Literal => Some(Kind::Literal),
    TokenKind::Arrow => Some(Kind::Arrow),
    TokenKind::Pass => Some(Kind::Pass),
    TokenKind::Fail | TokenKind::Error => Some(Kind::Fail),
    TokenKind::Plain => None,
  }
}

/// Compiles `input`, returning the plan and a description (the pact interaction's own, for
/// `kind: pact-interaction`; the case doesn't otherwise have one to offer for `kind: spec`, whose
/// description already labels the compiled root).
fn compile_input(input: &Input) -> Result<(Plan, String), Refusal> {
  match input.kind.as_str() {
    "spec" => {
      let spec_json = input.spec.as_ref().ok_or("kind 'spec' requires 'spec'")?;
      let spec = interaction_spec::parse(spec_json).map_err(|err| Refusal::Problems(err.problems))?;
      let assignment = input.variant.as_deref().map(parse_variant).unwrap_or_default();
      let plan = plan::compile(&spec, &assignment, input.variant.as_deref());
      Ok((plan, spec.description.clone()))
    }
    "pact-interaction" => {
      let pact_json = input
        .pact
        .as_ref()
        .ok_or("kind 'pact-interaction' requires 'pact'")?;
      let pact = legacy_pact::read("corpus case", pact_json).map_err(|err| err.to_string())?;
      let interactions = legacy_pact::interactions(pact.as_ref());
      let index = input.index.unwrap_or(0);
      let interaction = match interactions.get(index) {
        Some(legacy_pact::PactInteraction::Http(interaction)) => interaction,
        // A message's plan is the produced message's (staged plan S1.7).
        Some(legacy_pact::PactInteraction::Message(message)) => {
          let plan = legacy_pact::message_plan(message).map_err(|err| err.to_string())?;
          return Ok((plan, message.description.clone()));
        }
        Some(legacy_pact::PactInteraction::NeedsPlugins(needs)) => {
          return Err(
            format!(
              "the interaction at index {index} needs the pact plugin(s) {:?}",
              needs.plugins
            )
            .into(),
          );
        }
        None => {
          return Err(
            format!(
              "no interaction at index {index} (pact has {})",
              interactions.len()
            )
            .into(),
          );
        }
      };
      let legacy_request =
        legacy_pact::legacy_request(&interaction.request).map_err(|err| err.to_string())?;
      let legacy_response =
        legacy_pact::legacy_response(&interaction.response).map_err(|err| err.to_string())?;
      let plan = compile_interaction(&interaction.description, &legacy_request, &legacy_response);
      Ok((plan, interaction.description.clone()))
    }
    other => Err(format!("unknown input kind '{other}'").into()),
  }
}

/// `"dim.id#facet=point;dim.id2#facet2=point2"` (design 2.3's variant id) to an [`Assignment`].
fn parse_variant(variant: &str) -> Assignment {
  variant
    .split(';')
    .filter_map(|pair| pair.split_once('='))
    .map(|(dim, point)| (dim.to_string(), point.to_string()))
    .collect()
}

fn check_result(status: Status, mismatches: &[Mismatch], expected: &ExpectedResult) -> Result<(), String> {
  let actual_status = match status {
    Status::Matched => "matched",
    Status::Mismatched => "mismatched",
  };
  if actual_status != expected.status {
    return Err(format!(
      "expected status '{}', got '{actual_status}' ({} mismatch(es): {mismatches:?})",
      expected.status,
      mismatches.len()
    ));
  }
  let actual: Vec<ExpectedMismatch> = mismatches
    .iter()
    .map(|m| ExpectedMismatch {
      path: m.path.clone().unwrap_or_default(),
      message: m.message.clone(),
      action: m.action.clone(),
      folded: m.folded,
    })
    .collect();
  if actual != expected.mismatches {
    return Err(format!(
      "mismatches differ from case.json:\n  expected: {:?}\n  actual:   {actual:?}",
      expected.mismatches
    ));
  }
  Ok(())
}

fn check_snapshot(path: &Path, actual: &str, accept: bool, problems: &mut Vec<String>) {
  let existing = std::fs::read_to_string(path).ok();
  if existing.as_deref() == Some(actual) {
    return;
  }
  if accept {
    std::fs::write(path, actual).unwrap_or_else(|err| panic!("writing {}: {err}", path.display()));
    return;
  }
  match existing {
    Some(_) => problems.push(format!(
      "{} differs from its checked-in snapshot — regenerate with `cargo run -p pact_janus_corpus -- accept` and review the diff",
      path.display()
    )),
    None => problems.push(format!(
      "{} is missing — generate it with `cargo run -p pact_janus_corpus -- accept`",
      path.display()
    )),
  }
}
