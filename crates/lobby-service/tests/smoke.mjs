// Drives a running service (`npx wrangler dev`) through every endpoint once.
//
//     node tests/smoke.mjs [base URL, http://127.0.0.1:8787 by default]
//                          [--provider <stub port>] [--control <base URL of a service without one>]
//
// Needs Node 22 or later, for the global WebSocket, and the service started with
// `--var QUEUE_TEST_CONTINENTS:allowed`, so a queue request may pretend its continent.
//
// Without `--provider`, every seat must be exactly the plain STUN server. With it, the test starts
// the stub relay provider of `stub_provider.mjs` on that port, and the service is expected to run
// with `RELAY_PROVIDER_ADDRESS` pointing at it and the stub's key (the operator guide's "Testing the relay
// provider"): every seat must carry the stub's relay, and the provider's failures are tried one by
// one. A request the stub finds outside the contract fails the test. `--control` names a service run without a provider, whose seats time how long a seat takes
// with no provider at all; without it, a seat whose provider answers at once with no relay is the
// control.

import { randomInt } from "node:crypto";
import { readFileSync } from "node:fs";

import { startStubProvider, CLIENTS, CREDENTIALS, STUB_KEY, STUB_RELAY_URL } from "./stub_provider.mjs";

const positional = [];
const options = {};
for (let index = 2; index < process.argv.length; index += 1) {
  const argument = process.argv[index];
  if (argument.startsWith("--")) options[argument.slice(2)] = process.argv[++index];
  else positional.push(argument);
}
const base = positional[0] ?? "http://127.0.0.1:8787";
const stub = options.provider ? await startStubProvider(Number(options.provider)) : undefined;
const controlBase = options.control;
/// The address the requests of each check say they come from, in a header Cloudflare would replace
/// and `wrangler dev` passes on: a documentation address (RFC 5737) of its own for each check, so
/// the service's request limits, which `wrangler dev` applies too, never count one check's requests
/// with another's, and the test can find where an address went.
const TEST_ADDRESS_NETWORK = "203.0.113.";
const LAST_TEST_ADDRESS_HOST = 254;
let testAddress = `${TEST_ADDRESS_NETWORK}1`;
let checksStarted = 0;
/// Every address a request of this run said it came from.
const addressesUsed = new Set([testAddress]);
/// The service's allowances for the provider (`relay_provider_allowances.rs`), and how much later
/// than a control seat a seat may come when the provider fails.
const CLIENT_REGISTRATION_ALLOWANCE = 700;
const SEAT_CREDENTIALS_ALLOWANCE = 1_500;
const ALARM_ALLOWANCE = 3_000;
const MARGIN_MILLISECONDS = 1_000;
/// The name a seat gives a provider's relay (`PROVIDED_RELAY_NAME`): the contract names none.
const SEAT_RELAY_NAME = "provided";
/// The plain server every seat starts with: the service's default `ICE_SERVERS`.
const DEFAULT_STUN = "stun:stun.cloudflare.com:3478";
const socketBase = base.replace(/^http/, "ws");
/// How long a test waits for a message that should come.
const PATIENCE_MILLISECONDS = 5000;
/// How long a queued player looks on its own continent before accepting anyone (the service's
/// `QUEUE_WIDENING_MILLISECONDS`).
const WIDENING_MILLISECONDS = 20_000;
/// How long a test waits to be sure a message does not come.
const QUIET_MILLISECONDS = 750;

/// The lobby protocol this test speaks (`LOBBY_PROTOCOL_VERSION`), said on every seat request.
const LOBBY_VERSION = 3;
const LOBBY = `lobby=${LOBBY_VERSION}`;

const digest = (fill) => fill.repeat(64);
/// A match key, and the lobby version, as a seat request's query.
const key = ({ protocol = 1, engine = "0.1.0+smoke", data = digest("a") } = {}) =>
  `protocol=${protocol}&engine=${encodeURIComponent(engine).replaceAll("+", "%2B")}&data=${data}&${LOBBY}`;

let failures = 0;
async function check(name, body) {
  checksStarted += 1;
  testAddress = `${TEST_ADDRESS_NETWORK}${checksStarted}`;
  addressesUsed.add(testAddress);
  try {
    expect(checksStarted <= LAST_TEST_ADDRESS_HOST, "more checks than test addresses");
    await body();
    console.log(`ok    ${name}`);
  } catch (error) {
    failures += 1;
    console.log(`FAIL  ${name}: ${error.message}`);
  }
}
function expect(condition, message) {
  if (!condition) throw new Error(message);
}
/// JSON for a message, with every relay username and credential hidden: a seat's credential opens
/// the relay for two hours, and nothing this test prints may carry one.
function printed(value) {
  return JSON.stringify(value, (name, field) =>
    name === "username" || name === "credential" ? "<redacted>" : field,
  );
}

function same(actual, expected, what) {
  const [left, right] = [printed(actual), printed(expected)];
  expect(left === right, `${what}: got ${left}, expected ${right}`);
}

/// A socket whose messages are read in order, and whose refusal or close can be awaited.
/// Every room code a seat of this run carried: none may reach the provider.
const codesSeen = new Set();

function open(path, at = socketBase, address = testAddress) {
  const socket = new WebSocket(`${at}${path}`, { headers: { "CF-Connecting-IP": address } });
  const messages = [];
  const waiting = [];
  let opened;
  const result = {
    socket,
    opened: new Promise((resolve) => (opened = resolve)),
    closed: new Promise((resolve) => socket.addEventListener("close", (event) => resolve(event))),
    next(timeout = PATIENCE_MILLISECONDS) {
      if (messages.length) return Promise.resolve(messages.shift());
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`no message on ${path} within ${timeout} ms`)), timeout);
        waiting.push((message) => {
          clearTimeout(timer);
          resolve(message);
        });
      });
    },
    async nothingWithin(milliseconds = QUIET_MILLISECONDS) {
      await new Promise((resolve) => setTimeout(resolve, milliseconds));
      expect(messages.length === 0, `unexpected message on ${path}: ${printed(messages[0])}`);
    },
    send(value) {
      socket.send(JSON.stringify(value));
    },
    sendText(text) {
      socket.send(text);
    },
    close() {
      socket.close();
      return result.closed;
    },
  };
  socket.addEventListener("open", () => opened(true));
  socket.addEventListener("error", () => opened(false));
  socket.addEventListener("message", (event) => {
    const message = JSON.parse(event.data);
    if (message?.Seated?.code) codesSeen.add(message.Seated.code);
    const reader = waiting.shift();
    if (reader) reader(message);
    else messages.push(message);
  });
  return result;
}

/// The one reply of a lobby socket, which must then close.
async function reply(path, at = socketBase) {
  const socket = open(path, at);
  const message = await socket.next();
  await socket.closed;
  return message;
}

async function refusedBeforeOpening(path) {
  const socket = open(path);
  expect((await socket.opened) === false, `${path} opened`);
}

await check("info", async () => {
  const response = await fetch(`${base}/v1/info`);
  same(response.status, 200, "status");
  const information = await response.json();
  same(information.lobby_protocol, LOBBY_VERSION, "lobby protocol");
  same(information.ice_servers, [DEFAULT_STUN], "info shows only servers without credentials");
  expect(Array.isArray(information.ice_servers) && information.ice_servers.length > 0, "no ICE servers");
  same(response.headers.get("access-control-allow-origin"), "*", "allowed origin");
});

await check("info answers a preflight from any origin", async () => {
  const response = await fetch(`${base}/v1/info`, {
    method: "OPTIONS",
    headers: { Origin: "https://elsewhere.example", "Access-Control-Request-Method": "GET" },
  });
  same(response.status, 204, "status");
  same(response.headers.get("access-control-allow-origin"), "*", "allowed origin");
  expect(response.headers.get("access-control-allow-methods")?.includes("GET"), "GET not allowed");
});

/// Places the requests pretend.
const NEAR_SA = "test_position=-22.9,-43.2";
const NEAR_EU = "test_position=38.7,-9.1";
const NEAR_SA_COORDINATES = { latitude: -22.9, longitude: -43.2 };
const NEAR_EU_COORDINATES = { latitude: 38.7, longitude: -9.1 };

/// Checks that each registration carried the check's address and the coordinates the request
/// pretended, in order.
function expectRegistered(registrations, places) {
  same(registrations.length, places.length, "registrations");
  registrations.forEach((registration, index) => {
    const { address, latitude, longitude } = registration.body;
    same({ address, latitude, longitude }, { address: testAddress, ...places[index] }, `registration ${index}`);
  });
}

/// A seat's servers read the way a game reads them (`netplay-protocol`'s `usable_ice_servers`, and
/// a native player's need of TURN over UDP): the STUN URLs, and the relays it could use.
function readServers(seat) {
  const servers = seat.ice_servers;
  expect(Array.isArray(servers) && servers.length <= 8, `seat ${seat.seat}: at most eight servers`);
  const stun = servers.filter((server) => typeof server === "string");
  expect(stun.every((url) => /^stun:[a-z0-9.-]+(:\d+)?$/.test(url)), `seat ${seat.seat}: STUN URLs`);
  const relays = servers.filter((server) => typeof server === "object");
  for (const relay of relays) {
    expect(typeof relay.name === "string", "a relay has a name");
    expect(Array.isArray(relay.urls) && relay.urls.length >= 1 && relay.urls.length <= 8, "a relay's URLs");
    expect(relay.urls.every((url) => /^turns?:[a-z0-9.-]+(:\d+)?(\?transport=(udp|tcp))?$/.test(url)), "relay URLs");
    expect(relay.urls.some((url) => /^turn:[^?]*(\?transport=udp)?$/.test(url)), "a turn: URL over UDP");
    for (const field of ["username", "credential"]) {
      expect(typeof relay[field] === "string" && relay[field].length >= 1 && relay[field].length <= 256, `the relay's ${field} (not printed)`);
    }
  }
  return { stun, relays };
}

/// Checks that each seat carries the plain STUN server first and, with the stub provider in its
/// usual mode, the stub's relay: one per seat, credentials of their own.
function expectSeats(seats) {
  const relays = [];
  for (const seat of seats) {
    const servers = readServers(seat);
    same(servers.stun, [DEFAULT_STUN], `seat ${seat.seat}'s STUN servers`);
    same(seat.ice_servers[0], DEFAULT_STUN, "the plain server comes first");
    same(servers.relays.length, stub ? 1 : 0, `seat ${seat.seat}'s relays`);
    if (stub) {
      same([servers.relays[0].name, servers.relays[0].urls], [SEAT_RELAY_NAME, [STUB_RELAY_URL]], "the stub's relay");
      relays.push(servers.relays[0]);
    }
  }
  expect(new Set(relays.map((relay) => relay.username)).size === relays.length, "two seats share a credential");
  return relays;
}

/// Checks that each seat carries the plain STUN server alone.
function expectStunOnly(seats) {
  for (const seat of seats) same(seat.ice_servers, [DEFAULT_STUN], `seat ${seat.seat}'s ICE servers`);
}

let room;
await check("create a room, join it with the same key", async () => {
  const registered = stub?.nextRequests(CLIENTS, 2);
  const created = await reply(`/v1/rooms/new?${key()}&${NEAR_SA}`);
  expect(created.Seated, `not seated: ${printed(created)}`);
  same(created.Seated.seat, 0, "creator's seat");
  same(created.Seated.quick_match, false, "quick match");
  expect(/^\d{6}$/.test(created.Seated.code), `bad code ${created.Seated.code}`);
  const joined = await reply(`/v1/rooms/${created.Seated.code}/join?${key()}&${NEAR_EU}`);
  expect(joined.Seated, `not seated: ${printed(joined)}`);
  same(joined.Seated.seat, 1, "joiner's seat");
  same(joined.Seated.code, created.Seated.code, "code");
  expect(joined.Seated.token !== created.Seated.token, "the seats share a token");
  const relays = expectSeats([created.Seated, joined.Seated]);
  if (stub) {
    // An invite's player is registered with their address and place, then asked for by token.
    expectRegistered(await registered, [NEAR_SA_COORDINATES, NEAR_EU_COORDINATES]);
    expect(relays.every((relay) => /^stub\.token-\d+\.first$/.test(relay.username)), "an invite's credential without a token");
  }
  room = { code: created.Seated.code, tokens: [created.Seated.token, joined.Seated.token] };
});

await check("a client of an older lobby protocol is refused before it is seated", async () => {
  const upgrade = { Refused: { ProtocolDiffers: { room: LOBBY_VERSION } } };
  const without = key().replace(`&${LOBBY}`, "");
  const older = key().replace(LOBBY, `lobby=${LOBBY_VERSION - 1}`);
  same(await reply(`/v1/rooms/new?${without}`), upgrade, "create without a version");
  same(await reply(`/v1/rooms/new?${older}`), upgrade, "create with an older version");
  same(await reply(`/v1/rooms/${room.code}/join?${without}`), upgrade, "join without a version");
  same(await reply(`/v1/queue?${older}&test_continent=EU`), upgrade, "queue with an older version");
});

await check("a third join is refused: RoomFull", async () => {
  same(await reply(`/v1/rooms/${room.code}/join?${key()}`), { Refused: "RoomFull" }, "reply");
});

await check("a different key is refused, the first difference named", async () => {
  const created = await reply(`/v1/rooms/new?${key()}`);
  const code = created.Seated.code;
  same(
    await reply(`/v1/rooms/${code}/join?${key({ protocol: 2, engine: "0.2.0" })}`),
    { Refused: { ProtocolDiffers: { room: 1 } } },
    "protocol",
  );
  same(
    await reply(`/v1/rooms/${code}/join?${key({ engine: "0.2.0", data: digest("b") })}`),
    { Refused: { EngineVersionDiffers: { room: "0.1.0+smoke" } } },
    "engine",
  );
  same(await reply(`/v1/rooms/${code}/join?${key({ data: digest("b") })}`), { Refused: "GameDataDiffers" }, "data");
  // The refusals did not take the seat.
  same((await reply(`/v1/rooms/${code}/join?${key()}`)).Seated?.seat, 1, "seat after refusals");
});

await check("an unknown code is refused: RoomNotFound", async () => {
  const unknown = room.code === "999999" ? "999998" : "999999";
  same(await reply(`/v1/rooms/${unknown}/join?${key()}`), { Refused: "RoomNotFound" }, "reply");
});

await check("a malformed key or code is refused: BadRequest", async () => {
  same(await reply(`/v1/rooms/new?protocol=1&engine=x&data=zz&${LOBBY}`), { Refused: "BadRequest" }, "key");
  same(await reply(`/v1/rooms/12a456/join?${key()}`), { Refused: "BadRequest" }, "code");
  same(await reply(`/v1/queue?protocol=1&engine=x&${LOBBY}`), { Refused: "BadRequest" }, "queue key");
});

await check("signal sockets speak matchbox's protocol", async () => {
  const signal = (seat) => open(`/v1/rooms/${room.code}/signal?token=${room.tokens[seat]}`);
  const first = signal(0);
  const firstId = (await first.next()).IdAssigned;
  expect(firstId, "the first seat has no id");
  const second = signal(1);
  const secondId = (await second.next()).IdAssigned;
  expect(secondId && secondId !== firstId, "the second seat has no id of its own");
  same(await first.next(), { NewPeer: secondId }, "the first seat hears of the second");
  await second.nothingWithin();

  // matchbox's keep-alive, which the room ignores.
  first.send("KeepAlive");
  const offer = { Offer: "v=0 an offer" };
  first.send({ Signal: { receiver: secondId, data: offer } });
  same(await second.next(), { Signal: { sender: firstId, data: offer } }, "forwarded offer");
  second.send({ Signal: { receiver: firstId, data: { Answer: "an answer" } } });
  same(await first.next(), { Signal: { sender: secondId, data: { Answer: "an answer" } } }, "forwarded answer");

  await refusedBeforeOpening(`/v1/rooms/${room.code}/signal?token=${room.tokens[0]}`);
  await refusedBeforeOpening(`/v1/rooms/${room.code}/signal?token=${"0".repeat(32)}`);
  await refusedBeforeOpening(`/v1/rooms/${room.code}/signal`);

  await second.close();
  same(await first.next(), { PeerLeft: secondId }, "the first seat hears the second leave");
  await first.close();
});

await check("a text frame over 16 KiB closes the socket", async () => {
  const socket = open(`/v1/rooms/${room.code}/signal?token=${room.tokens[0]}`);
  await socket.next();
  socket.sendText("x".repeat(16 * 1024 + 1));
  same((await socket.closed).code, 1009, "close code");
});

await check("two queue sockets with the same key meet", async () => {
  const registered = stub?.nextRequests(CLIENTS, 2);
  const queueKey = key({ data: digest("c") });
  const first = open(`/v1/queue?${queueKey}&test_continent=EU&${NEAR_EU}`);
  same(await first.next(), "Queued", "first reply");
  // Placed on the same continent, so that they meet.
  const second = open(`/v1/queue?${queueKey}&test_continent=EU&${NEAR_SA}`);
  const secondSeat = (await second.next()).Seated;
  const firstSeat = (await first.next()).Seated;
  expect(firstSeat && secondSeat, "not both seated");
  same([firstSeat.seat, secondSeat.seat], [0, 1], "seats");
  same(firstSeat.code, secondSeat.code, "code");
  same([firstSeat.quick_match, secondSeat.quick_match], [true, true], "quick match");
  const relays = expectSeats([firstSeat, secondSeat]);
  if (stub) {
    // A queued player is registered at queue entry with their place; their seat by token alone.
    expectRegistered(await registered, [NEAR_EU_COORDINATES, NEAR_SA_COORDINATES]);
    expect(relays.every((relay) => /^stub\.token-\d+\.first$/.test(relay.username)), "a queue's credential without a token");
  }
  await Promise.all([first.closed, second.closed]);

  const signal = open(`/v1/rooms/${secondSeat.code}/signal?token=${secondSeat.token}`);
  expect((await signal.next()).IdAssigned, "the queue's seat does not open the room");
  await signal.close();
  same(await reply(`/v1/rooms/${firstSeat.code}/join?${queueKey}`), { Refused: "RoomFull" }, "join a queue room");
});

await check("two queue sockets with different keys do not meet", async () => {
  const first = open(`/v1/queue?${key({ data: digest("d") })}&test_continent=EU`);
  const second = open(`/v1/queue?${key({ data: digest("e") })}&test_continent=EU`);
  same(await first.next(), "Queued", "first reply");
  same(await second.next(), "Queued", "second reply");
  await first.nothingWithin();
  await second.nothingWithin();
  await Promise.all([first.close(), second.close()]);
});

await check("closing a queue socket leaves the queue", async () => {
  const queueKey = key({ data: digest("f") });
  const leaver = open(`/v1/queue?${queueKey}&test_continent=EU`);
  same(await leaver.next(), "Queued", "leaver's reply");
  await leaver.close();
  // The close reaches the matchmaker a moment later.
  await new Promise((resolve) => setTimeout(resolve, QUIET_MILLISECONDS));
  const first = open(`/v1/queue?${queueKey}&test_continent=EU`);
  same(await first.next(), "Queued", "the next one waits instead of meeting the leaver");
  const second = open(`/v1/queue?${queueKey}&test_continent=EU`);
  same((await second.next()).Seated?.seat, 1, "the one after meets them");
  same((await first.next()).Seated?.seat, 0, "and they get the first seat");
});

await check("a waiter who leaves while others arrive leaves nobody stranded", async () => {
  // A waits. B and C arrive together and A leaves at once, so B's pairing with A may be in flight
  // when A goes. Whatever the order, at most one of B and C may be left waiting.
  const queueKey = key({ data: digest("9") });
  const leaver = open(`/v1/queue?${queueKey}&test_continent=EU`);
  same(await leaver.next(), "Queued", "A's reply");
  const arrivals = [open(`/v1/queue?${queueKey}&test_continent=EU`), open(`/v1/queue?${queueKey}&test_continent=EU`)];
  leaver.socket.close();
  const seats = [];
  let waiting = 0;
  for (const arrival of arrivals) {
    let message = await arrival.next();
    if (message === "Queued") {
      message = await arrival.next(QUIET_MILLISECONDS * 2).catch(() => "still waiting");
    }
    if (message === "still waiting") waiting += 1;
    else seats.push(message.Seated);
  }
  expect(waiting <= 1, "B and C both wait");
  if (seats.length === 2) {
    same(seats[0].code, seats[1].code, "B and C share a room");
    same(seats.map((seat) => seat.seat).sort(), [0, 1], "B and C's seats");
  }
  await Promise.all(arrivals.map((arrival) => arrival.close()));
});

const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

await check("two waiters on one continent meet at once, even when the first has widened", async () => {
  const queueKey = key({ data: digest("7") });
  const first = open(`/v1/queue?${queueKey}&test_continent=SA`);
  same(await first.next(), "Queued", "first reply");
  await sleep(WIDENING_MILLISECONDS + QUIET_MILLISECONDS);
  const second = open(`/v1/queue?${queueKey}&test_continent=SA`);
  same((await second.next()).Seated?.seat, 1, "the newcomer is seated at once");
  same((await first.next()).Seated?.seat, 0, "the widened waiter gets the first seat");
});

await check("two waiters on different continents meet only once both have widened", async () => {
  const queueKey = key({ data: digest("8") });
  /// The second arrives this long after the first, so the first widens alone for a while.
  const gap = 2_000;
  const first = open(`/v1/queue?${queueKey}&test_continent=EU`);
  same(await first.next(), "Queued", "first reply");
  await sleep(gap);
  const second = open(`/v1/queue?${queueKey}&test_continent=OC`);
  same(await second.next(), "Queued", "the newcomer from elsewhere waits");
  // The first has widened, the second has not yet.
  await sleep(WIDENING_MILLISECONDS - gap + QUIET_MILLISECONDS);
  await first.nothingWithin(0);
  await second.nothingWithin(0);
  const seats = [await first.next(gap + PATIENCE_MILLISECONDS), await second.next()];
  same(seats.map((seat) => seat.Seated?.seat), [0, 1], "seats once both widened");
  same(seats[0].Seated.code, seats[1].Seated.code, "code");
});

await check("two waiters of unknown continent meet at once", async () => {
  const queueKey = key({ data: digest("6") });
  const first = open(`/v1/queue?${queueKey}&test_continent=unknown`);
  same(await first.next(), "Queued", "first reply");
  const second = open(`/v1/queue?${queueKey}&test_continent=unknown`);
  same((await second.next()).Seated?.seat, 1, "the newcomer is seated at once");
  same((await first.next()).Seated?.seat, 0, "the first gets the first seat");
});

/// The request limits of `wrangler.jsonc`, which `wrangler dev` applies as Cloudflare does: its
/// `ratelimits` by binding name, read with the file's whole-line comments left out.
const REQUEST_LIMITS = Object.fromEntries(
  JSON.parse(
    readFileSync(new URL("../wrangler.jsonc", import.meta.url), "utf8")
      .split("\n")
      .filter((line) => !line.trimStart().startsWith("//"))
      .join("\n"),
  ).ratelimits.map(({ name, simple }) => [name, simple]),
);
const TOO_MANY_REQUESTS = 429;
/// The close code of a socket that did what it was opened for (RFC 6455).
const NORMAL_CLOSURE = 1000;
const BUSY = { Refused: "Busy" };

/// The first reply of a seat request from `address`, and, when it is the refusal `Busy`, the close
/// the service follows it with; any other socket is closed by the test.
async function firstReply(path, address) {
  const socket = open(path, socketBase, address);
  const message = await socket.next();
  if (printed(message) === printed(BUSY)) return { message, closed: await socket.closed };
  await socket.close();
  return { message };
}

/// A /64 of the IPv6 documentation network (RFC 3849) that no earlier run used, since the limits'
/// counters outlive a run of `wrangler dev`. Its groups have four hex digits, none of them zero, so
/// the service writes its addresses as this test does.
function freshNetwork() {
  const group = () => (0x1000 + randomInt(0xf000)).toString(16);
  return `2001:db8:${group()}:${group()}`;
}

for (const [binding, seatRequest] of [
  // Each entry in a queue of its own, which it leaves at once: nobody is paired.
  ["QUEUE_ENTRY_LIMIT", (index) => `/v1/queue?${key({ data: index.toString(16).padStart(64, "0") })}&test_continent=EU`],
  ["INVITE_LIMIT", () => `/v1/rooms/new?${key()}`],
  ["JOIN_LIMIT", () => `/v1/rooms/000000/join?${key()}`],
]) {
  await check(`past ${binding}, a /64 is refused as busy, and no relay provider is asked`, async () => {
    const { limit, period } = REQUEST_LIMITS[binding] ?? {};
    expect(limit > 0 && period > 0, `${binding} is not in wrangler.jsonc`);
    // Every request from another address of the same /64: they count together.
    const network = freshNetwork();
    const nextAddress = (index) => {
      const address = `${network}::${index.toString(16)}`;
      addressesUsed.add(address);
      return address;
    };
    let served = 0;
    let refusal;
    let providerAsked = 0;
    let index = 1;
    for (; index <= 2 * limit + 1 && !refusal; index += 1) {
      const before = stub?.requests.length ?? 0;
      const answer = await firstReply(seatRequest(index), nextAddress(index));
      if (answer.closed) {
        refusal = answer;
        providerAsked = (stub?.requests.length ?? 0) - before;
      } else served += 1;
    }
    expect(refusal, `${served} requests served, none refused`);
    // A window that turns over among the requests lets up to twice the limit through.
    expect(served >= limit && served <= 2 * limit, `${served} served before the refusal; the limit is ${limit}`);
    same(refusal.closed.code, NORMAL_CLOSURE, "the refused socket's close");
    same(providerAsked, 0, "requests to the provider for the refused one");
    // A request that is not a WebSocket is told how long to wait.
    const before = stub?.requests.length ?? 0;
    const plain = await fetch(`${base}${seatRequest(index)}`, { headers: { "CF-Connecting-IP": nextAddress(index) } });
    same(plain.status, TOO_MANY_REQUESTS, "a plain request's status");
    same(plain.headers.get("retry-after"), String(period), "Retry-After");
    same(await plain.json(), BUSY, "a plain request's body");
    same((stub?.requests.length ?? 0) - before, 0, "requests to the provider for the plain one");
    // Another /64 is counted on its own.
    const elsewhere = `${freshNetwork()}::1`;
    addressesUsed.add(elsewhere);
    const other = await firstReply(seatRequest(0), elsewhere);
    expect(!other.closed, `another /64 refused: ${printed(other.message)}`);
    console.log(`      ${served} served, then refused`);
  });
}

if (stub) {
  const elapsedSince = (start) => Date.now() - start;
  /// How long a new room's seat takes from asking to the reply, and the seat.
  async function timedSeat(at = socketBase) {
    const start = Date.now();
    const message = await reply(`/v1/rooms/new?${key()}&${NEAR_SA}`, at);
    expect(message.Seated, `not seated: ${printed(message)}`);
    return { milliseconds: elapsedSince(start), seat: message.Seated };
  }
  /// The control: the slowest of three seats from a service without a provider, or, without one,
  /// from this service with a provider that answers at once with no relay.
  let control = 0;
  await check("control: a seat without a relay provider", async () => {
    if (!controlBase) stub.setMode(CREDENTIALS, "no-relay");
    for (let attempt = 0; attempt < 3; attempt += 1) {
      const { milliseconds, seat } = await timedSeat(controlBase ? controlBase.replace(/^http/, "ws") : socketBase);
      expectStunOnly([seat]);
      control = Math.max(control, milliseconds);
    }
    console.log(`      control seat: ${control} ms (${controlBase ? "no provider" : "a provider with no relay"})`);
    stub.setMode(CREDENTIALS, "relay");
  });

  for (const [mode, settings] of [
    ["down", {}],
    ["slow", { slow: SEAT_CREDENTIALS_ALLOWANCE + 1_000 }],
    ["stall", {}],
    ["nonsense", {}],
    ["oversized", {}],
    ["expired", {}],
    ["zero", {}],
    ["no-relay", {}],
    // A credential that would outlive the room is refused, not shortened: the lobby cannot shorten it.
    ["long", {}],
    // The seat's relay is the first entry; a usable second one does not stand in for it.
    ["first-bad", {}],
  ]) {
    await check(`an invite's seat comes with STUN only, in time, when the provider is ${mode}`, async () => {
      stub.closeGate();
      stub.setMode(CREDENTIALS, mode, settings);
      const asked = stub.nextRequests(CREDENTIALS);
      const { milliseconds, seat } = await timedSeat();
      expectStunOnly([seat]);
      const bound = control + SEAT_CREDENTIALS_ALLOWANCE + MARGIN_MILLISECONDS;
      expect(milliseconds <= bound, `the seat took ${milliseconds} ms, over ${bound} ms`);
      console.log(`      seat in ${milliseconds} ms`);
      if (mode === "slow" || mode === "stall") {
        // The service let go of the request it stopped waiting for.
        const [request] = await asked;
        await sleep(QUIET_MILLISECONDS);
        expect(request.abandoned, "the provider's request was not abandoned");
      }
      stub.openGate();
      stub.setMode(CREDENTIALS, "relay");
    });
  }

  for (const [mode, settings] of [
    ["down", {}],
    ["slow", { slow: CLIENT_REGISTRATION_ALLOWANCE + 1_000 }],
    ["no-relay", {}],
    ["nonsense", {}],
  ]) {
    await check(`an invite's seat comes with STUN only, in time, when registering its player is ${mode}`, async () => {
      stub.setMode(CLIENTS, mode, settings);
      const before = stub.requests.length;
      const { milliseconds, seat } = await timedSeat();
      expectStunOnly([seat]);
      const bound = control + SEAT_CREDENTIALS_ALLOWANCE + MARGIN_MILLISECONDS;
      expect(milliseconds <= bound, `the seat took ${milliseconds} ms, over ${bound} ms`);
      const credentialsAsked = stub.requests.slice(before).filter((request) => request.url === CREDENTIALS);
      same(credentialsAsked.length, 0, "credentials asked without a token");
      console.log(`      seat in ${milliseconds} ms`);
      stub.setMode(CLIENTS, "relay");
    });
  }

  await check("an invite's registration and credential share the seat's allowance", async () => {
    // Each call within its own allowance, the two together past the seat's.
    const registration = CLIENT_REGISTRATION_ALLOWANCE - 200;
    stub.setMode(CLIENTS, "slow", { slow: registration });
    stub.setMode(CREDENTIALS, "slow", { slow: SEAT_CREDENTIALS_ALLOWANCE - registration + 300 });
    const asked = stub.nextRequests(CREDENTIALS);
    const { milliseconds, seat } = await timedSeat();
    expectStunOnly([seat]);
    const bound = control + SEAT_CREDENTIALS_ALLOWANCE + MARGIN_MILLISECONDS;
    expect(milliseconds <= bound, `the seat took ${milliseconds} ms, over ${bound} ms`);
    const [request] = await asked;
    await sleep(QUIET_MILLISECONDS);
    expect(request.abandoned, "the credential's request was not abandoned");
    console.log(`      seat in ${milliseconds} ms`);
    stub.setMode(CLIENTS, "relay");
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("an invite's seat carries a relay whose lifetime the provider cut", async () => {
    stub.setMode(CREDENTIALS, "cut");
    const { seat } = await timedSeat();
    const { relays } = readServers(seat);
    same(relays.length, 1, "relays");
    same(relays[0].urls, [STUB_RELAY_URL], "the relay");
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("an invite's seat carries the first of several entries, and only it", async () => {
    stub.setMode(CREDENTIALS, "many");
    const { seat } = await timedSeat();
    const { relays } = readServers(seat);
    same(relays.length, 1, "relays");
    same(relays[0].urls, [STUB_RELAY_URL], "the first entry's URLs");
    expect(/\.first$/.test(relays[0].username), "not the first entry's credential");
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("a queued pair comes with STUN only, in time, when the provider is slow and stalls", async () => {
    stub.closeGate();
    stub.setMode(CLIENTS, "slow", { slow: CLIENT_REGISTRATION_ALLOWANCE + 1_000 });
    const queueKey = key({ data: digest("1") });
    let start = Date.now();
    const first = open(`/v1/queue?${queueKey}&test_continent=EU`);
    same(await first.next(), "Queued", "first reply");
    const queued = elapsedSince(start);
    expect(queued <= control + CLIENT_REGISTRATION_ALLOWANCE + MARGIN_MILLISECONDS, `queued in ${queued} ms`);
    stub.setMode(CREDENTIALS, "stall");
    start = Date.now();
    const second = open(`/v1/queue?${queueKey}&test_continent=EU`);
    const secondSeat = (await second.next()).Seated;
    const firstSeat = (await first.next()).Seated;
    const seated = elapsedSince(start);
    expect(firstSeat && secondSeat, "not both seated");
    expectStunOnly([firstSeat, secondSeat]);
    const bound = control + CLIENT_REGISTRATION_ALLOWANCE + SEAT_CREDENTIALS_ALLOWANCE + MARGIN_MILLISECONDS;
    expect(seated <= bound, `the pair took ${seated} ms, over ${bound} ms`);
    console.log(`      queued in ${queued} ms, seated in ${seated} ms`);
    stub.openGate();
    stub.setMode(CLIENTS, "relay");
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("a pair that changes while the provider answers: the replacement gets STUN only", async () => {
    // A waits. B arrives, and its pair's relays are asked for (A's and B's), which the stub holds.
    // A leaves, C arrives and waits, the gate opens: B and C share a room, and C carries no relay,
    // never the one asked for A.
    stub.closeGate();
    stub.setMode(CREDENTIALS, "hold");
    const queueKey = key({ data: digest("2") });
    const aRegistered = stub.nextRequests(CLIENTS);
    const a = open(`/v1/queue?${queueKey}&test_continent=EU`);
    same(await a.next(), "Queued", "A's reply");
    const [aClient] = await aRegistered;
    const held = stub.nextRequests(CREDENTIALS, 2);
    const b = open(`/v1/queue?${queueKey}&test_continent=EU`);
    const asked = await held;
    same(
      asked.map((request) => request.body.client_token).includes(aClient.token),
      true,
      "A's relay was asked for",
    );
    const closed = await a.close();
    // The matchmaker answers a closing socket itself: this reason says it has seen A leave.
    const observed = closed.reason === "left the queue";
    if (!observed) await sleep(QUIET_MILLISECONDS / 3);
    const c = open(`/v1/queue?${queueKey}&test_continent=EU`);
    same(await c.next(), "Queued", "C waits: B is not waiting yet");
    stub.openGate();
    const bSeat = (await b.next()).Seated;
    const cSeat = (await c.next()).Seated;
    expect(bSeat && cSeat, "B and C are not both seated");
    same(bSeat.code, cSeat.code, "B and C share a room");
    same([cSeat.seat, bSeat.seat], [0, 1], "C waited longer");
    const cServers = readServers(cSeat);
    expect(!JSON.stringify(cSeat).includes(aClient.token), "C carries the credential asked for A");
    same(cServers.relays.length, 0, "C's relays");
    const bRelays = readServers(bSeat).relays;
    same(bRelays.length, 1, "B keeps the relay asked for it");
    expect(!bRelays[0].username.includes(`.${aClient.token}.`), "B carries A's credential");
    console.log(`      A's close ${observed ? "was answered by the matchmaker" : "was waited for"}`);
    await Promise.all([b.closed, c.closed]);
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("an alarm seats two pairs within its own allowance when the provider holds", async () => {
    // Four players of four continents meet only once they widen, so the matchmaker's alarm pairs
    // them, two pairs in one alarm when the first pair's wait lets the others widen.
    stub.closeGate();
    stub.setMode(CREDENTIALS, "hold");
    const queueKey = key({ data: digest("3") });
    const waiters = [];
    for (const continent of ["EU", "OC", "AF", "AS"]) {
      const waiter = open(`/v1/queue?${queueKey}&test_continent=${continent}`);
      same(await waiter.next(), "Queued", `${continent}'s reply`);
      waiters.push(waiter);
    }
    const lastArrival = Date.now();
    const patience = WIDENING_MILLISECONDS + ALARM_ALLOWANCE + MARGIN_MILLISECONDS + PATIENCE_MILLISECONDS;
    const seats = await Promise.all(waiters.map(async (waiter) => (await waiter.next(patience)).Seated));
    const seated = elapsedSince(lastArrival) - WIDENING_MILLISECONDS;
    expect(seats.every(Boolean), "not all seated");
    expectStunOnly(seats);
    same([seats[0].code === seats[1].code, seats[2].code === seats[3].code], [true, true], "the pairs");
    same(seats.map((seat) => seat.seat), [0, 1, 0, 1], "seats");
    const bound = ALARM_ALLOWANCE + MARGIN_MILLISECONDS;
    expect(seated <= bound, `the last seat came ${seated} ms after the widening, over ${bound} ms`);
    console.log(`      the last seat came ${seated} ms after the last widening`);
    stub.openGate();
    stub.setMode(CREDENTIALS, "relay");
  });

  await check("a waiter whose token expired is asked no relay, and its next entry gets a fresh token", async () => {
    // A's token lasts two seconds; A waits longer, then B arrives. The waiter's socket says nothing
    // while it waits, so the lobby has no request of A's to register A again with: A is seated
    // without a relay and without its address being sent again, and B, registered as it arrived,
    // with one. Then A and B enter again, as players do for another match, and are registered anew.
    const shortSeconds = 2;
    const queueKey = key({ data: digest("4") });
    stub.setTokenSeconds(shortSeconds);
    const aRegistered = stub.nextRequests(CLIENTS);
    const a = open(`/v1/queue?${queueKey}&test_continent=EU`);
    same(await a.next(), "Queued", "A's reply");
    const [aClient] = await aRegistered;
    stub.setTokenSeconds();
    await sleep(shortSeconds * 1_000 + 1_500);
    const before = stub.requests.length;
    const b = open(`/v1/queue?${queueKey}&test_continent=EU`);
    const bSeat = (await b.next()).Seated;
    const aSeat = (await a.next()).Seated;
    expect(aSeat && bSeat, "A and B are not both seated");
    same(readServers(aSeat).relays.length, 0, "A's relays, its token expired");
    same(readServers(bSeat).relays.length, 1, "B's relays");
    const since = stub.requests.slice(before);
    same(since.filter((request) => request.url === CLIENTS).length, 1, "registrations: B's alone");
    const asked = since.filter((request) => request.url === CREDENTIALS);
    same(asked.length, 1, "credentials asked: B's alone");
    expect(asked[0].body.client_token !== aClient.token, "A's expired token was sent");
    await Promise.all([a.closed, b.closed]);

    const againKey = key({ data: digest("5") });
    const registered = stub.nextRequests(CLIENTS, 2);
    const aAgain = open(`/v1/queue?${againKey}&test_continent=EU`);
    same(await aAgain.next(), "Queued", "A's reply on entering again");
    const bAgain = open(`/v1/queue?${againKey}&test_continent=EU`);
    const seats = [(await aAgain.next()).Seated, (await bAgain.next()).Seated];
    const relays = expectSeats(seats);
    const fresh = (await registered).map((request) => request.token);
    expect(!fresh.includes(aClient.token), "a token given again");
    for (const [index, relay] of relays.entries()) {
      same(relay.username, `stub.${fresh[index]}.first`, `seat ${index}'s credential, by its fresh token`);
    }
  });

  await check("every request to the provider is one the contract allows", async () => {
    same(stub.violations, [], "requests the stub refused");
  });

  await check("no request to the provider carries a room code, nor the address outside its field", async () => {
    const playerHeaders = ["cf-connecting-ip", "x-forwarded-for", "upgrade", "cookie", "origin", "user-agent"];
    expect(stub.requests.length > 0, "the provider was never asked");
    for (const request of stub.requests) {
      same(request.headers.authorization, `Bearer ${STUB_KEY}`, "the key");
      for (const name of playerHeaders) expect(!(name in request.headers), `a request carries ${name}`);
      expect(!Object.keys(request.headers).some((name) => name.startsWith("sec-websocket")), "a socket header");
      const body = request.body;
      expect(body && typeof body === "object", `a body that is not JSON: ${request.url}`);
      if (request.url === CREDENTIALS) {
        // The token and the lifetime asked, nothing else: no address, label, expiry, place or relay.
        same(Object.keys(body).sort(), ["client_token", "ttl"], "a credentials request's members");
        expect(Number.isInteger(body.ttl) && body.ttl >= 1, `a ttl of ${body.ttl}`);
      } else {
        expect(addressesUsed.has(body.address), `a registered address no request said: ${body.address}`);
      }
      // An address, only in a registration's own field.
      const elsewhere = structuredClone(body);
      if (request.url === CLIENTS) delete elsewhere.address;
      const outside = [request.url, JSON.stringify(request.headers), JSON.stringify(elsewhere)].join(" ");
      for (const address of addressesUsed) {
        expect(!outside.includes(address), `an address outside its field: ${request.url}`);
      }
      // Every text the request holds, and every number of its body but the lifetime asked, which
      // counts seconds, compared whole with each code: a coordinate's digits may hold any six in a
      // row.
      const texts = [request.url, ...Object.values(request.headers)];
      const numbers = [];
      const walk = (value) => {
        if (typeof value === "string") texts.push(value);
        else if (typeof value === "number") numbers.push(value);
        else if (value && typeof value === "object") Object.values(value).forEach(walk);
      };
      const { ttl: _lifetime, ...rest } = body;
      walk(rest);
      for (const code of codesSeen) {
        const carried = texts.some((text) => text.includes(code)) || numbers.includes(Number(code));
        expect(!carried, `room code ${code} in a request to ${request.url}`);
      }
    }
    console.log(`      ${stub.requests.length} requests, ${codesSeen.size} room codes`);
  });

  await stub.close();
}

console.log(failures === 0 ? "all checks passed" : `${failures} check(s) failed`);
process.exit(failures === 0 ? 0 : 1);
