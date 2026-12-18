//! The janus-engine this SDK runs when it is not told which (ADR 0124 decision 1; ADR 0029 decision 3,
//! ADR 0060 decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
//! `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

use super::release::EnginePin;

pub const PIN: EnginePin = EnginePin {
  repository: "rholshausen/pact-janus",
  version: "0.8.5",
  sha256: &[
    ("janus-engine-aarch64-apple-darwin", "a11341f35edea7aa27520b4c99efe3a60b557ea44a7ad0c1814956540a22e41a"),
    ("janus-engine-aarch64-unknown-linux-musl", "583cda4afa5039e1f12239efde300518231dc67edb0fc5d80d2284b0c6117c5d"),
    ("janus-engine-x86_64-apple-darwin", "fc75b8724678623e174cfe28bf95e62ba4e950f752ad32f2260782a85dbc9a43"),
    ("janus-engine-x86_64-pc-windows-msvc.exe", "a35f7beea857ed1e4ba87c0ca943b254d0dd51992c8f7a71928e65ae5d7bc4c8"),
    ("janus-engine-x86_64-unknown-linux-musl", "5e977b6215e77d11ecab7da8c96e1b5f164c17ed07435e54276f05b76e5012db"),
  ],
};
