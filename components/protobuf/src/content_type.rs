//! The content types this component reads, and the message one names (ADR 0123 decision 2).

/// The media types its handshake declares.
pub const MEDIA_TYPES: [&str; 3] = [
  "application/protobuf",
  "application/x-protobuf",
  "application/vnd.google.protobuf",
];

/// A content type this component reads: whether its essence is one of [`MEDIA_TYPES`], and the message
/// its `message` parameter names, if it names one.
pub struct ContentType {
  pub essence: String,
  pub message: Option<String>,
}

impl ContentType {
  pub fn parse(text: &str) -> ContentType {
    let mut segments = text.split(';').map(str::trim);
    let essence = segments.next().unwrap_or_default().to_ascii_lowercase();
    let message = segments
      .filter_map(|segment| segment.split_once('='))
      .find(|(name, _)| name.trim().eq_ignore_ascii_case("message"))
      .map(|(_, value)| value.trim().trim_matches('"').to_string())
      .filter(|value| !value.is_empty());
    ContentType { essence, message }
  }

  pub fn is_ours(&self) -> bool {
    MEDIA_TYPES.contains(&self.essence.as_str())
  }
}

/// The content type `message` is written with: `application/protobuf; message=.<full name>`.
pub fn of_message(full_name: &str) -> String {
  format!("application/protobuf; message=.{full_name}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_message_is_the_message_parameter_whatever_its_case_and_quotes() {
    let parsed = ContentType::parse("Application/Protobuf ; MESSAGE=\".a.B\"; charset=x");
    assert!(parsed.is_ours());
    assert_eq!(parsed.message.as_deref(), Some(".a.B"));
    assert_eq!(ContentType::parse("application/x-protobuf").message, None);
    assert!(!ContentType::parse("application/json; message=a.B").is_ours());
  }
}
