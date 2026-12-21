//! A resolution scope (component-interfaces spec §2.4, §10): the components one consumer session
//! or one verification run can call — the ones its `components` declared, loaded when it started,
//! ahead of the ones compiled into the embedding.
//!
//! Scoped per session rather than per engine because spec §3.4 says sessions are the only
//! resource and that rule "extends inward": a component a session loaded ends with it, and two
//! sessions on one pipe may declare different ones.

use super::contributions::Contributions;
use crate::common::{ContentTypes, Requirement};
use crate::component::{
  self, BoundHook, Compile, ComponentLoader, ContentComponent, ContentRegistry, InTree, Resolved,
  TransportComponent, Unavailable, check_requirements,
};
use crate::contract::{RecordedComponent, ShapePart, SlotValue};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) struct Scope {
  resolved: Vec<Resolved>,
  /// What the declared components contribute to plans: the actions a content component substitutes
  /// for value operators (ADR 0100), and the actions they and the embedding's own matchers run (ADR
  /// 0057). Shared, because a verification run and an exchange loop outlive the call that built the
  /// scope.
  contributions: Arc<Contributions>,
  in_tree: Vec<InTree>,
  loaders: Vec<Arc<dyn ComponentLoader>>,
  content: ContentRegistry,
}

impl Scope {
  /// A scope with no components at all: what a session built outside an [`super::Engine`] has.
  #[cfg(test)]
  pub fn none() -> Scope {
    Scope {
      resolved: Vec::new(),
      contributions: Arc::default(),
      in_tree: Vec::new(),
      loaders: Vec::new(),
      content: ContentRegistry::new(),
    }
  }

  /// Load `declarations` through `loaders` and put their content components ahead of the built-ins'.
  /// The built-ins contribute beside the declared components, as their handshakes declare (ADR 0057,
  /// ADR 0122).
  pub fn resolve(
    declarations: &[Value],
    loaders: &[Arc<dyn ComponentLoader>],
    built_ins: &[Resolved],
    in_tree_content: &ContentRegistry,
  ) -> Result<Scope, Unavailable> {
    let in_tree: Vec<InTree> = built_ins.iter().map(InTree::of).collect();
    let resolved = component::resolve(declarations, loaders, &in_tree)?;
    for component in &resolved {
      tracing::info!(name = %component.name, version = %component.version, interfaces = ?component.interfaces, "component loaded");
    }
    let content = resolved
      .iter()
      .filter_map(|component| component.content.clone())
      .fold(ContentRegistry::new(), ContentRegistry::with)
      .then(in_tree_content);
    Ok(Scope {
      contributions: Arc::new(Contributions::from_resolved(&resolved, built_ins)),
      resolved,
      in_tree,
      loaders: loaders.to_vec(),
      content,
    })
  }

  /// What decodes and encodes this scope's content slots, or `None` when nothing can.
  pub fn content(&self) -> Option<Arc<dyn ContentComponent>> {
    (!self.content.is_empty()).then(|| Arc::new(self.content.clone()) as Arc<dyn ContentComponent>)
  }

  /// What decodes a v1–v4 pact's replies ([`crate::legacy::content::as_compared`]).
  pub fn legacy_content(&self) -> Option<Arc<dyn ContentComponent>> {
    (!self.content.is_empty())
      .then(|| Arc::new(crate::legacy::content::as_compared(&self.content)) as Arc<dyn ContentComponent>)
  }

  /// The content components this scope decodes with: its declared ones, then the embedding's.
  pub fn registry(&self) -> &ContentRegistry {
    &self.content
  }

  pub fn contributions(&self) -> Arc<Contributions> {
    Arc::clone(&self.contributions)
  }

  /// The declared transport contributing `kind`, if one does (plan task 8.3). Declared components
  /// come ahead of the embedding's in-tree ones, as they do for content: the project named it.
  pub fn transport(&self, kind: &str) -> Option<Arc<dyn TransportComponent>> {
    self
      .resolved
      .iter()
      .find(|component| component.transport_kinds.iter().any(|k| k == kind))
      .and_then(|component| component.transport.clone())
  }

  /// The declared components that implement `hook`, by name, with the points they declare (ADR 0121):
  /// what a run's `component` hooks may name beside the embedding's own.
  pub fn hooks(&self) -> impl Iterator<Item = (String, BoundHook)> + '_ {
    self
      .resolved
      .iter()
      .filter_map(|component| Some((component.name.clone(), component.hook.clone()?)))
  }

  /// Every transport the scope's declared components provide, by kind, in declaration order.
  pub fn transports(&self) -> Vec<(String, Arc<dyn TransportComponent>)> {
    self
      .resolved
      .iter()
      .filter_map(|component| Some((component, component.transport.clone()?)))
      .flat_map(|(component, transport)| {
        component
          .transport_kinds
          .iter()
          .map(move |kind| (kind.clone(), Arc::clone(&transport)))
      })
      .collect()
  }

  /// Load `more` declarations through this scope's loaders, for a run that learned it needs them after
  /// the scope was resolved: a pact plugin's bridge, for a pact fetched from a broker (ADR 0110 decision
  /// 6). What they contribute is the caller's to add to the run's contributions.
  pub fn load(&self, more: &[Value]) -> Result<Vec<Resolved>, Unavailable> {
    let loaded = component::resolve(more, &self.loaders, &self.in_tree)?;
    for component in &loaded {
      tracing::info!(name = %component.name, version = %component.version, interfaces = ?component.interfaces, "component loaded");
    }
    Ok(loaded)
  }

  /// Load `more` declarations into this scope, for a session that learns it needs a pact plugin's bridge
  /// as its interactions arrive (ADR 0115 decision 9). What they contribute is used from the next
  /// [`Scope::contributions`], and what was loaded is answered. They decode nothing, as for [`Scope::load`].
  pub fn extend(&mut self, more: &[Value]) -> Result<&[Resolved], Unavailable> {
    let loaded = self.load(more)?;
    self.contributions = Arc::new(self.contributions.with_declared(&loaded));
    let first = self.resolved.len();
    self.resolved.extend(loaded);
    Ok(&self.resolved[first..])
  }

  /// The declared components this scope loaded, as a contract's `metadata.components` and a run's
  /// summary record them (spec §10.3, ADR 0097): in name order, and none of the embedding's own.
  pub fn recorded(&self) -> Vec<RecordedComponent> {
    let mut recorded: Vec<RecordedComponent> = self.resolved.iter().map(Resolved::recorded).collect();
    RecordedComponent::normalise(&mut recorded);
    recorded
  }

  /// Everything an interaction needs before it can run (spec §2.3): its requirements, a content
  /// component for every content type it declares (contract-file spec §5.5) that can carry the
  /// slot's shape. Checked when the interaction arrives, never when its first body does.
  ///
  /// An in-tree component is asked to `compile` the slot's shape here (spec §6.3), as a declared one
  /// is by [`Contributions::check`], so one that claims a whole family of types can refuse a shape
  /// it cannot carry: the built-in `text` component claims `text/*`, and a `text/csv` body of rows
  /// still needs a CSV component (ADR 0036).
  ///
  /// What it answers is the schemas each slot's component needs to read it as declared (ADR 0123),
  /// which an interaction being added records: each once, as base64, in the order of their digests.
  pub fn check<'a>(
    &self,
    requirements: impl IntoIterator<Item = &'a Requirement>,
    content_types: Option<&ContentTypes>,
    parts: &BTreeMap<String, ShapePart>,
  ) -> Result<Vec<SlotValue>, Unavailable> {
    self.check_with(requirements, content_types, parts, &[], &[])
  }

  /// [`Scope::check`], counting what `more` provides: components a run loaded after its scope was
  /// resolved ([`Scope::load`]); each `compile` given the `schemas` the interaction recorded.
  pub fn check_with<'a>(
    &self,
    requirements: impl IntoIterator<Item = &'a Requirement>,
    content_types: Option<&ContentTypes>,
    parts: &BTreeMap<String, ShapePart>,
    more: &[Resolved],
    schemas: &[SlotValue],
  ) -> Result<Vec<SlotValue>, Unavailable> {
    let mut answered = Vec::new();
    let resolved: Vec<Resolved> = self.resolved.iter().chain(more).cloned().collect();
    check_requirements(requirements, &resolved, &self.in_tree, &self.loaders)?;
    for (part, slots) in content_types.into_iter().flatten() {
      for (slot, media_type) in slots {
        let component = format!("content/{media_type}");
        let Some(content) = self.content.route(media_type) else {
          return Err(Unavailable {
            message: format!(
              "'{part}.{slot}' is declared as '{media_type}', and no loaded content component handles it; declare one in the project's components"
            ),
            details: json!({ "component": component, "content-type": media_type, "part": part, "slot": slot }),
            component,
          });
        };
        if self.contributions.claims(media_type) {
          continue;
        }
        let Some(shape) = parts.get(part).and_then(|slots| slots.get(slot)) else {
          continue;
        };
        let compiled = content
          .compile(Compile {
            schemas: schemas.to_vec(),
            ..Compile::of(media_type.clone(), shape.clone(), format!("$.{part}.{slot}"))
          })
          .map_err(|error| Unavailable {
            message: format!(
              "'{part}.{slot}' is declared as '{media_type}', and the in-tree component that handles it cannot carry its shape: {}; declare a component for '{media_type}' in the project's components",
              error.message
            ),
            details: json!({ "component": component, "content-type": media_type, "part": part, "slot": slot,
                             "reason": "compile-failed", "error": error }),
            component,
          })?;
        answered.extend(compiled.schemas);
      }
    }
    answered.extend(self.contributions.check(content_types, parts, schemas)?);
    // In the form, and the order, the contract stores them, so a component is given the same schemas in
    // the consumer's session as in a verification of the contract it wrote.
    Ok(crate::contract::schemas::keyed(&answered).into_values().collect())
  }
}
