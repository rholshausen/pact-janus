//! `consumer-session/add-pact-interaction` (ADR 0066): the calls a consumer library makes to `pact_ffi` to
//! build one interaction, applied as the FFI applies them, then converted as `janus upgrade` converts
//! a pact's interaction.
//!
//! A library that builds its interactions through the FFI (pact-js, pact-python, pact-go, pact-net,
//! pact-php) is a list of these calls, so a compatibility facade over one records the calls rather
//! than making them, and the engine makes them here. Each step is `{ call, … }`, named after the FFI
//! function without its `pactffi_` prefix, with its arguments by name. Where the FFI takes integration
//! JSON in a string, a step may carry the JSON value itself: a string is the text as given and any
//! other value its JSON text, which is what the library would have passed. A file the FFI would read
//! the host has read: the step carries its name and its octets, base64-encoded.
//!
//! Ported from pact-reference's `pact_ffi` at `1f1c2e61` (`src/mock_server/handles.rs`:
//! `pactffi_upon_receiving`, `pactffi_given`, `pactffi_given_with_params`, `pactffi_with_request`,
//! `pactffi_with_query_parameter`, `pactffi_with_header_v2`, `pactffi_response_status_v2`,
//! `process_body`, `pactffi_with_body`, `pactffi_with_binary_file`, `pactffi_with_matching_rules` and
//! `pactffi_with_multipart_file_v2`; `src/mock_server/bodies.rs`: `request_multipart`,
//! `response_multipart` and `add_part_to_multipart`). Two things differ, as ADR 0066 decision 7
//! says: a multipart boundary is derived from the part, not drawn at random, and a part's
//! `Content-Type` is the one the call names, not one guessed from the file's extension.
//!
//! A message (staged plan S2.5c) is begun by the call that makes it, `new_async_message`,
//! `new_message` or `new_sync_message_interaction`, as the first step, and built by the calls
//! pact-js's message builders make: `message_expects_to_receive`, `message_given`,
//! `message_with_contents` and `message_with_metadata_v2` (`handles.rs`, the same commit), and
//! `with_body`, `with_binary_file` and `with_matching_rules`, whose message branches are ported too.
//! A call the FFI applies only to an interaction of another kind is refused, but for
//! `message_with_metadata_v2` on a synchronous message, which the FFI ignores and pact-js makes.
//!
//! `using_plugin` and `interaction_contents` (staged plan S5.2f2), and what
//! `create_mock_server_for_transport` does to an interaction (S5.2f3), are [`plugin`]'s.

pub mod form;
pub mod integration;
mod pact_jvm;
pub mod plugin;
pub mod xml;

use super::pact::{self as legacy_pact, PactInteraction, PactPlugin};
use super::plugins::{self as legacy_plugins, Fill};
use super::recorded;
use super::upgrade::{self, Finding, Options};
use crate::component::Parts;
use crate::contract::ValuePart;
use crate::error::Problem;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use either::Either;
use integration::{
  Problems, from_integration_json, from_integration_json_v2, process_array, process_json, process_object,
};
use pact_models::PactSpecification;
use pact_models::bodies::OptionalBody;
use pact_models::content_types::{ContentType, TEXT, detect_content_type_from_string};
use pact_models::generators::{Generators, generators_from_json};
use pact_models::headers::parse_header;
use pact_models::http_parts::HttpPart;
use pact_models::matchingrules::{MatchingRule, MatchingRules, RuleLogic, matchers_from_json};
use pact_models::pact::Pact as _;
use pact_models::path_exp::DocPath;
use pact_models::provider_states::ProviderState;
use pact_models::v4::async_message::AsynchronousMessage;
use pact_models::v4::http_parts::{HttpRequest, HttpResponse};
use pact_models::v4::interaction::V4Interaction;
use pact_models::v4::message_parts::MessageContents;
use pact_models::v4::pact::V4Pact;
use pact_models::v4::sync_message::SynchronousMessage;
use pact_models::v4::synch_http::SynchronousHttp;
pub use plugin::Plugins;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

const CONTENT_TYPE: &str = "Content-Type";
/// The metadata member a message's body type is in.
const MESSAGE_CONTENT_TYPE: &str = "contentType";

/// What `add-pact-interaction` hands on: the converted interaction as an interaction specification,
/// the example a mock serves for it, and what the conversion lost or decided, its pointers into the
/// built interaction.
pub struct Built {
  pub spec: Value,
  /// Part -> slot -> value: the interaction's own example, as `upgrade` records it for the base
  /// variant, which a mock serves as today's mock server does. A shape cannot always give it back:
  /// an `eachKey` rule converts to an `each-entry` whose values are open and whose least size is 0,
  /// from which no entry is generated.
  pub example: BTreeMap<String, ValuePart>,
  /// Part -> each body's octets as the steps wrote them, which a mock serves where no generator
  /// fills the body, as today's mocks serve a body as it was written (ADR 0066 decision 4).
  pub written: BTreeMap<String, Vec<u8>>,
  /// The pact plugins it needs, each with its pact configuration, which `spec` holds whole: what its
  /// contract names and stores (ADR 0115).
  pub plugins: Vec<PactPlugin>,
  /// How a plugin fills the body it owns each time it is served, when it does (ADR 0116 decision 4).
  pub fill: Option<Fill>,
  /// For a message over a plugin's transport, which is recorded as an exchange: the message itself, as
  /// its parts, which its test is given to read (ADR 0117 decision 7).
  pub given: Option<Parts>,
  pub findings: Vec<Finding>,
}

/// Build the interaction `pact`'s steps describe and convert it. Every problem with a step is
/// reported, each pointing at it under `/pact/steps`.
pub fn interaction(pact: &Value, plugins: &Plugins<'_>) -> Result<Built, Vec<Problem>> {
  let (built, used) = build(pact, plugins)?;
  convert(built, &used, plugins)
}

/// The v4 interaction the steps build: HTTP, unless the first step begins a message.
enum Building {
  Http(Box<SynchronousHttp>),
  Asynchronous(AsynchronousMessage),
  Synchronous(SynchronousMessage),
}

/// A body's octets, when it has any.
fn octets_of(body: &OptionalBody) -> Option<Vec<u8>> {
  match body {
    OptionalBody::Present(bytes, _, _) => Some(bytes.to_vec()),
    _ => None,
  }
}

impl Building {
  /// Each body's octets as the steps wrote them, by the contract part it becomes (ADR 0067): an HTTP
  /// interaction's `request` and `response`, a message's `message`, and a synchronous message's
  /// `request` and its first response's `message`.
  fn written(&self) -> BTreeMap<String, Vec<u8>> {
    let bodies = match self {
      Building::Http(http) => vec![
        ("request", octets_of(&http.request.body)),
        ("response", octets_of(&http.response.body)),
      ],
      Building::Asynchronous(message) => vec![("message", octets_of(&message.contents.contents))],
      Building::Synchronous(message) => vec![
        ("request", octets_of(&message.request.contents)),
        (
          "message",
          message.response.first().and_then(|r| octets_of(&r.contents)),
        ),
      ],
    };
    bodies
      .into_iter()
      .filter_map(|(part, octets)| octets.map(|octets| (part.to_string(), octets)))
      .collect()
  }

  fn to_json(&self) -> Value {
    match self {
      Building::Http(http) => http.to_json(),
      Building::Asynchronous(message) => message.to_json(),
      Building::Synchronous(message) => message.to_json(),
    }
  }

  fn kind(&self) -> &'static str {
    match self {
      Building::Http(_) => "an HTTP interaction",
      Building::Asynchronous(_) => "an asynchronous message",
      Building::Synchronous(_) => "a synchronous message",
    }
  }

  /// Each plugin's configuration for it.
  fn plugin_config(&mut self) -> &mut HashMap<String, HashMap<String, Value>> {
    match self {
      Building::Http(http) => &mut http.plugin_config,
      Building::Asynchronous(message) => &mut message.plugin_config,
      Building::Synchronous(message) => &mut message.plugin_config,
    }
  }

  /// The transport it names, which a step has checked is a plugin's.
  fn transport(&mut self) -> &mut Option<String> {
    match self {
      Building::Http(http) => &mut http.transport,
      Building::Asynchronous(message) => &mut message.transport,
      Building::Synchronous(message) => &mut message.transport,
    }
  }

  /// A message's parts as ADR 0067 has them, its bodies as they were written. An HTTP interaction has
  /// none.
  fn message_parts(&self) -> Option<Parts> {
    let part =
      |name: &str, contents: &MessageContents| (name.to_string(), legacy_pact::message_parts(contents));
    match self {
      Building::Http(_) => None,
      Building::Asynchronous(message) => Some(Parts::from([part("message", &message.contents)])),
      Building::Synchronous(message) => {
        let mut parts = Parts::from([part("request", &message.request)]);
        parts.extend(message.response.first().map(|response| part("message", response)));
        Some(parts)
      }
    }
  }

  fn set_description(&mut self, description: String) {
    match self {
      Building::Http(http) => http.description = description,
      Building::Asynchronous(message) => message.description = description,
      Building::Synchronous(message) => message.description = description,
    }
  }

  fn provider_states(&mut self) -> &mut Vec<ProviderState> {
    match self {
      Building::Http(http) => &mut http.provider_states,
      Building::Asynchronous(message) => &mut message.provider_states,
      Building::Synchronous(message) => &mut message.provider_states,
    }
  }
}

/// The v4 interaction `pact`'s steps build, as `pact_ffi` would have built it, and a pact that names the
/// plugins they use, with each one's pact configuration.
fn build(pact: &Value, plugins: &Plugins<'_>) -> Result<(Building, V4Pact), Vec<Problem>> {
  let Some(form) = pact.as_object() else {
    return Err(vec![problem(
      "/pact",
      "'pact' is not an object of 'specification' and 'steps'",
    )]);
  };
  let specification = match form.get("specification") {
    None => PactSpecification::V4,
    Some(Value::String(version)) => match version.as_str() {
      "V2" => PactSpecification::V2,
      "V3" => PactSpecification::V3,
      "V4" => PactSpecification::V4,
      _ => {
        return Err(vec![problem(
          "/pact/specification",
          &format!("'{version}' is not V2, V3 or V4"),
        )]);
      }
    },
    Some(other) => {
      return Err(vec![problem(
        "/pact/specification",
        &format!("{other} is not V2, V3 or V4"),
      )]);
    }
  };
  let Some(Value::Array(steps)) = form.get("steps") else {
    return Err(vec![problem("/pact/steps", "'steps' is missing or not a list")]);
  };

  let mut built = Building::Http(Box::default());
  let mut used = V4Pact::default();
  let mut problems = Vec::new();
  for (index, step) in steps.iter().enumerate() {
    let at = format!("/pact/steps/{index}");
    let mut found = Problems::new();
    match Step::read(step, &at) {
      // The call that makes an interaction is the one that decides its kind, so it comes first.
      Ok(Step::Begin(kind, description)) if index == 0 => built = kind.begin(description),
      Ok(Step::Begin(..)) => problems.push(problem(
        &format!("{at}/call"),
        "a call that begins an interaction is the first step, and only the first",
      )),
      Ok(Step::UsingPlugin(name)) => found.extend(plugin::using(&mut used, &name, plugins).err()),
      Ok(Step::InteractionContents(asked)) => {
        found.extend(plugin::contents(&mut built, &mut used, plugins, &asked).err())
      }
      Ok(Step::CreateMockServerForTransport(transport)) => {
        found.extend(plugin::transport(&mut built, &used, plugins, &transport).err())
      }
      Ok(step) => step.apply(&mut built, specification, &mut found),
      Err(problem) => problems.push(problem),
    }
    problems.extend(found.into_iter().map(|message| problem(&at, &message)));
  }
  if !problems.is_empty() {
    return Err(problems);
  }
  Ok((built, used))
}

/// Upgrade the built interaction as a one-interaction v4 pact (ADR 0066 decision 3).
fn convert(mut built: Building, used: &V4Pact, plugins: &Plugins<'_>) -> Result<Built, Vec<Problem>> {
  let written = built.written();
  let given = built
    .transport()
    .is_some()
    .then(|| built.message_parts())
    .flatten();
  let mut document = json!({
    "consumer": { "name": plugins.consumer },
    "provider": { "name": plugins.provider },
    "interactions": [ built.to_json() ],
    "metadata": { "pactSpecification": { "version": "4.0" } }
  });
  let named = used.plugin_data();
  if !named.is_empty() {
    document["metadata"]["plugins"] = named
      .iter()
      .map(|data| json!({ "name": data.name, "version": data.version, "configuration": data.configuration }))
      .collect();
  }
  let unreadable = |err| match err {
    crate::contract::ContractError::Invalid { problems } => problems,
    other => vec![problem("/pact", &other.to_string())],
  };
  let source = "the interaction its steps built";
  let options = Options {
    bridges: plugins.bridges.clone(),
    ..Options::default()
  };
  let mut upgraded = upgrade::pact_with(source, &document, &options).map_err(unreadable)?;
  let fill = served_fill(source, &document, plugins).map_err(unreadable)?;
  let fill = fill.map_err(|refused| vec![problem("/pact", &refused)])?;
  if fill.is_some() {
    // The session has the plugin apply these, and a contract has no use for them (ADR 0116 decision 4).
    upgraded.findings.retain(|finding| {
      !(finding.code == "generator-dropped"
        && finding.path.contains("/generators/body")
        && !finding.path.contains("/request/"))
    });
  }
  // A session runs the interaction, so its plugins' configuration is whole, as a verifier reads one, and
  // is stored by its digest as the contract is written.
  let configurations = upgraded
    .contract
    .plugin_configurations
    .clone()
    .unwrap_or_default();
  recorded::restore(&mut upgraded.contract)?;
  let Some(interaction) = upgraded.contract.interactions.first() else {
    // Only a pact plugin's interaction its bridges cannot verify is not converted.
    let said = upgraded
      .findings
      .iter()
      .map(|f| f.message.clone())
      .collect::<Vec<_>>()
      .join("; ");
    return Err(vec![problem(
      "/pact",
      &format!("the steps built an interaction with no contract form: {said}"),
    )]);
  };
  let findings = upgraded
    .findings
    .into_iter()
    .map(|mut finding| {
      // Pointers into the built interaction and its specification, not into a one-interaction pact
      // and contract nobody wrote.
      finding.path = finding
        .path
        .strip_prefix("/interactions/0")
        .unwrap_or(&finding.path)
        .to_string();
      finding.target = finding.target.map(|target| {
        target
          .strip_prefix("/interactions/0")
          .unwrap_or(&target)
          .to_string()
      });
      finding
    })
    .collect();
  let example = interaction
    .selection
    .variants
    .first()
    .map(|base| base.parts.clone())
    .unwrap_or_default();
  let plugins = interaction
    .plugins
    .iter()
    .flatten()
    .map(|plugin| PactPlugin {
      name: plugin.name.clone(),
      version: plugin.version.clone(),
      configuration: plugin
        .configuration
        .as_ref()
        .and_then(|digest| configurations.get(digest).cloned())
        .unwrap_or_else(|| json!({})),
    })
    .collect();
  Ok(Built {
    spec: interaction.spec_document(),
    example,
    written,
    plugins,
    fill,
    given,
    findings,
  })
}

/// How the one interaction in `document` has the body it serves filled by a plugin, or why it cannot be
/// served ([`legacy_plugins::fill`]).
#[allow(clippy::type_complexity)]
fn served_fill(
  source: &str,
  document: &Value,
  plugins: &Plugins<'_>,
) -> Result<Result<Option<Fill>, String>, crate::contract::ContractError> {
  let pact = legacy_pact::read(source, document)?;
  let interactions = legacy_pact::interactions(pact.as_ref());
  let settled = interactions
    .first()
    .map(|interaction| legacy_plugins::settle(interaction, plugins.bridges));
  Ok(match settled {
    Some(PactInteraction::NeedsPlugins(needs)) => {
      legacy_plugins::fill(&needs, plugins.bridges, &legacy_pact::pact_plugins(pact.as_ref()))
    }
    _ => Ok(None),
  })
}

fn problem(pointer: &str, message: &str) -> Problem {
  Problem {
    pointer: pointer.to_string(),
    message: message.to_string(),
  }
}

/// The part of an HTTP interaction a step names.
#[derive(Clone, Copy)]
enum Part {
  Request,
  Response,
}

/// The kind of message a call begins.
#[derive(Clone, Copy)]
enum MessageKind {
  Asynchronous,
  Synchronous,
}

impl MessageKind {
  fn begin(self, description: String) -> Building {
    match self {
      MessageKind::Asynchronous => Building::Asynchronous(AsynchronousMessage {
        description,
        ..AsynchronousMessage::default()
      }),
      MessageKind::Synchronous => Building::Synchronous(SynchronousMessage {
        description,
        ..SynchronousMessage::default()
      }),
    }
  }
}

/// A message's contents as `pactffi_message_with_contents` takes them: text, or octets.
enum Contents {
  Text(String),
  Octets(Vec<u8>),
}

/// One FFI call, its arguments read.
enum Step {
  /// `new_async_message`, `new_message` or `new_sync_message_interaction`.
  Begin(MessageKind, String),
  /// `upon_receiving` or `message_expects_to_receive`.
  Description(String),
  /// `given`, `message_given` or `given_with_params`.
  Given(String, Option<Value>),
  WithRequest {
    method: String,
    path: String,
  },
  WithQueryParameter {
    name: String,
    index: usize,
    value: String,
  },
  WithHeader {
    part: Part,
    name: String,
    index: usize,
    value: String,
  },
  ResponseStatus(String),
  WithBody {
    part: Part,
    content_type: Option<String>,
    body: String,
  },
  WithBinaryFile {
    part: Part,
    content_type: String,
    body: Vec<u8>,
  },
  WithMatchingRules {
    part: Part,
    rules: Map<String, Value>,
  },
  /// `pactffi_with_binary_body`: octets as they stand, with no rule (ADR 0070). `header` is
  /// whether an HTTP part with no `Content-Type` is given one, as the FFI gives it.
  WithBinaryBody {
    part: Part,
    content_type: Option<String>,
    body: Vec<u8>,
    header: bool,
  },
  /// `pactffi_with_generators` (ADR 0070).
  WithGenerators {
    part: Part,
    generators: Map<String, Value>,
  },
  WithMultipartFile(Box<MultipartFile>),
  MessageWithContents {
    content_type: Option<String>,
    contents: Contents,
  },
  MessageWithMetadata {
    name: String,
    value: String,
  },
  /// `pactffi_using_plugin` ([`plugin::using`]). Its version is the session's to load.
  UsingPlugin(String),
  /// `pactffi_interaction_contents` ([`plugin::contents`]).
  InteractionContents(Box<plugin::Asked>),
  /// `pactffi_create_mock_server_for_transport`, for what it does to the interaction
  /// ([`plugin::transport`]). `start-transport` starts the mock.
  CreateMockServerForTransport(String),
}

struct MultipartFile {
  part: Part,
  content_type: String,
  file: String,
  contents: Vec<u8>,
  part_name: String,
  boundary: Option<String>,
}

/// A step's arguments, read by name, each failure pointing at the argument.
struct Args<'a> {
  step: &'a Map<String, Value>,
  at: &'a str,
}

impl Args<'_> {
  fn value(&self, name: &str) -> Result<&Value, Problem> {
    self
      .step
      .get(name)
      .ok_or_else(|| problem(&format!("{}/{name}", self.at), &format!("'{name}' is missing")))
  }

  fn string(&self, name: &str) -> Result<String, Problem> {
    match self.value(name)? {
      Value::String(text) => Ok(text.clone()),
      other => Err(problem(
        &format!("{}/{name}", self.at),
        &format!("'{name}' is {other}, not a string"),
      )),
    }
  }

  fn optional_string(&self, name: &str) -> Result<Option<String>, Problem> {
    match self.step.get(name) {
      None | Some(Value::Null) => Ok(None),
      Some(_) => self.string(name).map(Some),
    }
  }

  fn optional_bool(&self, name: &str) -> Result<Option<bool>, Problem> {
    match self.step.get(name) {
      None | Some(Value::Null) => Ok(None),
      Some(Value::Bool(value)) => Ok(Some(*value)),
      Some(other) => Err(problem(
        &format!("{}/{name}", self.at),
        &format!("'{name}' is {other}, not true or false"),
      )),
    }
  }

  /// A value the FFI takes as text: a string as given, any other value its JSON text.
  fn text(&self, name: &str) -> Result<String, Problem> {
    Ok(match self.value(name)? {
      Value::String(text) => text.clone(),
      other => other.to_string(),
    })
  }

  fn index(&self) -> Result<usize, Problem> {
    match self.step.get("index") {
      None => Ok(0),
      Some(value) => value.as_u64().map(|index| index as usize).ok_or_else(|| {
        problem(
          &format!("{}/index", self.at),
          &format!("'index' is {value}, not a whole number"),
        )
      }),
    }
  }

  fn part(&self) -> Result<Part, Problem> {
    match self.string("part")?.as_str() {
      "request" => Ok(Part::Request),
      "response" => Ok(Part::Response),
      other => Err(problem(
        &format!("{}/part", self.at),
        &format!("'{other}' is not 'request' or 'response'"),
      )),
    }
  }

  fn octets(&self, name: &str) -> Result<Vec<u8>, Problem> {
    let text = self.string(name)?;
    BASE64.decode(text.as_bytes()).map_err(|err| {
      problem(
        &format!("{}/{name}", self.at),
        &format!("'{name}' is not base64: {err}"),
      )
    })
  }
}

impl Step {
  fn read(step: &Value, at: &str) -> Result<Step, Problem> {
    let Some(step) = step.as_object() else {
      return Err(problem(at, "a step is an object naming its 'call'"));
    };
    let args = Args { step, at };
    let call = args.string("call")?;
    Ok(match call.as_str() {
      "new_async_message" | "new_message" => {
        Step::Begin(MessageKind::Asynchronous, args.string("description")?)
      }
      "new_sync_message_interaction" => Step::Begin(MessageKind::Synchronous, args.string("description")?),
      "upon_receiving" | "message_expects_to_receive" => Step::Description(args.string("description")?),
      "given" | "message_given" => Step::Given(args.string("description")?, None),
      "given_with_params" => Step::Given(args.string("description")?, Some(args.value("params")?.clone())),
      "with_request" => Step::WithRequest {
        method: args.string("method")?,
        path: args.text("path")?,
      },
      "with_query_parameter" => Step::WithQueryParameter {
        name: args.string("name")?,
        index: args.index()?,
        value: args.text("value")?,
      },
      "with_header_v2" => Step::WithHeader {
        part: args.part()?,
        name: args.string("name")?,
        index: args.index()?,
        value: args.text("value")?,
      },
      "response_status_v2" => Step::ResponseStatus(args.text("status")?),
      "with_body" => Step::WithBody {
        part: args.part()?,
        content_type: args.optional_string("content_type")?,
        body: args.text("body")?,
      },
      "with_binary_file" => Step::WithBinaryFile {
        part: args.part()?,
        content_type: args.string("content_type")?,
        body: args.octets("body")?,
      },
      "with_matching_rules" => match args.value("rules")? {
        Value::Object(rules) => Step::WithMatchingRules {
          part: args.part()?,
          rules: rules.clone(),
        },
        other => {
          return Err(problem(
            &format!("{at}/rules"),
            &format!("'rules' is {other}, not an object"),
          ));
        }
      },
      "with_binary_body" => Step::WithBinaryBody {
        part: args.part()?,
        content_type: args.optional_string("content_type")?,
        body: args.octets("body")?,
        header: args.optional_bool("content_type_header")?.unwrap_or(true),
      },
      "with_generators" => match args.value("generators")? {
        Value::Object(generators) => Step::WithGenerators {
          part: args.part()?,
          generators: generators.clone(),
        },
        other => {
          return Err(problem(
            &format!("{at}/generators"),
            &format!("'generators' is {other}, not an object"),
          ));
        }
      },
      "with_multipart_file_v2" => Step::WithMultipartFile(Box::new(MultipartFile {
        part: args.part()?,
        content_type: args.string("content_type")?,
        file: args.string("file")?,
        contents: args.octets("contents")?,
        part_name: args
          .optional_string("part_name")?
          .unwrap_or_else(|| "file".to_string()),
        boundary: args.optional_string("boundary")?,
      })),
      "message_with_contents" => Step::MessageWithContents {
        content_type: args.optional_string("content_type")?,
        contents: match (args.step.get("body"), args.step.get("contents")) {
          (Some(_), None) => Contents::Text(args.text("body")?),
          (None, Some(_)) => Contents::Octets(args.octets("contents")?),
          _ => {
            return Err(problem(
              at,
              "'message_with_contents' takes its contents as 'body', text, or as 'contents', base64, and not both",
            ));
          }
        },
      },
      "message_with_metadata_v2" => Step::MessageWithMetadata {
        name: args.string("name")?,
        value: args.text("value")?,
      },
      "using_plugin" => {
        args.optional_string("version")?;
        Step::UsingPlugin(args.string("plugin")?)
      }
      "interaction_contents" => Step::InteractionContents(Box::new(plugin::Asked {
        part: args.part()?,
        content_type: args.string("content_type")?,
        contents: args.text("contents")?,
        library: match args.optional_string("library")?.as_deref() {
          None => plugin::Library::Ffi,
          Some("pact-jvm") => plugin::Library::PactJvm,
          Some(other) => {
            return Err(problem(
              &format!("{at}/library"),
              &format!(
                "'{other}' is not a library whose set-up this engine makes: 'pact-jvm' is the only one"
              ),
            ));
          }
        },
        header: args.optional_bool("content_type_header")?.unwrap_or(true),
      })),
      "create_mock_server_for_transport" => Step::CreateMockServerForTransport(args.string("transport")?),
      other => {
        return Err(problem(
          &format!("{at}/call"),
          &format!("'{other}' is not a call this engine makes (ADR 0066 lists them)"),
        ));
      }
    })
  }

  /// The call's name, as a refusal names it.
  fn call(&self) -> &'static str {
    match self {
      Step::Begin(..) => "a call that begins a message",
      Step::Description(_) => "upon_receiving",
      Step::Given(..) => "given",
      Step::WithRequest { .. } => "with_request",
      Step::WithQueryParameter { .. } => "with_query_parameter",
      Step::WithHeader { .. } => "with_header_v2",
      Step::ResponseStatus(_) => "response_status_v2",
      Step::WithBody { .. } => "with_body",
      Step::WithBinaryFile { .. } => "with_binary_file",
      Step::WithMatchingRules { .. } => "with_matching_rules",
      Step::WithBinaryBody { .. } => "with_binary_body",
      Step::WithGenerators { .. } => "with_generators",
      Step::WithMultipartFile(_) => "with_multipart_file_v2",
      Step::MessageWithContents { .. } => "message_with_contents",
      Step::MessageWithMetadata { .. } => "message_with_metadata_v2",
      Step::UsingPlugin(_) => "using_plugin",
      Step::InteractionContents(_) => "interaction_contents",
      Step::CreateMockServerForTransport(_) => "create_mock_server_for_transport",
    }
  }

  fn apply(self, built: &mut Building, specification: PactSpecification, problems: &mut Problems) {
    match (self, built) {
      (
        Step::Begin(..)
        | Step::UsingPlugin(_)
        | Step::InteractionContents(_)
        | Step::CreateMockServerForTransport(_),
        _,
      ) => {
        unreachable!("a step that begins an interaction or asks a plugin is applied by `build`")
      }
      (Step::Description(description), built) => built.set_description(description),
      (Step::Given(name, None), built) => built.provider_states().push(ProviderState::default(&name)),
      (Step::Given(name, Some(params)), built) => {
        let params = match params {
          Value::Object(map) => map.into_iter().collect(),
          other => HashMap::from([("value".to_string(), other)]),
        };
        built.provider_states().push(ProviderState { name, params });
      }
      (
        Step::WithBody {
          content_type, body, ..
        },
        Building::Asynchronous(message),
      ) => message_body(&mut message.contents, content_type, &body, problems),
      (
        Step::WithBody {
          part,
          content_type,
          body,
        },
        Building::Synchronous(message),
      ) => message_body(synchronous_part(message, part), content_type, &body, problems),
      (
        Step::WithBinaryFile {
          content_type, body, ..
        },
        Building::Asynchronous(message),
      ) => message_binary(&mut message.contents, &content_type, body, specification),
      (
        Step::WithBinaryFile {
          part,
          content_type,
          body,
        },
        Building::Synchronous(message),
      ) => message_binary(
        synchronous_part(message, part),
        &content_type,
        body,
        specification,
      ),
      (Step::WithMatchingRules { rules, .. }, Building::Asynchronous(message)) => match read_rules(rules) {
        Ok(rules) => message.contents.matching_rules.merge(&rules),
        Err(message) => problems.push(message),
      },
      (Step::WithMatchingRules { part, rules }, Building::Synchronous(message)) => match read_rules(rules) {
        Ok(rules) => match part {
          Part::Request => message.request.matching_rules.merge(&rules),
          // Every response the message has so far, as the FFI merges them.
          Part::Response => message
            .response
            .iter_mut()
            .for_each(|response| response.matching_rules.merge(&rules)),
        },
        Err(message) => problems.push(message),
      },
      (
        Step::WithBinaryBody {
          content_type, body, ..
        },
        Building::Asynchronous(message),
      ) => message_binary_body(&mut message.contents, content_type, body),
      (
        Step::WithBinaryBody {
          part,
          content_type,
          body,
          ..
        },
        Building::Synchronous(message),
      ) => message_binary_body(synchronous_part(message, part), content_type, body),
      (Step::WithGenerators { generators, .. }, Building::Asynchronous(message)) => {
        match read_generators(generators) {
          Ok(generators) => message.contents.generators.add_generators(generators),
          Err(message) => problems.push(message),
        }
      }
      (Step::WithGenerators { part, generators }, Building::Synchronous(message)) => {
        match read_generators(generators) {
          Ok(generators) => match part {
            Part::Request => message.request.generators.add_generators(generators),
            Part::Response => message
              .response
              .iter_mut()
              .for_each(|response| response.generators.add_generators(generators.clone())),
          },
          Err(message) => problems.push(message),
        }
      }
      (
        Step::MessageWithContents {
          content_type,
          contents,
        },
        Building::Asynchronous(message),
      ) => message_with_contents(&mut message.contents, content_type, contents, problems),
      (Step::MessageWithMetadata { name, value }, Building::Asynchronous(message)) => {
        message_with_metadata(&mut message.contents, &name, &value, problems)
      }
      // The FFI reaches only an asynchronous message's metadata, and pact-js's synchronous message
      // builder calls it anyway: its pacts have no such metadata.
      (Step::MessageWithMetadata { .. }, Building::Synchronous(_)) => {}
      (step @ (Step::MessageWithContents { .. } | Step::MessageWithMetadata { .. }), built) => {
        problems.push(format!(
          "'{}' builds an asynchronous message, and these steps build {}",
          step.call(),
          built.kind()
        ))
      }
      (step, Building::Http(http)) => step.apply_to_http(http, specification, problems),
      (step, built) => problems.push(format!(
        "'{}' builds an HTTP interaction, and these steps build {}",
        step.call(),
        built.kind()
      )),
    }
  }

  fn apply_to_http(
    self,
    built: &mut SynchronousHttp,
    specification: PactSpecification,
    problems: &mut Problems,
  ) {
    match self {
      Step::WithRequest { method, path } => {
        let request = &mut built.request;
        let path = from_integration_json_v2(
          &mut request.matching_rules,
          &mut request.generators,
          &path,
          DocPath::empty(),
          "path",
          0,
          problems,
        );
        request.method = method;
        request.path = first(path);
      }
      Step::WithQueryParameter { name, index, value } => {
        with_query_parameter(built, &name, index, &value, problems)
      }
      Step::WithHeader {
        part,
        name,
        index,
        value,
      } => match part {
        Part::Request => with_header(&mut built.request, &name, index, &value, problems),
        Part::Response => with_header(&mut built.response, &name, index, &value, problems),
      },
      Step::ResponseStatus(status) => {
        let response = &mut built.response;
        let status = from_integration_json_v2(
          &mut response.matching_rules,
          &mut response.generators,
          &status,
          DocPath::empty(),
          "status",
          0,
          problems,
        );
        response.status = first(status).parse().unwrap_or_default();
      }
      Step::WithBody {
        part,
        content_type,
        body,
      } => {
        // A content type that does not parse falls back to detection, as the FFI's does.
        let content_type = content_type.and_then(|ct| ContentType::parse(ct.as_str()).ok());
        match part {
          Part::Request => with_body(&mut built.request, &body, &content_type, problems),
          Part::Response => with_body(&mut built.response, &body, &content_type, problems),
        }
      }
      Step::WithBinaryFile {
        part,
        content_type,
        body,
      } => {
        let rule = specification >= PactSpecification::V3;
        match part {
          Part::Request => with_binary_file(&mut built.request, &content_type, body, rule),
          Part::Response => with_binary_file(&mut built.response, &content_type, body, rule),
        }
      }
      Step::WithMatchingRules { part, rules } => match read_rules(rules) {
        Ok(rules) => match part {
          Part::Request => built.request.matching_rules_mut().merge(&rules),
          Part::Response => built.response.matching_rules_mut().merge(&rules),
        },
        Err(message) => problems.push(message),
      },
      Step::WithBinaryBody {
        part,
        content_type,
        body,
        header,
      } => match part {
        Part::Request => with_binary_body(&mut built.request, content_type, body, header),
        Part::Response => with_binary_body(&mut built.response, content_type, body, header),
      },
      Step::WithGenerators { part, generators } => match read_generators(generators) {
        Ok(generators) => match part {
          Part::Request => built.request.generators.add_generators(generators),
          Part::Response => built.response.generators.add_generators(generators),
        },
        Err(message) => problems.push(message),
      },
      Step::WithMultipartFile(file) => match file.part {
        Part::Request => with_multipart_file(&mut built.request, &file),
        Part::Response => with_multipart_file(&mut built.response, &file),
      },
      Step::Begin(..)
      | Step::UsingPlugin(_)
      | Step::InteractionContents(_)
      | Step::CreateMockServerForTransport(_)
      | Step::Description(_)
      | Step::Given(..)
      | Step::MessageWithContents { .. }
      | Step::MessageWithMetadata { .. } => {
        unreachable!("applied to any interaction, or refused, by `apply`")
      }
    }
  }
}

/// `pactffi_with_matching_rules`' rules, wrapped in `matchingRules` when not already, as
/// `matchers_from_json` reads them.
fn read_rules(rules: Map<String, Value>) -> Result<MatchingRules, String> {
  let rules = if rules.contains_key("matchingRules") {
    Value::Object(rules)
  } else {
    json!({ "matchingRules": rules })
  };
  matchers_from_json(&rules, &None).map_err(|err| format!("the matching rules cannot be read: {err}"))
}

/// `pactffi_with_generators`' generators, wrapped in `generators` when not already, as
/// `generators_from_json` reads them.
fn read_generators(generators: Map<String, Value>) -> Result<Generators, String> {
  let generators = if generators.contains_key("generators") {
    Value::Object(generators)
  } else {
    json!({ "generators": generators })
  };
  generators_from_json(&generators).map_err(|err| format!("the generators cannot be read: {err}"))
}

/// The octets `pactffi_with_binary_body` sets, typed by `content_type` (`application/octet-stream`
/// when none is named), and that type.
fn binary_body(content_type: Option<String>, body: Vec<u8>) -> (OptionalBody, String) {
  let content_type = content_type.unwrap_or_else(|| "application/octet-stream".to_string());
  let body = if body.is_empty() {
    OptionalBody::Empty
  } else {
    OptionalBody::Present(body.into(), ContentType::parse(content_type.as_str()).ok(), None)
  };
  (body, content_type)
}

/// `pactffi_with_binary_body` for an HTTP part: the octets as they stand, and a `Content-Type`
/// header unless the part has one or `header` is false, as pact-jvm's DSL gives a body its type
/// without one. No rule is added.
fn with_binary_body<P: Fields>(http: &mut P, content_type: Option<String>, body: Vec<u8>, header: bool) {
  let (body, content_type) = binary_body(content_type, body);
  *http.body_mut() = body;
  if header && !http.has_header(CONTENT_TYPE) {
    http
      .headers_mut()
      .insert(CONTENT_TYPE.to_string(), vec![content_type]);
  }
}

/// `pactffi_with_binary_body` for a message's contents: the octets as they stand, and their type
/// in the metadata.
fn message_binary_body(contents: &mut MessageContents, content_type: Option<String>, body: Vec<u8>) {
  let (body, content_type) = binary_body(content_type, body);
  contents.contents = body;
  contents
    .metadata
    .insert(MESSAGE_CONTENT_TYPE.to_string(), json!(content_type));
}

/// A synchronous message's part a body goes to: its request, or one more response, as the FFI adds
/// one for each body a response is given.
fn synchronous_part(message: &mut SynchronousMessage, part: Part) -> &mut MessageContents {
  match part {
    Part::Request => &mut message.request,
    Part::Response => {
      message.response.push(MessageContents::default());
      message.response.last_mut().expect("one was pushed")
    }
  }
}

/// `pactffi_with_body` for a message: the body processed by its content type, and its type in the
/// metadata unless the metadata names one.
fn message_body(
  contents: &mut MessageContents,
  content_type: Option<String>,
  body: &str,
  problems: &mut Problems,
) {
  let content_type = content_type.and_then(|ct| ContentType::parse(ct.as_str()).ok());
  contents.contents = process_body(
    body,
    &content_type,
    &None,
    &mut contents.matching_rules,
    &mut contents.generators,
    problems,
  );
  if let Some(content_type) = contents.content_type() {
    contents
      .metadata
      .entry(MESSAGE_CONTENT_TYPE.to_string())
      .or_insert(json!(content_type.to_string()));
  }
}

/// `pactffi_with_binary_file` for a message: the octets as its contents, their type in the metadata,
/// and from v3 a rule that the contents are of that type.
fn message_binary(
  contents: &mut MessageContents,
  content_type: &str,
  body: Vec<u8>,
  specification: PactSpecification,
) {
  contents.contents = if body.is_empty() {
    OptionalBody::Empty
  } else {
    OptionalBody::Present(body.into(), None, None)
  };
  if specification >= PactSpecification::V3 {
    content_type_rule(&mut contents.matching_rules, content_type);
  }
  contents
    .metadata
    .insert(MESSAGE_CONTENT_TYPE.to_string(), json!(content_type));
}

/// `pactffi_message_with_contents`: an asynchronous message's contents, processed by their content
/// type (`text/plain` when none is named): an XML builder document for XML, integration JSON for
/// text and JSON, and the octets as given for any other type, or for one that does not parse.
fn message_with_contents(
  contents: &mut MessageContents,
  content_type: Option<String>,
  given: Contents,
  problems: &mut Problems,
) {
  let content_type = ContentType::parse(content_type.as_deref().unwrap_or("text/plain")).ok();
  let octets = |given: Contents| match given {
    Contents::Text(text) => text.into_bytes(),
    Contents::Octets(octets) => octets,
  };
  contents.contents = match content_type {
    Some(content_type) => {
      let text = |given: Contents| match given {
        Contents::Text(text) => text,
        Contents::Octets(octets) => String::from_utf8_lossy(&octets).into_owned(),
      };
      let category = contents.matching_rules.add_category("body");
      let bytes = if content_type.is_xml() {
        match serde_json::from_str::<Value>(&text(given)) {
          Ok(Value::Object(document)) => {
            match xml::generate_xml_body(&document, category, &mut contents.generators) {
              Ok(bytes) => bytes,
              Err(message) => {
                problems.push(message);
                Vec::new()
              }
            }
          }
          _ => {
            problems.push("an XML builder document is a JSON object".to_string());
            Vec::new()
          }
        }
      } else if content_type.is_text() || content_type.is_json() {
        process_json(&text(given), category, &mut contents.generators, problems).into_bytes()
      } else {
        octets(given)
      };
      OptionalBody::Present(bytes.into(), Some(content_type), None)
    }
    None => OptionalBody::Present(octets(given).into(), None, None),
  };
}

/// `pactffi_message_with_metadata_v2`: an asynchronous message's metadata member `name`, its value
/// integration JSON whose matchers become `metadata` rules, or the text as given when it is not JSON.
fn message_with_metadata(contents: &mut MessageContents, name: &str, value: &str, problems: &mut Problems) {
  let Ok(path) = DocPath::new(name) else {
    problems.push(format!(
      "the metadata name '{name}' is not one the FFI can write a rule for"
    ));
    return;
  };
  let rules = contents.matching_rules.add_category("metadata");
  let generators = &mut contents.generators;
  let value = match serde_json::from_str::<Value>(value) {
    Ok(Value::Object(map)) => process_object(&map, rules, generators, path, false, problems),
    Ok(Value::Array(array)) => process_array(&array, rules, generators, path, false, false, problems),
    Ok(json) => json,
    Err(_) => Value::String(value.to_string()),
  };
  contents.metadata.insert(name.to_string(), value);
}

/// The FFI keeps the first of several values where it can hold one.
fn first(value: Either<String, Vec<String>>) -> String {
  match value {
    Either::Left(value) => value,
    Either::Right(values) => values.into_iter().next().unwrap_or_default(),
  }
}

/// `pactffi_with_query_parameter`: the value at `index` of the parameter `name`.
fn with_query_parameter(
  built: &mut SynchronousHttp,
  name: &str,
  index: usize,
  value: &str,
  problems: &mut Problems,
) {
  let request = &mut built.request;
  let mut path = DocPath::root();
  path.push_field(name).push_index(index);
  let value = from_integration_json(
    &mut request.matching_rules,
    &mut request.generators,
    value,
    path,
    "query",
    problems,
  );
  let query = request.query.get_or_insert_with(HashMap::new);
  let values = query.entry(name.to_string()).or_default();
  if index >= values.len() {
    values.resize_with(index + 1, Default::default);
  }
  values[index] = Some(value);
}

/// The two parts of an HTTP interaction, as the FFI reaches into them: their rules and generators
/// together, and the inherent `content_type` and `set_header` the FFI calls.
trait Fields: HttpPart {
  fn rules_and_generators(&mut self) -> (&mut MatchingRules, &mut Generators);
  fn part_content_type(&self) -> Option<ContentType>;
  /// Replaces a header's values, keeping the spelling of a name already set in another case.
  fn replace_header(&mut self, name: &str, values: &[&str]);
}

macro_rules! fields {
  ($part:ty) => {
    impl Fields for $part {
      fn rules_and_generators(&mut self) -> (&mut MatchingRules, &mut Generators) {
        (&mut self.matching_rules, &mut self.generators)
      }

      fn part_content_type(&self) -> Option<ContentType> {
        self.content_type()
      }

      fn replace_header(&mut self, name: &str, values: &[&str]) {
        self.set_header(name, values);
      }
    }
  };
}

fields!(HttpRequest);
fields!(HttpResponse);

/// `pactffi_with_header_v2`: the value at `index` of the header `name`, which a value at index 0 may
/// split into several (a header the FFI parses as a list).
fn with_header<P: Fields>(http: &mut P, name: &str, index: usize, value: &str, problems: &mut Problems) {
  let mut path = DocPath::root();
  path.push_field(name);
  if index > 0 {
    path.push_index(index);
  }
  let (rules, generators) = http.rules_and_generators();
  let value = from_integration_json_v2(rules, generators, value, path, "header", index, problems);
  let values = match value {
    Either::Right(values) => {
      // Several values as a JSON list replace the header's values.
      let values: Vec<&str> = values.iter().map(String::as_str).collect();
      http.replace_header(name, &values);
      return;
    }
    Either::Left(value) => value,
  };
  let headers = http.headers_mut();
  // An existing key may be spelled in another case.
  let lookup = name.to_lowercase();
  let key = headers.keys().find(|key| key.to_lowercase() == lookup).cloned();
  if index > 0 {
    let existing = headers
      .entry(key.unwrap_or_else(|| name.to_string()))
      .or_default();
    if index >= existing.len() {
      existing.resize_with(index + 1, Default::default);
    }
    existing[index] = values;
    return;
  }
  match key {
    Some(key) => {
      let parsed = parse_header(key.as_str(), values.as_str());
      let existing = headers.get_mut(&key).expect("the key was found above");
      if existing.is_empty() {
        existing.extend_from_slice(parsed.as_slice());
      } else if parsed.is_empty() {
        existing[0] = String::default();
      } else if parsed.len() == 1 {
        existing[0] = values;
      } else {
        existing.clear();
        existing.extend_from_slice(parsed.as_slice());
      }
    }
    None => {
      headers.insert(name.to_string(), parse_header(name, values.as_str()));
    }
  }
}

/// `pactffi_with_body` for an HTTP part: the body processed by its content type, and a
/// `Content-Type` header for it unless one is set.
fn with_body<P: Fields>(
  http: &mut P,
  body: &str,
  content_type: &Option<ContentType>,
  problems: &mut Problems,
) {
  let hint = http.part_content_type();
  let (rules, generators) = http.rules_and_generators();
  let processed = process_body(body, content_type, &hint, rules, generators, problems);
  *http.body_mut() = processed;
  if let Some(content_type) = http.part_content_type() {
    http
      .headers_mut()
      .entry(CONTENT_TYPE.to_string())
      .or_insert_with(|| vec![content_type.to_string()]);
  }
}

/// The FFI's `process_body`: a body's text, processed by its content type (the call's, else the
/// part's, else detected from the text, else `text/plain`).
fn process_body(
  body: &str,
  content_type: &Option<ContentType>,
  hint: &Option<ContentType>,
  rules: &mut MatchingRules,
  generators: &mut Generators,
  problems: &mut Problems,
) -> OptionalBody {
  if body.is_empty() {
    return OptionalBody::Empty;
  }
  let detected = detect_content_type_from_string(body);
  let content_type = content_type
    .clone()
    .or_else(|| hint.clone())
    .or_else(|| detected.clone())
    .unwrap_or_else(|| TEXT.clone());
  let described_as_json = detected.as_ref().is_some_and(ContentType::is_json);
  let bytes = if content_type.is_json() {
    process_json(body, rules.add_category("body"), generators, problems).into_bytes()
  } else if content_type.is_xml() && described_as_json {
    match serde_json::from_str::<Value>(body) {
      Ok(Value::Object(document)) => {
        match xml::generate_xml_body(&document, rules.add_category("body"), generators) {
          Ok(bytes) => bytes,
          Err(message) => {
            problems.push(message);
            Vec::new()
          }
        }
      }
      _ => {
        problems.push("an XML builder document is a JSON object".to_string());
        Vec::new()
      }
    }
  } else if content_type.is_form_urlencoded() && described_as_json {
    form::process_form_urlencoded_json(body, rules.add_category("body"), generators, problems).into_bytes()
  } else {
    body.as_bytes().to_vec()
  };
  OptionalBody::Present(bytes.into(), Some(content_type), None)
}

/// `pactffi_with_binary_file` for an HTTP part: the octets as the body, a `Content-Type` header
/// unless one is set, and from v3 a rule that the body is of that type.
fn with_binary_file<P: Fields>(http: &mut P, content_type: &str, body: Vec<u8>, rule: bool) {
  *http.body_mut() = if body.is_empty() {
    OptionalBody::Empty
  } else {
    OptionalBody::Present(body.into(), None, None)
  };
  if !http.has_header(CONTENT_TYPE) {
    http
      .headers_mut()
      .insert(CONTENT_TYPE.to_string(), vec![content_type.to_string()]);
  }
  if rule {
    content_type_rule(http.matching_rules_mut(), content_type);
  }
}

/// The FFI's `add_content_type_matching_rule_to_body`: the body is of `content_type`.
fn content_type_rule(rules: &mut MatchingRules, content_type: &str) {
  rules.add_category("body").add_rule(
    DocPath::root(),
    MatchingRule::ContentType(content_type.into()),
    RuleLogic::And,
  );
}

static MULTIPART_MARKER: LazyLock<Regex> =
  LazyLock::new(|| Regex::new("\\-\\-([a-zA-Z0-9'\\(\\)+_,-.\\/:=? ]*)\r\n").expect("a valid pattern"));

/// `pactffi_with_multipart_file_v2` for an HTTP part: the file as a part of a `multipart/form-data`
/// body, appended to one the part already has, with a rule that the part is of the type named.
fn with_multipart_file<P: Fields>(http: &mut P, file: &MultipartFile) {
  let boundary = file.boundary.clone().unwrap_or_else(|| derived_boundary(file));
  let name = std::path::Path::new(&file.file)
    .file_name()
    .map(|name| name.to_string_lossy().into_owned())
    .unwrap_or_else(|| file.file.clone());
  let mut part = format!(
    "Content-Disposition: form-data; name=\"{}\"; filename=\"{name}\"\r\nContent-Type: {}\r\n\r\n",
    file.part_name, file.content_type
  )
  .into_bytes();
  part.extend_from_slice(&file.contents);
  part.extend_from_slice(b"\r\n");

  let existing = match http.body() {
    OptionalBody::Present(bytes, ..) => MULTIPART_MARKER
      .captures(&String::from_utf8_lossy(bytes))
      .and_then(|captures| {
        captures
          .get(1)
          .map(|marker| (bytes.clone(), marker.as_str().to_string()))
      }),
    _ => None,
  };
  if let Some((bytes, marker)) = existing {
    // A body with a multipart marker already: the part is added before its end marker, under its
    // boundary, and its header and rules are left as the first file set them.
    let end = format!("--{marker}--\r\n");
    let mut body = bytes.strip_suffix(end.as_bytes()).unwrap_or(&bytes).to_vec();
    body.extend(format!("--{marker}\r\n").into_bytes());
    body.extend(part);
    body.extend(end.into_bytes());
    let content_type = http.body().content_type();
    *http.body_mut() = OptionalBody::Present(body.into(), content_type, None);
  } else {
    let mut body = format!("--{boundary}\r\n").into_bytes();
    body.extend(part);
    body.extend(format!("--{boundary}--\r\n").into_bytes());
    let header = format!("multipart/form-data; boundary={boundary}");
    http.replace_header(CONTENT_TYPE, &[header.as_str()]);
    *http.body_mut() = OptionalBody::Present(body.into(), Some("multipart/form-data".into()), None);
    http.matching_rules_mut().add_category("header").add_rule(
      DocPath::new_unwrap("Content-Type"),
      MatchingRule::Regex(r"multipart/form-data;(\s*charset=[^;]*;)?\s*boundary=.*".into()),
      RuleLogic::And,
    );
  }
  let mut path = DocPath::root();
  path.push_field(file.part_name.as_str());
  http.matching_rules_mut().add_category("body").add_rule(
    path,
    MatchingRule::ContentType(file.content_type.as_str().into()),
    RuleLogic::And,
  );
}

/// A boundary that is the same for the same part on every run (ADR 0066 decision 7): FNV-1a over
/// the part's name, the file's name and its octets, as 16 hex digits.
fn derived_boundary(file: &MultipartFile) -> String {
  let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
  for byte in file
    .part_name
    .bytes()
    .chain([0])
    .chain(file.file.bytes())
    .chain([0])
    .chain(file.contents.iter().copied())
  {
    hash ^= u64::from(byte);
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
  }
  format!("{hash:016x}")
}

#[cfg(test)]
mod tests;
