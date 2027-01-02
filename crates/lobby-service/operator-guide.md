# Operating the lobby service

How to test, deploy and configure `lobby-service`, and what it answers. The [README](README.md) says
what it needs and gets it running on your machine.

- [How the service is built](#how-the-service-is-built)
- [Running it locally](#running-it-locally) and [testing the relay provider](#testing-the-relay-provider)
- [Deploying it to your own account](#deploying-it-to-your-own-account)
- [Relays from a provider](#relays-from-a-provider): [the settings](#the-settings),
  [when the lobby asks](#when-the-lobby-asks), [what it accepts](#what-the-lobby-accepts),
  [the provider's contract](#the-relay-providers-contract) and [privacy](#privacy)
- [Endpoints](#endpoints)
- [Limits](#limits) and [request limits](#request-limits)
- [The free plan](#the-free-plan)

## How the service is built

The online service that pairs two retro-mugen players, by an invite code or from a queue, and carries the
WebRTC signalling that lets their games connect to each other directly. It never sees a button: once two peers are
connected, the match runs between them. How online play works as a whole, the queue and rollback
included, is in [`crates/netplay/online-play.md`](../netplay/online-play.md).

It is one Cloudflare Worker written in Rust ([`worker`](https://docs.rs/worker) 0.9, built with
`worker-build`) with two SQLite-backed Durable Object classes:

- `Room`, one per invite code: the match key, two seat tokens, whether the queue made it, and the
  two seats' signal sockets. It deletes itself two hours after it was made.
- `Matchmaker`, one per match key: the players waiting for a quick match.

Both hold their WebSockets through the hibernation API, so an idle room or queue costs nothing.

Players whose networks cannot reach each other directly need a TURN relay. The service runs none
and holds no relay secret: when an operator configures a **relay provider**, a separate service
that speaks the [contract below](#the-relay-providers-contract), the lobby asks it for each seat's
relay and credential. Without one, seats carry STUN servers alone.

It is a crate of the repository's workspace, and shares its `Cargo.lock` with the game. The types
it shares with the game are in [`netplay-protocol`](../netplay-protocol). Its tests run natively
from anywhere in the repository, with `cargo test -p lobby-service`. The Worker itself is built
from this directory: [`.cargo/config.toml`](.cargo/config.toml) here selects getrandom's `wasm_js`
backend for `wasm32-unknown-unknown`, and Cargo reads that file only when it runs in this directory
or below, so the flag never reaches the game's web build. The Worker's build profile, `worker`
(optimised for size), is in the root `Cargo.toml`, the only place Cargo reads profiles from.

## Running it locally

Install what the README's [Run from the checkout](README.md#run-from-the-checkout) lists. Then, from
this directory, start the service with the variable the smoke test needs:

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8787 --var QUEUE_TEST_CONTINENTS:allowed
```

Wrangler builds the Worker (`worker-build --profile worker`, into `build/`) and serves it, with its Durable Objects, on
`http://127.0.0.1:8787`. Nothing touches a Cloudflare account. `QUEUE_TEST_CONTINENTS` lets the
smoke test pretend where a request comes from (`test_continent=EU`, `test_position=-22.9,-43.2`);
it is read only on a loopback address, which a deployed Worker is never reached through, and never
belongs in `wrangler.jsonc`. In another terminal:

```sh
node tests/smoke.mjs http://127.0.0.1:8787   # every endpoint, once, and the request limits
cargo test -p lobby-service                   # the service's pure helpers
```

`wrangler dev` applies the [request limits](#request-limits) of `wrangler.jsonc` as Cloudflare
would, and keeps their counts in its local state. So that one check's requests never count with
another's, each check of the smoke test says its requests come from an address of its own, a
documentation address (`203.0.113.<n>`) in the `CF-Connecting-IP` header, which `wrangler dev`
passes on and Cloudflare would replace. The limits' own checks ask from a fresh IPv6 /64 each run
until they are refused: on the socket, then with `429` for a request that is not a WebSocket.

### Testing the relay provider

The smoke test can stand in for a relay provider: `tests/stub_provider.mjs` is a small Node
server that speaks the [contract](#the-relay-providers-contract), hands out tokens and fake
credentials for a relay at an example host (nothing connects to it), refuses any request the
contract does not allow, and can be told to be down, slow, stalled after its headers, held behind a
gate, to answer nonsense, an expired, cut or stretched credential, several entries or a first entry
no browser can use, or to hand out tokens that expire within seconds. Start a second local service
that reaches it
by its loopback address, with the stub's test key, on another port and with its own state:

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8788 --persist-to .wrangler/state-provider \
  --var QUEUE_TEST_CONTINENTS:allowed \
  --var RELAY_PROVIDER_ADDRESS:http://127.0.0.1:8790 --var RELAY_PROVIDER_KEY:a-local-test-key
node tests/smoke.mjs http://127.0.0.1:8788 --provider 8790 --control http://127.0.0.1:8787
```

The test starts the stub on port 8790 itself. With the stub answering, every seat, by invite and by
queue, must carry its relay, read the way a game reads it, and every registration the place the
request pretended. Then it checks, against the service on 8787 that runs without a provider
(`--control`): that a seat comes with STUN only, and no later than the allowance and a second after
a seat without a provider, when the stub is down, slow, stalls its body, or answers nonsense, a
credential already expired or outliving the room, or an unusable first entry, and when registering
an invite's player fails or leaves its credential too little time, and that the service let go of
a request it stopped waiting for; that a cut lifetime and the first of several entries still give
a relay; that a waiter who replaced one that left while the provider answered gets no relay, never
the one asked for the other; that a waiter whose token expired gets no relay and costs no call,
and gets a fresh token when it enters again; that one alarm seats two pairs within its own
allowance; that the stub refused no request; and that no request to the stub carries a room code,
nor the player's address outside a registration's own field, and that a
request refused by a limit asks the provider nothing. The provider checks take about a minute more
than the others.

## Deploying it to your own account

The repository holds no secret and names no deployment. Wrangler reads the account from the
environment:

```sh
export CLOUDFLARE_API_TOKEN=…    # a token allowed to edit Workers
export CLOUDFLARE_ACCOUNT_ID=…
npx wrangler@4.164.0 deploy
```

The first deploy creates the Worker and its two Durable Object classes (the `v1` migration in
`wrangler.jsonc`). Point the game at the Worker's address; the engine ships none. The
[request limits](#request-limits) each name a `namespace_id`, which holds their counts: change it
if your account already uses that number for another limit.

Cloudflare may keep a running room or queue on the version before for a few minutes after a
deploy. Meanwhile a player may be asked to update once and should simply try again.

The servers handed out:

- `ICE_SERVERS`, a plain variable: the STUN servers, comma separated (default
  `stun:stun.cloudflare.com:3478`). They need no credentials, and `GET /v1/info` shows them.
- A relay provider, optional, configured at deployment and never committed: see
  [Relays from a provider](#relays-from-a-provider).

Logging is off in `wrangler.jsonc` (no Workers Logs, invocation logs, traces or Logpush). Keep it off:
the signal socket's URL carries a seat token.

## Relays from a provider

A relay provider is a service that runs TURN relays, or rents them, and hands out a credential for
one on request. The lobby asks it for each seat's relay once the room has answered; the seat waits
for the answer only so long, and a seat that gets none, for any reason, is made with STUN alone.

### The settings

All three are optional:

- `RELAY_PROVIDER`, a [service binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/service-bindings/)
  to a provider Worker on the same account: a `"services": [{"binding": "RELAY_PROVIDER",
  "service": "<the provider Worker's name>"}]` entry in the configuration you deploy with, which
  this repository's `wrangler.jsonc` does not carry.
- `RELAY_PROVIDER_ADDRESS`, a plain variable: the `https://` origin of a provider elsewhere, with
  no path, given at every deployment, since a deploy replaces the variables:
  `npx wrangler@4.164.0 deploy --var RELAY_PROVIDER_ADDRESS:https://relays.example.org`.
  (`http://` is accepted on a loopback host only, for a stub on the machine that runs
  `wrangler dev`.)
- `RELAY_PROVIDER_KEY`, a Worker secret (`npx wrangler@4.164.0 secret put RELAY_PROVIDER_KEY`): the
  key the provider knows this lobby by, sent as a bearer key on either transport.

The binding is used when it is bound, the address only when nothing is bound under
`RELAY_PROVIDER`; a request that fails on one is never tried on the other. A `RELAY_PROVIDER` bound
to something that is not a service turns the provider off: the address is not used instead. Each request is made afresh: it carries the key, a JSON body and nothing of the
player's request (no URL, no header, no seat token), and follows no redirect. With no binding and
no address, or no key, the lobby asks nothing, uses nothing about the player but the continent the
queue pairs by and the address the [request limits](#request-limits) count, and seats carry the
STUN servers alone, as without relays. A misconfiguration (an address that is not an origin, a
`RELAY_PROVIDER` that is not a service, a transport without its key) is logged once, without its
value.

### When the lobby asks

The lobby asks in two steps, as the contract has it: it registers a player, with their address,
their country and, when known, their coordinates, for an opaque token; it then asks for
the player's credential with the token alone. It registers a player only while it handles a
request of theirs, so it never keeps an address to send later.

- **An invite** (`rooms/new`, `rooms/<code>/join`): once the room has answered, one
  `POST /v1/clients` for the player who made the request, then one `POST /v1/credentials` with the
  token answered. When the room's end is unknown (a room still running the version before a
  deploy), or Cloudflare gave no address, the lobby asks nothing.
- **The queue**: as a player enters it, one `POST /v1/clients`; the matchmaker keeps only the token
  answered and its expiry, with the waiting socket, and never sees the address or the coordinates.
  Once two players are paired and their room made, both seats are asked for together, each with its
  waiter's token. Nobody is reserved meanwhile: the pair is chosen again from the queue as it is when
  the provider has answered, and a relay goes only to the room, the seat and the waiter it was asked
  for, told by a random identifier each waiter gets as it enters. A waiter who replaced one that
  left is seated with STUN only, without asking again, and so is one queued by a version before the
  identifier, one without a token, and one whose token has expired: a waiting socket sends nothing
  the lobby could register its player again with. A player who enters the queue again, or makes an
  invite, for another match is registered anew.

Every credential is asked to last until the room ends, less a minute, the `ttl` in whole seconds:
the provider counts it from its own clock, which may read the request a little later. The provider
may grant less, and the lobby keeps the expiry it answers.

How long the lobby waits, from the request to the last byte of the answer (proposals, not yet
measured against a deployed provider):

| What | Allowance |
|---|---|
| `POST /v1/clients` at queue entry | 700 ms |
| An invite's seat: its `POST /v1/clients` (700 ms at most) and then its `POST /v1/credentials` | 1.5 s for the two |
| A newcomer's pair, both `POST /v1/credentials` asked together | 1.5 s |
| One alarm of the matchmaker, which may seat several pairs | 3 s in all, and at most 16 provider calls |

When an allowance runs out, the seats still to be made are made with STUN only. Of a pair, a seat
whose answer came in time keeps its relay when the other's is late. An answer is read up to 16 KiB,
counted as it arrives, which holds the largest the contract allows.

### What the lobby accepts

A token is 1 to 512 bytes of `[A-Za-z0-9_-]` with an expiry still to come. A credentials answer
holds at most four entries, and each must read as a game reads a seat's relay (one to eight URLs, no
text over 512 bytes), with a username and a credential of 1 to 256 bytes each, keeping at least one
URL a browser accepts; an answer with an entry that does not is no relay. A seat carries one relay,
the first entry, which must also keep a `turn:` URL over UDP, the only kind native players' WebRTC
uses; the others are not given. The answer's `expires_at` must be after the moment it was asked
for and no later than the room's end: a credential that would outlive the room is refused, since
the lobby cannot shorten it. The credential must still work when the seat is made: a seat whose
partner's answer kept it waiting is checked again then. Anything else, like any status other than
`200`, a body that is not JSON or a late answer, is no relay.

The seat gives the relay the name `provided`, which the game shows in its logs: the contract names
no relay.

### The relay provider's contract

Version 1. What a trusted service (a "caller", such as this lobby) and a relay provider say to
each other, enough to write either side. JSON over HTTP; every answer carries
`Cache-Control: no-store`. Times are Unix seconds. Both calls need
`Authorization: Bearer <project key>`. There is no public call, and no list of relays: a caller
never learns which relays exist.

A caller registers a player when they arrive and gets a token; when the player needs a relay, it
hands the token back and gets what the player's WebRTC stack needs. It never keeps the player's
address and never sends it twice. It treats every outcome other than a `200` carrying a usable
entry as "no relay": its player is served without one. A provider never makes a caller wait: it
answers or fails fast. There is no call that lists relays.

#### `POST /v1/clients`

```
request   {"address":"203.0.113.7",                 IPv4 or IPv6
           "country":"BR",                          optional: ISO 3166-1 alpha-2, or the two-character code the caller's ingress gives (such as `T1`)
           "latitude":-23.5,"longitude":-46.6}      optional, both or neither
200       {"client_token":"<opaque>","expires_at":1700001800}
400       malformed request (also: one coordinate without the other)
401       unknown or revoked key, or a disabled project
429       the project's limit is reached
503       the provider is not issuing
```

The token is opaque to the caller: at most 512 bytes of `[A-Za-z0-9_-]`, which the caller stores
and hands back, never reads. It is good until its `expires_at` (30 minutes), for the project that
asked, and for as many credentials as it is used for. A caller whose player waits longer
registers them again while it handles a request of theirs, or serves them without a relay.

#### `POST /v1/credentials`

```
request   {"client_token":"<opaque>",               required
           "ttl":7140}                              optional, whole seconds, at least 1
200       {"ice_servers":[{"urls":["turn:…","turns:…"],"username":"…","credential":"…"}],
           "expires_at":1700007140}
200       {"ice_servers":[],"reason":"no_relays"}   reasons: no_relays, blocked, client_unknown
400       malformed request (no token; a ttl that is not whole seconds, or below 1; any other
          member, such as an address)
401       unknown or revoked key, or a disabled project
429       the project's limit, or the player's, is reached
503       the provider is not issuing
```

- `client_unknown`: the token is expired, of another project, or not the provider's. `blocked`: the
  player may not have a relay; the caller learns no more.
- The provider decides how long a credential works: `ttl` asks for a lifetime, which the provider
  may cut, and the answer's `expires_at` is the one that holds. A caller never assumes its `ttl` was
  granted.
  A credential is checked when a player first reaches the relay, which for the maker of an invite
  is when the friend joins, not when the room is made: a lifetime cut below the room's life leaves a
  friend who joins after it without that relay.
- The provider chooses the relay. A caller cannot name one, and never learns which others exist.
- `ice_servers` holds 0 to 4 entries, each with 1 to 8 `urls`, every one `turn:` or `turns:`, at
  least one `turn:` over UDP in the first entry, and a `username` and a `credential` of at most 256
  bytes each. A caller checks these itself and trusts none of it, and gives what it uses to that one
  player alone.
- `username` and `credential` are for the TURN long-term credential mechanism. How the provider
  makes them is its own business: the lobby and the games treat both as opaque text, and check only
  the bounds above.

### Privacy

With a relay provider configured, the lobby sends the player's address, country and coordinates to
the provider, only to register them, and only while it handles a request of theirs: for an invite,
when the seat is made; for the queue, at queue entry, after which the lobby retains only a token it
cannot read, and its expiry, while the socket waits. A credentials request carries the token alone.
The provider accepts the token for 30 minutes; a player matched later gets a STUN-only seat. Without
a provider, the address is read only to count a request under the [request limits](#request-limits).

A relay does not hide a player's address from the other player: the candidates the two games
exchange still carry it.

## Endpoints

Every lobby socket speaks JSON text frames, serde's externally tagged form, none longer than
16 KiB. `<key>` is the match key, `protocol=<n>&engine=<percent-encoded text>&data=<64 hex digits>`,
followed on the three seat requests by the lobby protocol the client reads, `&lobby=3`. A request
that says none, or an older one, is refused with `{"Refused":{"ProtocolDiffers":{"room":3}}}`
before it is seated or paired, and so is a queued player an older service had queued: every
version reads that refusal, and none could read a seat of this one.

| Request | Reply |
|---|---|
| `GET /v1/info` | `{"lobby_protocol":3,"ice_servers":["stun:…"]}` |
| WebSocket `/v1/rooms/new?<key>` | `{"Seated":{"code":"042137","seat":0,"token":"…","ice_servers":[…],"quick_match":false}}`, then closes |
| WebSocket `/v1/rooms/<code>/join?<key>` | `{"Seated":{…,"seat":1,…}}` or `{"Refused":…}`, then closes |
| WebSocket `/v1/queue?<key>` | `"Queued"`, later `{"Seated":{…,"quick_match":true}}`, then closes. Closing the socket leaves the queue |
| WebSocket `/v1/rooms/<code>/signal?token=<token>` | The two games' signals, passed on in the message format of `matchbox_socket` 0.15 |

A seat's `ice_servers`, at most eight, are the STUN servers as strings, then, when the relay
provider gave one, one object for that player's relay (a STUN server is left out to make room for
it, never the relay). Every URL has been checked the way a browser would; the game checks them
again and leaves out, with a line in its log, any it could not give a browser:
`{"name":"provided","urls":["turn:relay-sa.example.org:3478?transport=udp"],"username":"…","credential":"…"}`.

Refusals: `"RoomNotFound"`, `"RoomFull"`, `{"ProtocolDiffers":{"room":1}}`,
`{"EngineVersionDiffers":{"room":"0.1.0+3cd1ecb2"}}`, `"GameDataDiffers"` (a key's parts are compared in that
order), `"Busy"` (a limit was reached) and `"BadRequest"` (a malformed key or code).

Two players in the queue meet when they are on the same continent, as Cloudflare places their
requests, or when both have waited 20 seconds and accept anyone; a player whose continent is unknown
accepts anyone from the start, and meets the others of unknown continent at once. A player who has
waited longer than that is still found at once by a newcomer from their continent. The matchmaker
applies the rule, oldest waiter first, when someone arrives and, with its alarm, when someone widens;
the client only keeps its socket open. Of two players who meet, the one who waited longer gets seat
0. When no room can be made as a newcomer arrives to a waiting partner, the newcomer is refused with
`Busy` and must queue again; for a pair already waiting, the matchmaker tries again after a second,
doubling up to 30 seconds, for as long as the pair waits.

The signal socket: on open the room sends `{"IdAssigned":"<uuid>"}`; when the second seat opens, the
seat already there gets `{"NewPeer":"<uuid of the newcomer>"}`; `{"Signal":{"receiver":"<uuid>","data":…}}`
reaches the receiver as `{"Signal":{"sender":"<uuid>","data":…}}`; a seat whose socket closes is
announced as `{"PeerLeft":"<uuid>"}`; `"KeepAlive"` is ignored. A signal socket is refused before it
opens: 403 for a wrong token, 409 when the seat is connected already, 404 for no such room.

Any other request that should be a WebSocket and is not gets 426.

## Limits

- A text frame over 16 KiB closes the socket (1009); a binary frame closes it too (1003), and so does
  a signal socket frame that is not a signalling message (1008).
- A queue holds at most 512 waiting players; the next one is refused with `Busy`.
- A room has two seats and accepts one signal socket per seat.
- A room is deleted two hours after it was made, its sockets closed (1001).
- After a deploy, a signal socket or a queued player's socket that the version before opened, and
  whose saved state this version can't read, is closed when the service next handles it (1012,
  Service Restart). The player connects to the room again, or queues again.
- A new room tries eight random codes before refusing with `Busy`.
- Nothing stores or logs an address or a request header: the Worker passes on only the path, the
  query and the upgrade, never the client's headers. With a relay provider, the player's address,
  country and coordinates go to the provider alone (see [Privacy](#privacy)).

## Request limits

One address may enter the queue, make an invite and join a room only so often. With a relay
provider, entering the queue and taking an invite's seat each register the player with it, and the
provider limits registrations and credentials for the whole lobby: without a limit per address, one
client asking without pause could leave every other player without a relay. Every request to those
paths counts, a WebSocket or not. A request over its limit is answered before any room or queue is
woken and before the provider is asked, with the refusal `Busy`: a WebSocket request, as a game's
are, gets a lobby socket that says `{"Refused":"Busy"}` and closes (1000), which every version of
the game shows as the service being busy; any other request gets `429`, with `Retry-After: 60` and
the body `{"Refused":"Busy"}`. A game cannot be told how long to wait: no WebSocket API, in a
browser or natively, lets it read a refused upgrade's status, and a refused upgrade would only say
that the service can't be reached.

Each request has a [rate limiting binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/)
in `wrangler.jsonc`, which holds its limit; every period is a minute:

| Request | Binding | Per address, per minute |
|---|---|---|
| `queue` | `QUEUE_ENTRY_LIMIT` | 20 |
| `rooms/new` | `INVITE_LIMIT` | 10 |
| `rooms/<code>/join` | `JOIN_LIMIT` | 20 |

Each is about three times what one eager player asks for (queueing again after a refusal or a
cancel, an invite or a join per match, a mistyped code), so a few players behind one shared address
still fit. One address then costs the provider about 40 registrations a minute at most. An address
is counted by its `CF-Connecting-IP`: an IPv4 address alone, an IPv6 address with the rest of its
/64, which one subscriber can pick any address of. Cloudflare advises against counting by address,
which many people may share; before a seat, the lobby knows a player by nothing else, so the limits
are generous. The count is Cloudflare's, kept per location and only roughly, and the lobby keeps
nothing of it.

The limits are a safeguard, never a reason to fail: a configuration without a binding runs that
request unlimited, and so does a binding that is not a rate limiter or fails to answer (logged once).
`wrangler dev` applies the bindings of `wrangler.jsonc`; leave them out of a configuration to run
unlimited.

## The free plan

The service is written to fit Cloudflare's Workers Free plan, which **stops serving when a daily
limit is reached instead of charging** (limits reset at 00:00 UTC). What a match costs, roughly:

- Worker requests (100,000 a day): one per lobby socket and one per signal socket, so about four for
  an invite match.
- Durable Object requests (100,000 a day): one per room call and socket, plus one for the room's
  alarm; incoming WebSocket messages count 20 to one request. A match's signalling is a few dozen
  messages.
- Durable Object rows written (100,000 a day): a room writes about six, its alarm and deletion
  included.
- Duration (13,000 GB-s a day): hibernated sockets cost none.

That is in the order of ten thousand matches a day. Past it, requests fail until the next day.
