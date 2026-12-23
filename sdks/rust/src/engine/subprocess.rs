//! The subprocess embedding (ADR 0003, ADR 0124 decision 1): `janus-engine` speaking frames over its
//! stdio with `Content-Length` framing (engine-protocol spec §3.2). Orphan prevention is stdin EOF:
//! the engine exits when its stdin closes, so there is no kill and no signal choreography here.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;

use super::FramePipe;
use super::log;
use super::release::{self, Source};
use crate::errors::Error;
use crate::generated::protocol::{RequestFrame, ResponseFrame};

/// How the engine is started.
#[derive(Clone, Debug, Default)]
pub struct SubprocessOptions {
  /// The `janus-engine` executable. Default: the `JANUS_ENGINE` environment variable, then the
  /// engine this SDK was released with, fetched on first use (ADR 0060 decision 6).
  pub command: Option<PathBuf>,
  /// Environment for the engine, beyond the process's own. A `RUST_LOG` here or there is passed as
  /// given; otherwise the engine logs at what `tracing` shows for `pact_janus::engine` (ADR 0061).
  pub env: Vec<(String, String)>,
}

/// `janus-engine` as a child process, its stdin and stdout the pipe.
pub struct SubprocessPipe {
  child: Child,
  stdin: Option<ChildStdin>,
  stdout: BufReader<ChildStdout>,
  /// Forwards the engine's stderr to `tracing`, when it is (ADR 0061).
  log: Option<JoinHandle<()>>,
  /// Why the pipe stopped working, once it has.
  failure: Option<String>,
}

impl SubprocessPipe {
  /// Starts the engine `options` name, else `JANUS_ENGINE`'s, else the one this SDK pins.
  pub fn start(options: &SubprocessOptions) -> Result<SubprocessPipe, Error> {
    let named = std::env::var_os("JANUS_ENGINE").filter(|named| !named.is_empty());
    let (command, source) = match (&options.command, named) {
      (Some(command), _) => (command.clone(), Source::Option),
      (None, Some(named)) => (PathBuf::from(named), Source::Environment),
      (None, None) => (
        release::resolve_engine(&release::PIN, &release::ResolveOptions::default())
          .map_err(|reason| Error::EngineNotStarted(release::not_fetched(&reason)))?,
        Source::Release,
      ),
    };
    let mut process = Command::new(&command);
    process.envs(options.env.iter().map(|(k, v)| (k, v)));
    let given = options
      .env
      .iter()
      .rev()
      .find(|(k, _)| k == "RUST_LOG")
      .map(|(_, v)| v.clone());
    let forwarding = log::configure(&mut process, given);
    process
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(if forwarding {
        Stdio::piped()
      } else {
        Stdio::inherit()
      });
    let mut child = process
      .spawn()
      .map_err(|error| Error::EngineNotStarted(release::not_started(&command, source, &error)))?;
    let log = child.stderr.take().map(log::forward);
    let stdin = child.stdin.take();
    let stdout = BufReader::new(child.stdout.take().expect("stdout is piped"));
    Ok(SubprocessPipe {
      child,
      stdin,
      stdout,
      log,
      failure: None,
    })
  }

  /// Reads one frame, or says why there is none.
  fn read_frame(&mut self) -> Result<ResponseFrame, String> {
    let mut length = None;
    loop {
      let mut line = String::new();
      match self.stdout.read_line(&mut line) {
        Ok(0) => return Err(self.exited()),
        Ok(_) => {}
        Err(error) => return Err(format!("reading janus-engine's stdout: {error}")),
      }
      let line = line.trim_end_matches(['\r', '\n']);
      if line.is_empty() {
        break;
      }
      if let Some((name, value)) = line.split_once(':')
        && name.trim().eq_ignore_ascii_case("content-length")
      {
        length = value.trim().parse::<usize>().ok();
      }
    }
    // A byte-counted stream cannot resynchronise (engine-protocol spec §3.2).
    let length = length.ok_or_else(|| "janus-engine framing: a frame with no Content-Length".to_string())?;
    let mut body = vec![0; length];
    self
      .stdout
      .read_exact(&mut body)
      .map_err(|error| match error.kind() {
        ErrorKind::UnexpectedEof => self.exited(),
        _ => format!("reading janus-engine's stdout: {error}"),
      })?;
    serde_json::from_slice(&body)
      .map_err(|error| format!("janus-engine framing: a frame that is not one: {error}"))
  }

  fn exited(&mut self) -> String {
    let status = self
      .child
      .wait()
      .map_or_else(|e| e.to_string(), |status| status.to_string());
    format!("janus-engine exited ({status}) with a request outstanding")
  }
}

impl FramePipe for SubprocessPipe {
  fn exchange(&mut self, frame: RequestFrame) -> Result<ResponseFrame, Error> {
    if let Some(failure) = &self.failure {
      return Err(Error::Embedding(failure.clone()));
    }
    let id = frame.id.to_string();
    let body = serde_json::to_vec(&frame).map_err(|e| Error::Embedding(format!("a request frame: {e}")))?;
    let written = match self.stdin.as_mut() {
      Some(stdin) => write!(stdin, "Content-Length: {}\r\n\r\n", body.len())
        .and_then(|()| stdin.write_all(&body))
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("writing to janus-engine: {error}")),
      None => Err("the engine has been closed".to_string()),
    };
    let answered = written.and_then(|()| {
      loop {
        let response = self.read_frame()?;
        let answers = match &response {
          ResponseFrame::Variant0 { id: answered, .. } | ResponseFrame::Variant1 { id: answered, .. } => {
            // An empty id is an engine that could not read a request, and could not say which (spec
            // §4.4). There is one outstanding, so it is this one, and no other answer is coming.
            *answered == id || answered.is_empty()
          }
        };
        // A response to any other request has nobody waiting for it.
        if answers {
          break Ok(response);
        }
      }
    });
    answered.map_err(|failure| {
      self.failure = Some(failure.clone());
      Error::Embedding(failure)
    })
  }

  fn close(&mut self) -> Result<(), Error> {
    if self.stdin.take().is_none() {
      return Ok(());
    }
    let waited = self.child.wait();
    if let Some(log) = self.log.take() {
      let _ = log.join();
    }
    waited
      .map(drop)
      .map_err(|error| Error::Embedding(format!("waiting for janus-engine to exit: {error}")))
  }
}

impl Drop for SubprocessPipe {
  fn drop(&mut self) {
    let _ = self.close();
  }
}
