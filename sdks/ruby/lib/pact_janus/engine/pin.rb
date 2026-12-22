# frozen_string_literal: true

# The janus-engine this SDK runs when it is not told which (ADR 0139; ADR 0029 decision 3, ADR 0060
# decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
# `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

module PactJanus
  module Release
    PIN = Pin.new(
      repository: "rholshausen/pact-janus",
      version: "0.9.0",
      sha256: {
        "janus-engine-aarch64-apple-darwin" =>
          "71a82dd458eaa755cd9d80502674b854516b2be0243ab761b95fe0ba08a0376f",
        "janus-engine-aarch64-unknown-linux-musl" =>
          "a97af32eb4ff4d0a1329ad9dce5fe769f1270e840b69312630445c4b7385dda7",
        "janus-engine-x86_64-apple-darwin" =>
          "e26b2f5099d2790b5d03b4b45764c567a4b80c9d01bffce088311da485f91c5f",
        "janus-engine-x86_64-pc-windows-msvc.exe" =>
          "fcb7c3498fb1d3a4c08de32b6ce7eae32a73bb20f13f26656c7f80fe52bd3f0a",
        "janus-engine-x86_64-unknown-linux-musl" =>
          "4c3c13785fc6b664344e0ee9e0db7bba8ace303ae9297299fe3fca18155fa0cc"
      }.freeze
    )
  end
end
