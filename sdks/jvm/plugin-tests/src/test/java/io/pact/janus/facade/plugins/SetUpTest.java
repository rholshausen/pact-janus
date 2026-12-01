package io.pact.janus.facade.plugins;

import static io.pact.janus.facade.consumer.dsl.PactBuilder.filePath;
import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;

import io.pact.janus.facade.consumer.MockServer;
import io.pact.janus.facade.consumer.dsl.PactBuilder;
import io.pact.janus.facade.consumer.dsl.PactDslJsonBody;
import io.pact.janus.facade.consumer.junit5.PactConsumerTestExt;
import io.pact.janus.facade.consumer.junit5.PactTestFor;
import io.pact.janus.facade.consumer.junit5.ProviderType;
import io.pact.janus.facade.core.model.PactSpecVersion;
import io.pact.janus.facade.core.model.V4Interaction;
import io.pact.janus.facade.core.model.V4Pact;
import io.pact.janus.facade.core.model.annotations.Pact;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.util.HexFormat;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;

/**
 * Where pact-jvm's set-up of a plugin's contents differs from the FFI's (ADR 0118). pact-jvm 4.7.7 passes
 * this test with its imports changed back, and wrote the pacts in {@code src/test/resources/pact-jvm}.
 */
@ExtendWith(PactConsumerTestExt.class)
class SetUpTest {
  private static final HttpClient CLIENT = HttpClient.newHttpClient();

  private static HttpResponse<String> send(HttpRequest.Builder request) throws Exception {
    return CLIENT.send(request.build(), HttpResponse.BodyHandlers.ofString());
  }

  /** Each body is configured differently, and the headers replace the one the request's contents added. */
  @Pact(consumer = "both-consumer", provider = "both-provider")
  V4Pact bothBodies(PactBuilder builder) {
    return builder.usingPlugin("csv").given("a report", Map.of("id", 1)).expectsToReceive("both bodies", "").with(Map.of(
        "request.method", "POST", "request.path", "/both",
        "request.headers", Map.of("X-Trace", List.of("a", "b")),
        "request.query", Map.of("page", "1", "tag", List.of("x", "y")),
        "request.contents", Map.of("pact:content-type", "text/csv", "csvHeaders", true, "column:Name", "matching(type,'Name')"),
        "response.status", "201",
        "response.contents", Map.of("pact:content-type", "text/csv", "csvHeaders", false, "column:1", "matching(type,'Other')")))
        .toPact();
  }

  @Test
  @PactTestFor(pactMethod = "bothBodies")
  void comparesEachBodyWithItsOwnConfiguration(MockServer mock) throws Exception {
    HttpResponse<String> answer = send(HttpRequest.newBuilder(URI.create(mock.getUrl() + "/both?page=1&tag=x&tag=y"))
        // With no header to compare, the body's type is, its parameters included, where pact-jvm leaves them out.
        .header("X-Trace", "a").header("X-Trace", "b").header("Content-Type", "text/csv; charset=UTF-8")
        .POST(HttpRequest.BodyPublishers.ofString("Name\nSomebody\n")));
    assertEquals(201, answer.statusCode());
    assertEquals("text/csv; charset=UTF-8", answer.headers().firstValue("content-type").orElse(null));
    assertEquals("Other\n", answer.body());
  }

  /** Types no plugin claims, contents with no type, and a body with rules of its own. */
  @Pact(consumer = "core-consumer", provider = "core-provider")
  V4Pact coreBodies(PactBuilder builder) {
    return builder.usingPlugin("csv")
        .expectsToReceive("a JSON request, and contents with no type", "core/transport/http").with(Map.of(
            "request.method", "POST", "request.path", "/core",
            "request.contents", Map.of("pact:content-type", "application/json", "body", Map.of("b", 1, "a", 2)),
            "response.contents", Map.of("z", "document", "a", true)))
        .expectsToReceive("text", "transport/http").with(Map.of("request.path", "/text", "response.contents", "some text"))
        .expectsToReceive("typed text", "http").with(Map.of("request.path", "/typed",
            "response.contents", Map.of("pact:content-type", "text/plain", "body", "typed")))
        .expectsToReceive("a body with its own rules", "core/interaction/request-response").with(Map.of(
            "request.path", "/rules",
            "response.contents", Map.of("pact:content-type", "application/json",
                "body", new PactDslJsonBody().stringType("name", "Ann").integerType("age", 3))))
        .toPact();
  }

  @Test
  @PactTestFor(pactMethod = "coreBodies")
  void readsACoreTypeAsPactJvmDoes(MockServer mock) throws Exception {
    HttpResponse<String> core = send(HttpRequest.newBuilder(URI.create(mock.getUrl() + "/core"))
        .header("Content-Type", "application/json").POST(HttpRequest.BodyPublishers.ofString("{\"a\":2,\"b\":1}")));
    assertEquals("{\"a\":true,\"z\":\"document\"}", core.body());
    assertEquals("some text", send(HttpRequest.newBuilder(URI.create(mock.getUrl() + "/text"))).body());
    assertEquals("typed", send(HttpRequest.newBuilder(URI.create(mock.getUrl() + "/typed"))).body());
    assertEquals("{\"age\":3,\"name\":\"Ann\"}", send(HttpRequest.newBuilder(URI.create(mock.getUrl() + "/rules"))).body());
  }

  @Pact(consumer = "message-consumer", provider = "message-provider")
  V4Pact aMessage(PactBuilder builder) {
    return builder.usingPlugin("protobuf", "0.8.1").given("a state", "id", 1)
        .expectsToReceive("a shape", "core/interaction/message").with(() -> Map.of("message.contents", Map.of(
            "pact:proto", filePath("../proto/area_calculator.proto"),
            "pact:message-type", "Rectangle",
            "pact:content-type", "application/protobuf",
            "length", "matching(number, 3)", "width", "matching(number, 4)")))
        .toPact();
  }

  @Test
  @PactTestFor(pactMethod = "aMessage", providerType = ProviderType.ASYNCH, pactVersion = PactSpecVersion.V4)
  void handsATestThePluginsMessage(V4Interaction.AsynchronousMessage message, V4Pact pact) {
    assertArrayEquals(HexFormat.of().parseHex("0d000040401500008040"), message.getContents().getContents().getValue());
    assertEquals("application/protobuf;message=.area_calculator.Rectangle",
        String.valueOf(message.getContents().getMetadata().get("contentType")));
    assertEquals(1, pact.getInteractions().size());
  }

  @Pact(consumer = "plain-consumer", provider = "plain-provider")
  V4Pact aCall(PactBuilder builder) {
    return builder.usingPlugin("protobuf").expectsToReceive("a call with no mock", "core/interaction/synchronous-message")
        .with(Map.of(
            "pact:proto", filePath("../proto/area_calculator.proto"),
            "pact:content-type", "application/grpc",
            "pact:proto-service", "Calculator/calculateOne",
            "request", Map.of("rectangle", Map.of("length", "matching(number, 3)", "width", "matching(number, 4)")),
            "response", List.of(Map.of("value", "matching(number, 12)"))))
        .toPact();
  }

  @Test
  @PactTestFor(pactMethod = "aCall", providerType = ProviderType.SYNCH_MESSAGE, pactVersion = PactSpecVersion.V4)
  void handsATestBothHalvesOfACall(V4Interaction.SynchronousMessages call) {
    assertArrayEquals(HexFormat.of().parseHex("120a0d000040401500008040"), call.getRequest().getContents().getValue());
    assertEquals(1, call.getResponse().size());
    assertArrayEquals(HexFormat.of().parseHex("0a0400004041"), call.getResponse().get(0).getContents().getValue());
  }
}
