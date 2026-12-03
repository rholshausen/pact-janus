//! Resolving declared components (component-interfaces spec §2.3, §2.4, §10): from a project's
//! `components` list, as a loader resolved it, to components the engine can call.
//!
//! The kernel owns the rules and none of the machinery. *Loading* — instantiating a `.wasm`,
//! spawning a process — needs a runtime the kernel cannot have (it must build for
//! `wasm32-wasip2`, and a WASM guest cannot host WASM components: ADR 0013), so an embedding
//! registers [`ComponentLoader`]s and the kernel calls them. What happens around a load is the
//! kernel's, because it must be the same whichever loader did it: the declared name must be the name
//! the handshake answers with, contributions must be namespaced with it (§2.4), names are unique
//! across the scope, and every requirement is checked before anything runs (§2.3).

use super::content::ContentComponent;
use super::error::ComponentError;
use super::hook::{BoundHook, HookComponent, HookPoints};
use super::matcher::{Comparability, MatcherComponent};
use super::transport::TransportComponent;
use crate::common::Requirement;
use crate::contract::{RecordedComponent, RecordedSource};
use crate::plan::{RESERVED_NAMESPACES, SUBSTITUTABLE_OPERATORS};
use crate::shape::CORE_OPERATORS;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One entry of a project's `components` (`component-config.schema.json`'s ComponentDeclaration),
/// as the host's loader resolved it: a `file` source's path is absolute (lifecycle-hooks spec §7.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentDeclaration {
  pub name: String,
  pub source: Source,
  #[serde(default)]
  pub grants: Grants,
  #[serde(default)]
  pub limits: Limits,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
  /// Open vocabulary: `oci`, `file`, `subprocess` (spec §10.2).
  pub kind: String,
  /// For `oci`, the artifact reference; for `file`, a path; for `subprocess`, the program (ADR 0108):
  /// a bare name found on the engine's `PATH`, or a path, resolved against `cwd`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reference: Option<String>,
  /// A `subprocess` source's arguments, passed as written, through no shell (ADR 0108 decision 1).
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub args: Vec<String>,
  /// The directory a `subprocess` source starts in: the configuration file's, as the host's loader
  /// resolved it (ADR 0108 decision 2), or the engine's own when absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub digest: Option<String>,
  /// The credential for an `oci` source's registry (spec §10.3, ADR 0052), as the loader
  /// interpolated it: the only one a run's loader presents.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub auth: Option<SourceAuth>,
  /// The signer an `oci` source's artifact must carry a Sigstore signature from (spec §10.3,
  /// ADR 0099). Without one, nothing is verified and the digest is the only integrity there is.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub signature: Option<SignatureTrust>,
}

/// Who a component's signature must come from (spec §10.3, ADR 0099): the identity a Sigstore
/// certificate names, exactly or by a pattern matching the whole of it, and the OIDC issuer that
/// vouched for it. `trusted-root` is a Sigstore trusted root to verify against in place of the
/// public-good instance's, which the loader carries; a path, which the host's loader resolves
/// against the configuration file (lifecycle-hooks spec §7.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignatureTrust {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub identity: Option<String>,
  #[serde(rename = "identity-pattern", default, skip_serializing_if = "Option::is_none")]
  pub identity_pattern: Option<String>,
  pub issuer: String,
  #[serde(rename = "trusted-root", default, skip_serializing_if = "Option::is_none")]
  pub trusted_root: Option<String>,
}

/// A registry credential, in the broker descriptor's shape (engine-protocol spec §8.7): `basic` takes
/// `username` and `password`, `bearer` a `token`. `kind` is open, so a loader refuses one it does not
/// know. The secrets are kept out of everything the engine says: `Debug` shows the kind alone, and a
/// member that is not a string is refused without quoting it, since serde's own message would.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Value")]
pub struct SourceAuth {
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub username: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub password: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
}

impl std::fmt::Debug for SourceAuth {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("SourceAuth")
      .field("kind", &self.kind)
      .finish_non_exhaustive()
  }
}

impl TryFrom<Value> for SourceAuth {
  type Error = String;

  fn try_from(value: Value) -> Result<SourceAuth, String> {
    let Value::Object(members) = value else {
      return Err("'auth' must be an object with a 'kind'".to_string());
    };
    let text = |name: &str| -> Result<Option<String>, String> {
      match members.get(name) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("'auth.{name}' must be a string")),
      }
    };
    let auth = SourceAuth {
      kind: text("kind")?.ok_or("'auth' needs a 'kind'")?,
      username: text("username")?,
      password: text("password")?,
      token: text("token")?,
    };
    let missing = match auth.kind.as_str() {
      "basic" if auth.username.is_none() || auth.password.is_none() => Some("'username' and 'password'"),
      "bearer" if auth.token.is_none() => Some("a 'token'"),
      _ => None,
    };
    match missing {
      Some(needs) => Err(format!("a '{}' auth needs {needs}", auth.kind)),
      None => Ok(auth),
    }
  }
}

/// Deny-by-default sandbox grants (spec §10.4). `Default` is the grant of nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Grants {
  #[serde(default)]
  pub env: Vec<String>,
  #[serde(default)]
  pub fs: Vec<FsGrant>,
  #[serde(default)]
  pub network: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FsGrant {
  pub path: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub access: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Limits {
  #[serde(rename = "deadline-ms", default, skip_serializing_if = "Option::is_none")]
  pub deadline_ms: Option<u64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub instances: Option<String>,
}

/// What a loader hands back: the component's own handshake result (spec §3.2 — "the only source of
/// truth about what a component provides"), and the interfaces it implements, bound for calling.
pub struct Loaded {
  /// The `component/hello` result, verbatim. The kernel reads identity and contributions from it.
  pub hello: Value,
  /// The content interface, bound, when the component declared it.
  pub content: Option<Arc<dyn ContentComponent>>,
  /// The transport interface, bound, when the component declared it (plan task 8.3: the
  /// subprocess binding's first client, and the reason a declared component may contribute one).
  pub transport: Option<Arc<dyn TransportComponent>>,
  /// The matcher interface's `apply`, bound, when the component declared `matcher`: what runs the
  /// component's own actions when a plan reaches one.
  pub matcher: Option<Arc<dyn MatcherComponent>>,
  /// The hook interface, bound, when the component declared `hook` (ADR 0121): what a run's
  /// `component` hook calls.
  pub hook: Option<Arc<dyn HookComponent>>,
  /// Where the loader found the bytes (ADR 0097), which a contract and a verification summary
  /// record. `None` when the loader cannot say; the record then names the source's kind alone.
  pub fetched: Option<Fetched>,
}

/// Where a loader found a component's bytes (ADR 0097 decision 4): an `oci` source's reference,
/// without its digest, and the digest a declaration would pin — the manifest's for a registry, the
/// file's own SHA-256 for a `file` source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
  pub reference: Option<String>,
  pub digest: String,
  /// The signer the loader verified, when the declaration named one (ADR 0099).
  pub signer: Option<Signer>,
}

/// A signer a loader verified (ADR 0099): the identity its Sigstore certificate names and the issuer
/// that vouched for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signer {
  pub identity: String,
  pub issuer: String,
}

/// A way of loading components, which an embedding registers (ADR 0013: hosting is a capability of
/// the embedding, not of the kernel). One loader serves one or more source kinds.
pub trait ComponentLoader: Send + Sync {
  /// The loader's name, as `engine/hello` lists it in `components.loaders` (spec §10.1).
  fn name(&self) -> &str;
  /// The source kinds it loads (`file`, `oci`, …).
  fn sources(&self) -> &[&str];
  /// Load, instantiate and handshake one declared component. Everything that can go wrong is a
  /// value: a digest that does not match, imports beyond the grants, a trap in `component/hello`.
  fn load(&self, declaration: &ComponentDeclaration) -> Result<Loaded, ComponentError>;
}

/// A component this scope can call: who it said it is, and what it implements.
#[derive(Clone)]
pub struct Resolved {
  pub name: String,
  pub version: String,
  pub interfaces: Vec<String>,
  pub content: Option<Arc<dyn ContentComponent>>,
  /// The transport interface, and the `kind`s its handshake contributed (spec §3.3's
  /// `contributes.transports`) — what `start-transport` and a verification target look it up by.
  pub transport: Option<Arc<dyn TransportComponent>>,
  pub transport_kinds: Vec<String>,
  pub matcher: Option<Arc<dyn MatcherComponent>>,
  /// The namespaced actions its handshake contributed (spec §3.3's `contributes.actions`): what its
  /// matcher runs when a plan reaches one.
  pub actions: Vec<String>,
  /// What its actions stand for under each content type it declares (spec §6.3, ADR 0100), in the
  /// order its handshake lists the types.
  pub substitutions: Vec<ContentSubstitutions>,
  /// The comparability class each operator its handshake contributes declares (spec §7.5): what the
  /// subsumption walk may do with it. An operator declaring none, or one this engine does not know,
  /// is opaque, and is not here.
  pub comparabilities: BTreeMap<String, Comparability>,
  /// The generators its handshake contributes, which a shape's `generator` names (ADR 0119).
  pub generators: Vec<String>,
  /// The facet of each operator whose handshake entry declares a `variant-facet`: the operators
  /// `matcher/variant-space` is asked about (spec §7.4, ADR 0119).
  pub facets: BTreeMap<String, String>,
  /// The hook interface, and the points its handshake's `hook-points` declare (ADR 0121): what a
  /// run's `component` hooks naming it may do.
  pub hook: Option<BoundHook>,
  /// Where its bytes came from, as a contract and a verification summary record it (ADR 0097).
  pub source: RecordedSource,
  /// Its handshake's `capabilities`, as it gave them (spec §3.2): an open vocabulary the kernel reads
  /// none of. The legacy layer reads a pact plugin bridge's `pact-plugin` from them (ADR 0110 decision 4).
  pub capabilities: Value,
}

impl Resolved {
  /// This component as a contract's `metadata.components` and a run's summary list it (ADR 0097).
  pub fn recorded(&self) -> RecordedComponent {
    RecordedComponent {
      name: self.name.clone(),
      version: self.version.clone(),
      source: self.source.clone(),
    }
  }
}

/// One `content-types` entry's `substitutions` (spec §6.3, ADR 0100): for slots of `media_type` (a
/// media type or a `type/*` pattern), the component's action for each value operator it names.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentSubstitutions {
  pub media_type: String,
  pub operators: BTreeMap<String, String>,
}

/// A component compiled into the embedding, named so requirements and conflicts can see it. Only
/// its identity matters here; it is called through the embedding's own registries.
#[derive(Debug, Clone, PartialEq)]
pub struct InTree {
  pub name: String,
  pub version: String,
  /// The interfaces its handshake declares (ADR 0122).
  pub interfaces: Vec<String>,
}

impl InTree {
  /// A built-in's identity, as its handshake gave it.
  pub fn of(resolved: &Resolved) -> InTree {
    InTree {
      name: resolved.name.clone(),
      version: resolved.version.clone(),
      interfaces: resolved.interfaces.clone(),
    }
  }
}

/// Why a resolution failed: always `component-unavailable` at the engine boundary (spec §11.3), with
/// `details` saying which case it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Unavailable {
  pub component: String,
  pub message: String,
  pub details: Value,
}

/// Resolve a scope's declared components (spec §10.3 steps 4–5, §2.4): load each through the loader
/// for its source kind, check its handshake against its declaration, and check names are unique
/// across the declarations and the in-tree components. The first failure stops resolution — a
/// scope with one unloadable component is a scope that cannot run.
pub fn resolve(
  declarations: &[Value],
  loaders: &[Arc<dyn ComponentLoader>],
  in_tree: &[InTree],
) -> Result<Vec<Resolved>, Unavailable> {
  let loader_names: Vec<&str> = std::iter::once("in-tree")
    .chain(loaders.iter().map(|l| l.name()))
    .collect();
  let mut resolved: Vec<Resolved> = Vec::new();
  for (index, raw) in declarations.iter().enumerate() {
    let declaration: ComponentDeclaration =
      serde_json::from_value(raw.clone()).map_err(|err| Unavailable {
        component: raw.get("name").and_then(Value::as_str).unwrap_or("?").to_string(),
        message: format!("components[{index}] is not a component declaration: {err}"),
        details: json!({ "reason": "invalid-declaration", "index": index }),
      })?;
    let name = declaration.name.clone();

    // Spec §2.4: two components with one name is a configuration error, found at resolution and
    // never at first use — including a declared one shadowing an in-tree one, which would otherwise
    // make "which `json` answered" depend on registration order.
    if resolved.iter().any(|r| r.name == name) || in_tree.iter().any(|t| t.name == name) {
      return Err(Unavailable {
        component: name.clone(),
        message: format!("two components are named '{name}'; names are unique within a resolution scope"),
        details: json!({ "code": "component-conflict", "component": name }),
      });
    }

    let Some(loader) = loaders
      .iter()
      .find(|l| l.sources().contains(&declaration.source.kind.as_str()))
    else {
      return Err(Unavailable {
        component: name.clone(),
        message: format!(
          "no loader for component '{name}': this embedding cannot load a '{}' source",
          declaration.source.kind
        ),
        details: json!({ "component": name, "source": declaration.source.kind, "loaders": loader_names }),
      });
    };

    let loaded = loader.load(&declaration).map_err(|error| Unavailable {
      component: name.clone(),
      message: format!("component '{name}' could not be loaded: {}", error.message),
      details: json!({ "component": name, "reason": "load-failed", "error": error }),
    })?;

    resolved.push(check_handshake(&declaration, loaded)?);
  }
  Ok(resolved)
}

/// Spec §3.2 and §2.4, against what the component actually answered: the name it gives must be the
/// name it was declared under, and every name it contributes must be namespaced with it. A
/// contribution in someone else's namespace is `component-invalid` at load, which is what makes the
/// namespace a partition rather than a convention.
fn check_handshake(declaration: &ComponentDeclaration, loaded: Loaded) -> Result<Resolved, Unavailable> {
  check_hello(&declaration.name, &declaration.source.kind, loaded)
}

/// [`check_handshake`], for a component declared under `declared` and found through a source of
/// `source_kind`: `in-tree` for a built-in, which passes every check a declared component does (ADR 0122
/// decision 2).
pub(super) fn check_hello(
  declared: &str,
  source_kind: &str,
  loaded: Loaded,
) -> Result<Resolved, Unavailable> {
  let declared = &declared.to_string();
  let invalid = |message: String| Unavailable {
    component: declared.clone(),
    message,
    details: json!({ "component": declared, "reason": "component-invalid" }),
  };
  let hello = &loaded.hello;
  let name = hello
    .pointer("/component/name")
    .and_then(Value::as_str)
    .unwrap_or_default();
  let version = hello
    .pointer("/component/version")
    .and_then(Value::as_str)
    .unwrap_or_default();
  if name != declared {
    return Err(invalid(format!(
      "component declared as '{declared}' introduced itself as '{name}'; the handshake is the source of truth, and it disagrees"
    )));
  }
  if major(version).is_none() {
    return Err(invalid(format!(
      "component '{declared}' declared version '{version}', which is not a semantic version"
    )));
  }
  let interfaces: Vec<String> = hello
    .get("interfaces")
    .and_then(Value::as_array)
    .map(|list| {
      list
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
    })
    .unwrap_or_default();
  if interfaces.is_empty() {
    return Err(invalid(format!("component '{declared}' declared no interfaces")));
  }
  // Plan-grammar spec §4.1, ADR 0026: the core action namespaces are the specification's. A
  // component carrying one would contribute actions that read as core ones, so it is refused here,
  // by name, before anything it contributes is looked at.
  if RESERVED_NAMESPACES.contains(&declared.as_str()) {
    return Err(invalid(format!(
      "'{declared}' is a namespace reserved for core plan actions (plan-grammar spec §4.1: {}); a component cannot be named it",
      RESERVED_NAMESPACES.join(", ")
    )));
  }

  let prefix = format!("{declared}:");
  if let Some(contributes) = hello.get("contributes").and_then(Value::as_object) {
    for member in ["actions", "operators", "generators"] {
      for entry in contributes
        .get(member)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
      {
        let contributed = entry.get("name").and_then(Value::as_str).unwrap_or_default();
        if !contributed.starts_with(&prefix) || contributed.len() == prefix.len() {
          return Err(invalid(format!(
            "component '{declared}' contributes {member} entry '{contributed}', which is not in its own namespace '{prefix}'"
          )));
        }
        // An action name is `namespace:name`, with exactly one `:` (plan-grammar spec §4.1).
        if member == "actions" && contributed[prefix.len()..].contains(':') {
          return Err(invalid(format!(
            "component '{declared}' contributes the action '{contributed}'; an action name is '{prefix}<name>', with one ':'"
          )));
        }
      }
    }
  }

  // What the handshake declares, the engine must be able to call (ADR 0104): an interface the
  // loader bound nothing for, or a contribution no binding reaches yet, is refused here, by name,
  // rather than loaded and silently never used.
  for interface in &interfaces {
    let bound = match interface.as_str() {
      "content" => loaded.content.is_some(),
      "matcher" => loaded.matcher.is_some(),
      "transport" => loaded.transport.is_some(),
      "hook" => loaded.hook.is_some(),
      _ => false,
    };
    if !bound {
      return Err(invalid(format!(
        "component '{declared}' implements '{interface}', which this engine cannot call through its loader (component-interfaces spec §9; ADR 0104)"
      )));
    }
  }

  let content = if interfaces.iter().any(|i| i == "content") {
    loaded.content
  } else {
    None
  };
  let (transport, transport_kinds) = if interfaces.iter().any(|i| i == "transport") {
    let kinds: Vec<String> = hello
      .pointer("/contributes/transports")
      .and_then(Value::as_array)
      .into_iter()
      .flatten()
      .filter_map(|entry| entry.get("kind").and_then(Value::as_str))
      .map(str::to_string)
      .collect();
    if loaded.transport.is_some() && kinds.is_empty() {
      return Err(invalid(format!(
        "component '{declared}' implements 'transport' and contributes no transport kind; nothing could ever start it"
      )));
    }
    (loaded.transport, kinds)
  } else {
    (None, Vec::new())
  };
  let actions: Vec<String> = hello
    .pointer("/contributes/actions")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter_map(|entry| entry.get("name").and_then(Value::as_str))
    .map(str::to_string)
    .collect();
  let matcher = if interfaces.iter().any(|i| i == "matcher") {
    loaded.matcher
  } else {
    None
  };
  let substitutions = substitutions(declared, hello, &actions, matcher.is_some()).map_err(invalid)?;
  let comparabilities = comparabilities(declared, hello, &actions, matcher.is_some()).map_err(invalid)?;
  let generators = generators(declared, hello, matcher.is_some()).map_err(invalid)?;
  let facets = facets(declared, hello, &actions, matcher.is_some()).map_err(invalid)?;
  let hook = hook(declared, hello, &interfaces, loaded.hook).map_err(invalid)?;
  let fetched = loaded.fetched;
  Ok(Resolved {
    name: declared.clone(),
    version: version.to_string(),
    interfaces,
    content,
    transport,
    transport_kinds,
    matcher,
    actions,
    substitutions,
    comparabilities,
    generators,
    facets,
    hook,
    capabilities: hello.get("capabilities").cloned().unwrap_or_else(|| json!({})),
    source: RecordedSource {
      kind: source_kind.to_string(),
      reference: fetched.as_ref().and_then(|f| f.reference.clone()),
      signer: fetched.as_ref().and_then(|f| f.signer.clone()),
      digest: fetched.map(|f| f.digest),
    },
  })
}

/// A hook component's interface and the points it declares (spec §8.2, ADR 0121 decision 3). Implementing
/// `hook` with no point declared means nothing could ever run it, and declaring points without
/// implementing `hook` means nothing could ever call them: both are refused, as a transport with no kind
/// is.
fn hook(
  declared: &str,
  hello: &Value,
  interfaces: &[String],
  bound: Option<Arc<dyn HookComponent>>,
) -> Result<Option<BoundHook>, String> {
  let points = HookPoints::read(hello).map_err(|why| format!("component '{declared}': {why}"))?;
  let implements = interfaces.iter().any(|interface| interface == "hook");
  match (implements, points.is_empty()) {
    (true, true) => Err(format!(
      "component '{declared}' implements 'hook' and declares no hook point; nothing could ever run it"
    )),
    (false, false) => Err(format!(
      "component '{declared}' declares hook points, and does not implement 'hook'"
    )),
    (false, true) => Ok(None),
    (true, false) => Ok(bound.map(|component| BoundHook { component, points })),
  }
}

/// The generators a handshake contributes (spec §7.3, ADR 0119 decision 1). `generator/generate` is the
/// matcher interface's, so a component without it could never be asked. `pact`'s generators are the
/// engine's own, and `pact` is an in-tree name, so a declared `pact` is `component-conflict` before its
/// handshake is read (ADR 0122 decision 3).
fn generators(declared: &str, hello: &Value, matcher: bool) -> Result<Vec<String>, String> {
  let names: Vec<String> = hello
    .pointer("/contributes/generators")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter_map(|entry| entry.get("name").and_then(Value::as_str))
    .map(str::to_string)
    .collect();
  let Some(first) = names.first() else {
    return Ok(names);
  };
  if !matcher {
    return Err(format!(
      "component '{declared}' contributes the generator '{first}', and does not implement 'matcher', which 'generator/generate' belongs to"
    ));
  }
  Ok(names)
}

/// Each `operators` entry's `variant-facet` (spec §7.4, ADR 0119 decision 3). A selected point narrows
/// the operator's own action, so the component must contribute one of its name and implement `matcher`.
fn facets(
  declared: &str,
  hello: &Value,
  actions: &[String],
  matcher: bool,
) -> Result<BTreeMap<String, String>, String> {
  let mut facets = BTreeMap::new();
  for entry in hello
    .pointer("/contributes/operators")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let Some(facet) = entry.get("variant-facet") else {
      continue;
    };
    let operator = entry.get("name").and_then(Value::as_str).unwrap_or_default();
    let Some(facet) = facet.as_str().filter(|facet| !facet.is_empty()) else {
      return Err(format!(
        "component '{declared}' declares a variant facet for '{operator}' that is not a name: {facet}"
      ));
    };
    if !matcher {
      return Err(format!(
        "component '{declared}' declares a variant facet for '{operator}', and does not implement 'matcher', whose 'variant-space' would answer it"
      ));
    }
    if !actions.iter().any(|action| action == operator) {
      return Err(format!(
        "component '{declared}' declares a variant facet for '{operator}', and contributes no action '{operator}' to match its points with"
      ));
    }
    facets.insert(operator.to_string(), facet.to_string());
  }
  Ok(facets)
}

/// Each `operators` entry's `comparability` (spec §7.5, ADR 0102). An `exact` or `conservative`
/// operator is decided by running its own action, so the component must contribute an action of the
/// operator's name and implement `matcher`, whose `apply` runs it and whose `compare` decides the rest;
/// one that cannot is refused when it loads, as `component-invalid`, rather than asked and found
/// wanting in the middle of a check. A class this engine does not know is opaque.
fn comparabilities(
  declared: &str,
  hello: &Value,
  actions: &[String],
  matcher: bool,
) -> Result<BTreeMap<String, Comparability>, String> {
  let mut classes = BTreeMap::new();
  for entry in hello
    .pointer("/contributes/operators")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let operator = entry.get("name").and_then(Value::as_str).unwrap_or_default();
    let class = match entry.get("comparability").and_then(Value::as_str) {
      Some("exact") => Comparability::Exact,
      Some("conservative") => Comparability::Conservative,
      _ => continue,
    };
    if !matcher {
      return Err(format!(
        "component '{declared}' declares the operator '{operator}' comparable, and does not implement 'matcher', whose 'compare' would decide it"
      ));
    }
    if !actions.iter().any(|action| action == operator) {
      return Err(format!(
        "component '{declared}' declares the operator '{operator}' comparable, and contributes no action '{operator}' to run it with"
      ));
    }
    classes.insert(operator.to_string(), class);
  }
  Ok(classes)
}

/// Each `content-types` entry's `substitutions`, checked (ADR 0100 decision 3): every one names an
/// action the component contributes, which its matcher runs, for a value operator. An operator name
/// the shape language does not have is passed over, so a component can name one a newer shape
/// language adds; a structure, a modifier or `content-type` is refused, since the engine would not
/// honour it.
fn substitutions(
  declared: &str,
  hello: &Value,
  actions: &[String],
  has_matcher: bool,
) -> Result<Vec<ContentSubstitutions>, String> {
  let mut all = Vec::new();
  for entry in hello
    .pointer("/contributes/content-types")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let (Some(media_type), Some(table)) = (
      entry.get("media-type").and_then(Value::as_str),
      entry.get("substitutions").and_then(Value::as_object),
    ) else {
      continue;
    };
    let mut operators = BTreeMap::new();
    for (operator, action) in table {
      if !SUBSTITUTABLE_OPERATORS.contains(&operator.as_str()) {
        if CORE_OPERATORS.contains(&operator.as_str()) {
          return Err(format!(
            "component '{declared}' substitutes an action for '{operator}' under '{media_type}'; only a value operator can be substituted ({})",
            SUBSTITUTABLE_OPERATORS.join(", ")
          ));
        }
        tracing::debug!(component = %declared, %operator, %media_type, "substitution for an operator this engine does not have; passed over");
        continue;
      }
      let Some(action) = action.as_str() else {
        return Err(format!(
          "component '{declared}' substitutes {action} for '{operator}' under '{media_type}'; a substitution names one of its actions"
        ));
      };
      if !actions.iter().any(|contributed| contributed == action) {
        return Err(format!(
          "component '{declared}' substitutes '{action}' for '{operator}' under '{media_type}', and does not contribute that action"
        ));
      }
      if !has_matcher {
        return Err(format!(
          "component '{declared}' substitutes '{action}' for '{operator}' under '{media_type}', and does not implement 'matcher', which would run it"
        ));
      }
      operators.insert(operator.clone(), action.to_string());
    }
    all.push(ContentSubstitutions {
      media_type: media_type.to_string(),
      operators,
    });
  }
  Ok(all)
}

/// Spec §2.3: collect the union of requirements and fail the unsatisfiable ones before anything
/// runs. A requirement names a role — `content/csv` — or, as `janus upgrade` writes for a status
/// class, a bare component name; either is satisfied by a declared or in-tree component with that
/// name (and interface, when named) whose major version is at least the floor.
pub fn check_requirements<'a>(
  requirements: impl IntoIterator<Item = &'a Requirement>,
  resolved: &[Resolved],
  in_tree: &[InTree],
  loaders: &[Arc<dyn ComponentLoader>],
) -> Result<(), Unavailable> {
  let mut seen = BTreeMap::new();
  for requirement in requirements {
    seen
      .entry(requirement.component.clone())
      .or_insert(requirement.min_version);
  }
  for (component, min_version) in seen {
    let (interface, name) = match component.split_once('/') {
      Some((interface, name)) => (Some(interface), name),
      None => (None, component.as_str()),
    };
    let floor = min_version.unwrap_or(0);
    let satisfied = resolved.iter().any(|r| {
      r.name == name
        && interface.is_none_or(|i| r.interfaces.iter().any(|x| x == i))
        && major(&r.version).is_some_and(|m| m >= floor)
    }) || in_tree.iter().any(|t| {
      t.name == name
        && interface.is_none_or(|i| t.interfaces.iter().any(|x| x == i))
        && major(&t.version).is_some_and(|m| m >= floor)
    });
    if !satisfied {
      let loaders: Vec<&str> = std::iter::once("in-tree")
        .chain(loaders.iter().map(|l| l.name()))
        .collect();
      let mut details = json!({ "component": component, "loaders": loaders });
      if let Some(min_version) = min_version {
        details["min-version"] = json!(min_version);
      }
      return Err(Unavailable {
        component: component.clone(),
        message: match min_version {
          Some(v) => format!(
            "no component satisfies '{component}' at major version {v} or above; declare one in the project's components"
          ),
          None => format!("no component satisfies '{component}'; declare one in the project's components"),
        },
        details,
      });
    }
  }
  Ok(())
}

fn major(version: &str) -> Option<u64> {
  version.split('.').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn declaration(auth: Value) -> Result<ComponentDeclaration, serde_json::Error> {
    serde_json::from_value(json!({
      "name": "csv",
      "source": { "kind": "oci", "reference": "registry.example/csv:1.0.0", "auth": auth }
    }))
  }

  /// ADR 0052: a component source's registry credential is read, and `Debug` names its kind alone.
  #[test]
  fn a_source_credential_is_read_and_never_shown() {
    let read = declaration(json!({ "kind": "basic", "username": "bob", "password": "hunter2" })).unwrap();
    let auth = read.source.auth.as_ref().expect("the credential is read");
    assert_eq!(auth.username.as_deref(), Some("bob"));
    assert_eq!(auth.password.as_deref(), Some("hunter2"));
    let shown = format!("{read:?}");
    assert!(!shown.contains("hunter2") && !shown.contains("bob"), "{shown}");
    assert!(shown.contains(r#"kind: "basic""#), "{shown}");
  }

  /// A malformed credential is refused, and the refusal never quotes it: serde's own message for a
  /// string where an object belongs repeats the string, which is an interpolated secret.
  #[rstest::rstest]
  #[case::not_an_object(json!("s3cret"), "'auth' must be an object")]
  #[case::member_not_a_string(json!({ "kind": "bearer", "token": ["s3cret"] }), "'auth.token' must be a string")]
  #[case::no_kind(json!({ "token": "s3cret" }), "needs a 'kind'")]
  #[case::basic_without_password(json!({ "kind": "basic", "username": "s3cret" }), "needs 'username' and 'password'")]
  #[case::bearer_without_token(json!({ "kind": "bearer", "password": "s3cret" }), "needs a 'token'")]
  fn a_malformed_credential_is_refused_without_repeating_it(#[case] auth: Value, #[case] says: &str) {
    let message = declaration(auth).expect_err("refused").to_string();
    assert!(message.contains(says), "{message}");
    assert!(!message.contains("s3cret"), "{message}");
  }

  /// A matcher that answers nothing: what a handshake test needs bound.
  struct Silent;

  impl MatcherComponent for Silent {
    fn apply(&self, _: super::super::Apply) -> Result<super::super::ApplyResult, ComponentError> {
      Err(ComponentError::operation_unsupported("matcher/apply"))
    }
  }

  /// Content that decodes nothing: what a handshake test needs bound.
  struct Unreadable;

  impl ContentComponent for Unreadable {
    fn handles(&self, _: &str) -> bool {
      false
    }
    fn decode(&self, _: super::super::Decode) -> Result<super::super::DecodeResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/decode"))
    }
    fn encode(&self, _: super::super::Encode) -> Result<super::super::EncodeResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/encode"))
    }
    fn compile(&self, _: super::super::Compile) -> Result<super::super::CompileResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/compile"))
    }
    fn detect(&self, _: super::super::Detect) -> Result<super::super::DetectResult, ComponentError> {
      Err(ComponentError::operation_unsupported("content/detect"))
    }
  }

  fn handshake(interfaces: Value, actions: Value, operators: Value) -> Result<Resolved, Unavailable> {
    handshake_with(interfaces, json!({ "actions": actions, "operators": operators }))
  }

  /// A handshake declaring `interfaces` and `contributes`, loaded with content and matcher bound when
  /// it declares them, and nothing else, as the WASM loader binds them.
  fn handshake_with(interfaces: Value, contributes: Value) -> Result<Resolved, Unavailable> {
    let declaration: ComponentDeclaration =
      serde_json::from_value(json!({ "name": "csv", "source": { "kind": "file", "reference": "csv.wasm" } }))
        .unwrap();
    let declares = |interface: &str| interfaces.as_array().unwrap().iter().any(|i| i == interface);
    let content: Option<Arc<dyn ContentComponent>> = declares("content").then(|| Arc::new(Unreadable) as _);
    let matcher: Option<Arc<dyn MatcherComponent>> = declares("matcher").then(|| Arc::new(Silent) as _);
    check_handshake(
      &declaration,
      Loaded {
        hello: json!({ "component": { "name": "csv", "version": "1.0.0" }, "interfaces": interfaces,
                       "contributes": contributes }),
        content,
        transport: None,
        matcher,
        hook: None,
        fetched: None,
      },
    )
  }

  /// Answers nothing: what a hook's handshake test needs bound.
  struct Deaf;

  impl HookComponent for Deaf {
    fn invoke(&self, _: super::super::Invoke) -> Result<Value, ComponentError> {
      Err(ComponentError::operation_unsupported("hook/invoke"))
    }
  }

  /// A handshake declaring `interfaces` and `contributes`, with a hook bound when it implements one, as
  /// both out-of-process loaders bind it (ADR 0121).
  fn hook_handshake(interfaces: Value, contributes: Value) -> Result<Resolved, Unavailable> {
    let declaration: ComponentDeclaration = serde_json::from_value(
      json!({ "name": "sign", "source": { "kind": "file", "reference": "sign.wasm" } }),
    )
    .unwrap();
    let hook: Option<Arc<dyn HookComponent>> = interfaces
      .as_array()
      .unwrap()
      .iter()
      .any(|i| i == "hook")
      .then(|| Arc::new(Deaf) as _);
    check_handshake(
      &declaration,
      Loaded {
        hello: json!({ "component": { "name": "sign", "version": "1.0.0" }, "interfaces": interfaces,
                       "contributes": contributes }),
        content: None,
        transport: None,
        matcher: None,
        hook,
        fetched: None,
      },
    )
  }

  /// ADR 0121 decision 3: a hook component loads with the points its handshake declares.
  #[test]
  fn a_hook_component_loads_with_the_points_its_handshake_declares() {
    let resolved = hook_handshake(
      json!(["hook"]),
      json!({ "hook-points": [ { "point": "before-request", "changes": ["parts.request.headers"] } ] }),
    )
    .expect("loads");
    let hook = resolved.hook.expect("a hook");
    assert_eq!(hook.points.points(), vec!["before-request"]);
    assert_eq!(hook.points.changes("before-request"), ["parts.request.headers"]);
  }

  #[rstest::rstest]
  #[case::no_points(json!(["hook"]), json!({}), "declares no hook point")]
  #[case::malformed_points(json!(["hook"]), json!({ "hook-points": "x" }), "is not an array")]
  #[case::not_implemented(json!(["content"]), json!({ "hook-points": [ { "point": "before-request" } ] }), "implements 'content'")]
  fn a_hook_handshake_that_could_never_be_run_is_refused(
    #[case] interfaces: Value,
    #[case] contributes: Value,
    #[case] says: &str,
  ) {
    let refused = hook_handshake(interfaces, contributes).err().expect("refused");
    assert_eq!(refused.details["reason"], "component-invalid");
    assert!(refused.message.contains(says), "{}", refused.message);
  }

  #[test]
  fn hook_points_without_the_hook_interface_are_refused() {
    let declaration: ComponentDeclaration =
      serde_json::from_value(json!({ "name": "csv", "source": { "kind": "file", "reference": "csv.wasm" } }))
        .unwrap();
    let refused = check_handshake(
      &declaration,
      Loaded {
        hello: json!({ "component": { "name": "csv", "version": "1.0.0" }, "interfaces": ["matcher"],
                       "contributes": { "hook-points": [ { "point": "before-request" } ] } }),
        content: None,
        transport: None,
        matcher: Some(Arc::new(Silent)),
        hook: None,
        fetched: None,
      },
    )
    .err()
    .expect("refused");
    assert!(
      refused
        .message
        .contains("declares hook points, and does not implement 'hook'"),
      "{}",
      refused.message
    );
  }

  /// ADR 0104: what a handshake declares, the engine can call. An interface the loader bound nothing
  /// for, and a contribution no binding reaches yet, are refused when the component loads.
  #[rstest::rstest]
  #[case::hook(json!(["content", "hook"]), json!({}), "implements 'hook'")]
  #[case::transport(json!(["transport"]), json!({ "transports": [ { "kind": "line" } ] }), "implements 'transport'")]
  #[case::generators(json!(["content"]), json!({ "generators": [ { "name": "csv:row" } ] }), "contributes the generator 'csv:row', and does not implement 'matcher'")]
  #[case::facet_without_matcher(json!(["content"]), json!({ "operators": [ { "name": "csv:column", "variant-facet": "width" } ] }), "variant facet for 'csv:column', and does not implement 'matcher'")]
  #[case::facet_without_action(json!(["matcher"]), json!({ "operators": [ { "name": "csv:column", "variant-facet": "width" } ] }), "contributes no action 'csv:column'")]
  fn what_a_handshake_declares_and_no_binding_can_call_is_refused(
    #[case] interfaces: Value,
    #[case] contributes: Value,
    #[case] says: &str,
  ) {
    let refused = handshake_with(interfaces, contributes).err().expect("refused");
    assert_eq!(refused.details["reason"], "component-invalid");
    assert!(refused.message.contains(says), "{}", refused.message);
  }

  /// ADR 0119: a matcher's generators and its operators' facets are read from the handshake.
  #[test]
  fn generators_and_variant_facets_are_read_from_the_handshake() {
    let resolved = handshake_with(
      json!(["matcher"]),
      json!({ "actions": [ { "name": "csv:column" } ],
              "operators": [ { "name": "csv:column", "variant-facet": "width" }, { "name": "csv:cell" } ],
              "generators": [ { "name": "csv:row" } ] }),
    )
    .expect("loads");
    assert_eq!(resolved.generators, vec!["csv:row".to_string()]);
    assert_eq!(
      resolved.facets,
      BTreeMap::from([("csv:column".to_string(), "width".to_string())])
    );
  }

  #[test]
  fn content_and_a_matcher_with_no_generators_or_facets_load() {
    handshake_with(
      json!(["content", "matcher"]),
      json!({ "generators": [], "operators": [ { "name": "csv:column" } ] }),
    )
    .expect("loads");
  }

  /// ADR 0102: an operator's comparability is read from the handshake, and one declared comparable is
  /// refused when nothing could decide it: no `matcher`, or no action of its name to run.
  #[test]
  fn an_operators_comparability_is_read_from_the_handshake_and_checked() {
    let column = json!([ { "name": "csv:column" } ]);
    let resolved = handshake(
      json!(["matcher"]),
      column.clone(),
      json!([ { "name": "csv:column", "comparability": "exact" },
              { "name": "csv:cell", "comparability": "someday" } ]),
    )
    .expect("loads");
    assert_eq!(
      resolved.comparabilities,
      BTreeMap::from([("csv:column".to_string(), Comparability::Exact)]),
      "a class this engine does not know is opaque"
    );

    let exact = json!([ { "name": "csv:column", "comparability": "exact" } ]);
    for (interfaces, actions, says) in [
      (json!(["content"]), column, "does not implement 'matcher'"),
      (
        json!(["matcher"]),
        json!([]),
        "contributes no action 'csv:column'",
      ),
    ] {
      let refused = handshake(interfaces, actions, exact.clone())
        .err()
        .expect("refused");
      assert_eq!(refused.details["reason"], "component-invalid");
      assert!(refused.message.contains(says), "{}", refused.message);
    }
  }

  /// A kind this engine does not know is the loader's to refuse, not the reader's: `kind` is open.
  #[test]
  fn an_unknown_credential_kind_is_read() {
    let read = declaration(json!({ "kind": "aws-ecr", "token": "t" })).unwrap();
    assert_eq!(
      read.source.auth.map(|auth| auth.kind),
      Some("aws-ecr".to_string())
    );
  }
}
