//! `janus upgrade` (plan task 5.5, contract-file spec §8): a v1–v4 pact in, a Janus contract out —
//! and the findings that say what the conversion could not carry.
//!
//! **The findings are half the output, not a diagnostic afterthought.** Conversion is not required
//! to be lossless (spec §8.1); it is required to be honest. So this command prints them by default
//! and says plainly when there are none, because "no findings" is a claim worth making explicitly:
//! the conversion was exact.
//!
//! The contract is written in its canonical bytes (ADR 0018): compact, `$format` first. That is
//! not a display choice — deterministic bytes are what keep broker deduplication and git diffs
//! honest. They are the engine's text, written as it came (ADR 0063). Anything that wants it
//! readable can pipe it through `jq`.

use crate::Outcome;
use crate::args::{Output, UpgradeArgs};
use crate::engine;
use crate::error::{self, Error};
use crate::io;
use crate::style::{self, paint};
use clap::error::ErrorKind;
use serde_json::{Value, json};

pub fn run(args: &UpgradeArgs) -> Result<Outcome, Error> {
  // `--output json` puts the contract and its findings in one document on stdout, so there is no
  // separate contract to write and no findings to silence.
  if args.output == Output::Json {
    for (given, flag) in [(args.write.is_some(), "--write <FILE>"), (args.quiet, "--quiet")] {
      if given {
        return Err(error::usage(
          &["upgrade"],
          ErrorKind::ArgumentConflict,
          format!("the argument '--output json' cannot be used with '{flag}'"),
        ));
      }
    }
  }

  let pact = io::read_json(&args.pact)?;
  let mut engine = engine::start(match args.output {
    Output::Text => engine::Prints::Text,
    Output::Json => engine::Prints::Documents,
  })?;
  let mut options = json!({ "exclude-pending": args.exclude_pending });
  // ADR 0115 decision 7: which parts of a pact are a plugin's is its bridge's to say.
  if let Some(bridge) = crate::plugin_bridge::option() {
    options["plugin-bridge"] = bridge;
  }
  let result = engine::call(
    &mut engine,
    "upgrade/pact",
    json!({ "pact": pact, "options": options }),
  )
  .map_err(|err| format!("{}: {err}", args.pact.display()))?;

  if args.output == Output::Json {
    outln!("{}", crate::output::pretty(&result));
    return Ok(Outcome::Done);
  }

  // Canonical bytes, whichever way they leave: a contract's identity is its bytes, and a writer
  // that pretty-printed to a terminal and compacted to a file would be two writers. They are the
  // engine's, unchanged.
  let contract = result["contract-text"]
    .as_str()
    .ok_or_else(|| Error::Failed("the engine answered no contract text".to_string()))?
    .as_bytes()
    .to_vec();
  match &args.write {
    Some(path) => {
      std::fs::write(path, &contract)
        .map_err(|err| format!("writing {}: {}", path.display(), io::io_error(&err)))?;
      errln!("janus upgrade: wrote {}", path.display());
    }
    None => crate::output::out_bytes(&contract),
  }

  if !args.quiet {
    report(&result["findings"]);
  }
  Ok(Outcome::Done)
}

/// Findings, grouped by what they mean rather than listed flat: `lossy` is the contract now saying
/// less than the pact did, `judgement` is the converter choosing between readings the pact did not
/// distinguish, and `note` is neither. Three things that would otherwise be read as one severity.
fn report(findings: &Value) {
  let findings = findings.as_array().cloned().unwrap_or_default();
  if findings.is_empty() {
    errln!();
    errln!(
      "{}",
      paint(style::PASS, "No findings: this conversion was exact.")
    );
    return;
  }
  // Coloured by how much a reader should worry: what was lost in yellow, what was chosen in cyan.
  for (kind, word, meaning, look) in [
    (
      "lossy",
      "LOSSY",
      "the contract now says less than the pact did",
      style::WARN.bold(),
    ),
    (
      "judgement",
      "JUDGEMENT",
      "the converter chose between readings the pact did not distinguish",
      style::NOTE.bold(),
    ),
    ("note", "NOTE", "worth reading", style::HEADING),
  ] {
    let group: Vec<&Value> = findings.iter().filter(|f| f["kind"] == json!(kind)).collect();
    if group.is_empty() {
      continue;
    }
    errln!();
    errln!("{} — {meaning}", paint(look, word));
    for finding in group {
      errln!(
        "  {} at {}",
        paint(style::HEADING, finding["code"].as_str().unwrap_or("?")),
        paint(style::PATH, finding["path"].as_str().unwrap_or("?"))
      );
      errln!("      {}", finding["message"].as_str().unwrap_or(""));
      if let Some(target) = finding["target"].as_str() {
        errln!(
          "      {}",
          paint(style::DIM, format!("-> {target} in the contract"))
        );
      }
    }
  }
}
