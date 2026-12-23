//! The plan interpreter (plan task 3.4, plan-grammar spec §2.3-§2.4): executes a compiled plan
//! (task 3.3) against a [`Resolver`], producing a result-annotated tree ([`Executed`]) that both
//! [`outcome`] (a corpus-style verdict) and, eventually, `explain --executed`'s renderer (task
//! 3.6) can read without re-executing anything.
//!
//! **What "container/if/for-each/and/or all render as a boolean" resolves.** Spec §2.3 states a
//! container's result is the conjunction of its children's, `ok` or `error`; the worked executed
//! example (`order-payload-plan.md` §3) prints every container, `flow:if` and `flow:for-each` as
//! `BOOL(true/false)`, never bare `ok`/`error`, and only the *leaf* action that actually failed
//! carries a message (`ERROR(...)`). This module resolves that by giving conjunction-style nodes
//! (`container`, `flow:if`, `flow:or`, `flow:and`, `flow:for-each`) a [`RuntimeValue::Bool`] result summarising
//! whether their subtree failed, and reserving [`NodeResult::Error`] for the node that actually
//! has something to say: a failed `match:*`/`expect:*`, or `flow:error` itself. [`outcome`] then only
//! ever needs to collect real `Error`s — nothing double-reports a descendant's failure at every
//! ancestor.
//!
//! **What is deliberately not here**: `explain`'s text rendering of [`Executed`] (task 3.6) and
//! the v1-v4 matching-rule compiler (task 3.5) — this interpreter runs whatever plan it is given,
//! from either compiler.

use super::model::{Literal, Node, NodeKind, Plan};
use super::resolve::{ContentDetector, Resolver, Undecodable};
use super::value::{RuntimeValue, is_written_integer, navigate};
use crate::display::{Kind, Marked};
use serde_json::Number;

/// What executing one node produced (spec §2.3).
#[derive(Debug, Clone, PartialEq)]
pub enum NodeResult {
  Ok,
  Value(RuntimeValue),
  /// `marks` is `message` with what it quotes marked (ADR 0054): set where the message quotes a value,
  /// absent where it is prose throughout.
  /// `found` is what the node found, when it found several things it can locate on its own (plan-grammar
  /// spec §2.3, ADR 0110): a component action's `mismatches`, each reported as a mismatch of its own.
  /// `message` still names them all, and `path` is still the value under test's.
  Error {
    message: String,
    path: Option<String>,
    marks: Option<Box<Marked>>,
    found: Vec<Found>,
  },
}

/// One of several mismatches a node found (plan-grammar spec §2.3, ADR 0110): what it says, and where the
/// node's own words locate it inside the value under test. `at` is not a path in the grammar's sense: a
/// pact plugin's location is in a document only the plugin decodes, and is passed on as written.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
  pub message: String,
  pub at: Option<String>,
}

/// A plan node together with what executing it produced. `result: None` means this node was
/// **not executed** — a lazy branch a condition skipped (spec §2.4, §3.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Executed {
  pub kind: ExecutedKind,
  pub result: Option<NodeResult>,
}

/// Mirrors [`NodeKind`], with children recursively [`Executed`] rather than [`Node`]. `flow:for-each`
/// and `match:contains` legitimately have more children here than the [`Node`] they were compiled
/// from — this tree records what actually happened (every element iterated, every entry tried),
/// not the shape of the static plan.
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutedKind {
  Container {
    label: Option<String>,
    children: Vec<Executed>,
  },
  Action {
    name: String,
    children: Vec<Executed>,
  },
  Value(Literal),
  Resolve {
    path: String,
  },
  ResolveCurrent {
    path: String,
    /// Where the value it resolved is in the interaction, when the item it addressed has a place:
    /// `$.response.body.items[1].sku` for `~>.sku`. A mismatch at this node is located there, so a
    /// reader is told which element or entry failed (staged plan S1.30). Not part of either text
    /// form, which print the plan as written.
    absolute: Option<String>,
  },
  Pipeline {
    children: Vec<Executed>,
  },
  Splat {
    children: Vec<Executed>,
  },
  Annotation {
    text: String,
  },
}

struct Ctx<'a> {
  resolver: &'a dyn Resolver,
  content: Option<&'a dyn ContentDetector>,
  actions: Option<&'a dyn ActionApplier>,
  current: Vec<RuntimeValue>,
  /// Beside each of `current`, where that item is in the interaction, when it is anywhere: the
  /// element a `flow:for-each` is on is `<array's path>[i]`, an entry `<object's path>.<key>`.
  current_paths: Vec<Option<String>>,
  /// The undecodable slots a container has already reported (ADR 0101), so each is reported once.
  reported: Vec<String>,
}

impl Ctx<'_> {
  fn push_current(&mut self, value: RuntimeValue, path: Option<String>) {
    self.current.push(value);
    self.current_paths.push(path);
  }

  fn pop_current(&mut self) {
    self.current.pop();
    self.current_paths.pop();
  }
}

/// What runs a component's own namespaced action when a plan reaches one (plan-grammar spec §4.6,
/// component-interfaces spec §7.1 — `matcher/apply`, plan task 8.4). The kernel knows nothing
/// about the action: it hands over the values its children produced and reads back a result.
pub trait ActionApplier {
  /// `None` when no component in scope contributes `action` — a named failure, never a skipped
  /// node (spec §4.1). `path` is where the value under test was resolved from, when it was.
  fn apply(&self, action: &str, arguments: &[RuntimeValue], path: Option<&str>) -> Option<NodeResult>;
}

/// Execute a compiled plan against `resolver`, with no content component available for
/// `match:content-type` — equivalent to `execute_with_content(plan, resolver, None)`. Every
/// existing caller (golden corpora aside, see [`execute_with_content`]) that never exercises
/// `content-type` shapes is unaffected by this distinction.
pub fn execute(plan: &Plan, resolver: &dyn Resolver) -> Executed {
  execute_with_content(plan, resolver, None)
}

/// Execute a compiled plan against `resolver`, answering `match:content-type` (shape spec §4.2)
/// via `content` when one is given (component-interfaces spec §6.5, plan task 4.2) rather than
/// guessing.
pub fn execute_with_content(
  plan: &Plan,
  resolver: &dyn Resolver,
  content: Option<&dyn ContentDetector>,
) -> Executed {
  execute_with(plan, resolver, content, None)
}

/// Execute with everything a plan can reach outside the kernel: a content detector for
/// `match:content-type`, and the components whose actions a plan names: a component operator's, a
/// content component's substitution for a value operator (ADR 0100), an embedding's own matcher's.
pub fn execute_with(
  plan: &Plan,
  resolver: &dyn Resolver,
  content: Option<&dyn ContentDetector>,
  actions: Option<&dyn ActionApplier>,
) -> Executed {
  let mut ctx = Ctx {
    resolver,
    content,
    actions,
    current: Vec::new(),
    current_paths: Vec::new(),
    reported: Vec::new(),
  };
  run(&plan.root, &mut ctx)
}

/// The corpus-style verdict (plan-grammar spec §6.1's `ExpectedResult`): matched iff no node in
/// the tree produced an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
  Matched,
  Mismatched,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mismatch {
  pub path: Option<String>,
  pub message: String,
  /// `message` with the values it quotes marked, when it quotes any (ADR 0054).
  pub marks: Option<Box<Marked>>,
  /// The nearest enclosing action's name, when the error came from one — a `match:*`/`expect:*`
  /// failure always has one; a bare `%flow:error` node may not.
  pub action: Option<String>,
  /// Where the node that found it locates it inside the value under test, when that node found several
  /// (ADR 0110): a pact plugin's own words for a place in a body only it decodes.
  pub at: Option<String>,
  /// How many other errors this one stands for: checks at or under its path that found the same
  /// value absent (spec §2.4, ADR 0134). Zero when it stands for none.
  pub folded: usize,
}

/// Extract the matched/mismatched verdict and every mismatch from an executed plan.
pub fn outcome(executed: &Executed) -> (Status, Vec<Mismatch>) {
  let mut collected = Vec::new();
  collect_mismatches(executed, None, &mut collected);
  let status = if collected.is_empty() {
    Status::Matched
  } else {
    Status::Mismatched
  };
  (status, fold_absent(collected))
}

/// A mismatch as it is collected, and whether the value its node tested was absent.
struct Collected {
  mismatch: Mismatch,
  absent: bool,
}

/// Every error that found a value absent at or under the path where another found it absent is that
/// one's, not a mismatch of its own (spec §2.4, ADR 0134): a missing part is one mismatch, not one per
/// member its shape describes. The one kept is the shallowest, first collected, in the place the first
/// of those it stands for was, and counts the rest as `folded`. The executed plan keeps every error.
fn fold_absent(collected: Vec<Collected>) -> Vec<Mismatch> {
  let mut kept: Vec<Collected> = Vec::with_capacity(collected.len());
  for mut next in collected {
    let path = match (&next.mismatch.path, next.absent, &next.mismatch.at) {
      (Some(path), true, None) => path.clone(),
      _ => {
        kept.push(next);
        continue;
      }
    };
    let folds_into = |kept: &Collected| {
      kept.absent
        && kept.mismatch.at.is_none()
        && kept
          .mismatch
          .path
          .as_deref()
          .is_some_and(|above| within(&path, above))
    };
    if let Some(above) = kept.iter_mut().find(|kept| folds_into(kept)) {
      above.mismatch.folded += 1 + next.mismatch.folded;
      continue;
    }
    // Collected before the error above them: the deeper ones are this one's.
    let mut place = None;
    let mut index = 0;
    while index < kept.len() {
      let below = &kept[index];
      let under = below.absent
        && below.mismatch.at.is_none()
        && below
          .mismatch
          .path
          .as_deref()
          .is_some_and(|below| within(below, &path));
      if under {
        let below = kept.remove(index);
        next.mismatch.folded += 1 + below.mismatch.folded;
        place.get_or_insert(index);
      } else {
        index += 1;
      }
    }
    match place {
      Some(index) => kept.insert(index, next),
      None => kept.push(next),
    }
  }
  kept.into_iter().map(|kept| kept.mismatch).collect()
}

/// Whether absolute path `path` is `above` or lies under it, segment by segment.
fn within(path: &str, above: &str) -> bool {
  path
    .strip_prefix(above)
    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

/// Whether the value an action tested was absent: its first child's value (spec §2.3, §4.2).
fn tested_absent(executed: &Executed) -> bool {
  matches!(&executed.kind, ExecutedKind::Action { .. })
    && children_of(executed)
      .first()
      .is_some_and(|first| matches!(first.result, Some(NodeResult::Value(RuntimeValue::Absent))))
}

fn collect_mismatches(executed: &Executed, enclosing_action: Option<&str>, out: &mut Vec<Collected>) {
  let action_name = match &executed.kind {
    ExecutedKind::Action { name, .. } => Some(name.as_str()),
    _ => enclosing_action,
  };
  if let Some(NodeResult::Error {
    message,
    path,
    marks,
    found,
  }) = &executed.result
  {
    if found.is_empty() {
      out.push(Collected {
        mismatch: Mismatch {
          path: path.clone(),
          message: message.clone(),
          marks: marks.clone(),
          action: action_name.map(str::to_string),
          at: None,
          folded: 0,
        },
        absent: tested_absent(executed),
      });
    } else {
      // ADR 0110: each mismatch the node found is a mismatch of its own, at the node's path.
      out.extend(found.iter().map(|found| Collected {
        mismatch: Mismatch {
          path: path.clone(),
          message: found.message.clone(),
          marks: None,
          action: action_name.map(str::to_string),
          at: found.at.clone(),
          folded: 0,
        },
        absent: false,
      }));
    }
  }
  // A `flow:or` that passed (spec §2.4) needed only the alternative that did: the ones that failed
  // before it are kept for a reader of the executed plan, and are not mismatches (staged plan S2.18).
  // One that failed reports every alternative's.
  if matches!(&executed.kind, ExecutedKind::Action { name, .. } if name == "flow:or")
    && executed.result.as_ref().is_some_and(truthy)
  {
    return;
  }
  for child in children_of(executed) {
    collect_mismatches(child, action_name, out);
  }
}

fn children_of(executed: &Executed) -> &[Executed] {
  match &executed.kind {
    ExecutedKind::Container { children, .. }
    | ExecutedKind::Action { children, .. }
    | ExecutedKind::Pipeline { children }
    | ExecutedKind::Splat { children } => children,
    _ => &[],
  }
}

// --- the walk ---

fn run(node: &Node, ctx: &mut Ctx) -> Executed {
  match &node.kind {
    NodeKind::Container { label, children } if ctx.resolver.any_undecodable() => {
      run_container_reading_undecodable(label, children, ctx)
    }
    NodeKind::Container { label, children } => {
      let executed_children: Vec<Executed> = children.iter().map(|c| run(c, ctx)).collect();
      let failed = executed_children.iter().any(child_failed);
      Executed {
        kind: ExecutedKind::Container {
          label: label.clone(),
          children: executed_children,
        },
        result: Some(NodeResult::Value(RuntimeValue::Bool(!failed))),
      }
    }
    NodeKind::Value(literal) => Executed {
      result: Some(NodeResult::Value(RuntimeValue::from_literal(literal))),
      kind: ExecutedKind::Value(literal.clone()),
    },
    NodeKind::Resolve { path } => {
      let value = ctx.resolver.resolve(path);
      Executed {
        kind: ExecutedKind::Resolve { path: path.clone() },
        result: Some(NodeResult::Value(value)),
      }
    }
    NodeKind::ResolveCurrent { path } => {
      let base = ctx.current.last().cloned().unwrap_or(RuntimeValue::Absent);
      let suffix = path.strip_prefix("~>").unwrap_or(path);
      let value = navigate(&base, suffix);
      let absolute = ctx
        .current_paths
        .last()
        .cloned()
        .flatten()
        .map(|item| absolute_path(&item, &base, suffix));
      Executed {
        kind: ExecutedKind::ResolveCurrent {
          path: path.clone(),
          absolute,
        },
        result: Some(NodeResult::Value(value)),
      }
    }
    NodeKind::Annotation { text } => Executed {
      kind: ExecutedKind::Annotation { text: text.clone() },
      result: None,
    },
    NodeKind::Pipeline { children } => run_pipeline(children, ctx),
    NodeKind::Splat { children } => {
      let executed_children: Vec<Executed> = children.iter().map(|c| run(c, ctx)).collect();
      let result = executed_children.first().and_then(|c| c.result.clone());
      Executed {
        kind: ExecutedKind::Splat {
          children: executed_children,
        },
        result,
      }
    }
    NodeKind::Action { name, children } => run_action(name, children, ctx),
  }
}

/// A container, when some slot could not be decoded (ADR 0101, plan-grammar spec §2.4). A shape never
/// applies to a guess (component-interfaces spec §6.1), so a node whose value under test is read from
/// an undecodable slot is not executed, and has no result. The innermost container holding every node
/// that reads the slot reports it instead: its result is an `error` at the slot's path, saying why it
/// could not be decoded, once however many nodes read it. So the `:body` container of a body that could
/// not be decoded is the one that reports it, and a v1–v4 body's check of its `Content-Type` header,
/// which reads a header, still runs beside it.
fn run_container_reading_undecodable(label: &Option<String>, children: &[Node], ctx: &mut Ctx) -> Executed {
  let read: Vec<Vec<Undecodable>> = children.iter().map(|child| slots_read(child, ctx)).collect();
  let mut slots: Vec<&Undecodable> = Vec::new();
  for undecodable in read.iter().flatten() {
    if !slots.iter().any(|slot| slot.path == undecodable.path) {
      slots.push(undecodable);
    }
  }
  // A slot only one child reads is that child's to report, when it is a container; it is entered.
  let mut entered = vec![false; children.len()];
  let mut reports = None;
  for slot in slots {
    let readers: Vec<usize> = (0..children.len())
      .filter(|&i| read[i].iter().any(|undecodable| undecodable.path == slot.path))
      .collect();
    if let [only] = readers[..]
      && matches!(children[only].kind, NodeKind::Container { .. })
    {
      entered[only] = true;
      continue;
    }
    if !ctx.reported.contains(&slot.path) {
      ctx.reported.push(slot.path.clone());
      reports.get_or_insert_with(|| slot.clone());
    }
  }
  let mut skipped = false;
  let executed_children: Vec<Executed> = children
    .iter()
    .enumerate()
    .map(|(i, child)| {
      if !entered[i] && reads_undecodable(child, ctx).is_some() {
        skipped = true;
        skip(child)
      } else {
        run(child, ctx)
      }
    })
    .collect();
  let result = match reports {
    Some(Undecodable { path, message }) => Some(NodeResult::Error {
      message,
      path: Some(path),
      marks: None,
      found: Vec::new(),
    }),
    None if skipped && executed_children.iter().all(|c| c.result.is_none()) => None,
    None => Some(NodeResult::Value(RuntimeValue::Bool(
      !executed_children.iter().any(child_failed),
    ))),
  };
  Executed {
    kind: ExecutedKind::Container {
      label: label.clone(),
      children: executed_children,
    },
    result,
  }
}

/// Every undecodable slot some node in `node` reads its value under test from ([`reads_undecodable`]).
fn slots_read(node: &Node, ctx: &Ctx) -> Vec<Undecodable> {
  match &node.kind {
    NodeKind::Container { children, .. } => {
      children.iter().flat_map(|child| slots_read(child, ctx)).collect()
    }
    _ => reads_undecodable(node, ctx).into_iter().collect(),
  }
}

/// The undecodable slot `node` reads its value under test from, if it reads one: an action's first
/// absolute `resolve`, depth first (spec §2.3's rule for where a value under test comes from), and, for
/// a container, the slot every node in it reads, when they all read the same one. `match:content-type`
/// reads the slot's octets and labels, not its document (component-interfaces spec §6.5), so it always
/// runs; an annotation reads nothing.
fn reads_undecodable(node: &Node, ctx: &Ctx) -> Option<Undecodable> {
  match &node.kind {
    NodeKind::Annotation { .. } => None,
    NodeKind::Action { name, .. } if name == "match:content-type" => None,
    NodeKind::Container { children, .. } => {
      let mut read = None;
      for child in children {
        if matches!(child.kind, NodeKind::Annotation { .. }) {
          continue;
        }
        let undecodable = reads_undecodable(child, ctx)?;
        match &read {
          Some(Undecodable { path, .. }) if *path != undecodable.path => return None,
          Some(_) => {}
          None => read = Some(undecodable),
        }
      }
      read
    }
    _ => first_resolve(node).and_then(|path| ctx.resolver.undecodable(path)),
  }
}

fn first_resolve(node: &Node) -> Option<&str> {
  match &node.kind {
    NodeKind::Resolve { path } => Some(path),
    NodeKind::Container { children, .. }
    | NodeKind::Action { children, .. }
    | NodeKind::Pipeline { children }
    | NodeKind::Splat { children } => children.iter().find_map(first_resolve),
    _ => None,
  }
}

/// Deep-clone `node` into an [`Executed`] with `result: None` throughout — a lazy branch a
/// condition did not take (spec §3.2: "a node with no result was not executed").
fn skip(node: &Node) -> Executed {
  let kind = match &node.kind {
    NodeKind::Container { label, children } => ExecutedKind::Container {
      label: label.clone(),
      children: children.iter().map(skip).collect(),
    },
    NodeKind::Action { name, children } => ExecutedKind::Action {
      name: name.clone(),
      children: children.iter().map(skip).collect(),
    },
    NodeKind::Value(literal) => ExecutedKind::Value(literal.clone()),
    NodeKind::Resolve { path } => ExecutedKind::Resolve { path: path.clone() },
    NodeKind::ResolveCurrent { path } => ExecutedKind::ResolveCurrent {
      path: path.clone(),
      absolute: None,
    },
    NodeKind::Pipeline { children } => ExecutedKind::Pipeline {
      children: children.iter().map(skip).collect(),
    },
    NodeKind::Splat { children } => ExecutedKind::Splat {
      children: children.iter().map(skip).collect(),
    },
    NodeKind::Annotation { text } => ExecutedKind::Annotation { text: text.clone() },
  };
  Executed { kind, result: None }
}

fn child_failed(executed: &Executed) -> bool {
  matches!(
    &executed.result,
    Some(NodeResult::Error { .. }) | Some(NodeResult::Value(RuntimeValue::Bool(false)))
  )
}

fn truthy(result: &NodeResult) -> bool {
  matches!(result, NodeResult::Ok) || matches!(result, NodeResult::Value(RuntimeValue::Bool(true)))
}

fn value_of(executed: &Executed) -> RuntimeValue {
  match &executed.result {
    Some(NodeResult::Value(v)) => v.clone(),
    _ => RuntimeValue::Absent,
  }
}

/// What `flow:for-each` iterates over (plan-grammar spec §5.2): an `each-like`'s array, element by
/// element, or an `each-entry`'s object, as [`RuntimeValue::Entry`] pairs in key order (a
/// `BTreeMap`'s own iteration order) so `resolve-current`'s `.key`/`.value` suffixes have
/// something to address (spec §2.2's `entry` value kind).
fn iteration_items(value: RuntimeValue) -> Vec<RuntimeValue> {
  match value {
    RuntimeValue::Array(items) => items,
    RuntimeValue::Object(members) => members
      .into_iter()
      .map(|(key, value)| RuntimeValue::Entry {
        key,
        value: Box::new(value),
      })
      .collect(),
    _ => Vec::new(),
  }
}

/// The path a mismatch should be blamed on: where the value under test, the first child, came
/// from (plan-grammar spec §2.3). A resolve says so itself, a `resolve-current` by the absolute path
/// of what it addressed; an action, a pipeline or a splat in that place is a value computed from its
/// own first child, so the path is that child's: `expect:size(legacy:xml-children($.body.order),
/// ...)` is about `$.body.order`.
fn locus(children: &[Executed]) -> Option<String> {
  children.first().and_then(path_of)
}

/// Where an executed node's value came from, by the rule [`locus`] states.
fn path_of(executed: &Executed) -> Option<String> {
  match &executed.kind {
    ExecutedKind::Resolve { path } => Some(path.clone()),
    ExecutedKind::ResolveCurrent { path, absolute } => Some(absolute.clone().unwrap_or_else(|| path.clone())),
    ExecutedKind::Action { children, .. }
    | ExecutedKind::Pipeline { children }
    | ExecutedKind::Splat { children } => locus(children),
    _ => None,
  }
}

/// The absolute path of `~><suffix>` on an item at `item`: the suffix after it, but for an entry's
/// `.key` and `.value`, which address the entry itself, at its member's path.
fn absolute_path(item: &str, base: &RuntimeValue, suffix: &str) -> String {
  let rest = match base {
    RuntimeValue::Entry { .. } => suffix
      .strip_prefix(".value")
      .or_else(|| suffix.strip_prefix(".key"))
      .unwrap_or(suffix),
    _ => suffix,
  };
  format!("{item}{rest}")
}

/// Where each of `items` is, given where what they were drawn from is: `[i]` of an array, a member
/// of an object for an entry.
fn item_paths(source: Option<&str>, items: &[RuntimeValue]) -> Vec<Option<String>> {
  items
    .iter()
    .enumerate()
    .map(|(index, item)| {
      source.map(|source| match item {
        RuntimeValue::Entry { key, .. } => super::value::member_path(source, key),
        _ => format!("{source}[{index}]"),
      })
    })
    .collect()
}

fn run_pipeline(children: &[Node], ctx: &mut Ctx) -> Executed {
  let mut executed = Vec::with_capacity(children.len());
  let mut pushed = 0usize;
  let mut last_result = NodeResult::Ok;
  for child in children {
    let e = run(child, ctx);
    last_result = e.result.clone().unwrap_or(NodeResult::Ok);
    if let NodeResult::Value(v) = &last_result {
      ctx.push_current(v.clone(), path_of(&e));
      pushed += 1;
    }
    executed.push(e);
  }
  for _ in 0..pushed {
    ctx.pop_current();
  }
  Executed {
    kind: ExecutedKind::Pipeline { children: executed },
    result: Some(last_result),
  }
}

fn run_action(name: &str, children: &[Node], ctx: &mut Ctx) -> Executed {
  // Everything below reads an action's children by position. The engine's own compilers always
  // give an action what it takes; a plan document handed back in might not — and
  // that is an `error` on the node (spec §4.2, §8), never an index out of bounds.
  if let Some(least) = super::actions::least_children(name)
    && children.len() < least
  {
    return malformed(
      name,
      children,
      format!(
        "'{name}' takes at least {least} child node(s) and this one has {}",
        children.len()
      ),
    );
  }
  match name {
    "flow:if" => run_if(children, ctx),
    "flow:or" => run_or(children, ctx),
    "flow:for-each" | "legacy:for-each-by-index" => run_for_each(name, children, ctx),
    "match:contains" => run_contains(children, ctx),
    "legacy:array-contains" => run_array_contains(children, ctx),
    _ => {
      let executed_children: Vec<Executed> = children.iter().map(|c| run(c, ctx)).collect();
      let result = if super::actions::is_component_action(name) {
        apply_component(name, &executed_children, ctx.actions)
      } else {
        dispatch(name, &executed_children, ctx.content)
      };
      Executed {
        kind: ExecutedKind::Action {
          name: name.to_string(),
          children: executed_children,
        },
        result: Some(result),
      }
    }
  }
}

/// A component action (spec §4.6): the arguments its children produced, handed to whoever
/// contributes it. Nobody does → a named failure at the node, never a silent pass.
fn apply_component(name: &str, children: &[Executed], actions: Option<&dyn ActionApplier>) -> NodeResult {
  let arguments: Vec<RuntimeValue> = children.iter().map(value_of).collect();
  let path = locus(children);
  match actions.and_then(|applier| applier.apply(name, &arguments, path.as_deref())) {
    Some(result) => match result {
      NodeResult::Error {
        message,
        path: None,
        marks,
        found,
      } => NodeResult::Error {
        message,
        path: locus(children),
        marks,
        found,
      },
      other => other,
    },
    None => failed(
      vec![
        Marked::plain("no component in scope contributes the action "),
        quoted(name),
      ],
      locus(children),
    ),
  }
}

/// An action node that cannot be run as written: nothing under it executes, and the node says why.
fn malformed(name: &str, children: &[Node], message: String) -> Executed {
  Executed {
    kind: ExecutedKind::Action {
      name: name.to_string(),
      children: children.iter().map(skip).collect(),
    },
    result: Some(NodeResult::Error {
      message,
      path: None,
      marks: None,
      found: Vec::new(),
    }),
  }
}

/// `flow:if` (spec §2.4): the condition always executes; exactly one branch does. Two children means
/// "no explicit else" — an untaken condition is `ok` (plan task 3.3's compiler relies on this for
/// `optional`'s absent case).
fn run_if(children: &[Node], ctx: &mut Ctx) -> Executed {
  let cond = run(&children[0], ctx);
  let cond_truthy = cond.result.as_ref().is_some_and(truthy);
  let mut executed = vec![cond];
  let result = if cond_truthy {
    let branch = run(&children[1], ctx);
    let failed = child_failed(&branch);
    executed.push(branch);
    if let Some(else_branch) = children.get(2) {
      executed.push(skip(else_branch));
    }
    NodeResult::Value(RuntimeValue::Bool(!failed))
  } else if let Some(else_branch) = children.get(2) {
    executed.push(skip(&children[1]));
    let branch = run(else_branch, ctx);
    let failed = child_failed(&branch);
    executed.push(branch);
    NodeResult::Value(RuntimeValue::Bool(!failed))
  } else {
    executed.push(skip(&children[1]));
    NodeResult::Ok
  };
  Executed {
    kind: ExecutedKind::Action {
      name: "flow:if".to_string(),
      children: executed,
    },
    result: Some(result),
  }
}

/// `flow:or` (spec §2.4): lazy, stops at the first success.
fn run_or(children: &[Node], ctx: &mut Ctx) -> Executed {
  let mut executed = Vec::with_capacity(children.len());
  let mut success = false;
  for child in children {
    if success {
      executed.push(skip(child));
      continue;
    }
    let e = run(child, ctx);
    if e.result.as_ref().is_some_and(truthy) {
      success = true;
    }
    executed.push(e);
  }
  Executed {
    kind: ExecutedKind::Action {
      name: "flow:or".to_string(),
      children: executed,
    },
    result: Some(NodeResult::Value(RuntimeValue::Bool(success))),
  }
}

/// `flow:for-each` (spec §5.2): the source `splat` is executed once for its array; the item template
/// is executed once per element, each with that element pushed as the current item
/// (`resolve-current`'s addressee). An empty array is a vacuous success (spec's own note: the
/// cardinality assertion beside it, not this loop, carries the "0 items" verdict).
///
/// `legacy:for-each-by-index` (spec §4.4, ADR 0135) is the same loop with a template for each index, the
/// last of them for every element from there on.
fn run_for_each(name: &str, children: &[Node], ctx: &mut Ctx) -> Executed {
  let (splat_executed, items, paths) = match &children[0].kind {
    NodeKind::Splat {
      children: splat_children,
    } => {
      let Some(source) = splat_children.first() else {
        return malformed(
          name,
          children,
          format!("'{name}' was given a splat with nothing in it to iterate over"),
        );
      };
      let inner = run(source, ctx);
      let items = iteration_items(value_of(&inner));
      let paths = item_paths(path_of(&inner).as_deref(), &items);
      let splat = Executed {
        kind: ExecutedKind::Splat {
          children: vec![inner],
        },
        result: Some(NodeResult::Value(RuntimeValue::Array(items.clone()))),
      };
      (splat, items, paths)
    }
    _ => {
      let e = run(&children[0], ctx);
      let items = iteration_items(value_of(&e));
      let paths = item_paths(path_of(&e).as_deref(), &items);
      (e, items, paths)
    }
  };

  let templates = if name == "flow:for-each" {
    &children[1..2]
  } else {
    &children[1..]
  };
  let mut any_failed = false;
  let mut item_executions = Vec::with_capacity(items.len());
  for (index, (item, path)) in items.into_iter().zip(paths).enumerate() {
    let template = &templates[index.min(templates.len() - 1)];
    ctx.push_current(item, path);
    let executed_item = run(template, ctx);
    ctx.pop_current();
    if child_failed(&executed_item) {
      any_failed = true;
    }
    item_executions.push(executed_item);
  }

  let mut all_children = vec![splat_executed];
  all_children.extend(item_executions);
  Executed {
    kind: ExecutedKind::Action {
      name: name.to_string(),
      children: all_children,
    },
    result: Some(NodeResult::Value(RuntimeValue::Bool(!any_failed))),
  }
}

/// `match:contains` (spec §4.3, §5.2): each entry must claim a *distinct* element (spec §4.3),
/// found here by a greedy first-fit search — not a full bipartite matcher, which is more rigour
/// than an operator spec §8 already calls opaque needs from a prototype interpreter.
fn run_contains(children: &[Node], ctx: &mut Ctx) -> Executed {
  let resolve_executed = run(&children[0], ctx);
  let array = match value_of(&resolve_executed) {
    RuntimeValue::Array(items) => items,
    _ => Vec::new(),
  };
  let paths = item_paths(path_of(&resolve_executed).as_deref(), &array);
  let mut used = vec![false; array.len()];
  let mut executed_entries = Vec::with_capacity(children.len().saturating_sub(1));
  let mut any_failed = false;

  for entry_node in &children[1..] {
    let mut matched = None;
    for (index, item) in array.iter().enumerate() {
      if used[index] {
        continue;
      }
      ctx.push_current(item.clone(), paths[index].clone());
      let attempt = run(entry_node, ctx);
      ctx.pop_current();
      let ok = !child_failed(&attempt);
      matched = Some((index, attempt));
      if ok {
        break;
      }
    }
    match matched {
      Some((index, attempt)) if !child_failed(&attempt) => {
        used[index] = true;
        executed_entries.push(attempt);
      }
      Some((_, attempt)) => {
        any_failed = true;
        executed_entries.push(attempt);
      }
      None => {
        any_failed = true;
        executed_entries.push(skip(entry_node));
      }
    }
  }

  let mut all_children = vec![resolve_executed];
  all_children.extend(executed_entries);
  let result = if any_failed {
    NodeResult::Error {
      message: "not every entry found a distinct matching element".to_string(),
      path: None,
      marks: None,
      found: Vec::new(),
    }
  } else {
    NodeResult::Value(RuntimeValue::Bool(true))
  };
  Executed {
    kind: ExecutedKind::Action {
      name: "match:contains".to_string(),
      children: all_children,
    },
    result: Some(result),
  }
}

/// `legacy:array-contains` (spec §4.4, staged plan S1.24): v1–v4's `ArrayContains` variant, its
/// template satisfied by *some* element of the array. Unlike `match:contains`, elements are not
/// claimed: two variants may both be satisfied by one element, as today's verifier finds them
/// (`compare_lists_with_matchingrule` searches the whole list for each variant). The attempt kept is
/// the one that matched. When none did, the template is kept unrun: what an element that is not the
/// variant failed on is not a mismatch in the reply, and today reports only the variant. Its
/// optional third and fourth children, the variant's index and the pact's element, name the variant
/// in today's words when none matched.
fn run_array_contains(children: &[Node], ctx: &mut Ctx) -> Executed {
  let resolve_executed = run(&children[0], ctx);
  let value = value_of(&resolve_executed);
  let template = &children[1];
  let described: Vec<Executed> = children[2..].iter().map(|child| run(child, ctx)).collect();
  let (attempt, result) = match &value {
    RuntimeValue::Array(items) => {
      let mut matched = None;
      let paths = item_paths(path_of(&resolve_executed).as_deref(), items);
      for (item, path) in items.iter().zip(paths) {
        ctx.push_current(item.clone(), path);
        let attempt = run(template, ctx);
        ctx.pop_current();
        if !child_failed(&attempt) {
          matched = Some(attempt);
          break;
        }
      }
      let found = matched.is_some();
      let result = if found {
        NodeResult::Value(RuntimeValue::Bool(true))
      } else {
        let pieces = match (described.first(), described.get(1)) {
          (Some(index), Some(element)) => vec![
            Marked::plain("Variant at index "),
            shown(&value_of(index)),
            Marked::plain(" ("),
            shown(&value_of(element)),
            Marked::plain(") was not found in the actual list"),
          ],
          _ => vec![
            Marked::plain("No element of "),
            shown(&value),
            Marked::plain(" matched the variant"),
          ],
        };
        failed(pieces, locus(std::slice::from_ref(&resolve_executed)))
      };
      (matched.unwrap_or_else(|| skip(template)), result)
    }
    _ => (
      skip(template),
      failed(
        vec![Marked::plain("Expected an array but got "), shown(&value)],
        locus(std::slice::from_ref(&resolve_executed)),
      ),
    ),
  };
  Executed {
    kind: ExecutedKind::Action {
      name: "legacy:array-contains".to_string(),
      children: [vec![resolve_executed, attempt], described].concat(),
    },
    result: Some(result),
  }
}

/// Every action that is not given special-cased tree-shape handling above: execute all children
/// eagerly (spec §2.4's default), then compute this action's own result from them.
///
/// Unknown/namespaced names fall through to a plain error result rather than the engine
/// protocol's `interaction-invalid`/`component-unavailable`/`component-failed` taxonomy
/// (plan-grammar spec §8) — that taxonomy is a protocol-boundary concern (design 2.1) this
/// in-process interpreter does not yet sit behind.
fn dispatch(name: &str, children: &[Executed], content: Option<&dyn ContentDetector>) -> NodeResult {
  match name {
    "flow:and" => {
      if children.is_empty() {
        // The empty conjunction: plan task 3.3's compiler emits this as the explicit no-op branch
        // where the grammar needs a positional node but the shape is trivially satisfied.
        return NodeResult::Ok;
      }
      if children.iter().any(child_failed) {
        NodeResult::Value(RuntimeValue::Bool(false))
      } else {
        NodeResult::Ok
      }
    }
    "flow:error" => NodeResult::Error {
      message: plain_text(&value_of(&children[0])),
      path: None,
      marks: None,
      found: Vec::new(),
    },
    "flow:apply" | "flow:tee" => {
      // Neither has a worked example anywhere in the specs; this is a documented placeholder
      // pending a real use (design 3.5's legacy compiler, say) rather than a
      // guess dressed up as a decision.
      children
        .last()
        .and_then(|c| c.result.clone())
        .unwrap_or(NodeResult::Ok)
    }
    "value:join" => NodeResult::Value(RuntimeValue::String(
      children.iter().map(|c| plain_text(&value_of(c))).collect(),
    )),
    "value:join-with" => {
      let separator = plain_text(&value_of(&children[0]));
      let joined = children[1..]
        .iter()
        .map(|c| plain_text(&value_of(c)))
        .collect::<Vec<_>>()
        .join(&separator);
      NodeResult::Value(RuntimeValue::String(joined))
    }
    "value:length" => NodeResult::Value(RuntimeValue::Number(Number::from(length_of(&value_of(
      &children[0],
    ))))),
    "value:lower-case" => NodeResult::Value(RuntimeValue::String(
      plain_text(&value_of(&children[0])).to_lowercase(),
    )),
    "value:upper-case" => NodeResult::Value(RuntimeValue::String(
      plain_text(&value_of(&children[0])).to_uppercase(),
    )),
    "value:to-string" => NodeResult::Value(RuntimeValue::String(plain_text(&value_of(&children[0])))),

    "check:exists" => NodeResult::Value(RuntimeValue::Bool(!matches!(
      value_of(&children[0]),
      RuntimeValue::Absent
    ))),
    "check:null" => NodeResult::Value(RuntimeValue::Bool(matches!(
      value_of(&children[0]),
      RuntimeValue::Null
    ))),
    "check:equals" => NodeResult::Value(RuntimeValue::Bool(runtime_eq(
      &value_of(&children[0]),
      &value_of(&children[1]),
    ))),

    "expect:absent" => {
      let value = value_of(&children[0]);
      if matches!(value, RuntimeValue::Absent) {
        NodeResult::Ok
      } else {
        failed(
          vec![Marked::plain("Expected no value but got "), shown(&value)],
          locus(children),
        )
      }
    }
    "expect:object" | "expect:array" => {
      let value = value_of(&children[0]);
      let (wanted, holds) = match name {
        "expect:object" => ("an object", matches!(value, RuntimeValue::Object(_))),
        _ => ("an array", matches!(value, RuntimeValue::Array(_))),
      };
      if holds {
        NodeResult::Ok
      } else {
        failed(
          vec![
            Marked::plain("Expected "),
            Marked::plain(wanted.to_string()),
            Marked::plain(" but got "),
            shown(&value),
          ],
          locus(children),
        )
      }
    }
    "expect:not-empty" => {
      let value = value_of(&children[0]);
      if is_empty(&value) {
        failed(
          vec![
            Marked::plain("Expected a non-empty value but got "),
            shown(&value),
          ],
          locus(children),
        )
      } else {
        NodeResult::Ok
      }
    }
    "expect:empty" => {
      let value = value_of(&children[0]);
      if is_empty(&value) {
        NodeResult::Ok
      } else {
        failed(
          vec![Marked::plain("Expected an empty value but got "), shown(&value)],
          locus(children),
        )
      }
    }
    "expect:count" | "expect:entries" => {
      let value = value_of(&children[0]);
      let expected = as_u64(&value_of(&children[1]));
      match (length_of_opt(&value), expected) {
        (Some(len), Some(n)) if len == n => NodeResult::Ok,
        (Some(len), _) => failed(
          vec![
            Marked::plain("Expected exactly "),
            Marked::plain(items(expected.unwrap_or(0)).to_string()),
            Marked::plain(" but got "),
            Marked::of(Kind::Number, len.to_string()),
          ],
          locus(children),
        ),
        (None, _) => failed(
          vec![
            Marked::plain("Expected a countable value but got "),
            shown(&value),
          ],
          locus(children),
        ),
      }
    }
    "expect:size" => {
      let value = value_of(&children[0]);
      let min = as_u64(&value_of(&children[1])).unwrap_or(0);
      let max = as_u64(&value_of(&children[2]));
      match length_of_opt(&value) {
        Some(len) if len >= min && max.map(|m| len <= m).unwrap_or(true) => NodeResult::Ok,
        Some(len) => failed(
          vec![
            Marked::plain("Expected at least "),
            Marked::plain(items(min).to_string()),
            Marked::plain(
              max
                .map(|m| format!(" and at most {m}"))
                .unwrap_or_default()
                .to_string(),
            ),
            Marked::plain(" but got "),
            Marked::of(Kind::Number, len.to_string()),
          ],
          locus(children),
        ),
        None => failed(
          vec![
            Marked::plain("Expected a countable value but got "),
            shown(&value),
          ],
          locus(children),
        ),
      }
    }
    "legacy:only-entries" => {
      let value = value_of(&children[0]);
      let allowed: Vec<String> = children[1..].iter().map(|c| plain_text(&value_of(c))).collect();
      match value {
        RuntimeValue::Object(members) => {
          let extra: Vec<&str> = members
            .keys()
            .filter(|k| !allowed.iter().any(|a| a == *k))
            .map(String::as_str)
            .collect();
          if extra.is_empty() {
            NodeResult::Ok
          } else {
            NodeResult::Error {
              message: format!("Unexpected member(s): {}", extra.join(", ")),
              path: locus(children),
              marks: None,
              found: Vec::new(),
            }
          }
        }
        other => failed(
          vec![Marked::plain("Expected an object but got "), shown(&other)],
          locus(children),
        ),
      }
    }

    "match:any" => match value_of(&children[0]) {
      RuntimeValue::Absent => NodeResult::Error {
        message: "Expected a value but it was absent".to_string(),
        path: locus(children),
        marks: None,
        found: Vec::new(),
      },
      _ => NodeResult::Value(RuntimeValue::Bool(true)),
    },
    "match:equality" => {
      let (actual, expected) = (value_of(&children[0]), value_of(&children[1]));
      if runtime_eq(&actual, &expected) {
        NodeResult::Value(RuntimeValue::Bool(true))
      } else {
        let mut pieces = vec![
          Marked::plain("Expected "),
          shown(&actual),
          Marked::plain(" to equal "),
          shown(&expected),
        ];
        // Octets display as their length, which says nothing when the lengths are the same.
        if let (RuntimeValue::Bytes(a), RuntimeValue::Bytes(e)) = (&actual, &expected) {
          let at = a
            .iter()
            .zip(e)
            .position(|(a, e)| a != e)
            .unwrap_or(a.len().min(e.len()));
          pieces.push(Marked::plain(", differing from byte "));
          pieces.push(Marked::of(Kind::Number, at.to_string()));
        }
        failed(pieces, locus(children))
      }
    }
    "match:type" => {
      let (actual, expected) = (value_of(&children[0]), value_of(&children[1]));
      if !matches!(actual, RuntimeValue::Absent) && kind_of(&actual) == kind_of(&expected) {
        NodeResult::Value(RuntimeValue::Bool(true))
      } else {
        failed(
          vec![
            Marked::plain("Expected "),
            Marked::plain(a_kind(kind_of(&expected)).to_string()),
            Marked::plain(" but got "),
            shown(&actual),
          ],
          locus(children),
        )
      }
    }
    "match:string" => match_kind(children, |v| matches!(v, RuntimeValue::String(_)), "string"),
    "match:boolean" => match_kind(children, |v| matches!(v, RuntimeValue::Bool(_)), "boolean"),
    "match:null" => match_kind(children, |v| matches!(v, RuntimeValue::Null), "null"),
    "match:number" => match_kind(children, |v| matches!(v, RuntimeValue::Number(_)), "number"),
    "match:integer" => match_kind(
      children,
      |v| matches!(v, RuntimeValue::Number(n) if is_written_integer(n)),
      "integer",
    ),
    "match:decimal" => match_kind(
      children,
      |v| matches!(v, RuntimeValue::Number(n) if !is_written_integer(n)),
      "decimal",
    ),
    "match:regex" => {
      let value = value_of(&children[0]);
      let pattern = plain_text(&value_of(&children[1]));
      match as_matchable_text(&value) {
        None => failed(
          vec![Marked::plain("Expected a string but got "), shown(&value)],
          locus(children),
        ),
        Some(text) => match regex::Regex::new(&pattern) {
          Err(err) => failed(
            vec![
              Marked::plain("Invalid regex "),
              quoted(&pattern),
              Marked::plain(": "),
              Marked::plain(err.to_string()),
            ],
            locus(children),
          ),
          Ok(re) if re.is_match(&text) => NodeResult::Value(RuntimeValue::Bool(true)),
          Ok(_) => failed(
            vec![
              Marked::plain("Expected "),
              quoted(&text),
              Marked::plain(" to match "),
              quoted(&pattern),
            ],
            locus(children),
          ),
        },
      }
    }
    "match:datetime" => match_temporal(children, "yyyy-MM-dd'T'HH:mm:ssXXX", "datetime"),
    "match:date" => match_temporal(children, "yyyy-MM-dd", "date"),
    "match:time" => match_temporal(children, "HH:mm:ss", "time"),
    "match:include" => {
      let value = value_of(&children[0]);
      let substring = plain_text(&value_of(&children[1]));
      match as_text(&value) {
        Some(text) if text.contains(&substring) => NodeResult::Value(RuntimeValue::Bool(true)),
        Some(text) => failed(
          vec![
            Marked::plain("Expected "),
            quoted(&text),
            Marked::plain(" to include "),
            quoted(&substring),
          ],
          locus(children),
        ),
        None => failed(
          vec![Marked::plain("Expected a string but got "), shown(&value)],
          locus(children),
        ),
      }
    }
    "match:content-type" => {
      let value = value_of(&children[0]);
      let expected = plain_text(&value_of(&children[1]));
      match content {
        None => NodeResult::Error {
          message: "no content component is loaded to detect content type".to_string(),
          path: locus(children),
          marks: None,
          found: Vec::new(),
        },
        Some(content) => match content.detect(&value, locus(children).as_deref(), &expected) {
          // By essence, as a media type is compared: case and parameters aside, and `text/*` names
          // every text type (component-interfaces spec §3.3).
          Some(detected) if crate::component::media_type_matches(&expected, &detected) => {
            NodeResult::Value(RuntimeValue::Bool(true))
          }
          Some(detected) => failed(
            vec![
              Marked::plain("Expected content type "),
              quoted(&expected),
              Marked::plain(" but detected "),
              quoted(&detected),
            ],
            locus(children),
          ),
          None => failed(
            vec![
              Marked::plain("Could not detect a content type for "),
              shown(&value),
            ],
            locus(children),
          ),
        },
      }
    }
    "match:semver" => {
      let value = value_of(&children[0]);
      match as_text(&value) {
        Some(text) if semver::Version::parse(&text).is_ok() => NodeResult::Value(RuntimeValue::Bool(true)),
        Some(text) => failed(
          vec![
            Marked::plain("Expected "),
            quoted(&text),
            Marked::plain(" to be a semantic version"),
          ],
          locus(children),
        ),
        None => failed(
          vec![Marked::plain("Expected a string but got "), shown(&value)],
          locus(children),
        ),
      }
    }
    "match:any-of" => {
      let value = value_of(&children[0]);
      let options: Vec<RuntimeValue> = children[1..].iter().map(value_of).collect();
      if options.iter().any(|o| runtime_eq(o, &value)) {
        NodeResult::Value(RuntimeValue::Bool(true))
      } else {
        let names = options.iter().map(display).collect::<Vec<_>>().join(", ");
        failed(
          vec![
            Marked::plain("Expected "),
            shown(&value),
            Marked::plain(" to be one of "),
            Marked::plain(names.to_string()),
          ],
          locus(children),
        )
      }
    }
    "legacy:min-type" => {
      match_type_with_bounds(children, Some(as_u64(&value_of(&children[2])).unwrap_or(0)), None)
    }
    "legacy:max-type" => {
      match_type_with_bounds(children, None, Some(as_u64(&value_of(&children[2])).unwrap_or(0)))
    }
    "legacy:min-max-type" => match_type_with_bounds(
      children,
      Some(as_u64(&value_of(&children[2])).unwrap_or(0)),
      Some(as_u64(&value_of(&children[3])).unwrap_or(0)),
    ),

    "legacy:header-value" | "legacy:header-text" => {
      let value = value_of(&children[0]);
      let expected = plain_text(&value_of(&children[1]));
      let matches = if name == "legacy:header-value" {
        media_type_values_match
      } else {
        header_text_matches
      };
      match as_header_text(&value) {
        None => failed(
          vec![Marked::plain("Expected a string but got "), shown(&value)],
          locus(children),
        ),
        Some(actual) if matches(&expected, &actual) => NodeResult::Value(RuntimeValue::Bool(true)),
        Some(actual) => failed(
          vec![
            Marked::plain("Expected "),
            quoted(&actual),
            Marked::plain(" to equal "),
            quoted(&expected),
          ],
          locus(children),
        ),
      }
    }

    // An XML element's child elements (ADR 0039): each child's name, once per child, from the
    // members that are not an attribute (`@`) or the element's own (`#`). What today's verifier
    // counts for a size rule on an element, and checks a response's unnamed children against.
    "legacy:xml-children" => match value_of(&children[0]) {
      RuntimeValue::Absent => NodeResult::Value(RuntimeValue::Absent),
      RuntimeValue::Object(members) => NodeResult::Value(RuntimeValue::Array(
        members
          .iter()
          .filter(|(name, _)| !name.starts_with('@') && !name.starts_with('#'))
          .flat_map(|(name, value)| {
            let count = match value {
              RuntimeValue::Array(items) => items.len(),
              _ => 1,
            };
            std::iter::repeat_n(RuntimeValue::String(name.clone()), count)
          })
          .collect(),
      )),
      other => failed(
        vec![Marked::plain("Expected an XML element but got "), shown(&other)],
        locus(children),
      ),
    },

    // An XML element has no child elements but those named (ADR 0039): today's "Unexpected child".
    // Its attributes (`@`) and its own members (`#`) are not children.
    "legacy:xml-only-children" => {
      let value = value_of(&children[0]);
      let allowed: Vec<String> = children[1..].iter().map(|c| plain_text(&value_of(c))).collect();
      match value {
        RuntimeValue::Object(members) => {
          let extra: Vec<String> = members
            .keys()
            .filter(|name| !name.starts_with('@') && !name.starts_with('#') && !allowed.contains(name))
            .map(|name| format!("<{name}/>"))
            .collect();
          match extra.len() {
            0 => NodeResult::Ok,
            1 => NodeResult::Error {
              message: format!("Unexpected child {}", extra[0]),
              path: locus(children),
              marks: None,
              found: Vec::new(),
            },
            _ => NodeResult::Error {
              message: format!("Unexpected children {}", extra.join(", ")),
              path: locus(children),
              marks: None,
              found: Vec::new(),
            },
          }
        }
        other => failed(
          vec![Marked::plain("Expected an XML element but got "), shown(&other)],
          locus(children),
        ),
      }
    }

    // A multipart part found where the pact has one, and of its kind (ADR 0040): a *field* has a
    // `Content-Disposition` and no file name, any other part is a *file*. Today's messages.
    "legacy:mime-part" => {
      let part = value_of(&children[0]);
      let kind = plain_text(&value_of(&children[1]));
      let name = plain_text(&value_of(&children[2]));
      let RuntimeValue::Object(members) = &part else {
        return failed(
          vec![
            Marked::plain("Expected a MIME part "),
            quoted(&name),
            Marked::plain(" but was missing"),
          ],
          locus(children),
        );
      };
      let disposition = matches!(
        members.get("headers"),
        Some(RuntimeValue::Object(headers)) if headers.contains_key("content-disposition")
      );
      let named_file = members
        .get("filename")
        .is_some_and(|filename| !matches!(filename, RuntimeValue::Absent));
      let found = if disposition && !named_file {
        "field"
      } else {
        "file"
      };
      if kind == found {
        NodeResult::Ok
      } else {
        failed(
          vec![
            Marked::plain("Expected a MIME "),
            Marked::plain(kind.to_string()),
            Marked::plain(" "),
            quoted(&name),
            Marked::plain(" but was "),
            Marked::plain(found.to_string()),
          ],
          locus(children),
        )
      }
    }

    // What a rule about text compares of a JSON value (ADR 0144): text as it is, and any other value
    // as today's verifier writes it, compact and with an object's members by name.
    "legacy:json-text" => NodeResult::Value(match value_of(&children[0]) {
      value @ (RuntimeValue::Absent | RuntimeValue::String(_) | RuntimeValue::Bytes(_)) => value,
      other => RuntimeValue::String(crate::contract::canonical::sorted(&other.to_json()).to_string()),
    }),

    // The octets a v1–v4 `contentType` rule reads of a JSON value (ADR 0145): those a string is the
    // base64 of, or else its text, and any other value's text as `legacy:json-text` writes it.
    "legacy:json-octets" => NodeResult::Value(match value_of(&children[0]) {
      value @ (RuntimeValue::Absent | RuntimeValue::Bytes(_)) => value,
      RuntimeValue::String(text) => {
        match base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &text) {
          Ok(octets) => RuntimeValue::Bytes(octets),
          Err(_) => RuntimeValue::String(text),
        }
      }
      other => RuntimeValue::String(crate::contract::canonical::sorted(&other.to_json()).to_string()),
    }),

    // The v1–v4 `contentType` rule: what the octets are detected as, never what they are labelled
    // (ADR 0145). `match:content-type`, a shape's, asks the content components instead.
    "legacy:content-type" => {
      let value = value_of(&children[0]);
      let expected = plain_text(&value_of(&children[1]));
      let octets = match &value {
        RuntimeValue::Bytes(octets) => octets.as_slice(),
        RuntimeValue::String(text) => text.as_bytes(),
        _ => {
          return failed(
            vec![
              Marked::plain("Expected content type "),
              quoted(&expected),
              Marked::plain(" but got "),
              shown(&value),
            ],
            locus(children),
          );
        }
      };
      match crate::legacy::content::octets_are(&expected, octets) {
        Ok(()) => NodeResult::Value(RuntimeValue::Bool(true)),
        Err(detected) => failed(
          vec![
            Marked::plain("Expected content type "),
            quoted(&expected),
            Marked::plain(" but detected "),
            quoted(&detected),
          ],
          locus(children),
        ),
      }
    }

    // A string read as today's verifier reads one against a type rule (ADR 0039): `number` and
    // `decimal` parse as a floating-point number, `integer` as an unsigned one, `boolean` is `true`
    // or `false`. Every v1–v4 value that is text — a path, a header, a query or form value, an XML
    // attribute or text — is compared this way.
    "legacy:parses-as" => {
      let value = value_of(&children[0]);
      let kind = plain_text(&value_of(&children[1]));
      match as_text(&value) {
        None => failed(
          vec![Marked::plain("Expected a string but got "), shown(&value)],
          locus(children),
        ),
        Some(text) => {
          let (parses, described) = match kind.as_str() {
            "number" | "decimal" => (text.parse::<f64>().is_ok(), "a number"),
            "integer" => (text.parse::<u64>().is_ok(), "an integer number"),
            "boolean" => (text == "true" || text == "false", "a boolean"),
            other => {
              return failed(
                vec![
                  quoted(other),
                  Marked::plain(" is not a kind a string can be read as"),
                ],
                locus(children),
              );
            }
          };
          if parses {
            NodeResult::Value(RuntimeValue::Bool(true))
          } else {
            failed(
              vec![
                Marked::plain("Expected "),
                quoted(&text),
                Marked::plain(" to match "),
                Marked::plain(described.to_string()),
              ],
              locus(children),
            )
          }
        }
      }
    }

    "legacy:body-type" => {
      // A third child is the type the octets were detected as, there only when the label gives none.
      let value = children
        .get(2)
        .map(value_of)
        .filter(|detected| matches!(detected, RuntimeValue::String(_)))
        .unwrap_or_else(|| value_of(&children[0]));
      let expected = plain_text(&value_of(&children[1]));
      match as_header_text(&value) {
        None if matches!(value, RuntimeValue::Absent | RuntimeValue::Null) => {
          NodeResult::Value(RuntimeValue::Bool(true))
        }
        Some(actual) if body_types_agree(&expected, &actual) => NodeResult::Value(RuntimeValue::Bool(true)),
        actual => failed(
          vec![
            Marked::plain("Expected a body of "),
            quoted(&expected),
            Marked::plain(" but the actual content type was "),
            quoted(&actual.unwrap_or_else(|| display(&value))),
          ],
          locus(children),
        ),
      }
    }

    // A produced message's content type against the pact's (staged plan S1.7): the check today's
    // verifier makes before it compares a message's contents (`match_message_contents`), stricter
    // than `legacy:body-type`'s. A message with no content type has the unknown one, `*/*`.
    "legacy:message-type" => {
      let value = value_of(&children[0]);
      let expected = plain_text(&value_of(&children[1]));
      let actual = as_text(&value).unwrap_or_else(|| "*/*".to_string());
      if message_types_equivalent(&expected, &actual) {
        NodeResult::Value(RuntimeValue::Bool(true))
      } else {
        NodeResult::Error {
          message: format!("Expected message with content type {expected} but was {actual}"),
          path: locus(children),
          marks: None,
          found: Vec::new(),
        }
      }
    }

    _ => failed(
      vec![Marked::plain("unknown or unavailable action "), quoted(name)],
      None,
    ),
  }
}

/// `legacy:body-type` (legacy only, ADR 0036): whether a reply labelled `actual` carries a body of the
/// pact's type `expected`, as today's verifier decides before it compares a body
/// (`pact_matching::match_body`). An unknown type on either side agrees (`*/*`, `text/*`, or a label
/// that is not a type at all), as does the same type and subtype, a `+suffix` aside, or a suffix type
/// whose suffix is the expected subtype (`application/hal+json` for `application/json`). The two XML
/// types, `application/xml` and `text/xml`, are one. When the pact's type has parameters, the label must
/// have the same ones, and the same suffix.
fn body_types_agree(expected: &str, actual: &str) -> bool {
  let parse = |value: &str| {
    let (base, params) = mime_parts(value);
    let base = base.to_ascii_lowercase();
    let mut params: Vec<(String, String)> = params
      .into_iter()
      .map(|(k, v)| match k.to_ascii_lowercase() {
        // Today's verifier reads both types with a parser that puts a charset, and no other value, in
        // lower case.
        k if k == "charset" => (k, v.to_ascii_lowercase()),
        k => (k, v),
      })
      .collect();
    params.sort();
    base
      .split_once('/')
      .map(|(main, sub)| (main.to_string(), sub.to_string(), params))
  };
  let (Some((e_main, e_sub, e_params)), Some((a_main, a_sub, a_params))) = (parse(expected), parse(actual))
  else {
    return true;
  };
  if [&e_main, &e_sub, &a_main, &a_sub].iter().any(|part| *part == "*") {
    return true;
  }
  let strict_xml = |main: &str, sub: &str| (main == "application" || main == "text") && sub == "xml";
  if e_params.is_empty() {
    let stem = |sub: &str| sub.rsplit_once('+').map_or(sub, |(stem, _)| stem).to_string();
    let suffix = a_sub.rsplit_once('+').map(|(_, suffix)| suffix);
    let same_main = e_main == a_main || (strict_xml(&e_main, &e_sub) && strict_xml(&a_main, "xml"));
    same_main && (stem(&e_sub) == stem(&a_sub) || suffix == Some(e_sub.as_str()))
  } else {
    let same = e_main == a_main && e_sub == a_sub;
    (same || (strict_xml(&e_main, &e_sub) && strict_xml(&a_main, &a_sub))) && e_params == a_params
  }
}

/// `legacy:message-type` (legacy only, staged plan S1.7): whether a produced message's content type
/// `actual` is equivalent to the pact's `expected`, as `pact_models`' `ContentType::is_equivalent_to`
/// decides. Two XML types (`application/xml`, `text/xml`) are equivalent when the pact's has no
/// parameters or the same ones. Otherwise the type and subtype must be the same, a `+suffix` aside,
/// and when the pact's has parameters the suffix and the parameters must be the same too. Unlike
/// `legacy:body-type`, an unknown type agrees with nothing but itself.
fn message_types_equivalent(expected: &str, actual: &str) -> bool {
  let parse = |value: &str| {
    let (base, params) = mime_parts(value);
    let base = base.to_ascii_lowercase();
    let mut params: Vec<(String, String)> = params
      .into_iter()
      .map(|(k, v)| (k.to_ascii_lowercase(), v.to_ascii_lowercase()))
      .collect();
    params.sort();
    let (main, sub) = base.split_once('/')?;
    let (sub, suffix) = match sub.split_once('+') {
      Some((sub, suffix)) => (sub.to_string(), Some(suffix.to_string())),
      None => (sub.to_string(), None),
    };
    Some((main.to_string(), sub, suffix, params))
  };
  let (Some(e), Some(a)) = (parse(expected), parse(actual)) else {
    return expected.trim().eq_ignore_ascii_case(actual.trim());
  };
  let strict_xml = |(main, sub, _, _): &(String, String, Option<String>, Vec<(String, String)>)| {
    (main == "application" || main == "text") && sub == "xml"
  };
  if strict_xml(&e) && strict_xml(&a) {
    e.3.is_empty() || e.3 == a.3
  } else if e.3.is_empty() {
    e.0 == a.0 && e.1 == a.1
  } else {
    e == a
  }
}

/// `legacy:min-type`/`legacy:max-type`/`legacy:min-max-type` (legacy only, plan task 3.5's
/// `MinType`/`MaxType`/`MinMaxType`): a `match:type` check, plus a size bound enforced only when
/// the resolved value is an **array** — v1–v4's own rule (`pact_matching`'s JSON matcher bounds
/// only `(Array, Array)`). A string's characters and an object's members are not items: on either,
/// these are a plain type check, so `''` under a `MinType` of 1 is a string, not a mismatch. A
/// cascaded rule never reaches here bounded — the legacy compiler reduces it to `match:type`.
fn match_type_with_bounds(children: &[Executed], min: Option<u64>, max: Option<u64>) -> NodeResult {
  let (actual, expected) = (value_of(&children[0]), value_of(&children[1]));
  if matches!(actual, RuntimeValue::Absent) || kind_of(&actual) != kind_of(&expected) {
    return failed(
      vec![
        Marked::plain("Expected "),
        Marked::plain(a_kind(kind_of(&expected)).to_string()),
        Marked::plain(" but got "),
        shown(&actual),
      ],
      locus(children),
    );
  }
  let len = match &actual {
    RuntimeValue::Array(items) => Some(items.len() as u64),
    _ => None,
  };
  match len {
    Some(len) if min.is_some_and(|min| len < min) => failed(
      vec![
        Marked::plain("Expected at least "),
        Marked::plain(items(min.unwrap_or(0)).to_string()),
        Marked::plain(" but got "),
        Marked::of(Kind::Number, len.to_string()),
      ],
      locus(children),
    ),
    Some(len) if max.is_some_and(|max| len > max) => failed(
      vec![
        Marked::plain("Expected at most "),
        Marked::plain(items(max.unwrap_or(0)).to_string()),
        Marked::plain(" but got "),
        Marked::of(Kind::Number, len.to_string()),
      ],
      locus(children),
    ),
    _ => NodeResult::Value(RuntimeValue::Bool(true)),
  }
}

fn match_kind(
  children: &[Executed],
  predicate: impl Fn(&RuntimeValue) -> bool,
  kind_name: &str,
) -> NodeResult {
  let value = value_of(&children[0]);
  if predicate(&value) {
    NodeResult::Value(RuntimeValue::Bool(true))
  } else {
    failed(
      vec![
        Marked::plain("Expected "),
        Marked::plain(a_kind(kind_name).to_string()),
        Marked::plain(" but got "),
        shown(&value),
      ],
      locus(children),
    )
  }
}

/// `format` absent means "any ISO-8601 string" (shape spec §4.2); a single representative pattern
/// stands in for the family of equivalent ISO-8601 spellings, which is a simplification a
/// prototype can afford and a golden corpus (task 3.7) is the place to prove or disprove.
fn match_temporal(children: &[Executed], default_format: &str, kind_name: &str) -> NodeResult {
  let value = value_of(&children[0]);
  let format = children
    .get(1)
    .map(|c| plain_text(&value_of(c)))
    .unwrap_or_else(|| default_format.to_string());
  match as_text(&value) {
    None => failed(
      vec![Marked::plain("Expected a string but got "), shown(&value)],
      locus(children),
    ),
    Some(text) => match pact_models::time_utils::validate_datetime(&text, &format) {
      Ok(()) => NodeResult::Value(RuntimeValue::Bool(true)),
      Err(err) => failed(
        vec![
          quoted(&text),
          Marked::plain(" is not a "),
          Marked::plain(kind_name.to_string()),
          Marked::plain(" in format "),
          quoted(&format),
          Marked::plain(": "),
          Marked::plain(err.to_string()),
        ],
        locus(children),
      ),
    },
  }
}

/// `legacy:header-value` (legacy only, plan task 3.5): v1–v4's default comparison of the two headers
/// they read as media types, `Accept` and `Content-Type` (`pact_models::headers::PARAMETERISED_HEADERS`),
/// is not plain string equality. Each comma-separated element is compared with the element at its
/// index, and there must be as many: a MIME-shaped element (`type/subtype; param=value; ...`) compares
/// the base type case-insensitively and requires every parameter named in `expected` to be present in
/// `actual` with a case-insensitively equal value — extra parameters on the actual side, or a different
/// parameter order, don't fail it (spec test cases `matches content type with charset`, `... with
/// parameters in different order`, `content type parameters do not match`). Anything else is exact,
/// case-sensitive equality (`header value is different case`), ignoring whitespace around the commas
/// (`whitespace after comma different`). Every other header is `legacy:header-text` (ADR 0083).
///
/// Deliberately an unnamespaced core action, not a component's: plan-grammar spec §4.4 lists it
/// as *legacy only*, alongside `legacy:array-contains` and `legacy:min-type`/`max-type` — it encodes
/// v1–v4's own specified default, the same way `legacy:only-entries` encodes v1–v4's closed-body
/// default, not a guess the kernel invented (kernel-boundary-review.md finding 2, resolved as
/// "no change" in that doc's task-4.2 resolution section).
fn media_type_values_match(expected: &str, actual: &str) -> bool {
  let expected: Vec<&str> = expected.split(',').map(str::trim).collect();
  let actual: Vec<&str> = actual.split(',').map(str::trim).collect();
  expected.len() == actual.len()
    && expected
      .iter()
      .zip(&actual)
      .all(|(expected, actual)| media_type_matches(expected, actual))
}

fn media_type_matches(expected: &str, actual: &str) -> bool {
  if !expected.contains(';') && !actual.contains(';') {
    return expected == actual;
  }
  let (expected_type, expected_params) = mime_parts(expected);
  let (actual_type, actual_params) = mime_parts(actual);
  expected_type.eq_ignore_ascii_case(&actual_type)
    && expected_params.iter().all(|(key, value)| {
      actual_params
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case(key) && v.eq_ignore_ascii_case(value))
    })
}

/// `legacy:header-text` (legacy only, ADR 0083): v1–v4's default comparison of a header they do not
/// read as a media type. Its text is compared exactly, a parameter as any other character, but for
/// whitespace around a comma, which RFC 9110 makes optional (`whitespace after comma different`).
fn header_text_matches(expected: &str, actual: &str) -> bool {
  expected
    .split(',')
    .map(str::trim)
    .eq(actual.split(',').map(str::trim))
}

fn mime_parts(value: &str) -> (String, Vec<(String, String)>) {
  let mut parts = value.split(';').map(str::trim);
  let base = parts.next().unwrap_or_default().to_string();
  let params = parts
    .filter_map(|p| p.split_once('='))
    .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
    .collect();
  (base, params)
}

fn is_empty(value: &RuntimeValue) -> bool {
  match value {
    RuntimeValue::String(s) => s.is_empty(),
    RuntimeValue::Array(items) => items.is_empty(),
    RuntimeValue::Object(members) => members.is_empty(),
    RuntimeValue::Bytes(bytes) => bytes.is_empty(),
    RuntimeValue::Absent | RuntimeValue::Null => true,
    _ => false,
  }
}

fn length_of_opt(value: &RuntimeValue) -> Option<u64> {
  match value {
    RuntimeValue::String(s) => Some(s.chars().count() as u64),
    RuntimeValue::Array(items) => Some(items.len() as u64),
    RuntimeValue::Object(members) => Some(members.len() as u64),
    RuntimeValue::Bytes(bytes) => Some(bytes.len() as u64),
    _ => None,
  }
}

fn length_of(value: &RuntimeValue) -> u64 {
  length_of_opt(value).unwrap_or(0)
}

fn as_u64(value: &RuntimeValue) -> Option<u64> {
  match value {
    RuntimeValue::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f as u64)),
    _ => None,
  }
}

fn as_text(value: &RuntimeValue) -> Option<String> {
  match value {
    RuntimeValue::String(s) => Some(s.clone()),
    RuntimeValue::Bytes(bytes) => std::str::from_utf8(bytes).ok().map(str::to_string),
    _ => None,
  }
}

/// A header's text, for the legacy actions that compare a header whole: [`as_text`], or a header's
/// values joined with `", "`, which is how a v1–v4 reply's headers are captured (ADR 0082 decision 6).
fn as_header_text(value: &RuntimeValue) -> Option<String> {
  match value {
    RuntimeValue::Array(values) => values
      .iter()
      .map(as_text)
      .collect::<Option<Vec<_>>>()
      .map(|values| values.join(", ")),
    other => as_text(other),
  }
}

/// [`as_text`], widened to numbers and booleans (v1-v4's `regex` matcher applies to a JSON number
/// or boolean body value too — spec test case `body/matches with integers` regexes a bare `4`).
fn as_matchable_text(value: &RuntimeValue) -> Option<String> {
  match value {
    RuntimeValue::Number(_) | RuntimeValue::Bool(_) => Some(plain_text(value)),
    other => as_text(other),
  }
}

/// A kind as a mismatch message names it: `a string`, `an integer`, `bytes`.
fn a_kind(kind: &str) -> String {
  match kind {
    "bytes" => kind.to_string(),
    _ if kind.starts_with(['a', 'e', 'i', 'o', 'u']) => format!("an {kind}"),
    _ => format!("a {kind}"),
  }
}

/// `1 item`, `2 items`.
fn items(n: u64) -> String {
  match n {
    1 => "1 item".to_string(),
    n => format!("{n} items"),
  }
}

fn kind_of(value: &RuntimeValue) -> &'static str {
  match value {
    RuntimeValue::Absent => "absent",
    RuntimeValue::Null => "null",
    RuntimeValue::Bool(_) => "boolean",
    RuntimeValue::Number(_) => "number",
    RuntimeValue::String(_) => "string",
    RuntimeValue::Array(_) => "array",
    RuntimeValue::Object(_) => "object",
    RuntimeValue::Bytes(_) => "bytes",
    RuntimeValue::Entry { .. } => "entry",
  }
}

/// Structural equality with the shape language's numeric rule (shape spec §4.2): `1` and `1.0`
/// are the same value.
fn runtime_eq(a: &RuntimeValue, b: &RuntimeValue) -> bool {
  match (a, b) {
    (RuntimeValue::Absent, RuntimeValue::Absent) | (RuntimeValue::Null, RuntimeValue::Null) => true,
    (RuntimeValue::Bool(x), RuntimeValue::Bool(y)) => x == y,
    (RuntimeValue::Number(x), RuntimeValue::Number(y)) => x.as_f64() == y.as_f64(),
    (RuntimeValue::String(x), RuntimeValue::String(y)) => x == y,
    (RuntimeValue::Bytes(x), RuntimeValue::Bytes(y)) => x == y,
    (RuntimeValue::Array(x), RuntimeValue::Array(y)) => {
      x.len() == y.len() && x.iter().zip(y).all(|(a, b)| runtime_eq(a, b))
    }
    (RuntimeValue::Object(x), RuntimeValue::Object(y)) => {
      x.len() == y.len()
        && x
          .iter()
          .all(|(k, v)| y.get(k).is_some_and(|v2| runtime_eq(v, v2)))
    }
    _ => false,
  }
}

/// A value's text, unquoted — the raw content of a `value:join`/`value:join-with`/`value:to-string`/`value:lower-case`/
/// `value:upper-case` result and of a parameter meant to be used as text (a regex pattern, a
/// `content-type`, a datetime format, `legacy:only-entries`' allowed key names), as opposed to
/// [`display`]'s job of describing a *compared* value inside a mismatch message. Conflating the
/// two quotes text that must not be quoted — a regex pattern, an error message built by `value:join` —
/// which is exactly the bug this split exists to make impossible to reintroduce by accident.
fn plain_text(value: &RuntimeValue) -> String {
  match value {
    RuntimeValue::String(s) => s.clone(),
    other => display(other),
  }
}

/// A failure whose message quotes values: `pieces` in order, with what each quotes marked (ADR
/// 0054). Its `message` is their text, as it was before it was marked.
fn failed(pieces: Vec<Marked>, path: Option<String>) -> NodeResult {
  let mut marked = Marked::new();
  for piece in pieces {
    marked.append(piece);
  }
  NodeResult::Error {
    message: marked.text(),
    path,
    marks: Some(Box::new(marked)),
    found: Vec::new(),
  }
}

/// A value as a message quotes it ([`display`]), marked as what it is.
fn shown(value: &RuntimeValue) -> Marked {
  let text = display(value);
  match value {
    RuntimeValue::String(_) => Marked::of(Kind::String, text),
    RuntimeValue::Number(_) => Marked::of(Kind::Number, text),
    RuntimeValue::Entry { .. } => Marked::plain(text),
    _ => Marked::of(Kind::Literal, text),
  }
}

/// Text a message quotes, as `'text'`, marked as a string.
fn quoted(text: &str) -> Marked {
  Marked::of(Kind::String, format!("'{text}'"))
}

fn display(value: &RuntimeValue) -> String {
  match value {
    RuntimeValue::Absent => "<absent>".to_string(),
    RuntimeValue::Null => "null".to_string(),
    RuntimeValue::Bool(b) => b.to_string(),
    RuntimeValue::Number(n) => n.to_string(),
    RuntimeValue::String(s) => format!("'{s}'"),
    RuntimeValue::Bytes(bytes) => super::render::render_bytes(bytes),
    RuntimeValue::Entry { key, .. } => format!("entry '{key}'"),
    RuntimeValue::Array(_) | RuntimeValue::Object(_) => {
      serde_json::to_string(&value.to_json()).unwrap_or_default()
    }
  }
}
