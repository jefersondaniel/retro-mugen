//! [`ServiceSignallerBuilder`]: matchbox's signalling over the crate's own WebSocket, so that the
//! transport sees what matchbox does not tell: when the signal socket opened and when a peer was
//! announced, and so that opening the socket has a timeout. Every frame passes here, so the
//! connection log of the handshake is written here too (`handshake_timeline`).
//!
//! The room speaks matchbox's protocol: JSON text frames of
//! [`PeerEvent`] one way and [`PeerRequest`] the other.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::future::{select, Either};
use futures::StreamExt;
use futures_timer::Delay;
use matchbox_socket::async_trait::async_trait;
use matchbox_socket::{PeerEvent, PeerRequest, SignalingError, Signaller, SignallerBuilder};

use crate::handshake_timeline::{HandshakeProgress, HandshakeTimeline, Side, TrickledTotals};
use crate::transport_clock::TransportClock;
use crate::web_socket::{WebSocketConnection, WebSocketEvent, WEB_SOCKET_CONNECT_TIMEOUT};

/// The longest signalling frame read. The service passes on frames of at most 16 KiB from the
/// other seat (`LARGEST_TEXT_FRAME` in `lobby-service`), wrapped with the sender's id.
const LARGEST_SIGNAL_FRAME_BYTES: usize = 32 * 1024;

/// What the signalling has seen so far, shared with the transport that polls it each frame.
#[derive(Debug)]
pub(crate) struct SignalWatch {
    opened: AtomicBool,
    peer_announced: AtomicBool,
    peer_left: AtomicBool,
    /// The connection log's clock, from the seat.
    clock: TransportClock,
    /// Written by the signaller at each frame, read by the transport once, for the outcome's line.
    timeline: Mutex<HandshakeTimeline>,
}

impl SignalWatch {
    /// A watch for a seat that just arrived: its clock starts now.
    pub(crate) fn new() -> Self {
        Self {
            opened: AtomicBool::new(false),
            peer_announced: AtomicBool::new(false),
            peer_left: AtomicBool::new(false),
            clock: TransportClock::new(),
            timeline: Mutex::new(HandshakeTimeline::default()),
        }
    }

    /// A log line that panicked while it held the timeline leaves it as it was.
    fn timeline(&self) -> MutexGuard<'_, HandshakeTimeline> {
        self.timeline.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes a step of the handshake, at the clock's time.
    fn note(&self, step: impl FnOnce(&mut HandshakeTimeline, u64)) {
        let now = self.clock.now_milliseconds();
        step(&mut self.timeline(), now);
    }

    /// How long ago the other player was announced, if it was.
    pub(crate) fn since_announced(&self) -> Option<u64> {
        self.timeline().since_announced(self.clock.now_milliseconds())
    }

    /// The candidates trickled each way so far.
    pub(crate) fn trickled(&self) -> TrickledTotals {
        self.timeline().trickled()
    }

    /// How far the handshake got, for the outcome's line.
    pub(crate) fn progress(&self) -> HandshakeProgress {
        self.timeline().progress(self.clock.now_milliseconds())
    }

    /// The signal socket opened.
    pub(crate) fn opened(&self) -> bool {
        self.opened.load(Ordering::Acquire)
    }

    /// The room named another seat: told this one to make an offer to it, or passed on its
    /// offer.
    pub(crate) fn peer_announced(&self) -> bool {
        self.peer_announced.load(Ordering::Acquire)
    }

    /// The room said a seat's socket closed. matchbox reports that as a disconnection even while
    /// a handshake with that seat goes on.
    pub(crate) fn peer_left(&self) -> bool {
        self.peer_left.load(Ordering::Acquire)
    }
}

/// Opens the room's signal socket once: matchbox asks for a number of attempts, and the transport
/// asks for one, so that a refused socket fails at once.
#[derive(Debug)]
pub(crate) struct ServiceSignallerBuilder {
    pub(crate) watch: Arc<SignalWatch>,
}

struct ServiceSignaller {
    connection: WebSocketConnection,
    watch: Arc<SignalWatch>,
}

#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
impl SignallerBuilder for ServiceSignallerBuilder {
    async fn new_signaller(
        &self,
        _attempts: Option<u16>,
        room_url: String,
    ) -> Result<Box<dyn Signaller>, SignalingError> {
        let mut connection = WebSocketConnection::open(room_url, LARGEST_SIGNAL_FRAME_BYTES);
        let first = select(connection.incoming.next(), Delay::new(WEB_SOCKET_CONNECT_TIMEOUT)).await;
        if !matches!(first, Either::Left((Some(WebSocketEvent::Opened), _))) {
            return Err(SignalingError::UserImplementationError(
                "the signal socket did not open".into(),
            ));
        }
        self.watch.opened.store(true, Ordering::Release);
        self.watch.note(HandshakeTimeline::socket_opened);
        Ok(Box::new(ServiceSignaller {
            connection,
            watch: self.watch.clone(),
        }))
    }
}

#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
impl Signaller for ServiceSignaller {
    async fn send(&mut self, request: PeerRequest) -> Result<(), SignalingError> {
        let text = serde_json::to_string(&request)
            .map_err(|error| SignalingError::UserImplementationError(error.to_string()))?;
        self.connection
            .outgoing
            .unbounded_send(text)
            .map_err(|_| SignalingError::StreamExhausted)?;
        // Only what the signal socket took is in the log.
        if let PeerRequest::Signal { data, .. } = &request {
            self.watch.note(|timeline, now| timeline.signal_sent(data, now));
        }
        Ok(())
    }

    async fn next_message(&mut self) -> Result<PeerEvent, SignalingError> {
        match self.connection.incoming.next().await {
            Some(WebSocketEvent::Text(text)) => {
                let event: PeerEvent = serde_json::from_str(&text).map_err(|_| SignalingError::UnknownFormat)?;
                match &event {
                    PeerEvent::NewPeer(_) => {
                        self.watch.peer_announced.store(true, Ordering::Release);
                        self.watch
                            .note(|timeline, now| timeline.peer_announced(Side::ThisGame, now));
                    }
                    PeerEvent::Signal { data, .. } => {
                        self.watch.peer_announced.store(true, Ordering::Release);
                        self.watch.note(|timeline, now| timeline.signal_received(data, now));
                    }
                    PeerEvent::PeerLeft(_) => {
                        self.watch.peer_left.store(true, Ordering::Release);
                        self.watch.note(HandshakeTimeline::peer_left);
                    }
                    PeerEvent::IdAssigned(_) => {}
                }
                Ok(event)
            }
            // A frame matchbox would not understand: it skips those and reads on.
            Some(WebSocketEvent::Opened) => Err(SignalingError::UnknownFormat),
            // A clean close ends the signalling as matchbox's own socket does.
            Some(WebSocketEvent::Closed) | None => Err(SignalingError::StreamExhausted),
            Some(WebSocketEvent::Failed) => Err(SignalingError::UserImplementationError(
                "the signal socket broke".into(),
            )),
            Some(WebSocketEvent::TooLong(length)) => {
                log::warn!("online play: a signalling frame of {length} bytes was dropped, longer than any");
                Err(SignalingError::UserImplementationError(
                    "the signal socket brought a frame longer than any".into(),
                ))
            }
        }
    }
}
