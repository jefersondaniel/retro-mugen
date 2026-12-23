// A relay provider stub for the smoke test: a Node HTTP server that speaks version 1 of the
// contract in this crate's operator-guide.md, reached by the service through `RELAY_PROVIDER_ADDRESS`. It
// hands out tokens and fake, opaque credentials for a relay at an example host nothing connects to.
//
// The test sets how each path answers (`setMode`), opens and closes a gate that held answers wait
// behind, and reads every request the service made, to check what was sent and whether the service
// let go of a request it stopped waiting for. A request the contract does not allow is answered
// 400, as a provider would, and kept in `violations`, which the test fails on.

import { createServer } from "node:http";

/// The key the service is started with (`--var RELAY_PROVIDER_KEY:…`). Not a secret of anything.
export const STUB_KEY = "a-local-test-key";
export const CLIENTS = "/v1/clients";
export const CREDENTIALS = "/v1/credentials";
/// The relay the stub hands out first.
export const STUB_RELAY_URL = "turn:relay.example.org:3478?transport=udp";

/// How each path may answer:
/// - `relay`: at once, a relay and credentials for the lifetime asked (for `/v1/clients`, a token);
/// - `no-relay`: at once, no entry and a reason (for `/v1/clients`, a 429);
/// - `down`: the connection is dropped without an answer;
/// - `slow`: as `relay`, after the time `setMode` was given;
/// - `stall`: the status and headers at once, the body's first bytes, the rest behind the gate;
/// - `hold`: the whole answer behind the gate, then as `relay`;
/// - `nonsense`: a 200 whose body is not an answer of the contract;
/// - `oversized`: a 200 whose body is a relay padded past the service's 16 KiB limit;
/// - `expired`: a relay whose `expires_at` passed a minute ago;
/// - `zero`: a relay whose `expires_at` is 0;
/// - `cut`: a relay whose `expires_at` is earlier than the lifetime asked, as a provider may grant;
/// - `long`: a relay whose `expires_at` is later than the lifetime asked;
/// - `many`: four entries, the first the usual relay;
/// - `first-bad`: two entries, the first one a browser cannot use, the second usable.
export const MODES = [
  "relay", "no-relay", "down", "slow", "stall", "hold", "nonsense", "oversized", "expired", "zero",
  "cut", "long", "many", "first-bad",
];
/// How long ago an `expired` relay's credential stopped working, in seconds.
const EXPIRED_SECONDS_AGO = 60;
/// The lifetime a `cut` answer grants at most, in seconds: far less than a room's two hours.
const CUT_SECONDS = 120;
/// How much longer than asked a `long` answer's credential lasts, in seconds.
const LONG_EXTRA_SECONDS = 3_600;
/// The largest answer the service reads, in bytes (`LARGEST_PROVIDER_ANSWER_BYTES`).
const LARGEST_ANSWER_BYTES = 16 * 1024;
/// The padding of an `oversized` answer, in bytes: alone a kibibyte past the largest answer.
const OVERSIZED_PADDING_BYTES = LARGEST_ANSWER_BYTES + 1024;
/// How long a token lasts, in seconds, as the contract says, unless the test shortens it.
const TOKEN_SECONDS = 30 * 60;
/// The members each request may hold.
const CLIENT_MEMBERS = ["address", "country", "latitude", "longitude"];
const CREDENTIALS_MEMBERS = ["client_token", "ttl"];

const nowSeconds = () => Math.floor(Date.now() / 1000);

/// Why `body` is not a request the contract allows to `path`, or nothing.
function violation(path, body) {
  if (!body || typeof body !== "object" || Array.isArray(body)) return "the body is not a JSON object";
  const allowed = path === CLIENTS ? CLIENT_MEMBERS : CREDENTIALS_MEMBERS;
  const other = Object.keys(body).filter((name) => !allowed.includes(name));
  if (other.length) return `members the contract does not name: ${other.join(", ")}`;
  if (path === CLIENTS) {
    if (typeof body.address !== "string" || !body.address) return "no address";
    if ("country" in body && !/^[A-Z0-9]{2}$/.test(body.country)) return "a country that is not one";
    if (("latitude" in body) !== ("longitude" in body)) return "one coordinate without the other";
    for (const name of ["latitude", "longitude"]) {
      if (name in body && typeof body[name] !== "number") return `a ${name} that is not a number`;
    }
    return undefined;
  }
  if (typeof body.client_token !== "string" || !body.client_token) return "no client_token";
  if ("ttl" in body && !(Number.isInteger(body.ttl) && body.ttl >= 1)) return "a ttl that is not whole seconds";
  return undefined;
}

export async function startStubProvider(port) {
  const modes = { [CLIENTS]: "relay", [CREDENTIALS]: "relay" };
  const slowMilliseconds = { [CLIENTS]: 0, [CREDENTIALS]: 0 };
  let gate;
  let openGate;
  const closeGate = () => {
    gate = new Promise((resolve) => (openGate = resolve));
  };
  closeGate();
  const requests = [];
  const violations = [];
  const listeners = [];
  /// The tokens handed out, and what each was given for.
  const tokens = new Map();
  let issued = 0;
  let tokenSeconds = TOKEN_SECONDS;

  const server = createServer((request, response) => {
    let text = "";
    request.setEncoding("utf8");
    request.on("data", (chunk) => (text += chunk));
    request.on("end", async () => {
      const record = {
        method: request.method,
        url: request.url,
        headers: { ...request.headers },
        text,
        body: undefined,
        receivedAt: Date.now(),
        abandoned: false,
      };
      try {
        record.body = JSON.parse(text);
      } catch {
        // Recorded as text; the contract's check refuses it.
      }
      requests.push(record);
      for (const listener of [...listeners]) listener(record);
      // The service letting go of the request before the answer ended.
      response.on("close", () => {
        if (!response.writableFinished) record.abandoned = true;
      });
      await answer(record, response);
    });
  });

  /// An entry of `ice_servers`, its username naming the token, so the test can tell whose it is.
  function entry(urls, token, which) {
    return { urls, username: `stub.${token}.${which}`, credential: "fake-credential" };
  }

  /// A credentials answer for `body`, with `expires_at` from the lifetime asked unless given.
  function credentialsFor(body, { expiresAt, entries } = {}) {
    const token = body.client_token;
    return {
      ice_servers: entries ?? [entry([STUB_RELAY_URL], token, "first")],
      expires_at: expiresAt ?? nowSeconds() + body.ttl,
    };
  }

  async function answer(record, response) {
    const authorised = record.headers.authorization === `Bearer ${STUB_KEY}`;
    const mode = modes[record.url];
    if (record.method !== "POST" || !mode) return send(response, 404, { error: "not found" });
    if (!authorised) return send(response, 401, { error: "unknown key" });
    const wrong = violation(record.url, record.body);
    if (wrong) {
      violations.push(`${record.url}: ${wrong}: ${record.text}`);
      console.error(`stub provider: refused ${record.url}: ${wrong}`);
      return send(response, 400, { error: wrong });
    }
    const credentials = record.url === CREDENTIALS;
    const body = record.body;
    if (credentials) {
      const given = tokens.get(body.client_token);
      if (!given || given.expiresAt <= nowSeconds()) {
        return send(response, 200, { ice_servers: [], reason: "client_unknown" });
      }
      record.client = given.client;
    }
    const good = () => {
      if (credentials) return credentialsFor(body);
      issued += 1;
      record.token = `token-${issued}`;
      const expiresAt = nowSeconds() + tokenSeconds;
      tokens.set(record.token, { client: body, expiresAt });
      return { client_token: record.token, expires_at: expiresAt };
    };
    switch (mode) {
      case "relay":
        return send(response, 200, good());
      case "no-relay":
        return credentials ? send(response, 200, { ice_servers: [], reason: "no_relays" }) : send(response, 429, {});
      case "down":
        return response.socket.destroy();
      case "slow":
        await sleep(slowMilliseconds[record.url]);
        return send(response, 200, good());
      case "stall": {
        const text = JSON.stringify(good());
        response.writeHead(200, { "Content-Type": "application/json", "Cache-Control": "no-store" });
        response.write(text.slice(0, 10));
        await gate;
        return response.end(text.slice(10));
      }
      case "hold":
        await gate;
        return send(response, 200, good());
      case "nonsense":
        return send(response, 200, { ice_servers: "turn:relay.example.org", expires_at: "soon", client_token: 7 });
      case "oversized": {
        const padded = good();
        padded.padding = "x".repeat(OVERSIZED_PADDING_BYTES);
        return send(response, 200, padded);
      }
    }
    if (!credentials) return send(response, 200, good());
    switch (mode) {
      case "expired":
        return send(response, 200, credentialsFor(body, { expiresAt: nowSeconds() - EXPIRED_SECONDS_AGO }));
      case "zero":
        return send(response, 200, credentialsFor(body, { expiresAt: 0 }));
      case "cut":
        return send(response, 200, credentialsFor(body, { expiresAt: nowSeconds() + Math.min(CUT_SECONDS, body.ttl - 1) }));
      case "long":
        return send(response, 200, credentialsFor(body, { expiresAt: nowSeconds() + body.ttl + LONG_EXTRA_SECONDS }));
      case "many": {
        const token = body.client_token;
        const entries = [
          entry([STUB_RELAY_URL], token, "first"),
          entry(["turns:relay-2.example.org:5349"], token, "second"),
          entry(["turn:relay-3.example.org:3478?transport=tcp"], token, "third"),
          entry(["turn:relay-4.example.org:3478"], token, "fourth"),
        ];
        return send(response, 200, credentialsFor(body, { entries }));
      }
      case "first-bad": {
        const token = body.client_token;
        // A multicast DNS name: no browser reaches a relay by it.
        const entries = [entry(["turn:relay.local:3478"], token, "first"), entry([STUB_RELAY_URL], token, "second")];
        return send(response, 200, credentialsFor(body, { entries }));
      }
    }
  }

  function send(response, status, value) {
    if (response.destroyed) return;
    response.writeHead(status, { "Content-Type": "application/json", "Cache-Control": "no-store" });
    response.end(JSON.stringify(value));
  }

  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", resolve);
  });

  return {
    requests,
    violations,
    /// Sets how `path` answers, `CLIENTS` or `CREDENTIALS`.
    setMode(path, mode, { slow = 0 } = {}) {
      if (!MODES.includes(mode)) throw new Error(`no mode ${mode}`);
      modes[path] = mode;
      slowMilliseconds[path] = slow;
    },
    openGate() {
      openGate();
    },
    closeGate,
    /// Sets how long the tokens handed out from now on last, in seconds; nothing for the contract's.
    setTokenSeconds(seconds = TOKEN_SECONDS) {
      tokenSeconds = seconds;
    },
    /// Resolves with the `count`th request to `path` made from now on.
    nextRequests(path, count = 1) {
      return new Promise((resolve) => {
        const seen = [];
        const listener = (record) => {
          if (record.url !== path) return;
          seen.push(record);
          if (seen.length === count) {
            listeners.splice(listeners.indexOf(listener), 1);
            resolve(seen);
          }
        };
        listeners.push(listener);
      });
    },
    close() {
      openGate();
      server.closeAllConnections();
      return new Promise((resolve) => server.close(resolve));
    },
  };
}

const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));
