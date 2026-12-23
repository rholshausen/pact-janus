//! Plan task 5.5, contract-file spec §8: **`upgrade/pact`** — a v1–v4 pact converted into a Janus
//! contract, and honest about everything it could not carry across.
//!
//! The conversion is not required to be lossless; it is required to say so. So most of what is
//! asserted here is the *findings* list, not the contract: an empty one is a claim, and a wrong
//! one is worse than a conversion that refused. The claim that the converted contract still
//! verifies the same provider the pact verifies lives in `legacy_verification.rs`, where the
//! provider is.

use pact_janus_kernel::legacy::upgrade::{self, Finding};
use serde_json::{Value, json};

fn fixture(name: &str) -> Value {
  let path = format!(
    "{}/tests/fixtures/legacy-pacts/{name}",
    env!("CARGO_MANIFEST_DIR")
  );
  let text = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("reading {path}: {err}"));
  serde_json::from_str(&text).unwrap_or_else(|err| panic!("parsing {path}: {err}"))
}

fn upgrade(pact: &Value) -> upgrade::Upgraded {
  upgrade::pact("test", pact).expect("a readable pact converts")
}

/// The shape document at one slot of one interaction.
fn shape<'a>(upgraded: &'a upgrade::Upgraded, index: usize, part: &str, slot: &str) -> &'a Value {
  upgraded.contract.interactions[index].parts[part]
    .get(slot)
    .unwrap_or_else(|| panic!("no {part}/{slot} slot"))
}

fn codes(findings: &[Finding]) -> Vec<&str> {
  findings.iter().map(|f| f.code.as_str()).collect()
}

fn find<'a>(findings: &'a [Finding], code: &str) -> &'a Finding {
  findings
    .iter()
    .find(|f| f.code == code)
    .unwrap_or_else(|| panic!("no '{code}' finding in {:?}", codes(findings)))
}

/// A v3 pact with one interaction, built around whatever request/response the caller wants.
fn pact_with(request: Value, response: Value) -> Value {
  json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [{ "description": "an interaction", "request": request, "response": response }],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  })
}

fn get_slash() -> Value {
  json!({ "method": "GET", "path": "/" })
}

// ---------------------------------------------------------------------------------------------
// §8.2 — matching rules become shapes
// ---------------------------------------------------------------------------------------------

#[test]
fn each_matcher_becomes_the_operator_the_table_names() {
  let response = json!({
    "status": 200,
    "body": {
      "plain": "x", "typed": "x", "pattern": "abc", "part": "abcdef",
      "count": 1, "whole": 1, "fraction": 1.5, "flag": true, "nothing": null,
      "filled": "x", "version": "1.2.3", "when": "2026-07-30T09:00:00Z"
    },
    "matchingRules": { "body": {
      "$.typed": { "matchers": [{ "match": "type" }] },
      "$.pattern": { "matchers": [{ "match": "regex", "regex": "a.c" }] },
      "$.part": { "matchers": [{ "match": "include", "value": "cde" }] },
      "$.count": { "matchers": [{ "match": "number" }] },
      "$.whole": { "matchers": [{ "match": "integer" }] },
      "$.fraction": { "matchers": [{ "match": "decimal" }] },
      "$.flag": { "matchers": [{ "match": "boolean" }] },
      "$.nothing": { "matchers": [{ "match": "null" }] },
      "$.filled": { "matchers": [{ "match": "notEmpty" }] },
      "$.version": { "matchers": [{ "match": "semver" }] },
      "$.when": { "matchers": [{ "match": "timestamp", "timestamp": "yyyy-MM-dd'T'HH:mm:ssXXX" }] }
    } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let members = &shape(&upgraded, 0, "response", "body")["members"];

  // No rule at a position is not a gap: it is what v1–v4 already meant by the example.
  assert_eq!(members["plain"], json!({ "shape": "equality", "example": "x" }));
  assert_eq!(members["typed"], json!({ "shape": "type", "example": "x" }));
  // A pact's regex matches the whole value and a shape's matches anywhere, so the pattern is
  // written anchored and the contract keeps the pact's verdicts (staged plan S1.18).
  assert_eq!(
    members["pattern"],
    json!({ "shape": "regex", "pattern": "^(?:a.c)$", "example": "abc" })
  );
  assert_eq!(
    members["part"],
    json!({ "shape": "include", "substring": "cde", "example": "abcdef" })
  );
  assert_eq!(members["count"]["shape"], json!("number"));
  assert_eq!(members["whole"]["shape"], json!("integer"));
  assert_eq!(members["fraction"]["shape"], json!("decimal"));
  assert_eq!(members["flag"]["shape"], json!("boolean"));
  assert_eq!(members["nothing"]["shape"], json!("null"));
  assert_eq!(members["filled"]["shape"], json!("not-empty"));
  assert_eq!(members["version"]["shape"], json!("semver"));
  // Format strings carry across character for character (spec §8.2).
  assert_eq!(
    members["when"],
    json!({ "shape": "datetime", "format": "yyyy-MM-dd'T'HH:mm:ssXXX",
            "example": "2026-07-30T09:00:00Z" })
  );
}

/// `min`/`max`/`minmax` on an array are the one row that changes the *structure*: they become
/// `each-like`'s own cardinality, and a bare `type` on an array becomes the same operator with the
/// default `eachLike` has always had.
#[test]
fn a_min_matcher_on_an_array_becomes_each_likes_cardinality() {
  let response = json!({
    "status": 200,
    "body": { "items": [{ "sku": "a" }] },
    "matchingRules": { "body": { "$.items": { "matchers": [{ "match": "type", "min": 2 }] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let items = &shape(&upgraded, 0, "response", "body")["members"]["items"];
  assert_eq!(items["shape"], json!("each-like"));
  assert_eq!(items["min"], json!(2));
  // The template is the first element, walked with the *same cascading* the plan compiler uses:
  // the rule declared on `$.items` reaches `$.items[0].sku` too, because nothing more specific was
  // declared closer to it — so the member is `type`, not a frozen `equality`.
  assert_eq!(
    items["items"],
    json!({ "shape": "object", "members": { "sku": { "shape": "type", "example": "a" } } })
  );
}

/// The bound belongs to the array that declared it. A nested array the rule only *cascades* to has
/// no bound of its own in v1–v4 — any length, empty included — so it becomes `each-like` with
/// `min: 0` and no `max`, rather than inheriting its ancestor's `min: 2`.
#[test]
fn a_cascaded_bound_does_not_size_a_nested_array() {
  let response = json!({
    "status": 200,
    "body": { "items": [{ "sku": "a", "tags": ["gift"] }] },
    "matchingRules": { "body": { "$.items": { "matchers": [{ "match": "type", "min": 2, "max": 5 }] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let items = &shape(&upgraded, 0, "response", "body")["members"]["items"];
  assert_eq!((&items["min"], &items["max"]), (&json!(2), &json!(5)));
  let tags = &items["items"]["members"]["tags"];
  assert_eq!(tags["shape"], json!("each-like"));
  assert_eq!(tags["min"], json!(0));
  assert!(tags.get("max").is_none(), "no bound was declared here: {tags}");
}

/// Phase-9 finding 2, ADR 0079 decision 3: a bare `type` on an array names no length, so v1–v4
/// admit `[]`, and the contract does too — `min: 0`, with nothing to report. A stated `min` is the
/// author's own bound and is kept.
#[test]
fn a_bare_type_on_an_array_admits_the_empty_list_as_v1_to_v4_do() {
  let response = json!({
    "status": 200,
    "body": { "items": [{ "sku": "a" }] },
    "matchingRules": { "body": { "$.items": { "matchers": [{ "match": "type" }] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let items = &shape(&upgraded, 0, "response", "body")["members"]["items"];
  assert_eq!(items["min"], json!(0));
  assert!(items.get("max").is_none(), "no bound was declared: {items}");
  assert!(
    !codes(&upgraded.findings).contains(&"rule-narrowed"),
    "{:?}",
    codes(&upgraded.findings)
  );

  let bounded = json!({
    "status": 200,
    "body": { "items": [{ "sku": "a" }] },
    "matchingRules": { "body": { "$.items": { "matchers": [{ "match": "type", "min": 1 }] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), bounded));
  let items = &shape(&upgraded, 0, "response", "body")["members"]["items"];
  assert_eq!(items["min"], json!(1));
  assert!(
    !codes(&upgraded.findings).contains(&"rule-narrowed"),
    "{:?}",
    codes(&upgraded.findings)
  );
}

/// An array with no rule asserted an exact list, and `array` is the operator that says so.
#[test]
fn an_array_with_no_rule_becomes_a_fixed_array() {
  let response = json!({ "status": 200, "body": { "items": ["a", "b"] } });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let items = &shape(&upgraded, 0, "response", "body")["members"]["items"];
  assert_eq!(items["shape"], json!("array"));
  assert_eq!(items["entries"].as_array().expect("entries").len(), 2);
}

/// Headers are `{name: [value, …]}` on the wire, so they convert to an `object` of `array`s — not
/// a flat string map, which would not match anything a transport produces.
#[test]
fn headers_convert_to_the_document_form_a_transport_actually_produces() {
  let response = json!({
    "status": 200,
    "headers": { "Content-Type": "application/json", "X-Trace": "abc" }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let headers = shape(&upgraded, 0, "response", "headers");
  assert_eq!(headers["shape"], json!("object"));
  assert_eq!(
    headers["members"]["x-trace"],
    json!({ "shape": "array", "entries": [{ "shape": "equality", "example": "abc" }] }),
    "names are lower-cased and values are a list, exactly as the HTTP component reads them back"
  );
  assert!(headers["members"].get("content-type").is_some());
}

// ---------------------------------------------------------------------------------------------
// §8.3 — the single example becomes the sole variant
// ---------------------------------------------------------------------------------------------

#[test]
fn the_single_example_becomes_the_sole_base_variant() {
  let upgraded = upgrade(&fixture("V3Consumer-ProviderStateService.json"));
  let selection = &upgraded.contract.interactions[0].selection;
  assert_eq!(selection.variants.len(), 1);
  assert_eq!(selection.variants[0].id, "base");
  assert!(
    selection.variants[0].assignment.is_empty(),
    "the base variant pins nothing"
  );
  assert_eq!(selection.report["strategy"], json!("base-only"));
  assert_eq!(selection.report["selected"], json!(1));
  // The one dimension is the reply's `Content-Type`, whose rule applies to each value it is sent
  // with, at least one (ADR 0082 decision 6): the base variant sends it once.
  assert_eq!(selection.report["space"]["size"], json!(2));
  assert_eq!(selection.report["space"]["dimensions"], json!(1));

  // Both examples ride with it — the pact's own request and response, byte for byte.
  let parts = &selection.variants[0].parts;
  assert_eq!(parts["request"]["method"].content, json!("POST"));
  assert_eq!(parts["response"]["status"].content, json!(200));
}

/// §8.3's own refinement: a converted `min` contributes a cardinality dimension, so the space is
/// bigger than one while the pact still demonstrates a single example. The invariant that holds
/// for *every* conversion is `selected: 1`, and the report says by how much the contract is
/// under-covered rather than hiding it.
#[test]
fn a_converted_cardinality_makes_the_space_larger_than_the_selection() {
  let response = json!({
    "status": 200,
    "body": { "items": [{ "sku": "a" }] },
    "matchingRules": { "body": { "$.items": { "matchers": [{ "match": "type", "min": 1 }] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let report = &upgraded.contract.interactions[0].selection.report;
  assert!(
    report["space"]["size"].as_u64().expect("a size") > 1,
    "each-like contributes a cardinality dimension: {report:?}"
  );
  assert_eq!(report["selected"], json!(1), "exactly one variant, always");
}

// ---------------------------------------------------------------------------------------------
// §8.4 — findings
// ---------------------------------------------------------------------------------------------

/// An empty `findings` list is a claim, and a strong one — one no HTTP request can earn, because
/// its v1–v4 query is closed and a shape cannot close one (ADR 0007). This is the pact that comes
/// closest: a rule at every position, no headers, no generators, no request body — and the opened
/// query is the one thing standing between it and exact.
#[test]
fn a_fully_ruled_pact_loses_only_its_closed_query() {
  let pact = pact_with(
    json!({
      "method": "GET", "path": "/orders/66",
      "matchingRules": {
        "method": { "$": { "matchers": [{ "match": "equality" }] } },
        "path": { "$": { "matchers": [{ "match": "regex", "regex": "/orders/\\d+" }] } }
      }
    }),
    json!({
      "status": 200,
      "headers": { "Content-Type": "application/json" },
      "body": { "id": "66" },
      "matchingRules": {
        "status": { "$": { "matchers": [{ "match": "equality" }] } },
        "header": { "Content-Type": { "matchers": [{ "match": "regex", "regex": "application/json.*" }] } },
        "body": { "$.id": { "matchers": [{ "match": "type" }] } }
      }
    }),
  );
  let upgraded = upgrade(&pact);
  assert_eq!(
    codes(&upgraded.findings),
    vec!["request-query-opened"],
    "everything else converted exactly, and said so"
  );
}

/// The shape language has no intersection operator, so an `AND` of two unrelated rules cannot be
/// carried. The narrower does not survive by accident — the first does, and the finding says the
/// others were dropped.
#[test]
fn an_and_of_unrelated_rules_keeps_the_first_and_reports_it_lossy() {
  let response = json!({
    "status": 200, "body": { "id": "abc" },
    "matchingRules": { "body": { "$.id": { "combine": "AND", "matchers": [
      { "match": "regex", "regex": "a.c" }, { "match": "include", "value": "b" }
    ] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  let finding = find(&upgraded.findings, "rule-unmapped");
  assert_eq!(finding.kind, "lossy");
  assert_eq!(finding.path, "/interactions/0/response/body/id");
  assert_eq!(
    finding.target.as_deref(),
    Some("/interactions/0/parts/response/body/members/id"),
    "a finding names the position in both documents"
  );
  assert_eq!(
    shape(&upgraded, 0, "response", "body")["members"]["id"]["shape"],
    json!("regex"),
    "the first rule survived"
  );
}

#[test]
fn an_or_combination_is_reported_as_its_own_kind_of_loss() {
  let response = json!({
    "status": 200, "body": { "id": "abc" },
    "matchingRules": { "body": { "$.id": { "combine": "OR", "matchers": [
      { "match": "regex", "regex": "a.c" }, { "match": "null" }
    ] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  assert_eq!(find(&upgraded.findings, "rule-combination-or").kind, "lossy");
}

/// pact-jvm's `unorderedMinArray` writes `ignore-order` with a `min`. `pact_models` reads it as a
/// plugin's rule, and today's verifier fails it, as `janus verify` does. Staged plan S2.17 and ADR
/// 0073: the contract names it as the `pact` component's operator, so it fails by name too, and
/// says so once, at the array, where it once became an `each-like` of the first element with
/// nothing reported. What the pact declares below the array is not walked: the rule is the whole
/// shape, as it is the pact's.
#[test]
fn an_ignore_order_rule_on_an_array_is_named_and_reported_at_the_array() {
  let response = json!({
    "status": 200, "body": { "items": [ { "sku": "A-1", "quantity": 2 }, { "sku": "B-2", "quantity": 1 } ] },
    "matchingRules": { "body": {
      "$.items": { "matchers": [ { "match": "ignore-order", "min": 1 } ] },
      "$.items[*].quantity": { "matchers": [ { "match": "integer" } ] }
    } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  assert_eq!(
    shape(&upgraded, 0, "response", "body")["members"]["items"],
    json!({
      "shape": "pact:ignore-order",
      "min": 1,
      "example": [ { "sku": "A-1", "quantity": 2 }, { "sku": "B-2", "quantity": 1 } ]
    })
  );
  let unmapped: Vec<&Finding> = upgraded
    .findings
    .iter()
    .filter(|f| f.code == "rule-unmapped")
    .collect();
  assert_eq!(
    unmapped.len(),
    1,
    "reported once, not at each element: {unmapped:?}"
  );
  assert_eq!(unmapped[0].kind, "lossy");
  assert_eq!(unmapped[0].path, "/interactions/0/response/body/items");
  assert_eq!(
    unmapped[0].target.as_deref(),
    Some("/interactions/0/parts/response/body/members/items")
  );
  assert!(
    unmapped[0].message.contains("'pact:ignore-order'"),
    "{}",
    unmapped[0].message
  );
  assert_eq!(
    upgraded.contract.interactions[0].requires, None,
    "no requirement, which would end the whole run before anything ran"
  );
}

/// The same holds for a scalar: a rule `pact_models` does not know fails today wherever it is.
#[test]
fn a_plugin_rule_on_a_scalar_is_named_too() {
  let response = json!({
    "status": 200, "body": { "card": "4111111111111111" },
    "matchingRules": { "body": { "$.card": { "matchers": [ { "match": "credit-card", "scheme": "visa" } ] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  assert_eq!(
    shape(&upgraded, 0, "response", "body")["members"]["card"],
    json!({ "shape": "pact:credit-card", "scheme": "visa", "example": "4111111111111111" })
  );
  assert_eq!(
    find(&upgraded.findings, "rule-unmapped").path,
    "/interactions/0/response/body/card"
  );
}

/// As one alternative of an OR, such a rule never matches, so it decides nothing and is left out:
/// the reply passes by the other, as it does today.
#[test]
fn a_plugin_rule_beside_another_in_an_or_decides_nothing() {
  let response = json!({
    "status": 200, "body": { "colours": [ "red", "green" ] },
    "matchingRules": { "body": { "$.colours": { "combine": "OR", "matchers": [
      { "match": "ignore-order" }, { "match": "type" }
    ] } } }
  });
  let upgraded = upgrade(&pact_with(get_slash(), response));
  assert_eq!(
    shape(&upgraded, 0, "response", "body")["members"]["colours"]["shape"],
    json!("each-like")
  );
  assert!(
    !codes(&upgraded.findings).contains(&"rule-unmapped")
      && !codes(&upgraded.findings).contains(&"rule-combination-or"),
    "{:?}",
    codes(&upgraded.findings)
  );
}

/// A dropped generator is lossy but never dangerous: it weakens what the contract can *produce*,
/// never what it *accepts*, and the message says so.
#[test]
fn generators_are_written_onto_the_shape_at_their_target() {
  let upgraded = upgrade(&fixture("V3Consumer-ProviderStateService.json"));
  assert!(
    !codes(&upgraded.findings).contains(&"generator-dropped"),
    "{:?}",
    codes(&upgraded.findings)
  );
  let generator = json!({
    "name": "pact:ProviderState",
    "config": { "dataType": "INTEGER", "expression": "userId" },
  });
  assert_eq!(
    shape(&upgraded, 0, "request", "body")["members"]["userId"]["generator"],
    generator
  );
  assert_eq!(
    shape(&upgraded, 0, "response", "body")["members"]["userId"]["generator"],
    generator
  );
  assert_eq!(
    shape(&upgraded, 0, "response", "headers")["members"]["location"]["entries"][0]["generator"]["name"],
    json!("pact:ProviderState")
  );
  // A request body a generator fills is read by the type the pact gives it.
  let evidence = &upgraded.contract.interactions[0].selection.variants[0].parts["request"]["body"];
  assert_eq!(evidence.encoded.as_deref(), Some("text"));
  assert!(
    evidence
      .content_type
      .as_deref()
      .is_some_and(|ct| ct.starts_with("application/json"))
  );
}

/// Staged plan S1.19: a generator is placed wherever today's verifier generates one, and dropped,
/// naming why, where it does not.
#[test]
fn a_generator_no_component_provides_or_today_ignores_is_dropped_and_said_so() {
  let upgraded = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/orders/1", "query": { "page": ["1", "2"] },
            "generators": {
              "path": { "type": "ProviderState", "expression": "/orders/${id}" },
              "query": { "page": { "type": "RandomInt", "min": 1, "max": 9 } } } }),
    json!({ "status": 200, "headers": { "Content-Type": "text/plain" }, "body": "x",
            "generators": {
              "status": { "type": "RandomInt", "min": 200, "max": 200 },
              "body": { "$": { "type": "RandomString" } },
              "header": { "Location": { "type": "MockServerURL", "example": "http://x/1", "regex": ".*(/1)$" } } } }),
  ));
  assert_eq!(
    shape(&upgraded, 0, "request", "path")["generator"]["name"],
    json!("pact:ProviderState")
  );
  for index in 0..2 {
    assert_eq!(
      shape(&upgraded, 0, "request", "query")["members"]["page"]["entries"][index]["generator"],
      json!({ "name": "pact:RandomInt", "config": { "min": 1, "max": 9 } })
    );
  }
  assert_eq!(
    shape(&upgraded, 0, "response", "status")["generator"]["name"],
    json!("pact:RandomInt")
  );
  let dropped: Vec<&str> = upgraded
    .findings
    .iter()
    .filter(|f| f.code == "generator-dropped")
    .map(|f| f.path.as_str())
    .collect();
  assert_eq!(
    dropped,
    vec![
      "/interactions/0/response/generators/body/$",
      "/interactions/0/response/generators/header/Location"
    ]
  );
}

/// v1–v4 request bodies reject members the pact did not name; ADR 0007 refuses closed objects
/// outright. The contract therefore admits more than the pact did, at exactly one position.
#[test]
fn an_opened_request_body_is_reported_because_the_contract_now_admits_more() {
  let upgraded = upgrade(&pact_with(
    json!({ "method": "POST", "path": "/", "body": { "id": 1 } }),
    json!({ "status": 200 }),
  ));
  assert_eq!(find(&upgraded.findings, "request-body-opened").kind, "lossy");
}

/// The query is closed in v1–v4 whether or not the pact wrote one down: a request with no query
/// admits none. Both open up in the contract, and both are reported — pointing at the query when
/// there is one, and at the request when there is nothing else to point at.
#[test]
fn an_opened_request_query_is_reported_with_or_without_a_query_in_the_pact() {
  let without = upgrade(&pact_with(get_slash(), json!({ "status": 200 })));
  let finding = find(&without.findings, "request-query-opened");
  assert_eq!(finding.kind, "lossy");
  assert_eq!(finding.path, "/interactions/0/request");
  assert_eq!(finding.target, None, "the contract has no query slot to point at");

  let with = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/", "query": "status=open" }),
    json!({ "status": 200 }),
  ));
  let finding = find(&with.findings, "request-query-opened");
  assert_eq!(finding.kind, "lossy");
  assert_eq!(finding.path, "/interactions/0/request/query");
  assert_eq!(
    finding.target.as_deref(),
    Some("/interactions/0/parts/request/query")
  );
}

/// ADR 0083: v1–v4 read parameters only in `Accept` and `Content-Type`. An `Accept` of one media type
/// becomes `http:media-type`, as a `Content-Type` does; an `Accept` of several is where the
/// conversion is least exact, and says so; any other header's parameters are text, compared
/// exactly on both sides, so nothing is narrowed.
#[test]
fn an_accept_header_is_compared_as_media_types_and_only_a_list_of_them_is_a_judgement() {
  let one = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/", "headers": { "Accept": "application/json;charset=utf-8" } }),
    json!({ "status": 200 }),
  ));
  assert_eq!(
    shape(&one, 0, "request", "headers")["members"]["accept"],
    json!({ "shape": "array", "entries": [{ "shape": "http:media-type",
            "type": "application/json;charset=utf-8", "example": "application/json;charset=utf-8" }] })
  );
  let finding = find(&one.findings, "rule-narrowed");
  assert_eq!(finding.kind, "note");
  assert!(finding.message.contains("Accept"), "{}", finding.message);
  assert!(
    one.contract.interactions[0]
      .requires
      .as_ref()
      .is_some_and(|requires| requires.iter().any(|r| r.component == "http"))
  );

  let several = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/", "headers": { "Accept": "application/json, text/plain" } }),
    json!({ "status": 200 }),
  ));
  assert!(
    several
      .findings
      .iter()
      .any(|f| f.code == "rule-narrowed" && f.kind == "judgement" && f.message.contains("Accept")),
    "{:?}",
    several.findings
  );

  let not_a_media_type = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/", "headers": { "Accept": "alligators" } }),
    json!({ "status": 200 }),
  ));
  assert_eq!(
    shape(&not_a_media_type, 0, "request", "headers")["members"]["accept"]["entries"][0]["shape"],
    "equality"
  );

  let other = upgrade(&pact_with(
    get_slash(),
    json!({ "status": 200, "headers": { "X-Format": "csv; header=present", "X-Trace": "abc" } }),
  ));
  assert!(
    !other.findings.iter().any(|f| f.code == "rule-narrowed"),
    "v1–v4 compare another header's parameters as text, exactly, as equality does: {:?}",
    other.findings
  );
}

/// ADR 0082 decision 5: a header v1–v4 compare as a list, with no rule, becomes `http:list` of its
/// elements, which the interaction then requires: `Accept`, which `pact_models` splits, and a value
/// with a comma, which v1–v4 compare ignoring the whitespace around it.
#[test]
fn a_header_compared_as_a_list_becomes_the_http_components_list() {
  let upgraded = upgrade(&pact_with(
    json!({ "method": "GET", "path": "/", "headers": { "Accept": "application/json, text/plain" } }),
    json!({ "status": 200, "headers": { "X-Accept-Version": "1,2" } }),
  ));
  assert_eq!(
    shape(&upgraded, 0, "request", "headers")["members"]["accept"],
    json!({ "shape": "http:list", "elements": ["application/json", "text/plain"],
            "example": ["application/json, text/plain"] })
  );
  assert_eq!(
    shape(&upgraded, 0, "response", "headers")["members"]["x-accept-version"],
    json!({ "shape": "http:list", "elements": ["1", "2"], "example": ["1,2"] })
  );
  let finding = find(&upgraded.findings, "rule-narrowed");
  assert_eq!(finding.kind, "note");
  assert!(finding.message.contains("http:list"), "{}", finding.message);
  let requires = upgraded.contract.interactions[0]
    .requires
    .as_ref()
    .expect("requires");
  assert!(requires.iter().any(|r| r.component == "http"));
}

/// ADR 0082 decision 6: a rule on a header applies to each value it is sent with, as today's
/// verifier applies it, so the header is an `each-like` of the rule's shape.
#[test]
fn a_rule_on_a_header_applies_to_each_of_its_values() {
  let upgraded = upgrade(&pact_with(
    get_slash(),
    json!({ "status": 200, "headers": { "X-Test": "1" },
            "matchingRules": { "header": { "X-Test": { "matchers": [ { "match": "regex", "regex": "\\d{1,4}" } ] } } } }),
  ));
  assert_eq!(
    shape(&upgraded, 0, "response", "headers")["members"]["x-test"],
    json!({ "shape": "each-like", "min": 1,
            "items": { "shape": "regex", "pattern": "^(?:\\d{1,4})$", "example": "1" } })
  );
}

/// ADR 0071: a `Content-Type` with no rule is compared as a media type, as v1–v4 compare it, by the
/// HTTP component's `http:media-type`, which the interaction then requires. Nothing is narrowed, and
/// the finding says what it became.
#[test]
fn a_content_type_with_no_rule_becomes_the_http_components_media_type() {
  let upgraded = upgrade(&pact_with(
    get_slash(),
    json!({ "status": 200, "headers": { "Content-Type": "application/json; charset=UTF-8" } }),
  ));
  assert_eq!(
    shape(&upgraded, 0, "response", "headers")["members"]["content-type"],
    json!({ "shape": "array", "entries": [{ "shape": "http:media-type",
      "type": "application/json; charset=UTF-8", "example": "application/json; charset=UTF-8" }] })
  );
  let requires: Vec<&str> = upgraded.contract.interactions[0]
    .requires
    .iter()
    .flatten()
    .map(|r| r.component.as_str())
    .collect();
  assert_eq!(requires, ["http"]);
  let finding = find(&upgraded.findings, "rule-narrowed");
  assert_eq!(finding.kind, "note");
  assert!(finding.message.contains("http:media-type"), "{}", finding.message);
}

/// A v4 pact with one interaction, answered with `body`.
fn v4_answering(body: Value) -> Value {
  json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{ "type": "Synchronous/HTTP", "description": "an interaction",
      "request": { "method": "GET", "path": "/" }, "response": { "status": 200, "body": body } }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  })
}

/// Staged plan S1.25: a body a built-in component reads declares its type and requires the component,
/// and its evidence is the pact's octets, as text where they are UTF-8. A multipart type is declared
/// without its boundary, which a reply names for itself (ADR 0047).
#[rstest::rstest]
#[case::text("Hello", "text/plain", "text/plain", "content/text")]
#[case::form(
  "a=1&b=x+y",
  "application/x-www-form-urlencoded",
  "application/x-www-form-urlencoded",
  "content/form"
)]
#[case::xml("<note>hi</note>", "application/xml", "application/xml", "content/xml")]
#[case::multipart(
  "--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nx\r\n--b--\r\n",
  "multipart/form-data; boundary=b",
  "multipart/form-data",
  "content/multipart"
)]
fn a_body_a_built_in_component_reads_declares_its_type(
  #[case] content: &str,
  #[case] content_type: &str,
  #[case] declared: &str,
  #[case] component: &str,
) {
  let upgraded = upgrade(&v4_answering(
    json!({ "content": content, "contentType": content_type, "encoded": false }),
  ));
  let interaction = &upgraded.contract.interactions[0];
  assert!(
    !codes(&upgraded.findings).contains(&"body-not-parsed"),
    "{:?}",
    codes(&upgraded.findings)
  );
  assert_eq!(
    interaction
      .content_types
      .as_ref()
      .map(|types| types["response"]["body"].as_str()),
    Some(declared)
  );
  assert_eq!(
    interaction
      .requires
      .as_ref()
      .map(|requires| requires[0].component.as_str()),
    Some(component)
  );
  let evidence = &interaction.selection.variants[0].parts["response"]["body"];
  assert_eq!(evidence.content, json!(content));
  assert_eq!(evidence.encoded.as_deref(), Some("text"));
  // The type as `pact_models` writes it, which is the one the pact's own verification uses.
  assert_eq!(
    evidence.content_type.as_deref(),
    Some(content_type.replace("; ", ";").as_str())
  );
}

/// ADR 0136 decision 5: v1–v4 compare a YAML body as octets or text and never as its document, so the
/// contract declares it as text, whatever its type, and its evidence keeps the pact's type.
#[rstest::rstest]
#[case("application/yaml")]
#[case("application/x-yaml")]
#[case("text/yaml")]
#[case("application/vnd.thing+yaml")]
fn a_yaml_body_is_declared_as_text(#[case] content_type: &str) {
  let upgraded = upgrade(&v4_answering(
    json!({ "content": "a: 1 # one\n", "contentType": content_type, "encoded": false }),
  ));
  let interaction = &upgraded.contract.interactions[0];
  assert_eq!(
    interaction.content_types.as_ref().unwrap()["response"]["body"],
    "text/plain"
  );
  assert_eq!(
    interaction.requires.as_ref().unwrap()[0].component,
    "content/text"
  );
  assert_eq!(
    shape(&upgraded, 0, "response", "body"),
    &json!({ "shape": "equality", "example": "a: 1 # one\n" })
  );
  let evidence = &interaction.selection.variants[0].parts["response"]["body"];
  assert_eq!(evidence.content_type.as_deref(), Some(content_type));
}

/// A part is read by its own label, so nothing in a contract can have a YAML one read as text: its body
/// is asserted about nowhere, and the conversion says so (staged plan S6.15).
#[test]
fn a_yaml_part_is_reported_and_its_body_admits_anything() {
  let body = "--b\r\nContent-Disposition: form-data; name=\"case\"; filename=\"c.yaml\"\r\n\
              Content-Type: application/vnd.thing+yaml\r\n\r\na: 1\r\n--b--\r\n";
  let upgraded = upgrade(&v4_answering(
    json!({ "content": body, "contentType": "multipart/form-data; boundary=b", "encoded": false }),
  ));
  let finding = find(&upgraded.findings, "body-not-parsed");
  assert_eq!(finding.kind, "lossy");
  assert!(finding.message.contains("'case'"), "{}", finding.message);
  let part = &shape(&upgraded, 0, "response", "body")["members"]["case"]["entries"][0]["members"];
  assert_eq!(part["body"], json!({ "shape": "any" }));
  assert_eq!(part["headers"]["members"]["content-type"]["shape"], "optional");
}

/// Staged plan S2.20: `pact_ffi` writes a multipart body's type without its boundary, which only the
/// `Content-Type` header names. The body is split at the header's, as today's verifier splits it, so
/// its parts are shaped: a `contentType` rule on a part becomes a `content-type` on its body, matched
/// against the part's own label (ADR 0077).
#[test]
fn a_multipart_body_whose_type_names_no_boundary_is_split_at_its_headers() {
  let body = "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"f.txt\"\r\n\
              Content-Type: text/plain\r\n\r\nhello\r\n--b--\r\n";
  let upgraded = upgrade(&json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [{
      "type": "Synchronous/HTTP",
      "description": "an upload",
      "request": {
        "method": "POST",
        "path": "/upload",
        "headers": { "Content-Type": ["multipart/form-data; boundary=b"] },
        "body": { "content": body, "contentType": "multipart/form-data", "encoded": false },
        "matchingRules": { "body": { "$.file": { "matchers": [{ "match": "contentType", "value": "text/plain" }] } } }
      },
      "response": { "status": 204 }
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  }));
  assert!(
    !codes(&upgraded.findings).contains(&"body-not-parsed"),
    "{:?}",
    codes(&upgraded.findings)
  );
  let interaction = &upgraded.contract.interactions[0];
  assert_eq!(
    interaction
      .content_types
      .as_ref()
      .map(|types| types["request"]["body"].as_str()),
    Some("multipart/form-data")
  );
  assert_eq!(
    shape(&upgraded, 0, "request", "body")["members"]["file"]["entries"][0]["members"]["body"],
    json!({ "shape": "content-type", "content-type": "text/plain", "example": "hello" })
  );
}

/// ADR 0146 decision 5: a contract reads a label that a v1–v4 `contentType` rule never does, so a rule for
/// another type becomes a shape nothing passes, and the upgrade says so. A label that says no type does not
/// contradict one.
#[rstest::rstest]
#[case::another("text/plain", "application/json", true)]
#[case::the_same("application/json; charset=utf-8", "application/json", false)]
#[case::octets("application/octet-stream", "application/json", false)]
fn a_content_type_rule_that_contradicts_the_label_is_reported(
  #[case] label: &str,
  #[case] rule: &str,
  #[case] contradicted: bool,
) {
  let rule = json!({ "matchers": [{ "match": "contentType", "value": rule }] });
  let part = format!(
    "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"f\"\r\nContent-Type: {label}\r\n\r\n{{}}\r\n--b--\r\n"
  );
  for (body, rules) in [
    (
      json!({ "content": "{}", "contentType": label, "encoded": false }),
      json!({ "$": rule }),
    ),
    (
      json!({ "content": part, "contentType": "multipart/form-data; boundary=b", "encoded": false }),
      json!({ "$.file": rule }),
    ),
  ] {
    let mut pact = v4_answering(body);
    pact["interactions"][0]["response"]["matchingRules"] = json!({ "body": rules });
    let upgraded = upgrade(&pact);
    let said: Vec<_> = upgraded
      .findings
      .iter()
      .filter(|f| f.code == "rule-narrowed" && f.message.contains("refuses every reply"))
      .collect();
    assert_eq!(said.len(), usize::from(contradicted), "{:?}", upgraded.findings);
  }
}

/// Octets no component claims are left undeclared, which an undeclared slot already means (ADR 0036
/// decision 2), and shaped as bytes with a base64 example.
#[test]
fn a_binary_body_is_bytes_and_undeclared() {
  let upgraded = upgrade(&v4_answering(
    json!({ "content": "AAEC/w==", "contentType": "image/png", "encoded": "base64" }),
  ));
  let interaction = &upgraded.contract.interactions[0];
  assert_eq!(interaction.content_types, None);
  assert_eq!(interaction.requires, None);
  assert_eq!(
    shape(&upgraded, 0, "response", "body"),
    &json!({ "shape": "equality", "example": "AAEC/w==", "encoded": "base64" })
  );
}

/// A body that is not what its type says is still carried across and asserted about nowhere, and a
/// text body that is not UTF-8 is compared as octets, as the pact's verification compares it.
#[test]
fn a_body_that_is_not_its_type_is_reported() {
  let malformed = upgrade(&v4_answering(
    json!({ "content": "<unclosed", "contentType": "application/xml", "encoded": false }),
  ));
  assert_eq!(find(&malformed.findings, "body-not-parsed").kind, "lossy");
  assert!(!malformed.contract.interactions[0].parts["response"].contains_key("body"));
  assert!(malformed.contract.interactions[0].selection.variants[0].parts["response"].contains_key("body"));

  let latin1 = upgrade(&v4_answering(
    json!({ "content": "/w==", "contentType": "text/plain", "encoded": "base64" }),
  ));
  assert_eq!(find(&latin1.findings, "body-not-parsed").kind, "judgement");
  assert_eq!(shape(&latin1, 0, "response", "body")["encoded"], json!("base64"));
  assert_eq!(latin1.contract.interactions[0].content_types, None);
}

/// A form is closed in a response too (`legacy:only-entries`), and a shape is not; a number rule on
/// text is the pattern the text is read by.
#[test]
fn a_form_body_says_it_admits_more_names_and_reads_its_text() {
  let upgraded = upgrade(&pact_with(
    get_slash(),
    json!({ "status": 200, "headers": { "Content-Type": "application/x-www-form-urlencoded" }, "body": "n=17",
            "matchingRules": { "body": { "$.n": { "matchers": [{ "match": "integer" }] } } } }),
  ));
  assert_eq!(find(&upgraded.findings, "response-body-opened").kind, "lossy");
  assert_eq!(find(&upgraded.findings, "rule-as-pattern").kind, "note");
  assert_eq!(
    shape(&upgraded, 0, "response", "body"),
    &json!({ "shape": "object", "members": { "n": { "shape": "array", "entries": [
      { "shape": "regex", "pattern": "^\\+?[0-9]+$", "example": "17" }
    ] } } })
  );
}

/// A pact that names no `Content-Type` header checks the reply's type before its body; the contract
/// checks it on the header, a reply with none passing, and says what the pattern does not admit.
#[test]
fn a_body_with_no_content_type_header_checks_the_type_on_the_header() {
  let upgraded = upgrade(&pact_with(get_slash(), json!({ "status": 200, "body": "Hello" })));
  let finding = find(&upgraded.findings, "body-type-on-header");
  assert_eq!(finding.kind, "judgement");
  assert_eq!(
    finding.target.as_deref(),
    Some("/interactions/0/parts/response/headers/members/content-type")
  );
  let header = &shape(&upgraded, 0, "response", "headers")["members"]["content-type"];
  assert_eq!(header["shape"], json!("optional"));
  assert_eq!(header["of"]["entries"][0]["example"], json!("text/plain"));

  // A pact that names one checks it there already.
  let named = upgrade(&pact_with(
    get_slash(),
    json!({ "status": 200, "headers": { "Content-Type": "text/plain" }, "body": "Hello" }),
  ));
  assert!(!codes(&named.findings).contains(&"body-type-on-header"));
}

/// v1–v4 hold a reply with no type to the one its octets are detected as, which for the pact's own CSV,
/// octets or JSON-looking text is another, so the contract requires the header (staged plan S1.42).
#[rstest::rstest]
#[case(json!({ "content": "id\n1\n", "contentType": "text/csv", "encoded": false }))]
#[case(json!({ "content": "AAEC/w==", "contentType": "application/octet-stream", "encoded": "base64" }))]
#[case(json!({ "content": "[1]", "contentType": "text/plain", "encoded": false }))]
#[case(json!({ "content": { "id": 1 }, "contentType": "application/hal+json", "encoded": false }))]
fn a_body_no_label_can_be_detected_as_requires_its_type(#[case] body: Value) {
  let upgraded = upgrade(&v4_pact(json!({ "status": 200, "body": body })));
  let finding = find(&upgraded.findings, "body-type-on-header");
  assert!(
    finding.message.contains("the contract requires the type"),
    "{}",
    finding.message
  );
  let header = &shape(&upgraded, 0, "response", "headers")["members"]["content-type"];
  assert_eq!(header["shape"], json!("array"));
}

/// v1–v4 fail a body with nothing in it before they apply a rule, so a `type` rule on text or octets is
/// `not-empty`, and a pattern that admits no text is reported (staged plan S1.42). A JSON string is a
/// document, whose octets are there when it is empty.
#[test]
fn a_rule_on_a_whole_text_body_does_not_admit_an_empty_one() {
  let ruled = |body: Value, rule: Value| {
    upgrade(&v4_pact(json!({ "status": 200, "body": body,
      "matchingRules": { "body": { "$": { "matchers": [rule] } } } })))
  };
  let text = json!({ "content": "Hello", "contentType": "text/plain", "encoded": false });
  let typed = ruled(text.clone(), json!({ "match": "type" }));
  assert_eq!(
    shape(&typed, 0, "response", "body"),
    &json!({ "shape": "not-empty", "example": "Hello" })
  );
  let octets = json!({ "content": "AAEC/w==", "contentType": "image/png", "encoded": "base64" });
  assert_eq!(
    shape(&ruled(octets, json!({ "match": "type" })), 0, "response", "body"),
    &json!({ "shape": "not-empty", "example": "AAEC/w==", "encoded": "base64" })
  );
  let document = json!({ "content": "\"Hello\"", "contentType": "application/json", "encoded": "JSON" });
  assert_eq!(
    shape(
      &ruled(document, json!({ "match": "type" })),
      0,
      "response",
      "body"
    ),
    &json!({ "shape": "type", "example": "Hello" })
  );
  let any = ruled(text.clone(), json!({ "match": "regex", "regex": ".*" }));
  assert_eq!(find(&any.findings, "empty-body-admitted").kind, "lossy");
  let some = ruled(text, json!({ "match": "regex", "regex": ".+" }));
  assert!(!codes(&some.findings).contains(&"empty-body-admitted"));
}

fn v4_pact(response: Value) -> Value {
  json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{ "type": "Synchronous/HTTP", "description": "i",
      "request": { "method": "GET", "path": "/" }, "response": response }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  })
}

/// ADR 0067: a v3 message converts into an emissive interaction whose `message` part is the
/// message, its metadata member by member and its contents as a body. A finding points into the
/// pact's `messages`, where a v3 message pact holds them.
#[test]
fn a_v3_message_converts_into_an_emissive_interaction() {
  let upgraded = upgrade(&fixture("test_consumer_v3-MessageProvider.json"));
  assert_eq!(upgraded.contract.interactions.len(), 3);
  assert!(!codes(&upgraded.findings).contains(&"interaction-dropped"));
  let with_metadata = upgraded
    .contract
    .interactions
    .iter()
    .position(|interaction| interaction.description == "a test message with metadata")
    .expect("converted");
  let interaction = &upgraded.contract.interactions[with_metadata];
  let transport = interaction.transport.as_ref().expect("a transport");
  assert_eq!(
    (transport.kind.as_str(), transport.mode.as_deref()),
    ("message", Some("emissive"))
  );
  assert_eq!(interaction.parts.keys().collect::<Vec<_>>(), vec!["message"]);
  let metadata = shape(&upgraded, with_metadata, "message", "metadata");
  assert_eq!(
    metadata["members"]["partitionKey"],
    json!({ "shape": "regex", "pattern": "^(?:[A-Z]{3}\\d{2})$", "example": "ABC01" })
  );
  assert_eq!(
    metadata["members"]["metadata3"],
    json!({ "shape": "equality", "example": 10 })
  );
  assert_eq!(
    shape(&upgraded, with_metadata, "message", "body")["members"]["testParam1"],
    json!({ "shape": "equality", "example": "value1" })
  );
  assert_eq!(
    interaction.content_types.as_ref().expect("declared")["message"]["body"],
    "application/json"
  );
  // The evidence is the pact's own message.
  let recorded = &interaction.selection.variants[0].parts["message"];
  assert_eq!(recorded["metadata"].content["partitionKey"], json!("ABC01"));
  assert_eq!(recorded["body"].encoded.as_deref(), Some("text"));
  // A contentType with no rule is a media type, as a header's is (ADR 0071).
  assert_eq!(
    metadata["members"]["contentType"],
    json!({ "shape": "http:media-type", "type": "application/json", "example": "application/json" })
  );
  let noted = upgraded
    .findings
    .iter()
    .find(|f| f.code == "rule-narrowed" && f.path.ends_with("/metadata"))
    .expect("the contentType's operator is noted");
  assert!(noted.path.starts_with("/messages/"), "{}", noted.path);
  assert_eq!(noted.kind, "note");
}

/// ADR 0067 decision 2: a v4 synchronous message records its request as a `request` part beside its
/// first response's `message`, and a second response is reported rather than silently kept or lost.
#[test]
fn a_synchronous_message_records_its_request_and_its_first_response() {
  let message = |content: Value| {
    json!({ "contents": { "content": content, "contentType": "application/json" },
            "metadata": { "contentType": "application/json" } })
  };
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Synchronous/Messages", "description": "ask", "transport": "kafka",
      "request": message(json!({ "q": 1 })),
      "response": [message(json!({ "a": 1 })), message(json!({ "a": 2 }))],
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let upgraded = upgrade(&pact);
  let interaction = &upgraded.contract.interactions[0];
  let transport = interaction.transport.as_ref().expect("a transport");
  assert_eq!(
    (transport.kind.as_str(), transport.mode.as_deref()),
    ("kafka", Some("emissive"))
  );
  assert_eq!(
    interaction.parts.keys().collect::<Vec<_>>(),
    vec!["message", "request"]
  );
  assert_eq!(
    shape(&upgraded, 0, "request", "body")["members"]["q"]["example"],
    json!(1)
  );
  assert_eq!(
    shape(&upgraded, 0, "message", "body")["members"]["a"]["example"],
    json!(1)
  );
  let dropped = find(&upgraded.findings, "responses-dropped");
  assert_eq!(dropped.kind, "lossy");
  assert_eq!(dropped.path, "/interactions/0/response");
  assert!(
    dropped.message.contains("expects 2 responses"),
    "{}",
    dropped.message
  );
  // Its findings point at the response it came from.
  let frozen = upgraded
    .findings
    .iter()
    .find(|f| f.code == "example-frozen-as-equality" && f.path.contains("/response/0/"))
    .expect("the response's frozen positions");
  assert_eq!(frozen.path, "/interactions/0/response/0/contents");
}

/// ADR 0067 decision 3: today's check that a produced message's type agrees with the pact's is on
/// the metadata. A message whose metadata names no contentType gets an optional pattern there, which
/// a message with none passes, and the judgement is reported.
#[test]
fn a_message_with_no_content_type_in_its_metadata_checks_it_with_a_pattern() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Asynchronous/Messages", "description": "an event",
      "contents": { "content": { "a": 1 }, "contentType": "application/json" },
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let upgraded = upgrade(&pact);
  let member = &shape(&upgraded, 0, "message", "metadata")["members"]["contentType"];
  assert_eq!(member["shape"], json!("optional"));
  assert_eq!(member["of"]["shape"], json!("regex"));
  assert_eq!(member["of"]["example"], json!("application/json"));
  let finding = find(&upgraded.findings, "body-type-on-metadata");
  assert_eq!(finding.kind, "judgement");
  assert_eq!(
    finding.target.as_deref(),
    Some("/interactions/0/parts/message/metadata/members/contentType")
  );
}

/// A synchronous message's response is compared as it is, with no type copied into its metadata, so one
/// whose type is empty passes today when its contents are detected as the pact's (ADR 0138). An
/// asynchronous one does not, and a rule on a type its metadata does not name is reported.
#[test]
fn only_a_message_with_no_copied_type_admits_an_empty_one() {
  let contents = json!({ "content": "Hello", "contentType": "text/plain", "encoded": false });
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [
      { "type": "Asynchronous/Messages", "description": "an event", "contents": contents,
        "matchingRules": { "metadata": { "contentType": { "combine": "AND", "matchers": [{ "match": "type" }] } } } },
      { "type": "Synchronous/Messages", "description": "the answer",
        "request": { "contents": contents }, "response": [{ "contents": contents }] },
    ],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let upgraded = upgrade(&pact);
  let pattern = |index: usize, part: &str| {
    let of = &shape(&upgraded, index, part, "metadata")["members"]["contentType"]["of"];
    of["pattern"].as_str().expect("an optional pattern").to_string()
  };
  assert!(!pattern(0, "message").starts_with("^$|"));
  assert!(pattern(1, "message").starts_with("^$|"));
  assert!(!pattern(1, "request").starts_with("^$|"));
  let dropped = find(&upgraded.findings, "rule-unmapped");
  assert_eq!(
    dropped.target.as_deref(),
    Some("/interactions/0/parts/message/metadata/members/contentType")
  );
}

/// A finding's `target` is into the contract, whose interactions are in identity order whatever order the
/// pact has them in, and its `path` into the pact (staged plan S1.44). One left out moves the rest too.
#[test]
fn a_findings_target_is_its_interactions_place_in_the_contract() {
  let http = |description: &str, pending: bool| {
    json!({
      "type": "Synchronous/HTTP", "description": description, "pending": pending,
      "request": { "method": "GET", "path": format!("/{description}") }, "response": { "status": 200 },
    })
  };
  let v4 = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [http("c", false), http("b", true), http("a", false)],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let message = |description: &str| json!({ "description": description, "contents": { "id": 1 }, "metaData": { "queue": description } });
  let v3 = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "messages": [message("b"), message("a")],
    "metadata": { "pactSpecification": { "version": "3.0.0" } }
  });
  let without_pending = upgrade::Options {
    exclude_pending: true,
    ..Default::default()
  };
  for (pact, options) in [
    (&v4, upgrade::Options::default()),
    (&v4, without_pending),
    (&v3, upgrade::Options::default()),
  ] {
    let upgraded = upgrade::pact_with("pact", pact, &options).expect("it upgrades");
    let contract = serde_json::to_value(&upgraded.contract).unwrap();
    let mut checked = 0;
    for finding in &upgraded.findings {
      let Some(target) = &finding.target else { continue };
      let interaction = |pointer: &str| pointer.split('/').take(3).collect::<Vec<_>>().join("/");
      let described = |document: &serde_json::Value, pointer: &str| {
        document
          .pointer(&format!("{}/description", interaction(pointer)))
          .cloned()
          .unwrap_or_else(|| panic!("{pointer} is in no interaction"))
      };
      assert_eq!(
        described(pact, &finding.path),
        described(&contract, target),
        "{finding:?}"
      );
      assert!(
        contract.pointer(target).is_some(),
        "{target} is not in the contract"
      );
      checked += 1;
    }
    assert!(checked > 2, "only {checked} findings had a target");
  }
}

/// A generator in a message's metadata lands on the member it names (ADR 0067 decision 3), as a
/// header's does on its header.
#[test]
fn a_metadata_generator_lands_on_its_member() {
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [{
      "type": "Asynchronous/Messages", "description": "an event",
      "contents": { "content": { "a": 1 }, "contentType": "application/json" },
      "metadata": { "contentType": "application/json", "id": "1234" },
      "generators": { "metadata": { "id": { "type": "Uuid" } } },
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let upgraded = upgrade(&pact);
  let member = &shape(&upgraded, 0, "message", "metadata")["members"]["id"];
  assert_eq!(member["generator"]["name"], json!("pact:Uuid"));
  assert!(!codes(&upgraded.findings).contains(&"generator-dropped"));
}

/// An interaction that needs a pact plugin (staged plan S1.8) is not converted as the HTTP or message
/// it looks like: its body and rules are the plugin's. Each is reported by name, and the one plain
/// interaction beside them converts.
#[test]
fn an_interaction_that_needs_a_pact_plugin_is_dropped_naming_it() {
  let upgraded = upgrade(&fixture("v4-plugins-mixed.json"));
  let descriptions: Vec<&str> = upgraded
    .contract
    .interactions
    .iter()
    .map(|interaction| interaction.description.as_str())
    .collect();
  assert_eq!(descriptions, vec!["a plain JSON request"]);
  let dropped: Vec<&str> = upgraded
    .findings
    .iter()
    .filter(|finding| finding.code == "interaction-dropped")
    .map(|finding| finding.message.as_str())
    .collect();
  assert_eq!(dropped.len(), 3, "{dropped:?}");
  for (description, plugin) in [
    ("request for a report", "csv"),
    ("calculate rectangle area request", "protobuf"),
    ("an area response for a circle", "avro"),
  ] {
    assert!(
      dropped
        .iter()
        .any(|message| message.contains(&format!("'{description}' needs the pact plugin(s) '{plugin}'"))),
      "{dropped:?}"
    );
  }
}

/// A v4 pact with a message, a pending HTTP interaction and a plain one, in that order.
fn with_a_pending_interaction() -> Value {
  json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [
      { "type": "Asynchronous/Messages", "description": "a message",
        "contents": { "content": { "a": 1 }, "contentType": "application/json" } },
      { "type": "Synchronous/HTTP", "description": "not built yet", "pending": true,
        "request": { "method": "GET", "path": "/new" }, "response": { "status": 200 } },
      { "type": "Synchronous/HTTP", "description": "built",
        "request": { "method": "GET", "path": "/old" }, "response": { "status": 200 } }
    ],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  })
}

fn descriptions(upgraded: &upgrade::Upgraded) -> Vec<&str> {
  upgraded
    .contract
    .interactions
    .iter()
    .map(|interaction| interaction.description.as_str())
    .collect()
}

/// ADR 0051: a contract has no pending interactions, so by default a pending one converts without
/// its flag, and the finding says its failure now fails the run. The finding points at the
/// interaction in the pact, past the message before it.
#[test]
fn a_pending_interaction_converts_without_its_flag_by_default() {
  let upgraded = upgrade(&with_a_pending_interaction());
  // In identity order (contract-file spec §2.4, ADR 0065), not the pact's.
  assert_eq!(
    descriptions(&upgraded),
    vec!["a message", "built", "not built yet"]
  );
  let finding = find(&upgraded.findings, "pending-dropped");
  assert_eq!(finding.kind, "lossy");
  assert_eq!(finding.path, "/interactions/1/pending");
  assert!(!codes(&upgraded.findings).contains(&"pending-excluded"));
}

/// ADR 0051: asked to, the conversion leaves a pending interaction out, naming it, so a contract
/// upgraded from a pact whose pending interactions fail verifies as the pact does. Nothing else is
/// left out: the message converts (ADR 0067).
#[test]
fn a_pending_interaction_is_left_out_when_asked() {
  let options = upgrade::Options {
    exclude_pending: true,
    ..upgrade::Options::default()
  };
  let upgraded = upgrade::pact_with("test", &with_a_pending_interaction(), &options).expect("converts");
  assert_eq!(descriptions(&upgraded), vec!["a message", "built"]);
  let finding = find(&upgraded.findings, "pending-excluded");
  assert_eq!(finding.kind, "lossy");
  assert_eq!(finding.path, "/interactions/1");
  assert!(finding.message.contains("'not built yet'"), "{}", finding.message);
  assert!(finding.target.is_none());
  assert!(!codes(&upgraded.findings).contains(&"pending-dropped"));
  assert!(!codes(&upgraded.findings).contains(&"interaction-dropped"));
  // The plain interaction's own findings point at it where the pact has it.
  let query = find(&upgraded.findings, "request-query-opened");
  assert!(query.path.starts_with("/interactions/2/"), "{}", query.path);
}

/// Contract-file spec §4.2 identifies an interaction by description *and* states, so a pact with
/// two identical ones would produce a contract that cannot be read back. Disambiguated, not
/// dropped — and reported either way.
#[test]
fn a_colliding_interaction_identity_is_disambiguated_and_reported() {
  let mut pact = pact_with(get_slash(), json!({ "status": 200 }));
  let first = pact["interactions"][0].clone();
  pact["interactions"].as_array_mut().unwrap().push(first);
  let upgraded = upgrade(&pact);
  assert_eq!(find(&upgraded.findings, "duplicate-description").kind, "lossy");
  assert_eq!(upgraded.contract.interactions[0].description, "an interaction");
  assert_eq!(
    upgraded.contract.interactions[1].description,
    "an interaction (2)"
  );
}

/// The number a colliding interaction is given is one no other has: here the pact already has the one its
/// place would give it.
#[test]
fn a_disambiguated_description_is_not_one_the_pact_already_has() {
  let mut pact = pact_with(get_slash(), json!({ "status": 200 }));
  let mut numbered = pact["interactions"][0].clone();
  numbered["description"] = json!("an interaction (3)");
  let same = pact["interactions"][0].clone();
  pact["interactions"]
    .as_array_mut()
    .unwrap()
    .extend([numbered, same]);
  assert_eq!(
    descriptions(&upgrade(&pact)),
    ["an interaction", "an interaction (3)", "an interaction (4)"]
  );
}

/// Today's libraries let a test give no description, and a contract's interaction must have one (staged
/// plan S1.46): it is described by what it is, and the finding says so. Two such interactions with the
/// same states do not collide, and two with different states are told apart by them.
#[test]
fn an_interaction_with_no_description_is_described_by_what_it_is() {
  let get = |path: &str, state: &str| {
    json!({ "type": "Synchronous/HTTP", "description": "", "providerStates": [{ "name": state }],
      "request": { "method": "GET", "path": path }, "response": { "status": 200 } })
  };
  let pact = json!({
    "consumer": { "name": "web-app" },
    "provider": { "name": "order-service" },
    "interactions": [
      get("/orders/1", "an order exists"),
      get("/orders/1", "an order exists"),
      get("/orders/1", "no orders"),
      { "type": "Asynchronous/Messages", "description": "",
        "contents": { "contentType": "application/json", "encoded": false, "content": { "id": 1 } } },
      { "type": "Synchronous/Messages", "description": "", "transport": "nats",
        "request": { "contents": { "contentType": "application/json", "encoded": false, "content": 1 } },
        "response": [{ "contents": { "contentType": "application/json", "encoded": false, "content": 2 } }] }
    ],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let upgraded = upgrade(&pact);
  assert_eq!(
    descriptions(&upgraded),
    [
      "GET /orders/1",
      "GET /orders/1",
      "GET /orders/1 (2)",
      "a message",
      "a nats message"
    ]
  );
  let made: Vec<_> = upgraded
    .findings
    .iter()
    .filter(|finding| finding.code == "description-made")
    .collect();
  assert_eq!(made.len(), 5);
  assert_eq!(made[0].kind, "judgement");
  assert_eq!(made[0].path, "/interactions/0/description");
  // Into the contract, whose order is its own.
  assert_eq!(made[2].path, "/interactions/2/description");
  assert_eq!(made[2].target.as_deref(), Some("/interactions/1/description"));
  assert!(
    made[0].message.contains("described as 'GET /orders/1'"),
    "{}",
    made[0].message
  );
  assert_eq!(
    find(&upgraded.findings, "duplicate-description").path,
    "/interactions/1/description"
  );
}

/// v3 state parameters travel as they stand; v1/v2's bare string arrives as a state with none.
#[test]
fn provider_states_convert_with_their_parameters_and_a_note_about_their_types() {
  let upgraded = upgrade(&fixture("V3Consumer-ProviderStateService.json"));
  let states = upgraded.contract.interactions[0].states.as_ref().expect("states");
  assert_eq!(states[0].name, "a provider state with injectable values");
  assert_eq!(states[0].params.as_ref().expect("params")["valueB"], json!(100));
  assert_eq!(find(&upgraded.findings, "state-params-untyped").kind, "note");

  let zoo = upgrade(&fixture("zoo_app-animal_service.json"));
  let states = zoo
    .contract
    .interactions
    .iter()
    .filter_map(|interaction| interaction.states.as_ref())
    .find(|states| states[0].name == "there are alligators")
    .expect("the alligators' state");
  assert!(
    states[0].params.is_none(),
    "a v1 state has no parameters to carry"
  );
}

/// Every converted contract must read back as one — the conversion parses its own output as an
/// interaction specification on the way through, which is also where the variant space comes from.
#[test]
fn every_converted_contract_reads_back_as_a_contract() {
  for name in [
    "V3Consumer-ProviderStateService.json",
    "consumer-provider-v4.json",
    "zoo_app-animal_service.json",
    "eachkeylike__consumer-eachkeylike_provider.json",
  ] {
    let upgraded = upgrade(&fixture(name));
    let bytes = pact_janus_kernel::contract::write_canonical(&upgraded.contract)
      .unwrap_or_else(|err| panic!("{name} writes: {err:?}"));
    pact_janus_kernel::contract::read(&bytes, pact_janus_kernel::contract::IdentifyMode::Strict)
      .unwrap_or_else(|err| panic!("{name} reads back: {err:?}"));
  }
}

/// A v4 pact with one HTTP interaction whose response has `body` and its body `rules`.
fn v4_response_body(body: Value, rules: Value) -> Value {
  json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [{
      "type": "Synchronous/HTTP",
      "description": "an interaction",
      "request": { "method": "GET", "path": "/" },
      "response": {
        "status": 200,
        "headers": { "Content-Type": ["application/json"] },
        "body": { "content": body, "contentType": "application/json", "encoded": false },
        "matchingRules": { "body": rules }
      }
    }],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  })
}

fn each_value(example: &str) -> Value {
  json!({ "combine": "AND", "matchers": [{ "match": "eachValue", "rules": [{ "match": "type" }], "value": example }] })
}

fn integer() -> Value {
  json!({ "combine": "AND", "matchers": [{ "match": "integer" }] })
}

/// ADR 0107: an `eachValue` rule's values are converted under the rules below them too, on a map
/// and on a list, as pact_verifier_cli 1.5.0 applies them.
#[test]
fn each_value_converts_the_values_under_the_rules_below_them() {
  let map = upgrade(&v4_response_body(
    json!({ "chips": { "main": { "amount": 1000 } } }),
    json!({ "$.chips": each_value(r#"{"main":{"amount":1000}}"#), "$.chips.*.amount": integer() }),
  ));
  let chips = &shape(&map, 0, "response", "body")["members"]["chips"];
  assert_eq!(chips["shape"], json!("each-entry"));
  assert_eq!(
    chips["values"]["members"]["amount"]["shape"],
    json!("integer"),
    "{chips}"
  );
  assert!(
    map.findings.iter().all(|f| f.code != "rule-unmapped"),
    "{:?}",
    codes(&map.findings)
  );

  let list = upgrade(&v4_response_body(
    json!({ "items": [{ "amount": 1000 }] }),
    json!({ "$.items": each_value(r#"[{"amount":1000}]"#), "$.items[*].amount": integer() }),
  ));
  let items = &shape(&list, 0, "response", "body")["members"]["items"];
  assert_eq!(items["shape"], json!("each-like"));
  assert_eq!(
    items["items"]["members"]["amount"]["shape"],
    json!("integer"),
    "{items}"
  );
}

/// ADR 0107 decision 3: `each-entry` has one shape for every value, so a rule for one key's value is
/// converted from the pact's first member. A rule for its key holds every value, `rule-narrowed`;
/// a rule for another key is dropped, `rule-unmapped`.
#[test]
fn a_rule_for_one_keys_value_below_each_value_is_reported() {
  let narrowed = upgrade(&v4_response_body(
    json!({ "chips": { "main": { "amount": 1000 } } }),
    json!({ "$.chips": each_value(r#"{"main":{"amount":1000}}"#), "$.chips.main.amount": integer() }),
  ));
  let chips = &shape(&narrowed, 0, "response", "body")["members"]["chips"];
  assert_eq!(
    chips["values"]["members"]["amount"]["shape"],
    json!("integer"),
    "{chips}"
  );
  let about = |findings: &[Finding], code: &str, key: &str| {
    findings
      .iter()
      .any(|f| f.code == code && f.message.contains(&format!("'{key}'")))
  };
  assert!(
    about(&narrowed.findings, "rule-narrowed", "main"),
    "{:?}",
    codes(&narrowed.findings)
  );
  assert!(!codes(&narrowed.findings).contains(&"rule-unmapped"));

  let dropped = upgrade(&v4_response_body(
    json!({ "chips": { "main": { "amount": 1000 } } }),
    json!({ "$.chips": each_value(r#"{"main":{"amount":1000}}"#), "$.chips.side.amount": integer() }),
  ));
  let chips = &shape(&dropped, 0, "response", "body")["members"]["chips"];
  assert_ne!(
    chips["values"]["members"]["amount"]["shape"],
    json!("integer"),
    "{chips}"
  );
  assert!(
    about(&dropped.findings, "rule-unmapped", "side"),
    "{:?}",
    codes(&dropped.findings)
  );
}

/// Staged plan S1.39: v1–v4 require every rule on a map, whatever their order, so an `eachKey` and an
/// `eachValue` become one `each-entry`, with nothing lost and nothing to report.
#[test]
fn each_key_and_each_value_on_one_map_convert_together() {
  let key =
    json!({ "match": "eachKey", "rules": [{ "match": "regex", "regex": "[A-Z][0-9]" }], "value": "A1" });
  let value = json!({ "match": "eachValue", "rules": [{ "match": "number" }], "value": "1.5" });
  for matchers in [json!([key, value]), json!([value, key])] {
    let upgraded = upgrade(&v4_response_body(
      json!({ "prices": { "A1": 1.5 } }),
      json!({ "$.prices": { "combine": "AND", "matchers": matchers } }),
    ));
    assert_eq!(
      shape(&upgraded, 0, "response", "body")["members"]["prices"],
      json!({
        "shape": "each-entry",
        "keys": { "shape": "regex", "pattern": "^(?:[A-Z][0-9])$", "example": "A1" },
        "values": { "shape": "number", "example": 1.5 },
        "min": 0
      }),
      "{matchers}"
    );
    assert!(
      !codes(&upgraded.findings).contains(&"rule-unmapped"),
      "{:?}",
      upgraded.findings
    );
  }
}

/// The other rules a map may carry beside those two: a size is `each-entry`'s own, and one it has no
/// place for is reported by name rather than dropped in silence.
#[test]
fn a_rule_beside_a_maps_entry_rules_is_converted_or_reported() {
  let value = json!({ "match": "eachValue", "rules": [{ "match": "number" }], "value": "1.5" });
  let prices = |beside: Value| {
    upgrade(&v4_response_body(
      json!({ "prices": { "A1": 1.5 } }),
      json!({ "$.prices": { "combine": "AND", "matchers": [value, beside] } }),
    ))
  };
  let bounded = prices(json!({ "match": "type", "min": 2, "max": 4 }));
  let shaped = shape(&bounded, 0, "response", "body")["members"]["prices"].clone();
  assert_eq!(
    (&shaped["min"], &shaped["max"]),
    (&json!(2), &json!(4)),
    "{shaped}"
  );
  assert!(!codes(&bounded.findings).contains(&"rule-unmapped"));

  let dropped = prices(json!({ "match": "equality" }));
  let finding = find(&dropped.findings, "rule-unmapped");
  assert_eq!(finding.kind, "lossy");
  assert!(finding.message.contains("'equality'"), "{}", finding.message);
}

/// `eachValue` replaces an OR of rules for a map's values (ADR 0107), but `eachKey` still compares the
/// pact's own members by it, which `each-entry` cannot say.
#[test]
fn an_or_of_rules_for_the_values_beside_both_entry_rules_is_reported() {
  let key =
    json!({ "match": "eachKey", "rules": [{ "match": "regex", "regex": "[A-Z][0-9]" }], "value": "A1" });
  let value = json!({ "match": "eachValue", "rules": [{ "match": "number" }], "value": "1.5" });
  let reported = |matchers: Value| {
    let upgraded = upgrade(&v4_response_body(
      json!({ "prices": { "A1": 1.5 } }),
      json!({
        "$.prices": { "combine": "AND", "matchers": matchers },
        "$.prices.*": { "combine": "OR", "matchers": [{ "match": "integer" }, { "match": "decimal" }] }
      }),
    ));
    codes(&upgraded.findings).contains(&"rule-unmapped")
  };
  assert!(reported(json!([key, value])));
  assert!(!reported(json!([value])), "eachValue alone replaces it, as today");
}

/// The response body's `labels` and the findings about them, for a list with `matchers` on it.
fn labels(example: Value, combine: &str, matchers: Value) -> (Value, Vec<Finding>) {
  let upgraded = upgrade(&v4_response_body(
    json!({ "labels": example }),
    json!({ "$.labels": { "combine": combine, "matchers": matchers } }),
  ));
  (
    shape(&upgraded, 0, "response", "body")["members"]["labels"].clone(),
    upgraded
      .findings
      .into_iter()
      .filter(|f| f.path.contains("labels") && f.kind == "lossy")
      .collect(),
  )
}

fn each_label(rule: Value) -> Value {
  json!({ "match": "eachValue", "rules": [rule], "value": "red" })
}

/// Staged plan S1.40: v1–v4 require every rule on a list, whatever their order, so an `eachValue` rule
/// is `each-like`'s items and a size rule beside it its bounds.
#[test]
fn each_value_and_a_size_on_one_list_convert_together() {
  let value = each_label(json!({ "match": "type" }));
  let least = json!({ "match": "type", "min": 2 });
  let most = json!({ "match": "type", "max": 4 });
  for matchers in [json!([value, least, most]), json!([most, least, value])] {
    let (shaped, lossy) = labels(json!(["red"]), "AND", matchers);
    assert_eq!(
      shaped,
      json!({ "shape": "each-like", "items": { "shape": "type", "example": "red" }, "min": 2, "max": 4 })
    );
    assert_eq!(lossy, []);
  }

  // `notEmpty` is a size too, on its own as beside `eachValue`.
  let not_empty = json!({ "match": "notEmpty" });
  assert_eq!(
    labels(json!(["red"]), "AND", json!([value, not_empty])).0["min"],
    1
  );
  assert_eq!(labels(json!(["red"]), "AND", json!([not_empty])).0["min"], 1);

  // A pact's empty list gives v1–v4 nothing to compare an element with, and they check nothing.
  let (shaped, _) = labels(json!([]), "AND", json!([value, least]));
  assert_eq!(
    shaped,
    json!({ "shape": "each-like", "items": { "shape": "any" }, "min": 0 })
  );
}

/// What a list's other rules ask that one `each-like` or `contains` cannot say is reported by name.
#[test]
fn a_rule_beside_a_lists_each_value_or_array_contains_is_reported() {
  let regex = each_label(json!({ "match": "regex", "regex": "[a-z]+" }));
  let least = json!({ "match": "type", "min": 2 });
  let named = |lossy: &[Finding], rule: &str| lossy.iter().any(|f| f.message.contains(&format!("'{rule}'")));

  // A regex admits a number written as the text it wants, and the size rule holds each to a string.
  let (shaped, lossy) = labels(json!(["red"]), "AND", json!([least, regex]));
  assert_eq!(
    (&shaped["min"], &shaped["items"]["shape"]),
    (&json!(2), &json!("regex"))
  );
  assert!(named(&lossy, "min-type"), "{lossy:?}");

  // `null` cannot match a list, and `each-like` cannot say that.
  let (shaped, lossy) = labels(json!(["red"]), "AND", json!([{ "match": "null" }, regex]));
  assert_eq!(shaped["items"]["shape"], "regex");
  assert!(named(&lossy, "null"), "{lossy:?}");

  let contains = json!({ "match": "arrayContains", "variants": [] });
  for matchers in [json!([contains, least]), json!([least, contains])] {
    let (shaped, lossy) = labels(json!(["red"]), "AND", matchers);
    assert_eq!(shaped["shape"], "contains");
    assert!(named(&lossy, "min-type"), "{lossy:?}");
  }

  // Alternatives have no shape form: the first survives, and the others are named.
  let (shaped, lossy) = labels(json!(["red"]), "OR", json!([regex, least]));
  assert_eq!(
    (&shaped["min"], &shaped["items"]["shape"]),
    (&json!(0), &json!("regex"))
  );
  assert_eq!(lossy[0].code, "rule-combination-or");
  assert!(named(&lossy, "min-type"), "{lossy:?}");
}

/// Staged plan S1.41: an `equality` rule on a list compares the whole of it, its length and order, so the
/// contract's list is equal to the pact's, whatever is declared beside it.
#[test]
fn an_equality_rule_on_a_list_holds_the_whole_list() {
  let equality = json!({ "match": "equality" });
  let least = json!({ "match": "type", "min": 2 });
  let regex = each_label(json!({ "match": "regex", "regex": "[a-z]+" }));
  let whole = json!({ "shape": "equality", "example": ["red", "blue"] });
  for matchers in [
    json!([equality]),
    json!([least, equality]),
    json!([equality, regex]),
  ] {
    let (shaped, lossy) = labels(json!(["red", "blue"]), "AND", matchers);
    assert_eq!((shaped, lossy), (whole.clone(), vec![]));
  }

  // The pact's own list breaks the rule beside it, so v1–v4 pass nothing and the contract passes one list.
  let (shaped, lossy) = labels(json!(["red"]), "AND", json!([equality, least]));
  assert_eq!(shaped["shape"], "equality");
  assert_eq!(codes(&lossy), ["rule-unmapped"]);

  // Of an OR, the first rule survives.
  let (shaped, lossy) = labels(json!(["red", "blue"]), "OR", json!([equality, least]));
  assert_eq!(shaped, whole);
  assert_eq!(codes(&lossy), ["rule-combination-or"]);
  let (shaped, lossy) = labels(json!(["red", "red"]), "OR", json!([least, equality]));
  assert_eq!(
    (&shaped["shape"], &shaped["min"]),
    (&json!("each-like"), &json!(2))
  );
  assert!(codes(&lossy).contains(&"rule-combination-or"));
}

/// ADR 0135: v1–v4 compare each element with the pact's at its index, so a list whose elements are not
/// compared alike converts by position, at one length, and says that it is narrower.
#[test]
fn a_list_whose_elements_differ_converts_by_position() {
  let narrowed = |matchers: Value, example: Value| {
    let upgraded = upgrade(&v4_response_body(
      json!({ "labels": example }),
      json!({ "$.labels": { "combine": "AND", "matchers": matchers } }),
    ));
    let narrowed = upgraded
      .findings
      .iter()
      .any(|f| f.code == "rule-narrowed" && f.path.contains("labels"));
    (
      shape(&upgraded, 0, "response", "body")["members"]["labels"].clone(),
      narrowed,
    )
  };
  let typed = |example: Value| json!({ "shape": "type", "example": example });
  let mixed = json!(["red", 1]);

  let by_position = json!({ "shape": "array", "entries": [typed(json!("red")), typed(json!(1))] });
  let kinds = json!([{ "match": "type" }]);
  assert_eq!(
    narrowed(kinds.clone(), mixed.clone()),
    (by_position.clone(), true)
  );
  assert_eq!(
    narrowed(json!([each_label(json!({ "match": "type" }))]), mixed.clone()),
    (by_position.clone(), true)
  );

  // The nearest length the bounds allow, an element past the pact's last being compared with its first.
  let (shaped, _) = narrowed(json!([{ "match": "type", "min": 3 }]), mixed.clone());
  assert_eq!(
    shaped["entries"],
    json!([typed(json!("red")), typed(json!(1)), typed(json!("red"))])
  );
  // One length is all the pact admits, so nothing is lost.
  assert_eq!(
    narrowed(json!([{ "match": "type", "min": 2, "max": 2 }]), mixed),
    (by_position, false)
  );

  // Elements that differ only in what a type rule does not read are alike.
  assert_eq!(
    narrowed(
      kinds,
      json!([{ "id": 1, "tags": ["a"] }, { "id": 2, "tags": ["b", "c"] }])
    )
    .0["shape"],
    "each-like"
  );
}

/// A contract is the same bytes whenever it is written (contract-file spec §2.4). `pact_models` keeps a
/// message's metadata in a hash map, whose order changes from one reading to the next.
#[test]
fn a_messages_metadata_is_recorded_as_the_same_bytes_every_time() {
  let metadata: Value = (0..8)
    .map(|key| (format!("key{key}"), json!(key)))
    .collect::<serde_json::Map<_, _>>()
    .into();
  let contents = json!({ "content": { "id": 1 }, "contentType": "application/json", "encoded": false });
  let message = json!({ "contents": contents, "metadata": metadata });
  let pact = json!({
    "consumer": { "name": "c" },
    "provider": { "name": "p" },
    "interactions": [
      { "type": "Asynchronous/Messages", "description": "an event", "contents": contents, "metadata": metadata },
      { "type": "Synchronous/Messages", "description": "a question", "request": message, "response": [message] }
    ],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let written = || serde_json::to_string(&upgrade(&pact).contract).unwrap();
  let first = written();
  for _ in 0..5 {
    assert_eq!(written(), first);
  }
}
