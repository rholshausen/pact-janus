//! The loopback endpoint a provider verification's handlers are served from (ADR 0055 decision 2):
//! one HTTP/1.1 server on 127.0.0.1, at a port the system chooses, for one run. The engine reaches it
//! as it reaches any `http` hook, POSTing a hook context and reading an invoke result. Every request
//! must carry the run's bearer token, so no other process on the machine can drive the handlers. This
//! file decides nothing about what a handler means: it hands each context to `dispatch` and writes back
//! the answer it is given.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Map, Value};

/// One hook call: the route's index, the hook context, and where its invoke result goes.
pub(crate) struct Call {
  pub route: usize,
  pub context: Map<String, Value>,
  reply: mpsc::Sender<Value>,
}

impl Call {
  pub fn answer(self, result: Value) {
    let _ = self.reply.send(result);
  }
}

pub(crate) struct Loopback {
  authorization: String,
  address: SocketAddr,
  stopping: Arc<AtomicBool>,
  accepting: Option<JoinHandle<()>>,
}

impl Loopback {
  /// Serves each of `paths`, by its index, until stopped.
  pub fn start(
    paths: Vec<String>,
    dispatch: impl Fn(Call) + Send + Sync + 'static,
  ) -> std::io::Result<Loopback> {
    let mut token = [0u8; 16];
    getrandom::getrandom(&mut token).map_err(|error| std::io::Error::other(error.to_string()))?;
    let authorization = format!(
      "Bearer {}",
      token.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let stopping = Arc::new(AtomicBool::new(false));
    let routes: Arc<HashMap<String, usize>> =
      Arc::new(paths.into_iter().enumerate().map(|(i, p)| (p, i)).collect());
    let (expected, dispatch, stop) = (authorization.clone(), Arc::new(dispatch), stopping.clone());
    let accepting = std::thread::Builder::new()
      .name("pact-janus-loopback".to_string())
      .spawn(move || {
        for stream in listener.incoming() {
          if stop.load(Ordering::SeqCst) {
            return;
          }
          let Ok(stream) = stream else { continue };
          let (expected, routes, dispatch) = (expected.clone(), routes.clone(), dispatch.clone());
          let _ = std::thread::Builder::new()
            .name("pact-janus-loopback".to_string())
            .spawn(move || serve(stream, &expected, &routes, &*dispatch));
        }
      })?;
    Ok(Loopback {
      authorization,
      address,
      stopping,
      accepting: Some(accepting),
    })
  }

  /// The `authorization` header every entry carries.
  pub fn authorization(&self) -> &str {
    &self.authorization
  }

  /// Where `path` is served.
  pub fn url(&self, path: &str) -> String {
    format!("http://{}{path}", self.address)
  }

  /// Stops accepting: the port refuses connections once this returns.
  pub fn stop(mut self) {
    self.halt();
  }

  fn halt(&mut self) {
    if let Some(accepting) = self.accepting.take() {
      self.stopping.store(true, Ordering::SeqCst);
      let _ = TcpStream::connect(self.address);
      let _ = accepting.join();
    }
  }
}

impl Drop for Loopback {
  fn drop(&mut self) {
    self.halt();
  }
}

/// One request, one answer, and the connection closed.
fn serve(stream: TcpStream, authorization: &str, routes: &HashMap<String, usize>, dispatch: &dyn Fn(Call)) {
  let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
  let mut reader = BufReader::new(&stream);
  let (status, body) = match read(&mut reader) {
    None => (400, None),
    Some((_, _, headers, _))
      if !same(
        headers.get("authorization").map_or("", String::as_str),
        authorization,
      ) =>
    {
      (401, None)
    }
    Some((method, path, _, body)) => match routes.get(&path).filter(|_| method == "POST") {
      None => (404, None),
      Some(&route) => match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Object(context)) => {
          let (reply, answered) = mpsc::channel();
          dispatch(Call {
            route,
            context,
            reply,
          });
          match answered.recv() {
            Ok(result) => (200, Some(result.to_string())),
            Err(_) => (503, None),
          }
        }
        _ => (400, None),
      },
    },
  };
  let body = body.unwrap_or_default();
  let mut response = format!(
    "HTTP/1.1 {status} {}\r\ncontent-length: {}\r\nconnection: close\r\n",
    reason(status),
    body.len()
  );
  if status == 200 {
    response.push_str("content-type: application/json\r\n");
  }
  response.push_str("\r\n");
  response.push_str(&body);
  let _ = (&stream).write_all(response.as_bytes());
}

type Request = (String, String, HashMap<String, String>, Vec<u8>);

/// The request line, its headers by lower-cased name, and a `content-length` body.
fn read(reader: &mut impl BufRead) -> Option<Request> {
  let mut line = String::new();
  reader.read_line(&mut line).ok()?;
  let mut words = line.split_whitespace();
  let (method, path) = (words.next()?.to_string(), words.next()?.to_string());
  let mut headers = HashMap::new();
  loop {
    line.clear();
    reader.read_line(&mut line).ok()?;
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() {
      break;
    }
    let (name, value) = line.split_once(':')?;
    headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
  }
  let length = headers
    .get("content-length")
    .map_or(Some(0), |l| l.parse::<usize>().ok())?;
  let mut body = vec![0; length];
  reader.read_exact(&mut body).ok()?;
  Some((method, path, headers, body))
}

/// Compares in time that depends only on the lengths.
fn same(given: &str, expected: &str) -> bool {
  given.len() == expected.len()
    && given
      .bytes()
      .zip(expected.bytes())
      .fold(0, |d, (a, b)| d | (a ^ b))
      == 0
}

fn reason(status: u16) -> &'static str {
  match status {
    200 => "OK",
    401 => "Unauthorized",
    404 => "Not Found",
    503 => "Service Unavailable",
    _ => "Bad Request",
  }
}
