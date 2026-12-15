//! The shape helpers and `template!`, as a test writes them: what each compiles to.

use pact_janus::shapes::{generated, integer, string};
use pact_janus::template;
use serde_json::json;

#[test]
fn a_template_compiles_by_the_literal_rule_keeping_member_order() {
  let compiled =
    template!({ "id": integer(1), "shape": "plain", "items": [1, null, { "a": true }] }).compile();
  assert_eq!(
    compiled.to_string(),
    json!({
      "shape": "object",
      "members": {
        "id": { "shape": "integer", "example": 1 },
        "shape": { "shape": "equality", "example": "plain" },
        "items": { "shape": "array", "entries": [
          { "shape": "equality", "example": 1 },
          { "shape": "equality", "example": null },
          { "shape": "object", "members": { "a": { "shape": "equality", "example": true } } }
        ] }
      }
    })
    .to_string()
  );
}

#[test]
fn a_key_may_be_an_expression_and_a_value_any_expression() {
  let key = "dynamic";
  let compiled = template!({ (key): string("s").clone(), "n": 1 + 1, }).compile();
  assert_eq!(compiled["members"]["dynamic"]["shape"], "string");
  assert_eq!(compiled["members"]["n"]["example"], 2);
}

#[test]
#[should_panic(expected = "a value has one generator")]
fn a_value_has_one_generator() {
  generated(generated(string("i"), "pact:Uuid"), "pact:RandomString");
}

#[test]
fn a_janus_may_be_shared_between_tests() {
  fn shared<T: Send + Sync>() {}
  shared::<pact_janus::Janus>();
}

#[test]
fn a_failing_test_prints_what_failed() {
  let error = pact_janus::Error::Embedding("the engine stopped answering".to_string());
  assert_eq!(format!("{error:?}"), "the engine stopped answering");
}
