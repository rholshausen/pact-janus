package io.pact.janus.facade.plugins;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.node.ObjectNode;
import com.sun.net.httpserver.HttpServer;
import io.pact.janus.sdk.Engine;
import io.pact.janus.sdk.JanusOptions;
import io.pact.janus.sdk.VerificationFailedException;
import io.pact.janus.sdk.Verifier;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Stream;
import org.junit.jupiter.api.DynamicTest;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.TestFactory;

/**
 * S5.2f4's exit, on the contracts the other tests wrote (ADR 0118): each is what {@code janus upgrade} writes
 * from the pact pact-jvm 4.7.7 wrote running the same test, and the examples' verify through the bridge.
 */
@Tag("contracts")
class ContractsTest {
  private static final ObjectMapper JSON = new ObjectMapper();
  private static final Path CONTRACTS = Path.of(System.getProperty("pact.rootDir"));
  private static final Path PACTS = Path.of(System.getProperty("janus.facade.pacts"));

  @TestFactory
  Stream<DynamicTest> eachContractIsWhatUpgradeWritesFromPactJvmsPact() throws IOException {
    List<Path> pacts;
    try (Stream<Path> files = Files.list(PACTS)) {
      pacts = files.sorted().toList();
    }
    return pacts.stream().map(pact -> DynamicTest.dynamicTest(pact.getFileName().toString(), () -> {
      JsonNode recorded = JSON.readTree(
          CONTRACTS.resolve(pact.getFileName().toString().replace(".json", ".janus.json")).toFile());
      JsonNode upgraded = upgrade(pact);
      assertEquals(interactions(upgraded), interactions(recorded));
      assertEquals(upgraded.get("plugin-configurations"), recorded.get("plugin-configurations"));
    }));
  }

  private static JsonNode upgrade(Path pact) throws IOException {
    Map<String, Object> options = new LinkedHashMap<>();
    Engine.addPluginBridge(options);
    try (Engine engine = Engine.start(JanusOptions.defaults())) {
      Map<String, Object> answer = engine.send("upgrade/pact",
          Map.of("pact", JSON.readValue(pact.toFile(), Map.class), "options", options));
      return JSON.readTree((String) answer.get("contract-text"));
    }
  }

  /** Each interaction by its description, as text a difference can be read in. */
  private static Map<String, String> interactions(JsonNode contract) {
    Map<String, String> found = new TreeMap<>();
    for (JsonNode interaction : contract.get("interactions")) {
      for (JsonNode variant : interaction.at("/selection/variants")) {
        ObjectNode request = variant.at("/parts/request") instanceof ObjectNode node ? node : JSON.createObjectNode();
        if (request.at("/pact/content") instanceof ObjectNode pact) {
          // What only the library that wrote a pact decides, and no plugin reads: the interaction's key, the
          // test's name, the markup, and the pact's own versions.
          request.remove("key");
          ((ObjectNode) pact.get("metadata")).retain("plugins");
          ((ObjectNode) pact.at("/interactions/0")).remove(List.of("key", "comments", "interactionMarkup"));
        }
      }
      found.put(interaction.get("description").asText(), interaction.toPrettyString());
    }
    return found;
  }

  private static void verify(String url, String contract) {
    Verifier.forProvider(url).withPacts(List.of(CONTRACTS.resolve(contract))).verify();
  }

  @Test
  void theGrpcExamplesContractVerifiesThroughTheBridge() throws Exception {
    String contract = "grpc-consumer-jvm-area-calculator-provider.janus.json";
    try (Calculator calculator = new Calculator("areas")) {
      verify(calculator.url(), contract);
    }
    try (Calculator calculator = new Calculator("nothing")) {
      assertThrows(VerificationFailedException.class, () -> verify(calculator.url(), contract));
    }
  }

  @Test
  void theCsvExamplesContractVerifiesThroughTheBridge() throws Exception {
    verifyCsv("Name,100,2000-01-01\n");
    assertThrows(VerificationFailedException.class, () -> verifyCsv("Name,not a number,2000-01-01\n"));
  }

  private static void verifyCsv(String report) throws IOException {
    HttpServer server = HttpServer.create(new InetSocketAddress("127.0.0.1", 0), 0);
    server.createContext("/", exchange -> {
      exchange.getRequestBody().readAllBytes();
      boolean saving = exchange.getRequestMethod().equals("POST");
      boolean headed = exchange.getRequestURI().getPath().startsWith("/reports/headers/");
      // The plugin puts the columns it was given by name in order.
      byte[] body = (headed ? "Date,Name,Number\n2000-01-01,Name,100\n" : report).getBytes(StandardCharsets.UTF_8);
      exchange.getResponseHeaders().add("Content-Type", "text/csv; charset=UTF-8");
      exchange.sendResponseHeaders(saving ? 201 : 200, saving ? -1 : body.length);
      if (!saving) {
        exchange.getResponseBody().write(body);
      }
      exchange.close();
    });
    server.start();
    try {
      verify("http://127.0.0.1:" + server.getAddress().getPort(), "CsvClient-CsvServer.janus.json");
    } finally {
      server.stop(0);
    }
  }

  /** The bridge's area calculator, on a port of its own. It exits when its standard input ends. */
  private static final class Calculator implements AutoCloseable {
    private final Process process;
    private final String port;

    Calculator(String answers) throws IOException {
      process = new ProcessBuilder(System.getenv("JANUS_AREA_CALCULATOR"), "--answers", answers)
          .redirectError(ProcessBuilder.Redirect.INHERIT).start();
      port = new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8)).readLine()
          .replace("listening on ", "");
    }

    String url() {
      return "http://127.0.0.1:" + port;
    }

    @Override
    public void close() {
      process.destroy();
    }
  }
}
