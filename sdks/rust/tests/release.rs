//! Resolving the engine this SDK pins (ADR 0124 decision 1, ADR 0060 decision 6), and what a user is
//! told when none can be started.

use pact_janus::Error;
use pact_janus::engine::release::{EnginePin, PIN, ResolveOptions, released_engine, resolve_engine};
use pact_janus::engine::{SubprocessOptions, SubprocessPipe};
use sha2::{Digest, Sha256};

#[test]
fn each_released_platform_has_its_triple() {
  assert_eq!(
    released_engine("linux", "x86_64").as_deref(),
    Some("janus-engine-x86_64-unknown-linux-musl")
  );
  assert_eq!(
    released_engine("windows", "x86_64").as_deref(),
    Some("janus-engine-x86_64-pc-windows-msvc.exe")
  );
  assert_eq!(
    released_engine("macos", "aarch64").as_deref(),
    Some("janus-engine-aarch64-apple-darwin")
  );
  assert_eq!(released_engine("freebsd", "x86_64"), None);
}

#[test]
fn the_pin_names_every_released_platform() {
  for (os, arch) in [
    ("linux", "x86_64"),
    ("linux", "aarch64"),
    ("macos", "x86_64"),
    ("macos", "aarch64"),
    ("windows", "x86_64"),
  ] {
    let asset = released_engine(os, arch).expect("released");
    assert!(
      PIN.sha256.iter().any(|(name, _)| *name == asset),
      "the pin has no digest for {asset}"
    );
  }
}

#[test]
fn a_cached_engine_with_the_pinned_digest_is_run_and_any_other_is_not() {
  let asset = released_engine(std::env::consts::OS, std::env::consts::ARCH).expect("a released platform");
  let dir = std::env::temp_dir().join(format!("pact-janus-cache-{}", std::process::id()));
  let digest: String = Sha256::digest(b"an engine")
    .iter()
    .map(|b| format!("{b:02x}"))
    .collect();
  let sums: &'static [(&'static str, &'static str)] = vec![(&*asset.clone().leak(), &*digest.leak())].leak();
  let pin = EnginePin {
    repository: "example/none",
    version: "0.0.1",
    sha256: sums,
  };
  std::fs::create_dir_all(dir.join("0.0.1")).unwrap();
  std::fs::write(dir.join("0.0.1").join(&asset), b"an engine").unwrap();
  // An unreachable mirror: a fetch fails.
  let options = ResolveOptions {
    cache_dir: Some(dir.clone()),
    base_url: Some("http://127.0.0.1:1".to_string()),
  };
  assert_eq!(resolve_engine(&pin, &options), Ok(dir.join("0.0.1").join(&asset)));

  std::fs::write(dir.join("0.0.1").join(&asset), b"another engine").unwrap();
  let refused = resolve_engine(&pin, &options).unwrap_err();
  assert!(
    refused.starts_with("janus-engine 0.0.1 could not be fetched from http://127.0.0.1:1/v0.0.1/"),
    "{refused}"
  );
  let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_engine_that_is_not_there_says_how_to_get_one() {
  let options = SubprocessOptions {
    command: Some("/nowhere/janus-engine".into()),
    env: Vec::new(),
  };
  let Err(Error::EngineNotStarted(text)) = SubprocessPipe::start(&options) else {
    panic!("it started")
  };
  assert!(
    text.contains("names /nowhere/janus-engine, which does not exist.\n\n"),
    "{text}"
  );
  assert!(text.contains("leave out the command"), "{text}");
  assert!(
    text.contains("cargo build -p pact_janus_cli --bin janus-engine"),
    "{text}"
  );
}
