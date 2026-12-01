package io.pact.janus.facade.plugins;

import static io.pact.janus.facade.consumer.dsl.PactBuilder.filePath;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.platform.engine.discovery.DiscoverySelectors.selectMethod;

import area_calculator.AreaCalculator;
import area_calculator.CalculatorGrpc;
import io.grpc.ManagedChannel;
import io.grpc.ManagedChannelBuilder;
import io.grpc.StatusRuntimeException;
import io.pact.janus.facade.consumer.MockServer;
import io.pact.janus.facade.consumer.dsl.PactBuilder;
import io.pact.janus.facade.consumer.junit.MockServerConfig;
import io.pact.janus.facade.consumer.junit.TransportConfigurationEntry;
import io.pact.janus.facade.consumer.junit5.PactConsumerTestExt;
import io.pact.janus.facade.consumer.junit5.PactTestFor;
import io.pact.janus.facade.consumer.junit5.ProviderType;
import io.pact.janus.facade.consumer.model.MockServerImplementation;
import io.pact.janus.facade.core.model.PactSpecVersion;
import io.pact.janus.facade.core.model.V4Pact;
import io.pact.janus.facade.core.model.annotations.Pact;
import io.pact.janus.facade.core.model.annotations.PactDirectory;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.junit.platform.testkit.engine.EngineTestKit;
import org.junit.platform.testkit.engine.Events;

/**
 * Tests that fail, and what each says (ADR 0117, ADR 0118). Each but {@code mattMismatch} fails on pact-jvm
 * 4.7.7 too, which passes that one and writes its pact, since MATT's shutdown says all is well.
 */
class FailuresTest {
  static final String DIRECTORY = "../../../build/failures";

  /** What the subject's test failed with, and that it wrote no contract. */
  private static String failure(String method, Class<?>... parameters) throws IOException {
    String names = Stream.of(parameters).map(Class::getName).collect(Collectors.joining(","));
    Events tests = EngineTestKit.engine("junit-jupiter").selectors(selectMethod(Subjects.class, method, names))
        .execute().testEvents();
    tests.assertStatistics(stats -> stats.started(1).failed(1));
    Path written = Path.of(DIRECTORY, method + "-consumer-" + method + "-provider.janus.json");
    assertFalse(Files.exists(written), "no contract is written");
    Throwable failure = tests.failed().stream().findFirst().orElseThrow()
        .getRequiredPayload(org.junit.platform.engine.TestExecutionResult.class).getThrowable().orElseThrow();
    return failure.getClass().getSimpleName() + ": " + failure.getMessage();
  }

  @Test
  void aCallThePluginDoesNotMatchFailsWithWhatThePluginFound() throws IOException {
    String said = failure("mismatch", MockServer.class);
    assertTrue(said.contains("The following mismatched requests occurred"), said);
    assertTrue(said.contains("($.square): Expected field 'square' to be missing, but received a value for it"), said);
  }

  @Test
  void aMethodThatIsNeverCalledFailsTheTestNamingIt() throws IOException {
    String said = failure("uncalled", MockServer.class);
    assertTrue(said.contains("Did not receive any requests for path '/area_calculator.Calculator/calculateOne'"), said);
  }

  @Test
  void aTestThatThrowsFailsWithItsOwnError() throws IOException {
    assertEquals("IllegalStateException: the test's own error", failure("throwing", MockServer.class));
  }

  @Test
  void aMattMismatchFailsThoughItsShutdownSaysAllWasWell() throws IOException {
    String said = failure("mattMismatch", MockServer.class);
    assertTrue(said.contains("Expected 'hellotcp', but received 'goodbye'"), said);
  }

  @Test
  void whatThePluginRefusesFailsTheTest() throws IOException {
    String said = failure("refused", MockServer.class);
    assertTrue(said.contains("Expected a comma"), said);
  }

  @Test
  void anHttpInteractionOnAPluginsMockIsRefusedByName() throws IOException {
    String said = failure("mixed", MockServer.class);
    assertTrue(said.startsWith("Refused") && said.contains("'over HTTP' is an HTTP interaction"), said);
  }

  @Test
  void aPluginMockWithNoRegistryEntryIsRefusedByName() throws IOException {
    String said = failure("unnamed", MockServer.class);
    assertTrue(said.contains("needs a registryEntry"), said);
  }

  @Test
  void anInteractionTypeNothingKnowsIsRefusedByName() {
    PactBuilder builder = new PactBuilder();
    for (String type : List.of("core/interaction/kafka", "core/interaction/http", "grpc")) {
      RuntimeException refused = org.junit.jupiter.api.Assertions.assertThrows(RuntimeException.class,
          () -> builder.expectsToReceive("x", type));
      assertEquals("No interaction type of '" + type + "' was found in the catalogue", refused.getMessage());
    }
    IllegalArgumentException early = org.junit.jupiter.api.Assertions.assertThrows(IllegalArgumentException.class,
        () -> builder.with(Map.of()));
    assertEquals("'with' must be preceded by 'expectsToReceive'", early.getMessage());
  }

  @Tag("subject")
  @ExtendWith(PactConsumerTestExt.class)
  @PactDirectory(DIRECTORY)
  @PactTestFor(providerType = ProviderType.SYNCH_MESSAGE, pactVersion = PactSpecVersion.V4)
  static class Subjects {
    private static final String CALL = "core/interaction/synchronous-message";

    private static Map<String, Object> calculateOne() {
      return Map.of(
          "pact:proto", filePath("../proto/area_calculator.proto"),
          "pact:content-type", "application/grpc",
          "pact:proto-service", "Calculator/calculateOne",
          "request", Map.of("rectangle", Map.of("length", "matching(number, 3)", "width", "matching(number, 4)")),
          "response", List.of(Map.of("value", "matching(number, 12)")));
    }

    @Pact(consumer = "mismatch-consumer", provider = "mismatch-provider")
    V4Pact mismatchPact(PactBuilder builder) {
      return builder.usingPlugin("protobuf").expectsToReceive("a call", CALL).with(calculateOne()).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "mismatchPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin, registryEntry = "protobuf/transport/grpc",
        transportConfig = @TransportConfigurationEntry(key = "some", value = "thing"))
    void mismatch(MockServer mock) {
      ManagedChannel channel = ManagedChannelBuilder.forTarget("127.0.0.1:" + mock.getPort()).usePlaintext().build();
      try {
        CalculatorGrpc.newBlockingStub(channel).calculateOne(AreaCalculator.ShapeMessage.newBuilder()
            .setSquare(AreaCalculator.Square.newBuilder().setEdgeLength(5)).build());
      } catch (StatusRuntimeException expected) {
        // The mock refuses it, and a client may not look.
      } finally {
        channel.shutdownNow();
      }
    }

    @Pact(consumer = "uncalled-consumer", provider = "uncalled-provider")
    V4Pact uncalledPact(PactBuilder builder) {
      return builder.usingPlugin("protobuf").expectsToReceive("a call", CALL).with(calculateOne()).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "uncalledPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin, registryEntry = "grpc")
    void uncalled(MockServer mock) {}

    @Pact(consumer = "throwing-consumer", provider = "throwing-provider")
    V4Pact throwingPact(PactBuilder builder) {
      return builder.usingPlugin("protobuf").expectsToReceive("a call", CALL).with(calculateOne()).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "throwingPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin, registryEntry = "protobuf/transport/grpc")
    void throwing(MockServer mock) {
      throw new IllegalStateException("the test's own error");
    }

    @Pact(consumer = "mattMismatch-consumer", provider = "mattMismatch-provider")
    V4Pact mattPact(PactBuilder builder) {
      return builder.usingPlugin("matt", "0.1.1").expectsToReceive("a MATT call", CALL).with(Map.of(
          "pact:content-type", "application/matt",
          "request", Map.of("body", "hellotcp"), "response", Map.of("body", "tcpworld"))).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "mattPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin, registryEntry = "matt/transport/matt")
    void mattMismatch(MockServer mock) throws Exception {
      // The plugin answers that its mock has started just before it listens.
      Thread.sleep(300);
      try (Socket socket = new Socket("127.0.0.1", mock.getPort())) {
        socket.getOutputStream().write("MATTgoodbyeMATT\n".getBytes(StandardCharsets.UTF_8));
        assertEquals("MATTtcpworldMATT", new BufferedReader(new InputStreamReader(socket.getInputStream())).readLine());
      }
    }

    @Pact(consumer = "refused-consumer", provider = "refused-provider")
    V4Pact refusedPact(PactBuilder builder) {
      return builder.usingPlugin("csv").expectsToReceive("a report", "").with(Map.of(
          "response.contents", Map.of("pact:content-type", "text/csv", "column:1", "matching(nonsense"))).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "refusedPact", providerType = ProviderType.SYNCH)
    void refused(MockServer mock) {}

    @Pact(consumer = "mixed-consumer", provider = "mixed-provider")
    V4Pact mixedPact(PactBuilder builder) {
      return builder.usingPlugin("protobuf").expectsToReceive("a call", CALL).with(calculateOne())
          .expectsToReceive("over HTTP", "").with(Map.of("request.path", "/")).toPact();
    }

    @Test
    @PactTestFor(pactMethod = "mixedPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin, registryEntry = "protobuf/transport/grpc")
    void mixed(MockServer mock) {}

    @Test
    @PactTestFor(pactMethod = "mixedPact")
    @MockServerConfig(implementation = MockServerImplementation.Plugin)
    void unnamed(MockServer mock) {}
  }
}
