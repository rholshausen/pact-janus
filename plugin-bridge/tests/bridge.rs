//! The bridge as the engine meets it: a process spoken to in component frames over stdin and stdout
//! (component-interfaces spec §9.3), started with an empty environment plus what a declaration grants.
//!
//! The plugin is `tests/fixtures/plugins/lines-0.1.0`, a Lua plugin pact-plugin-driver runs inside the
//! bridge's process, copied into a plugin directory of the test's own, so these tests download nothing
//! and run on every operating system. The real plugins are held to the bridge's conformance cases
//! (`conformance/`), which CI runs with `janus component check` against pinned binaries.
//!
//! Four tests need a plugin that is a process of its own: one kills the pinned CSV plugin, one drives
//! the pinned protobuf plugin's gRPC transport against the area calculator (`examples/area_calculator.rs`,
//! which `cargo test` builds), and two serve the pinned protobuf and MATT plugins' mocks. They use the plugins in the directory `JANUS_PACT_PLUGINS` names
//! (`.github/scripts/pact-plugins.sh` installs it), and skip without one unless `CI` is set.

use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Bridge {
  child: Child,
  stdin: Option<ChildStdin>,
  stdout: BufReader<ChildStdout>,
  next: u64,
  _plugins: Option<tempfile::TempDir>,
}

impl Bridge {
  /// A bridge for `args`, with a plugin directory holding the fixture plugins.
  fn start(args: &[&str]) -> Bridge {
    let plugins = tempfile::tempdir().unwrap();
    let mut bridge = Bridge::start_in(plugins.path(), args);
    bridge._plugins = Some(plugins);
    bridge
  }

  /// A bridge for `args`, with `plugins` as its plugin directory, holding the fixture plugins too.
  fn start_in(plugins: &Path, args: &[&str]) -> Bridge {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
    copy_dir(&fixtures, plugins);
    // A plugin whose manifest is found and whose program is not: it fails to start without the driver
    // looking in the plugin index, which a missing manifest would send it to.
    let broken = plugins.join("broken-0.1.0");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(
      broken.join("pact-plugin.json"),
      r#"{ "manifestVersion": 1, "pluginInterfaceVersion": 1, "name": "broken", "version": "0.1.0",
           "executableType": "exec", "entryPoint": "no-such-program" }"#,
    )
    .unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_janus-plugin-bridge"));
    command
      .args(args)
      .env_clear()
      .env("PACT_PLUGIN_DIR", plugins)
      .env("PACT_DO_NOT_TRACK", "true")
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::inherit());
    // As the subprocess loader does (spec §9.3): Winsock does not start without it.
    if let Some(root) = std::env::var_os("SystemRoot") {
      command.env("SystemRoot", root);
    }
    let mut child = command.spawn().unwrap();
    let stdin = child.stdin.take();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    Bridge {
      child,
      stdin,
      stdout,
      next: 0,
      _plugins: None,
    }
  }

  fn lines() -> Bridge {
    let mut bridge = Bridge::start(&["lines", "0.1.0"]);
    let hello = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
    assert!(hello.get("ok").is_some(), "{hello}");
    bridge
  }

  /// The response frame to one request.
  fn call(&mut self, op: &str, body: Value) -> Value {
    self.next += 1;
    let id = self.next.to_string();
    self.send(&serde_json::to_vec(&json!({ "type": "request", "id": id, "op": op, "body": body })).unwrap());
    let response = self.receive();
    assert_eq!(response["id"], json!(id), "{response}");
    assert_eq!(response["type"], "response", "{response}");
    response
  }

  fn send(&mut self, body: &[u8]) {
    let stdin = self.stdin.as_mut().unwrap();
    write!(stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    stdin.write_all(body).unwrap();
    stdin.flush().unwrap();
  }

  fn receive(&mut self) -> Value {
    let mut length = None;
    loop {
      let mut line = String::new();
      assert!(
        self.stdout.read_line(&mut line).unwrap() > 0,
        "the bridge closed stdout"
      );
      let line = line.trim_end();
      if line.is_empty() {
        break;
      }
      let (header, value) = line.split_once(':').expect("a header line");
      if header.eq_ignore_ascii_case("content-length") {
        length = Some(value.trim().parse::<usize>().unwrap());
      }
    }
    let mut body = vec![0; length.expect("a Content-Length")];
    self.stdout.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
  }

  fn apply(&mut self, actual: &str, argument: Value) -> Value {
    self.call(
      "matcher/apply",
      json!({
        "action": "pact-plugin-lines:compare-contents",
        "values": [{ "content": actual, "encoded": "text" }],
        "config": { "arguments": [argument] }
      }),
    )
  }
}

impl Drop for Bridge {
  /// Ends the bridge as the engine does: stdin closed, so it shuts its plugin down; killed only if it does
  /// not leave, since a killed bridge leaves a plugin process behind (the loader ends the process group).
  fn drop(&mut self) {
    drop(self.stdin.take());
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
      if let Ok(Some(_)) = self.child.try_wait() {
        return;
      }
      std::thread::sleep(Duration::from_millis(20));
    }
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

fn copy_dir(from: &Path, to: &Path) {
  std::fs::create_dir_all(to).unwrap();
  for entry in std::fs::read_dir(from).unwrap() {
    let entry = entry.unwrap();
    let target = to.join(entry.file_name());
    if entry.file_type().unwrap().is_dir() {
      copy_dir(&entry.path(), &target);
    } else {
      std::fs::copy(entry.path(), target).unwrap();
    }
  }
}

fn lines_argument(expected: &str) -> Value {
  json!({ "content-type": "text/x-lines", "expected": { "content": expected, "encoded": "text" } })
}

#[test]
fn the_handshake_is_the_plugins_catalogue_translated() {
  let mut bridge = Bridge::start(&["lines", "0.1.0"]);
  let hello = bridge.call(
    "component/hello",
    json!({
      "component-protocol-versions": [1],
      "engine": { "name": "janus-engine", "version": "0.8.0" },
      "grants": { "env": ["PACT_PLUGIN_DIR"], "fs": [], "network": false },
      "capabilities": {}
    }),
  );
  let mut ok = hello["ok"].clone();
  // The bridge's own version is its release's, not this test's to pin.
  assert_eq!(
    ok["capabilities"]["pact-plugin"]["bridge"]["name"],
    "janus-plugin-bridge"
  );
  ok["capabilities"]["pact-plugin"]
    .as_object_mut()
    .unwrap()
    .remove("bridge");
  assert_eq!(
    ok,
    json!({
      "component-protocol-version": 1,
      "component": { "name": "pact-plugin-lines", "version": "0.1.0" },
      "interfaces": ["matcher", "transport"],
      "contributes": {
        "actions": [
          { "name": "pact-plugin-lines:compare-contents" },
          { "name": "pact-plugin-lines:configure-contents" },
          { "name": "pact-plugin-lines:generate-content" },
          { "name": "pact-plugin-lines:verdict" }
        ],
        "generators": [{ "name": "pact-plugin-lines:generate-content" }],
        "transports": [{
          "kind": "lines",
          "roles": ["drive", "serve"],
          "exchange-parts": { "initiating": "request", "answering": "response" },
          "prepares": true,
          "hosts": true,
          "credential-members": {
            "request": { "metadata": ["authorization", "proxy-authorization", "cookie"] }
          }
        }]
      },
      "capabilities": {
        "pact-plugin": {
          "name": "lines",
          "version": "0.1.0",
          "interface-version": 1,
          "catalogue": [
            {
              "type": "content-generator",
              "key": "lines",
              "content-types": ["text/x-lines", "application/x-lines\\+text"],
              "action": "pact-plugin-lines:generate-content",
              "generator": "pact-plugin-lines:generate-content",
              "values": { "content-types": "text/x-lines;application/x-lines\\+text" }
            },
            {
              "type": "content-matcher",
              "key": "lines",
              "content-types": ["text/x-lines", "application/x-lines\\+text"],
              "action": "pact-plugin-lines:compare-contents",
              "configure": "pact-plugin-lines:configure-contents",
              "values": { "content-types": "text/x-lines;application/x-lines\\+text" }
            },
            {
              "type": "transport",
              "key": "lines",
              "kind": "lines",
              "action": "pact-plugin-lines:verdict",
              "values": {}
            }
          ]
        }
      }
    })
  );
  // A second handshake is answered as the first was: the plugin is loaded once.
  let again = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  assert_eq!(again["ok"]["component"], hello["ok"]["component"]);
}

#[test]
fn nothing_is_answered_before_the_handshake() {
  let mut bridge = Bridge::start(&["lines", "0.1.0"]);
  let response = bridge.call(
    "matcher/apply",
    json!({ "action": "pact-plugin-lines:compare-contents", "values": [] }),
  );
  assert_eq!(response["error"]["code"], "handshake-required");
  assert_eq!(response["error"]["category"], "protocol");
}

#[test]
fn a_protocol_version_it_does_not_speak_is_refused_with_the_ones_it_does() {
  let mut bridge = Bridge::start(&["lines", "0.1.0"]);
  let response = bridge.call("component/hello", json!({ "component-protocol-versions": [2] }));
  assert_eq!(response["error"]["code"], "protocol-version-unsupported");
  assert_eq!(response["error"]["details"]["supported"], json!([1]));
}

#[test]
fn equal_bodies_are_ok_and_different_ones_are_one_mismatch_naming_each_difference() {
  let mut bridge = Bridge::lines();
  let same = bridge.apply("a\nb\n", lines_argument("a\nb\n"));
  assert_eq!(same["ok"], json!({ "results": [{ "status": "ok" }] }));

  let different = bridge.apply("a\nc\nd\n", lines_argument("x\nb\n"));
  assert_eq!(
    different["ok"]["results"][0],
    json!({
      "status": "error",
      "message": "$: Expected 2 line(s) but got 3; $[0]: Expected 'x' but got 'a'; $[1]: Expected 'b' but got 'c'",
      "mismatches": [
        { "message": "Expected 2 line(s) but got 3", "at": "$", "expected": "2", "actual": "3" },
        { "message": "Expected 'x' but got 'a'", "at": "$[0]", "expected": "x", "actual": "a" },
        { "message": "Expected 'b' but got 'c'", "at": "$[1]", "expected": "b", "actual": "c" }
      ]
    })
  );
}

#[test]
fn the_pacts_rules_and_the_plugins_configuration_reach_the_plugin() {
  let mut bridge = Bridge::lines();
  let ruled = bridge.apply(
    "order-42\n",
    json!({
      "content-type": "text/x-lines;charset=utf-8",
      "expected": { "content": "order-1\n", "encoded": "text" },
      "rules": { "$[0]": { "combine": "AND", "matchers": [{ "match": "regex", "regex": "order%-%d+" }] } }
    }),
  );
  assert_eq!(ruled["ok"]["results"][0], json!({ "status": "ok" }), "{ruled}");

  let configured = bridge.apply(
    "HELLO\n",
    json!({
      "content-type": "application/x-lines+text",
      "expected": { "content": "aGVsbG8K", "encoded": "base64" },
      "plugin-configuration": { "interaction": { "ignore-case": true }, "pact": {} }
    }),
  );
  assert_eq!(
    configured["ok"]["results"][0],
    json!({ "status": "ok" }),
    "{configured}"
  );
}

/// ADR 0120 decisions 2 and 3: a content generator is a generator a contract's shape names, asked with the
/// body's octets and answering with octets; one that fails is `generate-failed`.
#[test]
fn a_content_generator_is_a_generator_that_fills_a_body_with_octets() {
  use base64::Engine as _;
  use base64::engine::general_purpose::STANDARD as BASE64;
  let mut bridge = Bridge::lines();
  let generate = |bridge: &mut Bridge, generators: Value| {
    bridge.call(
      "generator/generate",
      json!({
        "generator": "pact-plugin-lines:generate-content",
        "config": {
          "content-type": "text/x-lines",
          "generators": generators,
          "plugin-configuration": { "interaction": {}, "pact": {} }
        },
        "context": {
          "example": { "content": BASE64.encode("first\nsecond\n"), "encoded": "base64" },
          "side": "provider",
          "provider-state": {}
        }
      }),
    )
  };
  let filled = generate(&mut bridge, json!({ "$[1]": { "type": "Uppercase" } }));
  assert_eq!(filled["ok"]["value"]["encoded"], "base64", "{filled}");
  let octets = BASE64
    .decode(filled["ok"]["value"]["content"].as_str().unwrap())
    .unwrap();
  assert_eq!(String::from_utf8(octets).unwrap(), "first\nSECOND\n");

  let failed = generate(&mut bridge, json!({ "$[1]": { "type": "Reverse" } }));
  assert_eq!(failed["error"]["code"], "generate-failed", "{failed}");
  assert_eq!(
    failed["error"]["details"]["generator"],
    "pact-plugin-lines:generate-content"
  );

  let unknown = bridge.call(
    "generator/generate",
    json!({ "generator": "pact-plugin-lines:generate-field", "context": { "example": "x" } }),
  );
  assert_eq!(unknown["error"]["code"], "unknown-generator");
}

#[test]
fn what_the_bridge_cannot_answer_is_an_error_in_the_specifications_words() {
  let mut bridge = Bridge::lines();
  let unknown = bridge.call(
    "matcher/apply",
    json!({ "action": "pact-plugin-lines:other", "values": [{ "content": "" }] }),
  );
  assert_eq!(unknown["error"]["code"], "unknown-action");
  assert_eq!(unknown["error"]["details"]["action"], "pact-plugin-lines:other");

  let unclaimed = bridge.apply("", json!({ "content-type": "text/csv" }));
  assert_eq!(unclaimed["error"]["code"], "unsupported-content-type");
  assert_eq!(unclaimed["error"]["details"]["content-type"], "text/csv");

  let unread = bridge.apply("", json!({ "expected": { "content": "" } }));
  assert_eq!(unread["error"]["code"], "invalid-config");

  let compare = bridge.call(
    "matcher/compare",
    json!({ "operator": "x", "provider": {}, "consumer": {} }),
  );
  assert_eq!(compare["error"]["code"], "operation-unsupported");
  assert_eq!(compare["error"]["details"]["op"], "matcher/compare");

  let shutdown = bridge.call("component/shutdown", json!({}));
  assert_eq!(shutdown["ok"], json!({}));
}

#[test]
fn a_frame_that_is_not_a_request_is_malformed_and_the_stream_stays_in_sync() {
  let mut bridge = Bridge::lines();
  bridge.send(b"not json");
  let response = bridge.receive();
  assert_eq!(response["error"]["code"], "malformed-frame");
  bridge.send(br#"{ "type": "request", "id": "x", "op": "matcher/apply" }"#);
  let response = bridge.receive();
  assert_eq!(response["id"], "x");
  assert_eq!(response["error"]["code"], "malformed-frame");
  let still = bridge.call("component/shutdown", json!({}));
  assert_eq!(still["ok"], json!({}));
}

#[test]
fn a_plugin_that_cannot_be_loaded_is_unavailable_with_its_cause() {
  let mut bridge = Bridge::start(&["broken", "0.1.0"]);
  let response = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  let error = &response["error"];
  assert_eq!(error["code"], "unavailable", "{response}");
  assert_eq!(error["category"], "component");
  assert_eq!(
    error["details"],
    json!({ "plugin": "broken", "version": "0.1.0" })
  );
  let chain = error["chain"].as_array().unwrap();
  assert_eq!(
    chain[0]["message"],
    "the pact plugin 'broken' version 0.1.0 could not be loaded"
  );
  assert!(chain.len() > 1, "{response}");
}

#[test]
fn arguments_that_name_no_usable_plugin_are_answered_at_the_handshake() {
  for args in [
    &[][..],
    &["My_Plugin", "1.0.0"][..],
    &["lines", "0.1.0", "more"][..],
  ] {
    let mut bridge = Bridge::start(args);
    let response = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
    assert_eq!(response["error"]["code"], "unavailable", "{args:?}: {response}");
  }
}

/// ADR 0118 decision 7: with no version, the plugin is the newest installed, which the handshake names.
#[test]
fn a_plugin_named_with_no_version_is_the_newest_installed() {
  let plugins = tempfile::tempdir().unwrap();
  let newer = plugins.path().join("lines-0.2.0");
  let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins/lines-0.1.0");
  copy_dir(&fixture, &newer);
  let manifest = newer.join("pact-plugin.json");
  let text = std::fs::read_to_string(&manifest).unwrap();
  std::fs::write(&manifest, text.replace("0.1.0", "0.2.0")).unwrap();
  let mut bridge = Bridge::start_in(plugins.path(), &["lines"]);
  let hello = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  assert_eq!(
    hello["ok"]["component"],
    json!({ "name": "pact-plugin-lines", "version": "0.2.0" }),
    "{hello}"
  );
}

#[test]
fn it_exits_when_stdin_ends() {
  let mut bridge = Bridge::lines();
  drop(bridge.stdin.take());
  let started = Instant::now();
  loop {
    if let Some(status) = bridge.child.try_wait().unwrap() {
      assert!(status.success(), "{status}");
      break;
    }
    assert!(
      started.elapsed() < Duration::from_secs(10),
      "the bridge outlived its stdin"
    );
    std::thread::sleep(Duration::from_millis(20));
  }
}

#[test]
fn version_and_help_are_for_a_person() {
  let output = Command::new(env!("CARGO_BIN_EXE_janus-plugin-bridge"))
    .arg("--version")
    .output()
    .unwrap();
  assert!(output.status.success());
  assert_eq!(
    String::from_utf8_lossy(&output.stdout).trim(),
    format!("janus-plugin-bridge {}", env!("CARGO_PKG_VERSION"))
  );
}

/// A plugin directory of the test's own, linking each pinned plugin in the directory `JANUS_PACT_PLUGINS`
/// names, or `None` when this machine has none and is not CI. Only the Unix tests that need a plugin
/// process of its own use one.
///
/// The pinned directory is never written to: `Bridge::start_in` writes its fixtures into the directory it
/// is given, and the driver parses every manifest in a plugin directory, so a test rewriting one while
/// another test's bridge reads it fails that bridge (an empty manifest sends the driver to the plugin
/// index). A fixture's name is not linked, so it is written here rather than through the link.
#[cfg(unix)]
fn pinned_plugins() -> Option<tempfile::TempDir> {
  let pinned: std::path::PathBuf = match std::env::var_os("JANUS_PACT_PLUGINS") {
    Some(dir) => dir.into(),
    None if std::env::var_os("CI").is_some() => {
      panic!("JANUS_PACT_PLUGINS names no plugin directory, and CI is set")
    }
    None => {
      eprintln!("skipped: JANUS_PACT_PLUGINS names no directory of the pinned plugins");
      return None;
    }
  };
  let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugins");
  let own = tempfile::tempdir().unwrap();
  for entry in std::fs::read_dir(&pinned).unwrap() {
    let name = entry.unwrap().file_name();
    if name == "broken-0.1.0" || fixtures.join(&name).exists() {
      continue;
    }
    std::os::unix::fs::symlink(pinned.join(&name), own.path().join(&name)).unwrap();
  }
  Some(own)
}

/// ADR 0109 decision 6: a plugin the bridge cannot reach is the bridge failing, not the provider's body.
/// The call is answered `unavailable`, and the bridge leaves, so the engine's next call starts a new one.
#[cfg(unix)]
#[test]
fn a_plugin_that_cannot_be_reached_is_unavailable_and_the_bridge_leaves() {
  let Some(plugins) = pinned_plugins() else {
    return;
  };
  let mut bridge = Bridge::start_in(plugins.path(), &["csv", "0.1.0"]);
  let hello = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  assert!(hello.get("ok").is_some(), "{hello}");
  let argument = json!({
    "content-type": "text/csv",
    "expected": { "content": "a,1\n", "encoded": "text" },
    "plugin-configuration": { "interaction": { "csvHeaders": false }, "pact": {} }
  });
  let apply = |bridge: &mut Bridge| {
    bridge.call(
      "matcher/apply",
      json!({
        "action": "pact-plugin-csv:compare-contents",
        "values": [{ "content": "a,1\n", "encoded": "text" }],
        "config": { "arguments": [argument.clone()] }
      }),
    )
  };
  assert_eq!(apply(&mut bridge)["ok"]["results"][0], json!({ "status": "ok" }));

  // The plugin is the bridge's one child process.
  let children = Command::new("pgrep")
    .args(["-P", &bridge.child.id().to_string()])
    .output()
    .unwrap();
  let children = String::from_utf8_lossy(&children.stdout);
  let plugin = children.split_whitespace().next().expect("the plugin's process");
  assert!(
    Command::new("kill")
      .args(["-9", plugin])
      .status()
      .unwrap()
      .success()
  );
  std::thread::sleep(Duration::from_millis(200));

  let response = apply(&mut bridge);
  let error = &response["error"];
  assert_eq!(error["code"], "unavailable", "{response}");
  assert_eq!(error["category"], "component");
  assert_eq!(error["details"], json!({ "plugin": "csv", "version": "0.1.0" }));
  assert_eq!(
    error["chain"][0]["message"],
    "the pact plugin 'csv' version 0.1.0 could not be reached"
  );

  let started = Instant::now();
  loop {
    if let Some(status) = bridge.child.try_wait().unwrap() {
      assert!(!status.success(), "the bridge leaves as a failure: {status}");
      break;
    }
    assert!(
      started.elapsed() < Duration::from_secs(10),
      "the bridge stayed with its plugin gone"
    );
    std::thread::sleep(Duration::from_millis(20));
  }
}

/// The area calculator example, listening on a port of its own until it is dropped.
#[cfg(unix)]
struct AreaCalculator {
  child: Child,
  port: u16,
}

#[cfg(unix)]
impl AreaCalculator {
  fn start(args: &[&str]) -> AreaCalculator {
    let bridge = Path::new(env!("CARGO_BIN_EXE_janus-plugin-bridge"));
    let program = bridge
      .parent()
      .unwrap()
      .join("examples")
      .join(format!("area_calculator{}", std::env::consts::EXE_SUFFIX));
    let mut child = Command::new(&program)
      .args(args)
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .spawn()
      .unwrap_or_else(|err| panic!("{}: {err}", program.display()));
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
      .read_line(&mut line)
      .unwrap();
    let port = line
      .trim()
      .strip_prefix("listening on ")
      .and_then(|port| port.parse().ok())
      .unwrap_or_else(|| panic!("the area calculator said '{line}'"));
    AreaCalculator { child, port }
  }
}

#[cfg(unix)]
impl Drop for AreaCalculator {
  fn drop(&mut self) {
    drop(self.child.stdin.take());
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

/// ADR 0111, ADR 0114: a plugin's transport is a kind the bridge drives. The plugin prepares the request
/// from the pact, which is the one the engine's hooks may change. The send has the plugin make that request
/// and compare the answer, and its verdict is the reply, which the bridge's `verdict` action reads.
#[test]
#[cfg(unix)]
fn a_plugin_transport_prepares_its_request_and_replies_with_the_plugins_verdict() {
  let Some(plugins) = pinned_plugins() else {
    return;
  };
  let pact_file = Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures/pacts/grpc-consumer-go-area-calculator-provider.json");
  let mut pact: Value = serde_json::from_slice(&std::fs::read(pact_file).unwrap()).unwrap();
  pact["interactions"][0]["key"] = json!("area-1");

  for (answers, ok) in [("areas", true), ("nothing", false)] {
    let calculator = AreaCalculator::start(&["--answers", answers, "--requires", "authorization=Bearer t"]);
    let mut bridge = Bridge::start_in(plugins.path(), &["protobuf", "0.8.1"]);
    let hello = bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
    assert_eq!(
      hello["ok"]["contributes"]["transports"][0]["kind"], "grpc",
      "{hello}"
    );

    let started = bridge.call(
      "transport/start",
      json!({ "instance": "t-1", "kind": "grpc", "role": "drive",
              "options": { "base-url": format!("http://127.0.0.1:{}", calculator.port),
                           "headers": { "x-trace": "1" } } }),
    );
    assert_eq!(
      started["ok"]["endpoint"],
      json!({ "host": "127.0.0.1", "port": calculator.port }),
      "{started}"
    );
    let given = json!({ "request": {
      "pact": { "content": pact }, "key": { "content": "area-1" }, "provider-state": { "content": {} }
    } });
    let prepared = bridge.call("transport/prepare", json!({ "instance": "t-1", "parts": given }));
    let mut parts = prepared["ok"]["parts"].clone();
    let request = &parts["request"];
    let metadata = &request["metadata"]["content"];
    assert_eq!(
      metadata["request-path"], "/area_calculator.Calculator/calculateMulti",
      "{prepared}"
    );
    assert_eq!(metadata["x-trace"], "1", "the instance's headers are in it");
    assert_eq!(request["binary-metadata"], json!({ "content": {} }));
    assert_eq!(request["body"]["encoded"], "base64");
    assert_eq!(request["body"]["content-type"], "application/grpc");
    assert!(
      request.get("pact").is_none(),
      "what it is compared with is not in it"
    );

    // As prepared, the provider refuses it: there is no filter.
    let send = |bridge: &mut Bridge, parts: &Value| {
      bridge.call(
        "transport/send",
        json!({ "instance": "t-1", "await-reply": true, "parts": parts, "prepared-from": given }),
      )
    };
    let refused = send(&mut bridge, &parts);
    assert_ne!(
      refused["ok"]["reply"]["response"]["verdict"]["content"]["ok"],
      json!(true),
      "{refused}"
    );

    // With what a filter adds, it answers.
    parts["request"]["metadata"]["content"]["authorization"] = json!("Bearer t");
    let sent = send(&mut bridge, &parts);
    let output = sent["ok"]["output"].to_string();
    assert!(output.contains("calculateMulti"), "{sent}");
    let verdict = &sent["ok"]["reply"]["response"]["verdict"]["content"];
    assert_eq!(verdict["ok"], json!(ok), "{answers}: {sent}");

    let read = bridge.call(
      "matcher/apply",
      json!({ "action": "pact-plugin-protobuf:verdict", "values": [{ "content": verdict }] }),
    );
    let result = &read["ok"]["results"][0];
    if ok {
      assert_eq!(result, &json!({ "status": "ok" }), "{read}");
    } else {
      assert_eq!(result["status"], "error", "{read}");
      assert_eq!(
        result["mismatches"][0],
        json!({ "message": "Expected message 'AreaResponse' but was missing or empty", "at": "$" })
      );
    }
    assert_eq!(
      bridge.call("transport/stop", json!({ "instance": "t-1" }))["ok"],
      json!({})
    );
  }

  // It drives the plugin's transports, of the kinds the plugin has.
  let mut bridge = Bridge::start_in(plugins.path(), &["protobuf", "0.8.1"]);
  bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  let unknown = bridge.call(
    "transport/start",
    json!({ "instance": "t-2", "kind": "kafka", "role": "drive" }),
  );
  assert_eq!(unknown["error"]["code"], "invalid-config", "{unknown}");
  let unstarted = bridge.call("transport/send", json!({ "instance": "t-3", "parts": {} }));
  assert_eq!(unstarted["error"]["code"], "invalid-config", "{unstarted}");
}

/// The area calculator's messages, as far as these tests send them.
#[cfg(unix)]
mod calculator {
  #[derive(Clone, PartialEq, prost::Message)]
  pub struct Square {
    #[prost(float, tag = "1")]
    pub edge_length: f32,
  }
  #[derive(Clone, PartialEq, prost::Message)]
  pub struct Rectangle {
    #[prost(float, tag = "1")]
    pub length: f32,
    #[prost(float, tag = "2")]
    pub width: f32,
  }
  #[derive(Clone, PartialEq, prost::Message)]
  pub struct Shape {
    #[prost(message, optional, tag = "1")]
    pub square: Option<Square>,
    #[prost(message, optional, tag = "2")]
    pub rectangle: Option<Rectangle>,
  }
  #[derive(Clone, PartialEq, prost::Message)]
  pub struct Shapes {
    #[prost(message, repeated, tag = "1")]
    pub shapes: Vec<Shape>,
  }
  #[derive(Clone, PartialEq, prost::Message)]
  pub struct Areas {
    #[prost(float, repeated, tag = "1")]
    pub value: Vec<f32>,
  }

  /// `calculateMulti` of these shapes, called at `url`: the areas, or the gRPC status's code.
  pub fn multi(url: &str, shapes: Vec<Shape>) -> Result<Vec<f32>, tonic::Code> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
      let channel = tonic::transport::Endpoint::from_shared(url.to_string())
        .unwrap()
        .connect()
        .await
        .unwrap();
      let mut client = tonic::client::Grpc::new(channel);
      client.ready().await.unwrap();
      client
        .unary(
          tonic::Request::new(Shapes { shapes }),
          tonic::codegen::http::uri::PathAndQuery::from_static("/area_calculator.Calculator/calculateMulti"),
          tonic_prost::ProstCodec::<Shapes, Areas>::default(),
        )
        .await
        .map(|response| response.into_inner().value)
        .map_err(|status| status.code())
    })
  }
}

/// ADR 0117: a serve instance is the plugin's own mock, started with what it serves. It answers its
/// callers, and what it found is what `stop` replies with: nothing, a request that was never made, or a
/// mismatch, each read by the bridge's `verdict` action as a provider's is.
#[test]
#[cfg(unix)]
fn a_plugins_mock_is_started_with_what_it_serves_and_says_what_it_found_as_it_stops() {
  use calculator::{Rectangle, Shape, Square, multi};
  let Some(plugins) = pinned_plugins() else {
    return;
  };
  let pact_file = Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures/pacts/grpc-consumer-go-area-calculator-provider.json");
  let mut pact: Value = serde_json::from_slice(&std::fs::read(pact_file).unwrap()).unwrap();
  pact["interactions"][0]["key"] = json!("area-1");
  let exchange = |pact: &Value, key: &str| json!({ "request": { "pact": { "content": pact }, "key": { "content": key } } });
  // Another method of the service, as another test would have recorded it.
  let mut other = pact.clone();
  other["interactions"][0]["key"] = json!("area-2");
  other["interactions"][0]["pluginConfiguration"]["protobuf"]["service"] =
    json!(".area_calculator.Calculator/calculateOne");

  let mut bridge = Bridge::start_in(plugins.path(), &["protobuf", "0.8.1"]);
  bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  let mut started = 0;
  // What the mock found, once `calls` has been made of it.
  let mut found = |exchanges: Value, calls: &dyn Fn(&str)| {
    started += 1;
    let id = format!("t-{started}");
    let start = bridge.call(
      "transport/start",
      json!({ "instance": id, "kind": "grpc", "role": "serve", "exchanges": exchanges }),
    );
    let endpoint = &start["ok"]["endpoint"];
    assert_eq!(endpoint["host"], "127.0.0.1", "{start}");
    let url = format!("http://127.0.0.1:{}", endpoint["port"]);
    assert_eq!(endpoint["base-url"], json!(url), "{start}");
    calls(&url);
    let stopped = bridge.call("transport/stop", json!({ "instance": id }));
    let verdict = stopped["ok"]["reply"]["response"]["verdict"]["content"].clone();
    let read = bridge.call(
      "matcher/apply",
      json!({ "action": "pact-plugin-protobuf:verdict", "values": [{ "content": verdict }] }),
    );
    assert_eq!(
      read["ok"]["results"][0]["status"] == json!("ok"),
      verdict["ok"] == json!(true),
      "{stopped}: {read}"
    );
    verdict
  };

  let square = |edge_length| Shape {
    square: Some(Square { edge_length }),
    rectangle: None,
  };
  let rectangle = Shape {
    square: None,
    rectangle: Some(Rectangle {
      length: 8.0,
      width: 4.0,
    }),
  };
  let asked = || vec![rectangle.clone(), square(5.0)];
  let one = json!([exchange(&pact, "area-1")]);
  let ok = json!({ "ok": true, "mismatches": [], "errors": [] });

  assert_eq!(
    found(one.clone(), &|url| assert_eq!(
      multi(url, asked()),
      Ok(vec![12.0, 9.0])
    )),
    ok
  );

  let uncalled = found(one.clone(), &|_| {});
  assert_eq!(
    uncalled["errors"],
    json!(["Did not receive any requests for path '/area_calculator.Calculator/calculateMulti'"])
  );

  let mismatched = found(one.clone(), &|url| {
    assert_eq!(multi(url, asked()), Ok(vec![12.0, 9.0]));
    assert_eq!(
      multi(url, vec![square(5.0)]),
      Err(tonic::Code::FailedPrecondition)
    );
  });
  assert_eq!(mismatched["ok"], json!(false));
  assert!(
    mismatched["mismatches"].as_array().unwrap().contains(&json!({
      "message": "Expected repeated field 'shapes' to have 2 values but received 1 value",
      "at": "$.shapes"
    })),
    "{mismatched}"
  );

  // Both interactions are served by one mock, so the one that was not called fails it.
  let both = json!([exchange(&pact, "area-1"), exchange(&other, "area-2")]);
  let half = found(both, &|url| assert_eq!(multi(url, asked()), Ok(vec![12.0, 9.0])));
  assert_eq!(
    half["errors"],
    json!(["Did not receive any requests for path '/area_calculator.Calculator/calculateOne'"])
  );

  // The mock has gone, so there is nothing left to say.
  assert_eq!(
    bridge.call("transport/stop", json!({ "instance": "t-1" }))["ok"],
    json!({})
  );
  let nothing = bridge.call(
    "transport/start",
    json!({ "instance": "t-9", "kind": "grpc", "role": "serve" }),
  );
  assert_eq!(nothing["error"]["code"], "invalid-config", "{nothing}");
}

/// ADR 0117 decision 5: a plugin that forgets what its mock found once it is shut down, and one that says
/// its shutdown went well whatever it found (the pinned MATT plugin), are both asked first.
#[test]
#[cfg(unix)]
fn a_plugin_whose_shutdown_finds_nothing_is_still_asked_what_its_mock_found() {
  let Some(plugins) = pinned_plugins() else {
    return;
  };
  let mut bridge = Bridge::start_in(plugins.path(), &["matt", "0.1.1"]);
  bridge.call("component/hello", json!({ "component-protocol-versions": [1] }));
  // The plugin serves what it last configured, so the mock is in the process that configured it.
  let configured = bridge.call(
    "matcher/apply",
    json!({
      "action": "pact-plugin-matt:configure-contents",
      "values": [{ "content": { "request": { "body": "hellotcp" }, "response": { "body": "tcpworld" } } }],
      "config": { "arguments": [{ "content-type": "application/matt" }] }
    }),
  );
  assert_eq!(configured["ok"]["results"][0]["status"], "value", "{configured}");
  let contents = |text: &str| json!({ "contents": { "content": text, "contentType": "application/matt", "encoded": false } });
  let pact = json!({
    "consumer": { "name": "c" }, "provider": { "name": "p" },
    "interactions": [ {
      "type": "Synchronous/Messages", "description": "a MATT message", "key": "m-1", "transport": "matt",
      "request": contents("MATThellotcpMATT"), "response": [ contents("MATTtcpworldMATT") ]
    } ],
    "metadata": { "pactSpecification": { "version": "4.0" },
                  "plugins": [ { "name": "matt", "version": "0.1.1", "configuration": {} } ] }
  });
  for (sent, ok) in [("hellotcp", true), ("goodbye", false)] {
    let start = bridge.call(
      "transport/start",
      json!({ "instance": sent, "kind": "matt", "role": "serve", "options": { "host": "localhost" },
              "exchanges": [ { "request": { "pact": { "content": pact }, "key": { "content": "m-1" } } } ] }),
    );
    let port = start["ok"]["endpoint"]["port"]
      .as_u64()
      .unwrap_or_else(|| panic!("{start}"));
    // It answers the start before it listens.
    let mut stream = (0..100)
      .find_map(|_| {
        std::net::TcpStream::connect(("127.0.0.1", port as u16))
          .map_err(|_| std::thread::sleep(Duration::from_millis(20)))
          .ok()
      })
      .expect("the mock listens");
    writeln!(stream, "MATT{sent}MATT").unwrap();
    let mut answer = String::new();
    BufReader::new(&stream).read_line(&mut answer).unwrap();
    assert_eq!(answer, "MATTtcpworldMATT\n");
    std::thread::sleep(Duration::from_millis(100));

    let stopped = bridge.call("transport/stop", json!({ "instance": sent }));
    let verdict = &stopped["ok"]["reply"]["response"]["verdict"]["content"];
    assert_eq!(verdict["ok"], json!(ok), "{stopped}");
    if !ok {
      assert_eq!(
        verdict["mismatches"],
        json!([{ "message": "Expected 'hellotcp', but received 'goodbye'", "at": "$",
                 "expected": "hellotcp", "actual": "goodbye" }])
      );
    }
  }
}
