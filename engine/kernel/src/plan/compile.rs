//! The plan compiler (plan task 3.3, plan-grammar spec §5): shapes compile to plan structure,
//! operator by operator, per spec §5.2's table. Every core operator of the shape language
//! (design 2.2) is handled; a namespaced component operator compiles to a namespaced action and
//! is otherwise opaque, per shape spec §3.5's "the kernel treats them opaquely and MUST NOT
//! guess".
//!
//! **Pinning.** An [`Assignment`] is a partial map from dimension id (shape spec §6.2) to the
//! name of the point selected for it. A dimension the assignment does not mention compiles to its
//! general, branching form (spec §5.2's table); a dimension it does mention compiles to the
//! narrower form spec §5.1 and §7.1 describe. A point name that does not match any point the
//! operator actually has is treated the same as an absent entry — the general form — rather than
//! as an error: validating that an assignment names real dimensions and points is design 2.3's
//! business (the layer that actually enumerates them), not this compiler's, and a lenient
//! fallback here means a bad variant id degrades to "compiled unpinned" instead of a panic.
//!
//! **Substitution** (component-interfaces spec §6.3, ADR 0100). A content component may say which of
//! its actions stands for a value operator under its content type: CSV's `integer` is text that spells
//! one, `csv:integer`. In a slot that component decodes, the compiler emits that action where it would
//! have emitted the operator's core one, with the same children, and compiles everything else, every
//! structure and every pinned dimension, exactly as it does for any slot.

use super::model::{Literal, Node};
use super::value::member_path;
use crate::interaction_spec::InteractionSpec;
use crate::shape::variant_space::{VariantSpace, canonical_point_name, cardinality_region, compute_many};
use crate::shape::{CoreShape, Example, ShapeKind, ShapeNode, facets, members_by_name, path};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::BTreeMap;

/// Dimension id (shape spec §6.2) -> the name of the point pinned for it. Design 2.3 owns the
/// full variant-selection document (naming, sampling, provider-state linkage); this is the
/// minimal slice the compiler needs to narrow a shape (plan-grammar spec §5.1).
pub type Assignment = BTreeMap<String, String>;

/// The value operators a content component may substitute an action for (ADR 0100 decision 2): the
/// operators that check one value and contain no other shape. A structure is how variants are
/// pinned, a modifier decides whether a value is there at all, and `content-type` reads the arrival's
/// octets rather than the decoded document (ADR 0049), so none of those can be.
pub const SUBSTITUTABLE_OPERATORS: &[&str] = &[
  "any",
  "equality",
  "type",
  "string",
  "number",
  "integer",
  "decimal",
  "boolean",
  "null",
  "regex",
  "datetime",
  "date",
  "time",
  "include",
  "semver",
  "not-empty",
  "any-of",
];

/// What one slot's content component substitutes (ADR 0100): the component, the slot's declared type,
/// and each value operator's action under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Substitution {
  pub component: String,
  pub content_type: String,
  /// Shape operator name -> the component's action, for [`SUBSTITUTABLE_OPERATORS`] only.
  pub operators: BTreeMap<String, String>,
}

impl Substitution {
  /// What `explain` shows at the top of the slot, so a reader sees why `csv:integer` is where
  /// `match:integer` would be.
  fn annotation(&self) -> Node {
    let stands_for: Vec<String> = self
      .operators
      .iter()
      .map(|(operator, action)| format!("{operator} is {action}"))
      .collect();
    Node::annotation(format!(
      "decoded as {} by {}: {}",
      self.content_type,
      self.component,
      stands_for.join(", ")
    ))
  }
}

/// Each slot's substitution, by (part, slot).
pub type SlotSubstitutions = BTreeMap<(String, String), Substitution>;

/// Compile a whole interaction specification to a plan (plan-grammar spec §5), optionally under a
/// variant assignment. `variant_id` is stamped onto the result verbatim (design 2.3 names it);
/// pass `None` to compile the shape unpinned.
pub fn compile(
  spec: &InteractionSpec,
  assignment: &Assignment,
  variant_id: Option<&str>,
) -> super::model::Plan {
  compile_substituted(spec, assignment, variant_id, &SlotSubstitutions::new())
}

/// [`compile`], with the actions each slot's content component substitutes for value operators
/// (ADR 0100). A slot with a substitution begins with an annotation saying so.
pub fn compile_substituted(
  spec: &InteractionSpec,
  assignment: &Assignment,
  variant_id: Option<&str>,
  substitutions: &SlotSubstitutions,
) -> super::model::Plan {
  let mut part_nodes = Vec::new();
  for (part_name, part) in &spec.parts {
    let mut slot_nodes = Vec::new();
    for (slot_name, shape) in part {
      let root = path::root(part_name, slot_name);
      let substitution = substitutions
        .get(&(part_name.clone(), slot_name.clone()))
        .filter(|substitution| !substitution.operators.is_empty());
      let ctx = Ctx {
        cursor: Cursor::Absolute(format!("$.{root}")),
        labelled: root.clone(),
        at: root,
        assignment,
        substitution,
      };
      let mut children: Vec<Node> = substitution.map(Substitution::annotation).into_iter().collect();
      children.extend(compile_shape(shape, &ctx));
      slot_nodes.push(Node::container(Some(slot_name.clone()), children));
    }
    part_nodes.push(Node::container(Some(part_name.clone()), slot_nodes));
  }
  super::model::Plan {
    grammar: super::model::GRAMMAR_VERSION,
    root: Node::container(Some(spec.description.clone()), part_nodes),
    variant: variant_id.map(str::to_string),
  }
}

/// A plan that checks one value, captured as `$.value`, against `shape` as it is compiled at the
/// dimension path `at` under `assignment`: what a generated value is checked with (ADR 0119 decision 2).
pub fn compile_value(
  shape: &ShapeNode,
  at: &str,
  assignment: &Assignment,
  substitution: Option<&Substitution>,
) -> super::model::Plan {
  let ctx = Ctx {
    cursor: Cursor::Absolute("$.value".to_string()),
    labelled: at.to_string(),
    at: at.to_string(),
    assignment,
    substitution,
  };
  super::model::Plan {
    grammar: super::model::GRAMMAR_VERSION,
    root: Node::container(Some("value".to_string()), compile_shape(shape, &ctx)),
    variant: None,
  }
}

/// The variant space of a whole interaction specification: every part's every slot, in name
/// order, concatenated (shape spec §6.6) — the document design 2.3 (and, downstream, phase 4's
/// variant machinery) enumerates to select and sample variants.
pub fn variant_space(spec: &InteractionSpec) -> VariantSpace {
  let shapes = spec.parts.iter().flat_map(|(part, slots)| {
    slots
      .iter()
      .map(move |(slot, shape)| (path::root(part, slot), shape))
  });
  compute_many(shapes)
}

/// Where a compiled node resolves its value from: the interaction context (absolute), or the
/// current item on the iteration stack (relative — spec §2.1's `resolve-current`). Both variants
/// hold the path text ready to print (plan-grammar spec §3.1's sigils are part of the text, not a
/// separate rendering concern here).
#[derive(Debug, Clone)]
enum Cursor {
  Absolute(String),
  Relative(String),
}

impl Cursor {
  /// A member, quoted when its name has a character the plain form would end at (`.`, `{`, a
  /// space) or is empty, so `navigate` reads the member it names: an XML attribute in a namespace
  /// (`['@{urn:names}id']`, ADR 0039), a multipart part with no name (`['']`, ADR 0040), a JSON
  /// member named `a.b`.
  fn member(&self, name: &str) -> Cursor {
    match self {
      Cursor::Absolute(p) => Cursor::Absolute(member_path(p, name)),
      Cursor::Relative(p) => Cursor::Relative(member_path(p, name)),
    }
  }

  fn array_index(&self, index: usize) -> Cursor {
    match self {
      Cursor::Absolute(p) => Cursor::Absolute(format!("{p}[{index}]")),
      Cursor::Relative(p) => Cursor::Relative(format!("{p}[{index}]")),
    }
  }

  fn resolve(&self) -> Node {
    match self {
      Cursor::Absolute(p) => Node::resolve(p.clone()),
      Cursor::Relative(p) => Node::resolve_current(p.clone()),
    }
  }
}

/// The compiler's running position: where to resolve a value from ([`Cursor`]), where the tree is
/// dimensionally ([`path`]'s syntax, for dimension ids and container labels) and the assignment
/// pinning this compilation. Bundled together because every structural descent updates all three
/// in lockstep.
struct Ctx<'a> {
  cursor: Cursor,
  at: String,
  /// `at`, with each member named as a resolve names it ([`member_path`]): what a container's label
  /// prints, so a member no plain segment can hold (`''`, `a.b`) is labelled as it is resolved.
  /// `at` itself cannot change: it is the dimension ids' syntax, and variant ids are recorded.
  labelled: String,
  assignment: &'a Assignment,
  /// The slot's content component's substitutions, when it has any (ADR 0100).
  substitution: Option<&'a Substitution>,
}

impl<'a> Ctx<'a> {
  fn member(&self, name: &str) -> Ctx<'a> {
    Ctx {
      cursor: self.cursor.member(name),
      at: path::member(&self.at, name),
      labelled: member_path(&self.labelled, name),
      assignment: self.assignment,
      substitution: self.substitution,
    }
  }

  fn array_index(&self, index: usize) -> Ctx<'a> {
    Ctx {
      cursor: self.cursor.array_index(index),
      at: path::array_index(&self.at, index),
      labelled: path::array_index(&self.labelled, index),
      assignment: self.assignment,
      substitution: self.substitution,
    }
  }

  /// The item context inside an `each-like`/`contains`: a fresh relative cursor (`~>`), because a
  /// splat's expansion is what makes it current, not anything the enclosing cursor knew.
  /// `step` is the dimension path's own builder for the item (`[*]`, `{*}`, `{key}`, `[i]`), applied
  /// to both paths.
  fn iteration_item(&self, step: impl Fn(&str) -> String) -> Ctx<'a> {
    Ctx {
      cursor: Cursor::Relative("~>".to_string()),
      at: step(&self.at),
      labelled: step(&self.labelled),
      assignment: self.assignment,
      substitution: self.substitution,
    }
  }

  fn alternative(&self, name: &str) -> Ctx<'a> {
    Ctx {
      cursor: self.cursor.clone(),
      at: path::alternative(&self.at, name),
      labelled: path::alternative(&self.labelled, name),
      assignment: self.assignment,
      substitution: self.substitution,
    }
  }

  fn resolve(&self) -> Node {
    self.cursor.resolve()
  }

  /// The action a value operator compiles to here: the slot's content component's, when it
  /// substitutes one for `operator`, else the core action `core`. The children are the same either
  /// way (ADR 0100 decision 4).
  fn value_action(&self, operator: &str, core: &str, children: Vec<Node>) -> Node {
    let name = self
      .substitution
      .and_then(|substitution| substitution.operators.get(operator))
      .map(String::as_str)
      .unwrap_or(core);
    Node::action(name, children)
  }

  fn dim_id(&self, facet: &str) -> String {
    path::dimension_id(&self.at, facet)
  }

  /// The label a container at this position prints. Deliberately the full dimensional path
  /// (`"$.response.body.items[*].sku"`) rather than the shorter form the plan-grammar spec's
  /// worked examples show relative to an ancestor label — that shortening is a rendering nicety
  /// task 3.6 owns; every label here is unambiguous and traceable on its own.
  fn label(&self) -> String {
    format!("$.{}", self.labelled)
  }
}

fn compile_shape(shape: &ShapeNode, ctx: &Ctx) -> Vec<Node> {
  match &shape.kind {
    ShapeKind::Component {
      operator,
      raw,
      dimensions,
    } => {
      let (members, _) = facets::narrowed(raw, dimensions, ctx.assignment);
      vec![compile_component(operator, &members, ctx)]
    }
    ShapeKind::Core(core) => compile_core(core, shape.example.as_ref(), ctx),
  }
}

fn compile_core(core: &CoreShape, example: Option<&Example>, ctx: &Ctx) -> Vec<Node> {
  match core {
    CoreShape::Any => vec![ctx.value_action("any", "match:any", vec![ctx.resolve()])],
    CoreShape::Equality => vec![ctx.value_action(
      "equality",
      "match:equality",
      vec![ctx.resolve(), Node::value(example_literal(example))],
    )],
    CoreShape::Type => vec![ctx.value_action(
      "type",
      "match:type",
      vec![ctx.resolve(), Node::value(example_literal(example))],
    )],
    CoreShape::Kind(kind) => vec![ctx.value_action(
      kind.operator_name(),
      &format!("match:{}", kind.operator_name()),
      vec![ctx.resolve()],
    )],
    CoreShape::NotEmpty => vec![ctx.value_action("not-empty", "expect:not-empty", vec![ctx.resolve()])],
    CoreShape::Regex { pattern } => vec![ctx.value_action(
      "regex",
      "match:regex",
      vec![ctx.resolve(), Node::value(Literal::string(pattern))],
    )],
    CoreShape::Temporal { kind, format } => {
      let mut children = vec![ctx.resolve()];
      if let Some(format) = format {
        children.push(Node::value(Literal::string(format)));
      }
      vec![ctx.value_action(
        kind.operator_name(),
        &format!("match:{}", kind.operator_name()),
        children,
      )]
    }
    CoreShape::Include { substring } => vec![ctx.value_action(
      "include",
      "match:include",
      vec![ctx.resolve(), Node::value(Literal::string(substring))],
    )],
    CoreShape::ContentType { content_type } => vec![Node::action(
      "match:content-type",
      vec![ctx.resolve(), Node::value(Literal::string(content_type))],
    )],
    CoreShape::Semver => vec![ctx.value_action("semver", "match:semver", vec![ctx.resolve()])],
    CoreShape::Object { members } => compile_object(members, ctx),
    CoreShape::Array { entries } => compile_array(entries, ctx),
    CoreShape::EachLike { items, min, max } => compile_each_like(items, *min, *max, ctx),
    CoreShape::EachEntry {
      keys,
      values,
      min,
      max,
    } => compile_each_entry(keys.as_deref(), values, *min, *max, ctx),
    CoreShape::Contains { entries } => vec![
      Node::action("expect:array", vec![ctx.resolve()]),
      compile_contains(entries, ctx),
    ],
    CoreShape::Optional { of } => vec![compile_optional(of, ctx)],
    CoreShape::Forbidden => vec![Node::action("expect:absent", vec![ctx.resolve()])],
    CoreShape::Nullable { of } => vec![compile_nullable(of, ctx)],
    CoreShape::AnyOf { options } => vec![compile_any_of(options, ctx)],
    CoreShape::OneOf {
      discriminator,
      alternatives,
      ..
    } => vec![compile_one_of(discriminator, alternatives, ctx)],
  }
}

/// `object` (spec §5.2): `expect:object` for the kind it admits, then a container per named
/// member; nothing about unnamed ones (the must-ignore default, spec §4.3, is this absence — no
/// assertion is emitted for a member nobody named, and the kind assertion says nothing about them
/// either). Members by name, as the variant space visits them (ADR 0037): a plan does not change
/// when a shape is written in another order.
fn compile_object(members: &IndexMap<String, ShapeNode>, ctx: &Ctx) -> Vec<Node> {
  let mut nodes = vec![Node::action("expect:object", vec![ctx.resolve()])];
  nodes.extend(members_by_name(members).into_iter().map(|(name, member)| {
    let member_ctx = ctx.member(name);
    let children = compile_shape(member, &member_ctx);
    Node::container(Some(member_ctx.label()), children)
  }));
  nodes
}

/// `array` (spec §5.2): `expect:array` for the kind, `expect:count` for the fixed length, plus a
/// container per index — extra elements are not ignored (spec §4.3's deliberate asymmetry with
/// `object`), which is exactly what asserting the count achieves.
fn compile_array(entries: &[ShapeNode], ctx: &Ctx) -> Vec<Node> {
  let mut nodes = vec![
    Node::action("expect:array", vec![ctx.resolve()]),
    Node::action(
      "expect:count",
      vec![ctx.resolve(), Node::value(Literal::number(entries.len() as u64))],
    ),
  ];
  for (index, entry) in entries.iter().enumerate() {
    let entry_ctx = ctx.array_index(index);
    let children = compile_shape(entry, &entry_ctx);
    nodes.push(Node::container(Some(entry_ctx.label()), children));
  }
  nodes
}

/// `each-like` (spec §5.2): `expect:array` for the kind, `expect:size` for the cardinality
/// (narrowed to `expect:count` when the cardinality dimension is pinned), plus `flow:for-each` over a
/// `splat` of the elements, the item shape compiled once against `resolve-current`.
fn compile_each_like(items: &ShapeNode, min: u64, max: Option<u64>, ctx: &Ctx) -> Vec<Node> {
  let item_ctx = ctx.iteration_item(path::each_like_item);
  let item_node = Node::container(Some(item_ctx.label()), compile_shape(items, &item_ctx));
  let for_each = Node::action("flow:for-each", vec![Node::splat(vec![ctx.resolve()]), item_node]);
  let size_assertion = cardinality_assertion(ctx, min, max);
  vec![
    Node::action("expect:array", vec![ctx.resolve()]),
    size_assertion,
    for_each,
  ]
}

/// `each-entry` (spec §5.2): `expect:object` for the kind, then the same over entries, with the
/// key shape (if any) and the value
/// shape each checked against the current entry's `.key`/`.value` (spec §2.2's `entry` value
/// kind is what a `resolve-current` here is understood to address).
fn compile_each_entry(
  keys: Option<&ShapeNode>,
  values: &ShapeNode,
  min: u64,
  max: Option<u64>,
  ctx: &Ctx,
) -> Vec<Node> {
  let mut item_children = Vec::new();
  if let Some(keys) = keys {
    let key_ctx = ctx.iteration_item(path::each_entry_key);
    let key_ctx = Ctx {
      cursor: Cursor::Relative("~>.key".to_string()),
      ..key_ctx
    };
    item_children.push(Node::container(
      Some(key_ctx.label()),
      compile_shape(keys, &key_ctx),
    ));
  }
  let value_ctx = ctx.iteration_item(path::each_entry_value);
  let value_ctx = Ctx {
    cursor: Cursor::Relative("~>.value".to_string()),
    ..value_ctx
  };
  item_children.push(Node::container(
    Some(value_ctx.label()),
    compile_shape(values, &value_ctx),
  ));

  let item_node = Node::container(Some(ctx.label()), item_children);
  let for_each = Node::action("flow:for-each", vec![Node::splat(vec![ctx.resolve()]), item_node]);
  let size_assertion = cardinality_assertion(ctx, min, max);
  vec![
    Node::action("expect:object", vec![ctx.resolve()]),
    size_assertion,
    for_each,
  ]
}

/// The unpinned form is `expect:size` over `[min, max]`; a pinned point narrows to its region
/// (shape spec §6.4, ADR 0024) — `expect:count` when the region is one length, `expect:size` over
/// it when it is wider, which is what `min+1` is unless `max` sits right above it.
fn cardinality_assertion(ctx: &Ctx, min: u64, max: Option<u64>) -> Node {
  let dim_id = ctx.dim_id("cardinality");
  let region = ctx
    .assignment
    .get(&dim_id)
    .and_then(|point_name| cardinality_region(min, max, point_name));
  match region {
    Some((size, Some(upper))) if size == upper => Node::action(
      "expect:count",
      vec![ctx.resolve(), Node::value(Literal::number(size))],
    ),
    region => {
      let (lower, upper) = region.unwrap_or((min, max));
      Node::action(
        "expect:size",
        vec![
          ctx.resolve(),
          Node::value(Literal::number(lower)),
          Node::value(upper.map(Literal::number).unwrap_or_else(Literal::null)),
        ],
      )
    }
  }
}

/// `contains` (spec §5.2, emitted under an `expect:array`): opaque — each entry shape is checked
/// existentially against the array,
/// which this compiler represents with a relative cursor per entry rather than an addressed
/// position (there is none to give it; spec §8 already marks `contains`'s comparability opaque).
fn compile_contains(entries: &[ShapeNode], ctx: &Ctx) -> Node {
  let mut children = vec![ctx.resolve()];
  for (index, entry) in entries.iter().enumerate() {
    let entry_ctx = ctx.iteration_item(|at| path::array_index(at, index));
    children.push(Node::container(
      Some(entry_ctx.label()),
      compile_shape(entry, &entry_ctx),
    ));
  }
  Node::action("match:contains", children)
}

/// `optional` (spec §5.2): `flow:if` on `check:exists`; the present branch compiles `of` (spliced
/// directly, without a wrapping container, when it is already one node — spec's worked example
/// shows exactly this: `%flow:if(%check:exists(...), %match:datetime(...))`); pinning to `absent`
/// narrows to `expect:absent`, pinning to `present` narrows to `of` with no branch at all
/// (spec §7.1: the plan is narrower because the shape is).
fn compile_optional(of: &ShapeNode, ctx: &Ctx) -> Node {
  let dim_id = ctx.dim_id("presence");
  match ctx.assignment.get(&dim_id).map(String::as_str) {
    Some("absent") => Node::action("expect:absent", vec![ctx.resolve()]),
    Some("present") => as_single_unlabeled(compile_shape(of, ctx)),
    _ => Node::action(
      "flow:if",
      vec![
        Node::action("check:exists", vec![ctx.resolve()]),
        as_single_unlabeled(compile_shape(of, ctx)),
      ],
    ),
  }
}

/// `nullable` (spec §5.2): `flow:if` on `check:null`; the null branch is an explicit no-op (`flow:and`
/// with no children — the control family's identity element, used here because the `flow:if` grammar
/// needs a positional branch node and this shape has nothing to check once the value is null),
/// the non-null branch compiles `of`. Pinning to `null` narrows to `match:null`; pinning to
/// `non-null` narrows to `of` with no branch.
fn compile_nullable(of: &ShapeNode, ctx: &Ctx) -> Node {
  let dim_id = ctx.dim_id("nullability");
  match ctx.assignment.get(&dim_id).map(String::as_str) {
    // Pinned to null, it is the `null` operator's check, substituted as `null` is (ADR 0100).
    Some("null") => ctx.value_action("null", "match:null", vec![ctx.resolve()]),
    Some("non-null") => as_single_unlabeled(compile_shape(of, ctx)),
    _ => Node::action(
      "flow:if",
      vec![
        Node::action("check:null", vec![ctx.resolve()]),
        ok_node(),
        as_single_unlabeled(compile_shape(of, ctx)),
      ],
    ),
  }
}

/// `any-of` (spec §5.2): `match:any-of` over the literal options; pinned, it narrows to the
/// selected literal's `match:equality`, substituted as `equality` is (ADR 0100).
fn compile_any_of(options: &[Value], ctx: &Ctx) -> Node {
  let dim_id = ctx.dim_id("value");
  let pinned = ctx
    .assignment
    .get(&dim_id)
    .and_then(|point_name| options.iter().find(|o| canonical_point_name(o) == *point_name));
  if let Some(pinned) = pinned {
    return ctx.value_action(
      "equality",
      "match:equality",
      vec![ctx.resolve(), Node::value(Literal::from_json(pinned))],
    );
  }
  let mut children = vec![ctx.resolve()];
  children.extend(options.iter().map(|o| Node::value(Literal::from_json(o))));
  ctx.value_action("any-of", "match:any-of", children)
}

/// `one-of` (spec §5.2): nested `flow:if`/`check:equals` (or `flow:or` of them, when an alternative's
/// discriminator is an `any-of` rather than a bare literal) per alternative, ending in a `flow:error`
/// naming the discriminator value read; pinned, it narrows straight to the selected alternative's
/// compiled object — including its own discriminator member, which is a harmless redundancy
/// (rather than stripping it) that keeps this compiler agnostic to whether an alternative is
/// wrapped in `nullable` (spec §5.4).
fn compile_one_of(discriminator: &str, alternatives: &BTreeMap<String, ShapeNode>, ctx: &Ctx) -> Node {
  let dim_id = ctx.dim_id("alternative");
  let pinned = ctx.assignment.get(&dim_id).and_then(|point_name| {
    alternatives
      .get(point_name)
      .map(|shape| (point_name.clone(), shape))
  });
  if let Some((point_name, alt_shape)) = pinned {
    let alt_ctx = ctx.alternative(&point_name);
    return Node::container(Some(point_name), compile_shape(alt_shape, &alt_ctx));
  }

  let discriminator_cursor = ctx.cursor.member(discriminator);
  let mut chain = one_of_error_branch(discriminator, alternatives.keys(), &discriminator_cursor);
  for (alt_name, alt_shape) in alternatives.iter().rev() {
    let alt_ctx = ctx.alternative(alt_name);
    let condition = discriminator_condition(alt_shape, discriminator, &discriminator_cursor);
    let branch = Node::container(Some(alt_name.clone()), compile_shape(alt_shape, &alt_ctx));
    chain = Node::action("flow:if", vec![condition, branch, chain]);
  }
  chain
}

fn discriminator_literals(alt_shape: &ShapeNode, discriminator: &str) -> Vec<Value> {
  let members = match &alt_shape.kind {
    ShapeKind::Core(CoreShape::Object { members }) => members,
    ShapeKind::Core(CoreShape::Nullable { of }) => match &of.kind {
      ShapeKind::Core(CoreShape::Object { members }) => members,
      _ => return Vec::new(),
    },
    _ => return Vec::new(),
  };
  match members.get(discriminator).map(|m| &m.kind) {
    Some(ShapeKind::Core(CoreShape::Equality)) => members[discriminator]
      .example
      .as_ref()
      .map(|e| vec![e.value.clone()])
      .unwrap_or_default(),
    Some(ShapeKind::Core(CoreShape::AnyOf { options })) => options.clone(),
    _ => Vec::new(),
  }
}

fn discriminator_condition(
  alt_shape: &ShapeNode,
  discriminator: &str,
  discriminator_cursor: &Cursor,
) -> Node {
  let literals = discriminator_literals(alt_shape, discriminator);
  let checks: Vec<Node> = literals
    .iter()
    .map(|lit| {
      Node::action(
        "check:equals",
        vec![
          discriminator_cursor.resolve(),
          Node::value(Literal::from_json(lit)),
        ],
      )
    })
    .collect();
  match checks.len() {
    // Defensive only: well-formedness (spec §5.4) guarantees the discriminator names a literal or
    // an any-of, so this arm should be unreachable on validated input.
    0 => Node::action(
      "check:equals",
      vec![discriminator_cursor.resolve(), Node::value(Literal::null())],
    ),
    1 => checks.into_iter().next().expect("checked len == 1"),
    _ => Node::action("flow:or", checks),
  }
}

fn one_of_error_branch<'a>(
  discriminator: &str,
  alt_names: impl Iterator<Item = &'a String>,
  discriminator_cursor: &Cursor,
) -> Node {
  let names: Vec<&str> = alt_names.map(String::as_str).collect();
  let message = format!(
    "Expected {discriminator} to be one of {} but got ",
    names.join(", ")
  );
  Node::action(
    "flow:error",
    vec![Node::action(
      "value:join",
      vec![
        Node::value(Literal::string(message)),
        discriminator_cursor.resolve(),
      ],
    )],
  )
}

/// A component operator (shape spec §3.5): namespaced action, resolved value plus the operator's
/// raw configuration passed through unexamined, narrowed by the points its own dimensions are pinned
/// to (ADR 0119 decision 4) — the kernel "treats them opaquely and MUST NOT
/// guess" what a component's members mean.
fn compile_component(operator: &str, raw: &BTreeMap<String, Value>, ctx: &Ctx) -> Node {
  let config = Value::Object(raw.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
  Node::action(
    operator.to_string(),
    vec![ctx.resolve(), Node::value(Literal::from_json(&config))],
  )
}

/// Collapse to the single node when there is one; otherwise bundle into an unlabelled container.
/// Used exactly where a branch sits at the *same* dimensional path as its parent (`optional`'s
/// present branch, `nullable`'s non-null branch) and so has no label of its own to carry — unlike
/// an object member, an array index, an each-like item or a one-of alternative, which always get
/// [`Node::container`] with their own label regardless of child count.
fn as_single_unlabeled(mut nodes: Vec<Node>) -> Node {
  if nodes.len() == 1 {
    nodes.pop().expect("checked len == 1")
  } else {
    Node::container(None, nodes)
  }
}

/// The control family's identity element: an empty conjunction. Stands in for a positional `flow:if`
/// branch that this shape's narrowing makes trivially true (`nullable`'s null case).
fn ok_node() -> Node {
  Node::action("flow:and", vec![])
}

/// Well-formedness (shape spec §4.2) makes `example` required for `equality`/`type`; this
/// compiler assumes well-formed input (shape::parse's job) and falls back to `null` rather than
/// panicking if it is ever handed something else.
fn example_literal(example: Option<&Example>) -> Literal {
  example.map(Literal::from_example).unwrap_or_else(Literal::null)
}
