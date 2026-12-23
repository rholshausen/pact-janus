# frozen_string_literal: true

# The janus-engine this SDK runs when it is not told which (ADR 0139; ADR 0029 decision 3, ADR 0060
# decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
# `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

module PactJanus
  module Release
    PIN = Pin.new(
      repository: "rholshausen/pact-janus",
      version: "0.9.2",
      sha256: {
        "janus-engine-aarch64-apple-darwin" =>
          "0f57a114dfcf4b1c7d8d5143868f6c7bcc2e929cce1305d6a0e0ff74cb3fe964",
        "janus-engine-aarch64-unknown-linux-musl" =>
          "a1aec9b641e69e5f25ef91552d78cd7b9c1ab048b108546dfc1fd7a6cdf02372",
        "janus-engine-x86_64-apple-darwin" =>
          "5ce8d26b55cd29817e44388352790ff226fd2af6a422501027627e52f82a735d",
        "janus-engine-x86_64-pc-windows-msvc.exe" =>
          "5ea506e52e423115018cfe8e70a2d9ec15a0170f6d1c425193d70e1c587ddd6a",
        "janus-engine-x86_64-unknown-linux-musl" =>
          "518725a21f43b88c3b7ba8ca608446aae5a16c7fe2fed009032c106af671cc72"
      }.freeze
    )
  end
end
