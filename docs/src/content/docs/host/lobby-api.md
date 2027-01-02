---
title: Lobby API
description: The lobby's routes and replies, its limits and request limits, its close codes and what it logs.
---

Use this page to write a client for the lobby, or to check the replies of a lobby you run. The lobby
pairs two players, by an invite code or from a queue, and passes the WebRTC messages their games
need to connect. After that, the games no longer use it. To deploy your own, see [Host a
lobby](../lobby/).

- [Routes](#routes) and [replies](#replies)
- [The queue](#the-queue) and [the signal socket](#the-signal-socket)
- [Limits](#limits) and [request limits](#request-limits)
- [Close codes](#close-codes)
- [What it logs](#what-it-logs)

It is one Cloudflare Worker with two kinds of Durable Object, each a small server with its own
storage:

- **`Room`**, one per invite code. It holds the match key, the two seats' tokens, whether the queue
  made it, and the two seats' signal sockets. It deletes itself two hours after it was made.
- **`Matchmaker`**, one per match key, named by the key's SHA-256. It holds the players waiting for
  a quick match.

Both hold their sockets through Cloudflare's hibernation API, so an idle room or queue costs
nothing.

## Routes

Every path is under `/v1`. Any other path gets `404`.

| Request | Limited by | Reply |
|---|---|---|
| `GET /v1/info` | Nothing | `{"lobby_protocol":3,"ice_servers":["stun:…"]}`. Any web page may read it. `OPTIONS` gets `204`; another method, `405`. |
| WebSocket `/v1/rooms/new?<key>` | `INVITE_LIMIT` | Makes a room and seats the caller at seat 0: `{"Seated":{…}}`, then the socket closes. |
| WebSocket `/v1/rooms/<code>/join?<key>` | `JOIN_LIMIT` | Seats the caller at seat 1 of the room with that code, or refuses: `{"Seated":{…}}` or `{"Refused":…}`, then the socket closes. |
| WebSocket `/v1/queue?<key>` | `QUEUE_ENTRY_LIMIT` | `"Queued"`, and later, when someone is found, `{"Seated":{…,"quick_match":true}}`, then the socket closes. Closing the socket leaves the queue. |
| WebSocket `/v1/rooms/<code>/signal?token=<token>` | Nothing | The room's signalling. See [The signal socket](#the-signal-socket). |

A request to one of the four WebSocket paths that is not a WebSocket gets `426` (upgrade required).
The game never calls `/v1/info`: it is there for people and tools that check a lobby.

A request for a seat (`rooms/new`, `join` and `queue`) is checked in this order:

1. Its [request limit](#request-limits). Every request to the path counts, a WebSocket or not.
2. That it is a WebSocket: `426` if not.
3. That it says it reads this lobby's protocol, `&lobby=3`. One that says none, or an older one, is
   refused with `{"Refused":{"ProtocolDiffers":{"room":3}}}`. Every version of the game reads that
   refusal; none could read a seat of a newer lobby.
4. That its match key and its room code are well formed: `BadRequest` if not.

### The match key in the query

`<key>` is the match key, what two players must have in common to meet, then the lobby protocol the
client reads:

```text
protocol=3&engine=0.1.0%2B3cd1ecb2&data=<64 hexadecimal digits>&lobby=3
```

| Field | What it is |
|---|---|
| `protocol` | The version of what two peers say to each other, `WIRE_PROTOCOL_VERSION`. |
| `engine` | The release and the commit the game was built from, percent-encoded. At most 64 visible ASCII characters. |
| `data` | The game data digest: a SHA-256 of the game's characters, stages, roster, fight screen and rules. |
| `lobby` | The lobby protocol the client reads, `LOBBY_PROTOCOL_VERSION`. Not part of the key. |

Each of the three key fields must appear once. Other fields are ignored. What the versions and the
digest cover is in [Online protocol](../protocol/#versions-and-the-match-key).

## Replies

A lobby socket speaks JSON text frames, in serde's externally tagged form. A reply is `"Queued"`,
`{"Seated":{…}}` or `{"Refused":…}`.

### Seated

```json
{"Seated":{"code":"042137","seat":0,"token":"…","ice_servers":["stun:stun.cloudflare.com:3478"],"quick_match":false}}
```

| Field | What it is |
|---|---|
| `code` | The room's code: six decimal digits, leading zeros included. |
| `seat` | `0` made the room, or waited longer in the queue. `1` joined. |
| `token` | Opens the room's signal socket for this seat, and only this seat: 32 hexadecimal digits. |
| `ice_servers` | At most eight servers. First the STUN servers of `ICE_SERVERS`, as strings. Then, when a relay provider gave this player a relay, one object for it: `{"name":"provided","urls":["turn:…"],"username":"…","credential":"…"}`. A STUN server is left out to make room for the relay, never the relay. |
| `quick_match` | `true` when the queue made the room: the stage is random, and the rules are the game's own. |

### Refused

| Refusal | When |
|---|---|
| `"RoomNotFound"` | No room has that code. A room ends two hours after it was made. |
| `"RoomFull"` | The room's second seat is taken. A room the queue made is full from the start. |
| `{"ProtocolDiffers":{"room":3}}` | The request says no lobby protocol, or an older one; or the joiner's `protocol` differs from the room's (`room` is then the room's). |
| `{"EngineVersionDiffers":{"room":"0.1.0+3cd1ecb2"}}` | The joiner's `engine` differs from the room's. |
| `"GameDataDiffers"` | The joiner's `data` differs from the room's. |
| `"Busy"` | A limit was reached: a request limit, a full queue, no free room code, or no room could be made for a newcomer to the queue and its partner. |
| `"BadRequest"` | A malformed match key or room code. |

A join compares the key's parts in the order `protocol`, `engine`, `data`, and names the first that
differs. So a player is told to update before they are told their game differs. The queue never
compares: everyone in one queue has the same key.

## The queue

The client opens `/v1/queue`, gets `"Queued"`, and then keeps the socket open and says nothing. The
matchmaker decides who meets whom, by its own clock:

- Two players on the same continent, as Cloudflare places their requests, meet at once.
- After 20 seconds of waiting, a player also accepts anyone. Two players on different continents
  meet only once **both** have waited that long.
- A player whose continent is unknown accepts anyone from the start.
- Of two players who meet, the one who waited longer gets seat 0.
- A queue holds at most 512 players. The next one is refused with `Busy`.
- When no room can be made for a newcomer and the waiter it would meet, the newcomer is refused with
  `Busy` and queues again. For a pair already waiting, the matchmaker tries again after a second,
  doubling the wait up to 30 seconds.

## The signal socket

`/v1/rooms/<code>/signal?token=<token>` carries the texts the two games need to set up their WebRTC
connection. Each seat opens one with the token of its `Seated` reply. The lobby passes `data` on without
reading it. The messages are those of [`matchbox_socket`](https://github.com/johanhelsing/matchbox) 0.15,
so its clients can use a room too.

| Message | Direction | What it means |
|---|---|---|
| `{"IdAssigned":"<uuid>"}` | Lobby to peer | This peer's id, sent first. |
| `{"NewPeer":"<uuid>"}` | Lobby to peer | The other seat opened its socket. Sent to the seat already there. |
| `{"Signal":{"receiver":"<uuid>","data":…}}` | Peer to lobby | A signal for the other peer: an offer, an answer or a network address. |
| `{"Signal":{"sender":"<uuid>","data":…}}` | Lobby to peer | The same, passed on to its receiver. |
| `{"PeerLeft":"<uuid>"}` | Lobby to peer | The other seat's socket closed. |
| `"KeepAlive"` | Peer to lobby | Ignored. |

A signal socket is refused before it opens:

| Status | When |
|---|---|
| `403` | The token is missing, or is not one of the room's seats. |
| `404` | No room has that code, or the code is malformed. |
| `409` | That seat has a signal socket open already. |

## Limits

| Limit | Value | What happens past it |
|---|---|---|
| `LARGEST_TEXT_FRAME` | 16 KiB per text frame | The socket is closed with 1009. |
| `QUEUE_CAPACITY` | 512 waiting players per queue | The next player is refused with `Busy`. |
| `ROOM_LIFETIME` | 2 hours | The room is deleted and its signal sockets closed with 1001. |
| `ROOM_CODE_ATTEMPTS` | 8 random codes | A new room that found no free code in 8 tries is refused with `Busy`. |
| Seats | 2 per room, one signal socket each | A second socket for a seat is refused with `409`. |

## Request limits

One address may enter the queue, make a room and join one only so often. Each has its own Cloudflare
[rate limiting binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/)
in `wrangler.jsonc`, and every period is one minute:

| Request | Binding | Per address, per minute |
|---|---|---|
| `queue` | `QUEUE_ENTRY_LIMIT` | 20 |
| `rooms/new` | `INVITE_LIMIT` | 10 |
| `rooms/<code>/join` | `JOIN_LIMIT` | 20 |

Each is about three times what one eager player asks for, so a few players behind one shared address
still fit. An address is counted by its `CF-Connecting-IP` header: an IPv4 address alone, an IPv6
address together with the rest of its /64 network. Cloudflare keeps the count, per location and only
roughly; the lobby keeps nothing of it.

A request over its limit is answered before any room or queue is woken, and before a relay provider
is asked:

- **A WebSocket request**, as the game's are, gets a socket that says `{"Refused":"Busy"}` and
  closes with 1000. A game can't read the status of a refused WebSocket upgrade, so this is how it
  learns.
- **Any other request** gets `429`, with `Retry-After: 60` and the body `{"Refused":"Busy"}`.

The limits are a safeguard, never a reason to fail. Without the binding, the request runs unlimited.
A binding that is not a rate limiter, or fails to answer, lets the request through too, and the
lobby logs it once.

## Close codes

The WebSocket close codes the lobby sends (RFC 6455, section 7.4.1):

| Code | Name | When |
|---|---|---|
| 1000 | Normal closure | A lobby socket said its one reply: a seat or a refusal. A queue socket was seated, refused, or its player left. A signal socket's player closed it. |
| 1001 | Going away | The room's two hours are over: the room closes its signal sockets, then deletes itself. |
| 1003 | Unsupported data | A binary frame on a queue or signal socket. The lobby speaks text only. |
| 1008 | Policy violation | A text frame on a signal socket that is not a signalling message. |
| 1009 | Message too big | A text frame over 16 KiB on a queue or signal socket. |
| 1012 | Service restart | A queue or signal socket that an older version of the lobby opened, and whose saved state this version cannot read. It happens for a few minutes after a deploy. The client is meant to queue or connect again. |

The game doesn't reconnect by itself. When its lobby socket closes before its reply, it says the
service closed the connection, and the player tries again.

## What it logs

Nothing about a request: no address, no header, no path. The Worker passes on to a room or queue
only the path, the query and the upgrade, never the client's headers.

It logs only mistakes in its settings. Each is logged once per Worker instance, not on every
request, and never quotes the value:

| Line | Meaning |
|---|---|
| `ICE_SERVERS: entries that are not stun: URLs are left out` | An entry of `ICE_SERVERS` is not a valid `stun:` URL. |
| `a request limit is off: its binding is not a rate limiter` | A limit's binding holds something else. That request runs unlimited. |
| `a request limit let a request through: its binding failed to answer` | A rate limiter failed. The request went through. |
| `the relay provider is not asked: RELAY_PROVIDER is bound, but not to a service` | Relays are off, and `RELAY_PROVIDER_ADDRESS` is not used instead. |
| `RELAY_PROVIDER_ADDRESS is ignored: not an https:// origin` | The address has a path, a query, a user, or the wrong scheme. Relays are off. |
| `the relay provider is not asked: the secret RELAY_PROVIDER_KEY is not set` | A provider is configured without its key. Relays are off. |

`wrangler.jsonc` turns Cloudflare's own logs off. `wrangler dev` prints these lines; for a deployed
lobby, watch them live with `wrangler tail`.

## Random values

| Value | Form |
|---|---|
| Room code | Six decimal digits, every code equally likely. |
| Seat token | 128 random bits, as 32 hexadecimal digits. |
| Signalling peer id | A random UUID (version 4). |
| Queue entry identifier | 128 random bits, as hexadecimal. It ties a relay to the waiter it was asked for. |

## Relays

When a relay provider is configured, the lobby asks it for each seat's relay once the room has
answered. A seat that gets none, for any reason, carries the STUN servers alone. The calls and what
the lobby accepts are in [Relay provider API](../relay-api/); how to configure a provider is in
[Host a lobby](../lobby/#stun-and-relays).

**Source:** [`lib.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/lib.rs#L1-L38),
[`room.rs`, lines 1–44](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/room.rs#L1-L44),
[`matchmaker.rs`, lines 1–13](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/matchmaker.rs#L1-L13),
[`routes.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/routes.rs#L40-L137),
[`match_key.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/match_key.rs#L20-L105),
[`lobby_reply.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/lobby_reply.rs#L29-L78),
[`ice_servers.rs`, lines 70–83](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/ice_servers.rs#L70-L83),
[`room.rs`, lines 147–169](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/room.rs#L147-L169),
[`queue_pairing.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/queue_pairing.rs#L1-L18),
[`matchmaker.rs`, lines 69–151](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/matchmaker.rs#L69-L151),
[`signalling.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/signalling.rs#L1-L28),
[`room.rs`, lines 171–210](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/room.rs#L171-L210),
[`limits.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/limits.rs#L1-L17),
[`request_limits.rs`, lines 1–157](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/request_limits.rs#L1-L157),
[`address_key.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/address_key.rs#L11-L24),
[`close_codes.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/close_codes.rs#L1-L15),
[`room.rs`, lines 65–100](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/room.rs#L65-L100),
[`room.rs`, lines 234–257](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/room.rs#L234-L257),
[`matchmaker.rs`, lines 153–212](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/matchmaker.rs#L153-L212),
[`lobby_watch.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/lobby_watch.rs#L66-L91),
[`configuration_faults.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/configuration_faults.rs#L1-L18),
[`ice_servers.rs`, lines 54–68](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/ice_servers.rs#L54-L68),
[`request_limits.rs`, lines 79–99](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/request_limits.rs#L79-L99),
[`relay_provider.rs`, lines 76–98](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider.rs#L76-L98),
[`relay_provider.rs`, lines 195–216](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider.rs#L195-L216),
[`secrets.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/secrets.rs#L1-L28)
