package io.pact.janus.facade.internal;

import io.pact.janus.bindings.protocol.v1.Vocabulary.RequestFrameOp;
import io.pact.janus.facade.consumer.MockServer;
import io.pact.janus.facade.core.model.BasePact;
import io.pact.janus.facade.core.model.Interaction;
import io.pact.janus.facade.core.model.PactSpecVersion;
import io.pact.janus.facade.core.model.RequestResponseInteraction;
import io.pact.janus.facade.core.model.V4Interaction;
import io.pact.janus.facade.core.model.messaging.Message;
import io.pact.janus.sdk.Engine;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * One provider's pact in one test, over one engine session (ADR 0070 decision 5): every interaction
 * added and its one variant armed, through an HTTP transport for an HTTP pact or a plugin's own mock
 * (ADR 0118 decision 6), or handed over as a message for a message pact; then each variant's verdict reported and the contract merged into its
 * file. Not API.
 */
public final class ProviderSession implements MockServer {
  private record Armed(String handle, String variant, String description) {}

  /** The mock a provider's test runs against: the HTTP one, or {@code hosted}, a plugin's own. */
  public record Mock(String transport, boolean hosted, Map<String, Object> options) {}

  private final Engine engine;
  private final BasePact pact;
  private final PactSpecVersion spec;
  private final String session;
  private final List<Armed> armed = new ArrayList<>();
  private final List<Message> messages = new ArrayList<>();
  private String url;
  private int port;

  /**
   * Adds {@code pact}'s interactions and arms them on {@code mock}, when there is one. A plugin's own is
   * started once they all are, since it is given what it serves as it starts (ADR 0117).
   */
  public ProviderSession(Engine engine, BasePact pact, PactSpecVersion spec, Mock mock) {
    this.engine = engine;
    this.pact = pact;
    this.spec = spec;
    Map<String, Object> config = new LinkedHashMap<>();
    config.put("consumer", Map.of("name", pact.getConsumer().getName()));
    config.put("provider", Map.of("name", pact.getProvider().getName()));
    Engine.addPluginBridge(config);
    session = (String) engine.send(RequestFrameOp.CONSUMER_SESSION_CREATE, Map.of("config", config)).get("session");
    if (mock != null && !mock.hosted()) {
      start(mock);
    }
    for (Interaction interaction : pact.getInteractions()) {
      arm(interaction, mock != null && mock.hosted() ? mock.transport() : null);
    }
    if (mock != null && mock.hosted()) {
      start(mock);
    }
  }

  private void start(Mock mock) {
    Map<String, Object> start = new LinkedHashMap<>();
    start.put("session", session);
    start.put("transport", mock.transport());
    if (!mock.options().isEmpty()) {
      start.put("options", mock.options());
    }
    @SuppressWarnings("unchecked")
    Map<String, Object> endpoint = (Map<String, Object>) engine.send(RequestFrameOp.CONSUMER_SESSION_START_TRANSPORT,
        start).get("endpoint");
    port = ((Number) endpoint.get("port")).intValue();
    url = String.valueOf(endpoint.get("base-url"));
  }

  /** {@code hosted} is the transport of the plugin's mock that serves the interaction, when one does. */
  @SuppressWarnings("unchecked")
  private void arm(Interaction interaction, String hosted) {
    String name = "'" + interaction.getDescription() + "'";
    List<Map<String, Object>> calls = interaction.calls(spec);
    if (hosted != null) {
      if (interaction instanceof RequestResponseInteraction || interaction instanceof V4Interaction.SynchronousHttp) {
        throw new Refused(name + " is an HTTP interaction, and a plugin's '" + hosted + "' mock serves this provider's "
            + "pact: pact-jvm would write it untested, over that transport. Put it in a pact of its own");
      }
      calls = new Calls().all(calls).call("create_mock_server_for_transport", "transport", hosted).list();
    }
    Map<String, Object> steps = Map.of("specification", spec.forEngine(), "steps", calls);
    Map<String, Object> added = engine.send(RequestFrameOp.CONSUMER_SESSION_ADD_PACT_INTERACTION,
        Map.of("session", session, "pact", steps));
    String handle = (String) added.get("handle");
    for (Map<String, Object> finding : (List<Map<String, Object>>) added.getOrDefault("findings", List.of())) {
      if ("lossy".equals(finding.get("kind"))) {
        System.err.println("pact-janus: " + name + " " + finding.get("path") + ": " + finding.get("message"));
      }
    }
    // A converted interaction's one variant is its example, `base`, as an upgraded pact's is (ADR 0066 decision 4).
    List<Map<String, Object>> variants = (List<Map<String, Object>>) engine.send(RequestFrameOp.CONSUMER_SESSION_VARIANTS,
        Map.of("session", session, "handle", handle)).get("variants");
    String variant = variants.isEmpty() ? "base" : (String) variants.get(0).get("id");
    Map<String, Object> served = engine.send(RequestFrameOp.CONSUMER_SESSION_SERVE_VARIANT,
        Map.of("session", session, "handle", handle, "variant", variant));
    if (interaction instanceof V4Interaction v4 && served.get("parts") != null) {
      v4.configured((Map<String, Object>) served.get("parts"));
    }
    if (interaction instanceof V4Interaction.AsynchronousMessage asynchronous) {
      messages.add(asynchronous.message());
    } else if (interaction instanceof Message message) {
      if (served.get("parts") == null) {
        throw new IllegalStateException(name + ": the engine handed over no message, so it is older than ADR 0067's");
      }
      // pact-jvm hands a test the message as its builder built it, with its examples and its values'
      // own types, so the facade does too; serving it is what records it exercised (ADR 0070 decision 5).
      messages.add(message);
    }
    armed.add(new Armed(handle, variant, interaction.getDescription()));
  }

  public BasePact getPact() {
    return pact;
  }

  public List<Message> getMessages() {
    return messages;
  }

  @Override
  public String getUrl() {
    return url;
  }

  @Override
  public int getPort() {
    return port;
  }

  /**
   * Reports the test's verdict for every armed variant and merges the contract into {@code directory}.
   * Answers what the mock found wanting, as pact-jvm says it, or nothing when the provider's part passed.
   */
  @SuppressWarnings("unchecked")
  public List<String> finish(Throwable failure, Path directory) {
    List<String> notReceived = new ArrayList<>();
    List<String> mismatched = new ArrayList<>();
    for (Armed one : armed) {
      Map<String, Object> report = new LinkedHashMap<>();
      report.put("session", session);
      report.put("handle", one.handle());
      report.put("variant", one.variant());
      report.put("status", failure == null ? "passed" : "failed");
      if (failure != null) {
        report.put("reason", String.valueOf(failure.getMessage()));
      }
      Map<String, Object> result = (Map<String, Object>) engine.send(RequestFrameOp.CONSUMER_SESSION_REPORT_VARIANT,
          report).get("result");
      // A failed test's report decides its status, and `exercised` still says nothing called it.
      if ("not-exercised".equals(result.get("status")) || Boolean.FALSE.equals(result.get("exercised"))) {
        notReceived.add(one.description());
      }
      for (Map<String, Object> mismatch : (List<Map<String, Object>>) result.getOrDefault("mismatches", List.of())) {
        Object path = mismatch.get("path");
        // `at` is a plugin's own place for what it found there, as the engine's report writes it.
        String at = mismatch.get("at") == null ? "" : " (" + mismatch.get("at") + ")";
        mismatched.add(one.description() + ": " + (path == null ? "" : path + at + ": ") + mismatch.get("message"));
      }
    }
    Path file = directory.resolve(pact.getConsumer().getName() + "-" + pact.getProvider().getName() + ".janus.json");
    Map<String, Object> finalised = engine.send(RequestFrameOp.CONSUMER_SESSION_FINALISE,
        Map.of("session", session, "write", Map.of("path", file.toAbsolutePath().toString(), "mode", "merge")));
    List<String> problems = new ArrayList<>();
    if (!mismatched.isEmpty()) {
      problems.add("The following mismatched requests occurred:\n" + String.join("\n", mismatched));
    }
    if (!notReceived.isEmpty()) {
      problems.add("The following requests were not received:\n" + String.join("\n", notReceived));
    }
    if (problems.isEmpty() && failure == null && finalised.get("written") == null) {
      problems.add("The engine withheld the contract with " + pact.getProvider().getName() + ": "
          + Json.write(finalised.getOrDefault("results", List.of())));
    }
    return problems;
  }
}
