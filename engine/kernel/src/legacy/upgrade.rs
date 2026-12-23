//! `upgrade/pact` (contract-file spec §8, protocol spec §8.4, plan task 5.5): a v1–v4 pact
//! converted into a Janus contract — matching rules become shapes, the single example becomes the
//! sole variant, and **every place the conversion lost something or chose between readings
//! produces a finding**.
//!
//! **Conversion is not required to be lossless, and pretending otherwise would be the failure mode
//! here** (spec §8.1). The shape language and v1–v4's matcher vocabulary are not in bijection:
//! there is no intersection operator for an `AND` of two unrelated rules, no way to name most
//! disjunctions, v1–v4's own header default is a *comparison* rather than a value set, and their
//! closed request query and body are closures a shape refuses to make (ADR 0007). Each of those is reported rather than papered over, and an empty `findings`
//! list is a claim — a strong one: this conversion was exact.
//!
//! **Why this is not how a pact gets verified.** Plan task 5.4 verifies a pact where it stands,
//! through design 3.5's compiler, losing nothing. Upgrading is the *other* operation: it produces
//! a document the consumer's own suite can then grow — new variants, an `optional` where the pact
//! only ever showed one example — and it is the thing a `janus upgrade` user is asking for. A
//! verifier should never reach for it, and nothing in `protocol::verification` does.
//!
//! **Precedence is not reimplemented here.** Which declared rule governs a position, and whether
//! it cascaded, is [`winning_rule`]'s answer — the same one plans get. A converter
//! that scored rules its own way could produce a contract that verifies differently from the pact
//! it came from, which is exactly what plan-grammar spec §4.4's two-path agreement rule forbids.
//!
//! Permanently v1–v4-shaped, and so inside the v1–v4 boundary ([`crate::legacy`]) rather than
//! under `contract/`: this half of the kernel is the compatibility layer, and
//! `kernel-boundary-review.md`'s findings 3 and 6 asked that the module tree say so (S1.11).

use super::compile::{
  LIST, LegacyBody, LegacyPart, MEDIA_TYPE, OPTIONAL_PART_HEADERS, STATUS_CLASS, accepts_empty_text,
  admits_itself, anchored_pattern, best_rule, definition_rules, each_value_category, elements_alike,
  form_parameters, is_map_entry_rule, is_whole_equality, list_elements, names_ruled_below, namespace_of,
  only_element, rerooted, rules_for, status_class, type_rule_names, type_rule_reaches,
};
use super::multipart as legacy_multipart;
use super::pact::{
  self as legacy_pact, BodyKind, LegacyInteraction, MESSAGE_PART, MessageInteraction, PactInteraction,
  PactPlugin, PluginInteraction, Unsupported,
};
use super::plugins::{self, Bridged, Bridges, PluginTransport};
use super::recorded;
use super::xml::{self as legacy_xml, rule_name};
use crate::common::{ContentTypes, Requirement, State, Transport};
use crate::component::PactGenerators;
use crate::component::{Parts, SlotValue};
use crate::contract::{
  self, Contract, ContractError, Interaction, Party, Problem, RecordedSelection, RecordedVariant,
  ResolvedState, ShapePart,
};
use crate::plan::{self, Literal, RuntimeValue};
use crate::variant::{self, SamplingPolicy};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::generators::{Generator, Generators};
use pact_models::http_parts::HttpPart;
use pact_models::matchingrules::expressions::MatchingRuleDefinition;
use pact_models::matchingrules::{MatchingRule, MatchingRuleCategory, MatchingRules, RuleList, RuleLogic};
use pact_models::path_exp::{DocPath, PathToken};
use pact_models::provider_states::ProviderState;
use pact_models::v4::http_parts::{HttpRequest, HttpResponse};
use pact_models::v4::message_parts::MessageContents;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What a conversion produced: the contract, and everything the author should know about it.
pub struct Upgraded {
  pub contract: Contract,
  pub findings: Vec<Finding>,
}

/// One spot in the source pact where the conversion lost something or made a judgement call
/// (contract-file spec §8.4, `schemas/v1/upgrade-findings.schema.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
  /// Open vocabulary; an unknown code is displayed, never dispatched on.
  pub code: String,
  /// `lossy`, `judgement` or `note` — three things that would otherwise be read as one severity.
  pub kind: String,
  /// RFC 6901 pointer into the **source pact**: the file the author is looking at.
  pub path: String,
  /// Prose addressed to that author — what was decided and what to check.
  pub message: String,
  /// Where the construct ended up in the converted contract, when there is such a place.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub target: Option<String>,
}

impl Finding {
  /// A finding located in the source pact only — an interaction-level decision, where there is no
  /// single place in the contract to point at.
  fn new(code: &str, kind: &str, path: String, message: String) -> Finding {
    Finding {
      code: code.to_string(),
      kind: kind.to_string(),
      path,
      message,
      target: None,
    }
  }

  /// A finding located in both documents.
  fn at(code: &str, kind: &str, at: &Where, message: String) -> Finding {
    Finding {
      code: code.to_string(),
      kind: kind.to_string(),
      path: at.source.clone(),
      message,
      target: Some(at.target.clone()),
    }
  }
}

/// What `upgrade/pact`'s `options` may ask of a conversion (engine-protocol spec §8.4).
#[derive(Debug, Clone, Default)]
pub struct Options {
  /// Leave every pending interaction out of the contract, rather than converting it without its
  /// flag (ADR 0051). Each one left out is a `pending-excluded` finding.
  pub exclude_pending: bool,
  /// What the contract records redacted (ADR 0074 decision 5): the transport's credentials. Each
  /// member redacted is a `value-redacted` finding. The default redacts nothing, which is what
  /// `add-pact-interaction` asks for: its session redacts the contract it writes.
  pub redaction: crate::redaction::Redaction,
  /// The bridges of the plugins the pact names (ADR 0115 decision 7), whose handshakes say which bodies,
  /// rules and transports are theirs. An interaction they cannot verify is dropped, and with none, the
  /// default, so is every one that needs a plugin.
  pub bridges: Bridges,
}

/// Convert a v1–v4 pact document to a Janus contract, with the default [`Options`].
///
/// `Err` only for a document that is not a readable pact at all — everything the conversion cannot
/// carry across is a *finding*, not an error, because a partial conversion the author can see is
/// worth more than a refusal they cannot act on.
pub fn pact(source: &str, doc: &Value) -> Result<Upgraded, ContractError> {
  pact_with(source, doc, &Options::default())
}

/// Convert a v1–v4 pact document to a Janus contract, as `options` ask.
pub fn pact_with(source: &str, doc: &Value, options: &Options) -> Result<Upgraded, ContractError> {
  let pact = legacy_pact::read(source, doc)?;
  // A v3 message pact holds its interactions as `messages`, and a finding points into the array the
  // author wrote.
  let key = if doc.get("interactions").is_none() && doc.get("messages").is_some_and(Value::is_array) {
    "messages"
  } else {
    "interactions"
  };
  let mut conversion = Conversion::default();
  let pact_plugins = legacy_pact::pact_plugins(pact.as_ref());
  // Each interaction beside its position in the pact, so a finding points at the interaction the
  // author wrote, whatever was left out before it.
  let mut converting = Vec::new();
  let mut dropped = 0;
  let mut excluded = 0;
  for (index, interaction) in legacy_pact::interactions(pact.as_ref()).into_iter().enumerate() {
    // ADR 0051: a contract has no pending interactions. Asked to, the conversion leaves them out,
    // so a contract upgraded from a pact whose pending interactions are known to fail verifies as
    // the pact does; otherwise each converts without its flag, as `pending-dropped` says.
    if options.exclude_pending && interaction.pending() {
      excluded += 1;
      conversion.finding(Finding::new(
        "pending-excluded",
        "lossy",
        format!("/{key}/{index}"),
        format!(
          "'{}' is pending and was left out, as asked: the contract says nothing about it. Pending \
           is the broker's to decide for a contract, from the provider's results (ADR 0051)",
          called(&interaction)
        ),
      ));
      continue;
    }
    let settled = plugins::settle(&interaction, &options.bridges);
    let name = called(&settled);
    match settled {
      // One that needs a pact plugin is converted when its bridges can verify all of it, decided as a
      // run decides it (ADR 0115 decision 7). Otherwise its body or rules are the plugin's, and a
      // contract converted without it would assert less than the pact does (staged plan S1.8).
      PactInteraction::NeedsPlugins(needs) => {
        match plugins::bridged(&needs, &options.bridges, &pact_plugins) {
          Ok(bridged) => converting.push((index, Converting::Bridged(Box::new(needs), bridged))),
          Err(refused) => {
            dropped += 1;
            conversion.finding(Finding::new(
              "interaction-dropped",
              "lossy",
              format!("/{key}"),
              format!(
                "'{name}' needs the pact plugin(s) {} and was not converted: {}",
                plugins::named(&needs.plugins),
                refused.message()
              ),
            ));
          }
        }
      }
      // HTTP and messages alike (ADR 0067), in the pact's order, so a duplicate description is
      // found against what came before it.
      convertible => converting.push((index, Converting::Plain(convertible))),
    }
  }

  // Every interaction the pact declared: one that is neither HTTP nor a message is not converted,
  // and vanishing silently is exactly the outcome §8.1's honesty rule forbids.
  let declared = pact.interactions().len();
  let unknown = declared - excluded - converting.len() - dropped;
  if unknown > 0 {
    conversion.finding(Finding::new(
      "interaction-dropped",
      "lossy",
      format!("/{key}"),
      format!(
        "{unknown} of {declared} interactions are neither HTTP request/response nor messages and \
         were not converted"
      ),
    ));
  }

  let mut plugin_configurations = BTreeMap::new();
  let mut interactions = Vec::with_capacity(converting.len());
  let mut seen: Vec<(String, Option<Vec<State>>)> = Vec::new();
  let mut problems = Vec::new();
  for (index, interaction) in &converting {
    let at = format!("/{key}/{index}");
    let (needs, converted) = match interaction {
      Converting::Plain(interaction) => (None, conversion.plain(&at, interaction, &mut seen)),
      Converting::Bridged(needs, Bridged::Interaction(interaction)) => {
        conversion.plugins = Some(PluginContext {
          needs: (**needs).clone(),
          bridges: options.bridges.clone(),
          pact_plugins: pact_plugins.clone(),
          part: None,
        });
        let converted = conversion.plain(&at, interaction, &mut seen);
        conversion.plugins = None;
        (Some(needs), converted)
      }
      Converting::Bridged(needs, Bridged::Transport(transport)) => (
        Some(needs),
        conversion
          .plugin_transport(&at, needs, transport, &mut seen)
          .map(Some),
      ),
    };
    let converted = match converted {
      Ok(Some(converted)) => Ok(converted),
      Ok(None) => continue,
      Err(problems) => Err(problems),
    };
    match converted {
      Ok(mut converted) => {
        if let Some(needs) = needs {
          record_plugins(&mut converted, needs, &pact_plugins, &mut plugin_configurations);
        }
        let kind = converted.transport.as_ref().map(|t| t.kind.clone());
        let members = options.redaction.recorded(kind.as_deref());
        for path in recorded::redact(&mut converted, &members) {
          conversion.finding(Finding::new(
            "value-redacted",
            "note",
            at.clone(),
            format!(
              "'{path}' carries a credential, so the contract records '{}' in its place, and a \
               verifier sends that unless a request filter or the provider's headers replace it. The \
               pact is unchanged (ADR 0074)",
              crate::redaction::PLACEHOLDER
            ),
          ));
        }
        interactions.push((at, converted))
      }
      Err(mut found) => problems.append(&mut found),
    }
  }
  // Only reachable if this module emitted a shape the engine's own reader refuses — a bug here,
  // never something the pact did. Reported as an error rather than smuggled out as a finding: a
  // contract that cannot be read back is worse than a conversion that admits it failed.
  if !problems.is_empty() {
    return Err(ContractError::Invalid { problems });
  }
  // Identity order, as every contract is written (contract-file spec §2.4, ADR 0065). A finding's `path`
  // is into the pact and does not move; its `target` is into the contract, and was written before the
  // interaction had its place there.
  interactions.sort_by(|(_, a), (_, b)| contract::merge::compare(a, b));
  retarget(&mut conversion.findings, &interactions);
  let interactions = interactions
    .into_iter()
    .map(|(_, interaction)| interaction)
    .collect();

  Ok(Upgraded {
    contract: Contract {
      format: contract::FORMAT.to_string(),
      schema: None,
      consumer: Party {
        name: pact.consumer().name,
      },
      provider: Party {
        name: pact.provider().name,
      },
      interactions,
      plugin_configurations: (!plugin_configurations.is_empty()).then_some(plugin_configurations),
      content_schemas: None,
      metadata: None,
    },
    findings: conversion.findings,
  })
}

/// What an HTTP interaction with no description is described as: the request it makes.
fn a_request(interaction: &LegacyInteraction) -> String {
  format!("{} {}", interaction.request.method, interaction.request.path)
}

/// What a message with no description is described as: the transport it names, when it names one.
fn a_message(transport: Option<&str>) -> String {
  match transport {
    Some(transport) => format!("a {transport} message"),
    None => "a message".to_string(),
  }
}

/// How a finding names an interaction: by its description, or, when it has none, by what it is.
fn called(interaction: &PactInteraction) -> String {
  match interaction {
    named if !named.description().is_empty() => named.description().to_string(),
    PactInteraction::Http(http) => a_request(http),
    PactInteraction::Message(message) => a_message(message.transport.as_deref()),
    PactInteraction::NeedsPlugins(needs) => match (&needs.transport, &needs.inner) {
      (None, Some(inner)) => called(inner),
      (transport, _) => a_message(transport.as_deref()),
    },
  }
}

/// Points each finding's `target` at its interaction's place in the contract (staged plan S1.44). A target
/// is written under the pointer its interaction has in the pact, which `converted` gives beside each
/// interaction in the contract's order: another index when the pact's order is not identity order or an
/// interaction was left out, and another member for a v3 pact's `messages`.
fn retarget(findings: &mut [Finding], converted: &[(String, Interaction)]) {
  for target in findings.iter_mut().filter_map(|finding| finding.target.as_mut()) {
    let place = converted.iter().enumerate().find_map(|(index, (at, _))| {
      let rest = target.strip_prefix(at.as_str())?;
      (rest.is_empty() || rest.starts_with('/')).then(|| format!("/interactions/{index}{rest}"))
    });
    if let Some(place) = place {
      *target = place;
    }
  }
}

/// A v1–v4 interaction's provider states as a recorded variant's resolved states.
fn resolved_states(provider_states: &[ProviderState]) -> Option<Vec<ResolvedState>> {
  if provider_states.is_empty() {
    return None;
  }
  Some(
    provider_states
      .iter()
      .map(|state| ResolvedState {
        name: state.name.clone(),
        params: (!state.params.is_empty())
          .then(|| state.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
      })
      .collect(),
  )
}

/// The kind a message is routed by when its pact names no transport (ADR 0046 decision 5).
const MESSAGE_TRANSPORT_KIND: &str = "message";

/// One of a pact's interactions, as it is converted.
enum Converting {
  Plain(PactInteraction),
  /// One that needs plugins, and how their bridges verify it.
  Bridged(Box<PluginInteraction>, Bridged),
}

/// Name an interaction's plugins on it and require each one's bridge (ADR 0115 decisions 2 and 3).
fn record_plugins(
  interaction: &mut Interaction,
  needs: &PluginInteraction,
  pact_plugins: &[PactPlugin],
  configurations: &mut BTreeMap<String, Value>,
) {
  let needed: Vec<PactPlugin> = pact_plugins
    .iter()
    .filter(|plugin| needs.plugins.contains(&plugin.name))
    .cloned()
    .collect();
  let requires = interaction.requires.get_or_insert_with(Vec::new);
  for plugin in &needs.plugins {
    requires.push(Requirement {
      component: format!("matcher/{}", plugins::component_name(plugin)),
      min_version: None,
    });
  }
  recorded::record(interaction, &needed, configurations);
}

impl PluginContext {
  fn body(
    &self,
    body: &OptionalBody,
    content_type: &str,
    rules: &MatchingRules,
  ) -> Option<super::compile::PluginBody> {
    plugins::recorded_body(
      &self.needs,
      &self.bridges,
      &self.pact_plugins,
      body,
      content_type,
      rules,
      self.part,
    )
  }
}

/// The plugins an interaction being converted needs, which its bodies and rules are read through.
struct PluginContext {
  needs: PluginInteraction,
  bridges: Bridges,
  pact_plugins: Vec<PactPlugin>,
  /// The part being converted, as a plugin keeps its configuration by part: `request` or `response`, and
  /// `None` for an asynchronous message.
  part: Option<&'static str>,
}

#[derive(Default)]
struct Conversion {
  findings: Vec<Finding>,
  /// Set while an interaction that needs plugins is converted.
  plugins: Option<PluginContext>,
}

impl Conversion {
  fn finding(&mut self, finding: Finding) {
    self.findings.push(finding);
  }

  /// Which part the bodies converted next are in, for an interaction that needs plugins.
  fn in_part(&mut self, part: Option<&'static str>) {
    if let Some(context) = &mut self.plugins {
      context.part = part;
    }
  }

  /// An HTTP interaction or a message; `None` for anything else.
  fn plain(
    &mut self,
    at: &str,
    interaction: &PactInteraction,
    seen: &mut Vec<(String, Option<Vec<State>>)>,
  ) -> Result<Option<Interaction>, Vec<Problem>> {
    match interaction {
      PactInteraction::Http(http) => self.interaction(at, http, seen).map(Some),
      PactInteraction::Message(message) => self.message(at, message, seen).map(Some),
      PactInteraction::NeedsPlugins(_) => Ok(None),
    }
  }

  /// An interaction over a plugin's transport, recorded as the exchange its bridge drives (ADR 0115
  /// decision 5): what the bridge is sent, as the variant's request, and the verdict's operator. The
  /// request has no shape, since nothing matches it: it is replayed as recorded.
  fn plugin_transport(
    &mut self,
    at: &str,
    needs: &PluginInteraction,
    transport: &PluginTransport,
    seen: &mut Vec<(String, Option<Vec<State>>)>,
  ) -> Result<Interaction, Vec<Problem>> {
    let states = self.states(&needs.provider_states, at);
    let kind = Some(transport.kind.as_str());
    let description = self.identity(&needs.description, || a_message(kind), &states, at, seen);
    if needs.pending {
      self.pending(at);
    }
    let parts = BTreeMap::from([(
      plugins::TRANSPORT_RESPONSE.to_string(),
      ShapePart::from([(
        plugins::TRANSPORT_VERDICT.to_string(),
        json!({ "shape": transport.action, "example": { "ok": true } }),
      )]),
    )]);
    let selection = self.selection(&description, &states, &parts, &ContentTypes::new(), at)?;
    Ok(Interaction {
      description,
      transport: Some(Transport {
        kind: transport.kind.clone(),
        mode: Some("passive".to_string()),
      }),
      states,
      parts,
      content_types: None,
      content_schemas: None,
      requires: None,
      plugins: None,
      redacted: None,
      policy: None,
      selection: RecordedSelection {
        variants: vec![RecordedVariant {
          id: "base".to_string(),
          origin: variant::Origin::Base,
          assignment: Vec::new(),
          states: resolved_states(&needs.provider_states),
          parts: transport.request(),
        }],
        report: selection,
      },
    })
  }

  fn interaction(
    &mut self,
    at: &str,
    interaction: &LegacyInteraction,
    seen: &mut Vec<(String, Option<Vec<State>>)>,
  ) -> Result<Interaction, Vec<Problem>> {
    let at = at.to_string();
    let states = self.states(&interaction.provider_states, &at);
    let description = self.identity(
      &interaction.description,
      || a_request(interaction),
      &states,
      &at,
      seen,
    );
    if interaction.pending {
      self.pending(&at);
    }

    let mut declarations = Declarations::default();
    let mut parts: BTreeMap<String, ShapePart> = BTreeMap::new();
    self.in_part(Some("request"));
    let request = self.resolved_request(&interaction.request);
    parts.insert(
      "request".to_string(),
      self.request_shapes(&request, &at, &mut declarations),
    );
    self.in_part(Some("response"));
    parts.insert(
      "response".to_string(),
      self.response_shapes(&interaction.response, &at, &mut declarations),
    );

    let mut values = legacy_pact::request_parts(&interaction.request);
    values.extend(legacy_pact::response_parts(&interaction.response));
    declarations.record_evidence(&mut values);
    let Declarations {
      content_types,
      requires,
      ..
    } = declarations;

    let selection = self.selection(&description, &states, &parts, &content_types, &at)?;

    Ok(Interaction {
      description,
      transport: Some(Transport {
        kind: "http".to_string(),
        mode: Some("passive".to_string()),
      }),
      states,
      parts,
      // A body a built-in component reads (text, form, XML, multipart) declares its type, so it is
      // decoded as the pact's verification decodes it, whatever the reply labels it (§5.5). JSON and
      // bytes are what an undeclared slot already means (staged plan S1.25).
      content_types: (!content_types.is_empty()).then_some(content_types),
      content_schemas: None,
      requires: (!requires.is_empty()).then_some(requires),
      plugins: None,
      redacted: None,
      policy: None,
      selection: RecordedSelection {
        variants: vec![RecordedVariant {
          id: "base".to_string(),
          origin: variant::Origin::Base,
          assignment: Vec::new(),
          states: resolved_states(&interaction.provider_states),
          parts: values,
        }],
        report: selection,
      },
    })
  }

  /// A v1–v4 message (ADR 0067): an emissive interaction whose `message` part is the message the
  /// provider produces, and, for a synchronous message, whose `request` part is the one the consumer
  /// sends. Each is converted as a response is, slot by slot: the metadata member by member, the
  /// contents as a body of their type.
  fn message(
    &mut self,
    at: &str,
    message: &MessageInteraction,
    seen: &mut Vec<(String, Option<Vec<State>>)>,
  ) -> Result<Interaction, Vec<Problem>> {
    let states = self.states(&message.provider_states, at);
    let kind = message.transport.as_deref();
    let description = self.identity(&message.description, || a_message(kind), &states, at, seen);
    if message.pending {
      self.pending(at);
    }

    let mut declarations = Declarations::default();
    let mut parts: BTreeMap<String, ShapePart> = BTreeMap::new();
    let mut values = Parts::new();
    if let Some(sent) = &message.sent {
      self.in_part(Some("request"));
      let source = format!("{at}/request");
      parts.insert(
        "request".to_string(),
        self.message_shapes(sent, &source, at, "request", false, &mut declarations),
      );
      values.insert("request".to_string(), legacy_pact::message_parts(sent));
    }
    self.in_part(message.synchronous.then_some("response"));
    // A synchronous message's answer is its first response: today's verifier compares that one.
    let source = if message.synchronous {
      format!("{at}/response/0")
    } else {
      at.to_string()
    };
    if message.responses > 1 {
      self.finding(Finding::new(
        "responses-dropped",
        "lossy",
        format!("{at}/response"),
        format!(
          "the synchronous message expects {} responses, and a contract records one, the first; \
           today's verifier compares the first and fails the interaction for expecting more, so the \
           contract can verify where the pact cannot (ADR 0067)",
          message.responses
        ),
      ));
    }
    let expected = match &message.expected {
      Some(expected) => {
        values.insert(MESSAGE_PART.to_string(), legacy_pact::message_parts(expected));
        let unstated = message.copied_type.is_none();
        self.message_shapes(expected, &source, at, MESSAGE_PART, unstated, &mut declarations)
      }
      None => {
        values.insert(MESSAGE_PART.to_string(), Default::default());
        ShapePart::new()
      }
    };
    parts.insert(MESSAGE_PART.to_string(), expected);
    declarations.record_evidence(&mut values);
    let Declarations {
      content_types,
      requires,
      ..
    } = declarations;

    let selection = self.selection(&description, &states, &parts, &content_types, at)?;
    Ok(Interaction {
      description,
      transport: Some(Transport {
        kind: message
          .transport
          .clone()
          .unwrap_or_else(|| MESSAGE_TRANSPORT_KIND.to_string()),
        mode: Some("emissive".to_string()),
      }),
      states,
      parts,
      content_types: (!content_types.is_empty()).then_some(content_types),
      content_schemas: None,
      requires: (!requires.is_empty()).then_some(requires),
      plugins: None,
      redacted: None,
      policy: None,
      selection: RecordedSelection {
        variants: vec![RecordedVariant {
          id: "base".to_string(),
          origin: variant::Origin::Base,
          assignment: Vec::new(),
          states: resolved_states(&message.provider_states),
          parts: values,
        }],
        report: selection,
      },
    })
  }

  /// Contract-file spec §4.2: an interaction is identified by description *and* states, and two
  /// that collide would make the contract unreadable back. Disambiguated rather than dropped, and
  /// reported either way. A description is never empty, as a pact's may be: one that is becomes `made`,
  /// which says what the interaction is and nothing of where the pact has it, so the same interaction
  /// upgrades to the same description whatever is around it (staged plan S1.46).
  fn identity(
    &mut self,
    description: &str,
    made: impl FnOnce() -> String,
    states: &Option<Vec<State>>,
    at: &str,
    seen: &mut Vec<(String, Option<Vec<State>>)>,
  ) -> String {
    let mut description = description.to_string();
    if description.is_empty() {
      description = made();
      let place = format!("{at}/description");
      let place = Where {
        source: place.clone(),
        target: place,
      };
      self.finding(Finding::at(
        "description-made",
        "judgement",
        &place,
        format!(
          "the interaction has no description, which a contract's interaction must have, so it was \
           described as '{description}'. Whatever finds it by its description, a message producer or a \
           filter, needs this one; to choose another, describe it in the consumer's test"
        ),
      ));
    }
    let taken = |name: &str| seen.iter().any(|(d, s)| d == name && s == states);
    if taken(&description) {
      let index = at
        .rsplit('/')
        .next()
        .and_then(|i| i.parse::<usize>().ok())
        .unwrap_or(0);
      // Numbered by its place in the pact, or the next number no earlier interaction is described with.
      let disambiguated = (index + 1..)
        .map(|number| format!("{description} ({number})"))
        .find(|name| !taken(name))
        .expect("the interactions before it are finite");
      self.finding(Finding::new(
        "duplicate-description",
        "lossy",
        format!("{at}/description"),
        format!(
          "another interaction already has the description '{description}' and the same states; \
           this one was renamed to '{disambiguated}' so both survive"
        ),
      ));
      description = disambiguated;
    }
    seen.push((description.clone(), states.clone()));
    description
  }

  fn pending(&mut self, at: &str) {
    self.finding(Finding::new(
      "pending-dropped",
      "lossy",
      format!("{at}/pending"),
      "the interaction is pending, so v1–v4 report its failure without failing the run; a contract \
       has no pending interactions, so a failure of this one fails the run. Pending is the broker's \
       to decide for a contract, from the provider's results; to leave the interaction out instead, \
       ask the conversion to exclude pending interactions (ADR 0051)"
        .to_string(),
    ));
  }

  /// The interaction's states. v3's list carries parameters; v1/v2's bare string arrives here as a
  /// one-element list with none, because `as_v4_http` already normalised it.
  fn states(&mut self, provider_states: &[ProviderState], at: &str) -> Option<Vec<State>> {
    if provider_states.is_empty() {
      return None;
    }
    let mut typed = false;
    let states = provider_states
      .iter()
      .map(|state| {
        typed |= !state.params.is_empty();
        State {
          name: state.name.clone(),
          params: (!state.params.is_empty())
            .then(|| state.params.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
          // A `whenVariant` binding is something an author adds *after* upgrading, once the
          // consumer's suite has variants to bind to. Inventing one here would be a guess about
          // intent, not a conversion.
          variant_params: None,
        }
      })
      .collect();
    if typed {
      self.finding(Finding::new(
        "state-params-untyped",
        "note",
        format!("{at}/providerStates"),
        "state parameters were carried across as they stand — the contract format types them, the \
         pact did not, so check that each value has the type the provider expects"
          .to_string(),
      ));
    }
    Some(states)
  }

  /// The selection report a converted interaction carries (contract-file spec §8.3): computed from
  /// the shapes just produced under a `base-only` policy, never hand-built. The invariant that
  /// holds for every conversion is `selected: 1`; `space.size` is whatever the shapes actually
  /// say, and a converted `min` on an array makes it larger than one. A contract that is honestly
  /// under-covered says so in its own report.
  fn selection(
    &mut self,
    description: &str,
    states: &Option<Vec<State>>,
    parts: &BTreeMap<String, ShapePart>,
    content_types: &ContentTypes,
    at: &str,
  ) -> Result<BTreeMap<String, Value>, Vec<Problem>> {
    let mut document = json!({ "description": description, "parts": parts });
    if let Some(states) = states {
      document["states"] = json!(states);
    }
    if !content_types.is_empty() {
      document["content-types"] = json!(content_types);
    }
    // Parsing the converted shapes back is the conversion's own proof that it produced a
    // readable document — and it is where the variant space comes from, so the check is free.
    let space = match crate::interaction_spec::parse(&document) {
      Ok(spec) => plan::variant_space(&spec),
      Err(err) => {
        return Err(
          err
            .problems
            .into_iter()
            .map(|problem| Problem {
              pointer: format!("{at}{}", problem.pointer),
              message: problem.message,
            })
            .collect(),
        );
      }
    };
    let policy = SamplingPolicy {
      strategy: "base-only".to_string(),
      boundaries: false,
      ..SamplingPolicy::default()
    };
    let report = match variant::select(&space, &policy) {
      Ok(selected) => selected.report.to_json(),
      // `base-only` has no budget to exceed and no policy to be invalid, so this is unreachable;
      // an empty report is still a readable contract rather than a panic if it ever is not.
      Err(_) => Value::Object(Map::new()),
    };
    Ok(match report {
      Value::Object(map) => map.into_iter().collect(),
      _ => BTreeMap::new(),
    })
  }

  // -------------------------------------------------------------------------------------------
  // Slots
  // -------------------------------------------------------------------------------------------

  /// `request` with the field-level rules its plugins provide resolved to their bridges' actions, as
  /// [`plugins::bridged`] has already resolved a response's.
  fn resolved_request(&self, request: &HttpRequest) -> HttpRequest {
    let mut request = request.clone();
    if let Some(context) = &self.plugins {
      let content_type = legacy_pact::part_content_type(&request).to_string();
      let rules = request.matching_rules.clone();
      let compared = context.body(&request.body, &content_type, &rules).is_some();
      plugins::resolve_request_rules(
        &context.needs,
        &context.bridges,
        &mut request.matching_rules,
        compared,
      );
    }
    request
  }

  fn request_shapes(&mut self, request: &HttpRequest, at: &str, decl: &mut Declarations) -> ShapePart {
    let rules = &request.matching_rules;
    let mut part = ShapePart::new();
    part.insert(
      "method".to_string(),
      self.scalar_slot(
        rules,
        "method",
        &Value::String(request.method.clone()),
        &Where::slot(at, "request", "method"),
      ),
    );
    part.insert(
      "path".to_string(),
      self.scalar_slot(
        rules,
        "path",
        &Value::String(request.path.clone()),
        &Where::slot(at, "request", "path"),
      ),
    );
    // v1–v4 request queries are closed — every actual parameter must be one the pact named (spec
    // test case `query/unexpected param`) — and that holds for a request with no query, which
    // admits none. A shape can forbid a member it names but never the ones it does not (ADR 0007),
    // so every converted request admits more than its pact did, and says so.
    let query_where = Where::slot(at, "request", "query");
    self.finding(match request.query.as_ref().filter(|query| !query.is_empty()) {
      Some(_) => Finding::at(
        "request-query-opened",
        "lossy",
        &query_where,
        "v1–v4 request queries reject parameters the pact did not name; shapes are must-ignore \
         by design (ADR 0007), so the converted contract admits extra parameters. Add `forbidden` \
         members if any of them must stay out"
          .to_string(),
      ),
      None => Finding::new(
        "request-query-opened",
        "lossy",
        format!("{at}/request"),
        "v1–v4 treat a request with no query as one that sends none; shapes are must-ignore by \
         design (ADR 0007), so the converted contract admits a request with any query parameters \
         at all. Add a `query` with `forbidden` members if any of them must stay out"
          .to_string(),
      ),
    });
    if let Some(query) = &request.query
      && !query.is_empty()
    {
      let query: BTreeMap<String, Vec<String>> = query
        .iter()
        .map(|(name, values)| {
          (
            name.clone(),
            values.iter().map(|v| v.clone().unwrap_or_default()).collect(),
          )
        })
        .collect();
      let category = rules_for(rules, "query");
      part.insert(
        "query".to_string(),
        self.multi_map_slot(category.as_ref(), &query, false, &query_where, None),
      );
    }
    let body = self.headers_and_body(
      &mut part,
      request,
      request.headers.as_ref(),
      rules,
      "request",
      at,
      decl,
    );
    self.place_generators(
      &mut part,
      request,
      &request.generators,
      body,
      "request",
      &format!("{at}/request"),
      decl,
    );
    part
  }

  fn response_shapes(&mut self, response: &HttpResponse, at: &str, decl: &mut Declarations) -> ShapePart {
    let rules = &response.matching_rules;
    let mut part = ShapePart::new();
    part.insert("status".to_string(), self.status_slot(response, at, decl));
    let body = self.headers_and_body(
      &mut part,
      response,
      response.headers.as_ref(),
      rules,
      "response",
      at,
      decl,
    );
    self.place_generators(
      &mut part,
      response,
      &response.generators,
      body,
      "response",
      &format!("{at}/response"),
      decl,
    );
    part
  }

  /// A message's slots (ADR 0067 decision 3), from the message object at `source` in the pact:
  /// `metadata`, member by member, and `body`, its contents converted as an HTTP body of their type
  /// is. Today's check that the produced message's type agrees with the pact's is on the metadata's
  /// `contentType`: written there by the pact, or added as a pattern a message with none passes. With
  /// `unstated`, so does one whose type is empty, as a reply with no `Content-Type` gives it, which
  /// today's verifier holds to its contents alone when it copied no type there (ADR 0138).
  fn message_shapes(
    &mut self,
    message: &MessageContents,
    source: &str,
    at: &str,
    part_name: &str,
    unstated: bool,
    decl: &mut Declarations,
  ) -> ShapePart {
    let mut part = ShapePart::new();
    // The contents as the body of an HTTP part, which is what the body conversion reads: their own
    // type, else the metadata's `contentType` as a header, as `pact_models` reads a message's type.
    let as_part = HttpResponse {
      status: 200,
      headers: message.metadata.get("contentType").map(|content_type| {
        let text = match content_type {
          Value::String(text) => text.clone(),
          other => other.to_string(),
        };
        std::collections::HashMap::from([("Content-Type".to_string(), vec![text])])
      }),
      body: message.contents.clone(),
      matching_rules: message.matching_rules.clone(),
      generators: message.generators.clone(),
    };
    let target = format!("{at}/parts/{part_name}");
    let body_at = Where {
      source: format!("{source}/contents"),
      target: format!("{target}/body"),
    };
    // A message is never matched as a request is, so its body is open as a response's (`message`
    // is not `request` to the body conversion).
    let body = self.body_slot(&as_part, &message.matching_rules, MESSAGE_PART, &body_at);
    let metadata_at = Where {
      source: format!("{source}/metadata"),
      target: format!("{target}/metadata"),
    };
    let mut metadata = self.metadata_slot(message, &metadata_at, decl);
    if let Some(body) = &body
      && let Some(checked) = &body.checked_type
      && !message
        .metadata
        .keys()
        .any(|key| key.eq_ignore_ascii_case("contenttype") || key.eq_ignore_ascii_case("content-type"))
      && let Some(pattern) = media_type_pattern(checked)
    {
      let member = metadata_at.push("", "/members/contentType");
      self.finding(Finding::at(
        "body-type-on-metadata",
        "judgement",
        &member,
        format!(
          "the message's metadata names no contentType, and v1–v4 check that the produced \
           message's type agrees with '{checked}' before they compare its contents; the contract \
           checks the metadata's contentType with a pattern that admits what that check admits, \
           except a type that is not one or has a wildcard, which v1–v4 also admit (ADR 0067). {}",
          if unstated {
            unlabelled_reply(body.unlabelled)
          } else {
            "v1–v4 also compare the type with the one the message states in its metadata, and fail one \
             that states none or spells it otherwise; the contract reads a message that states none by \
             its contents, and admits the other spellings (ADR 0138)"
          }
        ),
      ));
      if !unstated
        && best_rule(
          rules_for(&message.matching_rules, "metadata").as_ref(),
          &["$".to_string(), "contentType".to_string()],
          false,
        )
        .is_some()
      {
        self.finding(Finding::at(
          "rule-unmapped",
          "lossy",
          &member,
          "v1–v4 compare the type the message's contents name by the metadata rule on contentType, though \
           the metadata names none; the contract holds the type to the pattern instead, and the rule was \
           dropped"
            .to_string(),
        ));
      }
      let slot = metadata.get_or_insert_with(|| json!({ "shape": "object", "members": {} }));
      let pattern = if unstated && body.unlabelled {
        format!("^$|{pattern}")
      } else {
        pattern
      };
      let member = json!({ "shape": "regex", "pattern": pattern, "example": checked });
      slot["members"]["contentType"] = if body.unlabelled {
        json!({ "shape": "optional", "of": member })
      } else {
        member
      };
    }
    if let Some(metadata) = metadata {
      part.insert("metadata".to_string(), metadata);
    }
    let kind = body.map(|body| {
      decl.body(part_name, &body);
      part.insert("body".to_string(), body.shape);
      body.kind
    });
    self.place_generators(
      &mut part,
      &as_part,
      &message.generators,
      kind,
      part_name,
      source,
      decl,
    );
    part
  }

  /// A message's metadata, one member per key the pact names, each by its rule, else as `equality`,
  /// as today's verifier compares them key by key. A `contentType` with no rule is compared by
  /// v1–v4 as a MIME type, as a header value is, which `equality` narrows (ADR 0067 decision 3).
  fn metadata_slot(
    &mut self,
    message: &MessageContents,
    at: &Where,
    decl: &mut Declarations,
  ) -> Option<Value> {
    if message.metadata.is_empty() {
      return None;
    }
    let category = rules_for(&message.matching_rules, "metadata");
    let keys: BTreeMap<&String, &Value> = message.metadata.iter().collect();
    let mut members = Map::new();
    let mut media_type = false;
    for (key, example) in keys {
      let escaped = escape_pointer(key);
      let member = at.push(&format!("/{escaped}"), &format!("/members/{escaped}"));
      let fragments = vec!["$".to_string(), key.clone()];
      let list = best_rule(category.as_ref(), &fragments, false);
      // A `contentType` with no rule is a media type, as v1–v4 compare it (ADR 0071).
      if list.is_none()
        && (key.eq_ignore_ascii_case("contenttype") || key.eq_ignore_ascii_case("content-type"))
        && let Value::String(text) = example
      {
        media_type = true;
        members.insert(key.clone(), media_type_shape(text));
        continue;
      }
      let list = list.map(|(list, _)| list);
      self.narrowed_to_text(list.as_ref(), example, &member);
      let shape = self.shape_for(list, example, &member, Text::No);
      members.insert(key.clone(), shape);
    }
    if media_type {
      self.media_type_written(at, decl, "Content-Type");
    }
    Some(json!({ "shape": "object", "members": members }))
  }

  /// A part's `headers` and `body` slots, which are converted together: a pact that names no
  /// `Content-Type` header still checks the reply's type before its body (`legacy:body-type`, ADR
  /// 0036 decision 4), and the contract checks it on the header ([`body_type_header`]).
  #[allow(clippy::too_many_arguments)]
  fn headers_and_body(
    &mut self,
    part: &mut ShapePart,
    http: &dyn HttpPart,
    headers: Option<&std::collections::HashMap<String, Vec<String>>>,
    rules: &MatchingRules,
    part_name: &str,
    at: &str,
    decl: &mut Declarations,
  ) -> Option<BodyKindShaped> {
    let headers_at = Where::slot(at, part_name, "headers");
    let named = headers.is_some_and(|headers| {
      headers
        .keys()
        .any(|name| name.eq_ignore_ascii_case("content-type"))
    });
    let mut slot = headers
      .filter(|headers| !headers.is_empty())
      .map(|headers| self.headers_slot(rules, headers, &headers_at, decl));
    let body = self.body_slot(http, rules, part_name, &Where::slot(at, part_name, "body"));
    if let Some(body) = &body
      && !named
      && let Some(checked) = &body.checked_type
      && let Some(header) = self.body_type_header(checked, body.unlabelled, &headers_at)
    {
      let slot = slot.get_or_insert_with(|| json!({ "shape": "object", "members": {} }));
      slot["members"]["content-type"] = header;
    }
    if let Some(slot) = slot {
      part.insert("headers".to_string(), slot);
    }
    let body = body?;
    decl.body(part_name, &body);
    part.insert("body".to_string(), body.shape);
    Some(body.kind)
  }

  /// A `Content-Type` became `http:media-type` (ADR 0071): the interaction requires the HTTP
  /// component, which a verifier reports by name if it is not loaded, and the finding says so.
  fn media_type_written(&mut self, at: &Where, decl: &mut Declarations, header: &str) {
    decl.require("http");
    self.finding(Finding::at(
      "rule-narrowed",
      "note",
      at,
      format!(
        "the {header} with no matching rule became the component operator 'http:media-type', \
         which compares it as a media type, as v1–v4 do; the interaction now requires the 'http' \
         component, which a verifier reports by name if it is not loaded"
      ),
    ));
  }

  /// `status`, with the one component operator contract-file spec §8.2's table names: a v4
  /// `statusCode` matcher becomes `http:status-class`, which the kernel does not understand and
  /// must not pretend to (shape spec §3.5). The built-in HTTP component runs it (ADR 0057). The
  /// interaction records the requirement, so a verifier without that component says
  /// `component-unavailable` naming it rather than quietly matching less.
  fn status_slot(&mut self, response: &HttpResponse, at: &str, decl: &mut Declarations) -> Value {
    let at = Where::slot(at, "response", "status");
    let example = Value::from(response.status);
    let category = rules_for(&response.matching_rules, "status");
    let Some((list, _)) = best_rule(category.as_ref(), &["$".to_string()], false) else {
      self.frozen(&at, 1);
      return json!({ "shape": "equality", "example": example });
    };
    if let Some(MatchingRule::StatusCode(status)) = list.rules.first() {
      decl.require("http");
      self.finding(Finding::at(
        "rule-narrowed",
        "note",
        &at,
        "the status-class matcher became the component operator 'http:status-class'; the \
         interaction now requires the 'http' component, which a verifier reports by name if it is \
         not loaded"
          .to_string(),
      ));
      let mut shape = json!({ "shape": STATUS_CLASS });
      if let (Some(shape), Value::Object(config)) = (shape.as_object_mut(), status_class(status)) {
        shape.extend(config);
      }
      shape["example"] = example;
      return shape;
    }
    self.shape_for(Some(list), &example, &at, Text::No)
  }

  /// `method` and `path`: one value each, which is text when the pact's is (`legacy:parses-as`).
  fn scalar_slot(&mut self, rules: &MatchingRules, category: &str, example: &Value, at: &Where) -> Value {
    let category = rules_for(rules, category);
    let list = best_rule(category.as_ref(), &["$".to_string()], false);
    self.shape_for(list.map(|(list, _)| list), example, at, Text::of(example))
  }

  /// Headers, in the document form a transport actually produces: `{name: [line, …]}` — so an
  /// `object` whose members describe each header's field lines, never a flat string map
  /// (component-interfaces spec §4). Each header is written as v1–v4 compare it (ADR 0082):
  ///
  /// - with a rule on the header, the rule applies to each value, so the member is an `each-like` of
  ///   the rule's shape, at least one value;
  /// - with rules on its values one by one, each value is its own entry, as for a query parameter;
  /// - a `Content-Type` with no rule is a media type (ADR 0071), and so is an `Accept` of one media
  ///   type (ADR 0083): v1–v4 read those two headers' parameters as a set;
  /// - another header with no rule that v1–v4 compare as a list, because `pact_models` read several
  ///   values or a value has a comma, is `http:list` of its elements;
  /// - any other is its value, exactly, as v1–v4 compare it, a parameter as any other text.
  ///
  /// An `Accept` with several elements is where the conversion is least exact, and it says so: v1–v4
  /// compare each element as a media type, extra parameters allowed, and `http:list` compares each
  /// exactly.
  fn headers_slot(
    &mut self,
    rules: &MatchingRules,
    headers: &std::collections::HashMap<String, Vec<String>>,
    at: &Where,
    decl: &mut Declarations,
  ) -> Value {
    let headers: BTreeMap<String, Vec<String>> = headers
      .iter()
      .map(|(name, values)| (name.to_ascii_lowercase(), values.clone()))
      .collect();
    let category = rules_for(rules, "header");
    let mut members = Map::new();
    let mut media_type = false;
    let mut accept_media_type = false;
    let mut list = false;
    let mut accept_list = false;
    for (name, values) in &headers {
      let escaped = escape_pointer(name);
      let member = at.push(&format!("/{escaped}"), &format!("/members/{escaped}"));
      let whole = best_rule(category.as_ref(), &["$".to_string(), name.clone()], true);
      let by_value = (0..values.len()).any(|index| {
        best_rule(
          category.as_ref(),
          &["$".to_string(), name.clone(), index.to_string()],
          true,
        )
        .is_some()
      });
      let shape = if let Some((rule, _)) = whole {
        let example = Value::String(values.first().cloned().unwrap_or_default());
        let item = member.push("/0", "/items");
        let items = self.shape_for(Some(rule), &example, &item, Text::Yes);
        json!({ "shape": "each-like", "items": items, "min": 1 })
      } else if by_value || name == "content-type" {
        let one = BTreeMap::from([(name.clone(), values.clone())]);
        let slot = self.multi_map_slot(category.as_ref(), &one, true, at, Some(&mut media_type));
        slot["members"][name.as_str()].clone()
      } else if name == "accept"
        && let [value] = values.as_slice()
        && is_media_type(value)
      {
        accept_media_type = true;
        json!({ "shape": "array", "entries": [media_type_shape(value)] })
      } else if values.len() > 1 || values.iter().any(|value| value.contains(',')) {
        list = true;
        accept_list |= name == "accept";
        let joined = values.join(", ");
        json!({ "shape": LIST, "elements": list_elements(values), "example": [joined] })
      } else {
        let one = BTreeMap::from([(name.clone(), values.clone())]);
        let slot = self.multi_map_slot(category.as_ref(), &one, true, at, None);
        slot["members"][name.as_str()].clone()
      };
      members.insert(name.clone(), shape);
    }
    if media_type {
      self.media_type_written(at, decl, "Content-Type");
    }
    if accept_media_type {
      self.media_type_written(at, decl, "Accept header");
    }
    if list {
      decl.require("http");
      self.finding(Finding::at(
        "rule-narrowed",
        "note",
        at,
        "a header with no matching rule that v1–v4 compare as a list became the component operator \
         'http:list', which compares its elements however the header frames them, as v1–v4 do; the \
         interaction now requires the 'http' component, which a verifier reports by name if it is \
         not loaded"
          .to_string(),
      ));
    }
    if accept_list {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        at,
        "an Accept header with several elements and no matching rule became 'http:list', which \
         compares each element exactly; v1–v4 compared each as a media type, its parameters as a \
         set, extra ones allowed"
          .to_string(),
      ));
    }
    json!({ "shape": "object", "members": members })
  }

  /// A `{name: [value, …]}` slot — headers, query parameters and a form body have the same document
  /// shape and the same per-value rule lookup, differing only in whether names are compared
  /// case-insensitively. Every value is text.
  fn multi_map_slot(
    &mut self,
    category: Option<&MatchingRuleCategory>,
    entries: &BTreeMap<String, Vec<String>>,
    case_insensitive: bool,
    at: &Where,
    media_types: Option<&mut bool>,
  ) -> Value {
    let mut media_types = media_types;
    let mut members = Map::new();
    for (name, values) in entries {
      let escaped = escape_pointer(name);
      let member = at.push(&format!("/{escaped}"), &format!("/members/{escaped}"));
      let mut shapes = Vec::with_capacity(values.len());
      for (index, value) in values.iter().enumerate() {
        let fragments = vec!["$".to_string(), name.clone(), index.to_string()];
        let list = best_rule(category, &fragments, case_insensitive);
        let example = Value::String(value.clone());
        let entry = member.push(&format!("/{index}"), &format!("/entries/{index}"));
        // A `Content-Type` with no rule is a media type, as v1–v4 compare it (ADR 0071).
        if list.is_none()
          && name.eq_ignore_ascii_case("content-type")
          && let Some(written) = media_types.as_deref_mut()
        {
          *written = true;
          shapes.push(media_type_shape(value));
          continue;
        }
        shapes.push(self.shape_for(list.map(|(list, _)| list), &example, &entry, Text::Yes));
      }
      members.insert(name.clone(), json!({ "shape": "array", "entries": shapes }));
    }
    json!({ "shape": "object", "members": members })
  }

  /// The check a v1–v4 pact makes on the reply's type when it names no `Content-Type` header
  /// (`legacy:body-type`, ADR 0036 decision 4), as a shape on the reply's `content-type` header: a
  /// pattern that admits what the check admits ([`media_type_pattern`]). The check holds a reply with no
  /// type to the one its octets are detected as, which a header's shape cannot read, so the header is
  /// `optional` when the pact's own body passes `unlabelled`, and has to be there when it does not
  /// (staged plan S1.42). A label that has a wildcard, or is not a type, may also pass the check and
  /// not the pattern. Both are the judgement this reports.
  fn body_type_header(&mut self, checked: &str, unlabelled: bool, headers_at: &Where) -> Option<Value> {
    let pattern = media_type_pattern(checked)?;
    let at = headers_at.push("", "/members/content-type");
    self.finding(Finding::at(
      "body-type-on-header",
      "judgement",
      &at,
      format!(
        "the pact names no Content-Type header, and v1–v4 check that the body's type agrees with \
         '{checked}' before they compare it; the contract checks the content-type header with a \
         pattern that admits what that check admits, except a type that is not one or has a \
         wildcard, which v1–v4 may also admit. {}",
        unlabelled_reply(unlabelled)
      ),
    ));
    let header = json!({ "shape": "array", "entries": [
      { "shape": "regex", "pattern": pattern, "example": checked }
    ] });
    Some(if unlabelled {
      json!({ "shape": "optional", "of": header })
    } else {
      header
    })
  }

  /// The body, read as the pact's verification reads it ([`legacy_pact::legacy_body`]: by its
  /// content type, ADR 0036 decision 3), and shaped as the legacy compiler compares it, kind by kind
  /// (staged plan S1.25): JSON walked the way design 3.5 walks it, text and bytes one value at `$`,
  /// a form as names of values, XML element by element, multipart part by part.
  fn body_slot(
    &mut self,
    http: &dyn HttpPart,
    rules: &MatchingRules,
    part: &str,
    at: &Where,
  ) -> Option<ConvertedBody> {
    let content_type = legacy_pact::part_content_type(http);
    let checked_type = Some(content_type.to_string()).filter(|ct| !ct.contains('*'));
    let unlabelled = http
      .body()
      .value()
      .and_then(|bytes| legacy_pact::detected_type(&bytes))
      .is_none_or(|detected| content_type.is_equivalent_to(&detected));
    // A body a plugin compares is its bridge's operator, its octets the example (ADR 0115 decision 1). Its
    // slot is undeclared, so it reaches the plugin decoded as a pact's does.
    if let Some(plugin) = self
      .plugins
      .as_ref()
      .and_then(|context| context.body(http.body(), &content_type.to_string(), rules))
    {
      let mut shape = Map::from_iter([("shape".to_string(), json!(plugin.action))]);
      if let Value::Object(members) = plugin.argument {
        shape.extend(members);
      }
      if let OptionalBody::Present(bytes, _, _) = http.body() {
        shape.insert("example".to_string(), json!(BASE64.encode(bytes)));
        shape.insert("encoded".to_string(), json!("base64"));
      }
      let mut converted = ConvertedBody::of(Value::Object(shape), BodyKindShaped::Plugin);
      converted.checked_type = checked_type;
      converted.unlabelled = unlabelled;
      return Some(converted);
    }
    let body = match legacy_pact::legacy_body(http) {
      // The interaction never mentioned a body: there is nothing to say about it, and an invented
      // shape would assert something the pact did not.
      Ok(None) => return None,
      // Declared and empty: v1–v4 require the actual body be absent too, which is `forbidden`.
      Ok(Some(LegacyBody::Empty)) => {
        return Some(ConvertedBody::of(
          json!({ "shape": "forbidden" }),
          BodyKindShaped::Empty,
        ));
      }
      Ok(Some(body)) => body,
      Err(Unsupported::Malformed(message)) => {
        self.finding(Finding::at(
          "body-not-parsed",
          "lossy",
          at,
          format!(
            "the {message}; the example is carried across as it stands, and nothing is asserted \
             about it"
          ),
        ));
        return None;
      }
    };
    // §8.4's `content-type-inferred` is about a pact that declared *nothing* — a body slot with
    // no type and no `Content-Type` header. A pact that put the type in its headers, as most do,
    // declared it perfectly well and gets no finding.
    let own_type = matches!(http.body(), OptionalBody::Present(_, Some(_), _));
    if !own_type && http.lookup_content_type().is_none() {
      self.finding(Finding::at(
        "content-type-inferred",
        "judgement",
        at,
        format!(
          "the pact declared no content type for this body, in the body or in a header, and it \
           was read as '{content_type}'"
        ),
      ));
    }
    let has_content = !matches!(
      &body,
      LegacyBody::Document(RuntimeValue::Null | RuntimeValue::Absent)
    );
    let category = rules_for(rules, "body");
    let closed = part == "request";
    let mut converted = match (BodyKind::of(&content_type), &body) {
      (BodyKind::Json, LegacyBody::Document(document)) => {
        // v1–v4 request bodies are closed to unnamed members and the shape language refuses closed
        // objects outright (ADR 0007 commitment 4, plan-grammar spec §5.3). The contract therefore
        // admits more than the pact did, at exactly one position, and says so.
        if closed && matches!(document, RuntimeValue::Object(_)) {
          self.opened(at, "request-body-opened", OPENED_MEMBERS);
        }
        let ctx = BodyCtx::root(at);
        // Declared too, so a reply is decoded as JSON whatever it is labelled, as the pact's
        // verification decodes it (ADR 0036 decision 4, ADR 0048 decision 10).
        ConvertedBody::declared(
          self.body_shape(category.as_ref(), &document.to_json(), &ctx),
          &content_type.to_string(),
          "json",
          BodyKindShaped::Json,
        )
        .requiring_nothing()
      }
      // Text that is UTF-8 is a string, and the text component reads it (ADR 0036 decision 1).
      (BodyKind::Text, LegacyBody::Document(RuntimeValue::String(text))) => {
        let declared = if legacy_pact::is_yaml(&content_type) {
          "text/plain".to_string()
        } else {
          content_type.to_string()
        };
        self.text_body(category.as_ref(), text.clone(), &declared, at)
      }
      // YAML, which v1–v4 compare as the octets it is and never as the document it holds. Its component
      // would read the reply as that document, so the slot is declared as text (ADR 0136 decision 5); the
      // evidence keeps the pact's type, and the reply's label is held to it as every body's is.
      (_, LegacyBody::Document(RuntimeValue::Bytes(bytes)))
        if legacy_pact::is_yaml(&content_type) && std::str::from_utf8(bytes).is_ok() =>
      {
        let text = String::from_utf8_lossy(bytes).into_owned();
        self.text_body(category.as_ref(), text, "text/plain", at)
      }
      // Octets: a binary type, or text that is not UTF-8. No component claims them, so the slot is
      // left undeclared, and an undeclared slot of a type nobody claims is bytes (ADR 0036 decision 2).
      (_, LegacyBody::Document(RuntimeValue::Bytes(bytes))) => {
        if BodyKind::of(&content_type) == BodyKind::Text {
          self.finding(Finding::at(
            "body-not-parsed",
            "judgement",
            at,
            format!(
              "the body is '{content_type}' and is not UTF-8, so it is compared as octets, as the \
               pact's verification compares it; a reply labelled as text is decoded as text, which \
               octets that are not UTF-8 are not"
            ),
          ));
        }
        let list = best_rule(category.as_ref(), &["$".to_string()], false);
        let example = Value::String(BASE64.encode(bytes));
        let shape = self.whole_shape(list.map(|(list, _)| list), &example, at, Text::No);
        ConvertedBody::of(as_octets(shape), BodyKindShaped::Bytes)
      }
      (_, LegacyBody::Form(form)) => {
        self.opened(
          at,
          if closed {
            "request-body-opened"
          } else {
            "response-body-opened"
          },
          OPENED_NAMES,
        );
        let shape = self.multi_map_slot(category.as_ref(), &form_parameters(form), false, at, None);
        ConvertedBody::declared(shape, &content_type.to_string(), "form", BodyKindShaped::Form)
      }
      (_, LegacyBody::Xml(document)) => {
        if closed {
          self.opened(at, "request-body-opened", OPENED_XML);
        }
        let shape = self.xml_body(document, category.as_ref(), closed, at);
        ConvertedBody::declared(shape, &content_type.to_string(), "xml", BodyKindShaped::Xml)
      }
      (_, LegacyBody::Multipart(parts)) => {
        let shape = self.multipart_body(parts, category.as_ref(), closed, at);
        // The boundary is the octets' own, so a reply's is read from its label (ADR 0047).
        ConvertedBody::declared(
          shape,
          &without_boundary(&content_type.to_string()),
          "multipart",
          BodyKindShaped::Multipart,
        )
      }
      // A JSON document of another kind (a string or a number, say), read as JSON.
      (_, LegacyBody::Document(document)) => {
        let ctx = BodyCtx::root(at);
        ConvertedBody::of(
          self.body_shape(category.as_ref(), &document.to_json(), &ctx),
          BodyKindShaped::Json,
        )
      }
      (_, LegacyBody::Empty) => ConvertedBody::of(json!({ "shape": "forbidden" }), BodyKindShaped::Empty),
      // `legacy_body` reads no body as a plugin's: one that is was converted above. Were one here, it would
      // be the body it was recorded as.
      (_, LegacyBody::Plugin(plugin)) => {
        let ctx = BodyCtx::root(at);
        ConvertedBody::of(
          self.body_shape(category.as_ref(), &plugin.expected.to_json(), &ctx),
          BodyKindShaped::Json,
        )
      }
    };
    let label = converted
      .declared
      .clone()
      .unwrap_or_else(|| content_type.to_string());
    self.labelled_otherwise(&converted.shape, &label, at);
    converted.checked_type = checked_type.filter(|_| has_content);
    converted.unlabelled = unlabelled;
    if converted.declared.is_some()
      && let OptionalBody::Present(bytes, _, _) = http.body()
    {
      converted.evidence = Some(octets(bytes, &content_type.to_string()));
    }
    Some(converted)
  }

  /// One value at `$` that is text, read by the text component as `declared`.
  fn text_body(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    text: String,
    declared: &str,
    at: &Where,
  ) -> ConvertedBody {
    let list = best_rule(rules, &["$".to_string()], false).map(|(list, _)| list);
    let shape = self.whole_shape(list, &Value::String(text), at, Text::Yes);
    ConvertedBody::declared(shape, declared, "text", BodyKindShaped::Text)
  }

  /// One value at `$` that is octets: the rules there or equality, with a base64 example (shape
  /// spec §2.2).
  fn bytes_shape(&mut self, list: Option<RuleList>, bytes: &[u8], at: &Where) -> Value {
    as_octets(self.shape_for(list, &Value::String(BASE64.encode(bytes)), at, Text::No))
  }

  /// A whole body's one value at `$`, its text or its octets, which v1–v4 require to be there before they
  /// apply a rule to it (staged plan S1.42). A `type` rule is then `not-empty`: the slot holds text or
  /// octets whatever arrives, so having some is all the rule asks. A pattern that admits no text admits a
  /// body with none, which the shape language cannot take back from it.
  fn whole_shape(&mut self, list: Option<RuleList>, example: &Value, at: &Where, text: Text) -> Value {
    let mut shape = self.shape_for(list, example, at, text);
    match shape["shape"].as_str() {
      Some("type") => shape["shape"] = json!("not-empty"),
      Some("regex")
        if shape["pattern"]
          .as_str()
          .and_then(|pattern| regex::Regex::new(pattern).ok())
          .is_some_and(|pattern| pattern.is_match("")) =>
      {
        self.finding(Finding::at(
          "empty-body-admitted",
          "lossy",
          at,
          "v1–v4 fail a body with nothing in it before they apply a rule to it; the rule's pattern \
           admits the empty text, so the converted contract admits an empty body"
            .to_string(),
        ));
      }
      _ => {}
    }
    shape
  }

  /// A `contentType` rule for another type than its content is labelled (ADR 0146 decision 5). Today's
  /// verifier never reads the label, and a contract does, so no reply passes the contract: said here, since
  /// the pact's verification passes and gives no sign of it.
  fn labelled_otherwise(&mut self, shape: &Value, label: &str, at: &Where) {
    use crate::component::media_type_matches;
    if shape["shape"] != "content-type" {
      return;
    }
    let asked = shape["content-type"].as_str().unwrap_or_default().to_string();
    if media_type_matches(&asked, label) || media_type_matches("application/octet-stream", label) {
      return;
    }
    self.finding(Finding::at(
      "rule-narrowed",
      "judgement",
      at,
      format!(
        "the pact labels this content '{label}' and its rule asks for '{asked}', which v1–v4 look for in the \
         octets alone; a contract takes a label at its word, so the converted contract refuses every reply, the \
         pact's own example included. Correct the label or the rule"
      ),
    ));
  }

  /// A body the shape language must-ignores where v1–v4 close it: reported once per body.
  fn opened(&mut self, at: &Where, code: &str, what: &str) {
    if self
      .findings
      .iter()
      .any(|f| f.code == code && f.path == at.source)
    {
      return;
    }
    let part = if code == "request-body-opened" {
      "request"
    } else {
      "response"
    };
    self.finding(Finding::at(
      code,
      "lossy",
      at,
      format!(
        "v1–v4 {part} bodies reject {what} the pact did not name; shapes are must-ignore by design \
         (ADR 0007), so the converted contract admits them. Add `forbidden` members if any of them \
         must stay out"
      ),
    ));
  }

  fn body_shape(&mut self, rules: Option<&MatchingRuleCategory>, value: &Value, ctx: &BodyCtx) -> Value {
    let list = best_rule(rules, &ctx.fragments, false);
    match value {
      Value::Object(members) => self.object_shape(rules, members, list, ctx),
      Value::Array(items) => self.array_shape(rules, items, list, ctx),
      scalar => {
        let list = list.map(|(list, _)| list);
        self.narrowed_to_text(list.as_ref(), scalar, &ctx.at);
        self.shape_for(list, scalar, &ctx.at, Text::No)
      }
    }
  }

  /// A rule about text at a place where the reply may put any JSON value, whose text today's verifier
  /// applies it to (ADR 0144 decision 2). The shape's operator reads text (and `regex` a number or a
  /// boolean), so what the rule admits besides is reported. Nothing is, when it admits nothing besides.
  fn narrowed_to_text(&mut self, list: Option<&RuleList>, example: &Value, at: &Where) {
    let Some(rule) = list.and_then(|list| list.rules.first()) else {
      return;
    };
    let Some((kinds, required)) = admitted_as_text(rule, example) else {
      return;
    };
    self.finding(Finding::at(
      "rule-narrowed",
      "judgement",
      at,
      format!(
        "v1–v4 apply the matching rule '{}' to the JSON text of any value, so it also admits {kinds}; \
         the converted contract requires {required}",
        rule.name()
      ),
    ));
  }

  /// An object: the map-entry rules (`values`, `eachKey`, `eachValue`) describe the map itself and
  /// become `each-entry`; anything else declared on an object's own path does not replace the
  /// structural walk, exactly as design 3.5 found against the specification corpus.
  fn object_shape(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    members: &Map<String, Value>,
    list: Option<(RuleList, bool)>,
    ctx: &BodyCtx,
  ) -> Value {
    if let Some((list, false)) = &list
      && list.rules.iter().any(is_map_entry_rule)
    {
      return self.entries_shape(rules, members, list, ctx);
    }
    // A bridge's field-level rule is applied to an object whole, as the legacy compiler applies it (ADR
    // 0113).
    if let Some((list, _)) = &list
      && let Some((name, values)) = plugin_rule(list)
      && plugins::is_match_field(name)
    {
      return self.plugin_rule_shape(name, values, &Value::Object(members.clone()), &ctx.at);
    }
    let mut shapes = Map::new();
    for (name, value) in members {
      let member = ctx.member(name);
      shapes.insert(name.clone(), self.body_shape(rules, value, &member));
    }
    json!({ "shape": "object", "members": shapes })
  }

  /// A map whose own path carries a map-entry rule, as an `each-entry`. v1–v4 require every rule of the
  /// list, in whatever order they are written and whatever its logic says, so each goes where
  /// `each-entry` has a place for it: `eachKey` to the keys, `eachValue` and `values` to the values, and
  /// a size to the bounds. One with no place there is reported by name.
  fn entries_shape(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    members: &Map<String, Value>,
    list: &RuleList,
    ctx: &BodyCtx,
  ) -> Value {
    let mut key_rules: Option<Vec<MatchingRule>> = None;
    let mut value_rules: Option<Vec<MatchingRule>> = None;
    let mut by_body_rules = false;
    let mut dropped = Vec::new();
    let each_value = |rule: &MatchingRule| matches!(rule, MatchingRule::EachValue(_));
    let has_each_value = list.rules.iter().any(each_value);
    for rule in &list.rules {
      match rule {
        MatchingRule::EachKey(definition) => {
          let own = self.entry_rules(definition, "eachKey", ctx);
          extend_unique(key_rules.get_or_insert_default(), own);
        }
        MatchingRule::EachValue(definition) => {
          let own = self.entry_rules(definition, "eachValue", ctx);
          extend_unique(value_rules.get_or_insert_default(), own);
        }
        MatchingRule::Values | MatchingRule::ArrayContains(_) if !has_each_value => by_body_rules = true,
        // The map's own size, below; what they ask of its values is `beside_each_value`'s.
        rule if is_size_rule(rule) => {}
        MatchingRule::Type if has_each_value => {}
        other => dropped.push(other.name()),
      }
    }
    let (min, max) = size_bounds(&list.rules);
    if !dropped.is_empty() {
      self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        &ctx.at,
        format!(
          "each-entry holds a map's keys, its values and its size, and v1–v4 also apply the rules '{}' \
           declared beside them; they were dropped",
          dropped.join("', '")
        ),
      ));
    }

    // The member first by name, not first as written: the sample decides every value's shape, and
    // nothing is decided by member order (ADR 0037).
    let first = members.iter().min_by(|(a, _), (b, _)| a.cmp(b));
    let sample = first.map(|(_, value)| value.clone()).unwrap_or(Value::Null);
    let mut shape = Map::from_iter([("shape".to_string(), json!("each-entry"))]);
    if let Some(own) = key_rules {
      let example = Value::String(first.map(|(name, _)| name.clone()).unwrap_or_default());
      let keys = if own.is_empty() {
        json!({ "shape": "string", "example": example })
      } else {
        let own = RuleList {
          rules: own,
          rule_logic: RuleLogic::And,
          cascaded: false,
        };
        self.shape_for(Some(own), &example, &ctx.at, Text::Yes)
      };
      shape.insert("keys".to_string(), keys);
    }
    let values = if value_rules.is_some() || by_body_rules {
      // `eachValue` matches the values by its own rules merged into the body's below the map, as the
      // legacy compiler does (ADR 0107); the others by the body's. Either compares every value, the
      // pact's own members included, which is all `eachKey` asks of them.
      if let Some(own) = &value_rules {
        let whose = "the pact's own members";
        self.beside_each_value(rules, list, own, &ctx.entry_value(), whose, ctx);
      }
      let own = value_rules.map(|own| each_value_category(rules, &ctx.fragments, own));
      let rules = own.as_ref().or(rules);
      if members.is_empty() {
        // v1–v4 compare a value with the pact's, and a pact with none compares nothing.
        json!({ "shape": "any" })
      } else {
        let at = self.entry_values_at(rules, first.map(|(name, _)| name.as_str()), ctx);
        self.body_shape(rules, &sample, &at)
      }
    } else {
      // `eachKey` alone asks nothing of the values but the pact's own members, which v1–v4 compare
      // only when the reply has them. `each-entry` cannot say "this member, when it is there", so the
      // values are left open, and that is reported.
      self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        &ctx.at,
        "an eachKey rule became each-entry's keys; v1–v4 also compare each member the pact names when \
         the reply has it, which each-entry cannot say, so the values are left open, or held to a rule \
         that reaches them, which v1–v4 apply to the pact's members alone"
          .to_string(),
      ));
      // A rule that reaches the values (`$.prices.*`) is applied to every one: stricter than v1–v4,
      // which apply it to the pact's own members, so a false failure rather than a false pass.
      let entry = ctx.entry_value();
      if matches!(best_rule(rules, &entry.fragments, false), Some((_, false))) {
        self.body_shape(rules, &sample, &entry)
      } else {
        json!({ "shape": "any" })
      }
    };
    shape.insert("values".to_string(), values);
    shape.insert("min".to_string(), json!(min));
    if let Some(max) = max {
      shape.insert("max".to_string(), json!(max));
    }
    Value::Object(shape)
  }

  /// What v1–v4 ask of a collection's values beside its `eachValue` rule, which a shape for the values,
  /// made from that rule, does not. Any rule in the list but a values matcher also compares the values
  /// under the rules the pact gives them, or, when it gives them none, under the list itself: a `type` or
  /// a size rule holds each to its example's kind, and `notEmpty` keeps each from being empty. The shape
  /// language has no intersection (shape spec §8.2), so what `eachValue`'s own rules do not already say is
  /// reported. `whose` names the values it holds: a list's are all of them, a map's the pact's own.
  fn beside_each_value(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    list: &RuleList,
    own: &[MatchingRule],
    value: &BodyCtx,
    whose: &str,
    ctx: &BodyCtx,
  ) {
    let walks = |rule: &MatchingRule| {
      !matches!(
        rule,
        MatchingRule::Values | MatchingRule::EachValue(_) | MatchingRule::ArrayContains(_)
      )
    };
    if !list.rules.iter().any(walks) {
      return;
    }
    let lost = match best_rule(rules, &value.fragments, false) {
      // `eachValue` replaces an OR of rules for the values, and is merged into any others (ADR 0107).
      Some((given, false)) if given.rule_logic == RuleLogic::Or => {
        "an OR of rules for the values was dropped".to_string()
      }
      Some((_, false)) => return,
      _ => {
        let kind_said = own.iter().any(says_kind);
        let names: Vec<String> = list
          .rules
          .iter()
          .filter(|rule| match rule {
            MatchingRule::NotEmpty => !own.contains(&MatchingRule::NotEmpty),
            rule => !kind_said && type_example(rule),
          })
          .map(MatchingRule::name)
          .collect();
        if names.is_empty() {
          return;
        }
        format!(
          "what the rules '{}' ask of the values was dropped",
          names.join("', '")
        )
      }
    };
    self.finding(Finding::at(
      "rule-unmapped",
      "lossy",
      &ctx.at,
      format!(
        "{lost}: the values are held to the eachValue rule, and v1–v4 also hold {whose} to the rules beside \
         it, which one shape cannot say"
      ),
    ));
  }

  /// An `eachKey` or `eachValue` rule's own rules, a reference among them that names none reported.
  fn entry_rules(
    &mut self,
    definition: &MatchingRuleDefinition,
    rule: &str,
    ctx: &BodyCtx,
  ) -> Vec<MatchingRule> {
    let (own, unresolved) = definition_rules(definition);
    if !unresolved.is_empty() {
      self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        &ctx.at,
        format!(
          "an {rule} rule refers to a rule it does not define, which v1–v4 fail on; the reference was \
           dropped"
        ),
      ));
    }
    own
  }

  /// Where a map's `each-entry` values are converted, from the pact's first member by name: any
  /// value's position (`*`), unless a rule below the map names a key, which v1–v4 apply to that
  /// key's value alone and `each-entry`, one shape for every value, cannot (ADR 0107). Then the
  /// values are converted at the first member's key, so a rule for it holds every value, stricter
  /// than v1–v4 (a false failure rather than a false pass), and a rule for any other key is dropped.
  fn entry_values_at(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    sample: Option<&str>,
    ctx: &BodyCtx,
  ) -> BodyCtx {
    let named = names_ruled_below(rules, &ctx.fragments);
    let Some(sample) = sample.filter(|_| !named.is_empty()) else {
      return ctx.entry_value();
    };
    let others: Vec<&str> = named
      .iter()
      .map(String::as_str)
      .filter(|name| *name != sample)
      .collect();
    if named.contains(sample) {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        &ctx.at,
        format!(
          "a rule for the value of the key '{sample}' became each-entry's values, so it holds every \
           value; v1–v4 apply it to that key's value alone"
        ),
      ));
    }
    if !others.is_empty() {
      self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        &ctx.at,
        format!(
          "each-entry has one shape for every value, so the rules for the values of the keys '{}' \
           were dropped; v1–v4 apply each to that key's value",
          others.join("', '")
        ),
      ));
    }
    ctx.entry_sample(sample)
  }

  /// An array: a rule reaching this path (exactly or cascaded) makes it an `each-like` over a
  /// template compiled from the first element — the same switch design 3.5 makes between
  /// `expect:count` and `for-each` ([`Self::elements_shape`]). Without one, the pact asserted an exact
  /// list, which is `array`; an `equality` rule asserts one too, whatever is declared beside it. A pact's
  /// empty list is checked against no rule, a size included, so the contract admits any (ADR 0135).
  fn array_shape(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    items: &[Value],
    list: Option<(RuleList, bool)>,
    ctx: &BodyCtx,
  ) -> Value {
    let Some((list, cascaded)) = list else {
      let entries: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(index, item)| self.body_shape(rules, item, &ctx.index(index)))
        .collect();
      return json!({ "shape": "array", "entries": entries });
    };
    if items.is_empty() {
      return json!({ "shape": "each-like", "items": { "shape": "any" }, "min": 0 });
    }
    let mut list = without_unmatched_alternatives(list);
    if let Some((name, values)) = plugin_rule(&list) {
      return self.plugin_rule_shape(name, values, &Value::Array(items.to_vec()), &ctx.at);
    }
    let entry_rule = |rule: &MatchingRule| match rule {
      MatchingRule::ArrayContains(_) => true,
      // Cascaded, v1–v4's `eachValue` checks nothing on a list.
      MatchingRule::EachValue(_) => !cascaded,
      _ => false,
    };
    // Of an OR, the first rule survives, so it is a whole list's `equality` only when that is the first.
    let whole = |list: &RuleList| {
      let asked = match list.rule_logic {
        RuleLogic::And => &list.rules[..],
        RuleLogic::Or => &list.rules[..list.rules.len().min(1)],
      };
      asked.contains(&MatchingRule::Equality)
    };
    if whole(&list) || list.rules.iter().any(entry_rule) {
      if list.rule_logic == RuleLogic::Or && list.rules.len() > 1 {
        let others: Vec<String> = list.rules[1..].iter().map(MatchingRule::name).collect();
        self.finding(Finding::at(
          "rule-combination-or",
          "lossy",
          &ctx.at,
          format!(
            "an OR of a list's matching rules has no shape form; the first ('{}') survived and '{}' were \
             dropped",
            list.rules[0].name(),
            others.join("', '")
          ),
        ));
        list.rules.truncate(1);
      }
      if whole(&list) {
        return self.whole_list(rules, items, &list, ctx);
      }
      if let Some(shape) = self.entry_ruled_array(rules, items, &list, cascaded, ctx) {
        return shape;
      }
    }
    // A rule that cascaded here from a shallower path carries no bound for this array: `min`/`max`
    // size the array that declared them, and v1–v4 never re-apply them below it (`pact_matching`
    // checks the bound only when `!cascaded`) — nor does design 3.5's plan, which reduces a
    // cascaded one to `match:type`, admitting any length. `min: 0` is what agrees with both.
    // A bare `type` names no bound either, so v1–v4 admit any length, `[]` included, and the
    // contract does too (ADR 0079 decision 3).
    let bounds = if cascaded { (0, None) } else { cardinality(&list) };
    self.elements_shape(rules, items, bounds, ctx)
  }

  /// A list an `equality` rule holds, which v1–v4 compare whole: its length and its order. The rules beside
  /// it and below it ask nothing more, unless the pact's own list breaks one, and then nothing passes.
  fn whole_list(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    items: &[Value],
    list: &RuleList,
    ctx: &BodyCtx,
  ) -> Value {
    let documents: Vec<RuntimeValue> = items.iter().map(RuntimeValue::from_json).collect();
    if list.rule_logic == RuleLogic::And && !admits_itself(&documents, rules, &ctx.fragments) {
      self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        &ctx.at,
        "an equality rule holds this list to the pact's own, which another rule here does not admit, so \
         v1–v4 fail every reply; the contract admits the pact's own list"
          .to_string(),
      ));
    }
    self.frozen(&ctx.at, 1);
    json!({ "shape": "equality", "example": items })
  }

  /// The elements of a list with a rule, whose size is within `bounds`, as the legacy compiler compares
  /// them ([`elements_alike`], ADR 0135). Alike, they are `each-like`'s one shape, from the first.
  /// Otherwise v1–v4 compare each with the pact's at its index and those past the pact's last with its
  /// first, which only `array` says, for one length: the pact's own, or the nearest the bounds allow. A
  /// list of any other length passes the pact and fails the contract, a false failure rather than the
  /// false pass, or the refusal of the pact's own example, that one shape for them all would be.
  fn elements_shape(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    items: &[Value],
    (min, max): (usize, Option<usize>),
    ctx: &BodyCtx,
  ) -> Value {
    let documents: Vec<RuntimeValue> = items.iter().map(RuntimeValue::from_json).collect();
    if elements_alike(&documents, rules, &ctx.fragments) {
      let items_shape = self.body_shape(rules, &items[0], &ctx.template_item());
      let mut shape = json!({ "shape": "each-like", "items": items_shape, "min": min });
      if let Some(max) = max {
        shape["max"] = json!(max);
      }
      return shape;
    }
    let length = items.len().max(min).min(max.unwrap_or(usize::MAX));
    let entries: Vec<Value> = (0..length)
      .map(|index| match items.get(index) {
        Some(item) => self.body_shape(rules, item, &ctx.index(index)),
        None => self.body_shape(rules, &items[0], &ctx.first_again(index)),
      })
      .collect();
    if max != Some(min) {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        &ctx.at,
        format!(
          "the elements of this list are not compared alike, and each-like has one shape for them all, so \
           the contract holds the list to {length} element(s), each by its position; v1–v4 admit another \
           length, comparing an element past the pact's last with its first. A pact \
           whose list has one example element converts to a list of any length"
        ),
      ));
    }
    json!({ "shape": "array", "entries": entries })
  }

  /// A list whose rules, all of them required, include `eachValue` or `arrayContains`, wherever they are
  /// written among the others. `eachValue` matches every element by its own rules merged into the body's
  /// below the list, as the legacy compiler applies it (ADR 0042, ADR 0107), and a size rule beside it is
  /// `each-like`'s bounds. A rule there is no place for is reported by name.
  fn entry_ruled_array(
    &mut self,
    rules: Option<&MatchingRuleCategory>,
    items: &[Value],
    list: &RuleList,
    cascaded: bool,
    ctx: &BodyCtx,
  ) -> Option<Value> {
    let mut own: Option<Vec<MatchingRule>> = None;
    if !cascaded {
      for rule in &list.rules {
        if let MatchingRule::EachValue(definition) = rule {
          let rules = self.entry_rules(definition, "eachValue", ctx);
          extend_unique(own.get_or_insert_default(), rules);
        }
      }
    }
    let Some(own) = own else {
      let position = list
        .rules
        .iter()
        .position(|rule| matches!(rule, MatchingRule::ArrayContains(_)))?;
      let others = list
        .rules
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != position);
      self.dropped_beside("contains", others.map(|(_, rule)| rule.name()).collect(), ctx);
      let MatchingRule::ArrayContains(variants) = &list.rules[position] else {
        return None;
      };
      return Some(self.contains_shape(items, variants, ctx));
    };
    let dropped = list.rules.iter().filter(|rule| {
      !matches!(
        rule,
        MatchingRule::EachValue(_) | MatchingRule::EachKey(_) | MatchingRule::Type
      ) && !is_size_rule(rule)
    });
    self.dropped_beside("each-like", dropped.map(MatchingRule::name).collect(), ctx);
    self.beside_each_value(rules, list, &own, &ctx.template_item(), "every one of them", ctx);
    let own = each_value_category(rules, &ctx.fragments, own);
    Some(self.elements_shape(Some(&own), items, size_bounds(&list.rules), ctx))
  }

  /// The rules on a list that the operator it became has no place for.
  fn dropped_beside(&mut self, operator: &str, dropped: Vec<String>, ctx: &BodyCtx) {
    if dropped.is_empty() {
      return;
    }
    self.finding(Finding::at(
      "rule-unmapped",
      "lossy",
      &ctx.at,
      format!(
        "the list became {operator}, and v1–v4 also apply the rules '{}' declared beside that one; they \
         were dropped",
        dropped.join("', '")
      ),
    ));
  }

  /// `arrayContains` (ADR 0042): each variant's element of the pact, by the variant's own rules rooted
  /// at the element, or equal to it when the variant has none or they ask for equality. The shape
  /// language's `contains` claims a distinct element for each entry, where v1–v4 let one element
  /// satisfy two variants, which is the judgement reported.
  fn contains_shape(
    &mut self,
    items: &[Value],
    variants: &[(
      usize,
      MatchingRuleCategory,
      std::collections::HashMap<pact_models::path_exp::DocPath, pact_models::generators::Generator>,
    )],
    ctx: &BodyCtx,
  ) -> Value {
    let variants: Vec<(usize, Option<&MatchingRuleCategory>)> = if variants.is_empty() {
      (0..items.len()).map(|index| (index, None)).collect()
    } else {
      variants
        .iter()
        .map(|(index, rules, _)| (*index, Some(rules)))
        .collect()
    };
    let mut entries = Vec::new();
    for (index, rules) in variants {
      let element = ctx.index(index);
      let Some(item) = items.get(index) else {
        self.finding(Finding::at(
          "rule-unmapped",
          "lossy",
          &ctx.at,
          format!("an arrayContains variant names element {index}, which the pact's list does not have; it was dropped"),
        ));
        continue;
      };
      let element = BodyCtx {
        fragments: vec!["$".to_string()],
        ..element
      };
      entries.push(match rules.filter(|rules| !is_whole_equality(rules)) {
        Some(rules) => self.body_shape(Some(rules), item, &element),
        None => {
          self.frozen(&element.at, 1);
          json!({ "shape": "equality", "example": item })
        }
      });
    }
    if entries.len() > 1 {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        &ctx.at,
        "each arrayContains variant became an entry of `contains`, which needs a distinct element for \
         each; v1–v4 let one element satisfy more than one variant"
          .to_string(),
      ));
    }
    json!({ "shape": "contains", "entries": entries })
  }

  // -------------------------------------------------------------------------------------------
  // XML (ADR 0039's document) and multipart (ADR 0040's), as the legacy compiler compares them
  // -------------------------------------------------------------------------------------------

  /// An XML body: an object holding its root element ([`Self::xml_element`]). Positions inside it
  /// have no pointer into the pact, whose body is one string, so a finding names the body.
  fn xml_body(
    &mut self,
    document: &RuntimeValue,
    rules: Option<&MatchingRuleCategory>,
    closed: bool,
    at: &Where,
  ) -> Value {
    let RuntimeValue::Object(root) = document else {
      return json!({ "shape": "any" });
    };
    let mut members = Map::new();
    let mut narrowed = 0;
    for (name, element) in root {
      let element = only_element(element);
      let fragments = vec!["$".to_string(), rule_name(name, namespace_of(element))];
      let at = at.push("", &format!("/members/{}", escape_pointer(name)));
      let ctx = XmlCtx { rules, closed };
      members.insert(
        name.clone(),
        self.xml_element(element, name, &fragments, &ctx, &at, &mut narrowed),
      );
    }
    if narrowed > 0 {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        at,
        format!(
          "{narrowed} group(s) of child elements with no type rule became fixed arrays: v1–v4 \
           compare the pact's children with the reply's first ones and allow more of the same name \
           in a response, and the contract admits exactly as many"
        ),
      ));
    }
    json!({ "shape": "object", "members": members })
  }

  /// One element, as `compile_xml_element` compares it: its rule, namespace, attributes, text and
  /// children, and what it may have that the pact does not name.
  fn xml_element(
    &mut self,
    element: &RuntimeValue,
    name: &str,
    fragments: &[String],
    ctx: &XmlCtx,
    at: &Where,
    narrowed: &mut usize,
  ) -> Value {
    let RuntimeValue::Object(element_members) = element else {
      return json!({ "shape": "any" });
    };
    let mut members = Map::new();
    if let Some((list, cascaded)) = best_rule(ctx.rules, fragments, false) {
      self.xml_element_rule(&list, cascaded, name, at);
    }
    if let Some(namespace) = namespace_of(element) {
      members.insert(
        legacy_xml::NAMESPACE.to_string(),
        json!({ "shape": "equality", "example": namespace }),
      );
    }

    // Attributes, by name; each is text.
    let mut attributes: Vec<(&String, &RuntimeValue)> = element_members
      .iter()
      .filter(|(key, _)| key.starts_with('@'))
      .collect();
    attributes.sort_by_key(|(key, _)| *key);
    for (key, value) in attributes {
      let mut attribute = fragments.to_vec();
      attribute.push(format!("@{}", rule_name(&key[1..], None)));
      let list = best_rule(ctx.rules, &attribute, false).map(|(list, _)| list);
      let member = at.push("", &format!("/members/{}", escape_pointer(key)));
      members.insert(
        key.clone(),
        self.shape_for(list, &value.to_json(), &member, Text::Yes),
      );
    }

    // Text, compared whether or not the pact has any, as today's verifier reads it: the element's
    // `#trimmed` (ADR 0075), so whitespace around text counts no more than it did. A pact's rules
    // still name it `#text`.
    let expected = match element_members.get(legacy_xml::TRIMMED) {
      Some(RuntimeValue::String(text)) => text.clone(),
      _ => String::new(),
    };
    let mut text_fragments = fragments.to_vec();
    text_fragments.push(legacy_xml::TEXT.to_string());
    let text_at = at.push("", &format!("/members/{}", legacy_xml::TRIMMED));
    let text = match best_rule(ctx.rules, &text_fragments, false) {
      Some((list, cascaded)) => {
        let example = Value::String(expected.clone());
        // An element with no text is the empty string to a rule. A type rule admits it, and every
        // text the component writes is a string, so it says nothing; another rule that admits it is
        // optional, and one that does not requires text.
        if accepts_empty_text(&list, cascaded, &Literal::string(&expected)) {
          if list.rules.iter().all(is_type_rule) {
            None
          } else {
            let of = self.shape_for(Some(list), &example, &text_at, Text::Yes);
            Some(json!({ "shape": "optional", "of": of }))
          }
        } else {
          Some(self.shape_for(Some(list), &example, &text_at, Text::Yes))
        }
      }
      // The component writes no `#trimmed` that would be empty, so the pact's empty text is none.
      None if expected.is_empty() => Some(json!({ "shape": "forbidden" })),
      None => {
        self.frozen(&text_at, 1);
        Some(json!({ "shape": "equality", "example": expected }))
      }
    };
    if let Some(text) = text {
      members.insert(legacy_xml::TRIMMED.to_string(), text);
    }

    // Children, a group per name, by name.
    let mut children: Vec<(&String, Vec<&RuntimeValue>)> = element_members
      .iter()
      .filter(|(key, _)| !key.starts_with('@') && !key.starts_with('#'))
      .map(|(key, value)| {
        let items = match value {
          RuntimeValue::Array(items) => items.iter().collect(),
          other => vec![other],
        };
        (key, items)
      })
      .collect();
    children.sort_by_key(|(key, _)| *key);
    for (child, items) in &children {
      let Some(first) = items.first() else { continue };
      let mut child_fragments = fragments.to_vec();
      child_fragments.push(rule_name(child, namespace_of(first)));
      let group = at.push("", &format!("/members/{}", escape_pointer(child)));
      let shape = if type_rule_reaches(ctx.rules, &child_fragments) {
        let item = self.xml_element(
          first,
          child,
          &child_fragments,
          ctx,
          &group.push("", "/items"),
          narrowed,
        );
        json!({ "shape": "each-like", "items": item, "min": 1 })
      } else {
        if !ctx.closed {
          *narrowed += 1;
        }
        let entries: Vec<Value> = items
          .iter()
          .enumerate()
          .map(|(index, item)| {
            let entry = group.push("", &format!("/entries/{index}"));
            self.xml_element(item, child, &child_fragments, ctx, &entry, narrowed)
          })
          .collect();
        json!({ "shape": "array", "entries": entries })
      };
      members.insert((*child).clone(), shape);
    }

    // What the element may have that the pact does not name. A request's is closed, which
    // `request-body-opened` reports for the whole body.
    if !ctx.closed {
      let mut unnamed = fragments.to_vec();
      unnamed.push(String::new());
      if type_rule_reaches(ctx.rules, &unnamed) {
        self.opened(at, "response-body-opened", OPENED_CHILDREN);
      } else {
        for forbidden in type_rule_names(ctx.rules, fragments) {
          if !children.iter().any(|(name, _)| **name == forbidden) {
            members.insert(forbidden, json!({ "shape": "forbidden" }));
          }
        }
      }
    }
    json!({ "shape": "object", "members": members })
  }

  /// A rule on an element itself (`xml_element_rule`): a type rule asks that it be an element, which
  /// `object` does. A name rule compares the pact's own name, so it is decided here. A size rule
  /// counts the element's children of every name, and `notEmpty` asks for a child or text, which no
  /// shape says.
  fn xml_element_rule(&mut self, list: &RuleList, cascaded: bool, name: &str, at: &Where) {
    for rule in &list.rules {
      let unmapped = match rule {
        MatchingRule::Type | MatchingRule::Equality => false,
        MatchingRule::MinType(_) | MatchingRule::MaxType(_) | MatchingRule::MinMaxType(_, _) => !cascaded,
        MatchingRule::Regex(pattern) => regex::Regex::new(&anchored_pattern(pattern))
          .map(|regex| !regex.is_match(name))
          .unwrap_or(true),
        _ => true,
      };
      if unmapped {
        self.finding(Finding::at(
          "rule-unmapped",
          "lossy",
          at,
          format!(
            "the matching rule '{}' on the element '{name}' has no shape equivalent: a size rule \
             counts its children of every name, and notEmpty asks for a child or text; it was \
             dropped",
            rule.name()
          ),
        ));
      }
    }
  }

  /// A multipart body, as `compile_multipart_body` compares one: each name's parts, the reply's first
  /// of that name against the pact's, or the unnamed ones by position. A part is its headers, its
  /// kind (a field has no file name) and its body. The contract admits exactly the pact's number of
  /// parts of each name, where v1–v4 allow more, which it reports.
  fn multipart_body(
    &mut self,
    parts: &[LegacyPart],
    rules: Option<&MatchingRuleCategory>,
    closed: bool,
    at: &Where,
  ) -> Value {
    let mut groups: indexmap::IndexMap<&str, Vec<&LegacyPart>> = indexmap::IndexMap::new();
    for part in parts {
      groups.entry(part.name.as_str()).or_default().push(part);
    }
    let mut members = Map::new();
    for (name, group) in &groups {
      let group_at = at.push("", &format!("/members/{}", escape_pointer(name)));
      // Every part the pact has of a name is compared with the reply's first of it.
      let compared: Vec<&LegacyPart> = if name.is_empty() {
        group.clone()
      } else {
        if group.len() > 1 {
          self.finding(Finding::at(
            "rule-unmapped",
            "lossy",
            &group_at,
            format!(
              "{} parts are named '{name}', and v1–v4 compare the reply's first part of that name \
               with each of them; the contract keeps the first",
              group.len()
            ),
          ));
        }
        vec![group[0]]
      };
      let entries: Vec<Value> = compared
        .iter()
        .enumerate()
        .map(|(index, part)| {
          let entry = group_at.push("", &format!("/entries/{index}"));
          self.part_shape(part, rules, closed, &entry)
        })
        .collect();
      members.insert(name.to_string(), json!({ "shape": "array", "entries": entries }));
    }
    if !groups.is_empty() {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        at,
        "each name's parts became a fixed array: v1–v4 compare the reply's first part of a name and \
         allow more of it, and the contract admits exactly as many as the pact has"
          .to_string(),
      ));
    }
    json!({ "shape": "object", "members": members })
  }

  /// One part (`compile_part_headers`, `compile_part_body`).
  fn part_shape(
    &mut self,
    part: &LegacyPart,
    rules: Option<&MatchingRuleCategory>,
    closed: bool,
    at: &Where,
  ) -> Value {
    let key = if part.name.is_empty() {
      part.index.to_string()
    } else {
      part.name.clone()
    };
    let headers_at = at.push("", &format!("/members/{}", legacy_multipart::HEADERS));
    let mut headers = Map::new();
    let mut sorted = part.headers.clone();
    sorted.sort();
    for (name, value) in &sorted {
      let fragments = vec!["$".to_string(), key.clone(), name.clone()];
      let header_at = headers_at.push("", &format!("/members/{}", escape_pointer(name)));
      let example = Value::String(value.clone());
      let shape = match best_rule(rules, &fragments, true) {
        Some((list, false)) => self.shape_for(Some(list), &example, &header_at, Text::Yes),
        // A part's `Content-Disposition` is compared only by a rule, as today.
        _ if name == "content-disposition" => continue,
        _ => {
          self.frozen(&header_at, 1);
          json!({ "shape": "equality", "example": example })
        }
      };
      let shape = if OPTIONAL_PART_HEADERS.contains(&name.as_str()) {
        json!({ "shape": "optional", "of": shape })
      } else {
        shape
      };
      headers.insert(name.clone(), shape);
    }
    let mut members = Map::new();

    // Its kind: a field has a `Content-Disposition` and no file name. A named reply part has one,
    // since its name is in it, so the file name decides.
    match (&part.filename, part.field) {
      (Some(filename), _) => {
        members.insert(
          legacy_multipart::FILENAME.to_string(),
          json!({ "shape": "type", "example": filename }),
        );
      }
      (None, true) => {
        members.insert(
          legacy_multipart::FILENAME.to_string(),
          json!({ "shape": "forbidden" }),
        );
        if part.name.is_empty() && !headers.contains_key("content-disposition") {
          let disposition = part
            .headers
            .iter()
            .find(|(name, _)| name == "content-disposition")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
          headers.insert(
            "content-disposition".to_string(),
            json!({ "shape": "type", "example": disposition }),
          );
        }
      }
      // An unnamed part with no `Content-Disposition`: a reply's part at its position is a file
      // when it has a file name or none, which no shape here says.
      (None, false) => self.finding(Finding::at(
        "rule-unmapped",
        "lossy",
        at,
        "v1–v4 require the reply's part here to be a file, not a field; no shape the conversion \
         writes says so, and the contract admits either"
          .to_string(),
      )),
    }
    members.insert(
      legacy_multipart::HEADERS.to_string(),
      json!({ "shape": "object", "members": headers }),
    );

    // Its body. A field of text is compared as text, by the rules at `$.<part>`; anything else as a
    // body of its type, by the rules under `$.<part>` moved to its root.
    let body_at = at.push("", &format!("/members/{}", legacy_multipart::BODY));
    let text = part
      .content_type
      .as_deref()
      .is_none_or(|content_type| content_type.trim().to_ascii_lowercase().starts_with("text/"));
    let yaml = part
      .content_type
      .as_deref()
      .and_then(|content_type| ContentType::parse(content_type).ok())
      .is_some_and(|content_type| legacy_pact::is_yaml(&content_type));
    let body = if yaml {
      // A part is read by its own label, so its body is the document the YAML holds, and nothing in a
      // contract can say to read it as text (staged plan S6.15).
      self.finding(Finding::at(
        "body-not-parsed",
        "lossy",
        &body_at,
        format!(
          "the part '{}' is YAML, which v1–v4 compare as text and a contract reads as the document it \
           holds; the example is carried across as it stands, and nothing is asserted about the part's \
           body",
          part.name
        ),
      ));
      json!({ "shape": "any" })
    } else if part.field && text {
      let list = best_rule(rules, &["$".to_string(), key.clone()], false).map(|(list, _)| list);
      match part.body.document() {
        RuntimeValue::Bytes(bytes) => self.bytes_shape(list, &bytes, &body_at),
        document => self.shape_for(list, &document.to_json(), &body_at, Text::Yes),
      }
    } else {
      let rules = rerooted(rules, &key);
      self.part_body(&part.body, rules.as_ref(), closed, &body_at)
    };
    if let Some(label) = part.content_type.as_deref() {
      self.labelled_otherwise(&body, label, &body_at);
    }
    members.insert(legacy_multipart::BODY.to_string(), body);
    json!({ "shape": "object", "members": members })
  }

  /// A part's body of its own type (`compile_body_content`), closed when the body is a request's.
  fn part_body(
    &mut self,
    body: &LegacyBody,
    rules: Option<&MatchingRuleCategory>,
    closed: bool,
    at: &Where,
  ) -> Value {
    match body {
      // As in `body`: no part is read as a plugin's, and one would be the body it was recorded as.
      LegacyBody::Plugin(plugin) => {
        self.part_body(&LegacyBody::Document(plugin.expected.clone()), rules, closed, at)
      }
      LegacyBody::Document(RuntimeValue::Bytes(bytes)) => {
        let list = best_rule(rules, &["$".to_string()], false).map(|(list, _)| list);
        self.bytes_shape(list, bytes, at)
      }
      LegacyBody::Document(document) => {
        if closed && matches!(document, RuntimeValue::Object(_)) {
          self.opened(at, "request-body-opened", OPENED_MEMBERS);
        }
        self.body_shape(rules, &document.to_json(), &BodyCtx::nested(at))
      }
      LegacyBody::Form(form) => {
        self.opened(
          at,
          if closed {
            "request-body-opened"
          } else {
            "response-body-opened"
          },
          OPENED_NAMES,
        );
        self.multi_map_slot(rules, &form_parameters(form), false, at, None)
      }
      LegacyBody::Xml(document) => {
        if closed {
          self.opened(at, "request-body-opened", OPENED_XML);
        }
        self.xml_body(document, rules, closed, at)
      }
      // A part is never empty, and one that is itself multipart is bytes.
      LegacyBody::Empty | LegacyBody::Multipart(_) => json!({ "shape": "any" }),
    }
  }

  // -------------------------------------------------------------------------------------------
  // One position's rule -> one shape
  // -------------------------------------------------------------------------------------------

  /// The heart of §8.2's table. `None` is not a gap: "no rule at this position" is what v1–v4
  /// already mean by an example, and the conversion writes that down as `equality` rather than
  /// changing it — with a `note`, because an author reading the contract should know which
  /// constraints they chose and which the format chose for them.
  ///
  /// `text` says whether the value is text, which v1–v4 read against a number or boolean rule by
  /// parsing it (`legacy:parses-as`): such a rule becomes the pattern that reading accepts.
  fn shape_for(&mut self, list: Option<RuleList>, example: &Value, at: &Where, text: Text) -> Value {
    let Some(list) = list else {
      self.frozen(at, 1);
      return json!({ "shape": "equality", "example": example });
    };
    let list = without_unmatched_alternatives(list);
    if let Some((name, values)) = plugin_rule(&list) {
      return self.plugin_rule_shape(name, values, example, at);
    }
    let rule = match list.rules.len() {
      0 => {
        self.frozen(at, 1);
        return json!({ "shape": "equality", "example": example });
      }
      1 => &list.rules[0],
      _ => {
        let first = &list.rules[0];
        if list.rules.iter().all(|rule| rule == first) {
          self.finding(Finding::at(
            "rule-narrowed",
            "note",
            at,
            "several identical matching rules were declared here; one survived".to_string(),
          ));
        } else if list.rule_logic == RuleLogic::Or {
          // A disjunction denotes the union of what each alternative admits. The shape language
          // expresses that only where the alternatives are value sets it can name, and a general
          // one is not.
          self.finding(Finding::at(
            "rule-combination-or",
            "lossy",
            at,
            format!(
              "an OR of {} matching rules has no shape form; the first ('{}') survived and the \
               others were dropped",
              list.rules.len(),
              first.name()
            ),
          ));
        } else {
          // The shape language has no intersection operator (spec §8.2).
          self.finding(Finding::at(
            "rule-unmapped",
            "lossy",
            at,
            format!(
              "an AND of {} matching rules has no shape form unless one subsumes the others; the \
               first ('{}') survived",
              list.rules.len(),
              first.name()
            ),
          ));
        }
        first
      }
    };
    if text == Text::Yes
      && let Some(pattern) = text_pattern(rule)
    {
      self.patterned(at);
      return json!({ "shape": "regex", "pattern": pattern, "example": example });
    }
    if matches!(rule, MatchingRule::ContentType(_)) {
      self.finding(Finding::at(
        "rule-narrowed",
        "judgement",
        at,
        "v1–v4 detect the type from the octets, whatever they are labelled, and from the JSON text of a \
         value that is not text; the converted contract reads the type the content is declared or labelled \
         as, detects one where that is none or application/octet-stream, and refuses a value that is not text"
          .to_string(),
      ));
    }
    match map_rule(rule, example) {
      Some(shape) => shape,
      None => {
        self.finding(Finding::at(
          "rule-unmapped",
          "lossy",
          at,
          format!(
            "the matching rule '{}' has no shape equivalent; the example survived as an exact \
             value instead",
            rule.name()
          ),
        ));
        json!({ "shape": "equality", "example": example })
      }
    }
  }

  /// A rule `pact_models` reads as a plugin's, in a pact that names no plugin (ADR 0073): today's
  /// verifier fails it, and so does the legacy compiler. The contract names it as the `pact`
  /// component's operator, its configuration as members, so it fails the interaction by name too,
  /// until an engine provides it. Nothing below it is walked: the rule is the position's whole
  /// shape, as it is the pact's.
  ///
  /// One a bridge provides has been resolved to its `match-field`, which the contract names with the
  /// rule's argument and the value the pact records as its members (ADR 0115 decision 6).
  fn plugin_rule_shape(&mut self, name: &str, values: &Value, example: &Value, at: &Where) -> Value {
    if plugins::is_match_field(name) {
      let mut node = Map::from_iter([("shape".to_string(), json!(name))]);
      if let Value::Object(members) = values {
        node.extend(members.clone());
      }
      node.insert("expected".to_string(), example.clone());
      node.insert("example".to_string(), example.clone());
      return Value::Object(node);
    }
    let operator = format!("{}:{name}", PactGenerators::NAME);
    self.finding(Finding::at(
      "rule-unmapped",
      "lossy",
      at,
      format!(
        "the matching rule '{name}' is not one today's Rust verifier or this engine implements, and \
         the pact names no plugin that provides it, so both fail it; the contract names it \
         '{operator}', which fails the interaction by name as the pact does. Rewrite the position as \
         a shape that says what the rule asked for"
      ),
    ));
    let mut node = Map::new();
    node.insert("shape".to_string(), json!(operator));
    if let Value::Object(values) = values {
      for (member, value) in values {
        if !matches!(member.as_str(), "shape" | "example" | "encoded" | "generator") {
          node.insert(member.clone(), value.clone());
        }
      }
    }
    node.insert("example".to_string(), example.clone());
    Value::Object(node)
  }

  /// One `example-frozen-as-equality` note per *position group* rather than per position: a
  /// typical pact freezes dozens, and a finding list nobody can read is a finding list nobody
  /// reads. Consecutive freezes under one slot collapse into one entry that counts them.
  fn frozen(&mut self, at: &Where, count: usize) {
    // The slot, not the position: `/interactions/0/response/body/items/0/sku` collapses onto
    // `/interactions/0/response/body`.
    let slot = slot_of(&at.source);
    if let Some(existing) = self
      .findings
      .iter_mut()
      .find(|f| f.code == "example-frozen-as-equality" && f.path == slot)
    {
      let n = leading_count(&existing.message) + count;
      existing.message = frozen_message(n);
      return;
    }
    self.finding(Finding {
      code: "example-frozen-as-equality".to_string(),
      kind: "note".to_string(),
      path: slot,
      message: frozen_message(count),
      target: Some(slot_of(&at.target)),
    });
  }

  /// One `rule-as-pattern` note per slot, counting the rules on text it wrote as patterns.
  fn patterned(&mut self, at: &Where) {
    let slot = slot_of(&at.source);
    if let Some(existing) = self
      .findings
      .iter_mut()
      .find(|f| f.code == "rule-as-pattern" && f.path == slot)
    {
      let n = leading_count(&existing.message) + 1;
      existing.message = patterned_message(n);
      return;
    }
    self.finding(Finding {
      code: "rule-as-pattern".to_string(),
      kind: "note".to_string(),
      path: slot,
      message: patterned_message(1),
      target: Some(slot_of(&at.target)),
    });
  }

  /// A v1–v4 generator onto the shape at its target (shape-language spec §3.4, ADR 0048), naming the
  /// built-in `pact` component's generator and its configuration: a verifier fills a request's when it
  /// sends it, as it generates a pact's (ADR 0034), and a mock a response's when it serves it. What
  /// the contract accepts is unchanged. A generator no component provides, or one at a target today's
  /// verifier does not generate, is dropped and reported: lossy, never dangerous, since it weakens what
  /// a contract can *produce*, never what it *accepts*.
  #[allow(clippy::too_many_arguments)]
  fn place_generators(
    &mut self,
    part: &mut ShapePart,
    http: &dyn HttpPart,
    generators: &Generators,
    body: Option<BodyKindShaped>,
    part_name: &str,
    source: &str,
    decl: &mut Declarations,
  ) {
    let mut placed_in_body = false;
    // A plugin's body is filled whole by its content generator, whatever its generators are called, which
    // the contract names on the body's operator (ADR 0120 decision 2).
    let content_generator = (body == Some(BodyKindShaped::Plugin))
      .then(|| {
        let context = self.plugins.as_ref()?;
        plugins::recorded_content_generator(
          &context.needs,
          &context.bridges,
          &context.pact_plugins,
          &legacy_pact::part_content_type(http).to_string(),
          generators,
        )
      })
      .flatten();
    let filled_whole = match (content_generator, part.get_mut("body")) {
      (Some(node), Some(Value::Object(shape))) => {
        shape.insert(crate::shape::fresh::GENERATOR.to_string(), node);
        true
      }
      _ => false,
    };
    let mut every: Vec<(String, String, &DocPath, &Generator)> = generators
      .categories
      .iter()
      .flat_map(|(category, generators)| {
        let category = category_name(category).to_string();
        generators
          .iter()
          .map(move |(path, generator)| (category.clone(), path.to_string(), path, generator))
      })
      .collect();
    every.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    for (category, path, key, generator) in every {
      // Where the pact holds it: a body generator under its path, a header or query one under its
      // name, and a path or status one as the category itself.
      let pointer = match category.as_str() {
        "body" => format!("{source}/generators/body/{}", escape_pointer(&path)),
        "header" | "query" | "metadata" => format!(
          "{source}/generators/{category}/{}",
          escape_pointer(key.first_field().unwrap_or(&path))
        ),
        _ => format!("{source}/generators/{category}"),
      };
      if filled_whole && category == "body" {
        continue;
      }
      let name = generator.name();
      // A plugin's field-level generator is the one its bridge contributes (ADR 0120 decision 1), handed
      // the path a pact writes, as today's verifier hands it: none for the request path or the status.
      let plugin_generator = match generator {
        Generator::Plugin { name, values } => self.plugins.as_ref().and_then(|context| {
          let at = if matches!(category.as_str(), "path" | "status") {
            ""
          } else {
            path.as_str()
          };
          plugins::recorded_field_generator(&context.bridges, &context.needs.plugins, name, values, at)
        }),
        _ => None,
      };
      if plugin_generator.is_none() && !PactGenerators::GENERATORS.contains(&name.as_str()) {
        let why = if matches!(generator, Generator::MockServerURL(..)) {
          "a MockServerURL generator writes the consumer's mock server URL, which no generator component \
           provides yet; the recorded value is kept"
            .to_string()
        } else {
          format!("no generator component provides '{name}'; the recorded value is kept")
        };
        self.finding(Finding::new("generator-dropped", "lossy", pointer, why));
        continue;
      }
      let (slot, targets) = match category.as_str() {
        "path" => ("path", vec![String::new()]),
        "status" => ("status", vec![String::new()]),
        "header" => match key.first_field() {
          Some(header) => (
            "headers",
            vec![format!(
              "/members/{}/entries/0",
              escape_pointer(&header.to_ascii_lowercase())
            )],
          ),
          None => ("headers", Vec::new()),
        },
        // A message's metadata member, by its key (ADR 0067 decision 3).
        "metadata" => match key.first_field() {
          Some(member) => ("metadata", vec![format!("/members/{}", escape_pointer(member))]),
          None => ("metadata", Vec::new()),
        },
        "query" => match key.first_field() {
          Some(name) => {
            let count = part
              .get("query")
              .and_then(|query| query.pointer(&format!("/members/{}/entries", escape_pointer(name))))
              .and_then(Value::as_array)
              .map_or(0, Vec::len);
            (
              "query",
              (0..count)
                .map(|index| format!("/members/{}/entries/{index}", escape_pointer(name)))
                .collect(),
            )
          }
          None => ("query", Vec::new()),
        },
        "body" => {
          let tokens = key.tokens();
          let shape = part.get("body").cloned().unwrap_or(Value::Null);
          let targets = match body {
            Some(BodyKindShaped::Json) => {
              let mut out = Vec::new();
              json_targets(
                &shape,
                tokens.get(1..).unwrap_or_default(),
                String::new(),
                &mut out,
              );
              out
            }
            Some(BodyKindShaped::Form) => form_target(&shape, tokens).into_iter().collect(),
            Some(BodyKindShaped::Xml) => xml_targets(&shape, tokens),
            // Today's verifier has the plugin fill one (ADR 0110 decision 7), so this one is a loss.
            Some(BodyKindShaped::Plugin) => {
              self.finding(Finding::new(
                "generator-dropped",
                "lossy",
                pointer,
                "the body is a pact plugin's, which only its content generator fills, and no loaded \
                 bridge contributes one for its type; the recorded value is kept"
                  .to_string(),
              ));
              continue;
            }
            _ => {
              self.finding(Finding::new(
                "generator-dropped",
                "lossy",
                pointer,
                "a body generator applies to a JSON, form or XML body, as today's verifier applies \
                 one, and this body is not one; it was dropped, as today's verifier ignores it"
                  .to_string(),
              ));
              continue;
            }
          };
          ("body", targets)
        }
        other => {
          self.finding(Finding::new(
            "generator-dropped",
            "lossy",
            pointer,
            format!("a generator for the '{other}' category has no slot here; it was dropped"),
          ));
          continue;
        }
      };
      let node = plugin_generator.unwrap_or_else(|| generator_node(generator));
      let mut placed = 0;
      if let Some(slot_shape) = part.get_mut(slot) {
        for target in &targets {
          if body == Some(BodyKindShaped::Xml) {
            with_xml_text(slot_shape, target);
          }
          if let Some(Value::Object(shape)) = slot_shape.pointer_mut(target)
            && shape.get("shape").and_then(Value::as_str) != Some("forbidden")
          {
            shape.insert(crate::shape::fresh::GENERATOR.to_string(), node.clone());
            placed += 1;
          }
        }
      }
      if placed == 0 {
        self.finding(Finding::new(
          "generator-dropped",
          "lossy",
          pointer,
          format!(
            "the generator's path names no value the pact's example has, or one the contract shapes as \
             a list rule's template (`{path}`); it was dropped"
          ),
        ));
      } else if slot == "body" {
        placed_in_body = true;
      }
    }
    // A request body is filled as its document, and a JSON one is read by the type the pact gives it,
    // so its evidence carries that type.
    if placed_in_body
      && part_name == "request"
      && body == Some(BodyKindShaped::Json)
      && !decl.evidence.contains_key(part_name)
      && let OptionalBody::Present(bytes, _, _) = http.body()
    {
      let content_type = legacy_pact::part_content_type(http).to_string();
      decl
        .evidence
        .insert(part_name.to_string(), octets(bytes, &content_type));
    }
  }
}

/// A generator category as a pact's `generators` member names it.
fn category_name(category: &pact_models::generators::GeneratorCategory) -> &'static str {
  use pact_models::generators::GeneratorCategory;
  match category {
    GeneratorCategory::METHOD => "method",
    GeneratorCategory::PATH => "path",
    GeneratorCategory::HEADER => "header",
    GeneratorCategory::QUERY => "query",
    GeneratorCategory::BODY => "body",
    GeneratorCategory::STATUS => "status",
    GeneratorCategory::METADATA => "metadata",
  }
}

/// A generator as a shape's `generator` member: the `pact` component's name for it and its
/// configuration, the members the pact gives it but its `type`.
fn generator_node(generator: &Generator) -> Value {
  let mut config = generator
    .to_json()
    .and_then(|json| json.as_object().cloned())
    .unwrap_or_default();
  config.remove("type");
  let mut node = json!({ "name": PactGenerators::qualified(&generator.name()) });
  if !config.is_empty() {
    node["config"] = Value::Object(config);
  }
  node
}

/// Every node of a JSON body's shape a generator's path names, as pointers into the shape: a member
/// by name, or every member for `*`; an entry by index, or every entry or an `each-like`'s template
/// for `[*]`; `optional` and `nullable` looked through. An index into an `each-like` names one element
/// where the template is every element, so it names nothing.
fn json_targets(shape: &Value, tokens: &[PathToken], at: String, out: &mut Vec<String>) {
  let operator = shape.get("shape").and_then(Value::as_str).unwrap_or_default();
  if matches!(operator, "optional" | "nullable") {
    if let Some(of) = shape.get("of") {
      json_targets(of, tokens, format!("{at}/of"), out);
    }
    return;
  }
  let Some((token, rest)) = tokens.split_first() else {
    out.push(at);
    return;
  };
  let mut each = |key: &str, child: &Value| json_targets(child, rest, format!("{at}/{key}"), out);
  match (token, operator) {
    (PathToken::Field(name), "object") => {
      if let Some(member) = shape.pointer(&format!("/members/{}", escape_pointer(name))) {
        each(&format!("members/{}", escape_pointer(name)), member);
      }
    }
    (PathToken::Star, "object") => {
      for (name, member) in shape
        .get("members")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
      {
        each(&format!("members/{}", escape_pointer(name)), member);
      }
    }
    (PathToken::Field(_) | PathToken::Star, "each-entry") => {
      if let Some(values) = shape.get("values") {
        each("values", values);
      }
    }
    (PathToken::Index(index), "array" | "contains") => {
      if let Some(entry) = shape.pointer(&format!("/entries/{index}")) {
        each(&format!("entries/{index}"), entry);
      }
    }
    (PathToken::StarIndex | PathToken::Star, "array") => {
      for (index, entry) in shape
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
      {
        each(&format!("entries/{index}"), entry);
      }
    }
    (PathToken::StarIndex | PathToken::Star, "each-like") => {
      if let Some(items) = shape.get("items") {
        each("items", items);
      }
    }
    _ => {}
  }
}

/// The value a form body's generator names (`FormUrlEncodedHandler`): `$.<name>` is the name's first
/// value, `$.<name>[i]` its `i`th.
fn form_target(shape: &Value, tokens: &[PathToken]) -> Option<String> {
  let (name, index) = match tokens {
    [PathToken::Root, PathToken::Field(name)] => (name, 0),
    [PathToken::Root, PathToken::Field(name), PathToken::Index(index)] => (name, *index),
    _ => return None,
  };
  let target = format!("/members/{}/entries/{index}", escape_pointer(name));
  shape.pointer(&target).map(|_| target)
}

/// Where `target` is an XML element's `#text` (`…/members/#text/of`, from [`xml_targets`]) and the
/// element has none, the `#text` a generator fills: optional, admitting any text, its example the
/// `#trimmed` beside it. It constrains nothing the `#trimmed` does not.
fn with_xml_text(slot_shape: &mut Value, target: &str) {
  let suffix = format!("/members/{}/of", legacy_xml::TEXT);
  let Some(element) = target.strip_suffix(&suffix) else {
    return;
  };
  let Some(Value::Object(members)) = slot_shape.pointer_mut(&format!("{element}/members")) else {
    return;
  };
  if members.contains_key(legacy_xml::TEXT) {
    return;
  }
  let example = members
    .get(legacy_xml::TRIMMED)
    .and_then(|trimmed| trimmed.get("example").or_else(|| trimmed.pointer("/of/example")))
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_string();
  members.insert(
    legacy_xml::TEXT.to_string(),
    json!({ "shape": "optional", "of": { "shape": "string", "example": example } }),
  );
}

/// The values an XML body's generator names (`XmlHandler`): its path goes element by element from the
/// root, every child of a name, and ends at an attribute (`@name`) or the text (`#text`). Names are
/// matched by local name, since ADR 0039's document keeps no prefixes.
fn xml_targets(shape: &Value, tokens: &[PathToken]) -> Vec<String> {
  let local = |name: &str| name.rsplit(':').next().unwrap_or(name).to_string();
  let fields: Vec<&str> = tokens
    .iter()
    .filter_map(|token| match token {
      PathToken::Field(name) => Some(name.as_str()),
      _ => None,
    })
    .collect();
  let Some((root, rest)) = fields.split_first() else {
    return Vec::new();
  };
  let mut current = vec![format!("/members/{}", escape_pointer(&local(root)))];
  for (position, field) in rest.iter().enumerate() {
    let last = position + 1 == rest.len();
    let mut next = Vec::new();
    for at in &current {
      let Some(element) = shape.pointer(at) else {
        continue;
      };
      let members = element.get("members").and_then(Value::as_object);
      if let Some(attribute) = field.strip_prefix('@').filter(|_| last) {
        let wanted = local(attribute);
        for key in members.into_iter().flatten().map(|(key, _)| key) {
          let name = key.strip_prefix('@').unwrap_or_default();
          let name = name.rsplit('}').next().unwrap_or(name);
          if key.starts_with('@') && name == wanted {
            next.push(format!("{at}/members/{}", escape_pointer(key)));
          }
        }
      } else if *field == legacy_xml::TEXT && last {
        // The text is compared as `#trimmed`, but the component writes `#text` when an element has
        // it, as a decoded reply does: so the generator fills a `#text` that admits any text, which
        // `with_xml_text` adds beside a `#trimmed` that can be filled.
        let trimmed = shape.pointer(&format!("{at}/members/{}", legacy_xml::TRIMMED));
        if trimmed.is_some_and(|trimmed| trimmed.get("shape").and_then(Value::as_str) != Some("forbidden")) {
          next.push(format!("{at}/members/{}/of", legacy_xml::TEXT));
        }
      } else {
        let group = format!("{at}/members/{}", escape_pointer(&local(field)));
        match shape
          .pointer(&group)
          .and_then(|group| group.get("shape"))
          .and_then(Value::as_str)
        {
          Some("each-like") => next.push(format!("{group}/items")),
          Some("array") => {
            let count = shape
              .pointer(&format!("{group}/entries"))
              .and_then(Value::as_array)
              .map_or(0, Vec::len);
            next.extend((0..count).map(|index| format!("{group}/entries/{index}")));
          }
          _ => {}
        }
      }
    }
    current = next;
  }
  // A path that stops at an element names no value.
  if rest
    .last()
    .is_none_or(|field| !field.starts_with('@') && *field != legacy_xml::TEXT)
  {
    return Vec::new();
  }
  current
}

/// A position's pointer cut back to the slot that contains it: five segments
/// (`/interactions/{i}/{part}/{slot}`) in the pact, six (`/interactions/{i}/parts/{part}/{slot}`)
/// in the contract — both are "the first four or five non-empty segments", so one rule serves.
fn slot_of(pointer: &str) -> String {
  let segments: Vec<&str> = pointer.split('/').skip(1).collect();
  // A message's slots are the message object's own members (`/interactions/{i}/contents`, ADR
  // 0067), a synchronous message's answer its first response's (`/interactions/{i}/response/0/…`).
  let keep = match (segments.get(2), segments.get(3)) {
    (Some(&"parts"), _) => 5,
    (Some(&"contents" | &"metadata"), _) => 3,
    (Some(&"response"), Some(index)) if index.parse::<usize>().is_ok() => 5,
    _ => 4,
  };
  format!(
    "/{}",
    segments.into_iter().take(keep).collect::<Vec<_>>().join("/")
  )
}

/// The count a collapsed finding's message starts with.
fn leading_count(message: &str) -> usize {
  message
    .split_whitespace()
    .next()
    .and_then(|n| n.parse::<usize>().ok())
    .unwrap_or(1)
}

fn patterned_message(count: usize) -> String {
  format!(
    "{count} number or boolean rule(s) here are on text, which v1–v4 read by parsing it, and became \
     the pattern that reading accepts. An integer's pattern also admits digits too large for a \
     64-bit integer, which v1–v4 refuse"
  )
}

fn frozen_message(count: usize) -> String {
  format!(
    "{count} position(s) here had no matching rule, so their examples became `equality` \
     constraints — which is what v1–v4 already meant by them. Loosen any that were only ever \
     illustrative"
  )
}

/// One position, in both documents a finding names: where it is in the **source pact** (the file
/// the author is looking at) and where it ended up in the **converted contract**. Carrying both
/// costs two string pushes per position and is what makes a finding navigable instead of merely
/// true (contract-file spec §8.4's `path` and `target`).
#[derive(Clone)]
struct Where {
  source: String,
  target: String,
}

impl Where {
  fn slot(at: &str, part: &str, slot: &str) -> Where {
    Where {
      source: format!("{at}/{part}/{slot}"),
      target: format!("{at}/parts/{part}/{slot}"),
    }
  }

  fn push(&self, source: &str, target: &str) -> Where {
    Where {
      source: format!("{}{source}", self.source),
      target: format!("{}{target}", self.target),
    }
  }
}

/// Where a body walk is, in the three coordinate systems it needs: the rule-lookup fragments
/// design 3.5 scores against, and the two pointers a finding reports. A walk inside a body the pact
/// holds as one string (a multipart part's) has no pointer into the pact below the body, so
/// `source` stays there.
struct BodyCtx {
  fragments: Vec<String>,
  at: Where,
  in_pact: bool,
}

impl BodyCtx {
  /// A JSON body, whose positions are positions in the pact too.
  fn root(at: &Where) -> BodyCtx {
    BodyCtx {
      fragments: vec!["$".to_string()],
      at: at.clone(),
      in_pact: true,
    }
  }

  /// A JSON document inside a body the pact holds as one string.
  fn nested(at: &Where) -> BodyCtx {
    BodyCtx {
      in_pact: false,
      ..BodyCtx::root(at)
    }
  }

  fn push(&self, fragment: String, source: &str, target: &str) -> BodyCtx {
    let mut fragments = self.fragments.clone();
    fragments.push(fragment);
    BodyCtx {
      fragments,
      at: self.at.push(if self.in_pact { source } else { "" }, target),
      in_pact: self.in_pact,
    }
  }

  fn member(&self, name: &str) -> BodyCtx {
    let escaped = escape_pointer(name);
    self.push(
      name.to_string(),
      &format!("/{escaped}"),
      &format!("/members/{escaped}"),
    )
  }

  fn index(&self, index: usize) -> BodyCtx {
    self.push(
      index.to_string(),
      &format!("/{index}"),
      &format!("/entries/{index}"),
    )
  }

  /// A position past the pact's last element, which v1–v4 compare with the pact's first.
  fn first_again(&self, index: usize) -> BodyCtx {
    self.push(index.to_string(), "/0", &format!("/entries/{index}"))
  }

  /// The template element inside a rule-driven array: the synthetic `"0"` fragment design 3.5 uses
  /// for the same purpose — it scores identically to any real index against a `[*]` rule token.
  /// In the contract it is the `each-like`'s single `items` shape, not an entry.
  fn template_item(&self) -> BodyCtx {
    self.push("0".to_string(), "/0", "/items")
  }

  fn entry_value(&self) -> BodyCtx {
    self.push("*".to_string(), "/*", "/values")
  }

  /// An `each-entry`'s values, converted from the member `name`: rules are looked up at its key.
  fn entry_sample(&self, name: &str) -> BodyCtx {
    self.push(name.to_string(), &format!("/{}", escape_pointer(name)), "/values")
  }
}

/// An XML walk's rules, and whether its elements are closed (a request's).
struct XmlCtx<'a> {
  rules: Option<&'a MatchingRuleCategory>,
  closed: bool,
}

/// Whether a value is text, which v1–v4 read against a number or boolean rule by parsing it
/// (`legacy:parses-as`, ADR 0039 decision 5): a path, a header, a query or form value, an XML
/// attribute or text, a multipart field, a whole text body. A value of a JSON body or of a message's metadata
/// is not, even when it is a string (ADR 0145).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Text {
  Yes,
  No,
}

impl Text {
  fn of(example: &Value) -> Text {
    if example.is_string() { Text::Yes } else { Text::No }
  }
}

/// A body converted (staged plan S1.25): its shape, and what the interaction must say for it to be
/// read as the pact's verification reads it.
struct ConvertedBody {
  shape: Value,
  /// Which document the shape is over, which says where a body generator's path lands.
  kind: BodyKindShaped,
  /// Its type, for `content-types` (contract-file spec §5.5): a body a built-in component reads.
  declared: Option<String>,
  /// That component, for `requires` (§7).
  component: Option<&'static str>,
  /// The pact's octets, as the variant's evidence, for a declared body.
  evidence: Option<SlotValue>,
  /// The type a reply's must agree with, for a body with content: the pact's, unless it has a
  /// wildcard (`legacy:body-type`).
  checked_type: Option<String>,
  /// Whether the pact's own octets, sent with no type, are detected as one that agrees with
  /// `checked_type` (staged plan S1.42).
  unlabelled: bool,
}

/// A shape whose example is the base64 of octets, saying so (shape spec §2.2).
fn as_octets(mut shape: Value) -> Value {
  if shape.get("example").is_some() {
    shape["encoded"] = json!("base64");
  }
  shape
}

/// What a contract says of a reply with no type, for a finding about the check of its type.
fn unlabelled_reply(admitted: bool) -> &'static str {
  if admitted {
    "v1–v4 hold one with no type to the type its content is detected as; the contract admits any"
  } else {
    "v1–v4 hold one with no type to the type its content is detected as, which for the pact's own body \
     is another, so the contract requires the type"
  }
}

impl ConvertedBody {
  fn of(shape: Value, kind: BodyKindShaped) -> ConvertedBody {
    ConvertedBody {
      shape,
      kind,
      declared: None,
      component: None,
      evidence: None,
      checked_type: None,
      unlabelled: true,
    }
  }

  /// JSON is the content component every engine is built with, which an undeclared slot already
  /// assumes, so a JSON body's declaration needs no requirement.
  fn requiring_nothing(self) -> ConvertedBody {
    ConvertedBody {
      component: None,
      ..self
    }
  }

  fn declared(
    shape: Value,
    content_type: &str,
    component: &'static str,
    kind: BodyKindShaped,
  ) -> ConvertedBody {
    ConvertedBody {
      declared: Some(content_type.to_string()),
      component: Some(component),
      ..ConvertedBody::of(shape, kind)
    }
  }
}

/// Which document a converted body's shape is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyKindShaped {
  Json,
  Text,
  Bytes,
  Form,
  Xml,
  Multipart,
  /// The plugin's, which no shape looks inside.
  Plugin,
  Empty,
}

/// What an interaction declares beside its parts: its slots' content types and the components it
/// needs, and the recorded body values that replace the generic ones.
#[derive(Default)]
struct Declarations {
  content_types: ContentTypes,
  requires: Vec<Requirement>,
  evidence: BTreeMap<String, SlotValue>,
}

impl Declarations {
  fn require(&mut self, component: &str) {
    if !self.requires.iter().any(|r| r.component == component) {
      self.requires.push(Requirement {
        component: component.to_string(),
        min_version: None,
      });
    }
  }

  fn body(&mut self, part: &str, body: &ConvertedBody) {
    if let Some(declared) = &body.declared {
      self
        .content_types
        .entry(part.to_string())
        .or_default()
        .insert("body".to_string(), declared.clone());
    }
    if let Some(component) = body.component {
      self.require(&format!("content/{component}"));
    }
    if let Some(evidence) = &body.evidence {
      self.evidence.insert(part.to_string(), evidence.clone());
    }
  }

  fn record_evidence(&self, values: &mut Parts) {
    for (part, evidence) in &self.evidence {
      if let Some(slots) = values.get_mut(part) {
        slots.insert("body".to_string(), evidence.clone());
      }
    }
  }
}

/// A body's octets as recorded evidence (contract-file spec §5.3): text when they are UTF-8, so a
/// reader sees the pact's example, base64 otherwise, with the pact's type. A verifier sends either
/// as it stands, so the provider gets the bytes the pact's verification sends.
fn octets(bytes: &[u8], content_type: &str) -> SlotValue {
  let (content, encoded) = match std::str::from_utf8(bytes) {
    Ok(text) => (Value::String(text.to_string()), "text"),
    Err(_) => (Value::String(BASE64.encode(bytes)), "base64"),
  };
  SlotValue {
    content,
    encoded: Some(encoded.to_string()),
    content_type: Some(content_type.to_string()),
  }
}

/// A multipart type without its `boundary`: the boundary is the octets' own, and a reply's is read
/// from its own label (ADR 0047).
fn without_boundary(content_type: &str) -> String {
  content_type
    .split(';')
    .map(str::trim)
    .filter(|segment| {
      !segment
        .split_once('=')
        .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case("boundary"))
    })
    .collect::<Vec<_>>()
    .join("; ")
}

const OPENED_MEMBERS: &str = "members";
const OPENED_NAMES: &str = "names";
const OPENED_XML: &str = "attributes and child elements";
const OPENED_CHILDREN: &str = "child elements";

/// Whether a rule only asks for a value of the example's kind: on text, any text.
fn is_type_rule(rule: &MatchingRule) -> bool {
  matches!(
    rule,
    MatchingRule::Type | MatchingRule::MinType(_) | MatchingRule::MaxType(_) | MatchingRule::MinMaxType(_, _)
  )
}

/// Text an unsigned 64-bit integer parses from, as `legacy:parses-as` reads `integer`: digits, with an
/// optional `+`. Larger values are admitted too.
const INTEGER_TEXT: &str = r"^\+?[0-9]+$";

/// Text a 64-bit float parses from, as `legacy:parses-as` reads `number` and `decimal`: Rust's
/// `f64::from_str` grammar.
const NUMBER_TEXT: &str =
  r"^[+-]?(?:(?i:inf|infinity|nan)|(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?)$";

const BOOLEAN_TEXT: &str = "^(?:true|false)$";

/// The pattern a number or boolean rule on text becomes (`legacy:parses-as`).
fn text_pattern(rule: &MatchingRule) -> Option<&'static str> {
  match rule {
    MatchingRule::Integer => Some(INTEGER_TEXT),
    MatchingRule::Number | MatchingRule::Decimal => Some(NUMBER_TEXT),
    MatchingRule::Boolean => Some(BOOLEAN_TEXT),
    _ => None,
  }
}

/// A `Content-Type` value as `http:media-type` (ADR 0071): its `type` and its example are the pact's.
fn media_type_shape(value: &str) -> Value {
  json!({ "shape": MEDIA_TYPE, "type": value, "example": value })
}

/// Whether `http:media-type` reads `value` as a media type: a type and a subtype, neither empty.
/// An `Accept` that is not one (`alligators`) stays its text, as v1–v4 compare it.
fn is_media_type(value: &str) -> bool {
  let essence = value.split(';').next().unwrap_or_default();
  essence
    .split_once('/')
    .is_some_and(|(main, sub)| !main.trim().is_empty() && !sub.trim().is_empty())
}

/// A pattern for a `Content-Type` that `legacy:body-type` finds agrees with `expected`: the same type
/// and subtype, in any case, or with no parameters in `expected`, that subtype with any `+suffix` or
/// none, or a suffix type whose suffix is its subtype (`application/hal+json` for `application/json`),
/// and any parameters; with parameters in `expected`, exactly those, in any order, the names and a charset
/// in any case. `application/xml` and `text/xml` are one type. A label with no `/`, or a wildcard, also
/// agrees, and the pattern does not admit it. `None` when every label agrees.
fn media_type_pattern(expected: &str) -> Option<String> {
  let mut segments = expected.split(';').map(str::trim);
  let base = segments.next()?.to_ascii_lowercase();
  let (main, sub) = base.split_once('/')?;
  if main == "*" || sub == "*" {
    return None;
  }
  let mut params: Vec<(String, String)> = segments
    .filter_map(|segment| segment.split_once('='))
    .map(|(name, value)| {
      (
        name.trim().to_ascii_lowercase(),
        value.trim().trim_matches('"').to_string(),
      )
    })
    .collect();
  let main = if sub == "xml" && matches!(main, "application" | "text") {
    "application|text".to_string()
  } else {
    regex::escape(main)
  };
  let start = format!(r"^\s*(?i:{main})/");
  let sub_pattern = format!("(?i:{})", regex::escape(sub));
  if params.is_empty() {
    let stem = sub.rsplit_once('+').map_or(sub, |(stem, _)| stem);
    let stem = format!(r"(?i:{})(?:\+[^;+]*)?", regex::escape(stem));
    let subs = if sub.contains('+') {
      stem
    } else {
      format!(r"(?:{stem}|[^;]*\+{sub_pattern})")
    };
    return Some(format!(r"{start}{subs}\s*(?:;.*)?$"));
  }
  params.sort();
  // A segment with no `=` is no parameter, and is ignored.
  let other = r"(?:;[^;=]*)*";
  let orders = if params.len() <= 4 {
    permutations(&params)
  } else {
    vec![params.clone()]
  };
  let mut alternatives: Vec<String> = orders
    .iter()
    .map(|order| {
      order
        .iter()
        .map(|(name, value)| {
          let value = match name.as_str() {
            "charset" => format!("(?i:{})", regex::escape(value)),
            _ => regex::escape(value),
          };
          format!(r#";\s*(?i:{})\s*=\s*"*{value}"*\s*{other}"#, regex::escape(name))
        })
        .collect::<String>()
    })
    .collect();
  alternatives.dedup();
  let alternatives = if alternatives.len() == 1 {
    alternatives.remove(0)
  } else {
    format!("(?:{})", alternatives.join("|"))
  };
  Some(format!(r"{start}{sub_pattern}\s*{other}{alternatives}$"))
}

/// Every order of `items`, in order of the first item, then the second.
fn permutations(items: &[(String, String)]) -> Vec<Vec<(String, String)>> {
  if items.len() <= 1 {
    return vec![items.to_vec()];
  }
  let mut orders = Vec::new();
  for (index, item) in items.iter().enumerate() {
    let mut rest = items.to_vec();
    rest.remove(index);
    for mut order in permutations(&rest) {
      order.insert(0, item.clone());
      if !orders.contains(&order) {
        orders.push(order);
      }
    }
  }
  orders
}

fn escape_pointer(segment: &str) -> String {
  segment.replace('~', "~0").replace('/', "~1")
}

/// `min`/`max`/`minmax` on a collection become `each-like`'s own cardinality (spec §8.2). A bare
/// `type` on an array says "every element is like the template" with no bound, which v1–v4 read as
/// any length, so it is `min: 0` (ADR 0079 decision 3).
/// A list's rules are all required, unless they are alternatives, of which the first survives.
fn cardinality(list: &RuleList) -> (usize, Option<usize>) {
  match list.rule_logic {
    RuleLogic::And => size_bounds(&list.rules),
    RuleLogic::Or => size_bounds(&list.rules[..list.rules.len().min(1)]),
  }
}

/// The sizes that satisfy every one of these rules, `notEmpty` asking for one at least.
fn size_bounds(rules: &[MatchingRule]) -> (usize, Option<usize>) {
  rules.iter().fold((0, None), |(min, max), rule| {
    let (least, most) = match rule {
      MatchingRule::MinType(least) => (*least, None),
      MatchingRule::MaxType(most) => (0, Some(*most)),
      MatchingRule::MinMaxType(least, most) => (*least, Some(*most)),
      MatchingRule::NotEmpty => (1, None),
      _ => (0, None),
    };
    (min.max(least), max.into_iter().chain(most).min())
  })
}

/// A rule about how many entries a collection has.
fn is_size_rule(rule: &MatchingRule) -> bool {
  matches!(
    rule,
    MatchingRule::MinType(_)
      | MatchingRule::MaxType(_)
      | MatchingRule::MinMaxType(_, _)
      | MatchingRule::NotEmpty
  )
}

/// A rule that, cascaded to a value, holds it to its example's kind.
fn type_example(rule: &MatchingRule) -> bool {
  matches!(
    rule,
    MatchingRule::Type | MatchingRule::MinType(_) | MatchingRule::MaxType(_) | MatchingRule::MinMaxType(_, _)
  )
}

/// A rule that already says what kind of value it admits, so a `type` rule beside it adds nothing. A
/// `regex`, like the other rules read from a value's text, admits a number written as the text it wants.
fn says_kind(rule: &MatchingRule) -> bool {
  type_example(rule)
    || matches!(
      rule,
      MatchingRule::Equality
        | MatchingRule::Number
        | MatchingRule::Integer
        | MatchingRule::Decimal
        | MatchingRule::Boolean
        | MatchingRule::Null
    )
}

/// `more` after `rules`, none twice, as `eachValue`'s own rules are merged (ADR 0107).
fn extend_unique(rules: &mut Vec<MatchingRule>, more: Vec<MatchingRule>) {
  for rule in more {
    if !rules.contains(&rule) {
      rules.push(rule);
    }
  }
}

/// The first rule `pact_models` read as a plugin's (ADR 0073), by its name and configuration.
fn plugin_rule(list: &RuleList) -> Option<(&str, &Value)> {
  list.rules.iter().find_map(|rule| match rule {
    MatchingRule::Plugin { name, values } => Some((name.as_str(), values)),
    _ => None,
  })
}

/// An OR's alternatives without the rules `pact_models` read as a plugin's, when any other is left.
/// Today's verifier fails such a rule wherever it is applied, so as an alternative it never matches
/// and decides nothing (ADR 0073). An AND of one, or an OR of nothing else, is left whole.
fn without_unmatched_alternatives(list: RuleList) -> RuleList {
  let is_plugin = |rule: &MatchingRule| matches!(rule, MatchingRule::Plugin { .. });
  if list.rule_logic != RuleLogic::Or || list.rules.iter().all(is_plugin) {
    return list;
  }
  RuleList {
    rules: list.rules.into_iter().filter(|rule| !is_plugin(rule)).collect(),
    ..list
  }
}

/// What a rule about text admits by its JSON text that the shape it becomes does not ([`map_rule`]), and
/// what that shape requires instead: `None` for any other rule, and for one that admits nothing more.
///
/// A pattern is tried on `null` and on lists and objects small enough that one admitting any would
/// admit one of them. A date or time is written as a number only when its format is all digits, which the
/// pact's example shows.
fn admitted_as_text(rule: &MatchingRule, example: &Value) -> Option<(String, &'static str)> {
  match rule {
    MatchingRule::Regex(pattern) => {
      let pattern = regex::Regex::new(&anchored_pattern(pattern)).ok()?;
      let kinds: Vec<&str> = [
        ("null", &["null"][..]),
        ("a list", &["[]", "[1]", r#"["a"]"#]),
        ("an object", &["{}", r#"{"a":1}"#, r#"{"a":"a"}"#]),
      ]
      .into_iter()
      .filter(|(_, texts)| texts.iter().any(|text| pattern.is_match(text)))
      .map(|(kind, _)| kind)
      .collect();
      (!kinds.is_empty()).then(|| (kinds.join(" or "), "text, a number or a boolean"))
    }
    MatchingRule::Include(_) => Some(("any other value whose text has it".to_string(), "text")),
    MatchingRule::Date(_) | MatchingRule::Time(_) | MatchingRule::Timestamp(_) => {
      let digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
      (example.is_number() || example.as_str().is_some_and(digits)).then(|| ("a number".to_string(), "text"))
    }
    _ => None,
  }
}

/// Contract-file spec §8.2's table, row by row. `None` means no shape equivalent — the caller
/// turns that into a `rule-unmapped` finding, never a silent guess.
fn map_rule(rule: &MatchingRule, example: &Value) -> Option<Value> {
  let shape = match rule {
    MatchingRule::Equality => json!({ "shape": "equality", "example": example }),
    MatchingRule::Type
    | MatchingRule::MinType(_)
    | MatchingRule::MaxType(_)
    | MatchingRule::MinMaxType(_, _) => {
      json!({ "shape": "type", "example": example })
    }
    // Anchored, so the contract keeps the pact's verdicts: a pact's regex matches the whole value,
    // a shape's matches anywhere (S1.18).
    MatchingRule::Regex(pattern) => json!({
      "shape": "regex",
      "pattern": anchored_pattern(pattern),
      "example": example
    }),
    MatchingRule::Include(substring) => {
      json!({ "shape": "include", "substring": substring, "example": example })
    }
    MatchingRule::Number => json!({ "shape": "number", "example": example }),
    MatchingRule::Integer => json!({ "shape": "integer", "example": example }),
    MatchingRule::Decimal => json!({ "shape": "decimal", "example": example }),
    // A JSON string v1–v4 read as a boolean (ADR 0145): `regex` reads a boolean's text too.
    MatchingRule::Boolean if matches!(example.as_str(), Some("true" | "false")) => {
      json!({ "shape": "regex", "pattern": BOOLEAN_TEXT, "example": example })
    }
    MatchingRule::Boolean => json!({ "shape": "boolean", "example": example }),
    MatchingRule::Null => json!({ "shape": "null", "example": example }),
    MatchingRule::NotEmpty => json!({ "shape": "not-empty", "example": example }),
    MatchingRule::Semver => json!({ "shape": "semver", "example": example }),
    MatchingRule::ContentType(content_type) => {
      json!({ "shape": "content-type", "content-type": content_type, "example": example })
    }
    // Format strings carry across character for character: the shape language's pattern
    // vocabulary is the same `DateTimeFormatter` subset v3/v4 already use (shape spec §4.2).
    MatchingRule::Timestamp(format) => temporal("datetime", format, example),
    MatchingRule::Date(format) => temporal("date", format, example),
    MatchingRule::Time(format) => temporal("time", format, example),
    _ => return None,
  };
  Some(shape)
}

fn temporal(operator: &str, format: &str, example: &Value) -> Value {
  let mut shape = json!({ "shape": operator, "example": example });
  if !format.is_empty() {
    shape["format"] = json!(format);
  }
  shape
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::plan::{CapturedValues, Node, Plan, Status};

  /// A `boolean` rule admits a JSON string `true` (ADR 0145): one whose example is that string keeps it.
  #[test]
  fn a_boolean_rule_on_text_is_the_pattern_of_a_boolean() {
    let shape = map_rule(&MatchingRule::Boolean, &json!("true")).unwrap();
    assert_eq!(
      shape,
      json!({ "shape": "regex", "pattern": BOOLEAN_TEXT, "example": "true" })
    );
    let shape = map_rule(&MatchingRule::Boolean, &json!(true)).unwrap();
    assert_eq!(shape["shape"], "boolean");
  }

  #[rstest::rstest]
  #[case::anything(MatchingRule::Regex(".*".into()), "x", Some("null or a list or an object"))]
  #[case::a_word(MatchingRule::Regex("[a-z]+".into()), "x", Some("null"))]
  #[case::a_date_pattern(MatchingRule::Regex(r"\d{4}-\d\d".into()), "2026-01", None)]
  #[case::digits(MatchingRule::Regex(r"\d+".into()), "7", None)]
  #[case::include(MatchingRule::Include("a".into()), "a", Some("any other value whose text has it"))]
  #[case::a_year(MatchingRule::Date("yyyy".into()), "2026", Some("a number"))]
  #[case::a_date(MatchingRule::Date("yyyy-MM-dd".into()), "2026-01-31", None)]
  #[case::another_rule(MatchingRule::Type, "x", None)]
  fn what_a_rule_about_text_admits_besides_is_reported(
    #[case] rule: MatchingRule,
    #[case] example: &str,
    #[case] besides: Option<&str>,
  ) {
    let admitted = admitted_as_text(&rule, &json!(example));
    assert_eq!(admitted.as_ref().map(|(kinds, _)| kinds.as_str()), besides);
  }

  fn passes(node: Node) -> bool {
    let plan = Plan {
      grammar: plan::GRAMMAR_VERSION,
      root: Node::container(None, vec![node]),
      variant: None,
    };
    plan::outcome(&plan::execute(&plan, &CapturedValues::new())).0 == Status::Matched
  }

  fn matches(pattern: &str, text: &str) -> bool {
    regex::Regex::new(pattern)
      .expect("a valid pattern")
      .is_match(text)
  }

  /// The text patterns accept what `legacy:parses-as` does, an integer too large for 64 bits aside.
  #[test]
  fn a_text_pattern_accepts_what_the_text_parses_as() {
    for text in [
      "0",
      "17",
      "+17",
      "-17",
      "007",
      "1.5",
      "1.",
      ".5",
      ".",
      "-.5",
      "1e5",
      "1E-5",
      "1e",
      "e5",
      "inf",
      "-Infinity",
      "NaN",
      "nan1",
      "1_000",
      " 1",
      "1 ",
      "",
      "0x1f",
      "1,5",
      "+",
      "true",
      "True",
      "false",
    ] {
      let parses = |kind: &str| {
        passes(Node::action(
          "legacy:parses-as",
          vec![
            Node::value(Literal::string(text)),
            Node::value(Literal::string(kind)),
          ],
        ))
      };
      assert_eq!(
        matches(INTEGER_TEXT, text),
        parses("integer"),
        "integer: {text:?}"
      );
      assert_eq!(matches(NUMBER_TEXT, text), parses("number"), "number: {text:?}");
      assert_eq!(
        matches(BOOLEAN_TEXT, text),
        parses("boolean"),
        "boolean: {text:?}"
      );
    }
    assert!(
      matches(INTEGER_TEXT, "99999999999999999999"),
      "the one difference"
    );
  }

  /// The `Content-Type` pattern admits what `legacy:body-type` does for every label that is a type
  /// with no wildcard; the rest it refuses, and `legacy:body-type` admits.
  #[test]
  fn a_body_type_pattern_admits_what_the_body_type_check_does() {
    let mains = ["text", "TEXT", "application", "image", "*", ""];
    let subs = [
      "plain",
      "Plain",
      "vnd.x+plain",
      "plain+x",
      "x+plain+y",
      "hal",
      "hal+json",
      "hal+x",
      "xml",
      "atom+xml",
      "json",
      "*",
      "plainer",
    ];
    let params = [
      "",
      "; charset=utf-8",
      ";charset=\"utf-8\"",
      "; CHARSET=utf-8 ",
      "; charset=UTF-8",
      "; a=1; charset=utf-8",
      "; charset=utf-8; a=1",
      "; charset=UTF-8; a=B",
      "; charset=UTF-8; a=b",
      "; junk",
      "; charset = utf-8",
      "; charset=utf-8; charset=utf-8",
      ";",
    ];
    let expected = [
      "text/plain",
      "text/plain;charset=utf-8",
      "application/hal+json",
      "application/json",
      "application/xml",
      "text/xml",
      "text/xml;charset=utf-8",
      "text/plain;charset=utf-8;a=1",
      "text/plain;charset=Utf-8;a=B",
    ];
    for expected in expected {
      let pattern = media_type_pattern(expected).expect("a type with no wildcard has a pattern");
      for main in mains {
        for sub in subs {
          for param in params {
            for (lead, trail) in [("", ""), ("  ", " ")] {
              let label = if main.is_empty() {
                format!("{lead}{sub}{trail}{param}")
              } else {
                format!("{lead}{main}/{sub}{trail}{param}")
              };
              let agrees = passes(Node::action(
                "legacy:body-type",
                vec![
                  Node::value(Literal::string(&label)),
                  Node::value(Literal::string(expected)),
                ],
              ));
              let base = label.split(';').next().unwrap_or_default().trim();
              let typed = base.split_once('/').is_some_and(|(m, s)| m != "*" && s != "*");
              if typed {
                assert_eq!(matches(&pattern, &label), agrees, "{expected} against {label:?}");
              } else {
                assert!(
                  agrees && !matches(&pattern, &label),
                  "{expected} against {label:?}"
                );
              }
            }
          }
        }
      }
    }
    assert_eq!(media_type_pattern("*/*"), None);
    assert_eq!(media_type_pattern("text/*"), None);
  }
}
