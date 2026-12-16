//! The Pact Broker's types a verification is configured with, as pact_verifier names them. Fetching
//! and publishing are the engine's broker client's (ADR 0032): this module has no client.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Structure to represent a HAL link
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
  /// Link name
  pub name: String,
  /// Link HREF
  pub href: Option<String>,
  /// If the link is templated (has expressions in the HREF that need to be expanded)
  pub templated: bool,
  /// Link title
  pub title: Option<String>,
}

impl Link {
  /// Create a link from serde JSON data
  pub fn from_json(link: &str, link_data: &Map<String, Value>) -> Link {
    Link {
      name: link.to_string(),
      href: link_data.get("href").map(text),
      templated: link_data
        .get("templated")
        .is_some_and(|t| t == &json!(true) || t == "true"),
      title: link_data.get("title").map(text),
    }
  }

  /// Converts the Link into a JSON representation
  pub fn as_json(&self) -> Value {
    let mut link = Map::new();
    if let Some(href) = &self.href {
      link.insert("href".to_string(), json!(href));
    }
    if let Some(title) = &self.title {
      link.insert("title".to_string(), json!(title));
    }
    link.insert("templated".to_string(), json!(self.templated));
    Value::Object(link)
  }
}

impl Default for Link {
  fn default() -> Self {
    Link {
      name: "link".to_string(),
      href: None,
      templated: false,
      title: None,
    }
  }
}

fn text(value: &Value) -> String {
  value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// One consumer version selector (https://docs.pact.io/pact_broker/advanced_topics/consumer_version_selectors/),
/// sent to the broker as it is written: the broker's vocabulary, which the engine does not interpret.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConsumerVersionSelector {
  /// Application name to filter the results on
  pub consumer: Option<String>,
  /// Tag
  pub tag: Option<String>,
  /// Fallback tag if Tag doesn't exist
  pub fallback_tag: Option<String>,
  /// Only select the latest (if false, this selects all pacts for a tag)
  pub latest: Option<bool>,
  /// Applications that have been deployed or released
  pub deployed_or_released: Option<bool>,
  /// Applications that have been deployed
  pub deployed: Option<bool>,
  /// Applications that have been released
  pub released: Option<bool>,
  /// Applications in a given environment
  pub environment: Option<String>,
  /// Applications with the default branch set in the broker
  pub main_branch: Option<bool>,
  /// Applications with the given branch
  pub branch: Option<String>,
  /// Applications that match the the provider version branch sent during verification
  pub matching_branch: Option<bool>,
  /// Fallback branch if branch doesn't exist
  pub fallback_branch: Option<String>,
}

impl ConsumerVersionSelector {
  /// The selector as the broker reads it: its members that are set, in its spelling.
  pub(crate) fn as_json(&self) -> Value {
    let mut selector = serde_json::to_value(self).unwrap_or_default();
    if let Value::Object(members) = &mut selector {
      members.retain(|_, value| !value.is_null());
    }
    selector
  }
}

/// Request to send to determine the pacts to verify. The engine's broker client writes its own from
/// the broker source (engine-protocol spec §8.3); this is pact_verifier's type, kept for a suite that
/// names it.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct PactsForVerificationRequest {
  /// Provider tags to use for determining pending pacts (if enabled)
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub provider_version_tags: Vec<String>,
  /// Enable pending pacts feature
  pub include_pending_status: bool,
  /// Find WIP pacts after given date
  pub include_wip_pacts_since: Option<String>,
  /// Detailed pact selection criteria
  pub consumer_version_selectors: Vec<ConsumerVersionSelector>,
  /// Current provider version branch if used
  pub provider_version_branch: Option<String>,
}
