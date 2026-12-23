// The frozen pipe (ADR 0002, ADR 0023): one frame in, one frame back. Everything above this file
// speaks frames; everything below it is one embedding's way of carrying them. The subprocess
// embedding is every SDK's primary (ADR 0023) — a WASM engine cannot host a consumer test's mock
// server (it needs sockets and a thread of its own; see Documentation/prototype/phase-9-findings.md §3) —
// and a WASM embedding for offline operations drops in by implementing this.

import type { protocol } from "../generated/index.js";

export interface FramePipe {
  /**
   * Sends one request frame and resolves with the response frame carrying the same `id`, or with an
   * error whose `id` is empty, when the engine could not read a frame (engine-protocol spec §4.4).
   */
  exchange(frame: protocol.RequestFrame): Promise<protocol.ResponseFrame>;
  /** Ends the embedding: engine-protocol spec §6 — for a subprocess, closing its stdin. */
  close(): Promise<void>;
}
