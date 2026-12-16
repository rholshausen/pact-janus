use std::collections::HashMap;

use bytes::Bytes;
use maplit::*;
use pact_models::bodies::OptionalBody;
use pact_models::generators::Generators;
use pact_models::matchingrules::MatchingRules;
use pact_models::prelude::ContentType;
use pact_models::response::Response;
use pact_models::v4::http_parts::{HttpResponse, body_from_json};
use pact_models::v4::interaction::InteractionMarkup;
use serde_json::Value;

use crate::prelude::*;

/// Builder for `Response` objects. Normally created via `PactBuilder`.
#[derive(Clone, Debug, Default)]
pub struct ResponseBuilder {
  response: HttpResponse,
  interaction_markup: InteractionMarkup,
  /// The contents `contents` was last given, which a plugin the pact uses may set up (ADR 0131).
  plugin_contents: Option<Value>,
}

impl ResponseBuilder {
  /// Set the status code for the response. Defaults to `200`.
  ///
  /// ```
  /// use pact_consumer::builders::ResponseBuilder;
  /// use pact_consumer::prelude::*;
  ///
  /// let response = ResponseBuilder::default().status(404).build();
  /// assert_eq!(response.status, 404);
  /// ```
  pub fn status(&mut self, status: u16) -> &mut Self {
    self.response.status = status;
    self
  }

  // This is a partial list of popular HTTP status codes. If you use any
  // others regularly, feel free to add them.

  /// Set the status code to `200 OK`. (This is default.)
  pub fn ok(&mut self) -> &mut Self {
    self.status(200)
  }

  /// Set the status code to `201 Created`.
  pub fn created(&mut self) -> &mut Self {
    self.status(201)
  }

  /// Set the status code to `204 No Content`.
  pub fn no_content(&mut self) -> &mut Self {
    self.status(204)
  }

  /// Set the status code to `401 Unauthorized`.
  pub fn unauthorized(&mut self) -> &mut Self {
    self.status(401)
  }

  /// Set the status code to `403 Forbidden`.
  pub fn forbidden(&mut self) -> &mut Self {
    self.status(403)
  }

  /// Set the status code to `404 Not Found`.
  pub fn not_found(&mut self) -> &mut Self {
    self.status(404)
  }

  /// Build the specified `Response` object.
  pub fn build(&self) -> Response {
    self.response.as_v3_response()
  }

  /// Build the specified `Response` object in V4 format.
  pub fn build_v4(&self) -> HttpResponse {
    self.response.clone()
  }

  // TODO: This needs to setup rules/generators based on the content type
  fn setup_core_matcher(&mut self, content_type: &ContentType, definition: Value) {
    match definition {
      Value::String(s) => {
        self.response.body = OptionalBody::Present(Bytes::from(s), Some(content_type.clone()), None)
      }
      Value::Object(ref o) if o.contains_key("contents") => {
        self.response.body = body_from_json(&definition, "contents", &None);
      }
      _ => {}
    }
  }

  /// Set the body using the definition. If the body is being supplied by a plugin,
  /// this is what is sent to the plugin to setup the body.
  ///
  /// Janus: they are set up here as no plugin sets them up, and again by the engine, as pact_consumer
  /// sets them up, when the pact uses a plugin, which sets them up when it claims `content_type`.
  pub async fn contents(&mut self, content_type: ContentType, definition: Value) -> &mut Self {
    self.plugin_contents = Some(crate::calls::plugin_contents(
      &content_type.to_string(),
      &definition,
      None,
    ));
    self.setup_core_matcher(&content_type, definition);

    self
  }

  /// Configure the interaction contents from a plugin builder
  pub async fn contents_for_plugin<B: PluginInteractionBuilder>(
    &mut self,
    content_type: ContentType,
    builder: B,
  ) -> &mut Self {
    self.contents(content_type, builder.build()).await
  }

  pub(crate) fn plugin_contents(&self) -> Option<Value> {
    self.plugin_contents.clone()
  }

  pub(crate) fn interaction_markup(&self) -> InteractionMarkup {
    self.interaction_markup.clone()
  }
}

impl HttpPartBuilder for ResponseBuilder {
  fn headers_and_matching_rules_mut(&mut self) -> (&mut HashMap<String, Vec<String>>, &mut MatchingRules) {
    (
      self.response.headers.get_or_insert(hashmap! {}),
      &mut self.response.matching_rules,
    )
  }

  fn generators(&mut self) -> &mut Generators {
    &mut self.response.generators
  }

  fn body_and_matching_rules_mut(&mut self) -> (&mut OptionalBody, &mut MatchingRules) {
    (&mut self.response.body, &mut self.response.matching_rules)
  }
}
