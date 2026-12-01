// Ported from pact-jvm at 1928f2247 (4.7.8), consumer/.../dsl/PactBuilder.kt and BuilderUtils.kt; ADR 0118.
package io.pact.janus.facade.consumer.dsl;

import io.pact.janus.facade.consumer.ConsumerPactBuilder;
import io.pact.janus.facade.consumer.MessagePactBuilder;
import io.pact.janus.facade.core.model.Consumer;
import io.pact.janus.facade.core.model.OptionalBody;
import io.pact.janus.facade.core.model.PactSpecVersion;
import io.pact.janus.facade.core.model.Provider;
import io.pact.janus.facade.core.model.ProviderState;
import io.pact.janus.facade.core.model.V4Interaction;
import io.pact.janus.facade.core.model.V4Pact;
import io.pact.janus.facade.core.model.matchingrules.MatchingRulesImpl;
import io.pact.janus.facade.internal.Calls;
import io.pact.janus.facade.internal.Json;
import io.pact.janus.facade.internal.Refused;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * pact-jvm's V4 builder, as a plugin's test uses it (ADR 0118): the engine has the plugin configure what
 * {@code with} is given when the test's interactions are added, and fills a message then. The
 * {@code expectsToReceive…Interaction} builders are staged plan S2.5d's.
 */
public class PactBuilder {
  private static final String CONTENT_TYPE = "pact:content-type";

  /** pact-jvm's catalogue of the interactions it knows, in its order; a type is any trailing part of a key. */
  private static final List<String> TYPES = List.of("core/transport/http", "core/transport/https",
      "core/interaction/request-response", "core/interaction/message", "core/interaction/synchronous-message");

  private final String consumer;
  private final String provider;
  private PactSpecVersion pactVersion;
  /** Each plugin's `using_plugin` call, which every interaction of the pact makes. */
  private final Calls plugins = new Calls();
  private final List<V4Interaction> interactions = new ArrayList<>();
  private final List<ProviderState> providerStates = new ArrayList<>();
  private V4Interaction currentInteraction;

  public PactBuilder() {
    this("consumer", "provider", PactSpecVersion.V4);
  }

  public PactBuilder(String consumer, String provider, PactSpecVersion pactVersion) {
    this.consumer = consumer;
    this.provider = provider;
    this.pactVersion = pactVersion;
  }

  public PactDslWithProvider usingLegacyDsl() {
    return new PactDslWithProvider(new ConsumerPactBuilder(consumer), provider, pactVersion);
  }

  public MessagePactBuilder usingLegacyMessageDsl() {
    return new MessagePactBuilder(pactVersion).consumer(consumer).hasPactWith(provider);
  }

  public void pactSpecVersion(PactSpecVersion version) {
    pactVersion = version;
  }

  /** Uses the newest installed version of the plugin. */
  public PactBuilder usingPlugin(String name) {
    return usingPlugin(name, null);
  }

  /** The engine loads the plugin when the test's interactions are added, and refuses one it cannot load then. */
  public PactBuilder usingPlugin(String name, String version) {
    plugins.call("using_plugin", "plugin", name, "version", version);
    return this;
  }

  public PactBuilder given(String state) {
    return given(state, Map.of());
  }

  public PactBuilder given(String state, Map<String, ?> params) {
    (currentInteraction == null ? providerStates : currentInteraction.getProviderStates())
        .add(new ProviderState(state, params));
    return this;
  }

  public PactBuilder given(String state, String firstKey, Object firstValue, Object... paramsKeyValuePair) {
    if (paramsKeyValuePair.length % 2 != 0) {
      throw new IllegalArgumentException("Pairs of key value should be provided, but there is one key without value.");
    }
    Map<String, Object> params = new LinkedHashMap<>();
    params.put(firstKey, firstValue);
    for (int i = 0; i < paramsKeyValuePair.length; i += 2) {
      params.put(paramsKeyValuePair[i].toString(), paramsKeyValuePair[i + 1]);
    }
    return given(state, params);
  }

  public PactBuilder expectsToReceive(String description, String interactionType) {
    return expectsToReceive(description, interactionType, null);
  }

  /** {@code key} is accepted and has no effect: a contract's interactions have none. */
  public PactBuilder expectsToReceive(String description, String interactionType, String key) {
    String type = interactionType.isEmpty() ? TYPES.get(0) : interactionType;
    String found = TYPES.stream().filter(known -> known.equals(type) || known.endsWith("/" + type)).findFirst()
        .orElseThrow(() -> new Refused("No interaction type of '" + interactionType + "' was found in the catalogue"));
    add();
    currentInteraction = switch (found) {
      case "core/interaction/message" -> new V4Interaction.AsynchronousMessage(description, plugins);
      case "core/interaction/synchronous-message" -> new V4Interaction.SynchronousMessages(description, plugins);
      default -> new V4Interaction.SynchronousHttp(description, plugins);
    };
    currentInteraction.getProviderStates().addAll(providerStates);
    providerStates.clear();
    return this;
  }

  /** The interaction's values. What a plugin takes is for its documentation to say. */
  public PactBuilder with(Map<String, ?> values) {
    if (currentInteraction == null) {
      throw new IllegalArgumentException("'with' must be preceded by 'expectsToReceive'");
    }
    if (currentInteraction instanceof V4Interaction.SynchronousHttp http) {
      for (String part : List.of("request", "response")) {
        if (values.containsKey(part + ".contents")) {
          setupContents(values.get(part + ".contents"), part, http);
        }
      }
      http.updateProperties(values);
    } else if (currentInteraction instanceof V4Interaction.SynchronousMessages) {
      // Only contents that name their part are a synchronous message's, and only a plugin's do.
      if (values.containsKey(CONTENT_TYPE)) {
        configure(values, "request", currentInteraction.contents());
      }
    } else if (values.containsKey("message.contents")) {
      Object contents = values.get("message.contents");
      if (contents instanceof Map<?, ?> map && map.containsKey(CONTENT_TYPE)) {
        configure(map, "request", currentInteraction.contents());
      } else {
        currentInteraction.contents().body("request", body(contents));
      }
    }
    return this;
  }

  public PactBuilder with(PluginInteractionBuilder builder) {
    return with(builder.build());
  }

  /** Accepted, no effect: a contract records no pact metadata. */
  public PactBuilder addMetadataValue(String key, String value) {
    return this;
  }

  /** Accepted, no effect: a contract records no comments. */
  public PactBuilder comment(String comment) {
    return this;
  }

  public V4Pact toPact() {
    add();
    return new V4Pact(new Provider(provider), new Consumer(consumer), interactions, PactSpecVersion.V4);
  }

  private void add() {
    if (currentInteraction != null) {
      interactions.add(currentInteraction);
      currentInteraction = null;
    }
  }

  private static void setupContents(Object contents, String part, V4Interaction.SynchronousHttp http) {
    if (!(contents instanceof Map<?, ?> map) || !map.containsKey(CONTENT_TYPE)) {
      http.contents().body(part, body(contents));
    } else if (map.get("body") instanceof DslPart dslPart) {
      // It has its own rules and generators, so no plugin is asked. A field-level rule's plugin still
      // applies it (pact-plugins' proposal 006).
      String contentType = map.get(CONTENT_TYPE).toString();
      DslPart closed = dslPart.close();
      http.contents().body(part, OptionalBody.body(closed.toString().getBytes(StandardCharsets.UTF_8), contentType));
      MatchingRulesImpl rules = new MatchingRulesImpl();
      rules.addCategory(closed.getMatchers());
      http.contents().rulesAndGenerators(part, rules, closed.getGenerators(), PactSpecVersion.V4);
    } else {
      configure(map, part, http.contents());
    }
  }

  /** Contents with a content type, which the engine sets up as pact-jvm does (ADR 0118 decision 1). */
  private static void configure(Map<?, ?> contents, String part, Calls calls) {
    Map<Object, Object> definition = new LinkedHashMap<>(contents);
    Object contentType = definition.remove(CONTENT_TYPE);
    calls.call("interaction_contents", "part", part, "content_type", String.valueOf(contentType),
        "contents", Json.sortedString(Json.fromValue(definition)), "library", "pact-jvm");
  }

  /** Contents with no content type: a map as JSON, and anything else as its text. */
  private static OptionalBody body(Object contents) {
    String text = contents instanceof Map<?, ?> ? Json.sortedString(Json.fromValue(contents)) : String.valueOf(contents);
    return OptionalBody.body(text.getBytes(StandardCharsets.UTF_8));
  }

  /** The file's text, its path resolved against the working directory. */
  public static String textFile(String filePath) {
    try {
      return Files.readString(Path.of(filePath).toAbsolutePath());
    } catch (IOException e) {
      throw new UncheckedIOException(e);
    }
  }

  /** The file's path, resolved against the working directory. */
  public static String filePath(String filePath) {
    return Path.of(filePath).toAbsolutePath().normalize().toString();
  }
}
