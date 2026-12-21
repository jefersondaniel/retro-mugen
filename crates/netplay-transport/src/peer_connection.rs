//! [`PeerConnection`]: the WebRTC connection to the other seat, through `matchbox_socket`, with
//! two lanes: channel 0 reliable and ordered for messages, channel 1 unreliable and unordered for
//! datagrams.
//!
//! matchbox's loop runs on its own: on a thread of its own on native, as a task of the page on the
//! web, which the transport also runs at once after it sent (see `message_loop`). The frame loop
//! only polls channels. Closing is letting go: once the outgoing channels are dropped the loop
//! ends, its peer connections close, and so does the signal socket. Letting go cancels a handshake
//! in flight, which matchbox 0.15's browser code does not survive (a callback it leaves behind
//! expects what the cancelled handshake dropped), so a connection is let go only once
//! [`handshake_in_flight`](PeerConnection::handshake_in_flight) is false; see
//! [`ClosingConnections`](crate::closing_connections::ClosingConnections).
//!
//! matchbox's "connected" does not mean the peer can read yet. On native (webrtc-rs 0.21), a side
//! opens its negotiated channels only when it handles the end of the SCTP handshake, and a data
//! chunk the peer sent in between is acknowledged and then thrown away ("data channel not
//! existed"). The side that connects first loses its first message that way now and then. So the
//! transport greets the peer first (see `peer_watch`), and only greeted peers carry the game's
//! packets.
//!
//! The connection log's outcome is written here: a line once the peer is greeted, with the time
//! since it was announced, one with the candidate pair once matchbox knows it, and a warning with
//! how far the handshake got when the deadline passes or the handshake fails (`handshake_timeline`
//! has the steps).

use std::sync::Arc;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use matchbox_socket::{ChannelConfig, Packet, PeerId, PeerState, WebRtcSocket, WebRtcSocketBuilder};
use netplay::{DatagramBytes, TransportDesk, TransportEvent, TransportFailure};
use netplay_protocol::Seat;

use crate::candidate_summary::CandidateKind;
use crate::event_outbox::{desk_has_room, EventOutbox};
use crate::handshake_timeline::DescriptionExchange;
use crate::ice_configuration::ice_configuration;
use crate::message_loop::MessageLoop;
use crate::peer_path::{PeerPath, SeatNote};
use crate::peer_watch::{PeerStep, PeerWatch, PEER_CONNECT_DEADLINE_MILLISECONDS};
use crate::reliable_inbox::ReliableInbox;
use crate::reliable_packet::{ReliablePacket, READY_ACKNOWLEDGED_PACKET, READY_PACKET};
use crate::reliable_reader::{FrameRead, PacketFlow, ReliableReader};
use crate::service_signaller::{ServiceSignallerBuilder, SignalWatch};

const RELIABLE_CHANNEL: usize = 0;
const UNRELIABLE_CHANNEL: usize = 1;

/// One try at the signal socket: a refused one fails at once instead of after matchbox's waits
/// of three seconds between tries.
const SIGNAL_SOCKET_ATTEMPTS: u16 = 1;

/// How often the log asks matchbox for the candidate pair until it can tell it: matchbox learns
/// it about once a second, so a few looks a second tell it soon without a look every frame. A host
/// whose WebRTC never says keeps being asked while the peer is connected, at this pace.
const CANDIDATE_PAIR_LOOK_INTERVAL_MILLISECONDS: u64 = 250;

/// The end of a lane this side holds: what it sends, what it receives.
struct Lane {
    outgoing: UnboundedSender<(PeerId, Packet)>,
    incoming: UnboundedReceiver<(PeerId, Packet)>,
}

impl Lane {
    fn take(socket: &mut WebRtcSocket, channel: usize) -> Self {
        let (outgoing, incoming) = socket
            .take_channel(channel)
            .expect("the socket is built with both channels")
            .split();
        Self { outgoing, incoming }
    }
}

/// How far the connection log's outcome is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OutcomeLog {
    /// The peer is not greeted yet.
    Waiting,
    /// The greeting's line is out; the candidate pair's waits, and is looked for again at
    /// `next_look_at` on the host's clock.
    Connected { next_look_at: u64 },
    /// All is told.
    Told,
}

/// What a frame's polling found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PeerConnectionState {
    Open,
    /// The peer left, could not be reached, or the signalling ended; the events say which.
    Ended,
}

pub(crate) struct PeerConnection {
    socket: WebRtcSocket,
    message_loop: MessageLoop,
    reliable: Lane,
    unreliable: Lane,
    signal: Arc<SignalWatch>,
    watch: PeerWatch<PeerId>,
    /// The game has been told [`TransportEvent::PeerConnected`]: nothing from the peer reaches the
    /// desk before. What comes earlier waits in its channel.
    connected_told: bool,
    /// matchbox is done with the handshake: it connected, it failed, or the loop ended.
    handshake_settled: bool,
    /// The peer's messages, in order, until the game takes them.
    waiting_messages: ReliableInbox,
    reader: ReliableReader<(PeerId, Packet)>,
    /// The relay the service gave this seat, by name, when it was usable.
    relay_name: Option<String>,
    /// How many of the seat's ICE servers were left out as unusable.
    unusable_ice_servers: usize,
    browser_refusal: Option<String>,
    /// The URLs the peer connection is given, which hold no credentials.
    ice_servers: Vec<String>,
    outcome_log: OutcomeLog,
}

impl PeerConnection {
    /// Starts connecting to the other seat of `seat`'s room through its signal socket at
    /// `signal_address`, and returns at once.
    pub(crate) fn open(signal_address: String, seat: &Seat) -> Self {
        let signal = Arc::new(SignalWatch::new());
        let configuration = ice_configuration(&seat.ice_servers);
        let ice_servers = configuration.entry.urls.clone();
        #[cfg(target_arch = "wasm32")]
        crate::browser_peer_watch::watch_browser_peer_connections();
        let (mut socket, message_loop) = WebRtcSocketBuilder::new(signal_address)
            .ice_server(configuration.entry)
            .reconnect_attempts(Some(SIGNAL_SOCKET_ATTEMPTS))
            .signaller_builder(Arc::new(ServiceSignallerBuilder { watch: signal.clone() }))
            .add_channel(ChannelConfig::reliable())
            .add_channel(ChannelConfig::unreliable())
            .build();
        let message_loop = MessageLoop::start(message_loop);
        let reliable = Lane::take(&mut socket, RELIABLE_CHANNEL);
        let unreliable = Lane::take(&mut socket, UNRELIABLE_CHANNEL);
        // The second seat, and both seats of a queue, find the other seat taken already.
        let expects_peer = seat.seat != 0 || seat.quick_match;
        Self {
            socket,
            message_loop,
            reliable,
            unreliable,
            signal,
            watch: PeerWatch::new(expects_peer),
            connected_told: false,
            handshake_settled: false,
            waiting_messages: ReliableInbox::new(),
            reader: ReliableReader::new(),
            relay_name: configuration.relay_name,
            unusable_ice_servers: configuration.left_out,
            browser_refusal: configuration.browser_refusal,
            ice_servers,
            outcome_log: OutcomeLog::Waiting,
        }
    }

    /// What the host's log says of this seat.
    pub(crate) fn seat_note(&self) -> SeatNote {
        SeatNote {
            relay: self.relay_name.clone(),
            unusable_ice_servers: self.unusable_ice_servers,
            browser_refusal: self.browser_refusal.clone(),
            ice_servers: self.ice_servers.clone(),
        }
    }

    /// How the greeted peer is reached, once matchbox knows the candidate pair.
    pub(crate) fn path(&self) -> Option<PeerPath> {
        let peer = self.watch.connected_peer()?;
        let relayed = self.socket.is_relayed(peer)?;
        Some(if relayed { PeerPath::Relayed } else { PeerPath::Direct })
    }

    /// Whether letting go of the connection now would cancel a handshake matchbox is still
    /// making. None is made before the room announces a peer.
    pub(crate) fn handshake_in_flight(&self) -> bool {
        self.signal.peer_announced() && !self.handshake_settled
    }

    /// Keeps matchbox's changes and the peer's packets moving for a connection the game no longer
    /// has, without telling it anything, until the handshake is settled.
    pub(crate) fn drive_silently(&mut self) {
        match self.socket.try_update_peers() {
            Ok(changes) => {
                for (_peer, state) in changes {
                    self.note_handshake(state);
                }
            }
            Err(_) => self.handshake_settled = true,
        }
        while self.reliable.incoming.try_recv().is_ok() {}
        while self.unreliable.incoming.try_recv().is_ok() {}
    }

    /// A connection says the handshake is over; a disconnection does too, unless the room said
    /// the peer left, which matchbox reports at once while the handshake goes on until ICE gives
    /// up.
    fn note_handshake(&mut self, state: PeerState) {
        if state == PeerState::Connected || !self.signal.peer_left() {
            self.handshake_settled = true;
        }
    }

    /// Brings in what came since the last frame: the peer's changes, the greeting, the deadline's
    /// verdict, and the peer's messages and datagrams.
    pub(crate) fn poll(&mut self, desk: &mut TransportDesk, outbox: &mut EventOutbox, now: u64) -> PeerConnectionState {
        if self.signal.opened() {
            self.watch.signal_opened(now);
        }
        if self.signal.peer_announced() {
            self.watch.peer_announced(now);
        }
        let mut state = self.update_peers(outbox, now);
        if state == PeerConnectionState::Open {
            state = self.receive_reliable(outbox);
        }
        outbox.flush(desk);
        if state == PeerConnectionState::Ended {
            return state;
        }
        // The outbox is empty only once the `PeerConnected` it was given is on the desk.
        if self.watch.connected_peer().is_some() && outbox.is_empty() {
            self.connected_told = true;
        }
        if self.outcome_log != OutcomeLog::Told {
            self.log_outcome(now);
        }
        self.receive_datagrams(desk);
        if self.connected_told {
            self.deliver_messages(desk, outbox);
        }
        state
    }

    fn update_peers(&mut self, outbox: &mut EventOutbox, now: u64) -> PeerConnectionState {
        // Empty unless something changed: no allocation on a quiet frame.
        let changes = match self.socket.try_update_peers() {
            Ok(changes) => changes,
            Err(_) => {
                self.handshake_settled = true;
                let step = self.watch.signalling_ended();
                return self.take_step(step, outbox);
            }
        };
        for (peer, state) in changes {
            self.note_handshake(state);
            let step = self.watch.peer_changed(peer, state == PeerState::Connected, now);
            if matches!(step, PeerStep::Failed(_)) {
                log::warn!(
                    "online play: the peer connection to the other player failed before it was greeted; {}",
                    self.signal.progress()
                );
            }
            if self.take_step(step, outbox) == PeerConnectionState::Ended {
                return PeerConnectionState::Ended;
            }
        }
        let step = self.watch.tick(now);
        // The tick fails only for the deadline.
        if matches!(step, PeerStep::Failed(_)) {
            let progress = self.signal.progress();
            // The tick ended the connection: a departed peer is one matchbox had connected.
            let unfinished = if self.watch.departed_peer().is_some() {
                "its peer connection was up, but the greeting did not finish"
            } else {
                // matchbox says a peer connected only once its data channels are open.
                match progress.description_exchange() {
                    DescriptionExchange::Crossed => {
                        "the descriptions crossed, but the connection (ICE, DTLS or the data channels) did not open"
                    }
                    DescriptionExchange::AnswerHandedOver => {
                        "the offer arrived and this game's answer was handed to the signal socket, but the connection did not open"
                    }
                    DescriptionExchange::Incomplete => "the descriptions did not cross",
                }
            };
            log::warn!(
                "online play: the other player was not reached {PEER_CONNECT_DEADLINE_MILLISECONDS} ms after it was known to be there, {unfinished}; {progress}"
            );
        }
        self.take_step(step, outbox)
    }

    /// The connection log's outcome: a line once the peer is greeted, and one with the candidate
    /// pair once matchbox knows it, looked for every [`CANDIDATE_PAIR_LOOK_INTERVAL_MILLISECONDS`]
    /// while the peer stays connected. A look reads matchbox's own copy of the pair: no lock, no
    /// allocation.
    fn log_outcome(&mut self, now: u64) {
        let Some(peer) = self.watch.connected_peer() else {
            return;
        };
        match self.outcome_log {
            OutcomeLog::Waiting => {
                let trickled = self.signal.trickled();
                match self.signal.since_announced() {
                    Some(since) => log::info!(
                        "online play: connected to the other player {since} ms after it was announced; {trickled}"
                    ),
                    None => log::info!("online play: connected to the other player; {trickled}"),
                }
                self.outcome_log = OutcomeLog::Connected { next_look_at: now };
            }
            OutcomeLog::Connected { next_look_at } if now >= next_look_at => {
                if let Some(pair) = self.socket.candidate_pair(peer) {
                    let local = CandidateKind::from(pair.local);
                    let remote = CandidateKind::from(pair.remote);
                    if pair.is_relayed() {
                        log::info!(
                            "online play: the connection to the other player goes through a relay, {local} to {remote}"
                        );
                    } else {
                        log::info!("online play: the connection to the other player is direct, {local} to {remote}");
                    }
                    self.outcome_log = OutcomeLog::Told;
                } else {
                    self.outcome_log = OutcomeLog::Connected {
                        next_look_at: now + CANDIDATE_PAIR_LOOK_INTERVAL_MILLISECONDS,
                    };
                }
            }
            OutcomeLog::Connected { .. } | OutcomeLog::Told => {}
        }
    }

    /// Reads the reliable lane: the greeting's packets, and the game's messages, held until the
    /// game is told the peer connected. At most
    /// [`MOST_RELIABLE_PACKETS_PER_FRAME`](crate::MOST_RELIABLE_PACKETS_PER_FRAME) a frame, the
    /// rest the next; a peer that keeps the transport behind for a second is let go (see
    /// `reliable_reader`).
    fn receive_reliable(&mut self, outbox: &mut EventOutbox) -> PeerConnectionState {
        let incoming = &mut self.reliable.incoming;
        let outgoing = &self.reliable.outgoing;
        let watch = &mut self.watch;
        let inbox = &mut self.waiting_messages;
        let read = self.reader.read_frame(
            || incoming.try_recv().ok(),
            |(sender, packet)| {
                let outcome = inbox.read_packet(watch, *sender, packet);
                if let Some(peer) = outcome.acknowledge {
                    let _ = outgoing.unbounded_send((peer, Packet::from_static(&READY_ACKNOWLEDGED_PACKET)));
                }
                match outcome.step {
                    // A full inbox: this message waits until the game took some.
                    _ if outcome.held_back => PacketFlow::HoldBack,
                    PeerStep::Wait => PacketFlow::Next,
                    PeerStep::Connected => {
                        outbox.push(TransportEvent::PeerConnected);
                        PacketFlow::Next
                    }
                    step => PacketFlow::Stop(step),
                }
            },
        );
        match read {
            FrameRead::CaughtUp | FrameRead::Behind => PeerConnectionState::Open,
            FrameRead::Stopped(step) => self.take_step(step, outbox),
            FrameRead::Flooding => {
                let step = self.watch.bounds_broken();
                self.take_step(step, outbox)
            }
        }
    }

    fn take_step(&mut self, step: PeerStep, outbox: &mut EventOutbox) -> PeerConnectionState {
        match step {
            PeerStep::Wait => PeerConnectionState::Open,
            PeerStep::SendReady => {
                if let Some(peer) = self.watch.linked_peer() {
                    self.send_reliable(peer, Packet::from_static(&READY_PACKET));
                }
                PeerConnectionState::Open
            }
            PeerStep::Connected => {
                outbox.push(TransportEvent::PeerConnected);
                PeerConnectionState::Open
            }
            PeerStep::Left => {
                self.keep_last_messages(outbox);
                outbox.push(TransportEvent::PeerLeft);
                PeerConnectionState::Ended
            }
            PeerStep::Failed(failure) => {
                outbox.push(TransportEvent::Failed(failure));
                PeerConnectionState::Ended
            }
        }
    }

    fn send_reliable(&mut self, peer: PeerId, packet: Packet) {
        let _ = self.reliable.outgoing.unbounded_send((peer, packet));
    }

    /// Sends `message` on the reliable lane, or says there is no peer to send it to.
    pub(crate) fn send_message(&mut self, message: Vec<u8>) -> Result<(), TransportFailure> {
        let peer = self.watch.connected_peer().ok_or(TransportFailure::NoPeer)?;
        self.send_reliable(peer, Packet::from(ReliablePacket::game_message(&message)));
        Ok(())
    }

    /// Sends `datagram` on the unreliable lane, or drops it while the game knows no peer.
    /// matchbox takes owned packets, so each datagram costs a copy of its bytes on the heap, and
    /// the channel to matchbox's loop a node of its queue.
    pub(crate) fn send_datagram(&mut self, datagram: &DatagramBytes) {
        if let Some(peer) = self.watch.connected_peer() {
            let packet = Packet::copy_from_slice(datagram.as_slice());
            let _ = self.unreliable.outgoing.unbounded_send((peer, packet));
        }
    }

    /// Hands what was just sent to the data channels now, where that waits otherwise (the web:
    /// see `message_loop`).
    pub(crate) fn hand_over(&self) {
        self.message_loop.run_now();
    }

    /// Datagrams onto the desk as they come, once the game knows the peer. One before, one longer
    /// than a datagram holds, and one from another peer are dropped.
    fn receive_datagrams(&mut self, desk: &mut TransportDesk) {
        let connected_peer = self.watch.connected_peer().filter(|_| self.connected_told);
        while let Ok((peer, packet)) = self.unreliable.incoming.try_recv() {
            let datagram = DatagramBytes::from_slice(&packet).filter(|_| Some(peer) == connected_peer);
            if let Some(datagram) = datagram {
                let _ = desk.deliver(TransportEvent::Datagram(datagram));
            }
        }
    }

    /// Messages onto the desk while it has room and nothing older waits; the rest wait, in
    /// order.
    fn deliver_messages(&mut self, desk: &mut TransportDesk, outbox: &mut EventOutbox) {
        while outbox.is_empty() && desk_has_room(desk) {
            let Some(message) = self.waiting_messages.take() else {
                return;
            };
            let _ = desk.deliver(TransportEvent::Message(message));
        }
    }

    /// The messages the departed peer sent before it left, which must reach the game before it
    /// hears that the peer left, and after it heard that the peer connected: the outbox keeps
    /// that order whether or not `PeerConnected` reached the desk yet.
    fn keep_last_messages(&mut self, outbox: &mut EventOutbox) {
        let incoming = &mut self.reliable.incoming;
        let unread = self.reader.last_packets(move || incoming.try_recv().ok());
        self.waiting_messages
            .keep_last_messages(unread, self.watch.departed_peer(), outbox);
    }
}
