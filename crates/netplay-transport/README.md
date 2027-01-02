# netplay-transport

`netplay-transport` connects two players of a Rust game, over WebSockets to an online service and over WebRTC to each other.
Use it to open a room with a six-digit code, or wait in a queue, and then exchange bytes with the player who joins.

Your game leaves its requests on a `TransportDesk` from `netplay` and reads events from it. You supply that desk, a clock and the address of a running [lobby](../lobby-service/), the service that pairs players. You call the transport every frame, and it never waits. The bytes can be anything: the crate knows nothing of fights. It runs natively and in a browser.

## Add the crate

`netplay` has the desk. `netplay-protocol` has the match key and the room code, which the second program below needs.

```toml
[dependencies]
netplay = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
netplay-protocol = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
netplay-transport = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This program runs offline, because the transport opens a connection only when the game asks for a room or the queue. The game sends a message before it has a peer, the other player's side of the connection. `carry` takes the request from the desk and brings back the answer.

```rust
use netplay::{TransportDesk, TransportEvent, TransportFailure, TransportRequest};
use netplay_transport::NetplayTransport;

fn main() {
    let mut transport = NetplayTransport::new("wss://example.org");
    let mut desk = TransportDesk::new();

    // The game's side: leave a request.
    desk.request(TransportRequest::Message(b"hello".to_vec()))
        .expect("an empty desk has room");

    // The host's side, once a frame: the desk and a time in milliseconds.
    transport.carry(&mut desk, 0);

    // The game's side: read what came back.
    let event = desk.next_event();
    assert_eq!(event, Some(TransportEvent::Failed(TransportFailure::NoPeer)));
    assert_eq!(transport.peer_path(), None);
}
```

## Open a room

`CreateRoom`, `JoinRoom` and `JoinQueue` open the WebSocket. This program makes a room, prints its code and sends one message to the player who joins. It needs a lobby on your machine: [start one](https://jefersondaniel.com/retro-mugen/host/lobby/#try-it-on-your-machine) at `ws://127.0.0.1:8787` first.

```rust,no_run
use std::time::{Duration, Instant};

use netplay::{TransportDesk, TransportEvent, TransportRequest, WIRE_PROTOCOL_VERSION};
use netplay_protocol::{GameDataDigest, LobbyReply, MatchKey};
use netplay_transport::NetplayTransport;

fn main() {
    let mut transport = NetplayTransport::new("ws://127.0.0.1:8787");
    let mut desk = TransportDesk::new();
    // Two players meet only when their keys are equal.
    let key = MatchKey {
        protocol_version: WIRE_PROTOCOL_VERSION,
        engine_version: "my-game-1.0.0".into(),
        game_data_digest: GameDataDigest::from_bytes([0; 32]),
    };
    desk.request(TransportRequest::CreateRoom { key }).expect("an empty desk has room");

    let started = Instant::now();
    loop {
        transport.carry(&mut desk, started.elapsed().as_millis() as u64);
        while let Some(event) = desk.next_event() {
            match event {
                TransportEvent::Lobby(LobbyReply::Seated(seat)) => println!("room {}", seat.code),
                TransportEvent::PeerConnected => desk
                    .request(TransportRequest::Message(b"hello".to_vec()))
                    .expect("the desk has room"),
                TransportEvent::Message(bytes) => println!("received {} bytes", bytes.len()),
                TransportEvent::Lobby(LobbyReply::Refused(_))
                | TransportEvent::Failed(_)
                | TransportEvent::PeerLeft => return println!("ended: {event:?}"),
                TransportEvent::Lobby(LobbyReply::Queued) | TransportEvent::Datagram(_) => {}
            }
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}
```

It prints a line such as `room 004207`, then waits. The other player sends `JoinRoom` with that code and an equal key. To see both sides connect and exchange data without writing the second one, run the repository's example from the workspace root, with the same lobby running:

```sh
cargo run -p netplay-transport --example two_transports -- ws://127.0.0.1:8787
```

It prints one `pass` line for each of its four scenarios, the time the connections took, then `0 failed`.

## Using it in a host

- **Each frame.** Call `carry` before the game's update, even while the game loads or is paused. Call `send` right after the update, so what it wrote leaves in the same frame.
- **Clock.** Pass milliseconds from any clock that only goes forward. The deadlines use it: 10 seconds to open the lobby's socket, 10 more for its first reply, and 30 seconds to reach a peer once it is known to be there. In a browser, use the page's clock, because `std::time::Instant` panics there.
- **Sending.** Wait for `PeerConnected`. A `Message` arrives in order. A `Datagram` may be lost, repeated or reordered. Keep each message within `LARGEST_GAME_MESSAGE_BYTES` (16 KiB), or the other side ends the connection.
- **Ending.** `Leave` closes whatever is open. The messages sent before it still arrive, within two seconds. A program that is about to end should go on calling `carry` while `is_leaving` says so. When both sides leave in the same frame, one may miss the other's last message, so wait for an answer you need before you leave. After `Refused`, `PeerLeft`, or any `Failed` except `NoPeer`, the attempt is over, and the game can make a new request.
- **Networks.** Some pairs of players can't connect directly and need a relay, which the lobby's operator sets up. `peer_path` says whether a connection is `Direct` or `Relayed`, about a second after it is made.

The transport writes each step of a connection through the `log` crate, on lines that start with `online play:`. Install a logger to see why two players didn't connect. [Reading the connection log](../netplay/online-play.md#reading-the-connection-log)

## Further reading

- Open the Rust API from the checkout with `cargo doc -p netplay-transport --open`. [Public exports](src/lib.rs) · [Two transports in one program](examples/two_transports.rs) · [The game's own host code](../retro-mugen/src/online_carrier.rs)
- Read what the game, the lobby and the two peers say to each other. [Online protocol](https://jefersondaniel.com/retro-mugen/host/protocol/) · [How rollback works](../netplay/online-play.md) · [Relays](https://jefersondaniel.com/retro-mugen/host/lobby/#stun-and-relays)
- Test your game without a network, run a match with rollback, or find another part of the engine. [netplay](../netplay/) · [netplay-protocol](../netplay-protocol/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
