// Ported from pact-jvm at 1928f2247 (4.7.8), core/model (V4Pact.kt and V4HttpParts.kt); ADR 0070, ADR 0118.
package io.pact.janus.facade.core.model;

import io.pact.janus.facade.core.model.generators.Generators;
import io.pact.janus.facade.core.model.matchingrules.MatchingRulesImpl;
import io.pact.janus.facade.core.model.messaging.Message;
import io.pact.janus.facade.core.model.messaging.MessageContents;
import io.pact.janus.facade.internal.Calls;
import io.pact.janus.facade.internal.Headers;
import java.util.ArrayList;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

/**
 * pact-jvm's V4 interaction kinds. One built by {@code PactBuilder} holds the calls its contents are set up
 * with, and a message is filled with what the engine configured before its test is handed it.
 */
public abstract class V4Interaction implements Interaction {
  private final String description;
  private final List<ProviderState> providerStates;
  private final Calls plugins;
  private final Calls contents = new Calls();

  private V4Interaction(String description, List<ProviderState> providerStates, Calls plugins) {
    this.description = description;
    this.providerStates = providerStates;
    this.plugins = plugins;
  }

  @Override
  public String getDescription() {
    return description;
  }

  @Override
  public List<ProviderState> getProviderStates() {
    return providerStates;
  }

  public boolean isAsynchronousMessage() {
    return this instanceof AsynchronousMessage;
  }

  public boolean isSynchronousMessages() {
    return this instanceof SynchronousMessages;
  }

  public boolean isSynchronousRequestResponse() {
    return this instanceof SynchronousHttp;
  }

  /** The calls that set up its contents. Not API. */
  public Calls contents() {
    return contents;
  }

  /** Fills a message with what the engine configured, as {@code serve-variant} answers its parts. Not API. */
  public void configured(Map<String, Object> parts) {}

  /** The calls that begin it, then its states, its plugins and its contents. */
  List<Map<String, Object>> calls(Calls begun) {
    return begun.states(providerStates, "given", "given_with_params").all(plugins.list()).all(contents.list()).list();
  }

  @SuppressWarnings("unchecked")
  private static MessageContents configuredContents(Object part) {
    Map<String, Object> slots = part == null ? Map.of() : (Map<String, Object>) part;
    Map<String, Object> body = (Map<String, Object>) slots.get("body");
    Map<String, Object> metadata = (Map<String, Object>) slots.get("metadata");
    OptionalBody octets = body == null ? OptionalBody.missing()
        : OptionalBody.body(Base64.getDecoder().decode((String) body.get("content")), (String) body.get("content-type"));
    return new MessageContents(octets, metadata == null ? Map.of() : (Map<String, Object>) metadata.get("content"),
        new MatchingRulesImpl(), new Generators());
  }

  /** An HTTP interaction. Its contents are the engine's to set up, and are not handed to the test. */
  public static final class SynchronousHttp extends V4Interaction {
    private String method = "GET";
    private String path = "/";
    private int status = 200;
    private final Map<String, List<String>> query = new LinkedHashMap<>();
    private final Map<String, Map<String, List<String>>> headers =
        new LinkedHashMap<>(Map.of("request", Map.of(), "response", Map.of()));

    public SynchronousHttp(String description, Calls plugins) {
      super(description, new ArrayList<>(), plugins);
    }

    /** The values of {@code with} that are not contents, as pact-jvm sets each. It ignores any other. */
    public void updateProperties(Map<String, ?> values) {
      values.forEach((key, value) -> {
        switch (key) {
          case "request.method" -> method = String.valueOf(value);
          case "request.path" -> path = String.valueOf(value);
          case "request.query" -> addQuery(value);
          case "response.status" -> status = Integer.parseInt(String.valueOf(value));
          case "request.headers", "response.headers" -> replaceHeaders(key.substring(0, key.indexOf('.')), value);
          default -> { }
        }
      });
    }

    private void addQuery(Object value) {
      if (value instanceof Map<?, ?> map) {
        map.forEach((name, values) -> query.computeIfAbsent(name.toString(), k -> new ArrayList<>()).addAll(strings(values)));
      } else if (value instanceof String text) {
        query.putAll(Headers.queryStringToMap(text, true));
      } else {
        throw new IllegalArgumentException(value + " is not a valid value for query parameters");
      }
    }

    /** Replaces every header, the one that contents set up before it gave the part among them. */
    private void replaceHeaders(String part, Object value) {
      if (!(value instanceof Map<?, ?> map)) {
        throw new IllegalArgumentException(value + " is not a valid value for headers");
      }
      Map<String, List<String>> replaced = new TreeMap<>();
      map.forEach((name, values) -> replaced.put(name.toString(), strings(values)));
      headers.put(part, replaced);
      for (Map<String, Object> call : contents().list()) {
        if (part.equals(call.get("part")) && "interaction_contents".equals(call.get("call"))) {
          call.put("content_type_header", false);
        }
      }
    }

    private static List<String> strings(Object value) {
      return value instanceof List<?> list ? list.stream().map(String::valueOf).toList() : List.of(String.valueOf(value));
    }

    @Override
    public List<Map<String, Object>> calls(PactSpecVersion spec) {
      Calls calls = new Calls().call("upon_receiving", "description", getDescription())
          .call("with_request", "method", method, "path", path);
      new TreeMap<>(query).forEach((name, values) -> {
        for (int index = 0; index < values.size(); index++) {
          calls.call("with_query_parameter", "name", name, "index", index, "value", values.get(index));
        }
      });
      calls.call("response_status_v2", "status", Integer.toString(status));
      headers.forEach(calls::headers);
      return calls(calls);
    }
  }

  /** A V4 asynchronous message: a {@link Message} as a V4 pact holds it, its contents in one place. */
  public static final class AsynchronousMessage extends V4Interaction {
    private final Message message;
    private final boolean built;

    public AsynchronousMessage(Message message) {
      super(message.getDescription(), message.getProviderStates(), new Calls());
      this.message = message;
      this.built = true;
    }

    /** One whose contents the engine sets up. */
    public AsynchronousMessage(String description, Calls plugins) {
      super(description, new ArrayList<>(), plugins);
      this.message = new Message(description, getProviderStates());
      this.built = false;
    }

    /** The message itself. Not API. */
    public Message message() {
      return message;
    }

    public MessageContents getContents() {
      return new MessageContents(message.getContents(), message.getMetadata(), message.getMatchingRules(),
          message.getGenerators());
    }

    public Map<String, Object> getMetadata() {
      return message.getMetadata();
    }

    public byte[] contentsAsBytes() {
      return message.contentsAsBytes();
    }

    public String contentsAsString() {
      return message.contentsAsString();
    }

    @Override
    public void configured(Map<String, Object> parts) {
      if (!built) {
        MessageContents configured = configuredContents(parts.get("message"));
        message.setContents(configured.getContents());
        message.setMetadata(configured.getMetadata());
      }
    }

    @Override
    public List<Map<String, Object>> calls(PactSpecVersion spec) {
      return built ? message.calls(spec)
          : calls(new Calls().call("new_async_message", "description", getDescription()));
    }

    @Override
    public String toString() {
      return "AsynchronousMessage(" + message + ")";
    }
  }

  /** A V4 synchronous message: a request, and the messages it is answered with. A contract keeps the first. */
  public static final class SynchronousMessages extends V4Interaction {
    private MessageContents request = configuredContents(null);
    private final List<MessageContents> response = new ArrayList<>();

    public SynchronousMessages(String description, Calls plugins) {
      super(description, new ArrayList<>(), plugins);
    }

    public MessageContents getRequest() {
      return request;
    }

    public List<MessageContents> getResponse() {
      return response;
    }

    @Override
    public void configured(Map<String, Object> parts) {
      request = configuredContents(parts.get("request"));
      response.clear();
      if (parts.containsKey("message")) {
        response.add(configuredContents(parts.get("message")));
      }
    }

    @Override
    public List<Map<String, Object>> calls(PactSpecVersion spec) {
      return calls(new Calls().call("new_sync_message_interaction", "description", getDescription()));
    }

    @Override
    public String toString() {
      return "SynchronousMessages(description=" + getDescription() + ", request=" + request + ", response=" + response + ")";
    }
  }
}
