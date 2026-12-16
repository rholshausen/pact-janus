//! Support for patterns which match only strings, not JSON.

use std::borrow::Cow;

use pact_models::matchingrules::MatchingRuleCategory;
use pact_models::path_exp::DocPath;

use super::Pattern;

/// A pattern which matches or generates a string.
#[derive(Debug)]
pub enum StringPattern {
  /// A literal string, which matches and generates itself.
  String(String),
  /// A nested pattern.
  Pattern(Box<dyn Pattern<Matches = String>>),
}

impl StringPattern {
  /// Construct a string pattern from a type implementing `Pattern`.
  pub fn pattern<P>(pattern: P) -> StringPattern
  where
    P: Pattern<Matches = String> + 'static,
  {
    StringPattern::Pattern(Box::new(pattern))
  }
}

impl Pattern for StringPattern {
  type Matches = String;

  fn to_example(&self) -> Self::Matches {
    match *self {
      StringPattern::String(ref s) => s.to_owned(),
      StringPattern::Pattern(ref p) => p.to_example(),
    }
  }

  fn to_example_bytes(&self) -> Vec<u8> {
    self.to_example().into_bytes()
  }

  fn extract_matching_rules(&self, path: DocPath, rules_out: &mut MatchingRuleCategory) {
    match *self {
      StringPattern::String(_) => {}
      StringPattern::Pattern(ref p) => {
        p.extract_matching_rules(path, rules_out);
      }
    }
  }
}

impl From<String> for StringPattern {
  fn from(s: String) -> Self {
    StringPattern::String(s)
  }
}

impl<'a> From<&'a str> for StringPattern {
  fn from(s: &'a str) -> Self {
    StringPattern::String(s.into())
  }
}

impl<'a> From<Cow<'a, str>> for StringPattern {
  fn from(s: Cow<'a, str>) -> Self {
    StringPattern::String(s.into())
  }
}
