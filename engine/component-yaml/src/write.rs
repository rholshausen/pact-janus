//! A document as YAML (ADR 0136 decision 3): block style, one line per scalar, members in the
//! document's order. A string is plain only when no YAML reader, of either version, takes it for
//! anything else, and double-quoted otherwise.

use pact_janus_kernel::plan::RuntimeValue;

/// A key longer than this is written with `?`: YAML limits a key on its value's line to 1024
/// characters.
const LONGEST_KEY: usize = 1000;

/// `document` as a YAML body. Bytes have no YAML form in the core schema.
pub fn write(document: &RuntimeValue) -> Result<String, String> {
  let mut out = String::new();
  node(&mut out, document, 0)?;
  Ok(out)
}

/// A node whose first line starts where `out` ends, and whose others are indented by `indent`.
fn node(out: &mut String, value: &RuntimeValue, indent: usize) -> Result<(), String> {
  match value {
    RuntimeValue::Array(items) if !items.is_empty() => {
      for (index, item) in items.iter().enumerate() {
        if index > 0 {
          pad(out, indent);
        }
        out.push_str("- ");
        node(out, item, indent + 2)?;
      }
    }
    RuntimeValue::Object(members) if !members.is_empty() => {
      for (index, (name, member)) in members.iter().enumerate() {
        if index > 0 {
          pad(out, indent);
        }
        let name = string(name);
        if name.len() > LONGEST_KEY {
          out.push_str(&format!("? {name}\n"));
          pad(out, indent);
          out.push_str(": ");
          node(out, member, indent + 2)?;
          continue;
        }
        out.push_str(&name);
        out.push(':');
        if is_block(member) {
          out.push('\n');
          pad(out, indent + 2);
          node(out, member, indent + 2)?;
        } else {
          out.push(' ');
          node(out, member, indent + 2)?;
        }
      }
    }
    scalar => {
      out.push_str(&match scalar {
        RuntimeValue::Absent | RuntimeValue::Null => "null".to_string(),
        RuntimeValue::Bool(flag) => flag.to_string(),
        RuntimeValue::Number(number) => number.to_string(),
        RuntimeValue::String(text) => string(text),
        RuntimeValue::Array(_) => "[]".to_string(),
        RuntimeValue::Object(_) => "{}".to_string(),
        RuntimeValue::Bytes(_) => {
          return Err("octets cannot be written in a YAML document; write them as text".to_string());
        }
        RuntimeValue::Entry { .. } => return Err("an entry is not a value of a document".to_string()),
      });
      out.push('\n');
    }
  }
  Ok(())
}

fn is_block(value: &RuntimeValue) -> bool {
  match value {
    RuntimeValue::Array(items) => !items.is_empty(),
    RuntimeValue::Object(members) => !members.is_empty(),
    _ => false,
  }
}

fn pad(out: &mut String, indent: usize) {
  out.extend(std::iter::repeat_n(' ', indent));
}

fn string(text: &str) -> String {
  if is_plain(text) {
    text.to_string()
  } else {
    quoted(text)
  }
}

/// Whether `text` can go unquoted: it starts with a letter, so no reader takes it for a number, a
/// date or punctuation, has only characters that mean nothing in a scalar, and is not a word YAML 1.1
/// or 1.2 reads as a boolean or null.
fn is_plain(text: &str) -> bool {
  let mut chars = text.chars();
  chars.next().is_some_and(|c| c.is_ascii_alphabetic())
    && chars
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '/' | '+' | '@' | '(' | ')'))
    && !text.ends_with(' ')
    && !["null", "true", "false", "yes", "no", "on", "off", "y", "n"]
      .iter()
      .any(|word| text.eq_ignore_ascii_case(word))
}

fn quoted(text: &str) -> String {
  let mut out = String::with_capacity(text.len() + 2);
  out.push('"');
  for c in text.chars() {
    match c {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      // Not printable in YAML, or a line break to a YAML 1.1 reader.
      '\0'..='\x1f' | '\x7f'..='\u{9f}' => out.push_str(&format!("\\x{:02x}", c as u32)),
      '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}' => {
        out.push_str(&format!("\\u{:04x}", c as u32));
      }
      c => out.push(c),
    }
  }
  out.push('"');
  out
}
