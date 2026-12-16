//! The suite as this SDK reads it (plan task 6.4): the cases under `conformance/cases`, loaded as
//! data. Nothing here is Rust's opinion about a case; the corpus is the file every driver reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// This SDK's language, as its report names it and `conformance/facades.json` names a facade's.
pub const LANGUAGE: &str = "rust";

/// This repository: the SDK is `sdks/rust` in it.
pub fn repo_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("../..")
    .canonicalize()
    .expect("the repository")
}

/// Where the executable specification is: `JANUS_SPEC`, an unpacked `janus-spec.tar.gz` from the
/// release the SDK pins, whose paths are this repository's; or this repository (staged plan S0.11).
pub fn spec_root() -> PathBuf {
  std::env::var_os("JANUS_SPEC")
    .filter(|s| !s.is_empty())
    .map_or_else(repo_root, PathBuf::from)
}

pub fn suite_root() -> PathBuf {
  spec_root().join("conformance")
}

pub fn read(path: &Path) -> Value {
  let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
  serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// One case: its document, and what the driver needs to know about it.
pub struct Case {
  pub id: String,
  pub category: String,
  pub covers: Vec<String>,
  pub document: Value,
}

impl Case {
  pub fn get(&self, member: &str) -> &Value {
    &self.document[member]
  }

  /// The file a case's subject in this language is: beside the case.
  pub fn subject(&self) -> Option<PathBuf> {
    self.document["subjects"][LANGUAGE]
      .as_str()
      .map(|file| suite_root().join("cases").join(&self.category).join(file))
  }
}

/// Every case this SDK runs, in id order: every case that is not a facade's or a framework's, every
/// case of a facade `facades.json` says Rust ships (ADR 0076 decision 2), and every framework case with
/// a subject for a Rust framework (ADR 0078 decision 5).
pub fn load_cases() -> Vec<Case> {
  let facades = read(&suite_root().join("facades.json"));
  let frameworks = read(&suite_root().join("frameworks.json"));
  let shipped = |facade: &str| facades["facades"][facade]["language"] == LANGUAGE;
  let ours = |framework: &str| frameworks["frameworks"][framework]["language"] == LANGUAGE;
  let mut cases = Vec::new();
  let root = suite_root().join("cases");
  for category in fs::read_dir(&root).expect("conformance/cases") {
    let category = category.expect("a category").path();
    for file in fs::read_dir(&category).expect("a category's cases") {
      let path = file.expect("a case").path();
      if path.extension().and_then(|e| e.to_str()) != Some("json") {
        continue;
      }
      let document = read(&path);
      let case = Case {
        id: document["id"].as_str().expect("a case's id").to_string(),
        category: document["category"]
          .as_str()
          .expect("a case's category")
          .to_string(),
        covers: document["covers"]
          .as_array()
          .into_iter()
          .flatten()
          .filter_map(|c| c.as_str().map(str::to_string))
          .collect(),
        document,
      };
      let runs = match case.category.as_str() {
        "framework" => case.document["subjects"]
          .as_object()
          .into_iter()
          .flatten()
          .any(|(f, _)| ours(f)),
        _ => case.document["facade"].as_str().is_none_or(shipped),
      };
      if runs {
        cases.push(case);
      }
    }
  }
  cases.sort_by(|a, b| a.id.cmp(&b.id));
  cases
}

/// Conformance id -> the behavioural-spec primitive whose `conformance` list names it.
pub fn primitives_of_ids() -> BTreeMap<String, String> {
  let spec = read(&spec_root().join("Documentation/specs/sdk-specification/behavioural-spec.json"));
  let mut primitives = BTreeMap::new();
  for primitive in spec["primitives"].as_array().expect("primitives") {
    let name = primitive["id"].as_str().expect("a primitive's id");
    for id in primitive["conformance"]
      .as_array()
      .into_iter()
      .flatten()
      .filter_map(Value::as_str)
    {
      primitives.insert(id.to_string(), name.to_string());
    }
  }
  primitives
}

/// Whether the case covers only primitives this SDK implements (ADR 0017: conformant is every case
/// of every primitive it implements passing).
pub fn implemented(case: &Case, primitives: &BTreeMap<String, String>) -> bool {
  let not: BTreeSet<&str> = crate::NOT_IMPLEMENTED.iter().copied().collect();
  !case
    .covers
    .iter()
    .any(|id| primitives.get(id).is_some_and(|p| not.contains(p.as_str())))
}
