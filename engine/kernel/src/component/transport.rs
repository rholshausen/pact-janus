//! The transport interface's request/result documents and native-binding trait
//! (component-interfaces spec §5, `schemas/v1/transport.schema.json`): five role-neutral
//! primitives plus a disposition. Field names and structure mirror the schema; `instance` is
//! always engine-assigned (spec §3.4) and carried as a plain `String` rather than a wrapper type.

use super::ComponentError;
use super::parts::Parts;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Start {
  pub instance: String,
  pub kind: String,
  pub role: String,
  pub options: Option<Value>,
  /// What a serve instance of a kind that [`TransportComponent::hosts`] its mock serves, each the parts a
  /// verifier would give `prepare` (spec §5.3.1, ADR 0117). Empty for any other.
  pub exchanges: Vec<Parts>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StartResult {
  /// An open `EndpointDescriptor` (spec §4): host/port for HTTP, broker/topic for messaging,
  /// whatever else a transport needs — never assumed to be a URL.
  pub endpoint: Value,
}

#[derive(Debug, Clone)]
pub struct Stop {
  pub instance: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopResult {
  /// What a mock its kind [`TransportComponent::hosts`] found, as its answering part (spec §5.3.1, ADR
  /// 0117). `None` for any other instance.
  pub reply: Option<Parts>,
}

/// Builds the request a send will carry, for a kind that [`TransportComponent::prepares`] (spec §5.2.1,
/// ADR 0114).
#[derive(Debug, Clone)]
pub struct Prepare {
  pub instance: String,
  /// The parts the engine would otherwise have sent.
  pub parts: Parts,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrepareResult {
  /// The request: what `before-request` hooks see and may change, and the send then carries.
  pub parts: Parts,
}

#[derive(Debug, Clone)]
pub struct Send {
  pub instance: String,
  pub parts: Parts,
  /// What `prepare` was given, when `parts` are what it answered (ADR 0114 decision 2). No hook sees
  /// them.
  pub prepared_from: Option<Parts>,
  pub await_reply: bool,
  pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SendResult {
  pub reply: Option<Parts>,
  /// Lines for a person to read, which nothing scores (ADR 0114 decision 5).
  pub output: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PollInbound {
  pub instance: String,
  pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PollInboundResult {
  pub inbound: Option<Inbound>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inbound {
  pub event: String,
  pub parts: Parts,
  pub expects_reply: bool,
}

#[derive(Debug, Clone)]
pub struct Reply {
  pub instance: String,
  pub event: String,
  pub parts: Parts,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplyResult {}

#[derive(Debug, Clone)]
pub struct Dispose {
  pub instance: String,
  pub event: String,
  pub disposition: String,
  /// Why, for the transport to say in its own way: a `reject` of an arrival that did not match
  /// carries `{ "mismatches": [...] }` (kernel-boundary review finding 9, staged plan S1.7).
  pub details: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisposeResult {}

/// Part name -> the slot names in it that carry content (component-interfaces spec §5.5).
pub type ContentSlots = std::collections::BTreeMap<String, Vec<String>>;

/// Part name -> the slot names in it whose values tell an exchange's outcomes apart
/// (component-interfaces spec §5.10, ADR 0086 decision 4).
pub type OutcomeSlots = std::collections::BTreeMap<String, Vec<String>>;

/// Which of a transport's parts starts an exchange and which answers it (component-interfaces spec
/// §5.7, staged plan S1.7). The engine reads part names from here and never spells one: HTTP's are
/// `request` and `response`, and a transport whose kind has no answer, such as a published message,
/// has none (kernel-boundary review finding 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeParts {
  /// The part an exchange starts with: what a drive instance sends, and what a serve instance
  /// receives.
  pub initiating: String,
  /// The part that answers it: what a drive instance's reply carries, and what a serve instance
  /// replies with.
  pub answering: Option<String>,
}

/// What a transport kind declares that is not I/O (ADR 0094 decision 1): which part answers an
/// exchange, which slots tell its outcomes apart, and which members carry credentials. What a
/// recording reads an observation through (ADR 0086 decision 3) and what a session redacts (ADR
/// 0074). An embedding with no transport for a kind may still hold its declarations
/// (`Engine::register_kind`), as the WASM engine holds HTTP's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindDeclarations {
  pub exchange_parts: ExchangeParts,
  pub outcome_slots: OutcomeSlots,
  pub credential_members: crate::redaction::CredentialMembers,
}

impl KindDeclarations {
  /// What `transport` declares.
  pub fn of(transport: &dyn TransportComponent) -> KindDeclarations {
    KindDeclarations {
      exchange_parts: transport.exchange_parts(),
      outcome_slots: transport.outcome_slots(),
      credential_members: transport.credential_members(),
    }
  }
}

/// Native binding (spec §9.1): one method per operation, taking that operation's request document
/// and returning `Result<ResultDocument, ComponentError>` — the same documents a byte-pipe binding
/// would carry, passed as in-memory values instead.
///
/// `Send + Sync`: component-interfaces spec §3.4 — "the engine names instances, one component
/// answers all of them" — is exactly the shape a live passive exchange needs (plan task 4.5): the
/// engine polls a running instance for inbound traffic from a background thread while the
/// protocol dispatch thread may concurrently arm a different interaction against it, so a
/// component must be safely callable from more than one thread. `HttpTransport`'s own
/// `Mutex<HashMap<...>>` is exactly this contract already; the bound just makes it a requirement
/// rather than an accident.
// `Send`/`Sync` qualified with `::std::marker` because this module's own `Send` request struct
// (below) would otherwise shadow the auto trait of the same name.
pub trait TransportComponent: ::std::marker::Send + ::std::marker::Sync {
  /// Which slots of which parts carry content (component-interfaces spec §5.5), as part name ->
  /// slot names: the ones the engine encodes through a content component when it produces parts
  /// for this transport. Every other slot is handed over as its plain JSON value. The in-tree form
  /// of `TransportContribution.content-slots` — required, so no transport is silently mistaken for
  /// one whose slots are all plain.
  fn content_slots(&self) -> ContentSlots;
  /// Which part starts an exchange and which answers it: the in-tree form of
  /// `TransportContribution.exchange-parts`.
  fn exchange_parts(&self) -> ExchangeParts;
  /// Which members of which slots carry credentials (component-interfaces spec §5.8, ADR 0074), as
  /// part name -> slot name -> member names: what the engine redacts from a contract and a report
  /// unless a session keeps it. The in-tree form of `TransportContribution.credential-members`; none
  /// unless a transport says so.
  fn credential_members(&self) -> crate::redaction::CredentialMembers {
    crate::redaction::CredentialMembers::new()
  }
  /// Which slots of which parts tell one exchange's outcome from another's (component-interfaces
  /// spec §5.10, ADR 0086 decision 4), as part name -> slot names: what a recorder keeps a provider
  /// shape's entries apart by, so that one operation's answers of different kinds do not widen each
  /// other. The in-tree form of `TransportContribution.outcome-slots`; none unless a transport says so.
  fn outcome_slots(&self) -> OutcomeSlots {
    OutcomeSlots::new()
  }
  /// Whether a driven exchange of `kind` has its request built by [`TransportComponent::prepare`]
  /// before the hooks see it (spec §5.2.1, ADR 0114). The in-tree form of
  /// `TransportContribution.prepares`; a transport does not unless it says so.
  fn prepares(&self, _kind: &str) -> bool {
    false
  }
  /// Whether a serve instance of `kind` is a mock of the component's own (spec §5.3.1, ADR 0117): given
  /// what it serves as it starts, it matches and answers what arrives, and says what it found as it stops.
  /// The in-tree form of `TransportContribution.hosts`; a transport does not unless it says so.
  fn hosts(&self, _kind: &str) -> bool {
    false
  }
  fn start(&self, req: Start) -> Result<StartResult, ComponentError>;
  fn stop(&self, req: Stop) -> Result<StopResult, ComponentError>;
  /// `transport/prepare`, called only for a kind that [`TransportComponent::prepares`].
  fn prepare(&self, _req: Prepare) -> Result<PrepareResult, ComponentError> {
    Err(ComponentError::operation_unsupported("transport/prepare"))
  }
  fn send(&self, req: Send) -> Result<SendResult, ComponentError>;
  fn poll_inbound(&self, req: PollInbound) -> Result<PollInboundResult, ComponentError>;
  fn reply(&self, req: Reply) -> Result<ReplyResult, ComponentError>;
  fn dispose(&self, req: Dispose) -> Result<DisposeResult, ComponentError>;
}
