# frozen_string_literal: true

# The janus-engine this SDK runs when it is not told which (ADR 0139; ADR 0029 decision 3, ADR 0060
# decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
# `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

module PactJanus
  module Release
    PIN = Pin.new(
      repository: "rholshausen/pact-janus",
      version: "0.8.6",
      sha256: {
        "janus-engine-aarch64-apple-darwin" =>
          "c19f9672ef354e75573b1abcea6fcc8a72d6b85c5449962f2ef159608ffb78fa",
        "janus-engine-aarch64-unknown-linux-musl" =>
          "20060b75888df6e6722dc8d0b6defdeaafe0f1aef68f41c766e9244238982555",
        "janus-engine-x86_64-apple-darwin" =>
          "076c705eaadcba54d1c56e9e7d87821f21a13c71f400c29ce08454dbb507dc09",
        "janus-engine-x86_64-pc-windows-msvc.exe" =>
          "96a5c2b4bae99e3388da42d5154ac5c1164fdda2b8515c1998bf2e417bd0546e",
        "janus-engine-x86_64-unknown-linux-musl" =>
          "e7910e32a779d6afc21c409463aaf68b38b89a8f1a1975d2c618c2f5eac5df06"
      }.freeze
    )
  end
end
