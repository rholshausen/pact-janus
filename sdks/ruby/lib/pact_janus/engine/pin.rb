# frozen_string_literal: true

# The janus-engine this SDK runs when it is not told which (ADR 0139; ADR 0029 decision 3, ADR 0060
# decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
# `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

module PactJanus
  module Release
    PIN = Pin.new(
      repository: "rholshausen/pact-janus",
      version: "0.9.3",
      sha256: {
        "janus-engine-aarch64-apple-darwin" =>
          "71e1b70a4b585cada351877a0a5341c2a508dde2eaca51446d04e04b506ea8b0",
        "janus-engine-aarch64-unknown-linux-musl" =>
          "3bc7def8d89a1cb6889180a4a8bd26c4f4adb3ee1a9026474c0b218465720724",
        "janus-engine-x86_64-apple-darwin" =>
          "6706179020c9277f80d38fdb7ea16439a6cfb1579514529a4ae818d637d3c7cb",
        "janus-engine-x86_64-pc-windows-msvc.exe" =>
          "e838eafc1b9c360570a83418c6be6ec52cbe689891ab6b2d37d71d40421c9360",
        "janus-engine-x86_64-unknown-linux-musl" =>
          "fae100b33b8290ffa10f51027c39a68eb3ba819f150b868a80ad188c7cbf44d6"
      }.freeze
    )
  end
end
