//! Structs for storing and returning the result of the verification execution, as pact_verifier's,
//! filled from the engine's `verification/interaction-result` events.

use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::time::Duration;

use serde_json::{Map, Value, json};

/// One mismatch the engine found: where it is, what it says, and the plan action that found it
/// (engine-protocol spec §9.6). pact_matching's `Mismatch` named the part it was in; the engine's path
/// says it (`$.response.status`, `$.response.headers.content-type`, `$.response.body.id`).
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct Mismatch {
  /// The absolute path the mismatch is at, when it has one.
  pub path: Option<String>,
  /// What it says.
  pub mismatch: String,
  /// The plan action that found it.
  pub action: Option<String>,
}

impl Mismatch {
  /// The mismatch as one of the engine's `Mismatch` documents.
  pub(crate) fn from_json(mismatch: &Value) -> Mismatch {
    let text = |name: &str| mismatch.get(name).and_then(Value::as_str).map(str::to_string);
    Mismatch {
      path: text("path"),
      mismatch: text("message").unwrap_or_default(),
      action: text("action"),
    }
  }

  /// Returns the mismatch description
  pub fn description(&self) -> String {
    match &self.path {
      Some(path) => format!("{path}: {}", self.mismatch),
      None => self.mismatch.clone(),
    }
  }

  /// Converts the mismatch to a `Value` struct.
  pub fn to_json(&self) -> Value {
    let mut json = json!({ "mismatch": self.mismatch });
    if let Some(path) = &self.path {
      json["path"] = json!(path);
    }
    if let Some(action) = &self.action {
      json["action"] = json!(action);
    }
    json
  }
}

impl Display for Mismatch {
  fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
    f.write_str(&self.description())
  }
}

/// Result of verifying a Pact interaction
#[derive(Clone, Debug)]
pub struct VerificationInteractionResult {
  /// Interaction ID, this will only be set if the Pact was loaded from a Pact broker
  pub interaction_id: Option<String>,
  /// Interaction key (this will be set if the Pact is a V4 Pact)
  pub interaction_key: Option<String>,
  /// Name of the consumer of the Pact the interaction belongs to
  pub consumer: String,
  /// Name of the provider of the Pact the interaction belongs to
  pub provider: String,
  /// Descriptive text of the verification that was preformed
  pub description: String,
  /// Interaction description from the Pact file
  pub interaction_description: String,
  /// Names of the provider states of the interaction, in the order they are defined in the Pact
  pub provider_states: Vec<String>,
  /// Result of the verification
  pub result: Result<(), crate::MismatchResult>,
  /// If the Pact or interaction is pending
  pub pending: bool,
  /// Duration that the verification took
  pub duration: Duration,
}

/// Result of verifying a Pact
#[derive(Clone, Debug)]
pub struct VerificationResult {
  /// Results that occurred
  pub results: Vec<VerificationInteractionResult>,
  /// Output from the verification
  pub output: Vec<String>,
}

/// Main struct for returning the total verification execution result
#[derive(Debug, Clone, Default)]
pub struct VerificationExecutionResult {
  /// Overall pass/fail result
  pub result: bool,
  /// Notices provided by the Pact Broker
  pub notices: Vec<HashMap<String, String>>,
  /// Collected standard output
  pub output: Vec<String>,
  /// Errors that occurred, but are marked as pending
  pub pending_errors: Vec<(String, VerificationMismatchResult)>,
  /// Errors that occurred that are not considered pending
  pub errors: Vec<(String, VerificationMismatchResult)>,
  /// Result for each interaction that was verified
  pub interaction_results: Vec<VerificationInteractionResult>,
}

impl VerificationExecutionResult {
  /// Create a new VerificationExecutionResult with default values
  pub fn new() -> Self {
    VerificationExecutionResult {
      result: true,
      ..VerificationExecutionResult::default()
    }
  }
}

impl From<&VerificationExecutionResult> for Value {
  fn from(result: &VerificationExecutionResult) -> Value {
    let errors = |errors: &Vec<(String, VerificationMismatchResult)>| -> Vec<Value> {
      errors
        .iter()
        .map(|(e, r)| json!({ "interaction": e, "mismatch": Value::from(r) }))
        .collect()
    };
    json!({
      "result": result.result,
      "notices": result.notices,
      "output": result.output,
      "pendingErrors": errors(&result.pending_errors),
      "errors": errors(&result.errors),
      "interactionResults": result.interaction_results.iter().map(|r| {
        let mut attributes = Map::new();
        if let Some(interaction_id) = &r.interaction_id {
          attributes.insert("interactionId".to_string(), json!(interaction_id));
        }
        if let Some(interaction_key) = &r.interaction_key {
          attributes.insert("interactionKey".to_string(), json!(interaction_key));
        }
        attributes.insert("consumer".to_string(), json!(r.consumer));
        attributes.insert("provider".to_string(), json!(r.provider));
        attributes.insert("description".to_string(), json!(r.interaction_description));
        attributes.insert("providerStates".to_string(), json!(r.provider_states));
        attributes.insert("pending".to_string(), json!(r.pending));
        match &r.result {
          Ok(_) => {
            attributes.insert("result".to_string(), json!("OK"));
          }
          Err(err) => {
            attributes.insert("result".to_string(), json!("Error"));
            attributes.insert("mismatch".to_string(), Value::from(&VerificationMismatchResult::from(err)));
          }
        };
        attributes.insert("duration".to_string(), json!(format!("{:?}", r.duration)));
        Value::Object(attributes)
      }).collect::<Vec<_>>()
    })
  }
}

impl From<VerificationExecutionResult> for Value {
  fn from(result: VerificationExecutionResult) -> Value {
    Value::from(&result)
  }
}

/// Result of performing a match. This is a reduced version of crate::MismatchResult to make
/// it thread and panic boundary safe
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub enum VerificationMismatchResult {
  /// Response mismatches
  Mismatches {
    /// Mismatches that occurred
    mismatches: Vec<Mismatch>,
    /// Interaction ID if fetched from a pact broker
    interaction_id: Option<String>,
  },
  /// Error occurred
  Error {
    /// Error that occurred
    error: String,
    /// Interaction ID if fetched from a pact broker
    interaction_id: Option<String>,
  },
}

impl From<&crate::MismatchResult> for VerificationMismatchResult {
  fn from(result: &crate::MismatchResult) -> Self {
    match result {
      crate::MismatchResult::Mismatches {
        mismatches,
        interaction_id,
      } => VerificationMismatchResult::Mismatches {
        mismatches: mismatches.clone(),
        interaction_id: interaction_id.clone(),
      },
      crate::MismatchResult::Error(error, interaction_id) => VerificationMismatchResult::Error {
        error: error.clone(),
        interaction_id: interaction_id.clone(),
      },
    }
  }
}

impl From<&VerificationMismatchResult> for Value {
  fn from(result: &VerificationMismatchResult) -> Value {
    match result {
      VerificationMismatchResult::Mismatches {
        mismatches,
        interaction_id,
      } => json!({
        "type": "mismatches",
        "mismatches": mismatches.iter().map(Mismatch::to_json).collect::<Vec<_>>(),
        "interactionId": interaction_id.clone().unwrap_or_default()
      }),
      VerificationMismatchResult::Error {
        error,
        interaction_id,
      } => json!({
        "type": "error",
        "message": error,
        "interactionId": interaction_id.clone().unwrap_or_default()
      }),
    }
  }
}

impl From<VerificationMismatchResult> for Value {
  fn from(result: VerificationMismatchResult) -> Value {
    Value::from(&result)
  }
}
