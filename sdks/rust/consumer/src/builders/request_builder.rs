use std::collections::HashMap;

use bytes::Bytes;
use maplit::*;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::ContentType;
use pact_models::expression_parser::DataType;
use pact_models::generators::{Generator, GeneratorCategory, Generators};
use pact_models::json_utils::body_from_json;
use pact_models::matchingrules::{Category, MatchingRules};
use pact_models::path_exp::DocPath;
use pact_models::request::Request;
use pact_models::v4::http_parts::HttpRequest;
use pact_models::v4::interaction::InteractionMarkup;
use serde_json::Value;

use crate::prelude::*;
use crate::util::GetDefaulting;

/// Builder for `Request` objects. Normally created via `PactBuilder`.
#[derive(Clone, Debug, Default)]
pub struct RequestBuilder {
  request: HttpRequest,
  interaction_markup: InteractionMarkup,
  /// The contents `contents` was last given, which a plugin the pact uses may set up (ADR 0131).
  plugin_contents: Option<Value>,
}

impl RequestBuilder {
  /// Specify the request method. Defaults to `"GET"`.
  ///
  /// ```
  /// use pact_consumer::builders::RequestBuilder;
  /// use pact_consumer::prelude::*;
  ///
  /// let request = RequestBuilder::default().method("POST").build();
  /// assert_eq!(request.method, "POST");
  /// ```
  pub fn method<M: Into<String>>(&mut self, method: M) -> &mut Self {
    self.request.method = method.into();
    self
  }

  /// Set the HTTP method to `GET`. This is the default, so we don't actually
  /// care.
  pub fn get(&mut self) -> &mut Self {
    self.method("GET")
  }

  /// Set the HTTP method to `POST`.
  pub fn post(&mut self) -> &mut Self {
    self.method("POST")
  }

  /// Set the HTTP method to `PUT`.
  pub fn put(&mut self) -> &mut Self {
    self.method("PUT")
  }

  /// Set the HTTP method to `DELETE`.
  pub fn delete(&mut self) -> &mut Self {
    self.method("DELETE")
  }

  /// Specify the request path. Defaults to `"/"`.
  pub fn path<P: Into<StringPattern>>(&mut self, path: P) -> &mut Self {
    let path = path.into();
    self.request.path = path.to_example();
    path.extract_matching_rules(
      DocPath::empty(),
      self.request.matching_rules.add_category(Category::PATH),
    );
    self
  }

  /// Specify the request path with generators. Defaults to `"/"`.
  pub fn path_from_provider_state<E, P: Into<StringPattern>>(&mut self, expression: E, path: P) -> &mut Self
  where
    E: Into<String>,
  {
    let path = path.into();
    let expression = expression.into();
    self.path(path);
    {
      let generators = self.generators();
      generators.add_generator(
        &GeneratorCategory::PATH,
        Generator::ProviderStateGenerator(expression, Some(DataType::STRING)),
      )
    }
    self
  }

  /// Specify a query parameter. You may pass either a single value or
  /// a list of values to represent a repeated parameter.
  ///
  /// ```
  /// use pact_consumer::*;
  /// use pact_consumer::builders::RequestBuilder;
  /// use regex::Regex;
  ///
  /// RequestBuilder::default()
  ///     .query_param("simple", "value")
  ///     .query_param("pattern", term!("^[0-9]+$", "123"));
  /// ```
  ///
  /// To pass multiple parameters with the same name, call `query_param` more
  /// than once with the same `key`.
  pub fn query_param<K, V>(&mut self, key: K, value: V) -> &mut Self
  where
    K: Into<String>,
    V: Into<StringPattern>,
  {
    let key = key.into();
    let value = value.into();

    // Extract our example JSON and add it the `Vec` for the appropriate
    // parameter.
    self
      .request
      .query
      .get_defaulting()
      .entry(key.clone())
      .or_insert_with(Default::default)
      .push(Some(value.to_example()));

    let mut path = DocPath::root();
    path.push_field(key);

    // Extract our matching rules.
    value.extract_matching_rules(path, self.request.matching_rules.add_category("query"));

    self
  }

  /// Build the specified `Request` object.
  pub fn build(&self) -> Request {
    self.request.as_v3_request()
  }

  /// Build the specified `Request` object in V4 format.
  pub fn build_v4(&self) -> HttpRequest {
    self.request.clone()
  }

  // TODO: This needs to setup rules/generators based on the content type
  fn setup_core_matcher(&mut self, content_type: &ContentType, definition: Value) {
    match definition {
      Value::String(s) => {
        self.request.body = OptionalBody::Present(Bytes::from(s), Some(content_type.clone()), None)
      }
      Value::Object(ref o) if o.contains_key("contents") => {
        self.request.body = body_from_json(&definition, "contents", &None);
      }
      _ => {}
    }
  }

  /// Set the request body using the JSON data. If the body is being supplied by a plugin,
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

impl HttpPartBuilder for RequestBuilder {
  fn headers_and_matching_rules_mut(&mut self) -> (&mut HashMap<String, Vec<String>>, &mut MatchingRules) {
    (
      self.request.headers.get_or_insert(hashmap! {}),
      &mut self.request.matching_rules,
    )
  }

  fn generators(&mut self) -> &mut Generators {
    &mut self.request.generators
  }

  fn body_and_matching_rules_mut(&mut self) -> (&mut OptionalBody, &mut MatchingRules) {
    (&mut self.request.body, &mut self.request.matching_rules)
  }
}
