//! The janus-engine this SDK runs when it is not told which (ADR 0124 decision 1; ADR 0029 decision 3,
//! ADR 0060 decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
//! `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

use super::release::EnginePin;

pub const PIN: EnginePin = EnginePin {
  repository: "rholshausen/pact-janus",
  version: "0.8.3",
  sha256: &[
    ("janus-engine-aarch64-apple-darwin", "ca28caedb9a384393aa0d52d846e71c84b6c6c05936d5ea39ca01590b01881fa"),
    ("janus-engine-aarch64-unknown-linux-musl", "acb55986bbc91b162a7f414c978885a207ec67820589e3e38f4cf27fcd5e0680"),
    ("janus-engine-x86_64-apple-darwin", "3cc92ea83533c9a5fba9e7823ec9a9b2cb98d190e6b3771299c67931bcd9190a"),
    ("janus-engine-x86_64-pc-windows-msvc.exe", "5913fd734a626081ae81eb746976e589a9362c1f7ebfa8a45c14e3ed7544e239"),
    ("janus-engine-x86_64-unknown-linux-musl", "91c950bd55d184ab95a437bbb7d5260c44cbbf1c4f5a585dfd256f35ef6b2915"),
  ],
};
