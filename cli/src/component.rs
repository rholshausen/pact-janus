//! `janus component push|pull` (plan task 8.2, component-interfaces spec §10.3): publish a WASM
//! component as an OCI artifact, and fetch one into the cache to find out what it is and what to pin.
//! `janus component check` (staged plan S5.10, ADR 0105) runs a component's conformance cases (spec
//! §9.4) against it: a `.wasm` file, or with `--config` any component a configuration declares, a
//! subprocess one among them (ADR 0108).
//!
//! **The one command that does not go through the protocol**, and deliberately: publishing is not
//! an engine operation, and a pull here is the WASM loader's own fetch-and-check, run by hand — the
//! very code a run uses when a declaration names an `oci` source, called from the same crate the
//! engine registers. A check loads a component as a run would and calls it through the binding a run
//! calls it through, with the kernel's conformance runner, which the built-in components' corpus is
//! run by too: it asks the component, not the engine. What a run *does* with a component still goes
//! only through the protocol, which is why `verify --config` is how a component is used.
//!
//! Both commands end by printing the declaration to paste, pinned — because a tag is a name and a
//! digest is the artifact (spec §10.3), and the easiest moment to pin is the one where the digest
//! is on the screen.
//!
//! They are also the only things that read `JANUS_OCI_USERNAME` and `JANUS_OCI_PASSWORD`: they have
//! no configuration to declare a credential in, and they are not runs. A run's credential is its
//! declaration's `source.auth` (ADR 0052), so when these commands were given one, the declaration
//! they print carries it, as the same two variables for the loader to interpolate.

use crate::Outcome;
use crate::args::{CheckComponentArgs, ComponentCommand, Output, PullArgs, PushArgs};
use crate::error::Error;
use crate::style::{self, paint};
use pact_janus_component_host::oci::Credentials;
use pact_janus_component_host::signature::Trust;
use pact_janus_component_host::{SubprocessLoader, WasmLoader};
use pact_janus_kernel::component::conformance::{self, Binding, Case, Report};
use pact_janus_kernel::component::{ComponentDeclaration, ComponentError, ComponentLoader, Signer};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn run(command: &ComponentCommand) -> Result<Outcome, Error> {
  let loader = WasmLoader::new().map_err(|err| err.to_string())?;
  let credentials = Credentials::from_env();
  match command {
    ComponentCommand::Push(args) => push(&loader, args, credentials.as_ref()),
    ComponentCommand::Pull(args) => pull(&loader, args, credentials.as_ref()),
    ComponentCommand::Check(args) => check(&loader, args),
  }
}

fn push(loader: &WasmLoader, args: &PushArgs, credentials: Option<&Credentials>) -> Result<Outcome, Error> {
  let wasm = std::fs::read(&args.component)
    .map_err(|err| format!("{}: {}", args.component.display(), crate::io::io_error(&err)))?;
  let pushed = match loader.push(&wasm, &args.reference, credentials) {
    Ok(pushed) => pushed,
    Err(err) => return refused(err, credentials.is_some()),
  };
  match args.output {
    Output::Json => outln!(
      "{}",
      crate::output::pretty(&json!({
        "reference": pushed.reference,
        "digest": pushed.digest,
        "component": pushed.config,
        "interfaces": pushed.hello.get("interfaces").cloned().unwrap_or(Value::Null),
      }))
    ),
    Output::Text => {
      outln!(
        "{} {} to {}",
        paint(style::PASS, "pushed"),
        describe(&pushed.hello),
        pushed.reference
      );
      outln!("{} {}", paint(style::DIM, "digest:"), pushed.digest);
      declaration(
        &pushed.config,
        &pushed.reference,
        &pushed.digest,
        credentials.is_some(),
        None,
      );
    }
  }
  Ok(Outcome::Done)
}

fn pull(loader: &WasmLoader, args: &PullArgs, credentials: Option<&Credentials>) -> Result<Outcome, Error> {
  let trusted_root = args.trusted_root.as_ref().map(|path| path.display().to_string());
  let trust = Trust::new(
    args.certificate_identity.as_deref(),
    args.certificate_identity_regexp.as_deref(),
    args.certificate_oidc_issuer.as_deref(),
    trusted_root.as_deref(),
  )
  .map_err(Error::Failed)?;
  let (pulled, hello, signers) =
    match loader.pull(&args.reference, args.digest.as_deref(), credentials, &trust) {
      Ok(pulled) => pulled,
      Err(err) => return refused(err, credentials.is_some()),
    };
  // Who answers, from the handshake: a Janus artifact's config says the same (the loader checked),
  // and one in the CNCF Wasm layout, as `wkg` publishes, says no name at all (ADR 0098).
  let identity = json!({ "name": hello["component"]["name"], "version": hello["component"]["version"] });
  match args.output {
    Output::Json => outln!(
      "{}",
      crate::output::pretty(&json!({
        "reference": pulled.reference.to_string(),
        "digest": pulled.digest,
        "component": identity,
        "interfaces": hello.get("interfaces").cloned().unwrap_or(Value::Null),
        "contributes": hello.get("contributes").cloned().unwrap_or(Value::Null),
        "signers": signers,
      }))
    ),
    Output::Text => {
      outln!(
        "{} — {}",
        describe(&hello),
        paint(style::PASS, "every byte checked")
      );
      outln!("{} {}", paint(style::DIM, "digest:"), pulled.digest);
      if let Some(types) = hello
        .pointer("/contributes/content-types")
        .and_then(Value::as_array)
      {
        let types: Vec<&str> = types
          .iter()
          .filter_map(|entry| entry.get("media-type").and_then(Value::as_str))
          .collect();
        outln!("{} {}", paint(style::DIM, "content types:"), types.join(", "));
      }
      // ADR 0099: who signed it, verified — or, with no signer named, everyone whose signature
      // verifies, any of whom a declaration may name.
      if signers.is_empty() {
        outln!(
          "{} {}",
          paint(style::DIM, "signed by:"),
          "no signature that verifies"
        );
      }
      for signer in &signers {
        outln!(
          "{} {} {}",
          paint(style::DIM, "signed by:"),
          signer.identity,
          paint(style::DIM, format!("(issuer {})", signer.issuer))
        );
      }
      let signature = match signers.as_slice() {
        [signer] => Some(SignatureLine {
          signer,
          trusted_root: trusted_root.as_deref(),
        }),
        _ => None,
      };
      declaration(
        &identity,
        &pulled.reference.without_digest().to_string(),
        &pulled.digest,
        credentials.is_some(),
        signature,
      );
    }
  }
  Ok(Outcome::Done)
}

/// The signature a printed declaration names: the one signer that verified, and the trusted root it
/// verified against when that was not the public-good instance's.
struct SignatureLine<'a> {
  signer: &'a Signer,
  trusted_root: Option<&'a str>,
}

/// `csv 1.0.0 (content)`, from the handshake: what answers, not what an artifact says.
fn describe(hello: &Value) -> String {
  let interfaces: Vec<&str> = hello["interfaces"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .collect();
  format!(
    "{} {} ({})",
    hello["component"]["name"].as_str().unwrap_or("?"),
    hello["component"]["version"].as_str().unwrap_or("?"),
    interfaces.join(", ")
  )
}

/// With credentials, the declaration names the same two variables for the loader to interpolate, so a
/// run that pastes it reaches the registry as this command did (ADR 0052).
fn declaration(
  config: &Value,
  reference: &str,
  digest: &str,
  credentials: bool,
  signature: Option<SignatureLine<'_>>,
) {
  outln!();
  outln!(
    "{}",
    paint(
      style::DIM,
      "declare it, pinned (verifier.janus.yaml, or an SDK's components option):"
    )
  );
  outln!("  components:");
  outln!("    - name: {}", config["name"].as_str().unwrap_or("?"));
  let auth = if credentials {
    ", auth: { kind: basic, username: \"${JANUS_OCI_USERNAME}\", password: \"${JANUS_OCI_PASSWORD}\" }"
  } else {
    ""
  };
  let Some(SignatureLine { signer, trusted_root }) = signature else {
    outln!("      source: {{ kind: oci, reference: \"{reference}\", digest: \"{digest}\"{auth} }}");
    return;
  };
  let root = trusted_root
    .map(|root| format!(", trusted-root: {}", serde_json::Value::from(root)))
    .unwrap_or_default();
  outln!("      source:");
  outln!("        kind: oci");
  outln!("        reference: \"{reference}\"");
  outln!("        digest: \"{digest}\"");
  if let Some(auth) = auth.strip_prefix(", ") {
    outln!("        {auth}");
  }
  outln!(
    "        signature: {{ identity: {}, issuer: {}{root} }}",
    serde_json::Value::from(signer.identity.as_str()),
    serde_json::Value::from(signer.issuer.as_str())
  );
}

/// An artifact that is not what it claims is the subject failing — an answer about it, exit 1. A
/// registry that could not be reached, or refused, is the command failing to run — exit 2.
fn refused(err: ComponentError, credentials: bool) -> Result<Outcome, Error> {
  let mut message = err.message.clone();
  if err.code == "unauthorized" && !credentials {
    message.push_str("; set JANUS_OCI_USERNAME and JANUS_OCI_PASSWORD");
  }
  // Code first, as every other error the CLI prints is.
  let message = format!("{}: {message}", err.code);
  match err.code.as_str() {
    "digest-mismatch"
    | "not-a-component"
    | "artifact-mismatch"
    | "signature-missing"
    | "signature-untrusted" => Err(Error::Refused(message)),
    _ => Err(Error::Failed(message)),
  }
}

/// Every case is read before the component is loaded: a case that cannot be read is the command
/// failing to run (exit 2), and a case the component fails is its answer (exit 1).
fn check(loader: &WasmLoader, args: &CheckComponentArgs) -> Result<Outcome, Error> {
  let mut files = Vec::new();
  for path in &args.cases {
    case_files(path, &mut files)
      .map_err(|err| format!("{}: {}", path.display(), crate::io::io_error(&err)))?;
  }
  if files.is_empty() {
    return Err(Error::Failed(
      "no case files (.json) were found in what was named".to_string(),
    ));
  }
  let cases = files
    .iter()
    .map(|file| {
      let text = std::fs::read_to_string(file)
        .map_err(|err| format!("{}: {}", file.display(), crate::io::io_error(&err)))?;
      Case::read(&text)
        .map(|case| (file, case))
        .map_err(|why| format!("{} is not a conformance case: {why}", file.display()))
    })
    .collect::<Result<Vec<_>, String>>()?;

  let declaration = match &args.config {
    Some(config) => declared(config, &args.component.display().to_string())?,
    None => {
      let component = std::fs::canonicalize(&args.component)
        .map_err(|err| format!("{}: {}", args.component.display(), crate::io::io_error(&err)))?;
      serde_json::from_value(json!({
        "name": "checked",
        "source": { "kind": "file", "reference": component.display().to_string() },
      }))
      .map_err(|err| err.to_string())?
    }
  };
  // ADR 0108 decision 9: the loader a run would load it with, so its cases run through that binding.
  let subprocess = SubprocessLoader::new();
  let loaders: [&dyn ComponentLoader; 2] = [loader, &subprocess];
  let Some(loader) = loaders
    .into_iter()
    .find(|loader| loader.sources().contains(&declaration.source.kind.as_str()))
  else {
    return Err(Error::Failed(format!(
      "component '{}' has a '{}' source, which no loader here loads",
      declaration.name, declaration.source.kind
    )));
  };
  // A component that does not load is the subject failing: not a component, imports beyond the grants
  // a declaration with none gives, a handshake that traps, a program that is not there.
  let loaded = loader
    .load(&declaration)
    .map_err(|err| Error::Refused(format!("{}: {}", err.code, err.message)))?;
  let name = loaded.hello["component"]["name"]
    .as_str()
    .unwrap_or("?")
    .to_string();
  let binding = Binding {
    name: loader.name().to_string(),
    content: loaded.content,
    matcher: loaded.matcher,
    hook: loaded.hook,
    hello: Some(loaded.hello.clone()),
  };

  let reports: Vec<(&PathBuf, Report)> = cases
    .iter()
    .map(|(file, case)| {
      let report = if case.component == name {
        conformance::run(case, std::slice::from_ref(&binding))
      } else {
        Report {
          case: case.name.clone(),
          bindings: Vec::new(),
          problems: vec![format!(
            "it is a case of component '{}', and this component is '{name}'",
            case.component
          )],
        }
      };
      (*file, report)
    })
    .collect();
  let failed = reports.iter().filter(|(_, report)| !report.passed()).count();

  match args.output {
    Output::Json => outln!(
      "{}",
      crate::output::pretty(&json!({
        "component": { "name": name, "version": loaded.hello["component"]["version"] },
        "binding": binding.name,
        "cases": reports.iter().map(|(file, report)| json!({
          "name": report.case,
          "file": file.display().to_string(),
          "passed": report.passed(),
          "problems": report.problems,
        })).collect::<Vec<_>>(),
        "passed": reports.len() - failed,
        "failed": failed,
      }))
    ),
    Output::Text => {
      outln!(
        "{}: {} case(s) through the {} binding",
        describe(&loaded.hello),
        reports.len(),
        binding.name
      );
      for (file, report) in &reports {
        if report.passed() {
          outln!("{} {}", paint(style::PASS, "✓"), report.case);
        } else {
          outln!(
            "{} {} {}",
            paint(style::FAIL, "✗"),
            report.case,
            paint(style::DIM, format!("({})", file.display()))
          );
          for problem in &report.problems {
            outln!("    {problem}");
          }
        }
      }
      let summary = format!("{} passed, {failed} failed", reports.len() - failed);
      outln!(
        "{}",
        paint(if failed == 0 { style::PASS } else { style::FAIL }, summary)
      );
    }
  }
  Ok(if failed == 0 {
    Outcome::Done
  } else {
    Outcome::SubjectFailed
  })
}

/// The declaration of `name` in the configuration at `config`, read as `janus verify --config` reads it.
fn declared(config: &Path, name: &str) -> Result<ComponentDeclaration, Error> {
  let components = crate::io::config_components(config)?;
  let entry = components
    .as_array()
    .into_iter()
    .flatten()
    .find(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
    .ok_or_else(|| {
      let names: Vec<&str> = components
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("name").and_then(Value::as_str))
        .collect();
      Error::Failed(format!(
        "{} declares no component named '{name}'{}",
        config.display(),
        if names.is_empty() {
          String::new()
        } else {
          format!(" (it declares {})", names.join(", "))
        }
      ))
    })?;
  serde_json::from_value(entry.clone()).map_err(|err| Error::Failed(format!("{}: {err}", config.display())))
}

/// A case file named, or every `.json` file beneath a directory named, in path order.
fn case_files(path: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
  if !path.is_dir() {
    std::fs::metadata(path)?;
    files.push(path.to_path_buf());
    return Ok(());
  }
  let mut entries: Vec<PathBuf> = std::fs::read_dir(path)?
    .map(|entry| entry.map(|entry| entry.path()))
    .collect::<std::io::Result<_>>()?;
  entries.sort();
  for entry in entries {
    if entry.is_dir() {
      case_files(&entry, files)?;
    } else if entry.extension().is_some_and(|extension| extension == "json") {
      files.push(entry);
    }
  }
  Ok(())
}
