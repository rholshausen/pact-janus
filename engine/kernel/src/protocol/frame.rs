//! The protocol envelope (engine-protocol spec §4): frames, and the structured error value
//! carried in a `ResponseFrame` (spec §10). Project-owned, hand-written types (spec §2.3) — not
//! generated, since there is no typify pipeline in this repo yet, and the envelope itself is
//! normatively project-owned regardless: a generated Rust type drops unknown members, which would
//! make the engine a lossy intermediary (spike 1.1, finding 14).

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// An incoming `RequestFrame` (spec §4.1). `extra` preserves any member this kernel does not
/// know about, per the open-world rule that unknown members are ignored and preserved where
/// practical (spec §2.2 rule 2).
#[derive(Debug, Clone, Deserialize)]
pub struct RequestFrame {
  pub id: String,
  pub op: String,
  pub body: Value,
  #[serde(flatten)]
  pub extra: Map<String, Value>,
}

/// The `id` of a frame that could not be read whole, or `""` when it cannot be recovered either (spec
/// §4.4). A frame nested deeper than the engine reads is still JSON: passing over its body needs no
/// depth, so its id is there to answer with.
pub(crate) fn readable_id(bytes: &[u8]) -> String {
  #[derive(Deserialize)]
  struct Id {
    id: String,
  }
  serde_json::from_slice(bytes).map_or_else(|_| String::new(), |Id { id }| id)
}

/// An outgoing `ResponseFrame` (spec §4.2): exactly one of `ok`/`error`.
#[derive(Debug, Clone, Serialize)]
pub struct ResponseFrame {
  #[serde(rename = "type")]
  pub frame_type: &'static str,
  pub id: String,
  /// Pre-serialised, so a document built from a typed model keeps its model's member order — a
  /// `Value` map would sort it, and a contract's order is specified (contract-file spec §2.4).
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ok: Option<Box<RawValue>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<EngineError>,
}

impl ResponseFrame {
  pub fn ok(id: impl Into<String>, ok: Value) -> Self {
    Self::ok_serialized(id, &ok)
  }

  /// A result document serialised as its own type does it, member order included.
  pub fn ok_serialized(id: impl Into<String>, ok: &impl Serialize) -> Self {
    ResponseFrame {
      frame_type: "response",
      id: id.into(),
      ok: Some(
        serde_json::value::to_raw_value(ok).expect("a result document is always representable as JSON"),
      ),
      error: None,
    }
  }

  pub fn err(id: impl Into<String>, error: EngineError) -> Self {
    ResponseFrame {
      frame_type: "response",
      id: id.into(),
      ok: None,
      error: Some(error),
    }
  }
}

/// The structured error value carried in a `ResponseFrame::error` (spec §10.1). Every failure
/// crosses the pipe as one of these — never a panic, trap, exception or broken pipe.
#[derive(Debug, Clone, Serialize)]
pub struct EngineError {
  pub code: String,
  pub category: String,
  pub message: String,
  /// Boxed: an object `Value` keeps its members in order (ADR 0037), which makes it large, and an
  /// error is carried by every `Result` that can fail.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub details: Option<Box<Value>>,
  /// Its layers, outermost first, when it has causes (spec §10.1, ADR 0054): see [`crate::chain`].
  /// `message` still says them all.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub chain: Option<Vec<crate::chain::Layer>>,
}

impl EngineError {
  /// `handshake-required` (spec §5.1): any operation before a successful `engine/hello`.
  pub fn handshake_required() -> Self {
    EngineError {
      code: "handshake-required".to_string(),
      category: "protocol".to_string(),
      message: "the first request on a pipe must be engine/hello".to_string(),
      details: None,
      chain: None,
    }
  }

  /// `engine-shut-down` (spec §6): a call after `engine/shutdown` on a pipe that outlives it.
  pub fn engine_shut_down() -> Self {
    EngineError {
      code: "engine-shut-down".to_string(),
      category: "protocol".to_string(),
      message: "the engine has been shut down (engine/shutdown); open a new engine".to_string(),
      details: None,
      chain: None,
    }
  }

  /// `operation-unsupported` (spec §4.1, §10.2): an unknown or unimplemented `op`, named.
  pub fn operation_unsupported(op: &str) -> Self {
    EngineError {
      code: "operation-unsupported".to_string(),
      category: "protocol".to_string(),
      message: format!("unknown operation '{op}'"),
      details: Some(Box::new(serde_json::json!({ "op": op }))),
      chain: None,
    }
  }

  /// `protocol-version-unsupported` (spec §5.1): the host's offered versions, none supported.
  pub fn protocol_version_unsupported(supported: &[u32]) -> Self {
    EngineError {
      code: "protocol-version-unsupported".to_string(),
      category: "protocol".to_string(),
      message: format!("this engine speaks protocol versions {supported:?}"),
      details: Some(Box::new(serde_json::json!({ "supported": supported }))),
      chain: None,
    }
  }

  /// `malformed-frame` (spec §4.4): the frame envelope or an operation's request body did not
  /// match its schema. `message` should carry enough to locate the problem.
  pub fn malformed_frame(message: impl Into<String>) -> Self {
    EngineError {
      code: "malformed-frame".to_string(),
      category: "protocol".to_string(),
      message: message.into(),
      details: None,
      chain: None,
    }
  }

  /// `session-not-found` (spec §7.1): a stale, unknown or already-ended session id.
  pub fn session_not_found(session: &str) -> Self {
    EngineError {
      code: "session-not-found".to_string(),
      category: "session".to_string(),
      message: format!("session '{session}' does not exist or has ended"),
      details: Some(Box::new(serde_json::json!({ "session": session }))),
      chain: None,
    }
  }

  /// `interaction-invalid` (spec §8.2, §10.2): the submitted interaction specification is not
  /// well-formed. `problems` carries RFC 6901 pointers (contract-file spec §11's convention).
  pub fn interaction_invalid(problems: &[crate::error::Problem]) -> Self {
    EngineError {
      code: "interaction-invalid".to_string(),
      category: "document".to_string(),
      message: "interaction specification is not valid".to_string(),
      details: Some(Box::new(serde_json::json!({ "problems": problems }))),
      chain: None,
    }
  }

  /// `stream-not-found` (spec §9.1, §10.2): the stream id is unknown, or its terminal event has
  /// already been delivered — a stream ends on delivery, and its id is spent from then on. Both
  /// answer the same way, for the same reason `session-not-found` does: a host holding a stale id
  /// gets a named error, never silence that reads as "no events yet".
  pub fn stream_not_found(stream: &str) -> Self {
    EngineError {
      code: "stream-not-found".to_string(),
      category: "session".to_string(),
      message: format!("event stream '{stream}' does not exist or has ended"),
      details: Some(Box::new(serde_json::json!({ "stream": stream }))),
      chain: None,
    }
  }

  /// `contract-version-unsupported` (spec §10.2): the source carried a document this engine does
  /// not read as a contract. ADR 0011's whole point is that identification comes first, so this is
  /// the answer for a v1–v4 pact (plan task 5.4 gives those their own path) and for anything else
  /// that is simply not a contract — naming what was found, because "no `$format`" on its own
  /// sends a reader looking in the wrong place.
  pub fn not_a_contract(index: usize, found: Option<&str>) -> Self {
    EngineError {
      code: "contract-version-unsupported".to_string(),
      category: "document".to_string(),
      message: match found {
        Some(found) => format!("contract {index} is not a Janus contract (found {found})"),
        None => format!("contract {index} is neither a Janus contract nor a v1–v4 pact"),
      },
      details: Some(Box::new(
        serde_json::json!({ "index": index, "found": found, "expected": crate::contract::FORMAT }),
      )),
      chain: None,
    }
  }

  /// `hook-config-invalid` (lifecycle-hooks spec §11): the resolved hook configuration is wrong
  /// about itself — an unknown point, a duplicate name, a change the point does not permit. A
  /// document the user authored, so it is reported with positions and before the first exchange:
  /// a hook failure that happens during a run is an outcome, not an error (§5.3).
  pub fn hook_config_invalid(problems: &[crate::error::Problem]) -> Self {
    EngineError {
      code: "hook-config-invalid".to_string(),
      category: "document".to_string(),
      message: "hook configuration is not valid".to_string(),
      details: Some(Box::new(serde_json::json!({ "problems": problems }))),
      chain: None,
    }
  }

  /// `hook-unresolved` (lifecycle-hooks spec §11): the loader could not resolve the configuration —
  /// an unset variable, a file or script it could not read. Raised by the loader, which is where
  /// the file system is; `details` names the `variable` or the `path`, and `causes` are why.
  pub fn hook_unresolved(own: impl Into<String>, details: Value, causes: Vec<crate::chain::Layer>) -> Self {
    let own = own.into();
    let (message, chain) = if causes.is_empty() {
      (own, None)
    } else {
      let mut chain = vec![crate::chain::Layer::coded("hook-unresolved", &own)];
      chain.extend(causes);
      (crate::chain::joined(&chain), Some(chain))
    };
    EngineError {
      code: "hook-unresolved".to_string(),
      category: "document".to_string(),
      message,
      details: Some(Box::new(details)),
      chain,
    }
  }

  /// `hook-unavailable` (lifecycle-hooks spec §11): an implementation kind this embedding cannot
  /// run, or a `component` hook naming a component nobody registered. In the `component` category
  /// because "this embedding cannot run that" is the same fact as an unsatisfiable component
  /// requirement, and a host should handle it the same way — never by running anyway, because a
  /// degraded run that silently skipped a signing hook is worse than no run.
  pub fn hook_unavailable(kind: &str, hook: &str, available: &[String]) -> Self {
    EngineError {
      code: "hook-unavailable".to_string(),
      category: "component".to_string(),
      message: format!("hook '{hook}' needs implementation kind '{kind}', which this engine cannot run"),
      details: Some(Box::new(serde_json::json!({
        "kind": kind, "hook": hook, "implementations": available,
      }))),
      chain: None,
    }
  }

  /// `hook-unavailable` for a `component` hook (ADR 0121 decision 4): the component it names cannot run
  /// it, because it names none, names one that is not a hook component of this run, or names one whose
  /// handshake does not declare the hook's point. `details` says which component and which points.
  pub fn hook_component_unavailable(
    hook: &str,
    component: &crate::hooks::ComponentUnavailable,
    available: &[String],
  ) -> Self {
    let mut details = serde_json::json!({
      "kind": "component", "hook": hook, "implementations": available, "point": component.point,
    });
    if let Some(name) = &component.name {
      details["component"] = serde_json::json!(name);
    }
    if let Some(points) = &component.points {
      details["points"] = serde_json::json!(points);
    }
    EngineError {
      code: "hook-unavailable".to_string(),
      category: "component".to_string(),
      message: component.message(hook),
      details: Some(Box::new(details)),
      chain: None,
    }
  }

  /// `handle-not-found` (spec §10.2): a stale, unknown, or already-ended interaction handle.
  pub fn handle_not_found(handle: &str) -> Self {
    EngineError {
      code: "handle-not-found".to_string(),
      category: "session".to_string(),
      message: format!("interaction handle '{handle}' does not exist in this session"),
      details: Some(Box::new(serde_json::json!({ "handle": handle }))),
      chain: None,
    }
  }

  /// `variant-not-found` (variant-semantics spec §8): `serve-variant` named an id that is not in
  /// this interaction's current selection.
  pub fn variant_not_found(variant: &str, selection: &[String]) -> Self {
    EngineError {
      code: "variant-not-found".to_string(),
      category: "session".to_string(),
      message: format!("'{variant}' is not in this interaction's selection"),
      details: Some(Box::new(
        serde_json::json!({ "variant": variant, "selection": selection }),
      )),
      chain: None,
    }
  }

  /// `variant-not-found` for `verification/verify` (variant-semantics spec §5.1, §8; ADR 0041):
  /// the run's filter names ids that no document in it records. `variant` is the first of them, as
  /// `serve-variant`'s names its one, and `recorded` the ids the documents do record.
  pub fn variant_not_recorded(unknown: &[String], recorded: &[String]) -> Self {
    let names = unknown
      .iter()
      .map(|id| format!("'{id}'"))
      .collect::<Vec<_>>()
      .join(", ");
    let message = match unknown {
      [_] => format!("no document in this run records the variant {names}"),
      _ => format!("no document in this run records the variants {names}"),
    };
    // What they do record, in the message as well as the details: it is the remedy.
    let recorded_names = recorded
      .iter()
      .map(|id| format!("'{id}'"))
      .collect::<Vec<_>>()
      .join(", ");
    let message = match recorded {
      [] => format!("{message}; they record none"),
      _ => format!("{message}; they record {recorded_names}"),
    };
    EngineError {
      code: "variant-not-found".to_string(),
      category: "session".to_string(),
      message,
      details: Some(Box::new(serde_json::json!({
        "variant": unknown.first(),
        "recorded": recorded,
      }))),
      chain: None,
    }
  }

  /// `filter-matches-nothing` for `verification/verify` (ADR 0053): the run's `options.filter`
  /// admits no interaction of the documents in it. `filter` is the filter as given, and
  /// `interactions` how many the documents hold.
  pub fn filter_matches_nothing(filter: &serde_json::Value, interactions: usize) -> Self {
    EngineError {
      code: "filter-matches-nothing".to_string(),
      category: "session".to_string(),
      message: format!(
        "the run's filter matches none of the {} in its documents, so it would verify nothing",
        match interactions {
          1 => "1 interaction".to_string(),
          n => format!("{n} interactions"),
        }
      ),
      details: Some(Box::new(serde_json::json!({
        "filter": filter,
        "interactions": interactions,
      }))),
      chain: None,
    }
  }

  /// `variant-budget-exceeded` (variant-semantics spec §3.6, §8): the selection would exceed
  /// `max-variants`. Naming the space size, the selection size it would have been, the budget,
  /// and the dimensions contributing the most points is what turns this into a decision the
  /// author can act on rather than a bare rejection.
  pub fn variant_budget_exceeded(space: u64, selected: usize, budget: u64, dimensions: &[String]) -> Self {
    EngineError {
      code: "variant-budget-exceeded".to_string(),
      category: "document".to_string(),
      message: format!("the selection would need {selected} variants, above the budget of {budget}"),
      details: Some(Box::new(serde_json::json!({
        "space": space, "selected": selected, "budget": budget, "dimensions": dimensions,
      }))),
      chain: None,
    }
  }

  /// `interaction-invalid` (spec §8.2, §10.2), for a malformed sampling policy or an
  /// unresolvable/ambiguous dimension reference within it (variant-semantics spec §8) — the same
  /// code `add-interaction` uses, since both report the same shape of problem.
  pub fn invalid_policy(problems: &[crate::error::Problem]) -> Self {
    EngineError {
      code: "interaction-invalid".to_string(),
      category: "document".to_string(),
      message: "sampling policy is not valid".to_string(),
      details: Some(Box::new(serde_json::json!({ "problems": problems }))),
      chain: None,
    }
  }

  /// `component-unavailable` (spec §10.2, component-interfaces spec §11): no component answers
  /// for the named transport/content kind at all — as distinct from `component-failed`, where one
  /// exists but errored.
  pub fn component_unavailable(component: &str) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!("no '{component}' component is loaded"),
      details: Some(Box::new(serde_json::json!({ "component": component }))),
      chain: None,
    }
  }

  /// `component-unavailable` for a v1–v4 interaction that needs pact-plugins plugins (staged plan
  /// S1.8), which this engine cannot load: `component` names the first as a requirement
  /// (component-interfaces spec §11.3), `plugins` lists every one, and `reason` is `pact-plugin`.
  /// `plugins` is never empty.
  pub fn pact_plugins_unavailable(plugins: &[String]) -> Self {
    let named = plugins
      .iter()
      .map(|plugin| format!("'{plugin}'"))
      .collect::<Vec<_>>()
      .join(", ");
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!(
        "this interaction needs the pact {} {named}, and this engine cannot load pact plugins",
        if plugins.len() == 1 { "plugin" } else { "plugins" }
      ),
      details: Some(Box::new(serde_json::json!({
        "component": format!("pact-plugin/{}", plugins.first().map_or("", String::as_str)),
        "plugins": plugins,
        "reason": "pact-plugin",
      }))),
      chain: None,
    }
  }

  /// [`EngineError::pact_plugins_unavailable`] for a run that could have bridged the plugins (ADR 0110
  /// decision 5): `why` says what stopped it (`no-bridge`, `transport`, `rules`, `kind`), and `message`
  /// says it in the legacy layer's words.
  pub fn pact_plugin_refused(plugins: &[String], why: &str, message: String) -> Self {
    let mut error = EngineError::pact_plugins_unavailable(plugins);
    error.message = message;
    if let Some(details) = error.details.as_deref_mut() {
      details["why"] = serde_json::json!(why);
    }
    error
  }

  /// `component-unavailable` naming `hook/produce-message` (staged plan S1.7): a message interaction
  /// whose message no `produce-message` hook produced, so the provider was never asked for it.
  /// `reason` is `message-not-produced` and `part` names the part the plan scores.
  /// A provider state no `state-setup` hook handles, when the run's `unhandled-states` option says
  /// to fail it (ADR 0058): the exchange is not run, since the provider was never put in the state.
  pub fn state_unhandled(state: &str) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!(
        "no state-setup hook handles the provider state '{state}', so the exchange was not run"
      ),
      details: Some(Box::new(serde_json::json!({
        "component": "hook/state-setup",
        "reason": "state-unhandled",
        "state": state,
      }))),
      chain: None,
    }
  }

  pub fn message_not_produced(part: &str) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!(
        "no produce-message hook produced the '{part}' this interaction's message is scored from, so \
         the provider was never asked for it"
      ),
      details: Some(Box::new(serde_json::json!({
        "component": "hook/produce-message",
        "reason": "message-not-produced",
        "part": part,
      }))),
      chain: None,
    }
  }

  /// `component-unavailable` naming `broker` (spec §8.7, ADR 0032): the broker client is a native
  /// host capability, and this engine has none — the offline WASM artifact never does.
  pub fn broker_unavailable(what: &str) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!("this engine has no Pact Broker client, so it cannot {what}"),
      details: Some(Box::new(serde_json::json!({ "component": "broker" }))),
      chain: None,
    }
  }

  /// `component-unavailable` naming `background` (ADR 0062): this embedding registered nothing to
  /// run work beside the frame stream, so an operation that needs it cannot start.
  pub fn background_unavailable(what: &str) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: format!("this engine cannot run work in the background, so it cannot {what}"),
      details: Some(Box::new(serde_json::json!({ "component": "background" }))),
      chain: None,
    }
  }

  /// `pacts-not-found` (spec §8.3, §10.2): a `broker` source whose selectors selected nothing. The
  /// selectors are the user's, so it is theirs to fix.
  pub fn pacts_not_found(provider: &str) -> Self {
    EngineError {
      code: "pacts-not-found".to_string(),
      category: "document".to_string(),
      message: format!("the broker has no pacts for '{provider}' that the consumer version selectors select"),
      details: Some(Box::new(serde_json::json!({ "provider": provider }))),
      chain: None,
    }
  }

  /// `component-unavailable` for a declared component that could not be resolved, or a requirement
  /// nothing satisfies (component-interfaces spec §11.3): `details` says which case.
  pub fn component_unresolved(unavailable: &crate::component::Unavailable) -> Self {
    EngineError {
      code: "component-unavailable".to_string(),
      category: "component".to_string(),
      message: unavailable.message.clone(),
      details: Some(Box::new(unavailable.details.clone())),
      chain: None,
    }
  }

  /// `component-failed` (spec §10.2): a loaded component answered with an error, passed through
  /// opaquely (`details.error`) — the kernel does not understand a component error's interior and
  /// MUST NOT translate it (design 2.6).
  ///
  /// Its chain (ADR 0054 decision 2) is this error's own layer, then the component's chain, or the
  /// component error itself as one layer when it has none: the component's layers are copied into
  /// place, never read for meaning.
  pub fn component_failed(component: &str, error: &crate::component::ComponentError) -> Self {
    let own = format!("the '{component}' component failed");
    let mut chain = vec![crate::chain::Layer::coded("component-failed", &own)];
    chain.extend(error.layers());
    EngineError {
      code: "component-failed".to_string(),
      category: "component".to_string(),
      message: format!("{own}: {}", error.message),
      details: Some(Box::new(
        serde_json::json!({ "component": component, "error": error }),
      )),
      chain: Some(chain),
    }
  }

  /// `contract-invalid` for a document a host handed in to be read — a source to verify, a pact to
  /// upgrade or explain — that is not a contract or pact this engine can read, at `problems`.
  pub fn document_invalid(problems: &[crate::error::Problem]) -> Self {
    EngineError {
      code: "contract-invalid".to_string(),
      category: "document".to_string(),
      message: "the document is not a contract or pact this engine can read".to_string(),
      details: Some(Box::new(serde_json::json!({ "problems": problems }))),
      chain: None,
    }
  }

  /// `contract-invalid` (contract-file spec §11, §4.2): the session's own state could never
  /// validly produce a contract — currently only two interactions sharing a description and
  /// state list. `problems` carries RFC 6901 pointers into the contract that would have been
  /// written.
  pub fn contract_invalid(problems: &[crate::error::Problem]) -> Self {
    EngineError {
      code: "contract-invalid".to_string(),
      category: "document".to_string(),
      message: "the session's interactions cannot produce a valid contract".to_string(),
      details: Some(Box::new(serde_json::json!({ "problems": problems }))),
      chain: None,
    }
  }

  /// Design 2.8 §8's error table, for the two documents a subsumption check reads: "not a
  /// provider shape" is `contract-invalid`, a major this checker does not implement is
  /// `contract-version-unsupported`, and a structurally invalid document carries positions. It
  /// names the *member* it was handed rather than an index, because a check takes two documents of
  /// different kinds and "contract 0 is not a Janus contract" would send a reader to the wrong one.
  pub fn document_error(member: &'static str, error: &crate::contract::ContractError) -> Self {
    use crate::contract::ContractError;
    let (code, details) = match error {
      ContractError::VersionUnsupported { format } => (
        "contract-version-unsupported",
        serde_json::json!({ "member": member, "found": format }),
      ),
      ContractError::NotAContract => ("contract-invalid", serde_json::json!({ "member": member })),
      ContractError::Invalid { problems } => (
        "contract-invalid",
        serde_json::json!({ "member": member, "problems": problems }),
      ),
    };
    EngineError {
      code: code.to_string(),
      category: "document".to_string(),
      message: format!("'{member}': {error}"),
      details: Some(Box::new(details)),
      chain: None,
    }
  }

  /// `document-mismatched` (spec §10.2): two documents that are each valid but not about the
  /// same thing — a consumer contract checked against another provider's shape. Refused rather
  /// than answered, because the answer would be a report in which nothing matched, which reads
  /// like "this provider publishes nothing" instead of "you passed the wrong file".
  pub fn documents_mismatched(contract: &str, shape: &str) -> Self {
    EngineError {
      code: "document-mismatched".to_string(),
      category: "document".to_string(),
      message: format!("the contract is for provider '{contract}' and the provider shape is for '{shape}'"),
      details: Some(Box::new(
        serde_json::json!({ "member": "provider", "contract": contract, "provider-shape": shape }),
      )),
      chain: None,
    }
  }

  /// `internal` (spec §10.1): the dispatch boundary's own panic-catch. A panic reaching this
  /// constructor is itself a bug — it exists so a panic never crosses the pipe.
  pub fn internal(message: impl Into<String>) -> Self {
    EngineError {
      code: "internal".to_string(),
      category: "internal".to_string(),
      message: message.into(),
      details: None,
      chain: None,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn ok_response_carries_no_error_member() {
    let response = ResponseFrame::ok("r-1", serde_json::json!({ "session": "cs-1" }));
    let value = serde_json::to_value(&response).unwrap();
    assert_eq!(value["type"], "response");
    assert_eq!(value["id"], "r-1");
    assert_eq!(value["ok"]["session"], "cs-1");
    assert!(value.get("error").is_none());
  }

  #[test]
  fn err_response_carries_no_ok_member() {
    let response = ResponseFrame::err("r-1", EngineError::handshake_required());
    let value = serde_json::to_value(&response).unwrap();
    assert_eq!(value["error"]["code"], "handshake-required");
    assert_eq!(value["error"]["category"], "protocol");
    assert!(value.get("ok").is_none());
  }

  #[test]
  fn interaction_invalid_serializes_pointer_and_message() {
    let problems = vec![crate::error::Problem {
      pointer: "/response/body/shape/id".to_string(),
      message: "unknown shape operator 'tpye'".to_string(),
    }];
    let error = EngineError::interaction_invalid(&problems);
    let value = serde_json::to_value(&error).unwrap();
    assert_eq!(
      value["details"]["problems"][0]["pointer"],
      "/response/body/shape/id"
    );
    assert_eq!(
      value["details"]["problems"][0]["message"],
      "unknown shape operator 'tpye'"
    );
  }
}
