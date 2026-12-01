// Ported from pact-jvm at 1928f2247 (4.7.8), consumer/.../dsl/PactBuilder.kt; ADR 0118.
package io.pact.janus.facade.consumer.dsl;

import java.util.Map;

/** A builder a plugin's author supplies for the values {@link PactBuilder#with(Map)} takes. */
public interface PluginInteractionBuilder {
  Map<String, Object> build();
}
