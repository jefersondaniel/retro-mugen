//! Two transports in one process, through a running service, over the whole path. Each scenario
//! makes new connections, and with a number of rounds it runs that often:
//!
//! - `room`: a room made and joined with its code. Both peers connect, exchange messages and
//!   datagrams both ways, and one leaves while the other sees it go. Each side sends its first
//!   message in the frame it is told the peer connected, as a game sends its greeting.
//! - `queue`: the same through the queue.
//! - `farewell`: one side sends messages and leaves in the same frame. The other still gets them
//!   all, before it hears that the peer left.
//! - `abandon`: one side leaves while the two connect, later each round. The other is told, and
//!   the next room works.
//!
//!     cargo run -p netplay-transport --example two_transports -- ws://127.0.0.1:8787 [scenario] [rounds]
//!
//! Prints a summary and exits with 1 on a failure, or when a round takes over a minute.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use netplay::{DatagramBytes, TransportDesk, TransportEvent, TransportRequest, WIRE_PROTOCOL_VERSION};
use netplay_protocol::{GameDataDigest, LobbyReply, MatchKey, Seat, GAME_DATA_DIGEST_LENGTH};
use netplay_transport::NetplayTransport;

const ROUND_TIMEOUT: Duration = Duration::from_secs(60);
/// A frame at 60 frames a second, as a game carries its desk.
const FRAME: Duration = Duration::from_millis(16);
const MESSAGES_EACH_WAY: u32 = 20;
const DATAGRAMS_EACH_WAY: u32 = 300;
const DATAGRAMS_PER_FRAME: u32 = 4;
/// The unreliable lane may lose some; on one machine it should lose next to none.
const DATAGRAMS_EXPECTED_PERCENT: u32 = 90;
const PERCENT: u32 = 100;
/// How long to wait for the last datagrams after the last one was sent.
const DATAGRAM_GRACE: Duration = Duration::from_secs(3);
/// What one side says in the frame it leaves in.
const FAREWELL_MESSAGES: u32 = 5;
/// How many frames more each round of `abandon` lets the two connect for before one leaves.
const ABANDON_STEP_FRAMES: u32 = 2;
/// Any version: the service only compares it.
const ENGINE_VERSION: &str = "0.1.0+two-transports";
/// The bytes of a message or datagram: the sender's seat, then its number.
const SEQUENCE_BYTES: usize = 4;

/// One side: a transport, its desk, and what came to it.
struct Player {
    name: &'static str,
    /// What its messages and datagrams start with.
    index: u8,
    transport: NetplayTransport,
    desk: TransportDesk,
    seat: Option<Seat>,
    queued: bool,
    connected_at: Option<Instant>,
    left: bool,
    failure: Option<String>,
    messages: Vec<u32>,
    datagrams: Vec<bool>,
}

impl Player {
    fn new(name: &'static str, index: u8, service: &str) -> Self {
        Self {
            name,
            index,
            transport: NetplayTransport::new(service),
            desk: TransportDesk::new(),
            seat: None,
            queued: false,
            connected_at: None,
            left: false,
            failure: None,
            messages: Vec::new(),
            datagrams: vec![false; DATAGRAMS_EACH_WAY as usize],
        }
    }

    /// Forgets what came, for the next scenario.
    fn reset(&mut self) {
        self.seat = None;
        self.queued = false;
        self.connected_at = None;
        self.left = false;
        self.failure = None;
        self.messages.clear();
        self.datagrams.fill(false);
    }

    fn request(&mut self, request: TransportRequest) {
        self.desk.request(request).expect("the desk has room");
    }

    fn carry(&mut self, now_milliseconds: u64) {
        self.transport.carry(&mut self.desk, now_milliseconds);
        while let Some(event) = self.desk.next_event() {
            match event {
                TransportEvent::Lobby(LobbyReply::Queued) => self.queued = true,
                TransportEvent::Lobby(LobbyReply::Seated(seat)) => self.seat = Some(seat),
                TransportEvent::Lobby(LobbyReply::Refused(refusal)) => {
                    self.failure = Some(format!("refused: {refusal:?}"));
                }
                TransportEvent::PeerConnected => {
                    self.connected_at = Some(Instant::now());
                    let first = packet(self.index, 0);
                    self.desk
                        .request(TransportRequest::Message(first))
                        .expect("the desk has room");
                }
                TransportEvent::PeerLeft => self.left = true,
                TransportEvent::Failed(failure) => self.failure = Some(format!("failed: {failure:?}")),
                TransportEvent::Message(bytes) => self.messages.push(sequence(&bytes)),
                TransportEvent::Datagram(datagram) => {
                    if let Some(received) = self.datagrams.get_mut(sequence(datagram.as_slice()) as usize) {
                        *received = true;
                    }
                }
            }
        }
    }

    fn datagrams_received(&self) -> u32 {
        self.datagrams.iter().filter(|received| **received).count() as u32
    }
}

fn sequence(bytes: &[u8]) -> u32 {
    let mut number = [0; SEQUENCE_BYTES];
    if let Some(tail) = bytes.get(1..=SEQUENCE_BYTES) {
        number.copy_from_slice(tail);
    }
    u32::from_le_bytes(number)
}

fn packet(seat: u8, number: u32) -> Vec<u8> {
    let mut bytes = vec![seat];
    bytes.extend_from_slice(&number.to_le_bytes());
    bytes
}

/// One round of a scenario: what it found, or what went wrong.
type Scenario = fn(&mut Run, &MatchKey) -> Result<String, String>;

struct Run {
    started: Instant,
    players: [Player; 2],
    round: u32,
    round_started: Instant,
    /// How long each round's peers took to connect, from the second's request.
    connected_in: Vec<Duration>,
}

impl Run {
    fn now_milliseconds(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// One frame of both players.
    fn frame(&mut self) -> Result<(), String> {
        let now = self.now_milliseconds();
        for player in &mut self.players {
            player.carry(now);
            if let Some(failure) = &player.failure {
                return Err(format!("{}: {failure}", player.name));
            }
        }
        if self.round_started.elapsed() > ROUND_TIMEOUT {
            return Err(format!("the round took over {} seconds", ROUND_TIMEOUT.as_secs()));
        }
        std::thread::sleep(FRAME);
        Ok(())
    }

    fn wait_until(&mut self, what: &str, done: impl Fn(&[Player; 2]) -> bool) -> Result<(), String> {
        while !done(&self.players) {
            self.frame().map_err(|error| format!("waiting until {what}: {error}"))?;
        }
        Ok(())
    }

    /// Both peers connected: messages and datagrams both ways, then the first one leaves.
    fn exchange(&mut self) -> Result<String, String> {
        for (seat, player) in self.players.iter_mut().enumerate() {
            // The first was sent as the peer connected.
            for number in 1..MESSAGES_EACH_WAY {
                player.request(TransportRequest::Message(packet(seat as u8, number)));
            }
        }
        let mut number = 0;
        while number < DATAGRAMS_EACH_WAY {
            for (seat, player) in self.players.iter_mut().enumerate() {
                for offset in 0..DATAGRAMS_PER_FRAME {
                    let bytes = packet(seat as u8, number + offset);
                    player
                        .desk
                        .send_datagram(&DatagramBytes::from_slice(&bytes).expect("a short datagram"));
                }
            }
            number += DATAGRAMS_PER_FRAME;
            self.frame()?;
        }
        let last_sent = Instant::now();
        while last_sent.elapsed() < DATAGRAM_GRACE
            && !self.players.iter().all(|player| {
                player.datagrams_received() == DATAGRAMS_EACH_WAY && player.messages.len() == MESSAGES_EACH_WAY as usize
            })
        {
            self.frame()?;
        }

        let mut summary = String::new();
        for player in &self.players {
            let in_order: Vec<u32> = (0..MESSAGES_EACH_WAY).collect();
            if player.messages != in_order {
                return Err(format!("{} got messages {:?}", player.name, player.messages));
            }
            let datagrams = player.datagrams_received();
            if datagrams * PERCENT < DATAGRAMS_EACH_WAY * DATAGRAMS_EXPECTED_PERCENT {
                return Err(format!(
                    "{} got {datagrams} of {DATAGRAMS_EACH_WAY} datagrams",
                    player.name
                ));
            }
            summary.push_str(&format!(
                "{}: {} of {MESSAGES_EACH_WAY} messages in order, {datagrams} of {DATAGRAMS_EACH_WAY} datagrams; ",
                player.name,
                player.messages.len()
            ));
        }

        let left_at = Instant::now();
        self.players[0].request(TransportRequest::Leave);
        self.wait_until("the second sees the first leave", |players| players[1].left)?;
        summary.push_str(&format!("left seen in {} ms", left_at.elapsed().as_millis()));
        self.players[1].request(TransportRequest::Leave);
        self.frame()?;
        Ok(summary)
    }

    /// A room of the first's, which the second has asked to join.
    fn meet_in_room(&mut self, key: &MatchKey) -> Result<(), String> {
        self.players[0].request(TransportRequest::CreateRoom { key: key.clone() });
        self.wait_until("the room is made", |players| players[0].seat.is_some())?;
        let code = self.players[0].seat.as_ref().map(|seat| seat.code).expect("seated");
        self.players[1].request(TransportRequest::JoinRoom { code, key: key.clone() });
        Ok(())
    }

    fn wait_until_connected(&mut self) -> Result<String, String> {
        let asked_at = Instant::now();
        self.wait_until("both peers connect", |players| {
            players.iter().all(|player| player.connected_at.is_some())
        })?;
        let took = asked_at.elapsed();
        self.connected_in.push(took);
        Ok(format!("connected {} ms after the second's request", took.as_millis()))
    }

    fn room(&mut self, key: &MatchKey) -> Result<String, String> {
        self.meet_in_room(key)?;
        let connected = self.wait_until_connected()?;
        self.check_seats(false)?;
        Ok(format!("{connected}; {}", self.exchange()?))
    }

    fn queue(&mut self, key: &MatchKey) -> Result<String, String> {
        self.players[0].request(TransportRequest::JoinQueue { key: key.clone() });
        self.wait_until("the first is queued", |players| players[0].queued)?;
        self.players[1].request(TransportRequest::JoinQueue { key: key.clone() });
        let connected = self.wait_until_connected()?;
        self.check_seats(true)?;
        Ok(format!("{connected}; {}", self.exchange()?))
    }

    fn farewell(&mut self, key: &MatchKey) -> Result<String, String> {
        self.meet_in_room(key)?;
        self.wait_until_connected()?;
        let leaver = (self.round % 2) as usize;
        let other = 1 - leaver;
        // The first of its messages went as the peer connected.
        for number in 1..=FAREWELL_MESSAGES {
            self.players[leaver].request(TransportRequest::Message(packet(leaver as u8, number)));
        }
        self.players[leaver].request(TransportRequest::Leave);
        self.wait_until("the other sees it leave", |players| players[other].left)?;
        let expected: Vec<u32> = (0..=FAREWELL_MESSAGES).collect();
        let player = &mut self.players[other];
        if player.messages != expected {
            return Err(format!(
                "{} got messages {:?} of a farewell",
                player.name, player.messages
            ));
        }
        player.request(TransportRequest::Leave);
        self.frame()?;
        Ok("the whole farewell came before the end".into())
    }

    fn abandon(&mut self, key: &MatchKey) -> Result<String, String> {
        self.meet_in_room(key)?;
        let frames = self.round * ABANDON_STEP_FRAMES;
        for _ in 0..frames {
            self.frame()?;
        }
        let leaver = (self.round % 2) as usize;
        let other = 1 - leaver;
        self.players[leaver].request(TransportRequest::Leave);
        // The other may be told at once, or only when the connection's time is over: it doesn't wait.
        self.frame()?;
        self.players[other].request(TransportRequest::Leave);
        for player in &mut self.players {
            player.reset();
        }
        self.meet_in_room(key)?;
        let connected = self.wait_until_connected()?;
        Ok(format!(
            "left after {frames} frames, then {connected}; {}",
            self.exchange()?
        ))
    }

    fn check_seats(&self, quick_match: bool) -> Result<(), String> {
        let seats: Vec<(u8, bool)> = self
            .players
            .iter()
            .filter_map(|player| player.seat.as_ref().map(|seat| (seat.seat, seat.quick_match)))
            .collect();
        if seats != [(0, quick_match), (1, quick_match)] {
            return Err(format!("unexpected seats {seats:?}"));
        }
        Ok(())
    }
}

/// A digest of its own each run, so that the queue meets no one left from an earlier run.
fn fresh_key() -> MatchKey {
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut digest = [0; GAME_DATA_DIGEST_LENGTH];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = nanoseconds.to_le_bytes()[index % std::mem::size_of::<u128>()];
    }
    MatchKey {
        protocol_version: WIRE_PROTOCOL_VERSION,
        engine_version: ENGINE_VERSION.into(),
        game_data_digest: GameDataDigest::from_bytes(digest),
    }
}

fn main() {
    let Some(service) = std::env::args().nth(1) else {
        eprintln!("usage: two_transports <service address, such as ws://127.0.0.1:8787> [room|queue]");
        std::process::exit(2);
    };
    let only = std::env::args().nth(2);
    let rounds = std::env::args()
        .nth(3)
        .map_or(1, |rounds| rounds.parse().expect("a number of rounds"));
    let mut run = Run {
        started: Instant::now(),
        players: [Player::new("first", 0, &service), Player::new("second", 1, &service)],
        round: 0,
        round_started: Instant::now(),
        connected_in: Vec::new(),
    };
    let key = fresh_key();
    let scenarios: [(&str, Scenario); 4] = [
        ("room", Run::room),
        ("queue", Run::queue),
        ("farewell", Run::farewell),
        ("abandon", Run::abandon),
    ];
    let mut failures = 0;
    for (name, scenario) in scenarios {
        if only.as_deref().is_some_and(|only| only != name) {
            continue;
        }
        for round in 0..rounds {
            run.round = round;
            run.round_started = Instant::now();
            for player in &mut run.players {
                player.reset();
            }
            match scenario(&mut run, &key) {
                Ok(summary) => println!("pass  {name}: {summary}"),
                Err(error) => {
                    println!("FAIL  {name}: {error}");
                    failures += 1;
                    for player in &mut run.players {
                        player.reset();
                        player.request(TransportRequest::Leave);
                    }
                    let _ = run.frame();
                }
            }
        }
    }
    run.connected_in.sort();
    if let (Some(median), Some(longest)) = (
        run.connected_in.get(run.connected_in.len() / 2),
        run.connected_in.last(),
    ) {
        println!(
            "{} connections: median {} ms, longest {} ms",
            run.connected_in.len(),
            median.as_millis(),
            longest.as_millis()
        );
    }
    println!("{failures} failed, in {} ms", run.started.elapsed().as_millis());
    std::process::exit(i32::from(failures > 0));
}
