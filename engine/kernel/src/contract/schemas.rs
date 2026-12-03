//! A contract's content schemas (contract-file spec §5.7, ADR 0123): what a content component needs to
//! read a slot as the consumer declared it, such as a protobuf message's descriptors. `content/compile`
//! answers them when an interaction is added; the contract keeps each once, by the digest of its octets,
//! and the interaction names the digests; every later content call for its slots is given them.

use super::{Contract, Interaction, Problem, SlotValue};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// A schema's octets: its base64 decoded, else its text. `None` for a value that is neither.
pub fn octets(schema: &SlotValue) -> Option<Vec<u8>> {
  let text = schema.content.as_str()?;
  match schema.encoded.as_deref() {
    Some("base64") => BASE64.decode(text).ok(),
    None | Some("text") => Some(text.as_bytes().to_vec()),
    Some(_) => None,
  }
}

/// The digest a schema is stored under: `sha256:` and the lower-case hexadecimal SHA-256 of its octets.
pub fn digest(schema: &SlotValue) -> Option<String> {
  let hex: String = Sha256::digest(octets(schema)?)
    .iter()
    .map(|byte| format!("{byte:02x}"))
    .collect();
  Some(format!("sha256:{hex}"))
}

/// The form a schema is stored in: its octets as base64, with no content type, so two components'
/// spellings of the same octets are one entry.
pub fn stored(schema: &SlotValue) -> Option<SlotValue> {
  Some(SlotValue {
    content: serde_json::Value::String(BASE64.encode(octets(schema)?)),
    encoded: Some("base64".to_string()),
    content_type: None,
  })
}

/// `schemas`, each once, keyed by its digest. A value with no octets is dropped: a component that
/// answers one has said nothing a reader could check.
pub fn keyed(schemas: &[SlotValue]) -> BTreeMap<String, SlotValue> {
  schemas
    .iter()
    .filter_map(|schema| Some((digest(schema)?, stored(schema)?)))
    .collect()
}

/// Record `schemas` for `interaction`: its `content-schemas` names their digests, in order, and `store`
/// keeps each value once.
pub fn record(interaction: &mut Interaction, schemas: &[SlotValue], store: &mut BTreeMap<String, SlotValue>) {
  let keyed = keyed(schemas);
  interaction.content_schemas = (!keyed.is_empty()).then(|| keyed.keys().cloned().collect());
  store.extend(keyed);
}

/// The schemas `interaction` names, from `contract`'s store, in the order it names them. A digest the
/// store lacks is skipped: [`check`] refuses such a contract when it is read.
pub fn of(contract: &Contract, interaction: &Interaction) -> Vec<SlotValue> {
  let Some(store) = &contract.content_schemas else {
    return Vec::new();
  };
  interaction
    .content_schemas
    .iter()
    .flatten()
    .filter_map(|named| store.get(named).cloned())
    .collect()
}

/// Every digest an interaction names has a value, and every value matches its digest (contract-file
/// spec §5.7): a problem at each that does not, which makes the contract `contract-invalid`.
pub fn check(contract: &Contract) -> Vec<Problem> {
  let mut problems = Vec::new();
  let store = contract.content_schemas.as_ref();
  for (index, interaction) in contract.interactions.iter().enumerate() {
    for (position, named) in interaction.content_schemas.iter().flatten().enumerate() {
      if store.is_none_or(|store| !store.contains_key(named)) {
        problems.push(Problem {
          pointer: format!("/interactions/{index}/content-schemas/{position}"),
          message: format!("the contract's content-schemas has no '{named}'"),
        });
      }
    }
  }
  for (named, schema) in store.into_iter().flatten() {
    if digest(schema).as_deref() != Some(named.as_str()) {
      let mut pointer = "/content-schemas".to_string();
      crate::error::push_pointer_segment(&mut pointer, named);
      problems.push(Problem {
        pointer,
        message: format!("the schema stored under '{named}' does not have that digest"),
      });
    }
  }
  problems
}

#[cfg(test)]
mod tests {
  use super::*;
  use pretty_assertions::assert_eq;
  use serde_json::json;

  fn schema(text: &str) -> SlotValue {
    SlotValue {
      content: json!(BASE64.encode(text)),
      encoded: Some("base64".to_string()),
      content_type: Some("application/vnd.example".to_string()),
    }
  }

  #[test]
  fn a_schema_is_kept_once_by_the_digest_of_its_octets_whatever_it_was_labelled() {
    let text = SlotValue {
      content: json!("abc"),
      encoded: None,
      content_type: None,
    };
    let keyed = keyed(&[schema("abc"), text]);
    assert_eq!(keyed.len(), 1);
    let (named, stored) = keyed.into_iter().next().unwrap();
    assert_eq!(
      named,
      "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(stored.content, json!("YWJj"));
    assert_eq!(stored.content_type, None);
  }
}
