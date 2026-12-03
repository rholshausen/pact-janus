//! What a scope's components contribute to a plan beyond decoding: the actions a content component
//! substitutes for value operators under its content type (component-interfaces spec §6.3, ADR 0100),
//! and the component actions plans name, run by `matcher/apply` (§7.1).
//!
//! A slot's substitution comes from the declared component that decodes it, from the handshake it
//! loaded with, so it was checked when the component loaded. The engine compiles every slot itself,
//! pinning included, and only the value operators' actions are the component's. When an interaction
//! arrives, that component is asked `content/compile` for its slots, which lets it refuse a shape it
//! cannot carry (`compile-failed`). An in-tree component is asked the same by the scope.
//!
//! An in-tree matcher's actions are run as a declared one's are (ADR 0057): the built-in HTTP
//! component's `http:status-class` is one.

use crate::common::ContentTypes;
use crate::component::{
  Apply, Compile, ComponentError, ContentComponent, ContentSubstitutions, Generate, GenerateResult,
  GeneratorComponent, MatcherComponent, PactGenerators, Resolved, Unavailable, media_type_matches,
};
use crate::contract::{ShapePart, SlotValue};
use crate::interaction_spec::InteractionSpec;
use crate::plan::{
  self, ActionApplier, Assignment, NodeResult, Plan, RuntimeValue, SlotSubstitutions, Substitution,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
struct Contributor {
  name: String,
  content: Option<Arc<dyn ContentComponent>>,
  matcher: Option<Arc<dyn MatcherComponent>>,
  actions: Vec<String>,
  substitutions: Vec<ContentSubstitutions>,
  /// What its handshake says of each operator's comparability (spec §7.5).
  comparabilities: BTreeMap<String, crate::component::Comparability>,
  /// The generators a declared component's handshake contributes (ADR 0119).
  generators: Vec<String>,
  /// The facet of each operator whose handshake entry declares one (ADR 0119).
  facets: BTreeMap<String, String>,
  /// Its handshake `capabilities`, unread here (ADR 0110 decision 4).
  capabilities: Value,
}

#[derive(Default)]
pub(crate) struct Contributions {
  contributors: Vec<Contributor>,
}

impl Contributions {
  /// The declared components, then the embedding's built-ins. A name is unique across both (spec §2.4),
  /// so the order decides nothing. A built-in is read from its handshake as a declared component is (ADR
  /// 0122 decision 3), but for its content, which the engine decodes through its own registry and never
  /// asks to compile a declared slot.
  pub fn from_resolved(resolved: &[Resolved], built_ins: &[Resolved]) -> Contributions {
    let contributor = |component: &Resolved, content: bool| Contributor {
      name: component.name.clone(),
      content: if content { component.content.clone() } else { None },
      matcher: component.matcher.clone(),
      actions: component.actions.clone(),
      substitutions: component.substitutions.clone(),
      comparabilities: component.comparabilities.clone(),
      generators: component.generators.clone(),
      facets: component.facets.clone(),
      capabilities: component.capabilities.clone(),
    };
    let declared = resolved.iter().map(|component| contributor(component, true));
    let built_in = built_ins.iter().map(|component| contributor(component, false));
    Contributions {
      contributors: declared.chain(built_in).collect(),
    }
  }

  /// These contributions and `more`'s: components a run loaded after its scope was resolved (ADR 0110
  /// decision 6). Matchers only, since nothing decodes a run's slots that its scope did not.
  pub fn with_declared(&self, more: &[Resolved]) -> Contributions {
    let added = more.iter().map(|component| Contributor {
      name: component.name.clone(),
      content: None,
      matcher: component.matcher.clone(),
      actions: component.actions.clone(),
      substitutions: Vec::new(),
      comparabilities: component.comparabilities.clone(),
      generators: component.generators.clone(),
      facets: component.facets.clone(),
      capabilities: component.capabilities.clone(),
    });
    Contributions {
      contributors: added.chain(self.contributors.iter().cloned()).collect(),
    }
  }

  /// Each declared component's name and handshake capabilities, which the legacy layer reads a pact plugin
  /// bridge's from (ADR 0110 decision 4).
  pub fn capabilities(&self) -> impl Iterator<Item = (&str, &Value)> {
    self
      .contributors
      .iter()
      .filter(|c| !c.capabilities.is_null())
      .map(|c| (c.name.as_str(), &c.capabilities))
  }

  /// The declared component that decodes `media_type`: the first that handles it, as the scope's
  /// registry routes it.
  fn decoder(&self, media_type: &str) -> Option<&Contributor> {
    self.contributors.iter().find(|c| {
      c.content
        .as_ref()
        .is_some_and(|content| content.handles(media_type))
    })
  }

  /// Whether a declared component decodes `media_type`, and so is asked to compile its slots here.
  pub fn claims(&self, media_type: &str) -> bool {
    self.decoder(media_type).is_some()
  }

  /// Checked when an interaction arrives, beside its requirements: each declared slot a declared
  /// component decodes is offered to it with its shape, and a refusal is `component-unavailable`
  /// with `reason: compile-failed`, naming the component (spec §6.3).
  ///
  /// Each `compile` is given `schemas`, what the interaction recorded, and what it answers is returned
  /// for an interaction being added to record (ADR 0123).
  pub fn check(
    &self,
    content_types: Option<&ContentTypes>,
    parts: &BTreeMap<String, ShapePart>,
    schemas: &[SlotValue],
  ) -> Result<Vec<SlotValue>, Unavailable> {
    let mut answered = Vec::new();
    for (part, slots) in content_types.into_iter().flatten() {
      for (slot, media_type) in slots {
        let Some(contributor) = self.decoder(media_type) else {
          continue;
        };
        let Some(shape) = parts.get(part).and_then(|slots| slots.get(slot)) else {
          continue;
        };
        let content = contributor.content.as_ref().expect("found by its content");
        let compiled = content
          .compile(Compile {
            schemas: schemas.to_vec(),
            ..Compile::of(media_type.clone(), shape.clone(), format!("$.{part}.{slot}"))
          })
          .map_err(|error| Unavailable {
            component: contributor.name.clone(),
            message: format!(
              "component '{}' cannot carry the shape of '{part}.{slot}' as '{media_type}': {}",
              contributor.name, error.message
            ),
            details: json!({ "component": contributor.name, "reason": "compile-failed",
                             "slot": format!("{part}.{slot}"), "error": error }),
          })?;
        answered.extend(compiled.schemas);
      }
    }
    Ok(answered)
  }

  /// Each declared slot's substitution (ADR 0100): what its decoding component's first
  /// `content-types` entry that matches the slot's type substitutes.
  fn substitutions(&self, content_types: Option<&ContentTypes>) -> SlotSubstitutions {
    let mut substitutions = SlotSubstitutions::new();
    for (part, slots) in content_types.into_iter().flatten() {
      for (slot, media_type) in slots {
        let Some(contributor) = self.decoder(media_type) else {
          continue;
        };
        let Some(entry) = contributor
          .substitutions
          .iter()
          .find(|entry| media_type_matches(&entry.media_type, media_type))
        else {
          continue;
        };
        substitutions.insert(
          (part.clone(), slot.clone()),
          Substitution {
            component: contributor.name.clone(),
            content_type: media_type.clone(),
            operators: entry.operators.clone(),
          },
        );
      }
    }
    substitutions
  }

  /// The plan for `spec` under `assignment`, each declared slot's value operators compiled to its
  /// content component's actions where it substitutes them.
  pub fn compile(&self, spec: &InteractionSpec, assignment: &Assignment, variant: Option<&str>) -> Plan {
    plan::compile_substituted(
      spec,
      assignment,
      variant,
      &self.substitutions(spec.content_types.as_ref()),
    )
  }
}

/// What runs the built-ins' actions when a plan reaches one, as a run's scope does (ADR 0057): for a
/// caller that executes plans outside a session, such as the golden corpus.
pub fn in_tree_actions(built_ins: &[Resolved]) -> impl crate::subsumption::OperatorComparer + use<> {
  Contributions::from_resolved(&[], built_ins)
}

/// A scope's contributions, with `content` decoding what a selector names (ADR 0090 decision 2): what
/// `subsumption/check` runs a selector with and asks about component operators. The scope's are the
/// components a check was given (ADR 0102) and the embedding's own matchers.
pub(crate) fn check_components<'a>(
  operators: Arc<Contributions>,
  content: &'a dyn ContentComponent,
) -> impl crate::subsumption::OperatorComparer + use<'a> {
  CheckComponents { operators, content }
}

struct CheckComponents<'a> {
  operators: Arc<Contributions>,
  content: &'a dyn ContentComponent,
}

impl ActionApplier for CheckComponents<'_> {
  fn apply(&self, action: &str, arguments: &[RuntimeValue], path: Option<&str>) -> Option<plan::NodeResult> {
    self.operators.apply(action, arguments, path)
  }
}

impl crate::subsumption::OperatorComparer for CheckComponents<'_> {
  fn comparability(&self, operator: &str) -> crate::component::Comparability {
    self.operators.comparability(operator)
  }

  fn compare(
    &self,
    operator: &str,
    provider: &serde_json::Value,
    consumer: &serde_json::Value,
  ) -> Option<(crate::subsumption::Verdict, Option<String>)> {
    self.operators.compare(operator, provider, consumer)
  }

  fn prefix(&self, operator: &str, node: &serde_json::Value) -> Option<String> {
    self.operators.prefix(operator, node)
  }

  fn content(&self) -> Option<&dyn ContentComponent> {
    Some(self.content)
  }
}

/// `generator/generate` (spec §7.3, ADR 0119 decision 1): the component's whose handshake contributes
/// it, `pact`'s among the built-ins (ADR 0122 decision 3).
impl GeneratorComponent for Contributions {
  fn generate(&self, req: Generate) -> Result<GenerateResult, ComponentError> {
    self
      .contributors
      .iter()
      .find(|contributor| contributor.generators.contains(&req.generator))
      .and_then(|contributor| contributor.matcher.as_ref())
      .ok_or_else(|| ComponentError::unknown_generator(&req.generator))?
      .generate(req)
  }
}

/// `matcher/variant-space` (spec §7.4, ADR 0119 decision 3), for the operators whose handshake declares a
/// facet.
impl crate::shape::facets::FacetSource for Contributions {
  fn facet(&self, operator: &str) -> Option<&str> {
    let facet = self.contributor_of(operator)?.facets.get(operator)?;
    Some(facet.as_str())
  }

  fn dimensions(&self, operator: &str, node: &Value, path: &str) -> Result<Vec<Value>, ComponentError> {
    let matcher = self
      .matcher_for(operator)
      .ok_or_else(|| ComponentError::operation_unsupported("matcher/variant-space"))?;
    let answer = matcher.variant_space(crate::component::VariantSpaceOf {
      operator: operator.to_string(),
      node: node.clone(),
      path: path.to_string(),
    })?;
    Ok(answer.dimensions)
  }
}

/// Whether the engine's own `pact` component answers for `generator`.
fn is_builtin(generator: &str) -> bool {
  generator
    .split_once(':')
    .is_some_and(|(namespace, _)| namespace == PactGenerators::NAME)
}

impl Contributions {
  /// Whether a value `generator` produced for `node`, at the dimension path `at`, is one its shape
  /// admits under `assignment` (ADR 0119 decision 2). Neither the engine's own generators nor a pact
  /// plugin bridge's are checked (ADR 0120 decision 5). It is in a document its slot has not been encoded
  /// from, so it may be in the shape's own form or in the one the slot's content decodes to: either
  /// reading's plan may admit it. The engine's own generators are not checked. `contributed` is what
  /// `facets::resolve` found for the interaction, so no component is asked for its dimensions again.
  #[allow(clippy::too_many_arguments)]
  pub fn check_generated(
    &self,
    generator: &str,
    node: &Value,
    at: &str,
    value: &RuntimeValue,
    assignment: &Assignment,
    contributed: &[crate::shape::facets::Contributed],
    content_types: &ContentTypes,
  ) -> Result<(), String> {
    if is_builtin(generator) || self.is_bridges(generator) {
      return Ok(());
    }
    let mut shape =
      crate::shape::parse(node, "").map_err(|_| "its node's shape cannot be read".to_string())?;
    crate::shape::facets::restore(&mut shape, at, contributed);
    let substitutions = self.substitutions(Some(content_types));
    let substitution = substitutions
      .iter()
      .find(|((part, slot), _)| {
        let root = crate::shape::path::root(part, slot);
        crate::shape::facets::within(&root, at)
      })
      .map(|(_, substitution)| substitution);
    let resolver = plan::CapturedValues::new().capture("$.value", value.clone());
    let admits = |substitution: Option<&Substitution>| {
      let compiled = plan::compile_value(&shape, at, assignment, substitution);
      let executed = plan::execute_with(&compiled, &resolver, None, Some(self));
      plan::outcome(&executed).0 == plan::Status::Matched
    };
    if admits(None) || (substitution.is_some() && admits(substitution)) {
      return Ok(());
    }
    Err(format!(
      "component error: '{generator}' generated {}, which its own shape does not admit",
      value.to_json()
    ))
  }

  /// Whether `generator` is a pact plugin bridge's, whose values are not checked, as `pact`'s are not
  /// (ADR 0120 decision 5): the legacy layer reads which components are bridges.
  fn is_bridges(&self, generator: &str) -> bool {
    self
      .contributors
      .iter()
      .find(|contributor| contributor.generators.iter().any(|name| name == generator))
      .is_some_and(|contributor| crate::legacy::plugins::is_bridge(&contributor.capabilities))
  }
}

/// What the subsumption walk asks about a component's operators (component-interfaces spec §7.5,
/// ADR 0087): the matcher of the component whose namespace the operator is in.
impl crate::subsumption::OperatorComparer for Contributions {
  /// A component's class is the one its handshake declares (spec §7.5, ADR 0102), whatever binding
  /// reaches it, a built-in's included (ADR 0122 decision 3).
  fn comparability(&self, operator: &str) -> crate::component::Comparability {
    let opaque = crate::component::Comparability::Opaque;
    let Some(contributor) = self.contributor_of(operator) else {
      return opaque;
    };
    contributor
      .comparabilities
      .get(operator)
      .copied()
      .unwrap_or(opaque)
  }

  fn compare(
    &self,
    operator: &str,
    provider: &serde_json::Value,
    consumer: &serde_json::Value,
  ) -> Option<(crate::subsumption::Verdict, Option<String>)> {
    use crate::subsumption::Verdict;
    let result = self
      .matcher_for(operator)?
      .compare(crate::component::Compare {
        operator: operator.to_string(),
        provider: provider.clone(),
        consumer: consumer.clone(),
      })
      .ok()?;
    let verdict = match result.verdict.as_str() {
      "yes" => Verdict::Yes,
      "no" => Verdict::No,
      // An answer this engine does not know is no answer: the walk must not guess.
      _ => Verdict::Unknown,
    };
    Some((verdict, result.reason))
  }

  fn prefix(&self, operator: &str, node: &serde_json::Value) -> Option<String> {
    self
      .matcher_for(operator)?
      .prefix(crate::component::Prefix {
        operator: operator.to_string(),
        node: node.clone(),
      })
      .ok()?
      .prefix
  }
}

impl Contributions {
  /// The component that contributes `operator`'s action, by its namespace.
  fn contributor_of(&self, operator: &str) -> Option<&Contributor> {
    let (namespace, _) = operator.split_once(':')?;
    self.contributors.iter().find(|contributor| {
      contributor.name == namespace && contributor.actions.iter().any(|action| action == operator)
    })
  }

  /// The matcher of the component that contributes `operator`, by its namespace.
  fn matcher_for(&self, operator: &str) -> Option<&Arc<dyn MatcherComponent>> {
    self.contributor_of(operator)?.matcher.as_ref()
  }
}

/// `matcher/apply` for the component actions a plan names (spec §7.1, §7.2).
impl ActionApplier for Contributions {
  fn apply(&self, action: &str, arguments: &[RuntimeValue], path: Option<&str>) -> Option<NodeResult> {
    let (namespace, _) = action.split_once(':')?;
    let contributor = self
      .contributors
      .iter()
      .find(|c| c.name == namespace && c.actions.iter().any(|a| a == action))?;
    let Some(matcher) = &contributor.matcher else {
      return Some(NodeResult::Error {
        message: format!(
          "'{}' contributes '{action}' but does not implement the matcher interface that runs it",
          contributor.name
        ),
        path: None,
        marks: None,
        found: Vec::new(),
      });
    };
    // One application. Its first argument is the value under test, wrapped as a `MatchValue` —
    // `content`, tagged `base64` when it is bytes, and the path it came from. Any further arguments
    // travel as `config.arguments`, in order (spec §7.2, ADR 0100 decision 4).
    let (first, rest) = match arguments.split_first() {
      Some((first, rest)) => (Some(first), rest),
      None => (None, &[][..]),
    };
    let mut value = match first {
      Some(RuntimeValue::Bytes(bytes)) => {
        json!({ "content": RuntimeValue::Bytes(bytes.clone()).to_json(), "encoded": "base64" })
      }
      Some(first) => json!({ "content": first.to_json() }),
      None => json!({ "content": null }),
    };
    if let Some(path) = path {
      value["path"] = json!(path);
    }
    let config = (!rest.is_empty())
      .then(|| json!({ "arguments": rest.iter().map(RuntimeValue::to_json).collect::<Vec<_>>() }));
    let applied = matcher.apply(Apply {
      action: action.to_string(),
      config,
      values: vec![value],
    });
    Some(match applied {
      Ok(applied) => match applied.results.first() {
        Some(result) => read_result(result),
        None => NodeResult::Error {
          message: format!("'{}' answered '{action}' with no result", contributor.name),
          path: None,
          marks: None,
          found: Vec::new(),
        },
      },
      // Spec §11.3 says this is `component-failed` at the engine boundary. A plan node has nowhere
      // to put an engine error, so it lands as the node's error, labelled — Phase 9 finding 14's
      // gap, reached from the other side.
      Err(error) => NodeResult::Error {
        message: format!(
          "component '{}' failed running '{action}' ({}): {}",
          contributor.name, error.code, error.message
        ),
        path: None,
        marks: None,
        found: Vec::new(),
      },
    })
  }
}

/// A result's `value`, a plan value (plan-grammar spec §2.2): its natural JSON, or octets when it is tagged
/// `base64`, as a pact plugin's generated body is (ADR 0110 decision 7).
fn value_of(value: &Value) -> RuntimeValue {
  let inner = value.get("value").unwrap_or(&Value::Null);
  match value.get("encoded").and_then(Value::as_str) {
    Some("base64") => inner
      .as_str()
      .and_then(|text| {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(text).ok()
      })
      .map(RuntimeValue::Bytes)
      .unwrap_or(RuntimeValue::Absent),
    _ => RuntimeValue::from_json(inner),
  }
}

/// An error result's `mismatches` (plan-grammar spec §2.3, ADR 0110): each a `message`, located by an
/// optional `at` in the component's own words. An entry with no message is not one.
fn found(result: &Value) -> Vec<plan::Found> {
  result
    .get("mismatches")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter_map(|entry| {
      Some(plan::Found {
        message: entry.get("message")?.as_str()?.to_string(),
        at: entry
          .get("at")
          .and_then(Value::as_str)
          .filter(|at| !at.is_empty())
          .map(str::to_string),
      })
    })
    .collect()
}

/// A plan result document (plan-grammar spec §2.3): `ok`, `value` with a plan value, or `error`.
fn read_result(result: &Value) -> NodeResult {
  match result.get("status").and_then(Value::as_str) {
    Some("ok") => NodeResult::Ok,
    Some("value") => NodeResult::Value(value_of(result.get("value").unwrap_or(&Value::Null))),
    Some("error") => NodeResult::Error {
      message: result
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("the component's action failed")
        .to_string(),
      path: result.get("path").and_then(Value::as_str).map(str::to_string),
      marks: None,
      found: found(result),
    },
    _ => NodeResult::Error {
      message: format!("not a plan result document: {result}"),
      path: None,
      marks: None,
      found: Vec::new(),
    },
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::component::{ApplyResult, ComponentError};
  use crate::plan::{Executed, ExecutedKind, outcome};
  use pretty_assertions::assert_eq;

  /// A matcher that finds two things wrong with every value, as a pact plugin's content matcher does.
  struct TwoWrong;

  impl MatcherComponent for TwoWrong {
    fn apply(&self, req: Apply) -> Result<ApplyResult, ComponentError> {
      Ok(ApplyResult {
        results: req
          .values
          .iter()
          .map(|_| {
            json!({
              "status": "error",
              "message": "row 1: not a number; row 2: not a date",
              "mismatches": [
                { "at": "row 1", "message": "not a number" },
                { "message": "not a date" },
                { "at": "row 3" }
              ]
            })
          })
          .collect(),
      })
    }
  }

  #[test]
  fn each_mismatch_a_component_found_is_a_mismatch_of_its_own_at_the_nodes_path() {
    let contributions = Contributions::from_resolved(
      &[],
      &[crate::component::NativeComponent::new(json!({
        "component-protocol-version": 1,
        "component": { "name": "plugin", "version": "1.0.0" },
        "interfaces": ["matcher"],
        "contributes": { "actions": [ { "name": "plugin:compare" } ] }
      }))
      .with_matcher(Arc::new(TwoWrong))
      .resolve()
      .expect("resolves")],
    );
    let result = contributions
      .apply(
        "plugin:compare",
        &[RuntimeValue::String("x".to_string())],
        Some("$.response.body"),
      )
      .expect("the action is contributed");
    let executed = Executed {
      kind: ExecutedKind::Action {
        name: "plugin:compare".to_string(),
        children: Vec::new(),
      },
      result: Some(match result {
        NodeResult::Error {
          message,
          marks,
          found,
          ..
        } => NodeResult::Error {
          message,
          path: Some("$.response.body".to_string()),
          marks,
          found,
        },
        other => other,
      }),
    };
    let (_, mismatches) = outcome(&executed);
    let reported: Vec<(Option<&str>, &str, Option<&str>)> = mismatches
      .iter()
      .map(|m| (m.path.as_deref(), m.message.as_str(), m.at.as_deref()))
      .collect();
    // The entry with no message is not a mismatch; the node's own message names the rest.
    assert_eq!(
      reported,
      vec![
        (Some("$.response.body"), "not a number", Some("row 1")),
        (Some("$.response.body"), "not a date", None),
      ]
    );
    assert!(
      mismatches
        .iter()
        .all(|m| m.action.as_deref() == Some("plugin:compare"))
    );
  }
}
