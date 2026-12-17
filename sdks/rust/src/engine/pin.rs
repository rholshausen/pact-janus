//! The janus-engine this SDK runs when it is not told which (ADR 0124 decision 1; ADR 0029 decision 3,
//! ADR 0060 decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
//! `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

use super::release::EnginePin;

pub const PIN: EnginePin = EnginePin {
  repository: "rholshausen/pact-janus",
  version: "0.8.4",
  sha256: &[
    ("janus-engine-aarch64-apple-darwin", "4c626be2651a786e2f4913de6cba8280e681690967a25a1417cce58b6a6aec9b"),
    ("janus-engine-aarch64-unknown-linux-musl", "8f03113341ef66f51dca1e104a6ae80e8d07b5c1db02b5382a759491eb02c2cb"),
    ("janus-engine-x86_64-apple-darwin", "85512f52e9f6c15860782e0e60d5c15d8ebebee8b7b502e356d4a8870783dc3b"),
    ("janus-engine-x86_64-pc-windows-msvc.exe", "d3e416d197894b9aea3260c0732fd2a9e69002470747c792b0c2db67a934e8c2"),
    ("janus-engine-x86_64-unknown-linux-musl", "a738f26f929e3abdda93e1beff8f2bbaea9aa0608cbb1960755f1b23700e16f0"),
  ],
};
