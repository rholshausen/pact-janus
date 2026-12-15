//! How a case's expectation is compared with what the SDK did. Documents are compared by value:
//! object members are a set, because ADR 0017 compares content and a language cannot always preserve
//! the order its author wrote; arrays are compared in order, because a list of states is content.

use serde_json::Value;

/// Deep equality: object members order-insensitive, arrays order-sensitive, numbers by value.
pub fn equal(a: &Value, b: &Value) -> bool {
  match (a, b) {
    // As every language reads a number: `1` and `1.0` are one value.
    (Value::Number(x), Value::Number(y)) => x == y || x.as_f64() == y.as_f64(),
    (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| equal(x, y)),
    (Value::Object(x), Value::Object(y)) => {
      x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| equal(v, w)))
    }
    _ => a == b,
  }
}

/// Every member `expected` names is in `actual` and equal; members it does not name are not checked.
pub fn subset(expected: &Value, actual: &Value) -> bool {
  match (expected, actual) {
    (Value::Object(x), Value::Object(y)) => x.iter().all(|(k, v)| y.get(k).is_some_and(|w| subset(v, w))),
    _ => equal(expected, actual),
  }
}

/// One line per side, for a failure message.
pub fn show(value: &Value) -> String {
  value.to_string()
}
