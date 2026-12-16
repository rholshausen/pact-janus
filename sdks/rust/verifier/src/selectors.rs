//! Module to deal with consumer version selectors

use serde_json::{Value, from_value};

use crate::ConsumerVersionSelector;

/// Parses a vector of JSON into a vector of consumer version selectors
pub fn json_to_selectors(json: Vec<Value>) -> Vec<ConsumerVersionSelector> {
  json.into_iter().filter_map(|t| from_value(t).ok()).collect()
}

/// Converts a vector of tags to a vector of consumer version selectors
pub fn consumer_tags_to_selectors(tags: Vec<&str>) -> Vec<ConsumerVersionSelector> {
  tags
    .iter()
    .map(|t| ConsumerVersionSelector {
      tag: Some(t.to_string()),
      latest: Some(true),
      ..ConsumerVersionSelector::default()
    })
    .collect()
}
