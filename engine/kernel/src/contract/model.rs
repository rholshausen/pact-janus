//! The Janus contract model (contract-file spec §2–§7, `schemas/v1/contract.schema.json`).
//!
//! Every struct here mirrors one of the schema's `$defs`, field for field, **in the schema's own
//! property order** — `serde_json` serializes a struct's fields in declaration order (unlike a
//! map, which it would sort or leave insertion-ordered), so this is what makes ADR 0011 §2.4's
//! canonical member order fall out of the type instead of a hand-rolled serializer.
//!
//! Anything the schema calls opaque — shape nodes, the selection report, a variant's assignment,
//! state parameters and variant-param bindings — stays a `BTreeMap`/`Value` here. Shapes are
//! design 2.2's business, the selection report and variant bindings are design 2.3's; re-typing
//! them in the contract model would mean re-deriving their semantics in a second place. A `Value`
//! keeps its members in the order they arrived (ADR 0037), so each opaque member is written by
//! [`super::canonical`]'s rule for what it is: a record by name, a shape canonically, a document
//! as it arrived.

use crate::common::{ContentTypes, Requirement, State, Transport};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// One part's shapes: slot name -> shape node. Each value is design 2.2's shape document, opaque
/// here (contract-file spec's `ShapePart`).
pub type ShapePart = BTreeMap<String, Value>;

/// One part's recorded values: slot name -> slot value (contract-file spec's `ValuePart`).
pub type ValuePart = BTreeMap<String, SlotValue>;

/// A Janus contract (`contract.schema.json`'s root). `$format` is first by construction: it is the
/// first field declared here, and `serde_json` never reorders struct fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contract {
  #[serde(rename = "$format")]
  pub format: String,
  #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
  pub schema: Option<String>,
  pub consumer: Party,
  pub provider: Party,
  pub interactions: Vec<Interaction>,
  /// Each configuration an interaction's `plugins` names, by its digest (contract-file spec §7.1, ADR
  /// 0115). Opaque here: only the v1–v4 layer reads a plugin's configuration.
  #[serde(
    rename = "plugin-configurations",
    skip_serializing_if = "Option::is_none",
    serialize_with = "super::canonical::optional_record_map",
    default
  )]
  pub plugin_configurations: Option<BTreeMap<String, Value>>,
  /// Each schema an interaction's `content-schemas` names, by the digest of its octets (contract-file
  /// spec §5.7, ADR 0123): what a content component needs to read a slot as the consumer declared it,
  /// such as a protobuf message's descriptors.
  #[serde(rename = "content-schemas", skip_serializing_if = "Option::is_none", default)]
  pub content_schemas: Option<BTreeMap<String, SlotValue>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub metadata: Option<Metadata>,
}

/// The format token this crate writes (contract-file spec §2.3). It reads
/// [`crate::persisted::CONTRACT_FORMAT`]'s every spelling.
pub const FORMAT: &str = crate::persisted::CONTRACT_FORMAT.writes();

/// A named party — consumer or provider. Member name and the path to `name` are fixed by
/// contract-file spec §3.1 so brokers already deployed read them correctly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Party {
  pub name: String,
}

/// One interaction: its shape recorded once, and the evidence of every variant exercised
/// (contract-file spec §4). Identity is `description` plus `states` (§4.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interaction {
  pub description: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub transport: Option<Transport>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub states: Option<Vec<State>>,
  /// Part name -> slot name -> shape (opaque; design 2.2 owns the shape's own interior).
  #[serde(serialize_with = "super::canonical::shape_parts")]
  pub parts: BTreeMap<String, ShapePart>,
  /// Declared content types (contract-file spec §5.5, ADR 0020), recorded as the author wrote them.
  #[serde(rename = "content-types", skip_serializing_if = "Option::is_none")]
  pub content_types: Option<ContentTypes>,
  /// The digests of the schemas its slots are read with (contract-file spec §5.7, ADR 0123), in
  /// order, each stored once in the contract's `content-schemas`. Absent when there were none.
  #[serde(rename = "content-schemas", skip_serializing_if = "Option::is_none", default)]
  pub content_schemas: Option<Vec<String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub requires: Option<Vec<Requirement>>,
  /// The pact plugins it was configured with (contract-file spec §7.1, ADR 0115), in name order.
  /// Absent when there were none.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub plugins: Option<Vec<InteractionPlugin>>,
  /// The members whose values the writer redacted (contract-file spec §5.6, ADR 0074), as paths:
  /// `request.headers.authorization`. Absent when there were none.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub redacted: Option<Vec<String>>,
  /// The interaction's own sampling policy (contract-file spec §4.1, ADR 0080), its dimension
  /// references resolved to full ids. Absent when the specification had none.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub policy: Option<Value>,
  pub selection: RecordedSelection,
}

impl Interaction {
  /// The interaction specification this recorded interaction was written from (protocol spec §8.2):
  /// its description, transport, states, shapes, declared content types and requirements, without
  /// the variants it recorded.
  pub fn spec_document(&self) -> Value {
    let mut document = serde_json::json!({
      "description": self.description,
      "parts": self.parts,
    });
    let map = document.as_object_mut().expect("a json! object literal");
    if let Some(transport) = &self.transport {
      map.insert("transport".to_string(), serde_json::json!(transport));
    }
    if let Some(states) = &self.states {
      map.insert("states".to_string(), serde_json::json!(states));
    }
    if let Some(content_types) = &self.content_types {
      map.insert("content-types".to_string(), serde_json::json!(content_types));
    }
    if let Some(requires) = &self.requires {
      map.insert("requires".to_string(), serde_json::json!(requires));
    }
    if let Some(policy) = &self.policy {
      map.insert("policy".to_string(), policy.clone());
    }
    document
  }
}

/// A pact plugin an interaction was configured with (contract-file spec §7.1, ADR 0115): the version a
/// run loads, which `requires`' majors cannot say, and the digest its configuration is stored under in
/// the contract's `plugin-configurations`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionPlugin {
  pub name: String,
  pub version: String,
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub configuration: Option<String>,
}

/// Design 2.3's variant-selection document plus this design's evidence
/// (contract-file spec §5.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedSelection {
  pub variants: Vec<RecordedVariant>,
  /// Design 2.3's selection report, opaque here.
  #[serde(serialize_with = "super::canonical::record_map")]
  pub report: BTreeMap<String, Value>,
}

/// One exercised variant: its identity from design 2.3, and the concrete values it produced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedVariant {
  pub id: String,
  /// Why this variant is in the selection (variant-semantics spec §3.9's own document); optional
  /// there, but a writer that computed a selection always has it, so this format always records
  /// it (contract-file spec examples §3).
  pub origin: crate::variant::Origin,
  /// The assignment is the truth and `id` is its name (variant-semantics spec §2.2); opaque here.
  #[serde(serialize_with = "super::canonical::record_list")]
  pub assignment: Vec<Value>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub states: Option<Vec<ResolvedState>>,
  /// Part name -> slot name -> the concrete value produced.
  pub parts: BTreeMap<String, ValuePart>,
}

/// A state as one variant needs it: resolved values only, never bindings (variant-semantics
/// spec §6.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedState {
  pub name: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub params: Option<BTreeMap<String, Value>>,
}

/// The value a slot carried, always wrapped (contract-file spec §5.3): a bare value with a
/// sibling tag would be ambiguous against user data that happens to have that member.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotValue {
  /// `null` means the slot carried a null; the slot being empty is expressed by omitting its key
  /// from the enclosing `ValuePart`, never by a special `content` value (contract-file spec §5.3).
  pub content: Value,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub encoded: Option<String>,
  #[serde(rename = "content-type", skip_serializing_if = "Option::is_none")]
  pub content_type: Option<String>,
}

/// How the file came to exist. Deliberately outside the contract's content-addressed identity
/// (contract-file spec §3.2) — never `pactSpecification` (ADR 0011).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub writer: Option<BTreeMap<String, String>>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub created: Option<String>,
  #[serde(rename = "build-url", skip_serializing_if = "Option::is_none")]
  pub build_url: Option<String>,
  /// The declared components the writer loaded (ADR 0097), in name order, then by source.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub components: Option<Vec<RecordedComponent>>,
}

/// A declared component a session or run loaded (ADR 0097): who its handshake said it is, and where
/// its bytes came from. A contract's `metadata.components` and a verification summary's `components`
/// both list these.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedComponent {
  pub name: String,
  pub version: String,
  pub source: RecordedSource,
}

/// Where a recorded component's bytes came from: the declaration's `kind`, an `oci` source's
/// reference without its digest, and the digest a declaration would pin. Never a `file` source's
/// path, which differs between machines, and never a credential. `signer` is the signer the loader
/// verified, when the declaration named one (ADR 0099).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedSource {
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reference: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub digest: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub signer: Option<crate::component::Signer>,
}

impl RecordedComponent {
  /// Sorts and deduplicates a list of recorded components: by name, then by the canonical bytes of
  /// the source, so a merged contract's list does not depend on which writer came first.
  pub fn normalise(components: &mut Vec<RecordedComponent>) {
    components.sort_by(|a, b| {
      a.name
        .cmp(&b.name)
        .then_with(|| a.version.cmp(&b.version))
        .then_with(|| {
          let bytes = |c: &RecordedComponent| serde_json::to_vec(&c.source).unwrap_or_default();
          bytes(a).cmp(&bytes(b))
        })
    });
    components.dedup();
  }
}
