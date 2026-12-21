// pact_consumer's patterns, in a JSON body, a path, a query and a header, as a suite written with
// pact_consumer uses them, its dependency renamed to the facade.

use pact_consumer::prelude::*;
use pact_consumer::*;
use serde_json::json;

#[test]
fn records_each_pattern() {
  let service = PactBuilder::new("rust-web-app", "catalogue-api")
    .interaction("search the catalogue", "", |mut i| {
      i.request
        .path(matching_regex!("^/books/[a-z-]+$", "/books/dune"))
        .query_param("since", datetime!("yyyy-MM-dd", "2026-12-01"))
        .header("X-Trace", Like::new("trace-1"));
      i.response.ok().content_type("application/json").json_body(json_pattern!({
        "title": like!("Dune"),
        "isbn": term!("^[0-9-]+$", "978-0441013593"),
        "tags": each_like!("classic"),
        "editions": each_like!({ "year": like!(1965) }, min = 2),
        "published": datetime!("yyyy-MM-dd'T'HH:mm:ss", "1965-08-01T00:00:00"),
        "prices": object_matching!(json!({ "gbp": 9 }), [each_value(like!(9))]),
        "stock": object_matching!(
          json!({ "shelf1": 3 }),
          [each_key(matching_regex!("[a-z]+[0-9]", "shelf1")), each_value(like!(3))]
        ),
        "notes": strip_null_fields(json!({ "kept": "yes", "dropped": null }))
      }));
      i
    })
    .start_mock_server(None, None);

  let found = ureq::get(service.path("/books/dune?since=2026-12-01").as_str())
    .header("X-Trace", "trace-1")
    .call()
    .expect("search the catalogue");
  let body: serde_json::Value = serde_json::from_str(&found.into_body().read_to_string().unwrap()).unwrap();
  assert_eq!(body["title"], "Dune");
  assert_eq!(body["editions"].as_array().map(Vec::len), Some(2));
  assert_eq!(body["notes"], json!({ "kept": "yes" }));
}
