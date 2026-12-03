//! `janus derive` from a `.proto` (ADR 0123 decision 5): a message producer's shape, one entry per
//! message the person running it names, since a `.proto` says what messages exist and not which ones
//! the application sends. Each entry is selected by the message type its metadata's `contentType`
//! names, which is how pact-jvm's protobuf messages carry it, and its body is the shape of the
//! document the protobuf component decodes the message to: the component's own mapping, linked here.

use super::{Loss, Options};
use pact_janus_component_protobuf::{content_type, descriptors, shape};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The entries for `messages` in `file`, compiled with each of `import_paths` and then `file`'s own
/// directory as import paths; or why the file cannot be read.
pub fn interactions(
  file: &Path,
  messages: &[String],
  import_paths: &[PathBuf],
  options: &Options,
  losses: &mut Vec<Loss>,
) -> Result<Vec<Value>, String> {
  let mut roots = import_paths.to_vec();
  roots.push(
    file
      .parent()
      .filter(|parent| !parent.as_os_str().is_empty())
      .unwrap_or(Path::new("."))
      .to_path_buf(),
  );
  let pool = descriptors::compile(&roots, [file.to_path_buf()])?;
  let mut interactions = Vec::new();
  for named in messages {
    let message = descriptors::message(&pool, named)?;
    let full = format!(".{}", message.full_name());
    let description = format!("send {full}");
    let (body, lost) = shape::of(
      &message,
      shape::Options {
        assume_non_empty: options.assume_non_empty,
      },
    );
    losses.extend(lost.into_iter().map(|loss| Loss {
      pointer: loss.at,
      code: loss.code,
      entry: Some(description.clone()),
      message: loss.message,
    }));
    let content_type = content_type::of_message(message.full_name());
    let metadata = json!({
      "members": { "contentType": { "example": content_type, "shape": "http:media-type", "type": content_type } },
      "shape": "object"
    });
    interactions.push(json!({
      "description": description,
      "selector": { "message": { "metadata": metadata } },
      "source": { "proto": slashed(file), "message": full },
      "parts": { "message": { "metadata": metadata, "body": body } }
    }));
  }
  Ok(interactions)
}

/// `path` with `/` between its components, whatever the system's separator, since it names the file.
fn slashed(path: &Path) -> String {
  path
    .components()
    .map(|component| component.as_os_str().to_string_lossy().into_owned())
    .collect::<Vec<_>>()
    .join("/")
}
