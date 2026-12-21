//! The built-in YAML content component (ADR 0136): which types it claims, what a YAML body is as a
//! document, what it refuses, how it writes one, and that what it writes reads back.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use pact_janus_component_yaml::{YamlContent, parse, write};
use pact_janus_kernel::component::{ContentComponent, Decode, Encode, SlotValue};
use pact_janus_kernel::plan::{RuntimeValue, is_written_integer};
use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::{Value, json};

fn read(text: &str) -> Value {
  parse(text).expect("it is YAML").document.to_json()
}

fn codes(text: &str) -> Vec<(String, String)> {
  parse(text)
    .expect("it is YAML")
    .degradations
    .iter()
    .map(|d| {
      (
        d["code"].as_str().unwrap().to_string(),
        d["path"].as_str().unwrap().to_string(),
      )
    })
    .collect()
}

#[rstest]
#[case("application/yaml", true)]
#[case("application/yaml; charset=utf-8", true)]
#[case("Application/YAML", true)]
#[case("application/x-yaml", true)]
#[case("text/yaml", true)]
#[case("text/x-yaml", true)]
#[case("application/vnd.smartbear.drift.testcase+yaml", true)]
#[case("application/openapi+yaml;version=3.1", true)]
#[case("text/vnd.thing+yaml", true)]
#[case("text/plain", false)]
#[case("application/json", false)]
#[case("application/yamlish", false)]
#[case("application/+yaml", false)]
fn it_claims_yaml_types(#[case] content_type: &str, #[case] claimed: bool) {
  assert_eq!(YamlContent::new().handles(content_type), claimed);
}

#[test]
fn a_document_is_its_mappings_sequences_and_scalars_in_order() {
  let text = "%YAML 1.2\n---\n# a comment\nname: cases  # another\nmarker: v1\nsteps:\n- id: 1\n  tags: [a, 'b', \"c\\td\"]\n- {id: 2, tags: []}\nnotes: |\n  one\n  two\nfolded: >-\n  a\n  b\nnothing:\n...\n";
  let document = read(text);
  assert_eq!(
    document,
    json!({
      "name": "cases",
      "marker": "v1",
      "steps": [ { "id": 1, "tags": ["a", "b", "c\td"] }, { "id": 2, "tags": [] } ],
      "notes": "one\ntwo\n",
      "folded": "a b",
      "nothing": null
    })
  );
  let RuntimeValue::Object(members) = parse(text).unwrap().document else {
    panic!("a mapping is an object")
  };
  assert_eq!(
    members.keys().map(String::as_str).collect::<Vec<_>>(),
    ["name", "marker", "steps", "notes", "folded", "nothing"]
  );
  assert_eq!(codes(text), []);
}

/// The core schema (YAML 1.2.2 §10.3.2), and what YAML 1.1 read otherwise.
#[rstest]
#[case("null", json!(null))]
#[case("~", json!(null))]
#[case("Null", json!(null))]
#[case("nULL", json!("nULL"))]
#[case("true", json!(true))]
#[case("FALSE", json!(false))]
#[case("yes", json!("yes"))]
#[case("no", json!("no"))]
#[case("on", json!("on"))]
#[case("12", json!(12))]
#[case("+12", json!(12))]
#[case("-12", json!(-12))]
#[case("0777", json!(777))]
#[case("0o17", json!(15))]
#[case("0xfF", json!(255))]
#[case("-0x1", json!("-0x1"))]
#[case("0b1", json!("0b1"))]
#[case("1_000", json!("1_000"))]
#[case("18446744073709551615", json!(18446744073709551615u64))]
#[case("12:30:45", json!("12:30:45"))]
#[case("2026-12-21", json!("2026-12-21"))]
#[case("1.2.3", json!("1.2.3"))]
#[case(".", json!("."))]
#[case("-", json!([null]))]
#[case("+", json!("+"))]
#[case("e5", json!("e5"))]
#[case("1e", json!("1e"))]
#[case("'12'", json!("12"))]
#[case("\"true\"", json!("true"))]
#[case("! 12", json!("12"))]
#[case("!!str 12", json!("12"))]
#[case("!<tag:yaml.org,2002:str> 12", json!("12"))]
#[case("!!int '12'", json!(12))]
#[case("!!bool 'true'", json!(true))]
#[case("!!null ''", json!(null))]
#[case("!!map {a: 1}", json!({ "a": 1 }))]
#[case("!!seq [1]", json!([1]))]
#[case("# nothing but a comment\n", json!(null))]
#[case("\u{feff}a: 1", json!({ "a": 1 }))]
fn scalars_are_read_by_the_core_schema(#[case] text: &str, #[case] expected: Value) {
  assert_eq!(read(text), expected);
  assert_eq!(codes(text), []);
}

/// A number's kind is how it was written (ADR 0072), as it is in a JSON body.
#[rstest]
#[case("100", true, 100.0)]
#[case("100.0", false, 100.0)]
#[case("1e2", false, 100.0)]
#[case("1.", false, 1.0)]
#[case(".5", false, 0.5)]
#[case("-.5", false, -0.5)]
#[case("+1.5E+3", false, 1500.0)]
#[case("007.5", false, 7.5)]
#[case("!!float 3", false, 3.0)]
#[case("36893488147419103232", false, 36893488147419103232.0)]
#[case("0x20000000000000000", false, 36893488147419103232.0)]
fn a_numbers_kind_is_how_it_was_written(#[case] text: &str, #[case] integer: bool, #[case] value: f64) {
  let RuntimeValue::Number(number) = parse(text).unwrap().document else {
    panic!("'{text}' is a number")
  };
  assert_eq!(is_written_integer(&number), integer, "{number}");
  assert_eq!(number.as_f64(), Some(value));
}

#[test]
fn aliases_are_what_they_name_and_a_key_is_its_text() {
  assert_eq!(
    read(
      "base: &b {x: 1}\nuses: [*b, *b]\n&k key: v\n1: one\ntrue: yes\n~: none\n0x10: hex\n.inf: far\nother: *k"
    ),
    json!({
      "base": { "x": 1 }, "uses": [{ "x": 1 }, { "x": 1 }], "key": "v", "1": "one", "true": "yes",
      "~": "none", "0x10": "hex", ".inf": "far", "other": "key"
    })
  );
  assert_eq!(read("- &k a\n- *k : 1"), json!(["a", { "a": 1 }]));
}

#[test]
fn what_a_document_cannot_hold_is_a_degradation_where_it_was() {
  let text = "a:\n  - !Ref 12\n  - .inf\n  - !Sub 'x'\n  - !!binary aGk=\nb.c: !!set {x}\nd:\n  <<: 1\n";
  assert_eq!(
    read(text),
    json!({ "a": [12, ".inf", "x", "aGk="], "b.c": { "x": null }, "d": { "<<": 1 } })
  );
  let at = |code: &str, path: &str| (code.to_string(), path.to_string());
  assert_eq!(
    codes(text),
    [
      at("tag-dropped", "$.a[0]"),
      at("number-as-text", "$.a[1]"),
      at("tag-dropped", "$.a[2]"),
      at("tag-dropped", "$.a[3]"),
      at("tag-dropped", "$['b.c']"),
      at("merge-key-not-merged", "$.d"),
    ]
  );
}

#[rstest]
#[case("", "nothing to read")]
#[case("a: 1\n---\nb: 2\n", "another starts here, at line 2")]
#[case("? [a, b]\n: 1\n", "key must be a scalar")]
#[case("- &l [1]\n- *l : 2\n", "key must be a scalar")]
#[case("a: 1\nb: 2\na: 3\n", "the key 'a' is in the mapping twice, at line 3")]
#[case("1: a\n'1': b\n", "the key '1' is in the mapping twice")]
#[case("&a [*a]", "an alias is inside the node it names")]
#[case("*missing", "unknown anchor")]
#[case("!!int abc", "'abc' is not a !!int")]
#[case("!!map 1", "'1' is not a !!map")]
#[case("!!str [1]", "a collection is not a !!str")]
#[case("a: [1", "")]
#[case("a: b: c", "")]
fn what_is_not_one_document_is_refused(#[case] text: &str, #[case] why: &str) {
  let refused = parse(text).expect_err("it is refused");
  assert!(refused.contains(why), "{refused}");
}

#[test]
fn a_hostile_document_is_refused_rather_than_expanded() {
  let nested = |levels: usize| parse(&format!("{}1", "- ".repeat(levels)));
  assert!(nested(128).is_ok());
  assert!(nested(129).unwrap_err().contains("more than 128 levels deep"));
  assert!(parse(&"[".repeat(100_000)).is_err());

  let mut laughs = String::from("a0: &a0 [lol, lol, lol, lol, lol, lol, lol, lol, lol, lol]\n");
  for level in 1..12 {
    let uses = vec![format!("*a{}", level - 1); 10].join(", ");
    laughs.push_str(&format!("a{level}: &a{level} [{uses}]\n"));
  }
  assert!(parse(&laughs).unwrap_err().contains("expand to more than 64 MiB"));
}

#[test]
fn a_document_is_written_in_block_style() {
  let document = json!({
    "name": "test cases", "marker": "v1", "count": 2, "rate": 1.0, "ok": true, "none": null,
    "empty": {}, "list": [], "text": "one\ntwo", "country": "NO", "time": "12:30", "digits": "007",
    "": "blank", "a: b": "c #d",
    "steps": [ { "id": 1, "tags": ["a", "b"] }, [1, [2, 3]], "x" ]
  });
  assert_eq!(
    write(&RuntimeValue::from_json(&document)).unwrap(),
    "name: test cases\nmarker: v1\ncount: 2\nrate: 1.0\nok: true\nnone: null\nempty: {}\nlist: []\n\
     text: \"one\\ntwo\"\ncountry: \"NO\"\ntime: \"12:30\"\ndigits: \"007\"\n\"\": blank\n\"a: b\": \"c #d\"\n\
     steps:\n  - id: 1\n    tags:\n      - a\n      - b\n  - - 1\n    - - 2\n      - 3\n  - x\n"
  );
}

#[rstest]
#[case(json!("text"))]
#[case(json!(""))]
#[case(json!(null))]
#[case(json!(-1.5e300))]
#[case(json!(1e16))]
#[case(json!([]))]
#[case(json!([[], {}, [[]], [{}]]))]
#[case(json!({ "k": { "k": { "k": [ { "k": [] } ] } } }))]
#[case(json!(["null", "~", "true", "Yes", "n", "1", "1.5", ".5", "0x1", "0o1", ".nan", "-.inf", "<<", "=", "e1"]))]
#[case(json!(["- a", "? a", "a: b", "a #b", "#a", "&a", "*a", "!a", "|", ">", "%a", "@a", "`a", "[a", "{a", "'a", "\"a", "a:", "---", "..."]))]
#[case(json!([" a", "a ", "a\tb", "a\nb\n", "\r\n", "\u{0}\u{7f}\u{85}\u{a0}\u{2028}\u{feff}\u{ffff}", "é𝄞", "\\n"]))]
fn what_is_written_reads_back(#[case] document: Value) {
  let value = RuntimeValue::from_json(&document);
  let text = write(&value).unwrap();
  assert_eq!(
    parse(&text).map(|r| (r.document, r.degradations)),
    Ok((value, vec![])),
    "{text}"
  );
}

#[test]
fn a_key_too_long_for_its_values_line_is_written_explicitly_and_reads_back() {
  let long = "k".repeat(3000);
  for member in [json!(1), json!({ "a": [1, 2] }), json!([{ "a": 1, "b": 2 }])] {
    let value = RuntimeValue::from_json(&json!({ "a": { long.clone(): member, "b": 1 } }));
    let text = write(&value).unwrap();
    assert_eq!(parse(&text).map(|r| r.document), Ok(value), "{text}");
  }
}

#[test]
fn octets_are_decoded_and_a_document_encoded_through_the_interface() {
  let slot = |content: Value, encoded: Option<&str>| SlotValue {
    content,
    encoded: encoded.map(str::to_string),
    content_type: None,
  };
  let decode = |value: SlotValue| {
    YamlContent::new()
      .decode(Decode::of("application/yaml", value))
      .map(|result| result.document.to_json())
      .map_err(|error| error.code)
  };
  assert_eq!(
    decode(slot(json!(BASE64.encode("a: 1")), Some("base64"))),
    Ok(json!({ "a": 1 }))
  );
  assert_eq!(decode(slot(json!("a: 1"), Some("text"))), Ok(json!({ "a": 1 })));
  // A document already decoded, as a contract records one, is not read again.
  assert_eq!(decode(slot(json!("a: 1"), None)), Ok(json!("a: 1")));
  assert_eq!(decode(slot(json!({ "a": 1 }), None)), Ok(json!({ "a": 1 })));
  let failed = Err("decode-failed".to_string());
  assert_eq!(
    decode(slot(json!(BASE64.encode([0xff, 0xfe])), Some("base64"))),
    failed
  );
  assert_eq!(decode(slot(json!("!!!"), Some("base64"))), failed);
  assert_eq!(decode(slot(json!("a: 1"), Some("rot13"))), failed);

  let encoded = YamlContent::new()
    .encode(Encode::of(
      "text/yaml",
      RuntimeValue::from_json(&json!({ "a": 1 })),
    ))
    .unwrap()
    .value;
  assert_eq!(encoded.content, json!(BASE64.encode("a: 1\n")));
  assert_eq!(encoded.content_type.as_deref(), Some("text/yaml"));
  let octets = RuntimeValue::Array(vec![RuntimeValue::Bytes(vec![1])]);
  assert_eq!(
    YamlContent::new()
      .encode(Encode::of("text/yaml", octets))
      .unwrap_err()
      .code,
    "encode-failed"
  );
}
