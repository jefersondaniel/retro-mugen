# lobby-service

`lobby-service` pairs two retro-mugen players, by an invite code or from a queue, and passes the messages their games need to connect directly.
Use it to run your own online service for a game, on your machine or on Cloudflare.

It is a program to run, not a library to import: one Cloudflare Worker, a server program that Cloudflare hosts. Games reach it over HTTP and WebSockets. It never sees a button, because once two games are connected the match runs between them. You don't need a Cloudflare account to run it locally.

## Run from the checkout

You need a clone of the whole repository, because Cargo loads the workspace before it builds one crate of it, and fetches the game's engine from crates.io. You also need Node 22 or later, and Rust with the `wasm32-unknown-unknown` target and `worker-build`:

```sh
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked
```

Run the service from this directory, `crates/lobby-service`. Its [`.cargo/config.toml`](.cargo/config.toml) holds a setting the build needs, and Cargo reads that file only from here.

## First example

Start the service with Wrangler, Cloudflare's command-line tool. `npx` downloads it the first time.

```sh
npx wrangler@4.164.0 dev --ip 127.0.0.1 --port 8787
```

Wrangler builds the Worker into `build/`, prints `Ready on http://127.0.0.1:8787`, and keeps serving until you stop it with Ctrl+C. In another terminal, ask the service about itself:

```sh
curl http://127.0.0.1:8787/v1/info
```

```json
{"lobby_protocol":3,"ice_servers":["stun:stun.cloudflare.com:3478"]}
```

`lobby_protocol` is the version of the replies a game must be able to read. `ice_servers` lists the STUN servers, which tell a game the address other players can reach it at. They come from `ICE_SERVERS` in [`wrangler.jsonc`](wrangler.jsonc).

## Using it in a host

A game names its service in `data/mugen.cfg`:

```ini
[Online]
Service = wss://example.org
```

For the service on your machine, use `ws://127.0.0.1:8787`. With a game folder, [retro-mugen-bot](../retro-mugen-bot/) can take a seat there without opening a window.

To put the service online, you supply a Cloudflare account, and the free Workers plan is enough. Some pairs of networks can't connect directly and need a relay to carry their traffic. This service runs none: you can configure a separate relay provider, which it asks for each player's relay. The [operator guide](operator-guide.md) covers both:

- [Deploying it to your own account](operator-guide.md#deploying-it-to-your-own-account)
- [Relays from a provider](operator-guide.md#relays-from-a-provider), with the contract a provider follows
- [Endpoints](operator-guide.md#endpoints), for writing your own client

## Limits

- A room, the meeting place behind an invite code, holds two players and is deleted two hours after it was made.
- One address may enter the queue 20 times, make 10 invites and join 20 rooms a minute. [Request limits](operator-guide.md#request-limits)
- On the free plan, requests fail once a daily limit is reached, until the next day. That is in the order of ten thousand matches. [The free plan](operator-guide.md#the-free-plan)

## Further reading

- Test, deploy and configure the service. [Operator guide](operator-guide.md)
- Follow the same steps on the documentation site, or look up a route or a reply. [Host a lobby](https://jefersondaniel.com/retro-mugen/host/lobby/) · [Lobby API](https://jefersondaniel.com/retro-mugen/host/lobby-api/)
- Find your way in the code, starting from its list of modules. [Crate root](src/lib.rs)
- Use the message types in a Rust client, or read how a whole online match works. [netplay-protocol](../netplay-protocol/) · [How online play works](../netplay/online-play.md)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
