package io.pact.janus.sdk;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** The run's status was {@code failed}. Names each failed result that is not pending, and why a run ended early. */
public class VerificationFailedException extends RuntimeException {
  private static final long serialVersionUID = 1L;

  private final transient VerificationResult result;
  private final transient List<Map<String, Object>> failures;

  VerificationFailedException(VerificationResult result) {
    this(result, result.results().stream()
        .filter(r -> "failed".equals(r.get("status")) && !Boolean.TRUE.equals(r.get("pending")))
        .toList());
  }

  private VerificationFailedException(VerificationResult result, List<Map<String, Object>> failures) {
    super(describe(result, failures));
    this.result = result;
    this.failures = failures;
  }

  public VerificationResult result() {
    return result;
  }

  /** The failed results that are not pending, as the engine sent them. */
  public List<Map<String, Object>> failures() {
    return failures;
  }

  private static String describe(VerificationResult result, List<Map<String, Object>> failures) {
    StringBuilder text = new StringBuilder("The provider verification failed");
    for (Map<String, Object> failure : failures) {
      text.append("\n  ✗ ").append(explain(failure).replace("\n", "\n  "));
    }
    ended(result).forEach(line -> text.append("\n  ").append(line));
    return text.toString();
  }

  /** Why a run ended before it was done: the engine's error, or the hook that aborted it. No result says so. */
  static List<String> ended(VerificationResult result) {
    List<String> lines = new ArrayList<>();
    if (result.summary().get("error") instanceof Map<?, ?> error) {
      lines.add(reason(error));
    }
    if (result.summary().get("aborted") instanceof Map<?, ?> aborted) {
      lines.add("The run was aborted by the '" + aborted.get("hook") + "' hook at " + aborted.get("point")
          + (aborted.get("error") instanceof Map<?, ?> error ? ": " + reason(error) : ""));
    }
    return lines;
  }

  private static String reason(Map<?, ?> error) {
    return Stream.of(error.get("message"), error.get("code") == null ? null : "[" + error.get("code") + "]")
        .filter(Objects::nonNull)
        .map(String::valueOf)
        .collect(Collectors.joining(" "));
  }

  /** One result as text: its interaction and variant, then each mismatch, or its error. */
  static String explain(Map<String, Object> result) {
    Object interaction = result.get("interaction");
    Object description = interaction instanceof Map<?, ?> ref ? ref.get("description") : interaction;
    StringBuilder text = new StringBuilder().append(description).append(" (").append(result.get("variant")).append(')');
    if (result.get("mismatches") instanceof List<?> mismatches) {
      for (Object mismatch : mismatches) {
        Map<?, ?> m = mismatch instanceof Map<?, ?> map ? map : Map.of();
        text.append("\n    ").append(m.get("path")).append(' ').append(m.get("message"));
      }
    }
    if (result.get("error") instanceof Map<?, ?> error) {
      text.append("\n    ").append(result.get("hook") == null ? "" : result.get("hook") + ": ").append(reason(error));
    }
    return text.toString();
  }
}
