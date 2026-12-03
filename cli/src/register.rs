//! The engine every native Janus binary starts from: `janus` (through [`crate::engine`]) and
//! `janus-engine` both call [`native_engine`], so the two cannot offer a host different
//! capabilities. They did, until phase-9 finding 30: `janus-engine` registered no hook
//! implementations, so a verification whose provider states came from an `http` hook ran through
//! the CLI and through no SDK.
//!
//! What a native embedding brings is what the kernel deliberately lacks (lifecycle-hooks spec §8.5,
//! ADR 0013): a filesystem, processes and sockets. So it registers the real HTTP transport and the
//! HTTP component's `http:status-class` matcher (ADR 0057), the JSON and text content components
//! (ADR 0036), the `exec` and `http` hook implementations, the
//! built-in `oauth2` hook component, the WASM loader for out-of-tree components (plan task 8.1),
//! the Pact Broker client (ADR 0032, staged plan S1.3), the configuration loader `config/load`
//! answers with (ADR 0055, staged plan S1.14), the contract file writer `finalise` writes and merges
//! through (ADR 0065, staged plan S2.11), and threads for the work that runs beside the frame
//! stream (ADR 0062). An engine handed none of those refuses
//! a configuration naming them — by name, before a run starts.

use pact_janus_component_http::status;
use pact_janus_hooks_host::{ExecHooks, FileLoader, HttpHooks};
use pact_janus_kernel::component::TransportComponent;
use pact_janus_kernel::hooks::HookInvoker;
use pact_janus_kernel::protocol::{Engine, Threads};
use std::collections::HashMap;
use std::sync::Arc;

/// An engine with everything a native host can offer it, before the handshake. A WASM loader that
/// cannot start leaves the engine with `["in-tree"]`, which `engine/hello` then says — a declared
/// component fails by name rather than the engine failing to start at all.
pub fn native_engine() -> Engine {
  let mut transports: HashMap<String, Arc<dyn TransportComponent>> = HashMap::new();
  transports.insert(
    "http".to_string(),
    Arc::new(pact_janus_component_http::HttpTransport::new()),
  );
  let mut engine = Engine::with_components(
    transports,
    Some(Arc::new(pact_janus_component_json::JsonContent::new())),
  );
  engine.declare_in_tree("content", "json", "1.0.0");
  // The HTTP component is a matcher too (ADR 0057): a v4 `statusCode` rule runs here.
  engine.register_matcher(
    status::NAME,
    "1.0.0",
    status::ACTIONS,
    Arc::new(status::HttpMatcher::new()),
  );
  // XML before text, which claims all of `text/*`, so `text/xml` reaches it (ADR 0039).
  engine.register_content(Arc::new(pact_janus_component_xml::XmlContent::new()));
  engine.declare_in_tree("content", "xml", "1.0.0");
  engine.register_content(Arc::new(pact_janus_component_text::TextContent::new()));
  engine.declare_in_tree("content", "text", "1.0.0");
  engine.register_content(Arc::new(pact_janus_component_form::FormContent::new()));
  engine.declare_in_tree("content", "form", "1.0.0");
  // A part's body is decoded through the registry, declared components first (ADR 0103).
  engine.register_content(Arc::new(pact_janus_component_multipart::MultipartContent::new()));
  engine.declare_in_tree("content", "multipart", "1.0.0");
  match pact_janus_component_host::WasmLoader::new() {
    Ok(loader) => engine.register_component_loader(Arc::new(loader)),
    Err(err) => tracing::warn!(error = %err, "the WASM component loader is unavailable"),
  }
  // Spec §9.3, ADR 0108: a component the engine spawns, the binding the plugin bridge is reached by.
  engine.register_component_loader(Arc::new(pact_janus_component_host::SubprocessLoader::new()));
  engine.register_hook_invoker("exec", Arc::new(ExecHooks::new()) as Arc<dyn HookInvoker>);
  engine.register_hook_invoker("http", Arc::new(HttpHooks::new()) as Arc<dyn HookInvoker>);
  {
    use pact_janus_component_oauth2::Oauth2Hook;
    engine.register_hook_component(
      Oauth2Hook::NAME,
      Oauth2Hook::VERSION,
      Oauth2Hook::hook_points(),
      Arc::new(Oauth2Hook::new()),
    );
  }
  engine.register_broker_client(Arc::new(pact_janus_broker_client::HalBrokerClient::new()));
  // `config/load` (ADR 0055): an SDK reads a project's configuration through the loader
  // `janus verify --config` runs, so a file means the same in every language.
  engine.register_config_loader(Arc::new(FileLoader));
  // `finalise`'s `write` (ADR 0065): several test files' engines merge into one contract file.
  engine.register_contract_writer(Arc::new(crate::contract_files::FileContractWriter));
  // ADR 0062: the exchange loop, a verification run and a publication each run on a thread of
  // their own, which a native process has to give.
  engine.register_background(Arc::new(Threads));
  engine
}
