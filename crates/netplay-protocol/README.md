# netplay-protocol

`netplay-protocol` defines the messages a retro-mugen game and its lobby exchange: the match key, room codes and the lobby's replies.
Use it to write a client that joins a room, or a lobby that answers one.

The lobby is the online service where two players find each other before a match. You supply the connection and the JSON library. The crate gives you typed values and their text forms. It opens no sockets, so to connect a game use [netplay-transport](../netplay-transport/). What the two games say to each other during a match is in [netplay](../netplay/).

## Add the crate

Add these entries to your application's `Cargo.toml`. The replies implement serde's traits, and the example reads one with `serde_json`.

```toml
[dependencies]
netplay-protocol = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
serde_json = "1"
```

## First example

A player types the code a friend read to them. The client asks the lobby for a seat in that room, and the lobby answers with one JSON message. This program builds the address and reads a sample answer, without connecting.

```rust
use netplay_protocol::{
    GameDataDigest, LobbyReply, MatchKey, RoomCode, LOBBY_PROTOCOL_VERSION, LOBBY_VERSION_FIELD,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let code: RoomCode = "004207".parse()?;
    let key = MatchKey {
        protocol_version: 3,
        engine_version: "0.1.0+3cd1ecb2".into(),
        game_data_digest: GameDataDigest::from_bytes([0xab; 32]),
    };
    let address = format!(
        "wss://example.org/v1/rooms/{code}/join?{}&{LOBBY_VERSION_FIELD}={LOBBY_PROTOCOL_VERSION}",
        key.to_query(),
    );
    assert!(address.starts_with(
        "wss://example.org/v1/rooms/004207/join?protocol=3&engine=0.1.0%2B3cd1ecb2&data=abab"
    ));

    let answer = r#"{"Seated":{"code":"004207","seat":1,"token":"00ff",
        "ice_servers":["stun:stun.example.org:3478"],"quick_match":false}}"#;
    match serde_json::from_str::<LobbyReply>(answer)? {
        LobbyReply::Seated(seat) => {
            assert_eq!(seat.code, code);
            assert_eq!(seat.seat, 1); // 0 created the room, 1 joined it.
        }
        LobbyReply::Refused(reason) => println!("no seat: {reason:?}"),
        LobbyReply::Queued => println!("waiting for an opponent"),
    }
    Ok(())
}
```

`RoomCode` keeps the leading zeros in the address and in JSON. Text that isn't six decimal digits fails to parse.

## Using it in a host

**The match key** says what two players must have in common to meet. All three parts must be equal:

- `protocol_version` is the version of the messages the two games exchange. For retro-mugen, use `netplay::WIRE_PROTOCOL_VERSION`.
- `engine_version` names the exact build: the release and the commit.
- `game_data_digest` is a SHA-256 of the game's data. You compute the 32 bytes. For a retro-mugen game, `GameManifest::digest` in [retro-mugen-game](../retro-mugen-game/) does it.

**In a client**, refuse a reply longer than `LARGEST_LOBBY_REPLY_BYTES` before decoding it. A `Seat` holds the token that opens the room's signal socket, where the two games arrange their own connection. It also lists the STUN and TURN servers that help them find a path. Pass that list through `usable_ice_servers` first, because a browser rejects the whole configuration for one bad entry.

**In a lobby**, check the `lobby` field of the query yourself, then read the key with `MatchKey::from_query`. When someone joins, call `refusal_to_join` on the room's key with the joiner's key. It returns the `Refusal` to send, or `None` when they may play. [lobby-service](../lobby-service/) is a complete lobby built this way.

## Limits

`MatchKey::to_query` doesn't check the engine version. `from_query` rejects one that is empty, longer than 64 bytes, or holds anything but visible ASCII, so a client learns of a bad version only from the lobby's `BadRequest`.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p netplay-protocol --open`. [Public exports](src/lib.rs)
- Look up each route, reply and refusal. [Lobby API](https://jefersondaniel.com/retro-mugen/host/lobby-api/)
- Learn how a whole online match works, from the room code to rollback. [How online play works](../netplay/online-play.md)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
