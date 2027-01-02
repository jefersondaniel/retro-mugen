//! A connection with its signal socket played by the test, and the other game by a real link on this
//! machine.

use std::time::Instant;

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use netplay::TRANSPORT_QUEUE_CAPACITY;

use super::*;

const START: u64 = 5_000;
/// How long a test waits for something that has to happen.
const TEST_LIMIT: Duration = Duration::from_secs(20);

/// The game's side of a connection, and the room's end of its signal socket.
struct Seated {
    connection: PeerConnection,
    desk: TransportDesk,
    outbox: EventOutbox,
    room: UnboundedSender<WebSocketEvent>,
    heard_by_room: UnboundedReceiver<String>,
    now: u64,
    ended: bool,
}

impl Seated {
    fn new(expects_peer: bool) -> Self {
        let (outgoing, heard_by_room) = unbounded();
        let (room, incoming) = unbounded();
        let socket = WebSocketConnection { outgoing, incoming };
        Self {
            connection: PeerConnection::over(socket, expects_peer, Vec::new(), START),
            desk: TransportDesk::new(),
            outbox: EventOutbox::new(),
            room,
            heard_by_room,
            now: START,
            ended: false,
        }
    }

    fn opened(expects_peer: bool) -> Self {
        let mut seated = Self::new(expects_peer);
        seated.hear(WebSocketEvent::Opened);
        seated
    }

    fn hear(&mut self, event: WebSocketEvent) {
        self.room.unbounded_send(event).unwrap();
        self.frame();
    }

    fn room_says(&mut self, kind: &str, peer: &str) {
        self.hear(WebSocketEvent::Text(format!(r#"{{"{kind}":"{peer}"}}"#)));
    }

    fn frame(&mut self) {
        let state = self.connection.poll(&mut self.desk, &mut self.outbox, self.now);
        self.ended |= state == PeerConnectionState::Ended;
        self.outbox.flush(&mut self.desk);
    }

    fn frame_at(&mut self, since_start: u64) -> Option<TransportEvent> {
        self.now = START + since_start;
        self.frame();
        self.desk.next_event()
    }

    /// What the seat sent to its peer through the room.
    fn next_signal(&mut self) -> Option<String> {
        let text = self.heard_by_room.try_recv().ok()?;
        let frame: serde_json::Value = serde_json::from_str(&text).unwrap();
        Some(frame["Signal"]["data"].as_str()?.to_string())
    }
}

/// A seat, and the other game's link.
struct Match {
    seated: Seated,
    other: Link,
    /// What the other game's link told it.
    other_heard: Vec<Event>,
}

impl Match {
    fn new() -> Self {
        let mut seated = Seated::opened(false);
        seated.room_says("NewPeer", "other");
        Self {
            seated,
            other: Link::new(LinkConfig::new(Side::Answer)),
            other_heard: Vec::new(),
        }
    }

    fn connected() -> Self {
        let mut game = Self::new();
        game.until("both connect", |game| {
            game.other_heard.contains(&Event::Connected) && game.seated.connection.connected
        });
        assert_eq!(game.seated.desk.next_event(), Some(TransportEvent::PeerConnected));
        game.other_heard.clear();
        game
    }

    fn poll_other(&mut self) {
        while let Some(signal) = self.seated.next_signal() {
            self.other.signal(&signal);
        }
        while let Some(event) = self.other.poll() {
            let Event::Signal(data) = event else {
                self.other_heard.push(event);
                continue;
            };
            let frame = serde_json::json!({"Signal": {"sender": "other", "data": data}});
            let _ = self.seated.room.unbounded_send(WebSocketEvent::Text(frame.to_string()));
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(started.elapsed() < TEST_LIMIT, "never: {what}");
            self.seated.frame();
            self.poll_other();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn message(number: u32) -> Vec<u8> {
    number.to_le_bytes().to_vec()
}

fn failed(failure: TransportFailure) -> Option<TransportEvent> {
    Some(TransportEvent::Failed(failure))
}

#[test]
fn a_socket_that_never_opens_is_unreachable() {
    for event in [WebSocketEvent::Failed, WebSocketEvent::Closed] {
        let mut seated = Seated::new(true);
        seated.hear(event);
        assert_eq!(seated.desk.next_event(), failed(TransportFailure::ServiceUnreachable));
        assert!(seated.ended);
    }
    let mut seated = Seated::new(true);
    assert_eq!(seated.frame_at(SOCKET_TIMEOUT_MILLISECONDS - 1), None);
    assert_eq!(
        seated.frame_at(SOCKET_TIMEOUT_MILLISECONDS),
        failed(TransportFailure::ServiceUnreachable)
    );
    let mut seated = Seated::new(true);
    seated.hear(WebSocketEvent::WrongClock);
    assert_eq!(seated.desk.next_event(), failed(TransportFailure::WrongClock));
}

#[test]
fn losing_the_socket_while_waiting_ends_the_wait() {
    let mut seated = Seated::opened(false);
    seated.hear(WebSocketEvent::Closed);
    assert_eq!(seated.desk.next_event(), failed(TransportFailure::ServiceClosed));
}

#[test]
fn a_room_waits_without_limit_and_an_expected_peer_has_a_deadline() {
    const AN_HOUR: u64 = 60 * 60 * 1_000;
    assert_eq!(Seated::opened(false).frame_at(AN_HOUR), None);

    let mut seated = Seated::opened(true);
    assert_eq!(seated.frame_at(PEER_CONNECT_DEADLINE_MILLISECONDS - 1), None);
    assert_eq!(
        seated.frame_at(PEER_CONNECT_DEADLINE_MILLISECONDS),
        failed(TransportFailure::CannotReachPeer)
    );
}

#[test]
fn a_peer_who_comes_late_gets_only_the_time_that_is_left() {
    let mut seated = Seated::opened(true);
    seated.now = START + PEER_CONNECT_DEADLINE_MILLISECONDS - 300;
    seated.room_says("NewPeer", "other");
    let started = Instant::now();
    while !seated.ended {
        assert!(started.elapsed() < TEST_LIMIT);
        std::thread::sleep(Duration::from_millis(1));
        seated.frame();
    }
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    assert_eq!(seated.desk.next_event(), failed(TransportFailure::CannotReachPeer));
}

#[test]
fn a_peer_who_goes_while_connecting_ends_the_attempt() {
    let mut seated = Seated::opened(false);
    seated.room_says("NewPeer", "other");
    seated.room_says("PeerLeft", "someone else");
    assert!(!seated.ended);
    seated.room_says("PeerLeft", "other");
    assert_eq!(seated.desk.next_event(), failed(TransportFailure::CannotReachPeer));
}

/// The player who made the room loses their socket just as this one comes, before any offer.
#[test]
fn an_expected_peer_who_goes_before_the_games_meet_ends_the_attempt() {
    let mut seated = Seated::opened(true);
    seated.room_says("PeerLeft", "other");
    assert!(seated.ended);
    assert_eq!(seated.desk.next_event(), failed(TransportFailure::CannotReachPeer));
}

#[test]
fn the_room_hears_from_a_seat_that_waits() {
    let mut seated = Seated::opened(false);
    assert!(seated.heard_by_room.try_recv().is_err());
    seated.frame_at(KEEP_ALIVE_INTERVAL_MILLISECONDS);
    assert_eq!(seated.heard_by_room.try_recv().unwrap(), r#""KeepAlive""#);
    assert!(seated.heard_by_room.try_recv().is_err());
}

#[test]
fn a_match_goes_on_without_the_room() {
    let mut game = Match::connected();
    game.seated.room_says("PeerLeft", "other");
    game.seated.hear(WebSocketEvent::Closed);
    game.seated.connection.send_message(message(1)).unwrap();
    game.other.send_message(&message(2)).unwrap();
    game.until("both hear", |game| {
        game.other_heard == [Event::Message(message(1))]
            && game.seated.desk.next_event() == Some(TransportEvent::Message(message(2)))
    });
    assert!(!game.seated.ended);
}

/// The room closes between the two descriptions and the end of the handshake. It tells the other
/// game, which gives up, so this one can't connect any more.
#[test]
fn losing_the_socket_while_connecting_ends_the_attempt_at_once() {
    let mut game = Match::new();
    game.until("the answer is there", |game| !game.seated.room.is_empty());
    game.seated.hear(WebSocketEvent::Closed);
    assert!(game.seated.ended);
    assert_eq!(game.seated.desk.next_event(), failed(TransportFailure::ServiceClosed));
    assert_eq!(game.seated.desk.next_event(), None);
}

/// The link connected after the last frame, and the socket closed before this one.
#[test]
fn a_link_that_connected_just_before_the_socket_closed_goes_on() {
    /// Which of the two games connects first is up to chance.
    const MOST_TRIES: usize = 50;
    for _ in 0..MOST_TRIES {
        let mut game = Match::new();
        game.until("the other game connects", |game| {
            // Most of the time passes between this game's look at its link and the other's.
            std::thread::sleep(Duration::from_millis(5));
            game.poll_other();
            game.other_heard.contains(&Event::Connected)
        });
        if game.seated.connection.connected {
            continue;
        }
        // The link's own thread gets this far without the game.
        std::thread::sleep(Duration::from_millis(200));
        game.seated.hear(WebSocketEvent::Closed);
        assert!(!game.seated.ended);
        assert_eq!(game.seated.desk.next_event(), Some(TransportEvent::PeerConnected));
        return;
    }
    panic!("the other game never connected first");
}

/// The other game is connected, and this one gives up a moment before it is too.
#[test]
fn a_connected_game_hears_that_the_other_gave_up() {
    let mut game = Match::connected();
    drop(game.seated.connection.link.take());
    let started = Instant::now();
    while !game.other_heard.contains(&Event::Closed(CloseReason::PeerLeft)) {
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", game.other_heard);
        game.poll_other();
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn messages_wait_for_room_and_keep_their_order() {
    /// More than a link holds, in number and in bytes.
    const COUNT: u32 = 3_000;
    let mut game = Match::connected();
    for number in 0..COUNT {
        let mut bytes = message(number);
        bytes.resize(1_000, 0);
        game.seated.connection.send_message(bytes).unwrap();
    }
    assert!(!game.seated.connection.unsent.is_empty(), "the link took them all");
    // A datagram does not wait behind them. Any one may be lost, so several go.
    let datagram = DatagramBytes::from_slice(b"now").unwrap();
    game.until("all messages arrive", |game| {
        let messages = game
            .other_heard
            .iter()
            .filter(|event| matches!(event, Event::Message(_)));
        let arrived = messages.count();
        if arrived < COUNT as usize / 4 {
            game.seated.connection.send_datagram(&datagram);
        }
        arrived == COUNT as usize
    });
    let (datagrams, messages): (Vec<_>, Vec<_>) = game
        .other_heard
        .iter()
        .enumerate()
        .partition(|(_, event)| matches!(event, Event::Datagram(_)));
    assert!(
        datagrams[0].0 < COUNT as usize / 2,
        "the datagram came at {}",
        datagrams[0].0
    );
    for ((_, event), number) in messages.into_iter().zip(0..COUNT) {
        let Event::Message(bytes) = event else {
            panic!("{event:?}");
        };
        assert_eq!(bytes[..4], number.to_le_bytes());
    }
}

#[test]
fn a_farewell_arrives_before_the_end() {
    let mut game = Match::connected();
    for number in 0..5 {
        game.seated.connection.send_message(message(number)).unwrap();
    }
    game.seated.connection.leave(START);
    game.until("the other game hears the end", |game| {
        game.seated.connection.drive_out(START);
        game.other_heard.last() == Some(&Event::Closed(CloseReason::PeerLeft))
    });
    let messages = (0..5).map(|number| Event::Message(message(number)));
    assert!(messages.eq(game.other_heard.iter().take(5).cloned()));
    assert!(game.seated.connection.drive_out(START + FAREWELL_LIMIT_MILLISECONDS));
}

#[test]
fn the_other_games_last_messages_reach_a_game_that_is_slow_to_read() {
    const COUNT: u32 = 3 * TRANSPORT_QUEUE_CAPACITY as u32;
    let mut game = Match::connected();
    for number in 0..COUNT {
        game.other.send_message(&message(number)).unwrap();
    }
    game.other.finish(TEST_LIMIT);
    for number in 0..COUNT {
        let mut event = None;
        let started = Instant::now();
        while event.is_none() {
            assert!(started.elapsed() < TEST_LIMIT, "message {number} never came");
            if !game.seated.ended {
                game.seated.frame();
            }
            game.poll_other();
            game.seated.outbox.flush(&mut game.seated.desk);
            event = game.seated.desk.next_event();
        }
        assert_eq!(event, Some(TransportEvent::Message(message(number))));
    }
    while !game.seated.ended {
        game.seated.frame();
    }
    game.seated.outbox.flush(&mut game.seated.desk);
    assert_eq!(game.seated.desk.next_event(), Some(TransportEvent::PeerLeft));
}

#[test]
fn a_game_that_was_busy_gets_the_newest_datagrams() {
    let mut game = Match::connected();
    for number in 0..500 {
        game.other.send_datagram(&message(number)).unwrap();
        game.seated.frame();
        std::thread::sleep(Duration::from_micros(200));
    }
    std::thread::sleep(Duration::from_millis(50));
    game.seated.frame();
    let mut last = None;
    while let Some(event) = game.seated.desk.next_event() {
        last = Some(event);
    }
    let newest = DatagramBytes::from_slice(&message(499)).unwrap();
    assert_eq!(last, Some(TransportEvent::Datagram(newest)));
}

#[test]
fn the_path_is_known_soon_and_nothing_is_sent_without_a_peer() {
    let mut early = Seated::opened(false);
    assert_eq!(early.connection.send_message(message(1)), Err(TransportFailure::NoPeer));

    let mut game = Match::connected();
    game.until("the path is known", |game| {
        game.seated.now += 100;
        game.seated.connection.path().is_some()
    });
    assert_eq!(game.seated.connection.path(), Some(Path::Direct));
}
