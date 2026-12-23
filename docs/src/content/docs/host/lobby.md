---
title: Host a lobby
description: Deploying your own lobby to Cloudflare, its settings, STUN and relays, and pointing the game at it.
---

Host your own **lobby**, the small service that pairs players for [online play](../). retro-mugen
ships no lobby address: to play online, a game names a lobby.

The lobby is one [Cloudflare Worker](https://developers.cloudflare.com/workers/), written in Rust,
in
[`crates/lobby-service`](https://github.com/jefersondaniel/retro-mugen/tree/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service).
It fits Cloudflare's free Workers plan.

1. [Try it on your machine](#try-it-on-your-machine).
2. [Deploy it](#deploy-it).
3. [Point the game at it](#point-the-game-at-it).

What the lobby answers, and its limits, are in [Lobby API](../lobby-api/).

## What you need

- A checkout of the repository. Cargo reads the whole workspace before it builds one crate of it.
- Rust with the `wasm32-unknown-unknown` target, and `worker-build` 0.9.0:

  ```sh
  rustup target add wasm32-unknown-unknown
  cargo install worker-build --version 0.9.0 --locked
  ```

- Node 22 or later. Wrangler, Cloudflare's command-line tool, runs through `npx` at version 4.164.0.
- To deploy: a Cloudflare account. The free plan is enough.

Run every command below from `crates/lobby-service`. Its `.cargo/config.toml` sets what the Worker
build needs, and Cargo reads that file only there.

## Try it on your machine

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8787 --var QUEUE_TEST_CONTINENTS:allowed
```

Wrangler builds the Worker and serves it at `http://127.0.0.1:8787`. Nothing touches a Cloudflare
account. In another terminal, check it:

```sh
node tests/smoke.mjs http://127.0.0.1:8787   # every route once, and the request limits
cargo test -p lobby-service                   # the service's own tests
```

`QUEUE_TEST_CONTINENTS` lets the smoke test pretend where a request comes from. The lobby reads it
only for requests to a loopback address. Never put it in `wrangler.jsonc`.

To play against it, point a game or the [test bot](../bot/) at `ws://127.0.0.1:8787`, as [Point the
game at it](#point-the-game-at-it) says.

## Deploy it

Wrangler reads your account from the environment:

```sh
export CLOUDFLARE_API_TOKEN=…    # a token allowed to edit Workers
export CLOUDFLARE_ACCOUNT_ID=…
npx wrangler@4.164.0 deploy
```

The first deploy creates the Worker and its two Durable Object classes, `Room` and `Matchmaker` (the
`v1` migration in `wrangler.jsonc`). A Durable Object is a small Cloudflare server with its own
storage: a `Room` holds one invite, a `Matchmaker` holds one queue.

Before you deploy:

- **The Worker's name** is the `name` in `wrangler.jsonc`. Renaming it deploys a new, empty Worker
  and leaves the old one running until you remove it.
- **The request limits' `namespace_id`s** (`1001`, `1002` and `1003`) hold the limits' counts. If
  your account already uses one of those numbers for another limit, change it.

After a deploy, Cloudflare may keep a running room or queue on the previous version for a few
minutes. A socket the new version can't read is closed with code 1012 (service restart): the player
sees their request end, once, and simply tries again.

## Settings

The settings are Cloudflare variables, bindings and one secret. `wrangler.jsonc` holds the ones
every lobby needs. Give the others when you deploy.

| Name | Kind | What it does | Default |
|---|---|---|---|
| `ICE_SERVERS` | Variable | The STUN servers handed out with every seat, comma separated. Only `stun:` URLs are kept; any other entry is left out, and logged once. | `stun:stun.cloudflare.com:3478` |
| `ROOM`, `MATCHMAKER` | Durable Object bindings | The two classes. | In `wrangler.jsonc` |
| `QUEUE_ENTRY_LIMIT`, `INVITE_LIMIT`, `JOIN_LIMIT` | Rate limiting bindings | How often one address may enter the queue, make a room and join one: 20, 10 and 20 a minute. Leave one out to run that request without a limit. | In `wrangler.jsonc` |
| `RELAY_PROVIDER` | Service binding | A relay provider Worker on the same account. Optional. | None |
| `RELAY_PROVIDER_ADDRESS` | Variable | The `https://` origin of a relay provider elsewhere, with no path. Optional. | None |
| `RELAY_PROVIDER_KEY` | Secret | The key the relay provider knows your lobby by. Needed with either of the two above. | None |
| `QUEUE_TEST_CONTINENTS` | Variable | `allowed` lets local tests pretend a place. Only for `wrangler dev`; never deploy it. | None |

## STUN and relays

With STUN alone, most pairs of players connect directly. That is free and has the least delay. Some
pairs of networks cannot reach each other directly, for example behind a router that gives a
different port to each destination. Those players need a **relay**, a TURN server that carries their
traffic. Without one, their games give up after 30 seconds.

**STUN.** Set `ICE_SERVERS` to your own STUN servers, or keep the default. A `turn:` URL does not
belong there: a relay needs a credential made for each player.

**Relays.** The lobby runs no relay and keeps no relay secret. Instead it asks a **relay provider**,
a separate service that runs relays or rents them, for each player's relay and credential. The calls
it makes are in [Relay provider API](../relay-api/). Configure one of two ways:

- **A provider Worker on the same account.** Add a service binding named `RELAY_PROVIDER` to the
  configuration you deploy with. This repository's `wrangler.jsonc` doesn't carry one:

  ```jsonc
  "services": [{ "binding": "RELAY_PROVIDER", "service": "<the provider Worker's name>" }]
  ```

- **A provider elsewhere.** Give its origin at every deploy, since a deploy replaces the variables:

  ```sh
  npx wrangler@4.164.0 deploy --var RELAY_PROVIDER_ADDRESS:https://relays.example.org
  ```

Either way, store the key as a secret:

```sh
npx wrangler@4.164.0 secret put RELAY_PROVIDER_KEY
```

The binding wins when both are set. A request that fails on one is never tried on the other. A
`RELAY_PROVIDER` bound to something that is not a service turns relays off; the address is not used
instead.

A seat never fails for want of a relay. When the provider is not configured, is slow, fails or
answers something the lobby can't use, the seat carries the STUN servers alone.

**Test a provider locally.** `tests/stub_provider.mjs` stands in for a provider. Run a second local
lobby that reaches it, then the smoke test with `--provider`:

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8788 --persist-to .wrangler/state-provider \
  --var QUEUE_TEST_CONTINENTS:allowed \
  --var RELAY_PROVIDER_ADDRESS:http://127.0.0.1:8790 --var RELAY_PROVIDER_KEY:a-local-test-key
node tests/smoke.mjs http://127.0.0.1:8788 --provider 8790 --control http://127.0.0.1:8787
```

The test starts the stub on port 8790. `--control` names the first local lobby, on 8787, which runs
without a provider. `http://` is accepted for a provider on a loopback address only.

## Logs and privacy

`wrangler.jsonc` turns every log off: no Workers Logs, invocation logs, traces or Logpush. Keep them
off. The signal socket's address carries a seat token, which a request log would keep.

The lobby itself logs only mistakes in its settings, each once, never with the value. The list is in
[What it logs](../lobby-api/#what-it-logs).

What the lobby reads about a player:

- **Without a relay provider**, it reads the player's address only to count a request against the
  request limits. Cloudflare keeps that count; the lobby keeps nothing.
- **With a relay provider**, it also sends the player's address, country and, when Cloudflare knows
  them, coordinates to the provider, so the provider can pick a relay near them. It sends them only
  while it handles that player's request. A queue keeps only the provider's token, which the lobby
  cannot read, never the address.

A relay does not hide one player's address from the other: the network candidates the two games
exchange still carry it. The game tells the player so before their first match.

## The free plan

The lobby is written to fit Cloudflare's free Workers plan. That plan **stops serving when a daily
limit is reached**, instead of charging. The limits reset at 00:00 UTC. Roughly, per match:

- Worker requests (100,000 a day): one per lobby socket and one per signal socket, about four for a
  room match.
- Durable Object requests (100,000 a day): one per room call and socket, and one for the room's end.
  Incoming WebSocket messages count 20 to one request; a match's signalling is a few dozen.
- Durable Object rows written (100,000 a day): about six per room.
- Duration: idle sockets hibernate and cost nothing.

That is in the order of ten thousand matches a day. Past it, requests fail until the next day.

## Point the game at it

A game names its lobby in `data/mugen.cfg`. Without one, the title offers no online play.

```ini
[Online]
Service = wss://example.org
```

The platform can also give an address, and the game then uses it instead of the one in `mugen.cfg`:
the `RETRO_MUGEN_ONLINE_SERVICE` environment variable on desktop, or the page's `online` parameter
on the web (`?online=wss://example.org`). See [Starting the
engine](../../reference/tools/starting-the-engine/#online-service).

The address is the Worker's address with `wss://`. The game also takes `https://`, as the same
host's `wss://`. Use `ws://` or `http://` only for a lobby on your own machine, such as
`ws://127.0.0.1:8787`.

To check a deployed lobby, open `https://example.org/v1/info`. It answers the lobby's protocol
version and its STUN servers:

```json
{"lobby_protocol":3,"ice_servers":["stun:stun.cloudflare.com:3478"]}
```

Players meet only when they have the same game files and the same build of retro-mugen. See [Which
players can meet](../#which-players-can-meet). [Play online](../../play/online/) says what players
see.

**Source:** [`wrangler.jsonc`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/wrangler.jsonc#L1-L49),
[`ice_servers.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/ice_servers.rs#L54-L68),
[`request_limits.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/request_limits.rs#L54-L63),
[`relay_provider.rs`, lines 1–16](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider.rs#L1-L16),
[`player_place.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/player_place.rs#L1-L28),
[`relay_provider.rs`, lines 100–216](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/relay_provider.rs#L100-L216),
[`seat_relays.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/seat_relays.rs#L1-L63),
[`smoke.mjs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/tests/smoke.mjs#L1-L15),
[`player_client.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/player_client.rs#L1-L30),
[`lib.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/lobby-service/src/lib.rs#L11-L13),
[`config.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/mugen-config/src/config.rs#L178-L180),
[`online_carrier.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/retro-mugen/src/online_carrier.rs#L118-L139),
[`service_address.rs`](https://github.com/jefersondaniel/retro-mugen/blob/1681788301e566f675dc2735ceacb0fece436d40/crates/netplay-transport/src/service_address.rs#L17-L30)
