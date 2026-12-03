#!/usr/bin/env node
// The `sign` hook component in JavaScript, reached through the subprocess binding (component-interfaces
// spec §9.3). It is third-party/janus-sign written again, and answers that component's conformance cases,
// ../janus-sign/conformance/: at `before-request`, an HMAC-SHA256 over `METHOD\nPATH`, keyed by
// `config.secret`, as lower-case hex in a header (`x-signature`, or `config.header`), or with
// `config.in: query` in a query parameter, a change its handshake deliberately does not declare.

import { createHmac } from "node:crypto";
import { failure, isObject, serve } from "./pipe.mjs";

const NAME = "sign";
const VERSION = "1.0.0";
const DEFAULT_HEADER = "x-signature";

let greeted = false;

serve((op, body) => {
  if (op === "component/hello") {
    const offered = Array.isArray(body["component-protocol-versions"]) ? body["component-protocol-versions"] : [];
    if (!offered.includes(1)) {
      throw failure(
        "protocol-version-unsupported",
        "protocol",
        `the sign component speaks component protocol 1, and the engine offered ${JSON.stringify(offered)}`,
      );
    }
    greeted = true;
    return {
      "component-protocol-version": 1,
      component: { name: NAME, version: VERSION },
      interfaces: ["hook"],
      contributes: { "hook-points": [{ point: "before-request", changes: ["parts.request.headers"] }] },
      capabilities: {},
    };
  }
  if (!greeted) throw failure("handshake-required", "protocol", `'${op}' was sent before component/hello`);
  switch (op) {
    case "component/shutdown":
      return {};
    case "hook/invoke":
      return invoke(body);
    default:
      throw failure("operation-unsupported", "protocol", `the sign component does not implement '${op}'`);
  }
});

function invoke(body) {
  if (typeof body.point !== "string") throw failure("malformed-frame", "protocol", "'hook/invoke' needs a string 'point'");
  if (!isObject(body.context)) throw failure("malformed-frame", "protocol", "'hook/invoke' needs an object 'context'");
  if (body.point !== "before-request") return { outcome: "skipped" };

  const config = isObject(body.config) ? body.config : {};
  if (typeof config.secret !== "string" || config.secret === "") {
    return failed("the configuration has no 'secret' to sign with");
  }
  const place = config.in ?? "headers";
  if (place !== "headers" && place !== "query") {
    return failed(`'in' is '${place}'; a signature goes in 'headers' or 'query'`);
  }
  const name = (typeof config.header === "string" ? config.header : DEFAULT_HEADER).toLowerCase();

  const request = body.context.parts?.request ?? {};
  const text = (slot, fallback) => (typeof request[slot]?.content === "string" ? request[slot].content : fallback);
  const signature = createHmac("sha256", config.secret)
    .update(`${text("method", "GET").toUpperCase()}\n${text("path", "/")}`)
    .digest("hex");

  const values = isObject(request[place]?.content) ? { ...request[place].content } : {};
  values[name] = [signature];
  return { outcome: "ok", changes: { [`parts.request.${place}`]: { content: values } } };
}

function failed(message) {
  return { outcome: "failed", error: failure("sign-config-invalid", "component", message) };
}
