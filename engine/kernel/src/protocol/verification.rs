//! Verification sessions and the run they drive (engine-protocol spec §7.3, §8.3; plan task 5.1):
//! the provider side of the same engine, replaying a contract's recorded variants at a running
//! provider and reporting every outcome as events.
//!
//! **The verifier is the consumer session turned around, and that is load-bearing.** It compiles
//! the *same* interaction document through the *same* plan compiler, resolves slots through the
//! *same* wire helpers ([`super::wire`]), and scores the result with the *same* interpreter. The
//! only differences are direction — `transport/send` where the mock polls, the `response` subtree
//! where the mock reads `request` — and which shape is pinned. If matching behaviour ever diverged
//! between the two sides, a green consumer test and a green verification would stop meaning the
//! same thing, which is the claim the whole design rests on.
//!
//! **Replay is by example** (variant-semantics spec §5.2): the provider sees the bytes the
//! consumer actually sent, taken from the recorded variant, never a re-derivation from the shape.
//! Nothing here re-samples (§5.1) — the contract is the sample, and the run replays all of it in
//! recorded order.
//!
//! **The run is background work** the embedding provides (ADR 0062), because `verify` must return
//! before the run finishes (spec §8.3) and a replayed request waits on the provider. An embedding
//! with none, the WASM component, refuses `verify` by name.
//!
//! Provider states are **resolved here, per variant** (variant-semantics spec §6.4, plan task
//! 5.2) rather than read from the contract's recorded values: resolution is a total function of
//! the assignment and the binding, so the verifier's own answer must equal the consumer's, and
//! checking that is free. A disagreement is reported as a warning naming both — it means the two
//! ends ran different implementations, which is worth knowing and is not the provider's fault.
//!
//! **A v1–v4 pact is a source too** (plan task 5.4), and it is deliberately *not* upgraded on the
//! way in. Each of its interactions is compiled by design 3.5's own matching-rule compiler — the
//! single home of v1–v4 cascading and precedence — and its recorded request is replayed verbatim.
//! Nothing on that path invents a shape, so nothing on it can lose one, which is what "providers
//! upgrade first at no cost" has to mean to be worth claiming. The two paths meet at [`Prepared`]:
//! past that point there is one loop, one hook sequence and one result vocabulary, so "the same
//! engine verifies both" is a property of the code rather than a claim about it. What differs is
//! confined to the two preparers — where the plan comes from, where the request comes from, and
//! how a reply's values are read back.
//!
//! What this module still does not do, and a later task picks up: `upgrade/pact` (5.5), which
//! turns a pact's matching rules into *shapes*. That is a different and lossier operation than
//! verifying the pact where it stands, and it is the reason this path exists at all.

use super::background::{Background, SpawnError, Task};
use super::contributions::Contributions;
use super::events::Stream;
use super::frame::EngineError;
use super::scope::Scope;
use super::wire::{DecodeNote, Decoded, decoded_parts, encode_slot, find_container, mismatch_json};
use crate::broker::{
  BrokerAuth, BrokerClient, BrokerDescriptor, FetchRequest, FetchedPact, InteractionResult, PublishRequest,
};
use crate::common::ContentTypes;
use crate::component::{
  ContentComponent, ExchangeParts, PactGenerators, Parts, Prepare, Send as SendRequest, Stop,
  TransportComponent, Unavailable, WithSchemas,
};
use crate::contract::{self, Contract, RecordedComponent};
use crate::error::Problem;
use crate::hooks::points::PRODUCED_PART;
use crate::hooks::{ExchangeScratch, HookRunner, Occurrence, PointOutcome};
use crate::interaction_spec::{self, InteractionSpec};
use crate::legacy::compile::{self as legacy_compile, compile_response as compile_legacy_response};
use crate::legacy::pact::{
  self as legacy_pact, MessageInteraction, PactInteraction, PluginInteraction, RequestTemplate,
};
use crate::legacy::plugins::{self as legacy_plugins, Bridged, Bridges, PluginTransport, Refused};
use crate::plan::{self, ActionApplier, Assignment, Status, execute_with, outcome};
use crate::shape::facets::{self, Contributed, FacetError};
use crate::shape::fresh;
use crate::variant::params;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Which recorded variants a run replays (variant-semantics spec §5.1). The default is all of
/// them; a host may narrow it for debugging, and a narrowed run **must be reported as filtered** —
/// a partial run is not a pass, and a summary that did not say so would read like one (ADR 0041).
/// It narrows by variant id, and by interaction as today's `--filter-*` options do (ADR 0053).
#[derive(Debug, Clone, Default)]
pub(crate) struct Filter {
  variants: Option<Vec<String>>,
  interactions: Option<InteractionFilter>,
}

/// `options.filter` (spec §8.3, ADR 0053): interactions by description, provider state and
/// consumer, as today's verifier selects them. Every member given must admit an interaction.
#[derive(Debug, Clone)]
struct InteractionFilter {
  /// Searched for in the description, unanchored, as today's `--filter-description`.
  description: Option<regex::Regex>,
  state: Option<StateFilter>,
  /// The consumers whose documents are verified, by name.
  consumers: Option<Vec<String>>,
  /// The filter as the request gave it, for the error that says it matched nothing.
  given: Value,
}

#[derive(Debug, Clone)]
enum StateFilter {
  /// An interaction one of whose provider states' names this is found in.
  Matching(regex::Regex),
  /// An interaction with no provider state: today's `--filter-no-state`.
  None,
}

impl InteractionFilter {
  fn from_option(given: &Value) -> Result<InteractionFilter, EngineError> {
    let malformed = |message: String| EngineError::malformed_frame(format!("options.filter: {message}"));
    let Value::Object(members) = given else {
      return Err(malformed("must be an object".to_string()));
    };
    let pattern = |name: &str| -> Result<Option<regex::Regex>, EngineError> {
      match members.get(name) {
        None => Ok(None),
        Some(Value::String(text)) => regex::Regex::new(text)
          .map(Some)
          .map_err(|err| malformed(format!("'{name}' is not a regular expression: {err}"))),
        Some(_) => Err(malformed(format!("'{name}' must be a string"))),
      }
    };
    let description = pattern("description")?;
    let state = match (pattern("state")?, members.get("no-state")) {
      (Some(_), Some(Value::Bool(true))) => {
        return Err(malformed(
          "'state' and 'no-state' cannot both be given: no interaction could match both".to_string(),
        ));
      }
      (Some(regex), _) => Some(StateFilter::Matching(regex)),
      (None, Some(Value::Bool(true))) => Some(StateFilter::None),
      (None, None | Some(Value::Bool(false))) => None,
      (None, Some(_)) => return Err(malformed("'no-state' must be a boolean".to_string())),
    };
    let consumers = match members.get("consumers") {
      None => None,
      Some(Value::Array(names)) if !names.is_empty() => Some(
        names
          .iter()
          .map(|name| name.as_str().map(str::to_string))
          .collect::<Option<Vec<_>>>()
          .ok_or_else(|| malformed("'consumers' must be a list of names".to_string()))?,
      ),
      Some(_) => {
        return Err(malformed(
          "'consumers' must be a list naming at least one consumer".to_string(),
        ));
      }
    };
    Ok(InteractionFilter {
      description,
      state,
      consumers,
      given: given.clone(),
    })
  }

  fn admits(&self, source: &Source, index: usize) -> bool {
    if let Some(consumers) = &self.consumers
      && !consumers.iter().any(|name| name == source.consumer())
    {
      return false;
    }
    if let Some(description) = &self.description
      && !description.is_match(source.interaction_description(index))
    {
      return false;
    }
    match &self.state {
      None => true,
      Some(StateFilter::None) => source.interaction_states(index).is_empty(),
      Some(StateFilter::Matching(regex)) => source
        .interaction_states(index)
        .iter()
        .any(|state| regex.is_match(state)),
    }
  }
}

/// When a run emits `verification/executed-plan` (spec §9.6) — the event `explain --executed`
/// reads. Off by default: an executed plan is the largest document a run produces, and a host
/// that wanted one asks.
///
/// `on-failure` is the setting that matters, and the reason the event exists at all: the moment a
/// user wants the executed plan is the moment something failed, and making them re-run the
/// interaction by hand against a values file they had to write is exactly the diagnosis experience
/// the RFC complains about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ExecutedPlans {
  #[default]
  Never,
  OnFailure,
  Always,
}

impl ExecutedPlans {
  fn from_options(options: Option<&Value>) -> ExecutedPlans {
    match options
      .and_then(|options| options.get("executed-plan"))
      .and_then(Value::as_str)
    {
      Some("always") => ExecutedPlans::Always,
      Some("on-failure") => ExecutedPlans::OnFailure,
      Some(other) => {
        tracing::warn!(value = %other, "unknown 'executed-plan' option; no executed plans will be emitted");
        ExecutedPlans::Never
      }
      None => ExecutedPlans::Never,
    }
  }
}

/// What a run reports beside its results: [`ExecutedPlans`], and whether its display text carries
/// segments, because the host declared the `segments` capability (spec §2.7, ADR 0054).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Reporting {
  executed_plans: ExecutedPlans,
  segments: bool,
}

impl Reporting {
  pub(crate) fn from_options(options: Option<&Value>, segments: bool) -> Reporting {
    Reporting {
      executed_plans: ExecutedPlans::from_options(options),
      segments,
    }
  }

  fn wants(&self, matched: bool) -> bool {
    match self.executed_plans {
      ExecutedPlans::Never => false,
      ExecutedPlans::OnFailure => !matched,
      ExecutedPlans::Always => true,
    }
  }

  /// `text` as `member` in `document`, with its segments beside it when the host asked for them.
  fn display(&self, document: &mut Value, member: &str, text: &crate::display::Marked) {
    super::display::put(document, member, text, self.segments);
  }
}

impl Filter {
  /// `options.variants` (a list) or `options.variant` (one), both naming recorded variant ids. A
  /// list naming none is refused: it could only ever replay nothing (spec §8.3).
  pub(crate) fn from_options(options: Option<&Value>) -> Result<Filter, EngineError> {
    let Some(options) = options else {
      return Ok(Filter::default());
    };
    let listed = options.get("variants").and_then(Value::as_array).map(|ids| {
      ids
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect::<Vec<_>>()
    });
    if listed.as_ref().is_some_and(Vec::is_empty) {
      return Err(EngineError::malformed_frame(
        "options.variants names no variant: a run filtered to nothing would replay nothing",
      ));
    }
    let single = options
      .get("variant")
      .and_then(Value::as_str)
      .map(|id| vec![id.to_string()]);
    let interactions = options
      .get("filter")
      .map(InteractionFilter::from_option)
      .transpose()?;
    Ok(Filter {
      variants: listed.or(single),
      interactions,
    })
  }

  fn admits(&self, id: &str) -> bool {
    match &self.variants {
      None => true,
      Some(ids) => ids.iter().any(|wanted| wanted == id),
    }
  }

  /// Whether the run replays any of `source`'s interaction at `index`: what `options.filter` decides.
  /// Its variants are then each admitted, or not, by id.
  fn admits_interaction(&self, source: &Source, index: usize) -> bool {
    self
      .interactions
      .as_ref()
      .is_none_or(|filter| filter.admits(source, index))
  }

  /// How many of `source`'s variants the run replays.
  fn admitted(&self, source: &Source) -> usize {
    (0..source.interactions())
      .filter(|index| self.admits_interaction(source, *index))
      .map(|index| {
        source
          .interaction_variant_ids(index)
          .into_iter()
          .filter(|id| self.admits(id))
          .count()
      })
      .sum()
  }

  /// Refuse a filter that names an id no document records (variant-semantics spec §5.1, ADR 0041):
  /// it is a typo, and a run of it would replay less than it was asked to, or nothing. A run with no
  /// documents has nothing to narrow, so it is not refused.
  ///
  /// So is an interaction filter that admits nothing, in this run's documents (ADR 0053): today's
  /// verifiers pass such a run, verifying nothing.
  pub(crate) fn check(&self, sources: &[Source]) -> Result<(), EngineError> {
    if sources.is_empty() {
      return Ok(());
    }
    if let Some(wanted) = &self.variants {
      let recorded: std::collections::BTreeSet<&str> = sources.iter().flat_map(Source::variant_ids).collect();
      let unknown: Vec<String> = wanted
        .iter()
        .filter(|id| !recorded.contains(id.as_str()))
        .cloned()
        .collect();
      if !unknown.is_empty() {
        let recorded: Vec<String> = recorded.into_iter().map(str::to_string).collect();
        return Err(EngineError::variant_not_recorded(&unknown, &recorded));
      }
    }
    if let Some(filter) = &self.interactions
      && sources.iter().all(|source| self.admitted(source) == 0)
    {
      let interactions = sources.iter().map(Source::interactions).sum();
      return Err(EngineError::filter_matches_nothing(&filter.given, interactions));
    }
    Ok(())
  }

  /// Whether the filter excludes any variant `source` records: what makes a run, and a pair,
  /// filtered (ADR 0041 decision 2). A filter that admits everything leaves a whole run.
  fn narrows(&self, source: &Source) -> bool {
    (self.variants.is_some() || self.interactions.is_some()) && self.admitted(source) < source.variants()
  }
}

use crate::common::DEFAULT_TRANSPORT_KIND;
use crate::redaction::{self, Member, Redaction, Secrets};

// ---------------------------------------------------------------------------------------------
// Request documents (spec §8.3, `schemas/v1/verification.schema.json`).
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct Verify {
  pub source: ContractSource,
  pub target: VerificationTarget,
  #[serde(default)]
  pub options: Option<Value>,
}

/// Where the contracts come from. An open vocabulary. `inline` is read here; files are the host's
/// business, which keeps filesystem access out of a kernel that must build for `wasm32-wasip2`.
/// `broker` and `urls` are fetched in the run by a broker client, a native host capability (spec
/// §8.3, ADR 0032, ADR 0053); an engine with none refuses them by name before the run starts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct ContractSource {
  pub kind: String,
  #[serde(default)]
  pub contracts: Vec<Value>,
  /// For `broker`: which broker, and how to reach it.
  #[serde(default)]
  pub broker: Option<BrokerDescriptor>,
  /// For `broker`: the provider whose pacts to fetch.
  #[serde(default)]
  pub provider: Option<String>,
  #[serde(default)]
  pub consumer_version_selectors: Vec<Value>,
  #[serde(default)]
  pub provider_branch: Option<String>,
  #[serde(default)]
  pub provider_tags: Vec<String>,
  #[serde(default)]
  pub include_pending: bool,
  #[serde(default)]
  pub include_wip_since: Option<String>,
  #[serde(default = "pacts_required")]
  pub require_pacts: bool,
  /// For `urls`: the pacts, by URL (ADR 0053).
  #[serde(default)]
  pub urls: Vec<String>,
  /// For `urls`: the credentials each is fetched with, as a broker descriptor's.
  #[serde(default)]
  pub auth: Option<BrokerAuth>,
  /// For `urls`: the HTTP client options each is fetched with, as a broker descriptor's.
  #[serde(default)]
  pub client: Option<Value>,
}

fn pacts_required() -> bool {
  true
}

impl ContractSource {
  /// What a source the run fetches asks of the broker client: a `broker` source's selection, or a
  /// `urls` source's pacts. `None` for a source read before the run.
  pub(crate) fn fetch(&self) -> Result<Option<Fetch>, VerifyError> {
    match self.kind.as_str() {
      "broker" => self
        .fetch_request()
        .map(|request| Some(Fetch::Selected(Box::new(request)))),
      "urls" if self.urls.is_empty() => Err(VerifyError::SourceIncomplete(
        "a 'urls' source needs at least one URL in 'urls'".to_string(),
      )),
      "urls" => Ok(Some(Fetch::Urls(
        self
          .urls
          .iter()
          .map(|url| {
            (
              url.clone(),
              BrokerDescriptor {
                url: crate::broker::origin(url),
                auth: self.auth.clone(),
                client: self.client.clone(),
              },
            )
          })
          .collect(),
      ))),
      _ => Ok(None),
    }
  }

  /// A `broker` source as the client's request, or what it is missing.
  pub(crate) fn fetch_request(&self) -> Result<FetchRequest, VerifyError> {
    let missing = |member: &str| VerifyError::SourceIncomplete(format!("a 'broker' source needs '{member}'"));
    Ok(FetchRequest {
      broker: self.broker.clone().ok_or_else(|| missing("broker"))?,
      provider: self.provider.clone().ok_or_else(|| missing("provider"))?,
      selectors: self.consumer_version_selectors.clone(),
      provider_branch: self.provider_branch.clone(),
      provider_tags: self.provider_tags.clone(),
      include_pending: self.include_pending,
      include_wip_since: self.include_wip_since.clone(),
    })
  }
}

/// `options.publish` (spec §8.3): publish each fetched pact's result to that pact's own link.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct PublishOptions {
  pub provider_version: String,
  #[serde(default)]
  pub branch: Option<String>,
  #[serde(default)]
  pub tags: Vec<String>,
  #[serde(default)]
  pub build_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct VerificationTarget {
  pub transports: Vec<TransportBinding>,
  /// The **resolved** hook configuration (lifecycle-hooks spec §6, ADR 0014): interpolated, with
  /// script sources inline and no paths left. It rides with the target because that is what it
  /// describes — how to talk to this provider, including putting it into a state — and protocol
  /// spec §8.3 says so in as many words ("open options such as state-change configuration").
  #[serde(default)]
  pub hooks: Option<Value>,
  /// The project's declared components, resolved by the host's loader exactly as for
  /// `consumer-session/create` (spec §8.3). Loaded, and every contract's `requires` checked, before
  /// `verify` answers.
  #[serde(default)]
  pub components: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TransportBinding {
  pub transport: String,
  #[serde(default)]
  pub options: Option<Value>,
  /// Held rather than refused when no component in the run's scope provides its kind, and started the
  /// first time an interaction of its kind is verified, if a component loaded by then does: a pact
  /// plugin's transport, whose bridge a broker's pact declares only once it is fetched (ADR 0111
  /// decision 4). Never started, it is no error.
  #[serde(default)]
  pub optional: bool,
}

/// Why a `verify` call could not start. Everything after the run has started is an *event*, not an
/// error (spec §10.2: "a verification that ran and found mismatches is a successful operation") —
/// so this enum covers exactly the window before the first event.
#[derive(Debug)]
pub enum VerifyError {
  /// `kind` names a source the engine cannot read (`file`, `broker`, …).
  SourceUnsupported(String),
  /// A source of a known kind without a member that kind needs.
  SourceIncomplete(String),
  /// The document is not a Janus contract at all (ADR 0011's identification).
  NotAContract {
    index: usize,
    found: Option<String>,
  },
  ContractInvalid {
    problems: Vec<Problem>,
  },
}

// ---------------------------------------------------------------------------------------------
// Reading the source.
// ---------------------------------------------------------------------------------------------

/// One document a run verifies. Both arms are first-class: a contract this engine wrote, and a
/// v1–v4 pact some other SDK wrote years ago (plan task 5.4).
pub(crate) enum Source {
  Janus(Box<Contract>),
  Legacy(Box<LegacyPact>),
}

/// A v1–v4 pact, read once and held in the terms the run needs. `specification` is the version the
/// document itself declared — carried into events because a report that says a run verified needs
/// to say what it verified.
pub(crate) struct LegacyPact {
  consumer: String,
  provider: String,
  specification: String,
  interactions: Vec<PactInteraction>,
  /// The plugins its metadata names (`metadata.plugins`): what a plugin interaction's bridge is
  /// declared with and handed (ADR 0110).
  pub(crate) plugins: Vec<legacy_pact::PactPlugin>,
}

impl Source {
  pub(crate) fn consumer(&self) -> &str {
    match self {
      Source::Janus(contract) => &contract.consumer.name,
      Source::Legacy(pact) => &pact.consumer,
    }
  }

  pub(crate) fn provider(&self) -> &str {
    match self {
      Source::Janus(contract) => &contract.provider.name,
      Source::Legacy(pact) => &pact.provider,
    }
  }

  /// How this document identifies itself (ADR 0011): the contract format string, or
  /// `pact/<version>`. It rides in every interaction reference, so no reader of a result has to
  /// guess which kind of document produced it.
  fn format(&self) -> String {
    match self {
      Source::Janus(_) => contract::FORMAT.to_string(),
      Source::Legacy(pact) => format!("pact/{}", pact.specification),
    }
  }

  fn interactions(&self) -> usize {
    match self {
      Source::Janus(contract) => contract.interactions.len(),
      Source::Legacy(pact) => pact.interactions.len(),
    }
  }

  /// A v4 interaction marked pending.
  fn interaction_pending(&self, index: usize) -> bool {
    match self {
      Source::Janus(_) => false,
      Source::Legacy(pact) => pact.interactions.get(index).is_some_and(PactInteraction::pending),
    }
  }

  /// How many results this document will produce. A contract's interaction has as many as it
  /// recorded; a pact's interaction has exactly one, because a single example is a single variant
  /// (contract-file spec §8.3) — the degenerate case of the same arithmetic, not a special case
  /// beside it.
  fn variants(&self) -> usize {
    match self {
      Source::Janus(contract) => contract
        .interactions
        .iter()
        .map(|i| i.selection.variants.len())
        .sum(),
      Source::Legacy(pact) => pact.interactions.len(),
    }
  }

  /// The id of every variant this document records, one per result it will produce, in order.
  fn variant_ids(&self) -> Vec<&str> {
    (0..self.interactions())
      .flat_map(|index| self.interaction_variant_ids(index))
      .collect()
  }

  /// The ids of the variants the interaction at `index` records.
  fn interaction_variant_ids(&self, index: usize) -> Vec<&str> {
    match self {
      Source::Janus(contract) => contract.interactions[index]
        .selection
        .variants
        .iter()
        .map(|v| v.id.as_str())
        .collect(),
      Source::Legacy(_) => vec![LEGACY_VARIANT],
    }
  }

  fn interaction_description(&self, index: usize) -> &str {
    match self {
      Source::Janus(contract) => &contract.interactions[index].description,
      Source::Legacy(pact) => pact.interactions[index].description(),
    }
  }

  /// The names of the provider states the interaction at `index` needs.
  fn interaction_states(&self, index: usize) -> Vec<&str> {
    match self {
      Source::Janus(contract) => contract.interactions[index]
        .states
        .iter()
        .flatten()
        .map(|state| state.name.as_str())
        .collect(),
      Source::Legacy(pact) => pact.interactions[index]
        .provider_states()
        .iter()
        .map(|state| state.name.as_str())
        .collect(),
    }
  }

  /// Component-interfaces spec §2.3: everything this document's interactions cannot run without —
  /// their requirements and a component for each content type they declare — checked against the
  /// run's scope before the run starts. A v1–v4 pact declares neither.
  ///
  /// `more` is what the run loaded after its scope was resolved: the bridges a fetched document's
  /// plugins need, which its interactions require (ADR 0115 decision 2).
  pub(crate) fn check(&self, scope: &Scope, more: &[crate::component::Resolved]) -> Result<(), Unavailable> {
    match self {
      Source::Janus(contract) => contract.interactions.iter().try_for_each(|interaction| {
        // A content component that refuses a slot's shape fails the run before it starts, too.
        scope
          .check_with(
            interaction.requires.iter().flatten(),
            interaction.content_types.as_ref(),
            &interaction.parts,
            more,
            &crate::contract::schemas::of(contract, interaction),
          )
          .map(|_| ())
      }),
      Source::Legacy(_) => Ok(()),
    }
  }

  /// The schemas interaction `index` recorded (ADR 0123): none for a v1–v4 pact.
  fn schemas(&self, index: usize) -> Vec<crate::contract::SlotValue> {
    match self {
      Source::Janus(contract) => crate::contract::schemas::of(contract, &contract.interactions[index]),
      Source::Legacy(_) => Vec::new(),
    }
  }

  fn prepare(&self, index: usize, contributions: &Contributions, redaction: &Redaction) -> Prepared {
    match self {
      Source::Janus(contract) => prepare_janus(contract, index, &self.format(), contributions, redaction),
      Source::Legacy(pact) => prepare_legacy(pact, index, &self.format(), contributions, redaction),
    }
  }
}

/// The bridges a run declares for the pact plugins its pacts and contracts name, when its options say how
/// to start one (`options.plugin-bridge`, ADR 0110 decision 6, ADR 0115 decision 2), beside the `declared` components, which win.
pub(crate) fn bridge_declarations(
  sources: &[Source],
  declared: &[Value],
  options: Option<&Value>,
) -> Vec<Value> {
  let Some(bridge) = options.and_then(|options| options.get("plugin-bridge")) else {
    return Vec::new();
  };
  let names: Vec<&str> = declared
    .iter()
    .filter_map(|declaration| declaration.get("name").and_then(Value::as_str))
    .collect();
  let plugins: Vec<_> = sources
    .iter()
    .map(|source| match source {
      Source::Legacy(pact) => pact.plugins.clone(),
      Source::Janus(contract) => legacy_plugins::contract_plugins(contract),
    })
    .collect();
  legacy_plugins::declarations(plugins.iter().map(Vec::as_slice), &names, bridge)
}

/// Read the inline documents, identifying each before parsing it (contract-file spec §2.3, ADR
/// 0011). Three outcomes, and the middle one is the point of this task:
///
/// - `$format` names the Janus contract format: parse it as a contract;
/// - no `$format`, but the document carries a pact file's own required members: read it as a v1–v4
///   pact and verify it where it stands;
/// - anything else — a hand-written blob, a truncated file, a `$format` from a future engine — is
///   a refusal **naming what was found**, never a half-verified run.
pub(crate) fn read_source(source: &ContractSource) -> Result<Vec<Source>, VerifyError> {
  if source.kind != "inline" {
    return Err(VerifyError::SourceUnsupported(source.kind.clone()));
  }
  source
    .contracts
    .iter()
    .enumerate()
    .map(|(index, doc)| read_document(index, doc))
    .collect()
}

/// One source document, identified before it is parsed: [`read_source`]'s rule, for a document
/// from anywhere — inline, or fetched from a broker.
pub(crate) fn read_document(index: usize, doc: &Value) -> Result<Source, VerifyError> {
  // ADR 0063 decision 3: a host may send the file's text, so nothing it parsed is what is verified.
  let doc =
    crate::contract::text::document(doc, &format!("/source/contracts/{index}")).map_err(|problem| {
      VerifyError::ContractInvalid {
        problems: vec![problem],
      }
    })?;
  let doc = doc.as_ref();
  match doc.get("$format").and_then(Value::as_str) {
    Some(format) if crate::persisted::CONTRACT_FORMAT.reads(format) => {
      Ok(Source::Janus(Box::new(read_contract(index, doc)?)))
    }
    // A `$format` this engine does not know is never guessed at, even when the document also
    // looks pact-shaped: the member exists precisely to stop a reader guessing.
    Some(other) => Err(VerifyError::NotAContract {
      index,
      found: Some(other.to_string()),
    }),
    None => Ok(Source::Legacy(Box::new(read_legacy(index, doc)?))),
  }
}

fn read_contract(index: usize, doc: &Value) -> Result<Contract, VerifyError> {
  let at = format!("/source/contracts/{index}");
  let mut contract: Contract =
    serde_path_to_error::deserialize(doc).map_err(|err| VerifyError::ContractInvalid {
      problems: vec![Problem {
        pointer: format!("{at}{}", crate::error::json_pointer(err.path())),
        message: err.inner().to_string(),
      }],
    })?;
  // ADR 0115 decision 3: each plugin's configuration, checked against its digest.
  crate::legacy::recorded::restore(&mut contract).map_err(|problems| VerifyError::ContractInvalid {
    problems: problems
      .into_iter()
      .map(|problem| Problem {
        pointer: format!("{at}{}", problem.pointer),
        message: problem.message,
      })
      .collect(),
  })?;
  // ADR 0123: each content schema an interaction names, checked against its digest.
  let problems = crate::contract::schemas::check(&contract);
  if !problems.is_empty() {
    return Err(VerifyError::ContractInvalid {
      problems: problems
        .into_iter()
        .map(|problem| Problem {
          pointer: format!("{at}{}", problem.pointer),
          message: problem.message,
        })
        .collect(),
    });
  }
  Ok(contract)
}

/// A v1–v4 pact, identified before it is parsed. `pact_models` is deliberately lenient — it will
/// happily read `{}` as an empty pact — so identification happens **here**, against the members the
/// pact specification itself requires, rather than being delegated to a parser whose tolerance
/// would turn "this is not a contract" into "a contract with nothing in it". A run that verified
/// nothing and reported success is exactly the misparse ADR 0011 exists to prevent.
fn read_legacy(index: usize, doc: &Value) -> Result<LegacyPact, VerifyError> {
  if !legacy_pact::looks_like_a_pact(doc) {
    return Err(VerifyError::NotAContract {
      index,
      found: legacy_hint(doc),
    });
  }
  let pact = legacy_pact::read(&format!("source.contracts[{index}]"), doc).map_err(|err| match err {
    contract::ContractError::Invalid { problems } => VerifyError::ContractInvalid {
      problems: problems
        .into_iter()
        .map(|problem| Problem {
          pointer: format!("/source/contracts/{index}{}", problem.pointer),
          message: problem.message,
        })
        .collect(),
    },
    other => VerifyError::ContractInvalid {
      problems: vec![Problem {
        pointer: format!("/source/contracts/{index}"),
        message: other.to_string(),
      }],
    },
  })?;
  Ok(LegacyPact {
    consumer: pact.consumer().name,
    provider: pact.provider().name,
    specification: pact.specification_version().version_str(),
    interactions: legacy_pact::interactions(pact.as_ref()),
    plugins: legacy_pact::pact_plugins(pact.as_ref()),
  })
}

/// The members every v1–v4 pact file has by its own specification: named parties and a body of
/// interactions (or messages, for a pact this engine reads and then finds nothing HTTP in — which
/// is a pact that verifies zero interactions, a different and honest answer from a misparse).
/// What a document that is neither a contract nor a readable pact looks like, for the refusal's
/// message: a pact file says so in its own metadata, and naming "pactSpecification 3.0.0" is far
/// more useful than "no `$format`".
fn legacy_hint(doc: &Value) -> Option<String> {
  let metadata = doc.get("metadata")?;
  let version = metadata
    .get("pactSpecification")
    .or_else(|| metadata.get("pact-specification"))
    .and_then(|spec| spec.get("version"))
    .and_then(Value::as_str)?;
  Some(format!("pactSpecification {version}"))
}

// ---------------------------------------------------------------------------------------------
// The run.
// ---------------------------------------------------------------------------------------------

/// One transport the target bound, in the drive role, ready to send.
#[derive(Clone)]
pub(crate) struct Target {
  pub kind: String,
  pub component: Arc<dyn TransportComponent>,
  pub instance: String,
  /// What `transport/start` answered: the descriptor a hook sees as `endpoint`
  /// (lifecycle-hooks spec §3.3) — never assumed to be a URL, just passed along.
  pub endpoint: Value,
}

/// What a run may drive (ADR 0111 decision 4): the instances started before it, and what it may start
/// during it, the first time an interaction needs one. That is an optional binding no component provided
/// when the run started, once one does; or a pact plugin's transport with no binding of its own, started
/// with the run's first binding's options, the provider's, as today's verifier reaches it. Every instance
/// is stopped when the run ends.
#[derive(Clone)]
pub(crate) struct Targets {
  started: Vec<Target>,
  /// Optional bindings whose kind no component provided when the run started.
  held: Vec<TransportBinding>,
  /// The transports the run's components provide, by kind, which a held binding or a plugin transport is
  /// started from: the scope's, and a fetched pact's bridges'.
  providers: Vec<(String, Arc<dyn TransportComponent>)>,
  /// The run's first binding's options.
  provider_options: Option<Value>,
  /// What a started instance's id begins with, unique to the run.
  prefix: String,
  next: usize,
}

impl Targets {
  pub(crate) fn new(
    started: Vec<Target>,
    held: Vec<TransportBinding>,
    providers: Vec<(String, Arc<dyn TransportComponent>)>,
    provider_options: Option<Value>,
    prefix: String,
  ) -> Targets {
    Targets {
      started,
      held,
      providers,
      provider_options,
      prefix,
      next: 0,
    }
  }

  /// The instance of `kind` started already, if there is one.
  fn find(&self, kind: &str) -> Option<Target> {
    self.started.iter().find(|target| target.kind == kind).cloned()
  }

  /// The instance an interaction of `kind` is driven through, started now when it may be: from the held
  /// binding of its kind, or, `at_provider`, with the provider's options. `Ok(None)` when there is none to
  /// start; `Err` is the failed start, as a result's `error`.
  fn target(&mut self, kind: &str, at_provider: bool) -> Result<Option<Target>, Value> {
    if let Some(target) = self.find(kind) {
      return Ok(Some(target));
    }
    let Some(component) = self
      .providers
      .iter()
      .find(|(provided, _)| provided == kind)
      .map(|(_, component)| Arc::clone(component))
    else {
      return Ok(None);
    };
    let options = match self.held.iter().position(|binding| binding.transport == kind) {
      Some(held) => self.held.remove(held).options,
      None if at_provider => self.provider_options.clone(),
      None => return Ok(None),
    };
    self.next += 1;
    let instance = format!("{}-t{}", self.prefix, self.next);
    let started = component.start(crate::component::Start {
      instance: instance.clone(),
      kind: kind.to_string(),
      role: "drive".to_string(),
      exchanges: Vec::new(),
      options,
    });
    match started {
      Ok(started) => {
        tracing::debug!(kind, instance, "transport started for the run");
        let target = Target {
          kind: kind.to_string(),
          component,
          instance,
          endpoint: started.endpoint,
        };
        self.started.push(target.clone());
        Ok(Some(target))
      }
      Err(error) => Err(
        serde_json::to_value(EngineError::component_failed(
          &format!("transport/{kind}"),
          &error,
        ))
        .unwrap_or(Value::Null),
      ),
    }
  }

  /// The transports `loaded` provide, which the run may now start: a fetched pact's bridges.
  pub(crate) fn provide(&mut self, loaded: &[crate::component::Resolved]) {
    for component in loaded {
      if let Some(transport) = &component.transport {
        for kind in &component.transport_kinds {
          self.providers.push((kind.clone(), Arc::clone(transport)));
        }
      }
    }
  }

  fn kinds(&self) -> Vec<String> {
    self.started.iter().map(|target| target.kind.clone()).collect()
  }

  fn stop(&self) {
    stop_targets(&self.started);
  }
}

/// A verification session's live state (spec §7.1: the session is the only resource). It holds
/// nothing a host can address individually — the stream id is a plain identifier, and the thread
/// is joined when the stream's terminal event is delivered.
pub(crate) struct Run {
  pub stream: Arc<Stream>,
  pub task: Task,
}

/// What a run's scope lends it: the content components that decode and encode its slots, and what
/// its declared components contribute to its plans (plan task 8.4).
pub(crate) struct RunComponents {
  pub content: Option<Arc<dyn ContentComponent>>,
  /// What reads a v1–v4 pact's replies: the same components, but a body today's verifier compares as
  /// text or octets is read as one (ADR 0136).
  pub legacy_content: Option<Arc<dyn ContentComponent>>,
  pub contributions: Arc<Contributions>,
  /// What nothing the run reports repeats (ADR 0074 decision 7): each transport's credentials.
  pub redaction: Redaction,
  /// The declared components the run loaded, which its summary lists (ADR 0097).
  pub recorded: Vec<RecordedComponent>,
}

/// What a run verifies: documents already read, or a broker to fetch them from inside the run
/// (spec §8.3: `verify` answers at once, so the fetch cannot happen before it).
pub(crate) enum Sources {
  Read(Vec<Source>),
  Broker(Box<BrokerFetch>),
}

pub(crate) struct BrokerFetch {
  pub client: Arc<dyn BrokerClient>,
  pub fetch: Fetch,
  pub require_pacts: bool,
  /// The run's scope, which every fetched document's requirements are checked against before
  /// anything is verified, as an inline document's are before `verify` answers.
  pub scope: Scope,
  /// The components the run declared: a fetched pact's plugin bridge is declared beside them, and
  /// one they name already is theirs (ADR 0110 decision 6).
  pub declared: Vec<Value>,
  /// The run's options, whose `plugin-bridge` says how to start a bridge.
  pub options: Option<Value>,
}

/// What a fetched run asks of the broker client.
pub(crate) enum Fetch {
  /// A `broker` source: the pacts for verification its selectors choose.
  Selected(Box<FetchRequest>),
  /// A `urls` source: each pact by its URL, with the descriptor it is fetched and published with.
  Urls(Vec<(String, BrokerDescriptor)>),
}

impl Fetch {
  /// The provider a `broker` source names; a `urls` source names none until its pacts arrive.
  pub(crate) fn provider(&self) -> Option<&str> {
    match self {
      Fetch::Selected(request) => Some(&request.provider),
      Fetch::Urls(_) => None,
    }
  }
}

/// A run's broker, once it has fetched: the client, and per source the broker it came from, what
/// the broker said about it, and how to publish.
struct BrokerRun {
  client: Arc<dyn BrokerClient>,
  /// Per source, in order: the broker its result is published to.
  brokers: Vec<BrokerDescriptor>,
  publish: Option<PublishOptions>,
  /// Per source, in order: what the broker said about it.
  fetched: Vec<FetchedPact>,
}

/// Start the run. Returns immediately (spec §8.3: "`verify` starts a verification session and
/// returns immediately") — everything after this point is events on `stream`.
///
/// `filter` narrows the run (variant-semantics spec §5.1). An inline source's documents were
/// checked against it before `verify` answered; a broker source's are checked once fetched.
#[allow(clippy::too_many_arguments)]
pub(crate) fn start(
  sources: Sources,
  targets: Targets,
  components: RunComponents,
  hooks: Option<HookRunner>,
  options: Option<Value>,
  filter: Filter,
  publish: Option<PublishOptions>,
  stream: Arc<Stream>,
  segments: bool,
  background: &dyn Background,
) -> Result<Run, SpawnError> {
  let executed_plans = Reporting::from_options(options.as_ref(), segments);
  let policy = RunPolicy::from_options(options.as_ref());
  let thread_stream = Arc::clone(&stream);
  let crashed = match &sources {
    Sources::Read(sources) => crashed_summary(sources, &filter),
    Sources::Broker(_) => crashed_summary(&[], &filter),
  };
  // What to stop if the run never starts: its closure owns the targets.
  let started = targets.clone();
  let spawned = background.spawn(
    "janus verification",
    Box::new(move || {
      let stream = Arc::clone(&thread_stream);
      guarded(&stream, crashed, move || {
        let mut components = components;
        let mut targets = targets;
        let (sources, broker) = match sources {
          Sources::Read(sources) => (sources, None),
          Sources::Broker(fetch) => match fetch_sources(&fetch, &filter, &thread_stream) {
            Ok((sources, fetched, brokers, bridges)) => {
              // ADR 0110 decision 6: the fetched pacts' plugin bridges, loaded before anything runs.
              if !bridges.is_empty() {
                components.contributions = Arc::new(components.contributions.with_declared(&bridges));
                // A bridge's plugin transport, which the run starts when an interaction needs it (ADR 0111).
                targets.provide(&bridges);
                for bridge in &bridges {
                  if let Some(transport) = &bridge.transport {
                    for kind in &bridge.transport_kinds {
                      components
                        .redaction
                        .or_credentials(kind, &transport.credential_members());
                    }
                  }
                }
                components
                  .recorded
                  .extend(bridges.iter().map(crate::component::Resolved::recorded));
                RecordedComponent::normalise(&mut components.recorded);
              }
              (
                sources,
                Some(BrokerRun {
                  client: fetch.client,
                  brokers,
                  publish,
                  fetched,
                }),
              )
            }
            Err(summary) => {
              targets.stop();
              thread_stream.finish("verification/finished", summary);
              return;
            }
          },
        };
        run(
          sources,
          broker,
          targets,
          components,
          hooks,
          filter,
          executed_plans,
          policy,
          thread_stream,
        )
      })
    }),
  );
  match spawned {
    Ok(task) => Ok(Run { stream, task }),
    Err(err) => {
      started.stop();
      Err(err)
    }
  }
}

/// What a fetch produced: the documents, what the broker said of each, the broker each is published to,
/// and the plugin bridges loaded for them (ADR 0110 decision 6).
type Fetched = (
  Vec<Source>,
  Vec<FetchedPact>,
  Vec<BrokerDescriptor>,
  Vec<crate::component::Resolved>,
);

/// Fetch a broker source's pacts and read them (spec §8.3), reporting what was fetched as a
/// `verification/fetched` event. A run that cannot get past this ends here: the summary it ends
/// with is the `Err`.
#[allow(clippy::type_complexity)]
fn fetch_sources(fetch: &BrokerFetch, filter: &Filter, stream: &Stream) -> Result<Fetched, Value> {
  let failed = |error: EngineError| {
    let mut summary = crashed_summary(&[], filter);
    summary["error"] = serde_json::to_value(error).unwrap_or(Value::Null);
    summary
  };
  let (fetched, brokers, named) = match &fetch.fetch {
    Fetch::Selected(request) => {
      let fetched = fetch
        .client
        .fetch_for_verification(request)
        .map_err(|error| failed(EngineError::component_failed("broker", &error)))?;
      let brokers = vec![request.broker.clone(); fetched.len()];
      (fetched, brokers, request.broker.display_url())
    }
    // ADR 0053: each pact by its URL, as today's --url and --webhook-callback-url fetch one.
    Fetch::Urls(urls) => {
      let mut fetched = Vec::with_capacity(urls.len());
      for (url, broker) in urls {
        let pact = fetch
          .client
          .fetch_pact(broker, url)
          .map_err(|error| failed(EngineError::component_failed("broker", &error)))?;
        fetched.push(pact);
      }
      let named = urls
        .first()
        .map(|(_, broker)| broker.display_url())
        .unwrap_or_default();
      (
        fetched,
        urls.iter().map(|(_, broker)| broker.clone()).collect(),
        named,
      )
    }
  };
  stream.emit(
    "verification/fetched",
    json!({
      "broker": named,
      "pacts": fetched.iter().map(|pact| json!({
        "consumer": pact.document["consumer"]["name"],
        "pending": pact.pending,
        "wip": pact.wip,
        "notices": pact.notices,
      })).collect::<Vec<_>>(),
    }),
  );
  if fetched.is_empty() && fetch.require_pacts {
    let provider = fetch.fetch.provider().unwrap_or_default();
    return Err(failed(EngineError::pacts_not_found(provider)));
  }
  let mut sources = Vec::with_capacity(fetched.len());
  for (index, pact) in fetched.iter().enumerate() {
    let source =
      read_document(index, &pact.document).map_err(|err| failed(super::engine::verify_error(err)))?;
    sources.push(source);
  }
  // ADR 0041: a filter naming an id none of them records ends the run here, before anything runs
  // or is published, as one that fetched nothing does.
  filter.check(&sources).map_err(failed)?;
  // ADR 0110 decision 6: a bridge for each pact plugin they name, loaded now, as an inline pact's is
  // before `verify` answers; one that cannot be loaded ends the run as it would have ended that call.
  let more = bridge_declarations(&sources, &fetch.declared, fetch.options.as_ref());
  let bridges = if more.is_empty() {
    Vec::new()
  } else {
    fetch
      .scope
      .load(&more)
      .map_err(|unavailable| failed(EngineError::component_unresolved(&unavailable)))?
  };
  // Checked once those are loaded, since a contract requires the bridges it names (ADR 0115).
  for source in &sources {
    source
      .check(&fetch.scope, &bridges)
      .map_err(|unavailable| failed(EngineError::component_unresolved(&unavailable)))?;
  }
  Ok((sources, fetched, brokers, bridges))
}

fn stop_targets(targets: &[Target]) {
  for target in targets {
    if let Err(err) = target.component.stop(Stop {
      instance: target.instance.clone(),
    }) {
      tracing::warn!(kind = %target.kind, instance = %target.instance, ?err, "transport did not stop cleanly");
    }
  }
}

/// Run `body`, and if it panics, end the stream anyway (spec §9.6): a host polls until the terminal
/// event, so a run that died without one would leave it waiting forever. The panic becomes the
/// summary's `error`, the same `internal` code the dispatch boundary gives a panicking request
/// (§10.1). A run that already finished its stream before panicking keeps the summary it sent.
fn guarded(stream: &Stream, mut crashed: Value, body: impl FnOnce()) {
  if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
    let detail = panic
      .downcast_ref::<&str>()
      .map(|text| text.to_string())
      .or_else(|| panic.downcast_ref::<String>().cloned())
      .unwrap_or_else(|| "no detail".to_string());
    tracing::error!(stream = %stream.id(), %detail, "the verification run panicked");
    let error = EngineError::internal(format!("the verification run stopped unexpectedly: {detail}"));
    crashed["error"] = serde_json::to_value(error).unwrap_or(Value::Null);
    stream.finish("verification/finished", crashed);
  }
}

/// The summary a run that panicked ends with: who it was about and that it failed. What it had
/// tallied died with it, so `variants` and `failures` are left out rather than reported as zero.
fn crashed_summary(sources: &[Source], filter: &Filter) -> Value {
  json!({
    "status": "failed",
    "contracts": sources.len(),
    "consumers": sources.iter().map(|s| s.consumer().to_string()).collect::<Vec<_>>(),
    "providers": sources.iter().map(|s| s.provider().to_string()).collect::<Vec<_>>(),
    "interactions": sources.iter().map(Source::interactions).sum::<usize>(),
    "filtered": sources.iter().any(|source| filter.narrows(source)),
  })
}

#[allow(clippy::too_many_arguments)]
fn run(
  sources: Vec<Source>,
  broker: Option<BrokerRun>,
  mut targets: Targets,
  components: RunComponents,
  hooks: Option<HookRunner>,
  filter: Filter,
  executed_plans: Reporting,
  policy: RunPolicy,
  stream: Arc<Stream>,
) {
  let RunComponents {
    content,
    legacy_content,
    contributions,
    redaction,
    recorded,
  } = components;
  let interactions: usize = sources.iter().map(Source::interactions).sum();
  let variants: usize = sources.iter().map(Source::variants).sum();
  // Per source, whether the filter excludes any of its variants (ADR 0041 decision 2): known before
  // anything runs, so `started` can say it, and what each pair's status and publication follow.
  let narrowed: Vec<bool> = sources.iter().map(|source| filter.narrows(source)).collect();
  stream.emit(
    "verification/started",
    json!({
      "contracts": sources.len(),
      "interactions": interactions,
      "variants": variants,
      "consumers": sources.iter().map(|s| s.consumer().to_string()).collect::<Vec<_>>(),
      "providers": sources.iter().map(|s| s.provider().to_string()).collect::<Vec<_>>(),
      // Positionally parallel to `providers`: which format each source document was written in
      // (plan task 5.4). A run over a mix of the two says so in its first event.
      "formats": sources.iter().map(Source::format).collect::<Vec<_>>(),
      "transports": targets.kinds(),
      "filtered": narrowed.contains(&true),
      "hooks": hooks.is_some(),
    }),
  );

  let mut hooks = hooks;
  let mut tally = Tally::default();

  // `before-verification` (spec §3.1): where a run acquires the thing every later hook needs — a
  // token, a container, a connection string. Its `data` lands in `run.data` under the hook's name
  // and is visible for the rest of the run, which is the mechanism that keeps a token fetch out of
  // `before-request`, where it would run once per exchange.
  let mut aborted = run_point(
    hooks.as_mut(),
    "before-verification",
    &Occurrence::default(),
    None,
    &mut ExchangeScratch::default(),
    &stream,
  );

  // What each source's part of the run was: its results, by position in `tally.results`, and the
  // variants the filter skipped in it. What its `pairs` entry counts and its published result is
  // made of (ADR 0033). A source the run never reached has none.
  let mut ran: Vec<SourceRun> = Vec::with_capacity(sources.len());
  // The run ended at its first failure, as `stop-on-first-failure` asked (ADR 0053).
  let mut stopped = false;
  if aborted.is_none() {
    'sources: for (position, source) in sources.iter().enumerate() {
      let first = tally.results.len();
      let skipped = tally.skipped;
      let source_pending = broker
        .as_ref()
        .and_then(|broker| broker.fetched.get(position))
        .is_some_and(|fetched| fetched.pending);
      for index in 0..source.interactions() {
        // ADR 0053: an interaction the filter leaves out is not prepared, and its variants count
        // as skipped, as one the variant filter leaves out does.
        if !filter.admits_interaction(source, index) {
          tally.skipped += source.interaction_variant_ids(index).len();
          tracing::debug!(interaction = index, "interaction excluded by the run's filter");
          continue;
        }
        // Its slots are read with the schemas it recorded (ADR 0123).
        let schemas = source.schemas(index);
        let content = match source {
          Source::Janus(_) => &content,
          Source::Legacy(_) => &legacy_content,
        };
        let scoped = content
          .as_deref()
          .map(|content| WithSchemas::new(content, &schemas));
        let flow = verify_prepared(
          source.prepare(index, &contributions, &redaction),
          &mut RunContext {
            targets: &mut targets,
            content: scoped.as_ref().map(|scoped| scoped as &dyn ContentComponent),
            actions: contributions.as_ref(),
            contributions: contributions.as_ref(),
            filter: &filter,
            executed_plans,
            stream: &stream,
            hooks: hooks.as_mut(),
            pending: source_pending || source.interaction_pending(index),
            policy,
          },
          &mut tally,
        );
        if !matches!(flow, Flow::Continue) {
          match flow {
            Flow::Abort(abort) => aborted = Some(abort),
            _ => stopped = true,
          }
          ran.push(SourceRun {
            results: first..tally.results.len(),
            skipped: tally.skipped - skipped,
            complete: false,
          });
          break 'sources;
        }
      }
      ran.push(SourceRun {
        results: first..tally.results.len(),
        skipped: tally.skipped - skipped,
        complete: true,
      });
    }
  }

  let publication = match &broker {
    Some(broker) => publish(broker, &sources, &ran, &narrowed, &tally, &stream),
    None => vec![],
  };
  // Everything a run that ended early did not reach is counted as not run, never folded into the
  // failed tally (spec §10.2): a verification that stopped early and one that failed are different
  // results.
  let not_run = if aborted.is_some() || stopped {
    variants.saturating_sub(tally.verified + tally.failed + tally.state_unavailable + tally.skipped)
  } else {
    0
  };
  let report = Report {
    tally: &tally,
    sources: &sources,
    interactions,
    narrowed: &narrowed,
    hooks: None,
    aborted: &aborted,
    stopped,
    not_run,
    pending: broker
      .as_ref()
      .map(|broker| broker.fetched.iter().map(|fetched| fetched.pending).collect()),
    publication: &publication,
    ran: &ran,
    components: &recorded,
  };

  if (aborted.is_some() || stopped)
    && let Some(runner) = hooks.as_mut()
  {
    runner.note_exchanges_not_run(not_run);
  }

  // `after-verification` runs once, after the last exchange, **whether the run passed, failed or
  // aborted** (spec §3.8) — and it is handed the same summary document the terminal event carries,
  // so a reporting hook reads what the host reads. Nothing is mutable: a hook cannot revise a
  // verdict that has already been reached.
  let summary_for_hooks = summary(&Report {
    hooks: hooks.as_ref(),
    ..report.clone()
  });
  if hooks
    .as_ref()
    .is_some_and(|runner| runner.has("after-verification"))
  {
    let occurrence = Occurrence {
      summary: Some(summary_for_hooks),
      ..Occurrence::default()
    };
    run_point(
      hooks.as_mut(),
      "after-verification",
      &occurrence,
      None,
      &mut ExchangeScratch::default(),
      &stream,
    );
  }

  // Transports are stopped *before* the terminal event, not after: spec §7.1 says everything the
  // session allocated is released when it ends, and the host learns it ended from that event. A
  // host that saw `finished` while a client instance was still open would be right to call it a
  // leak.
  targets.stop();

  stream.finish(
    "verification/finished",
    summary(&Report {
      hooks: hooks.as_ref(),
      ..report
    }),
  );
}

/// Publish each source's result to its own link (spec §8.3's `options.publish`), as a
/// `verification/published` event each. What the summary's `publication` lists. A publish that
/// fails is reported, and changes no verdict.
fn publish(
  broker: &BrokerRun,
  sources: &[Source],
  ran: &[SourceRun],
  narrowed: &[bool],
  tally: &Tally,
  stream: &Stream,
) -> Vec<Value> {
  let Some(options) = &broker.publish else {
    return vec![];
  };
  let mut publication = Vec::new();
  // Only a source the run finished: a partial result published as the pact's would be a verdict
  // on interactions nobody verified.
  let finished = ran.iter().filter(|run| run.complete);
  for ((((source, fetched), run), narrowed), from) in sources
    .iter()
    .zip(&broker.fetched)
    .zip(finished)
    .zip(narrowed)
    .zip(&broker.brokers)
  {
    // Nor a source the filter narrowed (ADR 0041 decision 4): what it replayed is not the pact's
    // result. Said, not silently left out, so a reader knows why the broker did not hear of it.
    if *narrowed {
      let entry = json!({ "consumer": source.consumer(), "outcome": "skipped", "reason": "filtered" });
      let mut event = entry.clone();
      event["provider-version"] = json!(options.provider_version);
      stream.emit("verification/published", event);
      publication.push(entry);
      continue;
    }
    // Nor one fetched by a URL that is not a broker's (ADR 0053): it has nowhere to be published,
    // as today's verifier says of a pact URL source.
    if !fetched.publishable {
      let entry =
        json!({ "consumer": source.consumer(), "outcome": "skipped", "reason": "not-from-a-broker" });
      let mut event = entry.clone();
      event["provider-version"] = json!(options.provider_version);
      stream.emit("verification/published", event);
      publication.push(entry);
      continue;
    }
    let results: Vec<InteractionResult> = tally.results[run.results.clone()]
      .iter()
      .map(|payload| InteractionResult {
        id: payload["interaction"]["id"].as_str().map(str::to_string),
        description: payload["interaction"]["description"]
          .as_str()
          .unwrap_or_default()
          .to_string(),
        success: payload["status"] == json!("verified"),
        mismatches: payload["mismatches"].as_array().cloned().unwrap_or_default(),
        error: payload.get("error").filter(|error| !error.is_null()).cloned(),
      })
      .collect();
    let request = PublishRequest {
      broker: from,
      handle: &fetched.handle,
      provider_version: &options.provider_version,
      branch: options.branch.as_deref(),
      tags: &options.tags,
      build_url: options.build_url.as_deref(),
      success: results.iter().all(|result| result.success),
      results,
    };
    let mut entry = json!({ "consumer": source.consumer() });
    match broker.client.publish_results(&request) {
      Ok(()) => entry["outcome"] = json!("published"),
      Err(error) => {
        entry["outcome"] = json!("failed");
        entry["error"] =
          serde_json::to_value(EngineError::component_failed("broker", &error)).unwrap_or(Value::Null);
      }
    }
    let mut event = entry.clone();
    event["provider-version"] = json!(options.provider_version);
    stream.emit("verification/published", event);
    publication.push(entry);
  }
  publication
}

/// Run one point's hooks and emit each invocation as a `verification/hook` event (spec §10.1).
/// Returns the abort, if one happened — every other outcome is the caller's to interpret, because
/// only it knows what an exchange is.
fn run_point(
  hooks: Option<&mut HookRunner>,
  point: &str,
  occurrence: &Occurrence,
  parts: Option<&mut Parts>,
  exchange: &mut ExchangeScratch,
  stream: &Stream,
) -> Option<Abort> {
  let runner = hooks?;
  let outcome = runner.run_point(point, occurrence, parts, exchange, &mut |payload| {
    stream.emit("verification/hook", payload);
  });
  match outcome {
    PointOutcome::Abort { hook, error } => Some(Abort {
      point: point.to_string(),
      hook,
      error,
    }),
    _ => None,
  }
}

/// A hook ended the run (spec §5.2's `abort-run`).
#[derive(Debug, Clone)]
struct Abort {
  point: String,
  hook: String,
  error: Value,
}

/// Whether the run carries on after an interaction.
enum Flow {
  Continue,
  Abort(Abort),
  /// A failure ended the run, as `stop-on-first-failure` asked (ADR 0053).
  Stop,
}

/// Per-run counters and the failure list the summary carries, so a host that only reads the
/// terminal event still knows what failed and where (the CLI, plan task 5.5, reads both).
#[derive(Default)]
struct Tally {
  verified: usize,
  failed: usize,
  /// Variants whose state the provider could not reach (variant-semantics spec §6.7). Counted
  /// separately from `failed` because its remedy is a contract change, not a code change, and a
  /// summary that conflates them sends the reader to the wrong team.
  state_unavailable: usize,
  /// Variants the filter excluded. Counted, never reported as anything else: an unreplayed variant
  /// is not a passing one (variant-semantics spec §5.1).
  skipped: usize,
  /// Of `failed` and `state_unavailable`, the variants that were pending (spec §8.3): reported,
  /// counted, and not failing the run.
  pending_failed: usize,
  failures: Vec<Value>,
  /// Every result, in order: what a source's published result is made of.
  results: Vec<Value>,
}

impl Tally {
  fn record(&mut self, payload: &Value) {
    self.results.push(payload.clone());
    if payload["pending"] == json!(true) && payload["status"] != json!("verified") {
      self.pending_failed += 1;
    }
    match payload["status"].as_str() {
      Some("verified") => self.verified += 1,
      Some("state-unavailable") => {
        self.state_unavailable += 1;
        self.failures.push(payload.clone());
      }
      _ => {
        self.failed += 1;
        self.failures.push(payload.clone());
      }
    }
  }
}

/// One source's part of a run (ADR 0033).
struct SourceRun {
  /// Its results, by position in [`Tally::results`].
  results: std::ops::Range<usize>,
  /// Its variants the filter excluded.
  skipped: usize,
  /// Whether the run got to the end of it: a hook that aborts the run part way leaves the source
  /// it was in incomplete.
  complete: bool,
}

/// One source's entry in the summary's `pairs` (ADR 0033): who it was between, how it went, and
/// its own variant counts, which the run-level `variants` adds up. A source the filter narrowed is
/// `filtered` unless something in it failed (ADR 0041 decision 3): what it replayed passing is not
/// the pair verified.
fn pair_entry(source: &Source, run: Option<&SourceRun>, narrowed: bool, results: &[Value]) -> Value {
  let results = run.map_or(&[][..], |run| &results[run.results.clone()]);
  let count = |status: &str| {
    results
      .iter()
      .filter(|result| result["status"] == json!(status))
      .count()
  };
  let verified = count("verified");
  let state_unavailable = count("state-unavailable");
  let failed = results.len() - verified - state_unavailable;
  let skipped = run.map_or(0, |run| run.skipped);
  let status = if failed + state_unavailable > 0 {
    "failed"
  } else if !run.is_some_and(|run| run.complete) {
    "incomplete"
  } else if narrowed {
    "filtered"
  } else {
    "verified"
  };
  json!({
    "consumer": source.consumer(),
    "provider": source.provider(),
    "status": status,
    "variants": {
      "total": results.len() + skipped,
      "verified": verified,
      "failed": failed,
      "state-unavailable": state_unavailable,
      "skipped": skipped,
    },
  })
}

/// What the run summary is written from.
#[derive(Clone)]
struct Report<'a> {
  tally: &'a Tally,
  sources: &'a [Source],
  interactions: usize,
  /// Per source, whether the filter excluded any of its variants.
  narrowed: &'a [bool],
  hooks: Option<&'a HookRunner>,
  aborted: &'a Option<Abort>,
  /// The run ended at its first failure (ADR 0053).
  stopped: bool,
  /// For a run that ended early, aborted or stopped: the variants it did not reach.
  not_run: usize,
  /// For a broker source: per source, whether it was pending.
  pending: Option<Vec<bool>>,
  /// For a run that published: per source, what happened.
  publication: &'a [Value],
  /// Per source the run reached, its part of it.
  ran: &'a [SourceRun],
  /// The declared components the run loaded (ADR 0097).
  components: &'a [RecordedComponent],
}

/// The run summary (protocol spec §9.6): the document the terminal event carries, the one
/// `after-verification` is handed, and the one a report is written from.
fn summary(report: &Report<'_>) -> Value {
  let Report {
    tally,
    sources,
    interactions,
    narrowed,
    hooks,
    aborted,
    ..
  } = report;
  // `state-unavailable` fails the run by default (variant-semantics spec §6.7): the consumer
  // demonstrated it can handle that variant and the provider has not demonstrated it can produce
  // it, so reporting it as a pass would be the false confidence variant testing exists to remove.
  let failed = tally.failed + tally.state_unavailable;
  // A pending variant's failure is reported and does not fail the run (spec §8.3).
  let failing = failed - tally.pending_failed;
  let filtered = narrowed.contains(&true);
  // A narrowed run that nothing failed is not a pass (variant-semantics spec §5.1, ADR 0041): it
  // says what it replayed passed, and that it did not replay everything.
  let status = if failing > 0 || aborted.is_some() {
    "failed"
  } else if filtered {
    "filtered"
  } else {
    "verified"
  };
  let mut summary = json!({
    "status": status,
    "contracts": sources.len(),
    // Who this run was about, positionally parallel, one entry per source document — the same
    // pairing `started` announces. The summary is the document a report is written from (below),
    // and plan task 7.4's decision is *per pair*: a run that said "verified" without saying which
    // consumer and which provider it verified could not be read back as an answer about either.
    "consumers": sources.iter().map(|s| s.consumer().to_string()).collect::<Vec<_>>(),
    "providers": sources.iter().map(|s| s.provider().to_string()).collect::<Vec<_>>(),
    "interactions": interactions,
    // `filtered` rides in the summary as well as in `started` and `status`, for a reader that
    // reads the run's counts without its status: unreplayed variants are not passing ones.
    "filtered": filtered,
    "variants": {
      "total": tally.verified + failed + tally.skipped,
      "verified": tally.verified,
      "failed": tally.failed,
      "state-unavailable": tally.state_unavailable,
      "skipped": tally.skipped,
    },
    "failures": tally.failures,
  });
  // A run that ended early says what it did not reach, beside what it did (spec §9.6).
  if aborted.is_some() || report.stopped {
    summary["variants"]["not-run"] = json!(report.not_run);
  }
  let map = summary.as_object_mut().expect("a json! object literal");
  // Positionally beside `consumers` (spec §9.6): which sources were pending, so a reader can tell
  // a pending pact's failures from the ones that fail the run.
  if let Some(pending) = &report.pending {
    map.insert("pending".to_string(), json!(pending));
  }
  if !report.publication.is_empty() {
    map.insert("publication".to_string(), json!(report.publication));
  }
  // Which bytes took part (spec §9.6, ADR 0097): absent when the run declared none.
  if !report.components.is_empty() {
    map.insert("components".to_string(), json!(report.components));
  }
  // Positionally beside `consumers` (ADR 0033, Phase 9 finding 10): each source's own counts,
  // which a pair's report and a broker's matrix row are about.
  map.insert(
    "pairs".to_string(),
    Value::Array(
      sources
        .iter()
        .enumerate()
        .map(|(position, source)| {
          pair_entry(
            source,
            report.ran.get(position),
            narrowed.get(position).copied().unwrap_or(false),
            &tally.results,
          )
        })
        .collect(),
    ),
  );
  if let Some(runner) = hooks
    && !runner.report.is_empty()
  {
    map.insert("hooks".to_string(), runner.report.to_json());
  }
  if let Some(abort) = aborted {
    map.insert(
      "aborted".to_string(),
      json!({ "point": abort.point, "hook": abort.hook, "error": abort.error }),
    );
  }
  // What it did not reach is neither verified nor failed: the counts say what it did.
  if report.stopped {
    map.insert("stopped".to_string(), json!("first-failure"));
  }
  summary
}

/// Everything one run carries through every interaction and every variant: what it may drive,
/// what decodes a slot, what it was asked to replay, where it reports, and its hooks.
struct RunContext<'a> {
  targets: &'a mut Targets,
  content: Option<&'a dyn ContentComponent>,
  /// Runs the component actions a plan names: a component operator's, a content component's
  /// substitution (ADR 0100), an embedding's own matcher's (ADR 0057).
  actions: &'a dyn ActionApplier,
  /// Provides a contract's generators, and checks what a declared one produces (ADR 0119).
  contributions: &'a Contributions,
  filter: &'a Filter,
  executed_plans: Reporting,
  stream: &'a Stream,
  hooks: Option<&'a mut HookRunner>,
  /// The interaction is pending — its pact is, or it is itself (a v4 interaction marked so): its
  /// results say `pending: true`, and its failures do not fail the run (spec §8.3).
  pending: bool,
  policy: RunPolicy,
}

/// How strict a run is, from its options.
#[derive(Debug, Clone, Copy, Default)]
struct RunPolicy {
  /// End the run at the first failure that fails it, as today's `--exit-on-first-error` (ADR 0053).
  /// A pending failure does not.
  stop_on_failure: bool,
  /// Fail an interaction with a provider state no `state-setup` hook handles, rather than warn and
  /// run it without setup (ADR 0058).
  fail_unhandled_states: bool,
}

impl RunPolicy {
  fn from_options(options: Option<&Value>) -> RunPolicy {
    let option = |name: &str| options.and_then(|options| options.get(name));
    RunPolicy {
      stop_on_failure: option("stop-on-first-failure")
        .and_then(Value::as_bool)
        .unwrap_or(false),
      fail_unhandled_states: option("unhandled-states").and_then(Value::as_str) == Some("fail"),
    }
  }
}

impl RunContext<'_> {
  fn mark(&self, payload: &mut Value) {
    if self.pending {
      payload["pending"] = json!(true);
    }
  }
}

/// One interaction, prepared for replay. **This is where the two source kinds stop differing**:
/// a Janus contract's interaction and a v1–v4 pact's interaction both arrive here, and everything
/// downstream — the hook sequence, the events, the result vocabulary, the tally — is one code
/// path over this one type.
struct Prepared {
  /// How this interaction is named in every event of the run.
  reference: Value,
  /// Which transport kind drives it.
  transport: String,
  /// With no binding of its own kind, it is driven through an instance started with the run's first
  /// binding's options, the provider's: a pact plugin's transport, which today's verifier reaches at the
  /// provider's host and port (ADR 0111 decision 4).
  at_provider: bool,
  replays: Vec<Replay>,
}

/// One interaction × variant: the unit a verification result reports on (spec §9.6).
enum Replay {
  Ready(Box<Ready>),
  /// The source document itself defeated preparation. Reported against **this variant** rather
  /// than as one interaction-level event, because interaction × variant is the unit of a result
  /// and collapsing it here would make a summary's variant counts stop adding up.
  Broken {
    variant: String,
    error: Value,
  },
}

impl Replay {
  fn variant(&self) -> &str {
    match self {
      Replay::Ready(ready) => &ready.variant,
      Replay::Broken { variant, .. } => variant,
    }
  }
}

/// Where the parts a replay scores come from.
enum Answer {
  /// The replay's request is sent through the target for its transport, and its reply is scored.
  Driven,
  /// A `produce-message` hook produces them (lifecycle-hooks spec §3.4, staged plan S1.7): a
  /// message, asked of the provider's own producer. `part` is the one the plan scores, named by
  /// whoever prepared the replay.
  Produced { part: String },
}

/// Everything one replay needs, with nothing left to decide: what to send, what scores the reply,
/// how the reply's values are read back, and what the hooks are told.
struct Ready {
  variant: String,
  answer: Answer,
  origin: Value,
  assignment: Value,
  states: Vec<contract::ResolvedState>,
  /// The bytes the consumer actually sent (variant-semantics spec §5.2) — a contract's recorded
  /// variant or a pact's own request example. Never re-derived from a shape on either path.
  request: Parts,
  /// A v1–v4 pact's own request, kept when it has generators to apply (ADR 0034): the request
  /// sent is generated from it once the exchange's states are set up, since a `ProviderState`
  /// generator reads what they returned. `None` on the shape path, and for a pact request with
  /// none, which replays `request` as it stands.
  generate_from: Option<Box<RequestTemplate>>,
  /// A contract's request shapes, by part, for the parts whose shapes name a generator (shape-language
  /// spec §3.4, ADR 0048): the recorded request is filled with fresh values there once the states
  /// are set up, as a pact's is generated. Empty when nothing is generated.
  fresh: BTreeMap<String, contract::ShapePart>,
  /// The nodes whose components contributed dimensions, which checking a fresh value reads (ADR 0119).
  contributed: Arc<Vec<Contributed>>,
  /// A v1–v4 pact's replay, whose `contentType` matcher sniffs a body's octets whatever its label, as
  /// today's verifier does; a contract's reads the declared or labelled type first (ADR 0049).
  legacy: bool,
  /// Pinned to this variant on the shape path, compiled from matching rules on the v1–v4 path.
  plan: plan::Plan,
  /// How the reply becomes the values `plan` resolves against. A function rather than a flag
  /// because the difference *is* a different reading of the same parts: design 3.5's plans
  /// address a header as one value per name (`legacy_pact::header_captures`), shapes address the
  /// slot the transport actually produced.
  resolve: fn(&Parts, &ContentTypes, Option<&dyn ContentComponent>) -> Decoded,
  /// A part and slot of the request the exchange's provider-state values are written into once its states
  /// are set up, every state's `params` and then what the `state-setup` hooks returned: a pact plugin's
  /// transport builds the request from them (ADR 0111 decision 2). `None` writes none.
  state_values: Option<(String, String)>,
  /// The interaction's declared content types (contract-file spec §5.5): the request's declared
  /// slots are encoded through them before sending, the reply's decoded under them. Empty for a
  /// v1–v4 pact, which has no declarations.
  content_types: ContentTypes,
  /// The shapes of the slots `content_types` declares, which the component encoding one is handed
  /// (ADR 0101). Empty for a v1–v4 pact, whose request is sent as the pact recorded it.
  content_shapes: BTreeMap<String, contract::ShapePart>,
  /// Emitted before this variant's exchange starts, so a warning precedes the result it qualifies.
  warnings: Vec<Value>,
  /// The members whose values nothing reported repeats (ADR 0074 decision 7).
  redacted: Vec<Member>,
  /// The strings under them in the interaction itself: its examples and its recorded values.
  secrets: Secrets,
  /// The members the contract recorded redacted, which a failed result names when no
  /// `before-request` hook replaced them (ADR 0074 decision 6).
  recorded_redacted: Vec<Member>,
  /// The `interaction` document a hook's occurrence carries (lifecycle-hooks spec §3.2), with this
  /// variant's states already resolved.
  interaction: Value,
}

/// A Janus contract's interaction (plan tasks 5.1–5.3): compiled from its recorded shapes, one
/// replay per recorded variant.
fn prepare_janus(
  contract: &Contract,
  index: usize,
  format: &str,
  contributions: &Contributions,
  redaction: &Redaction,
) -> Prepared {
  let interaction = &contract.interactions[index];
  let recorded_redacted = redaction::recorded_members(interaction);
  let redacted = redaction::union(
    &redaction.reported(interaction.transport.as_ref().map(|t| t.kind.as_str())),
    &recorded_redacted,
  );
  let reference = interaction_ref(contract, index, interaction, format);
  let transport = interaction
    .transport
    .as_ref()
    .map(|t| t.kind.as_str())
    .unwrap_or(DEFAULT_TRANSPORT_KIND)
    .to_string();

  // A shape the engine cannot parse is the contract's problem, not the provider's. Nor is a dimension its
  // component cannot give (ADR 0119), which is asked for before anything reads the variant space.
  let invalid = |problems: Vec<Problem>| json!({ "code": "contract-invalid", "problems": problems });
  let spec = interaction_spec(interaction)
    .map_err(invalid)
    .and_then(|mut spec| match facets::resolve(&mut spec, contributions) {
      Ok(contributed) => Ok((spec, Arc::new(contributed))),
      Err(FacetError::Invalid(problems)) => Err(invalid(problems)),
      Err(FacetError::Component { operator, error }) => Err(
        serde_json::to_value(EngineError::component_failed(
          &super::session::namespace(&operator),
          &error,
        ))
        .unwrap_or(Value::Null),
      ),
    });
  let (spec, contributed) = match spec {
    Ok(resolved) => resolved,
    Err(error) => {
      return Prepared {
        at_provider: false,
        reference,
        transport,
        replays: interaction
          .selection
          .variants
          .iter()
          .map(|variant| Replay::Broken {
            variant: variant.id.clone(),
            error: error.clone(),
          })
          .collect(),
      };
    }
  };

  // The variant space is recomputed from the recorded shapes rather than read out of the
  // contract, because §6.4's agreement claim is only worth anything if both ends derive it the
  // same way from the same input.
  let space = plan::variant_space(&spec);
  let operators = facets::operator_paths(&spec);

  // An emissive interaction is a message the provider emits (ADR 0067 decision 4): no transport
  // drives it, its `produce-message` hooks produce it, and the plan's message subtree scores it.
  let emissive = interaction
    .transport
    .as_ref()
    .is_some_and(|transport| transport.mode.as_deref() == Some("emissive"));

  let replays = interaction
    .selection
    .variants
    .iter()
    .map(|variant| {
      let assignment = assignment_of(&variant.assignment);
      // Compiled unpinned, it would verify less than the contract records (ADR 0119 decision 7).
      if let Some((dimension, point)) = facets::undeclared(&space, &operators, &assignment) {
        return Replay::Broken {
          variant: variant.id.clone(),
          error: json!({
            "code": "contract-invalid",
            "problems": [{
              "pointer": format!("/interactions/{index}/selection/variants"),
              "message": undeclared_point(dimension, point),
            }],
          }),
        };
      }
      let states = params::resolve_states(interaction.states.as_ref(), &space, &assignment);
      let mut warnings = Vec::new();
      if let Some(disagreement) = state_disagreement(states.as_ref(), variant) {
        // Not a failure of the provider, so not a failed variant: the two ends resolved the same
        // binding differently, which means they are not the same implementation. Naming both is
        // the whole value of recording resolved states (§6.4).
        warnings.push(json!({
          "code": "state-resolution-disagreement",
          "interaction": reference, "variant": variant.id,
          "resolved": disagreement.0, "recorded": disagreement.1,
        }));
      }
      let request = recorded_parts(variant);
      let state_values = legacy_plugins::contract_transport(interaction, &request);
      let mut secrets = Secrets::default();
      secrets.collect_shapes(&redacted, &interaction.parts);
      secrets.collect_parts(&redacted, &variant.parts);
      let states_json = serde_json::to_value(&states).unwrap_or(Value::Null);
      let mut hooked = json!({
        "description": interaction.description,
        "states": states_json,
        "transport": interaction.transport,
      });
      if emissive {
        hooked["pact-message"] = produced_request(interaction, &transport, states.as_deref(), &request);
      }
      Replay::Ready(Box::new(Ready {
        state_values,
        variant: variant.id.clone(),
        answer: if emissive {
          Answer::Produced {
            part: PRODUCED_PART.to_string(),
          }
        } else {
          Answer::Driven
        },
        origin: json!(variant.origin),
        assignment: json!(variant.assignment),
        // Pinned to this variant (shape spec §7.1, variant-semantics spec §5.2 step 3): an
        // `optional` pinned to `absent` admits only absence, an `any-of` pinned to `SHIPPED` only
        // that. Matching against the unpinned shape would accept `PENDING` where the consumer
        // demonstrated `SHIPPED`, and the variant would have proved nothing.
        plan: contributions.compile(&spec, &assignment, Some(&variant.id)),
        resolve: if emissive {
          produced_resolver
        } else {
          decoded_parts
        },
        content_types: interaction.content_types.clone().unwrap_or_default(),
        content_shapes: super::session::content_shapes(
          &interaction.parts,
          interaction.content_types.as_ref().unwrap_or(&ContentTypes::new()),
        ),
        states: states.unwrap_or_default(),
        request,
        generate_from: None,
        fresh: fresh_parts(&interaction.parts),
        contributed: Arc::clone(&contributed),
        legacy: false,
        warnings,
        redacted: redacted.clone(),
        secrets,
        recorded_redacted: recorded_redacted.clone(),
        interaction: hooked,
      }))
    })
    .collect();

  Prepared {
    // With no binding of a plugin transport's kind, it is reached at the provider, as a pact's is (ADR
    // 0111 decision 4).
    at_provider: interaction.selection.variants.first().is_some_and(|variant| {
      legacy_plugins::contract_transport(interaction, &recorded_parts(variant)).is_some()
    }),
    reference,
    transport,
    replays,
  }
}

/// What the hooks are told about a contract's message (ADR 0067 decision 4), as
/// `interaction.pact-message`: today's request for it, built from the contract, whether it is
/// synchronous, the transport it names when that is not the default kind, which the `http`
/// hook's `pact-message` format routes by as `--transports` does (ADR 0046 decision 4), and the type
/// its body is expected to be (ADR 0143).
fn produced_request(
  interaction: &contract::Interaction,
  kind: &str,
  states: Option<&[contract::ResolvedState]>,
  recorded: &crate::component::Parts,
) -> Value {
  // A message's request is any part beside the message (ADR 0067 decision 2).
  let sent = recorded
    .iter()
    .find(|(name, _)| name.as_str() != PRODUCED_PART)
    .map(|(name, part)| (name.as_str(), part));
  let declared = sent.and_then(|(name, _)| {
    interaction
      .content_types
      .as_ref()
      .and_then(|types| types.get(name))
  });
  let mut asked = json!({
    "request": legacy_pact::contract_message_request(
      &interaction.description,
      states.unwrap_or_default(),
      sent.map(|(_, part)| part),
      declared,
    ),
    "synchronous": sent.is_some(),
  });
  if kind != MESSAGE_TRANSPORT_KIND {
    asked["transport"] = json!(kind);
  }
  if let Some(content_type) = expected_message_type(interaction, recorded) {
    asked["content-type"] = json!(content_type);
  }
  asked
}

/// The type a contract expects its message's body to be: the one its recorded metadata names, which has the
/// parameters a plugin's type has, else the one its body is declared as.
fn expected_message_type<'a>(
  interaction: &'a contract::Interaction,
  recorded: &'a crate::component::Parts,
) -> Option<&'a str> {
  let stated = recorded
    .get(PRODUCED_PART)
    .and_then(|message| message.get("metadata")?.content.get("contentType")?.as_str());
  stated.or_else(|| {
    let types = interaction.content_types.as_ref()?.get(PRODUCED_PART)?;
    types.get("body").map(String::as_str)
  })
}

/// A produced message read as a reply is, with one addition (ADR 0067 decision 3): its metadata's
/// `contentType` is read as the message's content type, as today's verifier takes it: the body's
/// label, else the metadata's own `contentType`, else the type the content registry detects its
/// octets as. A body's label is where an `http` hook in `pact-message` format puts the reply's
/// `Content-Type`, and a producer in a test that gave no type has neither label nor member (ADR 0056
/// decision 1). So the contract's check of the type, on the metadata, sees the type the message has.
fn produced_resolver(
  parts: &crate::component::Parts,
  declared: &ContentTypes,
  content: Option<&dyn ContentComponent>,
) -> Decoded {
  let mut decoded = decoded_parts(parts, declared, content);
  let Some(message) = parts.get(PRODUCED_PART) else {
    return decoded;
  };
  if let Some(content_type) = super::wire::produced_message_type(message, content) {
    decoded.values = decoded.values.capture(
      format!("$.{PRODUCED_PART}.metadata.contentType"),
      plan::RuntimeValue::String(content_type),
    );
  }
  decoded
}

/// A v1–v4 pact's interaction (plan task 5.4): compiled by design 3.5's matching-rule compiler,
/// replayed from the pact's own request example, **one** variant.
///
/// That single variant is the degenerate case of the same arithmetic, not a branch around it
/// (contract-file spec §8.3, variant-semantics spec §9): one example is one variant, its id is
/// `base` and its assignment is empty, so every count in the summary means what it means for a
/// contract. What the pact under-covers it under-covers honestly — the fix for that is to run the
/// consumer's suite under Janus, which is the incentive the migration path wants anyway.
///
/// Only the **response** is compiled. The request is replayed verbatim, so matching it against
/// itself would assert nothing (the same rule the shape path follows, [`drive`]). That has a
/// pleasant consequence: a request body in a content type design 3.5 cannot compile still replays,
/// byte for byte, instead of failing an interaction whose response is perfectly checkable.
fn prepare_legacy(
  pact: &LegacyPact,
  index: usize,
  format: &str,
  contributions: &Contributions,
  redaction: &Redaction,
) -> Prepared {
  let bridges = Bridges::read(contributions.capabilities());
  match &legacy_plugins::settle(&pact.interactions[index], &bridges) {
    PactInteraction::Http(http) => prepare_legacy_http(pact, http, index, format, redaction),
    PactInteraction::Message(message) => prepare_legacy_message(pact, message, index, format, redaction),
    // ADR 0110 decision 5: verified through the plugins' bridges when they can verify all of it.
    PactInteraction::NeedsPlugins(needs) => match legacy_plugins::bridged(needs, &bridges, &pact.plugins) {
      Ok(Bridged::Interaction(PactInteraction::Http(http))) => {
        prepare_legacy_http(pact, &http, index, format, redaction)
      }
      Ok(Bridged::Interaction(PactInteraction::Message(message))) => {
        prepare_legacy_message(pact, &message, index, format, redaction)
      }
      Ok(Bridged::Interaction(PactInteraction::NeedsPlugins(_))) => {
        refuse_plugin_interaction(pact, needs, index, format, &Refused::Kind)
      }
      Ok(Bridged::Transport(transport)) => {
        prepare_plugin_transport(pact, needs, &transport, index, format, redaction)
      }
      Err(refused) => refuse_plugin_interaction(pact, needs, index, format, &refused),
    },
  }
}

/// A v1–v4 HTTP interaction's one variant ([`prepare_legacy`]).
fn prepare_legacy_http(
  pact: &LegacyPact,
  interaction: &legacy_pact::LegacyInteraction,
  index: usize,
  format: &str,
  redaction: &Redaction,
) -> Prepared {
  let states = legacy_states(&interaction.provider_states);
  let reference = legacy_reference(
    pact,
    index,
    &interaction.description,
    &states,
    format,
    interaction.id.as_ref(),
  );
  // v1–v4 pacts are HTTP request/response documents by their own specification, so there is
  // nothing to read a transport kind out of: the interaction has one.
  let transport = DEFAULT_TRANSPORT_KIND.to_string();

  let response = match legacy_pact::interaction_response(interaction) {
    Ok(response) => response,
    Err(err) => {
      return Prepared {
        at_provider: false,
        reference,
        transport,
        replays: vec![Replay::Broken {
          variant: LEGACY_VARIANT.to_string(),
          error: unsupported_body(&err, index, "response"),
        }],
      };
    }
  };

  let states_json = serde_json::to_value(&states).unwrap_or(Value::Null);
  // A pact is not redacted, but nothing a run reports repeats its credentials (ADR 0074 decision 7).
  let redacted = redaction.reported(Some(&transport));
  let request = legacy_pact::request_parts(&interaction.request);
  let mut secrets = Secrets::default();
  secrets.collect_parts(&redacted, &request);
  secrets.collect_parts(&redacted, &legacy_pact::response_parts(&interaction.response));
  Prepared {
    at_provider: false,
    reference,
    transport,
    replays: vec![Replay::Ready(Box::new(Ready {
      state_values: None,
      variant: LEGACY_VARIANT.to_string(),
      answer: Answer::Driven,
      origin: json!(crate::variant::Origin::Base),
      assignment: json!([]),
      plan: compile_legacy_response(&response),
      resolve: legacy_resolver,
      // The reply's body is read as the pact's content type (ADR 0036 decision 4); the request
      // replays the recorded octets, so it declares nothing.
      content_types: legacy_pact::response_types(&response),
      content_shapes: BTreeMap::new(),
      states,
      request,
      generate_from: RequestTemplate::of(&interaction.request).map(|template| {
        Box::new(template.with_plugin(
          interaction.request_generator.clone(),
          interaction.field_generators.clone(),
        ))
      }),
      fresh: BTreeMap::new(),
      contributed: Arc::default(),
      legacy: true,
      warnings: Vec::new(),
      redacted,
      secrets,
      recorded_redacted: Vec::new(),
      interaction: json!({
        "description": interaction.description,
        "states": states_json,
        "transport": { "kind": DEFAULT_TRANSPORT_KIND },
      }),
    }))],
  }
}

/// A v1–v4 interaction's provider states as a variant needs them. v3 state parameters travel as
/// they stand — a `state-setup` hook in `pact-state-change` format hands the provider exactly the
/// `{state, params, action}` it received before Janus existed (lifecycle-hooks spec §8.4). v1/v2's
/// bare state string arrives here as a state with no parameters, which is what it is.
fn legacy_states<S>(states: &[S]) -> Vec<contract::ResolvedState>
where
  S: legacy_pact::StateLike,
{
  states.iter().map(legacy_pact::StateLike::resolved).collect()
}

/// How a v1–v4 interaction is named in every event of the run.
fn legacy_reference(
  pact: &LegacyPact,
  index: usize,
  description: &str,
  states: &[contract::ResolvedState],
  format: &str,
  id: Option<&String>,
) -> Value {
  let mut reference = json!({
    "contract": { "consumer": pact.consumer, "provider": pact.provider },
    "index": index,
    "description": description,
    "states": states.iter().map(|state| state.name.clone()).collect::<Vec<_>>(),
    "format": format,
  });
  // The broker's id for the interaction, which a published result is keyed by (spec §8.3).
  if let Some(id) = id {
    reference["id"] = json!(id);
  }
  reference
}

/// A v1–v4 message interaction (staged plan S1.7): one variant, as an HTTP one has, whose message is
/// produced by a `produce-message` hook rather than driven through a transport (lifecycle-hooks spec
/// §3.4), and compared with the one the pact expects as today's verifier compares it. The hooks are
/// told what today's verifier would POST for it (`pact-message`), which the `http` hook's
/// `pact-message` format sends.
fn prepare_legacy_message(
  pact: &LegacyPact,
  message: &MessageInteraction,
  index: usize,
  format: &str,
  redaction: &Redaction,
) -> Prepared {
  let states = legacy_states(&message.provider_states);
  let reference = legacy_reference(
    pact,
    index,
    &message.description,
    &states,
    format,
    message.id.as_ref(),
  );
  // The transport it is routed by, which a hook's `when` selects on: the one the pact names, else
  // the message kind.
  let transport = message
    .transport
    .clone()
    .unwrap_or_else(|| MESSAGE_TRANSPORT_KIND.to_string());

  let expected = match legacy_pact::interaction_message(message) {
    Ok(expected) => expected,
    Err(err) => {
      let part = if message.synchronous {
        "response/0"
      } else {
        "contents"
      };
      return Prepared {
        at_provider: false,
        reference,
        transport,
        replays: vec![Replay::Broken {
          variant: LEGACY_VARIANT.to_string(),
          error: json!({
            "code": "contract-invalid",
            "problems": [{ "pointer": format!("/interactions/{index}/{part}"), "message": err.to_string() }],
          }),
        }],
      };
    }
  };

  let states_json = serde_json::to_value(&states).unwrap_or(Value::Null);
  let mut pact_message = json!({ "request": message.request, "synchronous": message.synchronous });
  if let Some(named) = &message.transport {
    pact_message["transport"] = json!(named);
  }
  if let Some(content_type) = &expected.content_type {
    pact_message["content-type"] = json!(content_type);
  }
  Prepared {
    at_provider: false,
    reference,
    transport: transport.clone(),
    replays: vec![Replay::Ready(Box::new(Ready {
      state_values: None,
      variant: LEGACY_VARIANT.to_string(),
      answer: Answer::Produced {
        part: legacy_pact::MESSAGE_PART.to_string(),
      },
      origin: json!(crate::variant::Origin::Base),
      assignment: json!([]),
      plan: legacy_compile::compile_message(&expected, legacy_pact::MESSAGE_PART),
      resolve: legacy_message_resolver,
      content_types: legacy_pact::message_types(&expected),
      content_shapes: BTreeMap::new(),
      states,
      request: Parts::new(),
      generate_from: None,
      fresh: BTreeMap::new(),
      contributed: Arc::default(),
      legacy: true,
      warnings: Vec::new(),
      // A message's kind declares no credentials unless a transport of that kind does.
      redacted: redaction.reported(Some(&transport)),
      secrets: Secrets::default(),
      recorded_redacted: Vec::new(),
      interaction: json!({
        "description": message.description,
        "states": states_json,
        "transport": { "kind": transport },
        "pact-message": pact_message,
      }),
    }))],
  }
}

/// A v1–v4 interaction carried over a pact plugin's transport (ADR 0111): one variant, driven through
/// the transport kind its bridge contributes in one send, whose reply is the plugin's verdict, read by the
/// bridge's `verdict` action and nothing else. With no binding of the kind, it is reached at the provider,
/// as today's verifier reaches it.
fn prepare_plugin_transport(
  pact: &LegacyPact,
  needs: &PluginInteraction,
  transport: &PluginTransport,
  index: usize,
  format: &str,
  redaction: &Redaction,
) -> Prepared {
  let states = legacy_states(&needs.provider_states);
  let reference = legacy_reference(
    pact,
    index,
    &needs.description,
    &states,
    format,
    needs.id.as_ref(),
  );
  let states_json = serde_json::to_value(&states).unwrap_or(Value::Null);
  Prepared {
    reference,
    transport: transport.kind.clone(),
    at_provider: true,
    replays: vec![Replay::Ready(Box::new(Ready {
      variant: LEGACY_VARIANT.to_string(),
      answer: Answer::Driven,
      origin: json!(crate::variant::Origin::Base),
      assignment: json!([]),
      states,
      request: transport.request(),
      generate_from: None,
      fresh: BTreeMap::new(),
      contributed: Arc::default(),
      state_values: Some((
        legacy_plugins::TRANSPORT_REQUEST.to_string(),
        legacy_plugins::TRANSPORT_PROVIDER_STATE.to_string(),
      )),
      legacy: true,
      plan: legacy_compile::compile_plugin_verdict(
        &transport.action,
        legacy_plugins::TRANSPORT_RESPONSE,
        legacy_plugins::TRANSPORT_VERDICT,
      ),
      resolve: decoded_parts,
      content_types: ContentTypes::new(),
      content_shapes: BTreeMap::new(),
      warnings: Vec::new(),
      redacted: redaction.reported(Some(&transport.kind)),
      secrets: Secrets::default(),
      recorded_redacted: Vec::new(),
      interaction: json!({
        "description": needs.description,
        "states": states_json,
        "transport": { "kind": transport.kind },
      }),
    }))],
  }
}

/// The kind a v1–v4 message is routed by when its pact names no transport.
const MESSAGE_TRANSPORT_KIND: &str = "message";

/// An interaction that needs a pact-plugins plugin (staged plan S1.8): refused before anything runs,
/// with no state set up and nothing sent, as `component-unavailable` naming each plugin it needs. It
/// is a result like any other, so the summary counts it as failed, and a pact that mixes it with
/// interactions the engine can verify is never reported as verified.
fn refuse_plugin_interaction(
  pact: &LegacyPact,
  needs: &PluginInteraction,
  index: usize,
  format: &str,
  refused: &Refused,
) -> Prepared {
  let mut reference = json!({
    "contract": { "consumer": pact.consumer, "provider": pact.provider },
    "index": index,
    "description": needs.description,
    "states": needs.provider_states.iter().map(|state| state.name.clone()).collect::<Vec<_>>(),
    "format": format,
  });
  if let Some(id) = &needs.id {
    reference["id"] = json!(id);
  }
  let error = serde_json::to_value(EngineError::pact_plugin_refused(
    &needs.plugins,
    refused.why(),
    refused.message(),
  ))
  .unwrap_or(Value::Null);
  Prepared {
    at_provider: false,
    reference,
    transport: DEFAULT_TRANSPORT_KIND.to_string(),
    replays: vec![Replay::Broken {
      variant: LEGACY_VARIANT.to_string(),
      error,
    }],
  }
}

/// The sole variant of a converted interaction (contract-file spec §8.3).
pub(super) const LEGACY_VARIANT: &str = "base";

/// A reply read the way design 3.5's plans address it: the generic slot captures, the body decoded
/// as the pact's content type ([`legacy_pact::response_types`]), plus one string per header name
/// ([`legacy_pact::header_captures`] documents why the two forms differ), and the type an unlabelled
/// body is detected as ([`legacy_pact::detected_types`]).
fn legacy_resolver(
  parts: &Parts,
  declared: &ContentTypes,
  content: Option<&dyn ContentComponent>,
) -> Decoded {
  let decoded = decoded_parts(parts, declared, content);
  Decoded {
    values: legacy_pact::detected_types(legacy_pact::header_captures(decoded.values, parts), parts),
    notes: decoded.notes,
  }
}

/// A produced message read the way a message's plan addresses it: the generic slot captures, the
/// contents decoded as the pact's content type, and the content type today's verifier takes the
/// produced one to have ([`legacy_pact::message_captures`]).
fn legacy_message_resolver(
  parts: &Parts,
  declared: &ContentTypes,
  content: Option<&dyn ContentComponent>,
) -> Decoded {
  let decoded = decoded_parts(parts, declared, content);
  Decoded {
    values: legacy_pact::message_captures(decoded.values, parts),
    notes: decoded.notes,
  }
}

/// A v1–v4 body design 3.5 cannot compile, as the error a result carries: a body that claimed to be
/// JSON, or another type, and was not is a **document** problem, carrying a pointer into the pact its
/// author can act on. Every body kind is compiled since S1.23, so none is refused as a missing
/// component.
fn unsupported_body(err: &legacy_pact::Unsupported, index: usize, part: &str) -> Value {
  match err {
    legacy_pact::Unsupported::Malformed(message) => json!({
      "code": "contract-invalid",
      "problems": [{ "pointer": format!("/interactions/{index}/{part}/body"), "message": message }],
    }),
  }
}

/// Replay one interaction's variants: the one loop both source kinds run through.
fn verify_prepared(prepared: Prepared, ctx: &mut RunContext<'_>, tally: &mut Tally) -> Flow {
  // A transport the run has not started is started for the first replay that drives one (ADR 0111
  // decision 4); a produced message's hooks are told the endpoint of one started already.
  let driven = prepared
    .replays
    .iter()
    .any(|replay| matches!(replay, Replay::Ready(ready) if matches!(ready.answer, Answer::Driven)));
  let (target, unstarted) = if driven {
    match ctx.targets.target(&prepared.transport, prepared.at_provider) {
      Ok(target) => (target, None),
      Err(error) => (None, Some(error)),
    }
  } else {
    (ctx.targets.find(&prepared.transport), None)
  };
  let target = target.as_ref();
  let reference = prepared.reference;

  for replay in prepared.replays {
    // A failure that fails the run, since the last replay, ends it when asked (ADR 0053).
    let failing = tally.failed + tally.state_unavailable - tally.pending_failed;
    if ctx.policy.stop_on_failure && failing > 0 {
      return Flow::Stop;
    }
    if !ctx.filter.admits(replay.variant()) {
      tally.skipped += 1;
      tracing::debug!(variant = %replay.variant(), "variant excluded by the run's filter");
      continue;
    }

    let ready = match replay {
      Replay::Ready(ready) => ready,
      Replay::Broken { variant, error } => {
        report_failure(ctx, tally, &reference, &variant, error);
        continue;
      }
    };

    // Contract-file spec §4.3: an unknown kind is `component-unavailable` naming it, never a
    // silent skip — a verifier that cannot speak an interaction's transport has not verified it. A
    // produced message needs no transport: a hook produces it.
    if target.is_none() && matches!(ready.answer, Answer::Driven) {
      let error = unstarted.clone().unwrap_or_else(|| {
        json!({
          "code": "component-unavailable",
          "component": format!("transport/{}", prepared.transport),
        })
      });
      report_failure(ctx, tally, &reference, &ready.variant, error);
      continue;
    }

    for warning in &ready.warnings {
      ctx.stream.emit("verification/warning", warning.clone());
    }
    ctx.stream.emit(
      "verification/interaction-started",
      json!({
        "interaction": reference, "variant": ready.variant, "origin": ready.origin,
        // The states this variant needs, resolved (§6.4) — what `state-setup` is about to be asked
        // for, visible whether or not a hook is configured to do the asking.
        "states": ready.interaction["states"],
      }),
    );

    let exchange = Exchange {
      id: format!(
        "x-{}",
        tally.verified + tally.failed + tally.state_unavailable + 1
      ),
      reference: &reference,
      ready: &ready,
      transport: &prepared.transport,
    };
    let (payload, flow) = verify_exchange(&exchange, target, ctx);
    tally.record(&payload);
    if let Flow::Abort(abort) = flow {
      return Flow::Abort(abort);
    }
  }
  let failing = tally.failed + tally.state_unavailable - tally.pending_failed;
  if ctx.policy.stop_on_failure && failing > 0 {
    return Flow::Stop;
  }
  Flow::Continue
}

/// A variant that failed before any exchange happened: emitted and tallied exactly like one that
/// ran, because a result a host never saw is a variant a report would silently drop.
fn report_failure(ctx: &RunContext<'_>, tally: &mut Tally, reference: &Value, variant: &str, error: Value) {
  let mut payload = json!({
    "interaction": reference, "variant": variant, "status": "failed", "error": error,
  });
  ctx.mark(&mut payload);
  ctx
    .stream
    .emit("verification/interaction-result", payload.clone());
  tally.record(&payload);
}

/// One interaction exercised at one variant — the unit a verification result reports on, and the
/// unit a hook failure can fail without ending the run (lifecycle-hooks spec §2.2).
struct Exchange<'a> {
  id: String,
  reference: &'a Value,
  ready: &'a Ready,
  transport: &'a str,
}

/// The shape of an exchange (spec §4.1): state setup per state in recorded order, `before-request`,
/// the exchange itself, `after-response`, then teardown per state in **reverse** order — which
/// runs whether the exchange passed, failed or never ran, because the state a failed exchange left
/// behind is exactly the state that will make the next variant fail for the wrong reason.
fn verify_exchange(
  exchange: &Exchange<'_>,
  target: Option<&Target>,
  ctx: &mut RunContext<'_>,
) -> (Value, Flow) {
  let mut scratch = ExchangeScratch::default();
  let base = Occurrence {
    interaction: Some(exchange.ready.interaction.clone()),
    variant: Some(json!({
      "id": exchange.ready.variant,
      "assignment": exchange.ready.assignment,
    })),
    exchange: Some(json!({ "id": exchange.id })),
    endpoint: target.map(|target| target.endpoint.clone()),
    transport: Some(exchange.transport.to_string()),
    ..Occurrence::default()
  };

  let mut result: Option<Value> = None;
  let mut flow = Flow::Continue;

  // 1. state-setup, once per state, in recorded order — for **every** variant, including
  //    consecutive ones whose resolved parameters are identical (variant-semantics spec §6.6).
  for state in &exchange.ready.states {
    if result.is_some() {
      break;
    }
    let occurrence = Occurrence {
      state: Some(serde_json::to_value(state).unwrap_or(Value::Null)),
      ..base.clone()
    };
    if let Some(name) = unhandled_state(ctx, &occurrence) {
      if ctx.policy.fail_unhandled_states {
        let error = serde_json::to_value(EngineError::state_unhandled(&name)).unwrap_or(Value::Null);
        result = Some(json!({
          "interaction": exchange.reference, "variant": exchange.ready.variant, "status": "failed",
          "error": error,
        }));
        break;
      }
      warn_unhandled_state(exchange, &name, ctx);
    }
    let (status, aborted) = hook_point(ctx, "state-setup", &occurrence, None, &mut scratch);
    if let Some(abort) = aborted {
      flow = Flow::Abort(abort.clone());
      result = Some(hook_failure_payload(
        exchange,
        "failed",
        &abort.hook,
        &abort.error,
      ));
      break;
    }
    match status {
      HookStatus::Continue => {}
      HookStatus::StateUnavailable { hook, error } => {
        // Its own status, not a failure of the provider's behaviour: the provider cannot be put
        // into a state the consumer declared, and the remedy is a contract change.
        result = Some(hook_failure_payload(exchange, "state-unavailable", &hook, &error));
      }
      HookStatus::FailExchange { hook, error } => {
        result = Some(hook_failure_payload(exchange, "failed", &hook, &error));
      }
    }
  }

  // 2. The exchange itself: before-request and a driven send, or produce-message (spec §4.1:
  //    whichever the interaction calls for, never both).
  let mut reply = None;
  let mut executed_plan = None;
  if result.is_none() {
    match (&exchange.ready.answer, target) {
      (Answer::Produced { part }, _) => match produce(exchange, part, &base, ctx, &mut scratch) {
        Produced::Scored(driven) => {
          emit_warnings(ctx, driven.warnings);
          result = Some(driven.payload);
          executed_plan = driven.executed;
        }
        Produced::Failed(payload) => result = Some(payload),
        Produced::Aborted(abort) => {
          result = Some(hook_failure_payload(
            exchange,
            "failed",
            &abort.hook,
            &abort.error,
          ));
          flow = Flow::Abort(abort);
        }
      },
      (Answer::Driven, Some(target)) => match drive_exchange(exchange, target, &base, ctx, &mut scratch) {
        Ok(driven) => {
          emit_warnings(ctx, driven.warnings);
          result = Some(driven.payload);
          reply = driven.reply;
          executed_plan = driven.executed;
        }
        Err(Stopped::Failed(payload)) => result = Some(payload),
        Err(Stopped::Aborted(abort)) => {
          result = Some(hook_failure_payload(
            exchange,
            "failed",
            &abort.hook,
            &abort.error,
          ));
          flow = Flow::Abort(abort);
        }
      },
      // Unreachable: `verify_prepared` reports a driven replay with no target before it gets here.
      (Answer::Driven, None) => {}
    }
  }

  // 3. after-response — observing only (spec §3.6): a hook that could rewrite the response before
  //    matching would be editing the evidence, and matching has already happened by here anyway. One
  //    that fails still fails the exchange (§5.2), beside whatever the matching found.
  if let Some(inbound) = reply {
    let mut parts = inbound;
    let (status, aborted) = hook_point(ctx, "after-response", &base, Some(&mut parts), &mut scratch);
    if let (HookStatus::FailExchange { hook, error }, Some(payload)) = (status, result.as_mut()) {
      payload["status"] = json!("failed");
      payload["hook"] = json!(hook);
      payload["error"] = error;
    }
    if let Some(abort) = aborted {
      flow = Flow::Abort(abort);
    }
  }

  let mut payload = result.unwrap_or_else(
    || json!({ "interaction": exchange.reference, "variant": exchange.ready.variant, "status": "failed" }),
  );
  ctx.mark(&mut payload);

  // The result is reported *before* teardown, not after: the exchange has its outcome by here —
  // teardown is even handed it, so it can differ after a failure (spec §3.7) — and a host
  // rendering hook activity inline reads the cleanup as what it is, work after the answer.
  ctx
    .stream
    .emit("verification/interaction-result", payload.clone());

  // The evidence follows the verdict it produced (spec §9.6's `verification/executed-plan`, which
  // is where `explain --executed` gets its input): a reader learns *that* a variant failed, then
  // reads the tree showing where. The other order makes them scroll back.
  if let Some(executed) = executed_plan {
    ctx.stream.emit("verification/executed-plan", executed);
  }

  // 4. state-teardown, reverse order, always.
  let outcome = payload["status"].as_str().unwrap_or("failed");
  let outcome = match outcome {
    "verified" => "passed",
    other => other,
  };
  for state in exchange.ready.states.iter().rev() {
    let occurrence = Occurrence {
      state: Some(serde_json::to_value(state).unwrap_or(Value::Null)),
      exchange: Some(json!({ "id": exchange.id, "outcome": outcome })),
      ..base.clone()
    };
    let (_, aborted) = hook_point(ctx, "state-teardown", &occurrence, None, &mut scratch);
    if let Some(abort) = aborted {
      flow = Flow::Abort(abort);
    }
  }

  (payload, flow)
}

/// Why an exchange stopped before it had a result to score.
enum Stopped {
  /// The variant failed: its result payload.
  Failed(Value),
  /// A hook ended the run.
  Aborted(Abort),
}

/// A driven exchange (spec §4.1): the replay's request — the recorded one, cloned because
/// `before-request` may rewrite it and the recording must survive the run unchanged; or, for a pact
/// with request generators, generated now that the states have answered (ADR 0034), so a
/// `before-request` hook signs the request that is actually sent — then, for a kind that prepares its
/// request, the transport's own ([`prepare`], ADR 0114) — then `before-request`, then the send and the
/// score.
fn drive_exchange(
  exchange: &Exchange<'_>,
  target: &Target,
  base: &Occurrence,
  ctx: &mut RunContext<'_>,
  scratch: &mut ExchangeScratch,
) -> Result<Driven, Stopped> {
  let names = target.component.exchange_parts();
  let mut request = match &exchange.ready.generate_from {
    None if !exchange.ready.fresh.is_empty() => fresh_request(exchange, &names.initiating, scratch, ctx),
    None => exchange.ready.request.clone(),
    Some(request) => generated_request(exchange, request, scratch, ctx),
  };
  if let Some((part, slot)) = &exchange.ready.state_values {
    request.entry(part.clone()).or_default().insert(
      slot.clone(),
      crate::component::SlotValue {
        content: Value::Object(provider_state(exchange, scratch)),
        encoded: None,
        content_type: None,
      },
    );
  }
  let Some(mut request) = sent_parts(&request, &names) else {
    return Err(Stopped::Failed(json!({
      "interaction": exchange.reference, "variant": exchange.ready.variant, "status": "failed",
      "error": { "code": "contract-invalid", "problems": [{
        "pointer": format!("/parts/{}", names.initiating),
        "message": format!("the recorded variant has no '{}' part to send", names.initiating),
      }] },
    })));
  };

  let prepared_from = match target.component.prepares(&target.kind) {
    true => {
      let given = encode_declared(
        request,
        &exchange.ready.content_types,
        &exchange.ready.content_shapes,
        &target.component.content_slots(),
        ctx.content,
      );
      request = prepare(exchange, &given, target, &names).map_err(Stopped::Failed)?;
      Some(given)
    }
    false => None,
  };

  let (status, aborted) = hook_point(ctx, "before-request", base, Some(&mut request), scratch);
  if let Some(abort) = aborted {
    return Err(Stopped::Aborted(abort));
  }
  if let HookStatus::FailExchange { hook, error } | HookStatus::StateUnavailable { hook, error } = status {
    // A `before-request` hook that failed to sign a request would otherwise produce a 401 the
    // report would attribute to the provider; the hook's own error names the real cause.
    return Err(Stopped::Failed(hook_failure_payload(
      exchange, "failed", &hook, &error,
    )));
  }

  // What the contract recorded redacted and no hook replaced is sent as recorded (ADR 0074 decision
  // 6): a failed result names it, since a provider that wanted a credential is the likely reason.
  let unreplaced = redaction::still_redacted(&exchange.ready.recorded_redacted, &request);
  let mut secrets = exchange.ready.secrets.clone();
  secrets.collect_parts(&exchange.ready.redacted, &request);
  let mut driven = drive(
    exchange,
    Outbound {
      parts: request,
      prepared_from,
    },
    target,
    ctx.content,
    ctx.actions,
    ctx.executed_plans,
    secrets,
  )
  .map_err(Stopped::Failed)?;
  if !unreplaced.is_empty() && driven.payload["status"] == "failed" {
    driven.payload["redacted"] = json!(unreplaced);
  }
  Ok(driven)
}

/// The request `target` builds from `given`, for a kind that prepares its own (component-interfaces spec
/// §5.2.1, ADR 0114): what the hooks see, and may change, and the send carries. `given` stays the
/// engine's, for the send's `prepared-from`, so no hook can change what the exchange is compared with.
fn prepare(
  exchange: &Exchange<'_>,
  given: &Parts,
  target: &Target,
  names: &ExchangeParts,
) -> Result<Parts, Value> {
  let mut secrets = exchange.ready.secrets.clone();
  secrets.collect_parts(&exchange.ready.redacted, given);
  let prepared = target
    .component
    .prepare(Prepare {
      instance: target.instance.clone(),
      parts: given.clone(),
    })
    .map_err(|error| transport_failure(exchange, target, &error, &secrets))?;
  sent_parts(&prepared.parts, names).ok_or_else(|| {
    let error = crate::component::ComponentError::synthesised(
      "no-request",
      format!(
        "the transport prepared a request with no '{}' part to send",
        names.initiating
      ),
    );
    transport_failure(exchange, target, &error, &secrets)
  })
}

/// A variant whose exchange its transport failed: the protocol's `component-failed` (spec §10.2), whose
/// message carries the component's own, so a host can say why without reading the component's document.
/// A transport that builds or compares the request itself may quote it, so no credential is repeated
/// (ADR 0114 decision 6).
fn transport_failure(
  exchange: &Exchange<'_>,
  target: &Target,
  error: &crate::component::ComponentError,
  secrets: &Secrets,
) -> Value {
  let error = EngineError::component_failed(&format!("transport/{}", target.kind), error);
  let mut error = serde_json::to_value(error).unwrap_or(Value::Null);
  secrets.scrub_json(&mut error);
  json!({
    "interaction": exchange.reference, "variant": exchange.ready.variant, "status": "failed", "error": error,
  })
}

/// What a `produce-message` exchange came to.
enum Produced {
  /// The hooks produced the message, and it was scored.
  Scored(Driven),
  /// The variant failed before anything was scored: a hook failed, or none produced the message.
  Failed(Value),
  /// A hook ended the run.
  Aborted(Abort),
}

/// A produced exchange (lifecycle-hooks spec §3.4, staged plan S1.7): the `produce-message` hooks
/// are handed empty parts and produce the message, and `part` of what they produced is scored, as a
/// driven reply is. Where the parts came from is not a matching input (spike 1.5 finding 6): from
/// here on this is [`drive`]'s scoring.
fn produce(
  exchange: &Exchange<'_>,
  part: &str,
  base: &Occurrence,
  ctx: &mut RunContext<'_>,
  scratch: &mut ExchangeScratch,
) -> Produced {
  let mut parts = Parts::new();
  let (status, aborted) = hook_point(ctx, "produce-message", base, Some(&mut parts), scratch);
  if let Some(abort) = aborted {
    return Produced::Aborted(abort);
  }
  if let HookStatus::FailExchange { hook, error } | HookStatus::StateUnavailable { hook, error } = status {
    return Produced::Failed(hook_failure_payload(exchange, "failed", &hook, &error));
  }
  if !parts.contains_key(part) {
    // No hook ran, or none produced the part: the provider was never asked, so nothing about it
    // was verified, and the result says how to ask it.
    return Produced::Failed(json!({
      "interaction": exchange.reference, "variant": exchange.ready.variant, "status": "failed",
      "error": EngineError::message_not_produced(part),
    }));
  }
  Produced::Scored(score(
    exchange,
    parts,
    part,
    ctx.content,
    ctx.actions,
    ctx.executed_plans,
    exchange.ready.secrets.clone(),
  ))
}

/// A pact's request with its generators applied (ADR 0034), in the wire vocabulary a transport
/// sends. The provider-state values are every state's `params` in order, then whatever the
/// `state-setup` hooks returned: today's precedence (lifecycle-hooks spec §3.2). A generator that
/// produced nothing leaves the recorded value and says so, before the result it qualifies.
fn generated_request(
  exchange: &Exchange<'_>,
  request: &RequestTemplate,
  scratch: &ExchangeScratch,
  ctx: &RunContext<'_>,
) -> Parts {
  let provider_state = provider_state(exchange, scratch);
  let (generated, failures) = request.generate(&provider_state, &PactGenerators, Some(ctx.actions));
  let failures = failures
    .into_iter()
    .map(|failure| fresh::Failure {
      target: failure.target,
      generator: failure.generator,
      message: failure.message,
    })
    .collect();
  warn_generator_failures(exchange, failures, ctx);
  generated
}

/// The provider-state values a generator reads (ADR 0034 decision 3): every state's `params` in
/// order, then whatever the `state-setup` hooks returned, a later one replacing an earlier one.
fn provider_state(exchange: &Exchange<'_>, scratch: &ExchangeScratch) -> Map<String, Value> {
  let mut provider_state = Map::new();
  for state in &exchange.ready.states {
    for (name, value) in state.params.iter().flatten() {
      provider_state.insert(name.clone(), value.clone());
    }
  }
  provider_state.extend(scratch.values.iter().map(|(k, v)| (k.clone(), v.clone())));
  provider_state
}

/// A contract's recorded request with every position its shapes give a generator filled with a fresh
/// value, on the provider's side (ADR 0048), the states having answered: the request a
/// `before-request` hook sees and the provider gets. Each slot is filled as the document its shape is
/// about: a slot carried as octets is decoded by its declared type, or the type it is labelled with,
/// and encoded back by the same one. Only `initiating`, the part that is sent, is filled: what the
/// provider answers is matched, never generated.
fn fresh_request(
  exchange: &Exchange<'_>,
  initiating: &str,
  scratch: &ExchangeScratch,
  ctx: &RunContext<'_>,
) -> Parts {
  let provider_state = provider_state(exchange, scratch);
  let assignment = assignment_of(exchange.ready.assignment.as_array().map_or(&[], Vec::as_slice));
  let check = |generator: &str, node: &Value, at: &str, value: &plan::RuntimeValue| {
    ctx.contributions.check_generated(
      generator,
      node,
      at,
      value,
      &assignment,
      &exchange.ready.contributed,
      &exchange.ready.content_types,
    )
  };
  let fresh = fresh::Fresh {
    generators: ctx.contributions,
    side: "provider",
    provider_state: &provider_state,
    check: &check,
  };
  let mut request = exchange.ready.request.clone();
  let mut failures = Vec::new();
  for (part_name, slots) in request.iter_mut() {
    let Some(shapes) = exchange
      .ready
      .fresh
      .get(part_name)
      .filter(|_| part_name == initiating)
    else {
      continue;
    };
    for (slot_name, slot) in slots.iter_mut() {
      let Some(shape) = shapes.get(slot_name).filter(|shape| fresh::has_generators(shape)) else {
        continue;
      };
      let at = format!("$.{part_name}.{slot_name}");
      let declared = crate::common::declared_type(Some(&exchange.ready.content_types), part_name, slot_name);
      fill_slot(slot, shape, declared, &at, &fresh, ctx.content, &mut failures);
    }
  }
  warn_generator_failures(exchange, failures, ctx);
  request
}

/// One slot, filled where its shape gives a generator ([`fresh_request`]). A slot carried as octets
/// that cannot be read as a document is filled whole when its root names a generator (ADR 0120 decision
/// 3), and is otherwise sent as recorded, and says so, as one that cannot be written back is.
fn fill_slot(
  slot: &mut crate::component::SlotValue,
  shape: &Value,
  declared: Option<&str>,
  at: &str,
  fresh: &fresh::Fresh<'_>,
  content: Option<&dyn ContentComponent>,
  failures: &mut Vec<fresh::Failure>,
) {
  if matches!(slot.encoded.as_deref(), None | Some("json")) {
    fresh::fill(shape, &mut slot.content, at, fresh, failures);
    return;
  }
  let unread = |failures: &mut Vec<fresh::Failure>, message: String| {
    failures.push(fresh::Failure {
      target: at.to_string(),
      generator: "every generator in this slot".to_string(),
      message,
    })
  };
  let Some(content_type) = declared.or(slot.content_type.as_deref()).map(str::to_string) else {
    return unread(
      failures,
      "the slot's recorded octets have no content type to read them as a document by, so nothing in \
       them was generated; the recorded value was sent"
        .to_string(),
    );
  };
  // A slot its shape keeps as octets is filled whole, whether or not a component could decode it (ADR
  // 0120 decision 3), as is one no component can.
  if fresh::fills_octets(shape) {
    fill_octets(slot, shape, at, fresh, failures);
    return;
  }
  let document = super::wire::decode_slot(slot, Some(&content_type), content);
  if matches!(
    document,
    plan::RuntimeValue::Absent | plan::RuntimeValue::Bytes(_)
  ) {
    if shape.get(fresh::GENERATOR).is_some() {
      fill_octets(slot, shape, at, fresh, failures);
      return;
    }
    return unread(
      failures,
      format!(
        "the slot's recorded octets could not be read as '{content_type}', so nothing in them was \
         generated; the recorded value was sent"
      ),
    );
  }
  let mut document = document.to_json();
  let before = failures.len();
  fresh::fill(shape, &mut document, at, fresh, failures);
  let mut encoded = encode_slot(&document, Some(&content_type), content, Some(shape));
  if !matches!(encoded.encoded.as_deref(), Some("base64" | "text")) {
    failures.truncate(before);
    return unread(
      failures,
      format!("the generated document could not be written as '{content_type}'; the recorded value was sent"),
    );
  }
  if encoded.content_type.is_none() {
    encoded.content_type = slot.content_type.clone();
  }
  *slot = encoded;
}

/// A slot carried as octets, refilled whole by the generator its root names (ADR 0120 decision 3).
fn fill_octets(
  slot: &mut crate::component::SlotValue,
  shape: &Value,
  at: &str,
  fresh: &fresh::Fresh<'_>,
  failures: &mut Vec<fresh::Failure>,
) {
  use base64::Engine as _;
  use base64::engine::general_purpose::STANDARD as BASE64;
  let recorded = match (&slot.content, slot.encoded.as_deref()) {
    (Value::String(text), Some("base64")) => match BASE64.decode(text) {
      Ok(octets) => octets,
      Err(_) => return,
    },
    (Value::String(text), _) => text.as_bytes().to_vec(),
    _ => return,
  };
  if let Some(filled) = fresh::fill_octets(shape, &recorded, at, fresh, failures) {
    slot.content = Value::String(BASE64.encode(filled));
    slot.encoded = Some("base64".to_string());
  }
}

/// The name of the state `occurrence` is about, when no `state-setup` hook admits it (ADR 0058).
fn unhandled_state(ctx: &RunContext<'_>, occurrence: &Occurrence) -> Option<String> {
  let handled = ctx
    .hooks
    .as_ref()
    .is_some_and(|hooks| hooks.admits_any("state-setup", occurrence));
  (!handled).then(|| occurrence.state_name().unwrap_or_default().to_string())
}

/// A state no hook sets up, as a `state-unhandled` warning before the result it qualifies: the
/// exchange runs without setup, as pact-js runs it (ADR 0058).
fn warn_unhandled_state(exchange: &Exchange<'_>, state: &str, ctx: &RunContext<'_>) {
  tracing::debug!(%state, "no state-setup hook handles this provider state; the exchange runs without setup");
  ctx.stream.emit(
    "verification/warning",
    json!({
      "code": "state-unhandled",
      "interaction": exchange.reference, "variant": exchange.ready.variant, "state": state,
      "message": format!("no state-setup hook handles the provider state '{state}', so the exchange runs without setting it up"),
    }),
  );
}

/// Warnings that qualify the result about to be reported, before it.
fn emit_warnings(ctx: &RunContext<'_>, warnings: Vec<Value>) {
  for warning in warnings {
    ctx.stream.emit("verification/warning", warning);
  }
}

/// Each generator that produced nothing, as a `generator-failed` warning before the result it
/// qualifies (ADR 0034 decision 5).
fn warn_generator_failures(exchange: &Exchange<'_>, failures: Vec<fresh::Failure>, ctx: &RunContext<'_>) {
  for failure in failures {
    tracing::warn!(target = %failure.target, generator = %failure.generator, message = %failure.message, "a generator produced no value; the recorded one was sent");
    ctx.stream.emit(
      "verification/warning",
      json!({
        "code": "generator-failed",
        "interaction": exchange.reference, "variant": exchange.ready.variant,
        "target": failure.target, "generator": failure.generator, "message": failure.message,
      }),
    );
  }
}

/// What a point's hooks decided about this exchange, with the abort separated out because it ends
/// the whole run rather than this attempt.
enum HookStatus {
  Continue,
  FailExchange { hook: String, error: Value },
  StateUnavailable { hook: String, error: Value },
}

fn hook_point(
  ctx: &mut RunContext<'_>,
  point: &str,
  occurrence: &Occurrence,
  parts: Option<&mut Parts>,
  exchange: &mut ExchangeScratch,
) -> (HookStatus, Option<Abort>) {
  let stream = ctx.stream;
  let Some(runner) = ctx.hooks.as_mut() else {
    return (HookStatus::Continue, None);
  };
  let outcome = runner.run_point(point, occurrence, parts, exchange, &mut |payload| {
    stream.emit("verification/hook", payload);
  });
  match outcome {
    PointOutcome::Continue => (HookStatus::Continue, None),
    PointOutcome::FailExchange { hook, error } => (HookStatus::FailExchange { hook, error }, None),
    PointOutcome::StateUnavailable { hook, error } => (HookStatus::StateUnavailable { hook, error }, None),
    PointOutcome::Abort { hook, error } => (
      HookStatus::Continue,
      Some(Abort {
        point: point.to_string(),
        hook,
        error,
      }),
    ),
  }
}

/// A variant whose result a hook decided. The hook's own error is the cause, carried verbatim —
/// rewriting it into an engine code would lose the only thing it was carrying (spec §11).
fn hook_failure_payload(exchange: &Exchange<'_>, status: &str, hook: &str, error: &Value) -> Value {
  json!({
    "interaction": exchange.reference, "variant": exchange.ready.variant, "status": status,
    "hook": hook, "error": error,
  })
}

/// What one driven exchange produced: the result payload, the inbound parts (for
/// `after-response`), and the executed plan when the run was asked for one.
struct Driven {
  payload: Value,
  reply: Option<Parts>,
  executed: Option<Value>,
  /// What the reply's decoding says beside the verdict (ADR 0101), emitted before the result.
  warnings: Vec<Value>,
  /// What nothing reported of this exchange repeats, the reply's credentials included.
  secrets: Secrets,
}

/// What one driven exchange sends.
struct Outbound {
  parts: Parts,
  /// What the transport prepared `parts` from, when it prepares its requests (ADR 0114 decision 2).
  prepared_from: Option<Parts>,
}

/// Send the request and score the reply against this replay's plan ([`score`]) — pinned to the
/// variant on the shape path, compiled from matching rules on the v1–v4 path, and by here just a
/// plan either way. `Err` carries a payload for the cases where nothing came back to match.
fn drive(
  exchange: &Exchange<'_>,
  request: Outbound,
  target: &Target,
  content: Option<&dyn ContentComponent>,
  actions: &dyn ActionApplier,
  executed_plans: Reporting,
  secrets: Secrets,
) -> Result<Driven, Value> {
  let reference = exchange.reference;
  let variant = &exchange.ready.variant;
  let names = target.component.exchange_parts();
  let Some(answering) = names.answering.as_deref() else {
    // A drive instance whose kind has no answer cannot be scored against a reply; saying so beats
    // a variant verified against nothing.
    let error = EngineError::component_failed(
      &format!("transport/{}", target.kind),
      &crate::component::ComponentError::synthesised(
        "no-answering-part",
        "the transport names no part that answers an exchange, so there is no reply to match",
      ),
    );
    return Err(json!({
      "interaction": reference, "variant": variant, "status": "failed", "error": error,
    }));
  };

  let parts = encode_declared(
    request.parts,
    &exchange.ready.content_types,
    &exchange.ready.content_shapes,
    &target.component.content_slots(),
    content,
  );
  let sent = target.component.send(SendRequest {
    instance: target.instance.clone(),
    parts,
    prepared_from: request.prepared_from,
    await_reply: true,
    // How long a provider may take is the drive instance's own configuration (ADR 0035
    // decision 5): the HTTP transport's request timeout, today's 5 s unless the host says
    // otherwise. A run still ends when a provider hangs: a transport that waited forever would be
    // stopped by the component host's per-call deadline (component-interfaces spec §3.4), and the
    // hang reported as this variant's failure.
    timeout_ms: None,
  });
  let sent = match sent {
    Ok(result) => result,
    Err(error) => {
      // The result event reports it; a log line at the default level would say it twice.
      tracing::debug!(%variant, ?error, "the provider could not be driven for this variant");
      return Err(transport_failure(exchange, target, &error, &secrets));
    }
  };
  let Some(reply) = sent.reply else {
    // Spec §5.2: "no reply expected" and "reply expected but absent" are different observations,
    // and this is the second one — a transport that answered a driven `send` with no reply cannot
    // be matched against a response shape.
    let error = EngineError::component_failed(
      &format!("transport/{}", target.kind),
      &crate::component::ComponentError::synthesised("no-reply", "the transport returned no reply to match"),
    );
    return Err(json!({
      "interaction": reference, "variant": variant, "status": "failed", "error": error,
    }));
  };

  let mut driven = score(
    exchange,
    reply,
    answering,
    content,
    actions,
    executed_plans,
    secrets,
  );
  // What the transport has to say of the exchange, whatever the verdict (ADR 0114 decision 5). Control
  // sequences go first, so that none hides a credential from the scrubbing.
  let output: Vec<String> = sent
    .output
    .iter()
    .map(|text| driven.secrets.scrub(&crate::display::plain_text(text)))
    .flat_map(|text| text.split('\n').map(str::to_string).collect::<Vec<_>>())
    .collect();
  if output.iter().any(|line| !line.trim().is_empty()) {
    driven.payload["output"] = json!(output);
  }
  Ok(driven)
}

/// Score a reply, or a produced message, against the replay's plan. Only the `answering` part is
/// scored. A request was replayed verbatim, so matching it against itself would assert nothing; the
/// provider answers for the response (variant-semantics §5.2). A shape-compiled plan carries every
/// part and the answering subtree is picked out of it, by the name the transport gives it; a v1–v4
/// plan is compiled from the response or the message alone, so its root already *is* that subtree
/// and the fallback is the whole of it.
fn score(
  exchange: &Exchange<'_>,
  reply: Parts,
  answering: &str,
  content: Option<&dyn ContentComponent>,
  actions: &dyn ActionApplier,
  executed_plans: Reporting,
  mut secrets: Secrets,
) -> Driven {
  let reference = exchange.reference;
  let variant = &exchange.ready.variant;
  let Decoded {
    values: resolver,
    notes,
  } = (exchange.ready.resolve)(&reply, &exchange.ready.content_types, content);
  // What the provider answered under a redacted member is a secret too (ADR 0074 decision 7).
  secrets.collect_parts(&exchange.ready.redacted, &reply);
  let warnings = decode_warnings(exchange, &notes);
  // A component that died decoding the reply, rather than refusing it, is the component's failure and
  // not the provider's (component-interfaces spec §11.3, ADR 0101 decision 4).
  if let Some(DecodeNote::Failed {
    target,
    content_type,
    error,
  }) = notes
    .iter()
    .find(|note| matches!(note, DecodeNote::Failed { .. }))
  {
    let mut error = EngineError::component_failed(&format!("content/{content_type}"), error);
    if let Some(details) = error.details.as_mut() {
      details["path"] = json!(target);
    }
    return Driven {
      payload: json!({ "interaction": reference, "variant": variant, "status": "failed", "error": error }),
      reply: Some(reply),
      executed: None,
      warnings,
      secrets,
    };
  }
  // `match:content-type` reads the reply's own octets and labels (staged plan S1.10, ADR 0049): by
  // the declared or labelled type on the contract path, by detection on the v1–v4 path.
  let detection = content.map(|content| crate::component::ContentDetection {
    content,
    parts: Some(&reply),
    declared: Some(&exchange.ready.content_types),
    by_label: !exchange.ready.legacy,
  });
  let mut executed = execute_with(
    &exchange.ready.plan,
    &resolver,
    detection
      .as_ref()
      .map(|detection| detection as &dyn plan::ContentDetector),
    Some(actions),
  );
  // Before anything is built from it, so no mismatch, executed plan or event repeats a credential.
  secrets.scrub_executed(&mut executed);
  let response = find_container(&executed, answering).unwrap_or(&executed);
  let (status, mismatches) = outcome(response);

  let matched = status == Status::Matched;
  let payload = match status {
    Status::Matched => {
      tracing::debug!(%variant, "variant verified");
      json!({ "interaction": reference, "variant": variant, "status": "verified" })
    }
    Status::Mismatched => {
      tracing::debug!(%variant, count = mismatches.len(), "variant failed");
      json!({
        "interaction": reference, "variant": variant, "status": "failed",
        "mismatches": mismatches
          .iter()
          .map(|mismatch| mismatch_json(mismatch, executed_plans.segments))
          .collect::<Vec<_>>(),
      })
    }
  };

  // The answering subtree that was scored, not the whole tree. The resolver holds only the reply,
  // so a shape-compiled plan's request half resolves every path to absence and would show the
  // request failing, when the verdict never looked at it. A v1–v4 plan is the response alone, so
  // this is also what makes the two paths read the same.
  let executed = executed_plans.wants(matched).then(|| {
    let mut plan = plan::plan_json(&exchange.ready.plan);
    secrets.scrub_json(&mut plan);
    let mut event = json!({
      "interaction": reference,
      "variant": variant,
      "status": if matched { "verified" } else { "failed" },
      "plan": plan,
    });
    executed_plans.display(&mut event, "text", &plan::render_executed_marked(response));
    event
  });

  Driven {
    payload,
    reply: Some(reply),
    executed,
    warnings,
    secrets,
  }
}

/// What a reply's decoding says beside its verdict (ADR 0101), as `verification/warning`s before the
/// result: a loss a decode reported (`content-degraded`), and a slot that arrived labelled with a type
/// other than the one the contract declares and was decoded as declared (`content-type-differs`). A
/// v1–v4 pact's type is checked on its header (ADR 0043), so a pact's replay is not told the second.
fn decode_warnings(exchange: &Exchange<'_>, notes: &[DecodeNote]) -> Vec<Value> {
  let (reference, variant) = (exchange.reference, &exchange.ready.variant);
  notes
    .iter()
    .filter_map(|note| match note {
      DecodeNote::Degraded {
        target,
        content_type,
        degradation,
      } => {
        let code = degradation.get("code").and_then(Value::as_str).unwrap_or("degraded");
        let message = degradation.get("message").and_then(Value::as_str).unwrap_or_default();
        Some(json!({
          "code": "content-degraded",
          "interaction": reference, "variant": variant, "target": target,
          "content-type": content_type, "degradation": degradation,
          "message": format!("decoded as '{content_type}', which loses something here ({code}): {message}"),
        }))
      }
      DecodeNote::Relabelled {
        target,
        declared,
        labelled,
      } if !exchange.ready.legacy => Some(json!({
        "code": "content-type-differs",
        "interaction": reference, "variant": variant, "target": target,
        "declared": declared, "labelled": labelled,
        "message": format!("the contract declares '{declared}' and the provider labelled it '{labelled}'; it was decoded as '{declared}'"),
      })),
      _ => None,
    })
    .collect()
}

/// This engine's resolution against the one the contract recorded, when they differ (§6.4).
/// `None` when they agree, or when the contract recorded none — an older writer that recorded no
/// resolved states is not disagreeing with anything.
fn state_disagreement(
  resolved: Option<&Vec<contract::ResolvedState>>,
  variant: &contract::RecordedVariant,
) -> Option<(Value, Value)> {
  let recorded = variant.states.as_ref()?;
  let resolved = resolved?;
  (resolved != recorded).then(|| {
    (
      serde_json::to_value(resolved).expect("ResolvedState always serializes"),
      serde_json::to_value(recorded).expect("ResolvedState always serializes"),
    )
  })
}

/// How an interaction is named in every event of the run: the contract it came from, its index,
/// and its identity (description plus states — contract-file spec §4.2). Enough for a host to
/// point a user at one line of one file without the engine assuming anything about file layout.
fn interaction_ref(
  contract: &Contract,
  index: usize,
  interaction: &contract::Interaction,
  format: &str,
) -> Value {
  json!({
    "contract": { "consumer": contract.consumer.name, "provider": contract.provider.name },
    "index": index,
    "description": interaction.description,
    "states": interaction.states.as_ref().map(|states| {
      states.iter().map(|state| state.name.clone()).collect::<Vec<_>>()
    }),
    // Which document this interaction came from (ADR 0011). A run may mix a contract and a v1–v4
    // pact, and a result that did not say which it came from would send its reader to the wrong
    // file.
    "format": format,
  })
}

/// Why a variant with a point its component no longer declares is not run (ADR 0119 decision 7).
pub(super) fn undeclared_point(dimension: &str, point: &str) -> String {
  format!(
    "this variant records the point '{point}' of '{dimension}', which the component loaded does not declare"
  )
}

/// The recorded interaction as the document the plan compiler already understands. A contract
/// interaction *is* an interaction specification plus evidence (`interaction_spec::model`'s own
/// header says so), so this rebuilds the specification rather than teaching the compiler a second
/// input shape — which is also what makes the verifier's plans the consumer's plans.
fn interaction_spec(interaction: &contract::Interaction) -> Result<InteractionSpec, Vec<Problem>> {
  interaction_spec::parse(&interaction.spec_document()).map_err(|err| err.problems)
}

/// A replayed request's declared content slots, turned back into octets (contract-file spec §5.5):
/// the contract records a declared slot as its document, tagged with its type, and the transport
/// carries octets. A slot already carried as octets or text is sent as it stands, and so is every
/// slot the transport does not treat as content (component-interfaces spec §5.5).
fn encode_declared(
  mut request: Parts,
  declared: &ContentTypes,
  shapes: &BTreeMap<String, contract::ShapePart>,
  content_slots: &crate::component::ContentSlots,
  content: Option<&dyn ContentComponent>,
) -> Parts {
  for (part_name, slots) in request.iter_mut() {
    let (Some(types), Some(names)) = (declared.get(part_name), content_slots.get(part_name)) else {
      continue;
    };
    for (slot_name, slot) in slots.iter_mut() {
      let as_document = matches!(slot.encoded.as_deref(), None | Some("json"));
      if let Some(content_type) = types.get(slot_name)
        && names.contains(slot_name)
        && as_document
      {
        let shape = shapes.get(part_name).and_then(|shapes| shapes.get(slot_name));
        *slot = encode_slot(&slot.content, Some(content_type), content, shape);
      }
    }
  }
  request
}

/// A recorded assignment (`[{dimension, point}, …]`, contract-file spec §5.2) as the compiler's
/// pinning map. An entry the engine cannot read is skipped rather than fatal: the compiler treats
/// an unknown dimension as unpinned (`plan::compile`'s own documented leniency), so a contract
/// written by a newer engine degrades to a wider match instead of refusing to verify at all.
fn assignment_of(recorded: &[Value]) -> Assignment {
  let mut assignment = Assignment::new();
  for entry in recorded {
    let dimension = entry.get("dimension").and_then(Value::as_str);
    let point = entry.get("point").and_then(Value::as_str);
    if let (Some(dimension), Some(point)) = (dimension, point) {
      assignment.insert(dimension.to_string(), point.to_string());
    } else {
      tracing::warn!(entry = %entry, "unreadable assignment entry; that dimension stays unpinned");
    }
  }
  assignment
}

/// The recorded variant's parts, in the wire form `transport/send` takes (variant-semantics spec
/// §5.2 step 2: "the provider sees the bytes the consumer actually sent"). No conversion happens
/// because none is needed — a contract's `SlotValue` *is* the component interface's `SlotValue`
/// (component-interfaces spec §4), which is the whole point of that reuse. Which of them is sent is
/// the transport's to say ([`sent_parts`]), so nothing here names one.
fn recorded_parts(variant: &contract::RecordedVariant) -> Parts {
  variant.parts.clone()
}

/// The parts whose shapes name a generator somewhere, which a replay fills (ADR 0048).
fn fresh_parts(parts: &BTreeMap<String, contract::ShapePart>) -> BTreeMap<String, contract::ShapePart> {
  parts
    .iter()
    .filter(|(_, slots)| slots.values().any(fresh::has_generators))
    .map(|(name, slots)| (name.clone(), slots.clone()))
    .collect()
}

/// The part a replay sends: the one the transport starts an exchange with (kernel-boundary review
/// finding 8). `None` when the replay has no such part, which is the document's problem.
fn sent_parts(parts: &Parts, names: &ExchangeParts) -> Option<Parts> {
  let part = parts.get(&names.initiating)?;
  Some(Parts::from([(names.initiating.clone(), part.clone())]))
}

#[cfg(test)]
mod tests {
  use super::*;

  /// ADR 0143: a plugin's body is declared by no content component, and its type's parameters are only in
  /// the metadata, so what the metadata names comes first.
  #[test]
  fn a_contracts_message_is_expected_as_its_metadata_says_and_else_as_its_body_is_declared() {
    let interaction: contract::Interaction = serde_json::from_value(json!({
      "description": "an event", "transport": { "kind": "message", "mode": "emissive" }, "parts": {},
      "content-types": { "message": { "body": "application/json" } },
      "selection": { "report": {}, "variants": [] },
    }))
    .unwrap();
    let recorded = |metadata: Value| {
      serde_json::from_value(json!({ "message": { "metadata": { "content": metadata } } })).unwrap()
    };
    let protobuf = recorded(json!({ "contentType": "application/protobuf;message=.shop.Order" }));
    assert_eq!(
      expected_message_type(&interaction, &protobuf),
      Some("application/protobuf;message=.shop.Order")
    );
    let untyped = recorded(json!({ "topic": "orders" }));
    assert_eq!(
      expected_message_type(&interaction, &untyped),
      Some("application/json")
    );
  }

  #[test]
  fn a_run_that_panics_still_ends_its_stream_with_the_panic_as_its_error() {
    let stream = Stream::new("s-1".to_string());
    guarded(&stream, json!({ "status": "failed", "contracts": 1 }), || {
      panic!("a bug in the run");
    });
    let events = stream.drain(10);
    assert_eq!(events.len(), 1);
    assert!(events[0].last);
    assert_eq!(events[0].kind, "verification/finished");
    assert_eq!(events[0].payload["status"], json!("failed"));
    assert_eq!(events[0].payload["contracts"], json!(1));
    assert_eq!(events[0].payload["error"]["code"], json!("internal"));
    assert!(
      events[0].payload["error"]["message"]
        .as_str()
        .is_some_and(|message| message.contains("a bug in the run")),
      "{:?}",
      events[0].payload
    );
  }

  #[test]
  fn a_run_that_finishes_keeps_the_summary_it_sent() {
    let stream = Stream::new("s-2".to_string());
    guarded(&stream, json!({ "status": "failed" }), || {
      stream.finish("verification/finished", json!({ "status": "verified" }));
    });
    let events = stream.drain(10);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].payload["status"], json!("verified"));
  }
}
