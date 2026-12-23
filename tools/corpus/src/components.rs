//! The component conformance corpus (component-interfaces spec §9.4, staged plan S5.10, ADR 0105):
//! every case under `corpora/components/<component>/`, run through the built-in component's native
//! binding and the serialising in-process one, which must answer every call as the case expects and
//! as each other.
//!
//! The runner is the kernel's ([`conformance::run`]), the one `janus component check` runs an
//! out-of-tree component's cases with. What is here is which components are built in, and where their
//! cases are.

use pact_janus_kernel::component::NativeComponent;
use pact_janus_kernel::component::PactGenerators;
use pact_janus_kernel::component::conformance::{self, Binding, Case, Report};
use std::path::{Path, PathBuf};

/// Every component compiled into the native embeddings, as they register it (ADR 0122): the HTTP
/// component, the content components, `oauth2`, and the `pact` generators every engine has. The corpus
/// holds what ships, handshake included.
pub fn built_ins() -> Vec<NativeComponent> {
  vec![
    pact_janus_component_json::component(),
    pact_janus_component_text::component(),
    pact_janus_component_form::component(),
    pact_janus_component_xml::component(),
    pact_janus_component_yaml::component(),
    pact_janus_component_multipart::component(),
    pact_janus_component_binary::component(),
    pact_janus_component_http::component(),
    pact_janus_component_oauth2::Oauth2Hook::component(),
    PactGenerators::component(),
  ]
}

/// The bindings a built-in is reached by in tests: natively, and behind frames.
pub fn bindings(component: &NativeComponent) -> Vec<Binding> {
  vec![Binding::native(component), Binding::serialising(component)]
}

/// Every case file under `root` (`corpora/components/`), in path order.
pub fn discover(root: &Path) -> Vec<PathBuf> {
  let mut cases = Vec::new();
  let mut dirs = vec![root.to_path_buf()];
  while let Some(dir) = dirs.pop() {
    let Ok(entries) = std::fs::read_dir(&dir) else {
      continue;
    };
    for entry in entries.flatten() {
      let path = entry.path();
      if path.is_dir() {
        dirs.push(path);
      } else if path.extension().is_some_and(|extension| extension == "json") {
        cases.push(path);
      }
    }
  }
  cases.sort();
  cases
}

/// Run one case file through the built-in it names. A case sits in the directory named for its
/// component, so a reader finds a component's cases in one place.
pub fn run_file(path: &Path, built_ins: &[NativeComponent]) -> Result<Report, String> {
  let text = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
  let case = Case::read(&text)?;
  let directory = path
    .parent()
    .and_then(Path::file_name)
    .and_then(|name| name.to_str())
    .unwrap_or_default();
  if directory != case.component {
    return Err(format!(
      "it is a case of component '{}', and sits in '{directory}/'",
      case.component
    ));
  }
  let built_in = built_ins
    .iter()
    .find(|built_in| built_in.name() == case.component)
    .ok_or_else(|| format!("no built-in component is named '{}'", case.component))?;
  Ok(conformance::run(&case, &bindings(built_in)))
}
