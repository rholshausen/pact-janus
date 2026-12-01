//! The dimensions component operators contribute (component-interfaces spec §7.4, ADR 0119).
//!
//! What a component operator admits is its component's to say, so its dimensions are asked for.
//! [`resolve`] walks an interaction's shapes once, asks about each node whose operator declares a
//! `variant-facet`, checks the answer, and keeps it on the node. The variant space, the plan compiler
//! and the payload generator all read it there, so they cannot disagree about what a point means.

use super::model::{CoreShape, ShapeKind, ShapeNode};
use super::path;
use super::variant_space::{Dimension, Gate, Point, VariantSpace};
use crate::component::ComponentError;
use crate::error::{Problem, push_pointer_segment};
use crate::interaction_spec::InteractionSpec;
use crate::plan::{self, ActionApplier, Assignment};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Who says which dimensions an operator contributes.
pub trait FacetSource {
  /// The facet `operator`'s handshake entry declares, when it declares one.
  fn facet(&self, operator: &str) -> Option<&str>;
  /// `matcher/variant-space` for one node of `operator`.
  fn dimensions(&self, operator: &str, node: &Value, path: &str) -> Result<Vec<Value>, ComponentError>;
}

/// Why an interaction's contributed dimensions cannot be used.
#[derive(Debug)]
pub enum FacetError {
  /// A set that breaks one of ADR 0119 decision 6's rules: `interaction-invalid`.
  Invalid(Vec<Problem>),
  /// The component could not answer: `component-failed`.
  Component {
    operator: String,
    error: Box<ComponentError>,
  },
}

/// A node whose component contributed dimensions, and its dimension path.
#[derive(Debug, Clone)]
pub struct Contributed {
  pub path: String,
  pub node: ShapeNode,
}

/// Put the dimensions [`resolve`] already found back on one shape at the dimension path `at`, read again
/// from its JSON. No component is asked (ADR 0119 decision 3).
pub fn restore(shape: &mut ShapeNode, at: &str, contributed: &[Contributed]) {
  // The visit cannot fail.
  let _ = components(shape, at, "", &mut |node, at, _| {
    if let ShapeKind::Component {
      operator,
      raw,
      dimensions,
    } = &mut node.kind
    {
      let found = contributed.iter().find_map(|known| match &known.node.kind {
        ShapeKind::Component {
          operator: name,
          raw: members,
          dimensions,
        } if known.path == at && name == operator && members == raw => Some(dimensions),
        _ => None,
      });
      if let Some(found) = found {
        dimensions.clone_from(found);
      }
    }
    Ok(())
  });
}

/// Ask for, check and keep the dimensions of every node in `spec` whose operator declares a facet, and
/// answer those nodes.
pub fn resolve(spec: &mut InteractionSpec, source: &dyn FacetSource) -> Result<Vec<Contributed>, FacetError> {
  let mut walk = Walk {
    source,
    problems: Vec::new(),
    contributed: Vec::new(),
  };
  for (part, slots) in &mut spec.parts {
    for (slot, shape) in slots {
      let mut pointer = "/parts".to_string();
      push_pointer_segment(&mut pointer, part);
      push_pointer_segment(&mut pointer, slot);
      components(
        shape,
        &path::root(part, slot),
        &pointer,
        &mut |node, at, pointer| walk.ask(node, at, pointer),
      )?;
    }
  }
  if walk.problems.is_empty() {
    // Ids are the interaction's, and a path below a node may be another node's. Two core operators may
    // share one, as a member named `a.b` and a `b` inside `a` do, and that is not a component's error.
    let mut seen: HashMap<String, String> = HashMap::new();
    for Dimension { id, operator, .. } in crate::plan::variant_space(spec).dimensions {
      let Some(other) = seen.get(&id) else {
        seen.insert(id, operator);
        continue;
      };
      if let Some(component) = [&operator, other].into_iter().find(|name| name.contains(':')) {
        walk.problems.push(Problem {
          pointer: "/parts".to_string(),
          message: format!(
            "'{component}' contributes the dimension '{id}', which another operator already does"
          ),
        });
      }
    }
  }
  if walk.problems.is_empty() {
    Ok(walk.contributed)
  } else {
    Err(FacetError::Invalid(walk.problems))
  }
}

/// The first value `assignment` produces at one of `nodes` that the operator, narrowed by the same
/// points, does not admit: the operator, and why (ADR 0119 decision 5).
pub fn unproducible(
  nodes: &[Contributed],
  assignment: &Assignment,
  actions: &dyn ActionApplier,
) -> Option<(String, String)> {
  nodes.iter().find_map(|Contributed { path, node }| {
    let ShapeKind::Component {
      operator, dimensions, ..
    } = &node.kind
    else {
      return None;
    };
    if !dimensions.iter().any(|d| assignment.contains_key(&d.id)) {
      return None;
    }
    let value = crate::variant::generate::value(node, path, assignment);
    let shown = value.clone().unwrap_or(Value::Null);
    let compiled = plan::compile_value(node, path, assignment, None);
    let resolver = plan::CapturedValues::new().capture("$.value", plan::RuntimeValue::from_json(&shown));
    let executed = plan::execute_with(&compiled, &resolver, None, Some(actions));
    let admitted = value.is_some() && plan::outcome(&executed).0 == plan::Status::Matched;
    (!admitted).then(|| {
      (
        operator.clone(),
        format!(
          "the points selected at '{path}' produce {shown}, which '{operator}' narrowed to them does not admit"
        ),
      )
    })
  })
}

/// The first point `assignment` records that its component no longer declares: its dimension and name
/// (ADR 0119 decision 7). `operators` are the paths of the interaction's component operators. A
/// dimension elsewhere is a core operator's, and no component's to declare.
pub fn undeclared<'a>(
  space: &VariantSpace,
  operators: &[String],
  assignment: &'a Assignment,
) -> Option<(&'a str, &'a str)> {
  assignment.iter().find_map(|(id, point)| {
    let declared = space.dimensions.iter().find(|dimension| &dimension.id == id);
    let missing = match declared {
      Some(dimension) => {
        dimension.operator.contains(':') && !dimension.points.iter().any(|p| &p.name == point)
      }
      None => {
        let path = id.rsplit_once('#').map_or(id.as_str(), |(path, _)| path);
        operators.iter().any(|operator| within(operator, path))
      }
    };
    missing.then_some((id.as_str(), point.as_str()))
  })
}

/// The dimension path of every component operator in `spec`, whether or not it contributes a dimension.
pub fn operator_paths(spec: &InteractionSpec) -> Vec<String> {
  let mut paths = Vec::new();
  for (part, slots) in &mut spec.parts.clone() {
    for (slot, shape) in slots {
      // The visit cannot fail.
      let _ = components(shape, &path::root(part, slot), "", &mut |_, at, _| {
        paths.push(at.to_string());
        Ok(())
      });
    }
  }
  paths
}

/// Visit each component operator's node in `shape`, with its dimension path and its JSON pointer.
fn components(
  shape: &mut ShapeNode,
  at: &str,
  pointer: &str,
  visit: &mut dyn FnMut(&mut ShapeNode, &str, &str) -> Result<(), FacetError>,
) -> Result<(), FacetError> {
  let child = |segments: &[&str]| {
    let mut pointer = pointer.to_string();
    for segment in segments {
      push_pointer_segment(&mut pointer, segment);
    }
    pointer
  };
  let core = match &mut shape.kind {
    ShapeKind::Component { .. } => return visit(shape, at, pointer),
    ShapeKind::Core(core) => core,
  };
  match core {
    CoreShape::Optional { of } | CoreShape::Nullable { of } => components(of, at, &child(&["of"]), visit),
    CoreShape::OneOf { alternatives, .. } => {
      for (name, shape) in alternatives {
        let at = path::alternative(at, name);
        components(shape, &at, &child(&["alternatives", name]), visit)?;
      }
      Ok(())
    }
    CoreShape::EachLike { items, .. } => {
      components(items, &path::each_like_item(at), &child(&["items"]), visit)
    }
    CoreShape::EachEntry { keys, values, .. } => {
      if let Some(keys) = keys {
        components(keys, &path::each_entry_key(at), &child(&["keys"]), visit)?;
      }
      components(values, &path::each_entry_value(at), &child(&["values"]), visit)
    }
    CoreShape::Object { members } => {
      for (name, shape) in members {
        components(shape, &path::member(at, name), &child(&["members", name]), visit)?;
      }
      Ok(())
    }
    CoreShape::Array { entries } | CoreShape::Contains { entries } => {
      for (index, shape) in entries.iter_mut().enumerate() {
        let at = path::array_index(at, index);
        components(shape, &at, &child(&["entries", &index.to_string()]), visit)?;
      }
      Ok(())
    }
    _ => Ok(()),
  }
}

struct Walk<'a> {
  source: &'a dyn FacetSource,
  problems: Vec<Problem>,
  contributed: Vec<Contributed>,
}

impl Walk<'_> {
  /// Ask about one component operator's node, when its operator declares a facet.
  fn ask(&mut self, shape: &mut ShapeNode, at: &str, pointer: &str) -> Result<(), FacetError> {
    let example = shape.example.clone();
    let ShapeKind::Component {
      operator,
      raw,
      dimensions,
    } = &mut shape.kind
    else {
      return Ok(());
    };
    let Some(facet) = self.source.facet(operator) else {
      return Ok(());
    };
    let mut node: Map<String, Value> = raw.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    node.insert("shape".to_string(), Value::from(operator.as_str()));
    if let Some(example) = example {
      node.insert("example".to_string(), example.value);
      if let Some(encoded) = example.encoded {
        node.insert("encoded".to_string(), Value::from(encoded));
      }
    }
    let answer = self
      .source
      .dimensions(operator, &Value::Object(node), at)
      .map_err(|error| FacetError::Component {
        operator: operator.clone(),
        error: Box::new(error),
      })?;
    match read(&answer, operator, facet, at) {
      Ok(read) => {
        *dimensions = read;
        if !dimensions.is_empty() {
          let node = shape.clone();
          self.contributed.push(Contributed {
            path: at.to_string(),
            node,
          });
        }
      }
      Err(why) => self.problems.push(Problem {
        pointer: pointer.to_string(),
        message: format!("'{operator}' contributes dimensions this engine cannot use: {why}"),
      }),
    }
    Ok(())
  }
}

/// Whether `candidate` is the dimension path `base`, or one below it.
pub fn within(base: &str, candidate: &str) -> bool {
  candidate
    .strip_prefix(base)
    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[', '{', '@']))
}

/// A component's answer, read and checked (ADR 0119 decision 6).
fn read(answer: &[Value], operator: &str, facet: &str, at: &str) -> Result<Vec<Dimension>, String> {
  let mut dimensions: Vec<Dimension> = Vec::new();
  // Each dimension's ancestors, nearest last.
  let mut ancestors: HashMap<String, Vec<String>> = HashMap::new();
  for entry in answer {
    let text = |name: &str| entry.get(name).and_then(Value::as_str);
    let id = text("id").ok_or("a dimension has no 'id'")?;
    let path = text("path").unwrap_or(at);
    if text("facet") != Some(facet) {
      return Err(format!(
        "'{id}' is not of the facet '{facet}' its handshake declares"
      ));
    }
    if !within(at, path) || id != path::dimension_id(path, facet) {
      return Err(format!(
        "'{id}' is not '<path>#{facet}', with a path that is '{at}' or is below it"
      ));
    }
    if ancestors.contains_key(id) {
      return Err(format!("'{id}' is contributed twice"));
    }
    let points = read_points(entry, id)?;
    let default = text("default").ok_or_else(|| format!("'{id}' has no 'default'"))?;
    if !points.iter().any(|point| point.name == default) {
      return Err(format!(
        "'{id}' defaults to '{default}', which is not one of its points"
      ));
    }
    let gated_by = read_gates(entry, id, &dimensions)?;
    // A forest: the last dimension gated on is the parent, and any other is one of its ancestors.
    let mut chain = Vec::new();
    if let Some(parent) = gated_by.last() {
      chain = ancestors[&parent.dimension].clone();
      chain.push(parent.dimension.clone());
      if let Some(stray) = gated_by.iter().find(|gate| !chain.contains(&gate.dimension)) {
        return Err(format!(
          "its gates are not a forest: '{id}' is gated by both '{}' and '{}', and neither is inside the other",
          stray.dimension, parent.dimension
        ));
      }
    }
    ancestors.insert(id.to_string(), chain);
    dimensions.push(Dimension {
      id: id.to_string(),
      path: path.to_string(),
      facet: facet.to_string(),
      operator: operator.to_string(),
      points,
      default: default.to_string(),
      gated_by,
    });
  }
  Ok(dimensions)
}

fn read_points(entry: &Value, id: &str) -> Result<Vec<Point>, String> {
  let mut points: Vec<Point> = Vec::new();
  for point in entry
    .get("points")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let name = point
      .get("name")
      .and_then(Value::as_str)
      .filter(|name| !name.is_empty())
      .ok_or_else(|| format!("a point of '{id}' has no name"))?;
    if points.iter().any(|other| other.name == name) {
      return Err(format!("'{id}' has two points named '{name}'"));
    }
    let members = match point.get("members") {
      None => Map::new(),
      Some(Value::Object(members)) => members.clone(),
      Some(_) => return Err(format!("the 'members' of '{id}' at '{name}' are not an object")),
    };
    points.push(Point {
      name: name.to_string(),
      value: point.get("value").cloned(),
      size: None,
      members,
    });
  }
  if points.len() < 2 {
    return Err(format!("'{id}' has fewer than two points"));
  }
  Ok(points)
}

fn read_gates(entry: &Value, id: &str, earlier: &[Dimension]) -> Result<Vec<Gate>, String> {
  let mut gates = Vec::new();
  for gate in entry
    .get("gated-by")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
  {
    let text = |name: &str| gate.get(name).and_then(Value::as_str).unwrap_or_default();
    let (dimension, point) = (text("dimension"), text("point"));
    let known = earlier
      .iter()
      .any(|d| d.id == dimension && d.points.iter().any(|p| p.name == point));
    if !known {
      return Err(format!(
        "its gates are not a forest: '{id}' is gated by '{dimension}' at '{point}', which is not a point of a dimension before it"
      ));
    }
    gates.push(Gate {
      dimension: dimension.to_string(),
      point: point.to_string(),
    });
  }
  Ok(gates)
}

/// An operator's members with each point `assignment` selects laid over them, and the value those
/// points produce, when one has a value (ADR 0119 decisions 4 and 5).
pub fn narrowed(
  raw: &BTreeMap<String, Value>,
  dimensions: &[Dimension],
  assignment: &Assignment,
) -> (BTreeMap<String, Value>, Option<Value>) {
  let mut members = raw.clone();
  let mut value = None;
  for dimension in dimensions {
    let selected = assignment
      .get(&dimension.id)
      .and_then(|name| dimension.points.iter().find(|point| &point.name == name));
    if let Some(point) = selected {
      members.extend(point.members.iter().map(|(k, v)| (k.clone(), v.clone())));
      value = point.value.clone().or(value);
    }
  }
  (members, value)
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use serde_json::json;

  fn dimension(path: &str, gated_by: Value) -> Value {
    json!({ "id": format!("{path}#size"), "path": path, "facet": "size", "default": "small",
            "points": [ { "name": "small", "members": { "max": 1 }, "value": 1 }, { "name": "large" } ],
            "gated-by": gated_by })
  }

  fn refused(answer: Value) -> String {
    read(
      answer.as_array().unwrap(),
      "box:size",
      "size",
      "response.body.box",
    )
    .unwrap_err()
  }

  #[test]
  fn a_chain_of_gates_is_a_forest_and_is_kept() {
    let (a, b) = ("response.body.box", "response.body.box.lid");
    let answer = [
      dimension(a, json!([])),
      dimension(
        b,
        json!([ { "dimension": format!("{a}#size"), "point": "large" } ]),
      ),
    ];
    let read = read(&answer, "box:size", "size", a).expect("a forest");
    assert_eq!(read[1].gated_by[0].point, "large");
    assert_eq!(read[0].points[0].members["max"], 1);
  }

  #[rstest::rstest]
  #[case::cycle(json!([dimension("response.body.box", json!([ { "dimension": "response.body.box#size", "point": "large" } ]))]), "not a forest")]
  #[case::outside(json!([dimension("response.body.boxes", json!([]))]), "or is below it")]
  #[case::twice(json!([dimension("response.body.box", json!([])), dimension("response.body.box", json!([]))]), "contributed twice")]
  fn a_set_that_breaks_a_rule_is_refused(#[case] answer: Value, #[case] says: &str) {
    let why = refused(answer);
    assert!(why.contains(says), "{why}");
  }

  #[test]
  fn two_parents_that_are_not_nested_are_not_a_forest() {
    let gate = |path: &str| json!({ "dimension": format!("{path}#size"), "point": "large" });
    let (a, b) = ("response.body.box.a", "response.body.box.b");
    let why = refused(json!([
      dimension(a, json!([])),
      dimension(b, json!([])),
      dimension("response.body.box.c", json!([gate(a), gate(b)])),
    ]));
    assert!(why.contains("neither is inside the other"), "{why}");
  }

  #[test]
  fn a_selected_points_members_narrow_the_operator_and_an_unpinned_one_does_not() {
    let at = "response.body.box";
    let dimensions = read(&[dimension(at, json!([]))], "box:size", "size", at).unwrap();
    let raw = BTreeMap::from([("max".to_string(), json!(9))]);
    let pinned = Assignment::from([(format!("{at}#size"), "small".to_string())]);
    assert_eq!(
      narrowed(&raw, &dimensions, &pinned),
      (BTreeMap::from([("max".to_string(), json!(1))]), Some(json!(1)))
    );
    assert_eq!(narrowed(&raw, &dimensions, &Assignment::new()), (raw, None));
  }
}
