//! A component compiled into the embedding, as the native binding reaches it (component-interfaces spec
//! §9.1, ADR 0122): its handshake document and the interfaces it implements, bound.
//!
//! The handshake happens for a built-in too. [`NativeComponent::resolve`] asks it `component/hello`
//! through [`wire::serve`], as a loader asks a WASM or subprocess component, and checks the answer with
//! the loader's own checks. What the engine knows of it afterwards is what that answer declares: the
//! content types it is asked about, the kinds it is started for and what they declare, the actions it
//! runs, its operators' comparability, its generators and its hook points. None of it comes from its
//! code.

use super::loader::check_hello;
use super::wire::{self, DeclaredTransport, Served};
use super::{
  Compile, CompileResult, ComponentError, ContentComponent, Decode, DecodeResult, Detect, DetectResult,
  Encode, EncodeResult, HookComponent, Label, LabelResult, Loaded, MatcherComponent, Resolved,
  TransportComponent, Unavailable, media_type_matches,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// A built-in: the handshake document it answers `component/hello` with, and each interface it
/// implements. What it declares is checked when it is resolved, never trusted.
#[derive(Clone)]
pub struct NativeComponent {
  pub hello: Value,
  pub content: Option<Arc<dyn ContentComponent>>,
  pub matcher: Option<Arc<dyn MatcherComponent>>,
  pub transport: Option<Arc<dyn TransportComponent>>,
  pub hook: Option<Arc<dyn HookComponent>>,
}

impl NativeComponent {
  /// A built-in answering `component/hello` with `hello`, implementing nothing yet.
  pub fn new(hello: Value) -> Self {
    NativeComponent {
      hello,
      content: None,
      matcher: None,
      transport: None,
      hook: None,
    }
  }

  pub fn with_content(mut self, content: Arc<dyn ContentComponent>) -> Self {
    self.content = Some(content);
    self
  }

  pub fn with_matcher(mut self, matcher: Arc<dyn MatcherComponent>) -> Self {
    self.matcher = Some(matcher);
    self
  }

  pub fn with_transport(mut self, transport: Arc<dyn TransportComponent>) -> Self {
    self.transport = Some(transport);
    self
  }

  pub fn with_hook(mut self, hook: Arc<dyn HookComponent>) -> Self {
    self.hook = Some(hook);
    self
  }

  /// The name its handshake gives, or `?` when it gives none.
  pub fn name(&self) -> &str {
    self
      .hello
      .pointer("/component/name")
      .and_then(Value::as_str)
      .unwrap_or("?")
  }

  /// Its interfaces as [`wire::serve`] reaches them, `component/hello` included.
  pub fn served(&self) -> Served<'_> {
    Served {
      hello: Some(&self.hello),
      content: self.content.as_deref(),
      matcher: self.matcher.as_deref(),
      hook: self.hook.as_deref(),
    }
  }

  /// Handshake with it and check what it answers, as a declared component is checked (spec §2.4, §3.2,
  /// §3.3; ADR 0122 decision 2). A refusal is a defect in what the embedding was built with.
  pub fn resolve(&self) -> Result<Resolved, Unavailable> {
    let name = self.name().to_string();
    let invalid = |message: String| Unavailable {
      component: name.clone(),
      message,
      details: json!({ "component": name, "reason": "component-invalid" }),
    };
    let hello = wire::serve(self.served(), "component/hello", &wire::hello_request()).map_err(|error| {
      invalid(format!(
        "the built-in component '{name}' did not answer its handshake: {}",
        error.message
      ))
    })?;
    let implements = |interface: &str| {
      hello
        .get("interfaces")
        .and_then(Value::as_array)
        .is_some_and(|interfaces| interfaces.iter().any(|i| i == interface))
    };
    let content = self.content.clone().map(|inner| {
      Arc::new(DeclaredContent {
        inner,
        media_types: wire::declared_media_types(&hello),
      }) as Arc<dyn ContentComponent>
    });
    let transport = match (&self.transport, implements("transport")) {
      (Some(inner), true) => Some(Arc::new(
        DeclaredTransport::new(Arc::clone(inner), &hello)
          .map_err(|why| invalid(format!("the built-in component '{name}': {why}")))?,
      ) as Arc<dyn TransportComponent>),
      _ => None,
    };
    check_hello(
      &name,
      "in-tree",
      Loaded {
        hello,
        content,
        transport,
        matcher: self.matcher.clone(),
        hook: self.hook.clone(),
        fetched: None,
      },
    )
  }
}

/// A built-in content component, asked about the types its handshake's `content-types` declare (spec
/// §3.3, ADR 0122 decision 3), as a loaded one is by [`wire::PipeClient`].
struct DeclaredContent {
  inner: Arc<dyn ContentComponent>,
  media_types: Vec<String>,
}

impl ContentComponent for DeclaredContent {
  fn handles(&self, content_type: &str) -> bool {
    self
      .media_types
      .iter()
      .any(|pattern| media_type_matches(pattern, content_type))
  }

  fn decode(&self, req: Decode) -> Result<DecodeResult, ComponentError> {
    self.inner.decode(req)
  }

  fn encode(&self, req: Encode) -> Result<EncodeResult, ComponentError> {
    self.inner.encode(req)
  }

  fn compile(&self, req: Compile) -> Result<CompileResult, ComponentError> {
    self.inner.compile(req)
  }

  fn detect(&self, req: Detect) -> Result<DetectResult, ComponentError> {
    self.inner.detect(req)
  }

  fn label(&self, req: Label) -> Result<LabelResult, ComponentError> {
    self.inner.label(req)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::component::{Apply, ApplyResult};
  use pretty_assertions::assert_eq;

  struct Silent;

  impl MatcherComponent for Silent {
    fn apply(&self, _req: Apply) -> Result<ApplyResult, ComponentError> {
      Ok(ApplyResult { results: Vec::new() })
    }
  }

  fn matcher(contributes: Value) -> NativeComponent {
    NativeComponent::new(json!({
      "component-protocol-version": 1,
      "component": { "name": "stub", "version": "1.2.0" },
      "interfaces": ["matcher"],
      "contributes": contributes,
      "capabilities": {}
    }))
    .with_matcher(Arc::new(Silent))
  }

  #[test]
  fn a_built_in_is_resolved_from_what_its_handshake_declares() {
    let resolved = matcher(json!({
      "actions": [ { "name": "stub:same" } ],
      "operators": [ { "name": "stub:same", "comparability": "exact" } ]
    }))
    .resolve()
    .expect("resolves");
    assert_eq!(
      (resolved.name.as_str(), resolved.version.as_str()),
      ("stub", "1.2.0")
    );
    assert_eq!(resolved.actions, vec!["stub:same".to_string()]);
    assert_eq!(
      resolved.comparabilities.get("stub:same"),
      Some(&crate::component::Comparability::Exact)
    );
    assert_eq!(resolved.source.kind, "in-tree");
  }

  #[test]
  fn a_built_in_passes_the_checks_a_declared_component_does() {
    let refused = matcher(json!({ "actions": [ { "name": "other:same" } ] }))
      .resolve()
      .err()
      .expect("refused");
    assert!(
      refused.message.contains("not in its own namespace"),
      "{}",
      refused.message
    );
    let unbound = NativeComponent::new(json!({
      "component-protocol-version": 1,
      "component": { "name": "stub", "version": "1.0.0" },
      "interfaces": ["content"]
    }))
    .resolve()
    .err()
    .expect("refused");
    assert!(
      unbound.message.contains("implements 'content'"),
      "{}",
      unbound.message
    );
  }

  #[test]
  fn a_built_in_answers_its_handshake_only_in_a_version_it_speaks() {
    let component = matcher(json!({}));
    let answered = wire::serve(
      component.served(),
      "component/hello",
      &json!({ "component-protocol-versions": [1] }),
    )
    .unwrap();
    assert_eq!(answered, component.hello);
    let refused = wire::serve(
      component.served(),
      "component/hello",
      &json!({ "component-protocol-versions": [2] }),
    )
    .unwrap_err();
    assert_eq!(refused.code, "protocol-version-unsupported");
    assert_eq!(refused.details.as_deref(), Some(&json!({ "supported": [1] })));
  }

  #[test]
  fn a_built_in_is_asked_about_the_content_types_it_declares_and_no_others() {
    struct Everything;
    impl ContentComponent for Everything {
      fn handles(&self, _content_type: &str) -> bool {
        true
      }
      fn decode(&self, _req: Decode) -> Result<DecodeResult, ComponentError> {
        unreachable!()
      }
      fn encode(&self, _req: Encode) -> Result<EncodeResult, ComponentError> {
        unreachable!()
      }
      fn compile(&self, _req: Compile) -> Result<CompileResult, ComponentError> {
        unreachable!()
      }
      fn detect(&self, _req: Detect) -> Result<DetectResult, ComponentError> {
        unreachable!()
      }
    }
    let resolved = NativeComponent::new(json!({
      "component-protocol-version": 1,
      "component": { "name": "stub", "version": "1.0.0" },
      "interfaces": ["content"],
      "contributes": { "content-types": [ { "media-type": "application/*+stub" } ] }
    }))
    .with_content(Arc::new(Everything))
    .resolve()
    .expect("resolves");
    let content = resolved.content.expect("bound");
    assert!(content.handles("application/vnd.thing+stub"));
    assert!(!content.handles("application/json"));
  }
}
