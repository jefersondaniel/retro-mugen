---
title: Relay-provider contract
description: The two calls the lobby makes to a relay provider for a player's TURN relay, and what it accepts back.
sidebar:
  order: 4
---

Some pairs of players cannot reach each other directly and need a **relay**, a TURN server that
carries their traffic. The lobby runs no relay and holds no relay secret. It asks a **relay
provider**, a separate service that runs relays or rents them, for each player's relay and a
credential for it. This page is the contract between the two, version 1: enough to write a
provider. How to point a lobby at one is in [Hosting a lobby](../hosting-a-lobby/#stun-and-relays).

The contract names a "caller", a trusted service such as the lobby, and a provider. The caller
first **registers** a player, with their address and place, for an opaque token. When the player
needs a relay, the caller hands the token back and gets a **credential**. It never keeps the
player's address and never sends it twice.

## Every call

- JSON over HTTP, `POST`. Every answer carries `Cache-Control: no-store`.
- Times are Unix seconds.
- Both calls need `Authorization: Bearer <key>`, the key the provider knows the caller by. The
  lobby sends `RELAY_PROVIDER_KEY`.
- There is no public call, and no call that lists relays: a caller never learns which relays exist.
- A provider never makes a caller wait: it answers or fails fast.
- A caller treats every outcome other than a `200` with a usable entry as "no relay", and serves
  its player without one.

What the lobby sends is a fresh request: the method, the key, `Content-Type: application/json`
and the body. Nothing of the player's own request goes with it: no URL, no header, no seat token.
It follows no redirect. Through a service binding the host is a placeholder; through
`RELAY_PROVIDER_ADDRESS` the path is added to that origin.

Source: [`relay_provider.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider.rs#L231-L285).

## `POST /v1/clients`

Registers a player and answers a token for them.

```text
request   {"address":"203.0.113.7",                 IPv4 or IPv6
           "country":"BR",                          optional
           "latitude":-23.5,"longitude":-46.6}      optional, both or neither
200       {"client_token":"<opaque>","expires_at":1700001800}
400       malformed request (also: one coordinate without the other)
401       unknown or revoked key, or a disabled project
429       the project's limit is reached
503       the provider is not issuing
```

| Field | What it is |
|---|---|
| `address` | The player's address, as Cloudflare saw it, written canonically. |
| `country` | Two characters: an ISO 3166-1 alpha-2 code, or one of Cloudflare's own codes such as `T1`. Left out when Cloudflare gives none. |
| `latitude`, `longitude` | Where Cloudflare places the request, in degrees. Both, or neither. |
| `client_token` | Opaque to the caller: 1 to 512 bytes of `[A-Za-z0-9_-]`. The caller stores it and hands it back, never reads it. |
| `expires_at` | When the token stops working: 30 minutes after it was given. A token works for as many credentials as it is used for, until then. |

Source: [`player_client.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/player_client.rs#L19-L57),
[`relay_provider_contract.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider_contract.rs#L46-L69).

## `POST /v1/credentials`

Answers the player's relay and a credential for it, for a token.

```text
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

| Field | What it is |
|---|---|
| `ttl` | How long the credential should last. The lobby asks for the time left until the room ends, less a minute. The provider may grant less. |
| `ice_servers` | 0 to 4 entries. Each has 1 to 8 `urls`, every one `turn:` or `turns:`, and a `username` and a `credential` of at most 256 bytes each. The first entry has at least one `turn:` URL over UDP. |
| `expires_at` | When the credential stops working. It is the provider's choice, and the one that holds: a caller never assumes its `ttl` was granted. |
| `reason` | Why there is no relay. `no_relays`: none to give. `blocked`: this player may not have one; the caller learns no more. `client_unknown`: the token has expired, or belongs to another project or provider. |

The provider chooses the relay. A caller cannot name one. `username` and `credential` are for the
TURN long-term credential mechanism; how the provider makes them is its own business. The lobby and
the games treat both as opaque text.

A credential is checked when the player first reaches the relay. For the maker of a room, that is
when the friend joins, not when the room is made. A lifetime cut shorter than the room's leaves a
friend who joins later without that relay.

Source: [`relay_provider_contract.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider_contract.rs#L105-L149).

## When the lobby asks

The lobby registers a player only while it handles a request of theirs, so it never keeps an
address to send later.

- **A room** (`rooms/new` and `join`). Once the room has answered, the lobby makes one
  `POST /v1/clients` for the player who asked, then one `POST /v1/credentials` with the token.
  When the room's end is unknown, or Cloudflare gave no address, it asks nothing.
- **The queue.** As a player enters the queue, one `POST /v1/clients`. The queue keeps only the
  token and its expiry with the waiting socket, never the address or the place. Once two players
  are paired and their room made, it asks for both credentials together, each with its waiter's
  token. A waiter whose token has expired gets no relay and costs no call. A player who queues
  again is registered again.

A relay goes only to the room, the seat and the waiter it was asked for. Each waiter gets a random
identifier as it enters the queue, which tells it from one that replaced it meanwhile.

How long the lobby waits, from the request to the last byte of the answer:

| What | Allowance |
|---|---|
| `POST /v1/clients` as a player enters the queue | 700 ms |
| A room's seat: its `POST /v1/clients` (700 ms at most), then its `POST /v1/credentials` | 1.5 s for the two |
| A newcomer's pair in the queue: both `POST /v1/credentials`, asked together | 1.5 s |
| One round of the queue, which may seat several pairs | 3 s in all, and at most 16 provider calls |

These numbers are proposals, not yet measured against a deployed provider. When an allowance runs
out, the seats still to be made carry STUN only. Of a pair, a seat whose answer came in time keeps
its relay when the other's is late. The lobby lets go of a request it stopped waiting for.

Source: [`seat_relays.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/seat_relays.rs#L1-L145),
[`relay_provider_allowances.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider_allowances.rs#L1-L29).

## What the lobby accepts

The lobby trusts nothing a provider answers. It reads each answer as a game reads a seat:

- Only a `200` is read, and only up to 16 KiB, counted as the answer arrives. Any other status, a
  body that is not JSON, or a late answer is no relay.
- A token is 1 to 512 bytes of `[A-Za-z0-9_-]`, with an `expires_at` still to come.
- A credentials answer holds at most four entries. Each entry must read as a relay a browser can
  use: 1 to 8 URLs, no text over 512 bytes, a `username` and a `credential` of 1 to 256 bytes, and
  at least one valid `turn:` or `turns:` URL. One entry that fails makes the whole answer no relay.
- A seat carries one relay: the first entry. It must keep a `turn:` URL over UDP (no `transport`,
  or `?transport=udp`), the only kind native players' WebRTC uses. The other entries are not given.
- `expires_at` must come after the moment the lobby asked, and no later than the room's end. The
  lobby cannot shorten a credential, so one that would outlive the room is refused.
- The credential must still work when the seat is made. A seat whose partner's answer kept it
  waiting is checked again then.

The seat names the relay `provided`, which the game shows in its logs: the contract names no
relay.

```json
{"name":"provided","urls":["turn:relay.example.org:3478?transport=udp"],"username":"…","credential":"…"}
```

Source: [`relay_provider_contract.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider_contract.rs#L168-L275),
[`ice_server.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/ice_server.rs#L14-L25),
[`ice_url.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-protocol/src/ice_url.rs#L1-L9).

## Trying a provider

`crates/lobby-service/tests/stub_provider.mjs` is a small provider that speaks this contract. It
hands out fake credentials for a relay at an example host, refuses any request the contract does
not allow, and can be told to fail in many ways: down, slow, stalled, answering nonsense or a
credential that is already expired. The smoke test runs a lobby against it; the commands are in
[Hosting a lobby](../hosting-a-lobby/#stun-and-relays).

Source: [`stub_provider.mjs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/tests/stub_provider.mjs#L1-L40).
