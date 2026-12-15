//! The janus-engine this SDK runs when it is not told which (ADR 0124 decision 1; ADR 0029 decision 3,
//! ADR 0060 decision 6): sdks/engine-release.json, repeated as a constant. Written with it by
//! `cargo run -p pact_janus_engine_pin -- <version>`; never edited by hand.

use super::release::EnginePin;

pub const PIN: EnginePin = EnginePin {
  repository: "rholshausen/pact-janus",
  version: "0.8.2",
  sha256: &[
    ("janus-engine-aarch64-apple-darwin", "00bb4e3c5f81f50d608fca0a644a54b12e06f1a8c05ea0115cf40c47df71e308"),
    ("janus-engine-aarch64-unknown-linux-musl", "ba57a95a8b38ff9752de148cdb5e63d0b316797bcc94fc172784debfa06d0110"),
    ("janus-engine-x86_64-apple-darwin", "586f9a41bdc7e52f2140453378fdf474996422b09c4067823059bd97206c8023"),
    ("janus-engine-x86_64-pc-windows-msvc.exe", "60696661b1223145c4d18a564be086e66f2ebb2788c03cf0359dc9571c9579e9"),
    ("janus-engine-x86_64-unknown-linux-musl", "4a84312e7e1a3b9e6ecf59be6e09091ed9b0873a4abb04bf5a3c9ad455d85993"),
  ],
};
