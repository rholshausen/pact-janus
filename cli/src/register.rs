//! The engine every native Janus binary starts from: `janus` (through [`crate::engine`]) and
//! `janus-engine` both call [`native_engine`], so the two cannot offer a host different
//! capabilities. They did, until phase-9 finding 30: `janus-engine` registered no hook
//! implementations, so a verification whose provider states came from an `http` hook ran through
//! the CLI and through no SDK.
//!
//! What a native embedding brings is what the kernel deliberately lacks (lifecycle-hooks spec §8.5,
//! ADR 0013): a filesystem, processes and sockets. So it registers the real HTTP transport and the
//! HTTP component's `http:status-class` matcher (ADR 0057), the built-in content components (ADR
//! 0036 to ADR 0040, ADR 0136, ADR 0146), the `exec` and `http` hook implementations, the
//! built-in `oauth2` hook component, the WASM loader for out-of-tree components (plan task 8.1),
//! the Pact Broker client (ADR 0032, staged plan S1.3), the configuration loader `config/load`
//! answers with (ADR 0055, staged plan S1.14), the contract file writer `finalise` writes and merges
//! through (ADR 0065, staged plan S2.11), and threads for the work that runs beside the frame
//! stream (ADR 0062). An engine handed none of those refuses
//! a configuration naming them — by name, before a run starts.

use pact_janus_hooks_host::{ExecHooks, FileLoader, HttpHooks};
use pact_janus_kernel::hooks::HookInvoker;
use pact_janus_kernel::protocol::{Engine, Threads};
use std::sync::Arc;

/// An engine with everything a native host can offer it, before the handshake. A WASM loader that
/// cannot start leaves the engine with `["in-tree"]`, which `engine/hello` then says — a declared
/// component fails by name rather than the engine failing to start at all.
pub fn native_engine() -> Engine {
  let mut engine = Engine::new();
  // Each built-in is registered by its own handshake, checked as a declared component's is (ADR 0122).
  // XML and YAML before text, which claims all of `text/*`, so `text/xml` and `text/yaml` reach them
  // (ADR 0039, ADR 0136); a multipart
  // part's body is decoded through the registry, declared components first (ADR 0103). The HTTP
  // component is a transport and a matcher: a v4 `statusCode` rule runs here (ADR 0057). The binary
  // component reads nothing and says what octets are (ADR 0146).
  for component in [
    pact_janus_component_http::component(),
    pact_janus_component_json::component(),
    pact_janus_component_xml::component(),
    pact_janus_component_yaml::component(),
    pact_janus_component_text::component(),
    pact_janus_component_form::component(),
    pact_janus_component_multipart::component(),
    pact_janus_component_binary::component(),
    pact_janus_component_oauth2::Oauth2Hook::component(),
  ] {
    let name = component.name().to_string();
    if let Err(refused) = engine.register_component(component) {
      panic!("the built-in component '{name}' was refused: {}", refused.message);
    }
  }
  match pact_janus_component_host::WasmLoader::new() {
    Ok(loader) => engine.register_component_loader(Arc::new(loader)),
    Err(err) => tracing::warn!(error = %err, "the WASM component loader is unavailable"),
  }
  // Spec §9.3, ADR 0108: a component the engine spawns, the binding the plugin bridge is reached by.
  engine.register_component_loader(Arc::new(pact_janus_component_host::SubprocessLoader::new()));
  engine.register_hook_invoker("exec", Arc::new(ExecHooks::new()) as Arc<dyn HookInvoker>);
  engine.register_hook_invoker("http", Arc::new(HttpHooks::new()) as Arc<dyn HookInvoker>);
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
