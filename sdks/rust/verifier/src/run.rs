//! One verification, as the Rust SDK's `Verifier` runs it (ADR 0132): pact_verifier's arguments written
//! as a `verification/verify` source, target and options, its executors as loopback hooks, and the
//! run's events read back into pact_verifier's result types. Nothing here decides a verdict: a result's
//! status and the run's are the engine's.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail};
use pact_janus::__facade;
use pact_models::bodies::OptionalBody;
use pact_models::http_utils::HttpAuth;
use pact_models::provider_states::ProviderState;
use pact_models::v4::http_parts::HttpRequest;
use serde_json::{Map, Value, json};

use crate::callback_executors::{ProviderStateExecutor, RequestFilterExecutor};
use crate::verification_result::{
  Mismatch, VerificationExecutionResult, VerificationInteractionResult, VerificationMismatchResult,
};
use crate::{
  FilterById, FilterInfo, MismatchResult, PactSource, ProviderInfo, PublishOptions, VerificationOptions,
};

/// The request slots a request filter may change: those an `HttpRequest` has, but its body.
const FILTERED: [&str; 4] = ["method", "path", "query", "headers"];

/// The `source` member for pacts held as text.
pub(crate) fn inline(texts: Vec<String>) -> Value {
  json!({ "kind": "inline", "contracts": texts })
}

/// The one `source` member `sources` make: files, directories and JSON read as inline documents, pacts by
/// URL as a `urls` source, or one broker's. Mixing them is refused, as the other facades refuse it: a
/// run reads one kind of source.
pub(crate) fn source<F: RequestFilterExecutor>(
  sources: &[PactSource],
  options: &VerificationOptions<F>,
) -> anyhow::Result<Value> {
  let (mut texts, mut urls, mut brokers) = (Vec::new(), Vec::new(), Vec::new());
  for source in sources {
    match source {
      PactSource::File(path) => texts.push(read(path)?),
      PactSource::Dir(dir) => {
        let mut paths: Vec<_> = std::fs::read_dir(dir)
          .map_err(|e| anyhow!("could not read the directory {dir}: {e}"))?
          .filter_map(|entry| Some(entry.ok()?.path()))
          .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "json"))
          .collect();
        paths.sort();
        for path in paths {
          texts.push(read(&path.to_string_lossy())?);
        }
      }
      PactSource::String(json) => texts.push(json.clone()),
      PactSource::URL(url, auth) => urls.push((url.clone(), auth.clone())),
      PactSource::WebhookCallbackUrl { pact_url, auth, .. } => urls.push((pact_url.clone(), auth.clone())),
      PactSource::BrokerUrl(provider, url, auth, _) => {
        brokers.push(broker(url, auth, options, json!({ "provider": provider })))
      }
      PactSource::BrokerWithDynamicConfiguration {
        provider_name,
        broker_url,
        enable_pending,
        include_wip_pacts_since,
        provider_tags,
        provider_branch,
        selectors,
        auth,
        ..
      } => {
        let mut source = json!({
          "provider": provider_name,
          "consumer-version-selectors": selectors.iter().map(|s| s.as_json()).collect::<Vec<_>>(),
          "include-pending": enable_pending,
        });
        if let Some(since) = include_wip_pacts_since {
          source["include-wip-since"] = json!(since);
        }
        if !provider_tags.is_empty() {
          source["provider-tags"] = json!(provider_tags);
        }
        if let Some(branch) = provider_branch {
          source["provider-branch"] = json!(branch);
        }
        brokers.push(broker(broker_url, auth, options, source));
      }
      PactSource::Unknown => bail!("PactSource::Unknown names no pacts to verify"),
    }
  }
  let kinds = [!texts.is_empty(), !urls.is_empty(), !brokers.is_empty()];
  if kinds.iter().filter(|k| **k).count() > 1 || brokers.len() > 1 {
    bail!(
      "pact files, pacts by URL and a Pact Broker's pacts are verified in separate runs: Janus verifies one kind of source per run"
    );
  }
  if let Some(broker) = brokers.pop() {
    return Ok(broker);
  }
  if let Some((_, auth)) = urls.first() {
    if urls
      .iter()
      .any(|(_, other)| credentials(other) != credentials(auth))
    {
      bail!(
        "pacts by URL are fetched with one set of credentials: verify those with others in a run of their own"
      );
    }
    let mut source = json!({
      "kind": "urls",
      "urls": urls.iter().map(|(url, _)| url).collect::<Vec<_>>(),
      "client": { "retries": options.broker_request_retries },
    });
    if let Some(auth) = credentials(auth) {
      source["auth"] = auth;
    }
    return Ok(source);
  }
  Ok(inline(texts))
}

fn read(path: &str) -> anyhow::Result<String> {
  std::fs::read_to_string(path).map_err(|e| anyhow!("could not read the pact file {path}: {e}"))
}

/// A `broker` source: `members` and the broker descriptor, its credentials and its retries.
fn broker<F: RequestFilterExecutor>(
  url: &str,
  auth: &Option<HttpAuth>,
  options: &VerificationOptions<F>,
  members: Value,
) -> Value {
  let mut descriptor = json!({ "url": url, "client": { "retries": options.broker_request_retries } });
  if let Some(auth) = credentials(auth) {
    descriptor["auth"] = auth;
  }
  let mut source = json!({ "kind": "broker", "broker": descriptor });
  if let (Value::Object(source), Value::Object(members)) = (&mut source, members) {
    source.extend(members);
  }
  if !options.no_pacts_is_error {
    source["require-pacts"] = json!(false);
  }
  source
}

/// A broker's credentials, as engine-protocol spec §8.3 spells them.
fn credentials(auth: &Option<HttpAuth>) -> Option<Value> {
  match auth.as_ref()? {
    HttpAuth::User(username, password) => {
      Some(json!({ "kind": "basic", "username": username, "password": password.clone().unwrap_or_default() }))
    }
    HttpAuth::Token(token) => Some(json!({ "kind": "bearer", "token": token })),
    HttpAuth::None => None,
  }
}

/// What a verification is given besides its source.
pub(crate) struct Run<'a, F: RequestFilterExecutor> {
  pub(crate) provider: &'a ProviderInfo,
  pub(crate) filter: &'a FilterInfo,
  pub(crate) consumers: &'a [String],
  pub(crate) options: &'a VerificationOptions<F>,
  pub(crate) publish: Option<&'a PublishOptions>,
}

impl<F: RequestFilterExecutor> Run<'_, F> {
  /// Runs the verification: the run's result, whether it passed or failed, or why it could not run.
  pub(crate) async fn verify<S: ProviderStateExecutor>(
    &self,
    source: Value,
    executor: &Arc<S>,
  ) -> anyhow::Result<pact_janus::VerificationResult> {
    if self.options.run_last_failed_only {
      bail!(
        "run_last_failed_only: the engine keeps no record of a previous run; filter the interactions to verify instead"
      );
    }
    let base_url = self.base_url();
    let client = self.client();
    let mut transport = json!({ "client": client });
    if !self.options.custom_headers.is_empty() {
      transport["headers"] = json!(self.options.custom_headers);
    }
    // A pact read from a file has no broker to publish to: pact_verifier publishes a fetched pact's result.
    let publishable = source["kind"] != "inline";
    let mut verifier = __facade::verifier(base_url.clone(), source)
      .transport(transport.clone())
      .options(self.run_options(publishable)?);
    for other in self.provider.transports.iter().filter(|t| !is_http(&t.transport)) {
      let mut options = json!({ "base-url": other.base_url(&self.provider.host) });
      if let Some(headers) = transport.get("headers") {
        options["headers"] = headers.clone();
      }
      verifier = __facade::binding(
        verifier,
        json!({ "transport": other.transport.to_lowercase(), "options": options, "optional": true }),
      );
    }
    verifier = self.states(verifier, executor);
    if let Some(filter) = &self.options.request_filter {
      let filter = filter.clone();
      verifier = verifier.request_filter_changing(FILTERED, move |request| {
        Value::Object(slots(&filter.clone().call(&http_request(&request))))
      });
    }
    verifier = __facade::hook(
      verifier,
      "produce-message",
      self.message_producer(&base_url, client),
    );
    match verifier.verify_async().await {
      Ok(result) => Ok(result),
      Err(pact_janus::Error::VerificationFailed(failed)) => Ok(failed.result),
      Err(error) => Err(anyhow!(error)),
    }
  }

  /// Where HTTP interactions go: the provider's HTTP transport, else its deprecated fields.
  fn base_url(&self) -> String {
    let url = match self.provider.transports.iter().find(|t| is_http(&t.transport)) {
      Some(transport) => transport.base_url(&self.provider.host),
      #[allow(deprecated)]
      None => {
        let port = self.provider.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!(
          "{}://{}{port}{}",
          self.provider.protocol, self.provider.host, self.provider.path
        )
      }
    };
    url.trim_end_matches('/').to_string()
  }

  /// The HTTP client options the provider, and a state change URL, are reached with.
  fn client(&self) -> Value {
    let mut client = json!({ "timeouts": { "request-ms": self.options.request_timeout } });
    if !self.options.follow_redirects {
      client["follow-redirects"] = json!(false);
    }
    if self.options.disable_ssl_verification {
      client["tls"] = json!({ "insecure": true });
    }
    client
  }

  /// The run's options: its filter, `stop-on-first-failure`, and what to publish, when the pacts were
  /// fetched.
  fn run_options(&self, publishable: bool) -> anyhow::Result<Value> {
    let mut options = json!({});
    let mut filter = Map::new();
    match self.filter {
      FilterInfo::None => {}
      FilterInfo::InteractionIds(ids) => {
        let descriptions = ids
          .iter()
          .map(|id| match id {
            FilterById::InteractionDesc(description) => Ok(regex::escape(description)),
            other => Err(anyhow!(
              "{other:?}: the engine filters interactions by description and provider state, not by ID or key"
            )),
          })
          .collect::<anyhow::Result<Vec<_>>>()?;
        filter.insert(
          "description".to_string(),
          json!(format!("^(?:{})$", descriptions.join("|"))),
        );
      }
      given => {
        if given.has_description() {
          filter.insert("description".to_string(), json!(given.description()));
        }
        if given.has_state() {
          // An empty state filter is today's for an interaction with no provider state.
          match given.state() {
            state if state.is_empty() => filter.insert("no-state".to_string(), json!(true)),
            state => filter.insert("state".to_string(), json!(state)),
          };
        }
      }
    }
    if !self.consumers.is_empty() {
      filter.insert("consumers".to_string(), json!(self.consumers));
    }
    if !filter.is_empty() {
      options["filter"] = Value::Object(filter);
    }
    if self.options.exit_on_first_failure {
      options["stop-on-first-failure"] = json!(true);
    }
    if let Some(publish) = self.publish.filter(|_| publishable) {
      let Some(version) = &publish.provider_version else {
        bail!("PublishOptions has no provider_version: a result is published for a provider version");
      };
      let mut published = json!({ "provider-version": version });
      if let Some(branch) = &publish.provider_branch {
        published["branch"] = json!(branch);
      }
      if !publish.provider_tags.is_empty() {
        published["tags"] = json!(publish.provider_tags);
      }
      if let Some(build_url) = &publish.build_url {
        published["build-url"] = json!(build_url);
      }
      options["publish"] = published;
    }
    Ok(options)
  }

  /// The provider states: requests the engine sends to a state change URL, as `janus verify -s` has it
  /// send them, or the executor called for every state.
  fn states<'h, S: ProviderStateExecutor + 'h>(
    &self,
    verifier: pact_janus::Verifier<'h>,
    executor: &Arc<S>,
  ) -> pact_janus::Verifier<'h> {
    if let Some(requests) = executor.state_change_requests() {
      let Some(url) = requests.url else {
        return verifier;
      };
      let format = if requests.body {
        "pact-state-change"
      } else {
        "pact-state-change-query"
      };
      let mut client = self.client();
      client["retries"] = json!(requests.retries);
      let entry = json!({
        "name": "state-change-url",
        "timeout-ms": self.options.request_timeout,
        "run": { "kind": "http", "url": url, "format": format, "client": client },
      });
      let verifier = __facade::hook(verifier, "state-setup", entry.clone());
      return match requests.teardown {
        true => __facade::hook(verifier, "state-teardown", entry),
        false => verifier,
      };
    }
    let executor = executor.clone();
    __facade::every_state(verifier, executor.teardown(), move |setup, context| {
      let executor = executor.clone();
      async move {
        let state = &context["state"];
        let state = ProviderState {
          name: state["name"].as_str().unwrap_or_default().to_string(),
          params: state["params"]
            .as_object()
            .map(|params| params.clone().into_iter().collect())
            .unwrap_or_default(),
        };
        executor
          .call(None, &state, setup, None)
          .await
          .map(|values| values.into_iter().collect::<Map<String, Value>>())
      }
    })
  }

  /// The `produce-message` hook that asks the provider for each message as today's verifier does
  /// (ADR 0046): POSTed to the transport the pact names for it, else where HTTP interactions go.
  fn message_producer(&self, base_url: &str, client: Value) -> Value {
    let transports: Vec<Value> = self
      .provider
      .transports
      .iter()
      .map(|t| json!({ "name": t.transport.to_lowercase(), "url": t.base_url(&self.provider.host) }))
      .collect();
    let mut run = json!({ "kind": "http", "url": base_url, "format": "pact-message", "client": client });
    if !transports.is_empty() {
      run["transports"] = json!(transports);
    }
    if !self.options.custom_headers.is_empty() {
      run["headers"] = json!(self.options.custom_headers);
    }
    json!({
      "name": "provider-messages",
      "timeout-ms": self.options.request_timeout,
      "changes": ["parts"],
      "run": run,
    })
  }
}

fn is_http(transport: &str) -> bool {
  matches!(transport.to_lowercase().as_str(), "http" | "https")
}

/// The request a request filter receives: the hook context's request slots as an `HttpRequest`.
fn http_request(slots: &Map<String, Value>) -> HttpRequest {
  let strings = |value: &Value| -> Vec<String> {
    match value {
      Value::Array(values) => values.iter().map(text).collect(),
      other => vec![text(other)],
    }
  };
  HttpRequest {
    method: slots.get("method").map(text).unwrap_or_else(|| "GET".to_string()),
    path: slots.get("path").map(text).unwrap_or_else(|| "/".to_string()),
    query: slots.get("query").and_then(Value::as_object).map(|query| {
      query
        .iter()
        .map(|(name, values)| (name.clone(), strings(values).into_iter().map(Some).collect()))
        .collect()
    }),
    headers: slots.get("headers").and_then(Value::as_object).map(|headers| {
      headers
        .iter()
        .map(|(name, values)| (name.clone(), strings(values)))
        .collect()
    }),
    body: match slots.get("body") {
      None | Some(Value::Null) => OptionalBody::Missing,
      Some(Value::String(body)) => OptionalBody::Present(body.clone().into(), None, None),
      Some(body) => OptionalBody::Present(body.to_string().into(), None, None),
    },
    ..HttpRequest::default()
  }
}

/// The slots a request filter returned, as the hook answers them.
fn slots(request: &HttpRequest) -> Map<String, Value> {
  let mut slots = Map::new();
  slots.insert("method".to_string(), json!(request.method));
  slots.insert("path".to_string(), json!(request.path));
  if let Some(query) = &request.query {
    let query: Map<String, Value> = query
      .iter()
      .map(|(name, values)| (name.clone(), json!(values.iter().flatten().collect::<Vec<_>>())))
      .collect();
    slots.insert("query".to_string(), Value::Object(query));
  }
  if let Some(headers) = &request.headers {
    slots.insert("headers".to_string(), json!(headers));
  }
  slots
}

fn text(value: &Value) -> String {
  value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// Each `verification/interaction-result` as pact_verifier's result for it.
pub(crate) fn interaction_results(
  ran: &pact_janus::VerificationResult,
) -> Vec<VerificationInteractionResult> {
  ran.results.iter().map(interaction_result).collect()
}

fn interaction_result(payload: &Map<String, Value>) -> VerificationInteractionResult {
  let interaction = &payload["interaction"];
  let field = |value: &Value| value.as_str().map(str::to_string);
  let consumer = field(&interaction["contract"]["consumer"]).unwrap_or_default();
  let provider = field(&interaction["contract"]["provider"]).unwrap_or_default();
  let mut interaction_description = field(&interaction["description"]).unwrap_or_default();
  if let Some(variant) = payload
    .get("variant")
    .and_then(Value::as_str)
    .filter(|v| *v != "base")
  {
    interaction_description.push_str(&format!(" [{variant}]"));
  }
  let provider_states: Vec<String> = interaction["states"]
    .as_array()
    .into_iter()
    .flatten()
    .map(text)
    .collect();
  let mut description = format!("Verifying a pact between {consumer} and {provider}");
  for (n, state) in provider_states.iter().enumerate() {
    description.push_str(&format!(" {} {state}", if n == 0 { "Given" } else { "And" }));
  }
  description.push_str(&format!(" - {interaction_description}"));
  let interaction_id = field(&interaction["id"]);
  let result = match payload.get("status").and_then(Value::as_str) {
    Some("verified") => Ok(()),
    status => Err(
      match (
        payload.get("mismatches").and_then(Value::as_array),
        payload.get("error"),
      ) {
        (Some(mismatches), _) if !mismatches.is_empty() => MismatchResult::Mismatches {
          mismatches: mismatches.iter().map(Mismatch::from_json).collect(),
          interaction_id: interaction_id.clone(),
        },
        (_, Some(error)) => MismatchResult::Error(error_message(error), interaction_id.clone()),
        _ => MismatchResult::Error(
          format!(
            "the interaction was not verified: {}",
            status.unwrap_or("no status")
          ),
          interaction_id.clone(),
        ),
      },
    ),
  };
  VerificationInteractionResult {
    interaction_id,
    interaction_key: field(&interaction["key"]),
    consumer,
    provider,
    description,
    interaction_description,
    provider_states,
    result,
    pending: payload.get("pending") == Some(&Value::Bool(true)),
    duration: Duration::from_millis(
      payload
        .get("duration-ms")
        .and_then(Value::as_u64)
        .unwrap_or_default(),
    ),
  }
}

/// An engine error's message: what failed, and its causes (ADR 0054).
fn error_message(error: &Value) -> String {
  error
    .get("message")
    .map(text)
    .unwrap_or_else(|| error.to_string())
}

/// The run as `verify_provider_async` answers it: the run's status, and each failure under its
/// result's description, pending or not.
pub(crate) fn execution_result(ran: pact_janus::VerificationResult) -> VerificationExecutionResult {
  let mut result = VerificationExecutionResult::new();
  result.result = matches!(ran.status.as_str(), "verified" | "filtered");
  result.interaction_results = interaction_results(&ran);
  for interaction in &result.interaction_results {
    if let Err(failure) = &interaction.result {
      let failure = (
        interaction.description.clone(),
        VerificationMismatchResult::from(failure),
      );
      match interaction.pending {
        true => result.pending_errors.push(failure),
        false => result.errors.push(failure),
      }
    }
  }
  if let Some(error) = ran.summary.get("error").filter(|e| !e.is_null()) {
    result.result = false;
    result.errors.push((
      "Failed to load pact".to_string(),
      VerificationMismatchResult::Error {
        error: error_message(error),
        interaction_id: None,
      },
    ));
  }
  result
}
