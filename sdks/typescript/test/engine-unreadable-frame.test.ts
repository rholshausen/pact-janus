// An engine that cannot read a request answers with an error whose id may be empty, naming none
// (engine-protocol spec §4.4, staged plan S1.45). Nothing else will answer that request, so the pipe
// fails every one outstanding rather than leave a test waiting. The conformance case
// `live/document-too-deep-to-read` runs the same against a real engine, one request at a time.

import { chmod, mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, it } from "vitest";
import { SubprocessPipe } from "../src/engine/subprocess.js";

const request = (id: string) => ({ type: "request" as const, id, op: "events/poll", body: {} });

// A script is a program by its first line, which Windows does not read.
it.skipIf(process.platform === "win32")("fails every outstanding request, and answers the next", async () => {
  const engine = join(await mkdtemp(join(tmpdir(), "janus-unreadable-")), "engine");
  await writeFile(
    engine,
    `#!${process.execPath}
let read = "";
const send = (frame) => {
  const body = JSON.stringify(frame);
  process.stdout.write("Content-Length: " + Buffer.byteLength(body) + "\\r\\n\\r\\n" + body);
};
process.stdin.on("data", (chunk) => {
  const before = (read.match(/"id":"r-/g) ?? []).length;
  read += chunk;
  const after = (read.match(/"id":"r-/g) ?? []).length;
  if (before < 2 && after >= 2) {
    send({ type: "response", id: "", error: { code: "malformed-frame", category: "protocol", message: "too deep" } });
  }
  if (before < 3 && after >= 3) {
    send({ type: "response", id: "r-3", ok: {} });
  }
});
process.stdin.on("end", () => process.exit(0));
`,
  );
  await chmod(engine, 0o755);
  const pipe = await SubprocessPipe.start({ command: engine });
  const answers = await Promise.all([pipe.exchange(request("r-1")), pipe.exchange(request("r-2"))]);
  expect(answers.map((answer) => answer.error?.code)).toEqual(["malformed-frame", "malformed-frame"]);
  expect((await pipe.exchange(request("r-3"))).ok).toEqual({});
  await pipe.close();
});
