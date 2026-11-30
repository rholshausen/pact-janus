// pact-js's plugin API on the facade (staged plan S5.2f2, ADR 0115, ADR 0116), against the real engine,
// janus-plugin-bridge and pact plugins. The first test is pact-js's examples/plugins consumer test at
// 8a8f27a9 (MIT, Copyright (c) 2014 DiUS and the pact-js contributors), its imports changed, and its
// provider test follows it on the facade's verifier.
//
// `startTransport` (S5.2f3, ADR 0117) runs the MATT and protobuf plugins' own mocks, and the gRPC contract
// is verified against the bridge's area calculator.
//
// It needs JANUS_PLUGIN_BRIDGE to name a built bridge, PACT_PLUGIN_DIR the pinned plugins
// (`.github/scripts/pact-plugins.sh`) and JANUS_AREA_CALCULATOR the bridge's `area_calculator` example, and
// is skipped when they are not set. CI's `verifier-diff` job sets JANUS_PLUGINS_REQUIRED, which makes
// their absence a failure.

import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { connect as connectHttp2, constants } from "node:http2";
import { connect } from "node:net";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Pact, SpecificationVersion, Verifier } from "../src/facade/pact.js";
import { contractDir, serve } from "./examples/support.js";

const needed = ["JANUS_PLUGIN_BRIDGE", "PACT_PLUGIN_DIR", "JANUS_AREA_CALCULATOR"];
const unset = needed.filter((name) => !process.env[name]);
const available = unset.length === 0;
if (!available && process.env.JANUS_PLUGINS_REQUIRED) {
  throw new Error(`JANUS_PLUGINS_REQUIRED is set, and ${unset.join(" and ")} is not`);
}

interface Recorded {
  description: string;
  plugins?: { name: string; version: string; configuration?: string }[];
  parts: Record<string, Record<string, { shape: string }>>;
}

function contract(dir: string, file: string): { interactions: Recorded[]; "plugin-configurations"?: Record<string, unknown> } {
  return JSON.parse(readFileSync(join(dir, file), "utf8")) as ReturnType<typeof contract>;
}

const parseMattMessage = (raw: string): string => {
  if (raw.startsWith("MATT") && raw.endsWith("MATT")) {
    return raw.slice(4, -4);
  }
  throw new Error(`Invalid MATT message: ${raw}`);
};

async function sendMattRequest(baseUrl: string, payload: string): Promise<string> {
  const response = await fetch(`${baseUrl}/matt`, {
    method: "POST",
    headers: { "Content-Type": "application/matt", Accept: "application/matt" },
    body: `MATT${payload}MATT`,
  });
  return parseMattMessage(await response.text());
}

async function sendMattMessageTCP(payload: string, port: number): Promise<string> {
  // The plugin answers that its mock has started just before it listens.
  for (let attempt = 0; ; attempt++) {
    const socket = connect({ host: "127.0.0.1", port });
    try {
      await once(socket, "connect");
    } catch (error) {
      if (attempt === 50) {
        throw error;
      }
      await new Promise((resolve) => setTimeout(resolve, 20));
      continue;
    }
    socket.write(`MATT${payload}MATT\n`);
    const [data] = (await once(socket, "data")) as [Buffer];
    socket.destroy();
    return parseMattMessage(data.toString().trim());
  }
}

/** One unary gRPC call: its status, and the message it was answered with. */
async function callGrpc(port: number, path: string, message: Buffer, metadata: Record<string, string> = {}): Promise<{ status: string; body: Buffer }> {
  const client = connectHttp2(`http://127.0.0.1:${port}`);
  try {
    const { HTTP2_HEADER_METHOD, HTTP2_HEADER_PATH } = constants;
    const call = client.request({
      [HTTP2_HEADER_METHOD]: "POST",
      [HTTP2_HEADER_PATH]: path,
      "content-type": "application/grpc",
      te: "trailers",
      ...metadata,
    });
    let status = "";
    for (const event of ["response", "trailers"]) {
      call.on(event, (headers: Record<string, string | undefined>) => {
        status = headers["grpc-status"] ?? status;
      });
    }
    const chunks: Buffer[] = [];
    call.on("data", (chunk: Buffer) => chunks.push(chunk));
    const ended = once(call, "end");
    const prefix = Buffer.alloc(5);
    prefix.writeUInt32BE(message.length, 1);
    call.end(Buffer.concat([prefix, message]));
    await ended;
    return { status, body: Buffer.concat(chunks).subarray(5) };
  } finally {
    client.close();
  }
}

/** The bridge's area calculator, on a port of its own. */
async function areaCalculator(answers: string): Promise<{ port: number; stop: () => void }> {
  const child = spawn(process.env.JANUS_AREA_CALCULATOR ?? "", ["--answers", answers], { stdio: ["pipe", "pipe", "inherit"] });
  const [line] = (await once(createInterface({ input: child.stdout }), "line")) as [string];
  return { port: Number(line.replace("listening on ", "")), stop: () => child.kill() };
}

describe.skipIf(!available)("pact-js's plugin API", () => {
  let dir: string;
  beforeEach(() => {
    dir = contractDir();
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  const matt = () =>
    new Pact({ consumer: "MattConsumer", provider: "MattProvider", spec: SpecificationVersion.SPECIFICATION_VERSION_V4, dir });

  const interaction = () =>
    matt()
      .addInteraction()
      .given("the MATT service is running")
      .uponReceiving("a MATT request with payload hello")
      .usingPlugin({ plugin: "matt", version: "0.1.1" })
      .withRequest("POST", "/matt", (builder) => {
        builder.pluginContents("application/matt", `{"request": {"body": "hello"}}`);
      })
      .willRespondWith(200, (builder) => {
        builder.pluginContents("application/matt", `{"response":{"body":"world"}}`);
      });

  async function verify(answer: string): Promise<unknown> {
    const provider = await serve((request, body, response) => {
      const known = request.method === "POST" && request.url === "/matt" && parseMattMessage(body) === "hello";
      response.writeHead(known ? 200 : 404, { "content-type": "application/matt" }).end(answer);
    });
    try {
      return await new Verifier({
        providerBaseUrl: provider.url,
        pactUrls: [join(dir, "MattConsumer-MattProvider.janus.json")],
        stateHandlers: { "the MATT service is running": async () => undefined },
        logLevel: "error",
      }).verifyProvider();
    } finally {
      await provider.close();
    }
  }

  it("runs pact-js's plugin example, and its contract verifies through the bridge", async () => {
    await interaction().executeTest(async (mockserver) => {
      const response = await sendMattRequest(mockserver.url, "hello");
      expect(response).toBe("world");
    });

    const [recorded] = contract(dir, "MattConsumer-MattProvider.janus.json").interactions;
    expect(recorded?.plugins).toEqual([{ name: "matt", version: "0.1.1" }]);
    expect(recorded?.parts.request?.body?.shape).toBe("pact-plugin-matt:compare-contents");
    expect(recorded?.parts.response?.body?.shape).toBe("pact-plugin-matt:compare-contents");

    // The plugin compares the message, so a line break after it is no difference, and another message is.
    await verify("MATTworldMATT");
    await verify("MATTworldMATT\n");
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    vi.spyOn(console, "log").mockImplementation(() => undefined);
    await expect(verify("MATTotherMATT")).rejects.toThrow();
  });

  it("fails a test whose request the plugin does not accept, and writes no contract", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const test = interaction().executeTest(async (mockserver) => {
      await fetch(`${mockserver.url}/matt`, { method: "POST", headers: { "Content-Type": "application/matt" }, body: "MATTgoodbyeMATT" });
    });
    await expect(test).rejects.toThrow("goodbye");
    expect(() => contract(dir, "MattConsumer-MattProvider.janus.json")).toThrow();
  });

  const csv = { csvHeaders: false, "column:1": "matching(type,'Name')", "column:2": "matching(number,100)" };

  it("fills a plugin's response for each reply, and keeps its configuration", async () => {
    // The columns are named: the pinned plugin generates nothing for a column given by its number.
    const generated = {
      csvHeaders: true,
      "column:Name": "matching(type,'Name')",
      "column:Number": "matching(number,100)",
      "column:Date": "matching(datetime, 'yyyy-MM-dd','2000-01-01')",
    };
    await new Pact({ consumer: "CsvConsumer", provider: "CsvProvider", dir })
      .addInteraction()
      .uponReceiving("a request for a report")
      .usingPlugin({ plugin: "csv", version: "0.1.0" })
      .withRequest("GET", "/report.csv")
      .willRespondWith(200, (builder) => {
        builder.pluginContents("text/csv", JSON.stringify(generated));
      })
      .executeTest(async (mockserver) => {
        const [header = "", row = ""] = (await (await fetch(`${mockserver.url}/report.csv`)).text()).trim().split("\n");
        const values = Object.fromEntries(header.split(",").map((name, index) => [name, row.split(",")[index]]));
        expect(values).toMatchObject({ Name: "Name", Number: "100" });
        // The date is generated when it is served, not the example.
        expect(values.Date).toMatch(/^\d{4}-\d\d-\d\d$/);
        expect(values.Date).not.toBe("2000-01-01");
      });
    const [recorded] = contract(dir, "CsvConsumer-CsvProvider.janus.json").interactions;
    expect(recorded?.plugins).toEqual([{ name: "csv", version: "0.1.0" }]);
    expect(recorded?.parts.response?.body).toMatchObject({ "plugin-configuration": { interaction: { csvHeaders: true } } });
  });

  it("says what the plugin found wrong with its contents", async () => {
    const test = new Pact({ consumer: "CsvConsumer", provider: "CsvProvider", dir })
      .addInteraction()
      .uponReceiving("a request for a report")
      .usingPlugin({ plugin: "csv", version: "0.1.0" })
      .withRequest("GET", "/report.csv")
      .willRespondWith(200, (builder) => {
        builder.pluginContents("text/csv", JSON.stringify({ ...csv, "column:1": "matching(nonsense" }));
      })
      .executeTest(async () => undefined);
    await expect(test).rejects.toThrow("Expected a comma");
  });

  it("hands a message test what the plugin configured, as pact-js does", async () => {
    await matt()
      .addSynchronousInteraction("a MATT message")
      .usingPlugin({ plugin: "matt", version: "0.1.1" })
      .withPluginContents(`{"request": {"body": "hellotcp"}, "response":{"body":"tcpworld"}}`, "application/matt")
      .executeTest(async (message) => {
        expect(message.Request.content).toEqual(Buffer.from("MATThellotcpMATT"));
        expect(message.Response).toEqual([{ content: Buffer.from("MATTtcpworldMATT") }]);
      });
    await matt()
      .addAsynchronousInteraction()
      .usingPlugin({ plugin: "matt", version: "0.1.1" })
      .expectsToReceive("a MATT event")
      .withPluginContents(`{"request": {"body": "happened"}}`, "application/matt")
      .executeTest(async (message) => {
        // A binary type's octets are base64 text, as pact_ffi writes them.
        expect(Buffer.from(String(message.contents.content), "base64").toString()).toBe("MATThappenedMATT");
      });
    const { interactions } = contract(dir, "MattConsumer-MattProvider.janus.json");
    expect(interactions.map(({ description }) => description)).toEqual(["a MATT event", "a MATT message"]);
    for (const { parts, plugins } of interactions) {
      expect(parts.message?.body?.shape).toBe("pact-plugin-matt:compare-contents");
      expect(plugins).toEqual([{ name: "matt", version: "0.1.1" }]);
    }
  });

  // pact-js's integration test of the plugin's TCP mock (src/pact.integration.spec.ts at 8a8f27a9).
  const overTcp = (sent: string) =>
    matt()
      .addSynchronousInteraction("a MATT message over TCP")
      .usingPlugin({ plugin: "matt", version: "0.1.1" })
      .withPluginContents(`{"request": {"body": "hellotcp"}, "response":{"body":"tcpworld"}}`, "application/matt")
      .startTransport("matt", "127.0.0.1")
      .executeTest(async (tc, message) => {
        expect(tc.address).toBe("127.0.0.1");
        expect(message.Request.content).toEqual(Buffer.from("MATThellotcpMATT"));
        expect(message.Response).toEqual([{ content: Buffer.from("MATTtcpworldMATT") }]);
        expect(await sendMattMessageTCP(sent, tc.port)).toBe("tcpworld");
      });

  it("runs a test against the MATT plugin's mock, as pact-js does", async () => {
    await overTcp("hellotcp");
    const [recorded] = contract(dir, "MattConsumer-MattProvider.janus.json").interactions;
    expect(recorded?.parts.response?.verdict?.shape).toBe("pact-plugin-matt:verdict");
  });

  it("fails a test the MATT plugin's mock did not accept, though its shutdown says all was well", async () => {
    await expect(overTcp("goodbye")).rejects.toThrow("Expected 'hellotcp', but received 'goodbye'");
    expect(() => contract(dir, "MattConsumer-MattProvider.janus.json")).toThrow();
  });

  // pact-plugins' gRPC consumer test (examples/gRPC/area_calculator/js/test/grpc.consumer.spec.ts at d8d4230,
  // MIT). Its client is grpc-js, and this one is `node:http2`.
  describe("with the protobuf plugin's gRPC mock", () => {
    const FILE = "area-calculator-consumer-js-area-calculator-provider.janus.json";
    const calculator = () => new Pact({ consumer: "area-calculator-consumer-js", provider: "area-calculator-provider", dir });

    const contents = (more: Record<string, unknown> = {}) => ({
      "pact:proto": join(import.meta.dirname, "examples/area_calculator.proto"),
      "pact:proto-service": "Calculator/calculateOne",
      "pact:content-type": "application/protobuf",
      request: { rectangle: { length: "matching(number, 3)", width: "matching(number, 4)" } },
      response: { value: ["matching(number, 12)"] },
      ...more,
    });
    const multi = {
      "pact:proto-service": "Calculator/calculateMulti",
      request: { shapes: [{ square: { edge_length: "matching(number, 3)" } }] },
      response: { value: ["matching(number, 9)"] },
    };
    const add = (pact: Pact, description: string, more?: Record<string, unknown>) =>
      pact
        .addSynchronousInteraction(description)
        .usingPlugin({ plugin: "protobuf", version: "0.8.1" })
        .withPluginContents(JSON.stringify(contents(more)), "application/grpc");

    const one = (call: (port: number) => Promise<void>, more?: Record<string, unknown>) =>
      add(calculator(), "A gRPC calculateOne request", more)
        .startTransport("grpc", "127.0.0.1", { ignored: true })
        .executeTest((tc) => call(tc.port));

    /** A `ShapeMessage` of one shape, whose fields are floats: its number there, and theirs in order. */
    const shape = (field: number, ...sides: number[]) => {
      const fields = Buffer.concat(
        sides.map((side, index) => {
          const float = Buffer.alloc(5);
          float[0] = ((index + 1) << 3) | 5;
          float.writeFloatLE(side, 1);
          return float;
        }),
      );
      return Buffer.concat([Buffer.from([(field << 3) | 2, fields.length]), fields]);
    };
    const rectangle = shape(2, 8, 4);
    const square = shape(1, 5);
    const calculateOne = (port: number, message: Buffer, metadata = {}) =>
      callGrpc(port, "/area_calculator.Calculator/calculateOne", message, metadata);
    /** An `AreaResponse`'s values, each written with its tag, as the plugin writes them. */
    const areas = (body: Buffer) => Array.from({ length: body.length / 5 }, (_, index) => body.readFloatLE(1 + index * 5));

    it("runs pact-plugins' gRPC consumer test, whose contract verifies through the bridge", async () => {
      const run = () =>
        one(async (port) => {
          const answer = await calculateOne(port, rectangle);
          expect(answer.status).toBe("0");
          expect(areas(answer.body)).toEqual([12]);
        });
      await run();
      const written = readFileSync(join(dir, FILE), "utf8");
      // The same test writes the same bytes, so running it again is no conflict.
      await run();
      expect(readFileSync(join(dir, FILE), "utf8")).toBe(written);

      const { interactions, ...recorded } = contract(dir, FILE);
      expect(interactions[0]?.plugins).toMatchObject([{ name: "protobuf", version: "0.8.1" }]);
      expect(interactions[0]?.parts.response?.verdict?.shape).toBe("pact-plugin-protobuf:verdict");
      expect(Object.keys(recorded["plugin-configurations"] ?? {})).toHaveLength(1);

      const verify = async (answers: string) => {
        const provider = await areaCalculator(answers);
        try {
          await new Verifier({ providerBaseUrl: `http://127.0.0.1:${provider.port}`, pactUrls: [join(dir, FILE)], logLevel: "error" }).verifyProvider();
        } finally {
          provider.stop();
        }
      };
      await verify("areas");
      vi.spyOn(console, "error").mockImplementation(() => undefined);
      vi.spyOn(console, "log").mockImplementation(() => undefined);
      await expect(verify("nothing")).rejects.toThrow();
    });

    it("fails a call the plugin does not match, with the plugin's mismatch, and writes no contract", async () => {
      const test = one(async (port) => {
        expect((await calculateOne(port, square)).status).toBe("9");
      });
      await expect(test).rejects.toThrow("$.response.verdict ($.square): Expected field 'square' to be missing, but received a value for it");
      expect(() => contract(dir, FILE)).toThrow();
    });

    it("rethrows the test's own error, with what the plugin found beside it", async () => {
      const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
      const test = one(async (port) => {
        throw new Error(`the call failed with ${(await calculateOne(port, square)).status}`);
      });
      await expect(test).rejects.toThrow("the call failed with 9");
      expect(String(said.mock.calls[0]?.[0])).toContain("Expected field 'square' to be missing");
    });

    it("fails a test that makes no call, naming the method", async () => {
      const test = one(async () => undefined);
      await expect(test).rejects.toThrow("Did not receive any requests for path '/area_calculator.Calculator/calculateOne'");
      expect(() => contract(dir, FILE)).toThrow();
    });

    it("serves every message added before the test from one mock, and fails if one is not called", async () => {
      const both = (callBoth: boolean) => {
        const pact = calculator();
        const first = add(pact, "A gRPC calculateOne request");
        add(pact, "A gRPC calculateMulti request", multi);
        // The first is the one whose mock it is, so it is the first's message the test is given.
        return first.startTransport("grpc", "127.0.0.1").executeTest(async ({ port }, message) => {
          expect(message.Request.content).toEqual(shape(2, 3, 4));
          expect(areas((await calculateOne(port, rectangle)).body)).toEqual([12]);
          if (callBoth) {
            const shapes = Buffer.concat([Buffer.from([0x0a, square.length]), square]);
            expect(areas((await callGrpc(port, "/area_calculator.Calculator/calculateMulti", shapes)).body)).toEqual([9]);
          }
        });
      };
      await expect(both(false)).rejects.toThrow("Did not receive any requests for path '/area_calculator.Calculator/calculateMulti'");
      expect(() => contract(dir, FILE)).toThrow();
      await both(true);
      expect(contract(dir, FILE).interactions.map(({ description }) => description)).toEqual([
        "A gRPC calculateMulti request",
        "A gRPC calculateOne request",
      ]);
    });

    it("serves nothing an earlier test added", async () => {
      const pact = calculator();
      const plain = add(pact, "A message with no mock", multi);
      await plain.executeTest(async () => undefined);
      await add(pact, "A gRPC calculateOne request")
        .startTransport("grpc", "127.0.0.1")
        .executeTest(async ({ port }) => {
          await calculateOne(port, rectangle);
        });
    });

    it("never reports or records a credential", async () => {
      const metadata = { requestMetadata: { authorization: "matching(equalTo, 'Bearer expected')" } };
      const refused = one(async (port) => {
        await calculateOne(port, rectangle, { authorization: "Bearer s3cret" });
      }, metadata).then(
        () => "passed",
        (error: unknown) => String(error),
      );
      const said = await refused;
      expect(said).toContain("authorization");
      expect(said).not.toContain("s3cret");
      expect(said).not.toContain("Bearer expected");

      await one(async (port) => {
        expect((await calculateOne(port, rectangle, { authorization: "Bearer expected" })).status).toBe("0");
      }, metadata);
      expect(readFileSync(join(dir, FILE), "utf8")).not.toContain("Bearer expected");
    });

    it("refuses a transport no plugin provides by name", async () => {
      const test = add(calculator(), "A request")
        .startTransport("kafka", "127.0.0.1")
        .executeTest(async () => undefined);
      await expect(test).rejects.toThrow("provides a 'kafka' transport");
    });
  });
});
