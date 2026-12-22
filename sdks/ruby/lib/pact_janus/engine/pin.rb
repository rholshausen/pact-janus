# frozen_string_literal: true

# The janus-engine this SDK runs when it is not told which (ADR 0139; ADR 0029 decision 3, ADR 0060
# decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
# `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

module PactJanus
  module Release
    PIN = Pin.new(
      repository: "rholshausen/pact-janus",
      version: "0.9.1",
      sha256: {
        "janus-engine-aarch64-apple-darwin" =>
          "40f138a6f02e52ee51dacd4b10c5a5a5a74ab8cfceb49870176ccac5acbbfb1d",
        "janus-engine-aarch64-unknown-linux-musl" =>
          "2745a4a75eb0cce2d87f0f3978f326203718ffea4d41072f8dc9df57b09b1032",
        "janus-engine-x86_64-apple-darwin" =>
          "50bf62f0cedf08332312528cc1da48e9b60a0ca7f3873c77404a8eb17981f78a",
        "janus-engine-x86_64-pc-windows-msvc.exe" =>
          "76f57091e2bdcb62a93168b0b881dccb9c603651ad2f0f8c17b6e108cb222a94",
        "janus-engine-x86_64-unknown-linux-musl" =>
          "1009a3f3cb416eb6bcdb5c26acb8c9b45d4f6e706ca8e1a76d9bf25f501f80c6"
      }.freeze
    )
  end
end
