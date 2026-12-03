//! The component interfaces (design 2.6, plan task 4.2): what the kernel loads behind it. This
//! module is the **native binding** (spec §9.1) — traits and in-memory request/result documents,
//! implemented by built-in component crates (`engine/component-http`, `engine/component-json`)
//! that this crate deliberately does not depend on, so the kernel itself stays free of HTTP/JSON
//! knowledge (AGENTS.md's B3, kernel-boundary-review.md).
//!
//! Out of scope here, deliberately: the WASM and subprocess runtimes themselves, which this crate
//! cannot depend on and which an embedding registers as a [`ComponentLoader`] (plan task 8.1;
//! `engine/component-host` is the WASM one). Of the matcher interface, what the engine calls is here
//! ([`matcher`]): `apply` runs a component's actions where a plan names one. What *is* here is
//! everything around a load that must not differ by binding: resolution, the handshake checks,
//! requirements ([`loader`]), routing by media type ([`registry`]), the documents the pipe carries at
//! both its ends ([`wire`]), and the conformance corpus that runs a component through each of its
//! bindings ([`conformance`], ADR 0105). The hook interface ([`hook`]) is here too, as of plan task
//! 5.3: the hook *system* around it is design 2.7's and lives in [`crate::hooks`]. See
//! `Documentation/specs/component-interfaces/spec.md`.

pub mod conformance;
mod content;
mod error;
mod generator;
mod hook;
mod loader;
mod matcher;
mod native;
mod parts;
mod registry;
mod transport;
pub mod wire;

pub use content::{
  Compile, CompileResult, ContentComponent, ContentDetection, Decode, DecodeResult, Detect, DetectResult,
  Embedded, EmbeddedDecode, EmbeddedEncode, Encode, EncodeResult, Label, LabelResult, WithSchemas,
};
pub use error::ComponentError;
pub use generator::{Generate, GenerateResult, GeneratorComponent, PactGenerators};
pub use hook::{BoundHook, HookComponent, HookPoints, Invoke};
pub use loader::{
  ComponentDeclaration, ComponentLoader, ContentSubstitutions, Fetched, FsGrant, Grants, InTree, Limits,
  Loaded, Resolved, SignatureTrust, Signer, Source, SourceAuth, Unavailable, check_requirements, resolve,
};
pub use matcher::{
  Apply, ApplyResult, Comparability, Compare, CompareResult, MatcherComponent, Prefix, PrefixResult,
  VariantSpaceOf, VariantSpaceResult,
};
pub use native::NativeComponent;
pub use parts::{Part, Parts, SlotValue};
pub use registry::{ContentRegistry, EMBEDDING_DEPTH, media_type_matches};
pub use transport::{
  ContentSlots, Dispose, DisposeResult, ExchangeParts, Inbound, KindDeclarations, OutcomeSlots, PollInbound,
  PollInboundResult, Prepare, PrepareResult, Reply, ReplyResult, Send, SendResult, Start, StartResult, Stop,
  StopResult, TransportComponent,
};
