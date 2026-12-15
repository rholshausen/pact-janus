//! The engine this SDK runs, and where a user gets one when it cannot be started (ADR 0124 decision 1;
//! ADR 0029 decision 3, ADR 0060 decision 6). Unless it is told which executable to run, the SDK runs
//! the `janus-engine` it was released with: [`PIN`] names it by version and by digest, and resolving it
//! is a download and a hash: the file for this platform, from that version's release, kept in a cache.
//! A file whose digest is not the pinned one is never run and never kept.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};

pub use super::pin::PIN;

/// A released engine, by version and by the digest of each platform's file.
#[derive(Clone, Copy, Debug)]
pub struct EnginePin {
  /// `owner/name` of the repository whose releases hold the engine.
  pub repository: &'static str,
  pub version: &'static str,
  /// Release asset name → the SHA-256 it must have, in lower-case hex.
  pub sha256: &'static [(&'static str, &'static str)],
}

/// Where a resolved engine is kept, and where it is fetched from.
#[derive(Clone, Debug, Default)]
pub struct ResolveOptions {
  /// Default: [`engine_cache`].
  pub cache_dir: Option<PathBuf>,
  /// What a release's tag and asset name are appended to. Default: [`engine_mirror`].
  pub base_url: Option<String>,
}

/// What a release calls the engine for `os`/`arch` (as `std::env::consts` spells them), or `None`
/// when none is released for it (ADR 0028 decision 9).
pub fn released_engine(os: &str, arch: &str) -> Option<String> {
  let triple = match (os, arch) {
    ("linux", "x86_64") => "x86_64-unknown-linux-musl",
    ("linux", "aarch64") => "aarch64-unknown-linux-musl",
    ("macos", "x86_64") => "x86_64-apple-darwin",
    ("macos", "aarch64") => "aarch64-apple-darwin",
    ("windows", "x86_64") => "x86_64-pc-windows-msvc",
    _ => return None,
  };
  Some(format!(
    "janus-engine-{triple}{}",
    if os == "windows" { ".exe" } else { "" }
  ))
}

fn this_platform() -> Option<String> {
  released_engine(std::env::consts::OS, std::env::consts::ARCH)
}

/// `JANUS_ENGINE_CACHE`, or `pact-janus/engines` in the user's cache directory.
pub fn engine_cache() -> PathBuf {
  if let Some(cache) = var("JANUS_ENGINE_CACHE") {
    return PathBuf::from(cache);
  }
  let home = || PathBuf::from(var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_default());
  let caches = match std::env::consts::OS {
    "windows" => var("LOCALAPPDATA").map_or_else(|| home().join("AppData").join("Local"), PathBuf::from),
    "macos" => home().join("Library").join("Caches"),
    _ => var("XDG_CACHE_HOME").map_or_else(|| home().join(".cache"), PathBuf::from),
  };
  caches.join("pact-janus").join("engines")
}

/// `JANUS_ENGINE_MIRROR`, or the pinned repository's releases: a base URL under which
/// `v<version>/<asset>` is the engine, as GitHub serves a release's files.
pub fn engine_mirror(pin: &EnginePin) -> String {
  var("JANUS_ENGINE_MIRROR")
    .unwrap_or_else(|| format!("https://github.com/{}/releases/download", pin.repository))
    .trim_end_matches('/')
    .to_string()
}

fn var(name: &str) -> Option<String> {
  std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The pinned engine for this platform, as an executable on disk: from the cache if it is there with
/// the pinned digest, from the release otherwise. Fails, and leaves nothing behind, if what the
/// release serves is not what was pinned.
pub fn resolve_engine(pin: &EnginePin, options: &ResolveOptions) -> Result<PathBuf, String> {
  let asset = this_platform().ok_or_else(|| {
    format!(
      "No janus-engine is released for {}/{}",
      std::env::consts::OS,
      std::env::consts::ARCH
    )
  })?;
  let version = pin.version;
  let expected = pin
    .sha256
    .iter()
    .find(|(name, _)| *name == asset)
    .map(|(_, digest)| *digest)
    .ok_or_else(|| format!("janus-engine {version} is pinned with no digest for {asset}"))?;
  let path = options
    .cache_dir
    .clone()
    .unwrap_or_else(engine_cache)
    .join(version)
    .join(&asset);
  if std::fs::read(&path).is_ok_and(|cached| sha256(&cached) == expected) {
    return Ok(path);
  }

  let base = options.base_url.clone().unwrap_or_else(|| engine_mirror(pin));
  let url = format!("{}/v{version}/{asset}", base.trim_end_matches('/'));
  // Once per machine and version, and long enough to look like a hang if it said nothing.
  eprintln!("pact-janus: fetching janus-engine {version} from {url}");
  let bytes = fetch(&url)
    .map_err(|cause| format!("janus-engine {version} could not be fetched from {url}: {cause}"))?;
  let actual = sha256(&bytes);
  if actual != expected {
    return Err(format!(
      "{url} is not the janus-engine that was pinned: its SHA-256 is {actual}, and the pin says {expected}"
    ));
  }
  install(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
  Ok(path)
}

// `ring` as rustls' provider, handed to this agent alone, so nothing global is installed for the test.
// rustls deprecates it for its lack of post-quantum key exchange; what is fetched here is held to a
// pinned digest whatever the channel, so ring's classical exchange is enough, and aws-lc's C build is
// not something every system's Rust can do.
#[allow(deprecated)]
fn fetch(url: &str) -> Result<Vec<u8>, String> {
  let tls = ureq::tls::TlsConfig::builder()
    .provider(ureq::tls::TlsProvider::Rustls)
    .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
    .build();
  let agent = ureq::Agent::config_builder().tls_config(tls).build().new_agent();
  let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
  response
    .body_mut()
    .with_config()
    .limit(512 * 1024 * 1024)
    .read_to_vec()
    .map_err(|e| e.to_string())
}

/// Written beside its final name and moved into place, so a run that is interrupted, or two that
/// overlap, never leave half an engine where the next one will look.
fn install(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
  if let Some(parent) = path.parent() {
    std::fs::create_dir_all(parent)?;
  }
  let partial = path.with_extension(format!("{}.partial", std::process::id()));
  std::fs::write(&partial, bytes)?;
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))?;
  }
  match std::fs::remove_file(path) {
    Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
    _ => {}
  }
  std::fs::rename(&partial, path)
}

fn sha256(bytes: &[u8]) -> String {
  Sha256::digest(bytes)
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect()
}

/// What pointed the SDK at the executable it tried, as the error names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
  Option,
  Environment,
  Release,
}

impl Source {
  fn name(self) -> &'static str {
    match self {
      Source::Option => "SubprocessOptions::command",
      Source::Environment => "JANUS_ENGINE",
      Source::Release => "the release",
    }
  }
}

const BUILD: &str = "in a pact-janus checkout, build it with `cargo build -p pact_janus_cli --bin janus-engine` \
  and set JANUS_ENGINE to target/debug/janus-engine";

/// The engine could not be started: why, and how to get one.
pub(crate) fn not_started(command: &Path, source: Source, error: &std::io::Error) -> String {
  let command = command.display();
  let reason = match error.kind() {
    ErrorKind::NotFound if source == Source::Release => format!("{command} does not exist"),
    ErrorKind::NotFound => format!("{} names {command}, which does not exist", source.name()),
    ErrorKind::PermissionDenied => format!("{command} is not executable"),
    _ => format!("{command} could not be run: {error}"),
  };
  let fixes = match source {
    Source::Release => vec![],
    Source::Environment => {
      vec!["unset JANUS_ENGINE, and the SDK fetches the janus-engine it was released with; or".to_string()]
    }
    Source::Option => {
      vec!["leave out the command, and the SDK fetches the janus-engine it was released with; or".to_string()]
    }
  };
  laid_out(
    &reason,
    "The SDK runs the Janus engine as its own executable.",
    fixes,
  )
}

/// The pinned engine could not be fetched (`reason`, from [`resolve_engine`]): why, and how to get one.
pub(crate) fn not_fetched(reason: &str) -> String {
  let fixes = match this_platform() {
    Some(_) => vec![
      "set JANUS_ENGINE_MIRROR to a server holding janus-engine's release files, as `<mirror>/v<version>/<file>`; or"
        .to_string(),
    ],
    None => vec![],
  };
  laid_out(
    reason,
    "The SDK fetches the Janus engine it was released with when it first runs.",
    fixes,
  )
}

fn laid_out(reason: &str, intro: &str, mut fixes: Vec<String>) -> String {
  match this_platform() {
    Some(asset) => {
      fixes.push(format!(
        "download {asset} from https://github.com/{}/releases/tag/v{}, make it executable, and set JANUS_ENGINE to its path; or",
        PIN.repository, PIN.version
      ));
      fixes.push(format!("{BUILD}."));
    }
    None => fixes.push(format!(
      "{BUILD}. No janus-engine is released for {}/{}.",
      std::env::consts::OS,
      std::env::consts::ARCH
    )),
  }
  let either = if fixes.len() > 1 { "Either" } else { "To get one" };
  let mut text = format!("{reason}.\n\n{intro} {either}:");
  for fix in fixes {
    text.push_str("\n  - ");
    text.push_str(&fix);
  }
  text
}
