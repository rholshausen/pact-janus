//! Builder for constructing synchronous message interactions

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use bytes::Bytes;
use maplit::{btreemap, hashmap};
use serde_json::{Map, Value, json};
use tracing::debug;

use pact_models::content_types::ContentType;
use pact_models::generators::Generators;
use pact_models::json_utils::json_to_string;
use pact_models::path_exp::DocPath;
use pact_models::prelude::{MatchingRuleCategory, MatchingRules, OptionalBody, ProviderState};
use pact_models::v4::interaction::InteractionMarkup;
use pact_models::v4::message_parts::MessageContents;
use pact_models::v4::sync_message::SynchronousMessage;

use crate::builders::message_builder::InteractionContents;
use crate::prelude::{JsonPattern, Pattern, PluginInteractionBuilder};

#[derive(Clone, Debug)]
/// Synchronous message interaction builder. Normally created via PactBuilder::sync_message_interaction.
pub struct SyncMessageInteractionBuilder {
  description: String,
  provider_states: Vec<ProviderState>,
  comments: Vec<String>,
  test_name: Option<String>,
  key: Option<String>,
  pending: Option<bool>,
  /// Request contents of the message. This will include the payload as well as any metadata
  pub request_contents: InteractionContents,
  /// Response contents of the message. This will include the payloads as well as any metadata
  pub response_contents: Vec<InteractionContents>,
  references: Option<BTreeMap<String, BTreeMap<String, Value>>>,
  /// The contents `contents_from` was last given with a content type, which a plugin the pact uses may set
  /// up, and how many responses there were before (ADR 0131).
  plugin_contents: Option<Value>,
}

impl SyncMessageInteractionBuilder {
  /// Create a new message interaction builder
  pub fn new<D: Into<String>>(description: D) -> SyncMessageInteractionBuilder {
    SyncMessageInteractionBuilder {
      description: description.into(),
      provider_states: vec![],
      comments: vec![],
      test_name: None,
      key: None,
      pending: None,
      request_contents: Default::default(),
      response_contents: vec![],
      references: None,
      plugin_contents: None,
    }
  }

  /// Specify a "provider state" for this interaction. This is normally use to
  /// set up database fixtures when using a pact to test a provider.
  pub fn given<G: Into<String>>(&mut self, given: G) -> &mut Self {
    self.provider_states.push(ProviderState::default(given.into()));
    self
  }

  /// Specify a "provider state" for this interaction with some defined parameters. This is
  /// normally use to set up database fixtures when using a pact to test a provider.
  ///
  /// The paramaters must be provided as a serde_json::Value Object.
  pub fn given_with_params<G: Into<String>>(&mut self, given: G, params: &Value) -> &mut Self {
    let params = if let Some(params) = params.as_object() {
      params.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    } else {
      HashMap::default()
    };

    self.provider_states.push(ProviderState {
      name: given.into(),
      params,
    });
    self
  }

  /// Adds a text comment to this interaction. This allows to specify just a bit more information
  /// about the interaction. It has no functional impact, but can be displayed in the broker HTML
  /// page, and potentially in the test output.
  pub fn comment<G: Into<String>>(&mut self, comment: G) -> &mut Self {
    self.comments.push(comment.into());
    self
  }

  /// Sets the test name for this interaction. This allows to specify just a bit more information
  /// about the interaction. It has no functional impact, but can be displayed in the broker HTML
  /// page, and potentially in the test output.
  pub fn test_name<G: Into<String>>(&mut self, name: G) -> &mut Self {
    self.test_name = Some(name.into());
    self
  }

  /// Sets an external reference for the interaction.  The reference will be stored in the Pact
  /// file comments under the group. For instance, you could store the AsyncAPI operation ID that
  /// the interaction corresponds to as an external reference.
  /// ```
  /// # let mut builder = pact_consumer::builders::SyncMessageInteractionBuilder::new("test");
  /// builder.reference("asyncapi", "operationId", "createUser");
  /// ```
  pub fn reference<G: Into<String>, N: Into<String>, J: Into<Value>>(
    &mut self,
    group: G,
    name: N,
    value: J,
  ) -> &mut Self {
    if let Some(references) = self.references.as_mut() {
      match references.entry(group.into()) {
        std::collections::btree_map::Entry::Vacant(entry) => {
          entry.insert(btreemap! { name.into() => value.into() });
        }
        std::collections::btree_map::Entry::Occupied(mut entry) => {
          entry.get_mut().insert(name.into(), value.into());
        }
      }
    } else {
      self.references = Some(btreemap! {
        group.into() => btreemap!{
          name.into() => value.into()
        }
      });
    }
    self
  }

  /// Specify a unique key for this interaction. This key will be used to determine equality of
  /// the interaction, so must be unique.
  pub fn with_key<G: Into<String>>(&mut self, key: G) -> &mut Self {
    self.key = Some(key.into());
    self
  }

  /// Sets this interaction as pending. This will permantly mark the interaction as pending in the
  /// Pact file, and it will not cause a verification failure.
  pub fn pending(&mut self, pending: bool) -> &mut Self {
    self.pending = Some(pending);
    self
  }

  /// Adds a key/value pair to the message request metadata. The key can be anything that is
  /// convertible into a string, and the value must be conveyable into a JSON value.
  pub fn request_metadata<S: Into<String>, J: Into<Value>>(&mut self, key: S, value: J) -> &mut Self {
    let metadata = self.request_contents.metadata.get_or_insert_with(|| hashmap! {});
    metadata.insert(key.into(), value.into());
    self
  }

  /// The interaction we've built (in V4 format).
  pub fn build(&self) -> SynchronousMessage {
    debug!("Building V4 SynchronousMessages interaction: {:?}", self);

    let mut rules = MatchingRules::default();
    rules
      .add_category("body")
      .add_rules(self.request_contents.rules.as_ref().cloned().unwrap_or_default());
    rules.add_category("metadata").add_rules(
      self
        .request_contents
        .metadata_rules
        .as_ref()
        .cloned()
        .unwrap_or_default(),
    );

    let mut comments = hashmap! {
      "text".to_string() => json!(self.comments),
      "testname".to_string() => json!(self.test_name)
    };
    if let Some(references) = &self.references {
      comments.insert(
        "references".to_string(),
        references.iter().map(|(k, v)| (k.clone(), json!(v))).collect(),
      );
    }

    SynchronousMessage {
      id: None,
      key: self.key.clone(),
      description: self.description.clone(),
      provider_states: self.provider_states.clone(),
      request: MessageContents {
        contents: self.request_contents.body.clone(),
        metadata: self
          .request_contents
          .metadata
          .as_ref()
          .cloned()
          .unwrap_or_default(),
        matching_rules: rules,
        generators: self
          .request_contents
          .generators
          .as_ref()
          .cloned()
          .unwrap_or_default(),
      },
      response: self
        .response_contents
        .iter()
        .map(|contents| {
          let mut rules = MatchingRules::default();
          rules
            .add_category("body")
            .add_rules(contents.rules.as_ref().cloned().unwrap_or_default());
          rules
            .add_category("metadata")
            .add_rules(contents.metadata_rules.as_ref().cloned().unwrap_or_default());
          MessageContents {
            contents: contents.body.clone(),
            metadata: contents.metadata.as_ref().cloned().unwrap_or_default(),
            matching_rules: rules,
            generators: self
              .request_contents
              .generators
              .as_ref()
              .cloned()
              .unwrap_or_default(),
          }
        })
        .collect(),
      comments,
      pending: self.pending.unwrap_or(false),
      plugin_config: crate::calls::carried(&[("request", self.plugin_contents.clone())]),
      interaction_markup: InteractionMarkup::default(),
      transport: None,
    }
  }

  /// Configure the interaction contents from a map of values
  pub async fn contents_from(&mut self, contents: Value) -> &mut Self {
    debug!("Configuring interaction from {:?}", contents);

    let contents_map = contents.as_object().cloned().unwrap_or(Map::default());
    let contents_hashmap: HashMap<String, Value> =
      contents_map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    if let Some(content_type) = contents_map.get("pact:content-type") {
      let ct = ContentType::parse(json_to_string(content_type).as_str()).unwrap();

      self.plugin_contents = Some(crate::calls::plugin_contents(
        &json_to_string(content_type),
        &contents,
        Some(self.response_contents.len()),
      ));
      self.setup_core_matcher(Some(ct.clone()), &contents_hashmap);
    } else {
      debug!("No content type provided, will use the internal implementation");

      self.setup_core_matcher(None, &contents_hashmap);
    }

    self
  }

  /// Configure the interaction contents from a plugin builder
  pub async fn contents_for_plugin<B: PluginInteractionBuilder>(&mut self, builder: B) -> &mut Self {
    self.contents_from(builder.build()).await
  }

  fn setup_core_matcher(&mut self, content_type: Option<ContentType>, config: &HashMap<String, Value>) {
    if let Some(request) = config.get("request") {
      let mut body = OptionalBody::from(request);
      if let Some(ct) = content_type.as_ref() {
        body.set_content_type(ct);
      }

      self.request_contents = InteractionContents {
        body,
        ..InteractionContents::default()
      };
    }
    if let Some(responses) = config.get("response") {
      match responses {
        Value::Array(responses) => {
          for response in responses {
            let mut body = OptionalBody::from(response);
            if let Some(ct) = content_type.as_ref() {
              body.set_content_type(ct);
            }

            self.response_contents.push(InteractionContents {
              body,
              ..InteractionContents::default()
            });
          }
        }
        _ => {
          let mut body = OptionalBody::from(responses);
          if let Some(ct) = content_type.as_ref() {
            body.set_content_type(ct);
          }

          self.response_contents.push(InteractionContents {
            body,
            ..InteractionContents::default()
          });
        }
      }
    }
  }

  /// Specify the body as `JsonPattern`, possibly including special matching
  /// rules.
  ///
  /// ```
  /// use pact_consumer::prelude::*;
  /// use pact_consumer::*;
  /// use pact_consumer::builders::SyncMessageInteractionBuilder;
  ///
  /// SyncMessageInteractionBuilder::new("hello message").request_json_body(json_pattern!({
  ///     "message": like!("Hello"),
  /// }));
  /// ```
  pub fn request_json_body<B: Into<JsonPattern>>(&mut self, body: B) -> &mut Self {
    let body = body.into();
    {
      let message_body = OptionalBody::Present(
        body.to_example().to_string().into(),
        Some("application/json".into()),
        None,
      );
      let mut rules = MatchingRuleCategory::empty("content");
      body.extract_matching_rules(DocPath::root(), &mut rules);
      self.request_contents.body = message_body;
      if rules.is_not_empty() {
        match &mut self.request_contents.rules {
          None => self.request_contents.rules = Some(rules.clone()),
          Some(mr) => mr.add_rules(rules.clone()),
        }
      }
    }
    self
  }

  /// Specify the message request payload and content type
  pub fn request_body<B: Into<Bytes>>(&mut self, body: B, content_type: Option<String>) -> &mut Self {
    let message_body = OptionalBody::Present(body.into(), content_type.as_ref().map(|ct| ct.into()), None);
    self.request_contents.body = message_body;
    let metadata = self.request_contents.metadata.get_or_insert_with(|| hashmap! {});
    if let Some(content_type) = content_type {
      match metadata.entry("contentType".to_string()) {
        Entry::Occupied(_) => {}
        Entry::Vacant(entry) => {
          entry.insert(Value::String(content_type.clone()));
        }
      }
    }
    self
  }

  ///  Sets the request message contents
  pub fn request_contents(&mut self, contents: &MessageContents) -> &mut Self {
    self.request_contents.body = contents.contents.clone();
    let metadata = self.request_contents.metadata.get_or_insert_with(|| hashmap! {});
    metadata.extend(contents.metadata.iter().map(|(k, v)| (k.clone(), v.clone())));

    if let Some(category) = contents.matching_rules.rules_for_category("body") {
      let rules = self
        .request_contents
        .rules
        .get_or_insert_with(|| MatchingRuleCategory::empty("body"));
      rules.add_rules(category);
    }

    if let Some(category) = contents.matching_rules.rules_for_category("metadata") {
      let rules = self
        .request_contents
        .metadata_rules
        .get_or_insert_with(|| MatchingRuleCategory::empty("metadata"));
      rules.add_rules(category);
    }

    let generators = self
      .request_contents
      .generators
      .get_or_insert_with(Generators::default);
    generators.add_generators(contents.generators.clone());
    self
  }

  /// Specify the body as `JsonPattern`, possibly including special matching
  /// rules. You can call this method multiple times, each will add a new response message to the
  /// interaction.
  ///
  /// ```
  /// use pact_consumer::prelude::*;
  /// use pact_consumer::*;
  /// use pact_consumer::builders::SyncMessageInteractionBuilder;
  ///
  /// SyncMessageInteractionBuilder::new("hello message").response_json_body(json_pattern!({
  ///     "message": like!("Hello"),
  /// }));
  /// ```
  pub fn response_json_body<B: Into<JsonPattern>>(&mut self, body: B) -> &mut Self {
    let body = body.into();
    {
      let message_body = OptionalBody::Present(
        body.to_example().to_string().into(),
        Some("application/json".into()),
        None,
      );
      let mut rules = MatchingRuleCategory::empty("content");
      body.extract_matching_rules(DocPath::root(), &mut rules);
      self.response_contents.push(InteractionContents {
        part_name: "response".to_string(),
        body: message_body.clone(),
        rules: if rules.is_not_empty() { Some(rules) } else { None },
        ..InteractionContents::default()
      });
    }
    self
  }

  /// Specify the message response payload and content type. You can call this method multiple
  /// times, each will add a new response message to the interaction.
  pub fn response_body<B: Into<Bytes>>(&mut self, body: B, content_type: Option<String>) -> &mut Self {
    let message_body = OptionalBody::Present(body.into(), content_type.as_ref().map(|ct| ct.into()), None);
    let mut metadata = hashmap! {};
    if let Some(content_type) = content_type {
      metadata.insert(" contentType".to_string(), Value::String(content_type.clone()));
    }
    let response = InteractionContents {
      part_name: "response".to_string(),
      body: message_body,
      rules: None,
      generators: None,
      metadata: Some(metadata),
      metadata_rules: None,
      interaction_markup: "".to_string(),
      interaction_markup_type: "".to_string(),
    };

    self.response_contents.push(response);
    self
  }

  ///  Sets the response message contents. You can call this method multiple
  /// times, each will add a new response message to the interaction.
  pub fn response_contents(&mut self, contents: &MessageContents) -> &mut Self {
    let response = InteractionContents {
      part_name: "response".to_string(),
      body: contents.contents.clone(),
      rules: contents.matching_rules.rules_for_category("body"),
      generators: Some(contents.generators.clone()),
      metadata: Some(contents.metadata.clone()),
      metadata_rules: contents.matching_rules.rules_for_category("metadata"),
      interaction_markup: "".to_string(),
      interaction_markup_type: "".to_string(),
    };

    self.response_contents.push(response);
    self
  }
}
