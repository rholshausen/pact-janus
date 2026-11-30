// pact-js's plugin API on the facade (staged plan S5.2f2, ADR 0115, ADR 0116), against the real engine,
// janus-plugin-bridge and pact plugins. The first test is pact-js's examples/plugins consumer test at
// 8a8f27a9 (MIT, Copyright (c) 2014 DiUS and the pact-js contributors), its imports changed, and its
// provider test follows it on the facade's verifier.
//
// It needs JANUS_PLUGIN_BRIDGE to name a built bridge and PACT_PLUGIN_DIR the pinned plugins
// (`.github/scripts/pact-plugins.sh`), and is skipped when they are not set. CI's `verifier-diff` job
// sets JANUS_PLUGINS_REQUIRED, which makes their absence a failure.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Pact, SpecificationVersion, Verifier } from "../src/facade/pact.js";
import { contractDir, serve } from "./examples/support.js";

const available = Boolean(process.env.JANUS_PLUGIN_BRIDGE && process.env.PACT_PLUGIN_DIR);
if (!available && process.env.JANUS_PLUGINS_REQUIRED) {
  throw new Error("JANUS_PLUGINS_REQUIRED is set, and JANUS_PLUGIN_BRIDGE or PACT_PLUGIN_DIR is not");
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

  it("refuses a plugin's own mock server by name", () => {
    const message = matt()
      .addSynchronousInteraction("a MATT message")
      .usingPlugin({ plugin: "matt", version: "0.1.1" })
      .withPluginContents("{}", "application/matt");
    expect(() => message.startTransport("matt")).toThrow("S5.2f3");
  });
});
