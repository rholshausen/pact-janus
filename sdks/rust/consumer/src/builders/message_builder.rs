//! Builder for constructing Asynchronous message interactions

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

use bytes::Bytes;
use maplit::{btreemap, hashmap};
use pact_models::content_types::ContentType;
use pact_models::generators::Generators;
use pact_models::json_utils::json_to_string;
use pact_models::matchingrules::MatchingRuleCategory;
use pact_models::message::Message;
use pact_models::path_exp::DocPath;
use pact_models::prelude::{MatchingRules, OptionalBody, ProviderState};
use pact_models::v4::async_message::AsynchronousMessage;
use pact_models::v4::interaction::InteractionMarkup;
use pact_models::v4::message_parts::MessageContents;
use serde_json::{Map, Value, json};
use tracing::debug;

use crate::patterns::JsonPattern;
use crate::prelude::{Pattern, PluginInteractionBuilder};

#[derive(Clone, Debug, Default)]
/// Struct that stores the interaction contents for the message
pub struct InteractionContents {
  /// Description of what part this interaction belongs to (in the case of there being more than
  /// one, for instance, request/response messages). For async messages, this will not be used.
  #[allow(dead_code)]
  pub part_name: String,

  /// Body/Contents of the interaction
  pub body: OptionalBody,

  /// Matching rules to apply
  pub rules: Option<MatchingRuleCategory>,

  /// Generators to apply
  pub generators: Option<Generators>,

  /// Message metadata
  pub metadata: Option<HashMap<String, Value>>,

  /// Matching rules to apply to message metadata
  pub metadata_rules: Option<MatchingRuleCategory>,

  /// Markup for the interaction to display in any UI
  pub interaction_markup: String,

  /// The type of the markup (CommonMark or HTML)
  pub interaction_markup_type: String,
}

#[derive(Clone, Debug)]
/// Asynchronous message interaction builder. Normally created via PactBuilder::message_interaction.
pub struct MessageInteractionBuilder {
  description: String,
  provider_states: Vec<ProviderState>,
  comments: Vec<String>,
  test_name: Option<String>,
  key: Option<String>,
  pending: Option<bool>,
  /// Contents of the message. This will include the payload as well as any metadata
  pub message_contents: InteractionContents,
  references: Option<BTreeMap<String, BTreeMap<String, Value>>>,
  /// The contents `contents_from` was last given with a content type, which a plugin the pact uses may set
  /// up (ADR 0131).
  plugin_contents: Option<Value>,
}

impl MessageInteractionBuilder {
  /// Create a new message interaction builder, Description is the interaction description
  /// and interaction_type is the type of message (leave empty for the default type).
  pub fn new<D: Into<String>>(description: D) -> MessageInteractionBuilder {
    MessageInteractionBuilder {
      description: description.into(),
      provider_states: vec![],
      comments: vec![],
      test_name: None,
      key: None,
      pending: None,
      message_contents: Default::default(),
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
  /// # let mut builder = pact_consumer::builders::MessageInteractionBuilder::new("test");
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

  /// Adds a key/value pair to the message metadata. The key can be anything that is convertible
  /// into a string, and the value must be conveyable into a JSON value.
  pub fn metadata<S: Into<String>, J: Into<Value>>(&mut self, key: S, value: J) -> &mut Self {
    let metadata = self.message_contents.metadata.get_or_insert_with(|| hashmap! {});
    metadata.insert(key.into(), value.into());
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

  /// The interaction we've built (in V4 format).
  pub fn build(&self) -> AsynchronousMessage {
    debug!("Building V4 AsynchronousMessage interaction: {:?}", self);

    let mut rules = MatchingRules::default();
    rules
      .add_category("body")
      .add_rules(self.message_contents.rules.as_ref().cloned().unwrap_or_default());

    let metadata = self
      .message_contents
      .metadata
      .as_ref()
      .map(|md| md.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
      .unwrap_or_default();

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

    AsynchronousMessage {
      id: None,
      key: self.key.clone(),
      description: self.description.clone(),
      provider_states: self.provider_states.clone(),
      contents: MessageContents {
        contents: self.message_contents.body.clone(),
        metadata,
        matching_rules: rules,
        generators: self
          .message_contents
          .generators
          .as_ref()
          .cloned()
          .unwrap_or_default(),
      },
      comments,
      pending: self.pending.unwrap_or(false),
      plugin_config: crate::calls::carried(&[("request", self.plugin_contents.clone())]),
      interaction_markup: InteractionMarkup::default(),
      transport: None,
    }
  }

  /// The interaction we've built (in V3 format).
  pub fn build_v3(&self) -> Message {
    debug!("Building V3 Message interaction: {:?}", self);

    let mut rules = MatchingRules::default();
    rules
      .add_category("body")
      .add_rules(self.message_contents.rules.as_ref().cloned().unwrap_or_default());

    let metadata = self
      .message_contents
      .metadata
      .as_ref()
      .map(|md| md.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
      .unwrap_or_default();
    Message {
      id: None,
      description: self.description.clone(),
      provider_states: self.provider_states.clone(),
      contents: self.message_contents.body.clone(),
      metadata,
      matching_rules: rules,
      generators: self
        .message_contents
        .generators
        .as_ref()
        .cloned()
        .unwrap_or_default(),
    }
  }

  /// Configure the interaction contents from a map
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
        None,
      ));
      self.message_contents = InteractionContents {
        body: if let Some(contents) = contents_hashmap.get("contents") {
          OptionalBody::Present(Bytes::from(contents.to_string()), Some(ct.clone()), None)
        } else {
          OptionalBody::Missing
        },
        ..InteractionContents::default()
      };
    } else {
      self.message_contents = InteractionContents {
        body: OptionalBody::from(Value::Object(contents_map.clone())),
        ..InteractionContents::default()
      };
    }

    self
  }

  /// Configure the interaction contents from a plugin builder
  pub async fn contents_for_plugin<B: PluginInteractionBuilder>(&mut self, builder: B) -> &mut Self {
    self.contents_from(builder.build()).await
  }

  /// Specify the body as `JsonPattern`, possibly including special matching
  /// rules.
  ///
  /// ```
  /// use pact_consumer::prelude::*;
  /// use pact_consumer::*;
  /// use pact_consumer::builders::MessageInteractionBuilder;
  ///
  /// MessageInteractionBuilder::new("hello message").json_body(json_pattern!({
  ///     "message": like!("Hello"),
  /// }));
  /// ```
  pub fn json_body<B: Into<JsonPattern>>(&mut self, body: B) -> &mut Self {
    let body = body.into();
    {
      let message_body = OptionalBody::Present(
        body.to_example().to_string().into(),
        Some("application/json".into()),
        None,
      );
      let mut rules = MatchingRuleCategory::empty("content");
      body.extract_matching_rules(DocPath::root(), &mut rules);
      self.message_contents.body = message_body;
      if rules.is_not_empty() {
        match &mut self.message_contents.rules {
          None => self.message_contents.rules = Some(rules.clone()),
          Some(mr) => mr.add_rules(rules.clone()),
        }
      }
    }
    self
  }

  /// Specify the message payload and content type
  pub fn body<B: Into<Bytes>>(&mut self, body: B, content_type: Option<String>) -> &mut Self {
    let message_body = OptionalBody::Present(body.into(), content_type.as_ref().map(|ct| ct.into()), None);
    self.message_contents.body = message_body;
    let metadata = self.message_contents.metadata.get_or_insert_with(|| hashmap! {});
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
}
