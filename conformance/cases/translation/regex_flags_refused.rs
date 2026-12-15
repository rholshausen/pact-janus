// translation/regex-flags-refused, in Rust: a regex::Regex built with flags carries them out of band,
// since its text is the pattern alone, so the SDK takes a pattern only as text and the call does not
// compile.
use pact_janus::shapes::regex;

#[test]
fn pattern_with_flags() {
  let pattern = regex::RegexBuilder::new(r"ord-\d+")
    .case_insensitive(true)
    .build()
    .unwrap();
  regex(&pattern, "ORD-42");
}

#[test]
fn pattern_without_flags() {
  regex(r"ord-\d+", "ord-42");
}
