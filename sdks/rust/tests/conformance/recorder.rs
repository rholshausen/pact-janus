//! Runs a recorder case (README §3): a shape recorder built from the case's data, each answer observed
//! in order and the recorder finished, against the case's scripted engine or, for a live case, the real
//! engine. What this file knows is how Rust spells the primitives; what they must do is the case's.

use base64::Engine as _;
use pact_janus::engine::SubprocessOptions;
use pact_janus::{Error, MessageObservation, Observation, RecordedResponse, ShapeRecorder};
use serde_json::{Value, json};

use crate::cases::Case;
use crate::compare::{equal, show};
use crate::dsl::{NoSpelling, template};
use crate::provider::{check_engine, message};
use crate::runner::{engine_command, panic_text, quietly, tempdir};
use crate::scripted::{PROVIDER, ScriptedPipe};

pub fn run(case: &Case, failures: &mut Vec<String>) {
  let live = case.category == "live";
  let pipe = (!live).then(|| ScriptedPipe::new(case.get("engine").clone()));
  let script = case.get("recorder");
  let expected = case.get("expect");
  let dir = tempdir();
  let (shape_dir, evidence_dir) = (dir.join("shapes"), dir.join("evidence"));
  let mut recorder = ShapeRecorder::new(PROVIDER)
    .shape_dir(&shape_dir)
    .evidence_dir(&evidence_dir);
  if let Some(source) = script["source"].as_str() {
    recorder = recorder.source(source);
  }
  if let Some(policy) = script.get("policy") {
    recorder = recorder.policy(policy.clone());
  }
  recorder = match &pipe {
    Some(pipe) => {
      let pipe = pipe.clone();
      recorder.engine(move || Ok(Box::new(pipe.clone())))
    }
    None => recorder.subprocess(SubprocessOptions {
      command: Some(engine_command()),
      env: Vec::new(),
    }),
  };

  let mut observed = Vec::new();
  for observation in script["observations"].as_array().into_iter().flatten() {
    let sent = pipe.as_ref().map_or(0, |p| p.recorded().ops.len());
    let made = match observation.get("message").is_some() || observation.get("response").is_none() {
      true => observe_message(&recorder, observation),
      false => observe(&recorder, observation),
    };
    let unsent = pipe.as_ref().is_none_or(|p| p.recorded().ops.len() == sent);
    observed.push(match made {
      Ok(Ok(Ok(()))) => Value::from("ok"),
      Ok(Ok(Err(Error::Engine(error)))) => json!({ "error": "engine-error", "code": error.code }),
      Ok(Ok(Err(other))) => json!({ "error": other.to_string() }),
      // A refusal the type makes, as a description `MessageObservation` cannot be made without.
      Ok(Err(NoSpelling(_))) if unsent => json!({ "error": "refused" }),
      Ok(Err(NoSpelling(why))) => json!({ "error": format!("no spelling: {why}") }),
      Err(_) if unsent => json!({ "error": "refused" }),
      Err(panic) => json!({ "error": panic_text(&*panic) }),
    });
  }
  let written = match script["finish"] == false {
    true => None,
    false => match recorder.finish() {
      Ok(written) => written,
      Err(error) => {
        failures.push(format!("finish failed: {error}"));
        None
      }
    },
  };

  if let Some(wanted) = expected.get("observed")
    && !equal(wanted, &json!(observed))
  {
    failures.push(format!(
      "observe ended differently\n  expected: {}\n  actual:   {}",
      show(wanted),
      show(&json!(observed))
    ));
  }
  check_engine(expected, pipe.as_ref(), failures);
  let shape_file = shape_dir.join(format!("{PROVIDER}.provider-shape.json"));
  if let Some(wanted) = expected["written"].as_bool() {
    if wanted != written.is_some() {
      failures.push(format!(
        "finish answered {written:?}, and the case expects {}",
        if wanted { "a path" } else { "none" }
      ));
    } else if wanted && (written.as_deref() != Some(shape_file.as_path()) || !shape_file.is_file()) {
      failures.push(format!(
        "finish answered {written:?}, and the case expects the file {}",
        shape_file.display()
      ));
    }
    let evidence = pipe.as_ref().and_then(|p| {
      p.recorded()
        .body_of("provider-shape-session/finalise")
        .map(|b| b["write"]["evidence"].clone())
    });
    let expected_evidence = Value::from(
      evidence_dir
        .join(format!("{PROVIDER}.json"))
        .to_string_lossy()
        .into_owned(),
    );
    if wanted && pipe.is_some() && evidence.as_ref() != Some(&expected_evidence) {
      failures.push(format!(
        "finalise named the evidence {evidence:?}, and the case expects {expected_evidence}"
      ));
    }
  }
  if let Some(wanted) = expected.get("shape") {
    let shape = std::fs::read_to_string(&shape_file)
      .ok()
      .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let shape = shape.unwrap_or(Value::Null);
    if !equal(wanted, &shape) {
      failures.push(format!(
        "the shape written differs\n  expected: {}\n  actual:   {}",
        show(wanted),
        show(&shape)
      ));
    }
  }
  let _ = std::fs::remove_dir_all(&dir);
}

type Observed = std::thread::Result<Result<Result<(), Error>, NoSpelling>>;

/// One answer, as `observe` spells it: the operation's slots on a request builder.
fn observe(recorder: &ShapeRecorder, observation: &Value) -> Observed {
  let mut slots = Vec::new();
  for (slot, value) in observation["operation"].as_object().into_iter().flatten() {
    match template(value) {
      Ok(template) => slots.push((slot.clone(), template)),
      Err(no) => return Ok(Err(no)),
    }
  }
  let response = &observation["response"];
  let mut answered = RecordedResponse::new(response["status"].as_u64().unwrap_or(200) as u16);
  for (name, value) in response["headers"].as_object().into_iter().flatten() {
    let lines = value.as_array().cloned().unwrap_or_else(|| vec![value.clone()]);
    for line in lines {
      answered = answered.header(name.clone(), line.as_str().unwrap_or_default());
    }
  }
  match (
    response["body"]["bytes"].as_str(),
    response["body"]["text"].as_str(),
  ) {
    (Some(bytes), _) => {
      answered = answered.body(
        base64::engine::general_purpose::STANDARD
          .decode(bytes)
          .expect("base64"),
      )
    }
    (None, Some(text)) => answered = answered.body(text),
    (None, None) => {}
  }
  let mut options = Observation::new();
  if let Some(description) = observation["description"].as_str() {
    options = options.description(description);
  }
  if let Some(states) = observation["states"].as_array() {
    options = options.states(states.iter().filter_map(Value::as_str));
  }
  if let Some(request) = observation.get("request") {
    options = options.request(
      request["method"].as_str().unwrap_or_default(),
      request["path"].as_str().unwrap_or_default(),
    );
  }
  let mut unknown = None;
  let describe = |mut request: pact_janus::Request| {
    for (slot, template) in slots {
      request = match slot.as_str() {
        "method" => request.method(template),
        "path" => request.path(template),
        other => {
          unknown = Some(other.to_string());
          request
        }
      };
    }
    request
  };
  let made = quietly(|| recorder.observe(describe, answered, options).map(drop));
  match unknown {
    Some(slot) => Ok(Err(NoSpelling(format!(
      "an operation slot '{slot}' observe's test does not write"
    )))),
    None => made.map(Ok),
  }
}

/// One message, as `observe_message` spells it: the operation's metadata and body on a message's slots.
fn observe_message(recorder: &ShapeRecorder, observation: &Value) -> Observed {
  let Some(description) = observation["description"].as_str() else {
    return Ok(Err(NoSpelling(
      "a message observation with no description".to_string(),
    )));
  };
  let operation = &observation["operation"];
  let mut metadata = Vec::new();
  for (name, value) in operation["metadata"].as_object().into_iter().flatten() {
    match template(value) {
      Ok(template) => metadata.push((name.clone(), template)),
      Err(no) => return Ok(Err(no)),
    }
  }
  let body = match operation.get("body").map(template) {
    Some(Err(no)) => return Ok(Err(no)),
    Some(Ok(body)) => Some(body),
    None => None,
  };
  let mut options = MessageObservation::described(description);
  if let Some(states) = observation["states"].as_array() {
    options = options.states(states.iter().filter_map(Value::as_str));
  }
  if let Some(request) = observation.get("message-request") {
    options = options.request(message(request));
  }
  let produced = message(observation.get("message").unwrap_or(&json!({ "json": null })));
  let describe = |mut slots: pact_janus::MessageSlots| {
    for (name, template) in metadata {
      slots = slots.metadata(name, template);
    }
    if let Some(body) = body {
      slots = slots.body(body);
    }
    slots
  };
  quietly(|| recorder.observe_message(describe, &produced, options).map(drop)).map(Ok)
}
