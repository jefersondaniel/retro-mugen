//! [`ClosingConnections`]: peer connections the game let go of while their handshake was in
//! flight, kept and driven silently until letting go of them is safe.
//!
//! Dropping a matchbox socket cancels its handshakes. matchbox 0.15's browser code does not
//! survive that: the ICE-gathering callback stays attached past the cancelled await, and the data
//! channel's open callback expects a channel the cancelled handshake dropped. So on the web a
//! connection left mid-handshake waits here until matchbox settles it (it connects or fails, or
//! its loop ends), however long that takes: a suspended tab may deliver its callbacks late.
//!
//! On native the handshake is plain futures: it pulls the connection's events through channels
//! it owns, and a guard closes the peer connection when it is dropped, so a cancel leaves nothing
//! behind to call back. There a connection waits for the same settling, with a deadline as the
//! last resort, so that a handshake that never settles does not keep its thread for good.

use crate::peer_connection::PeerConnection;

/// The native last resort: longer than ICE takes to give up on a path (about 30 seconds).
#[cfg(not(target_arch = "wasm32"))]
const CLOSING_DEADLINE_MILLISECONDS: u64 = 60_000;

struct ClosingConnection {
    connection: PeerConnection,
    since: u64,
}

/// Usually empty, and one at a time otherwise: it allocates only when a game leaves a handshake.
pub(crate) struct ClosingConnections {
    connections: Vec<ClosingConnection>,
}

impl ClosingConnections {
    pub(crate) fn new() -> Self {
        Self {
            connections: Vec::new(),
        }
    }

    /// Lets go of `connection`: at once when no handshake is in flight, later otherwise.
    pub(crate) fn retire(&mut self, connection: PeerConnection, now: u64) {
        if connection.handshake_in_flight() {
            self.connections.push(ClosingConnection { connection, since: now });
        }
    }

    /// Drives what waits and drops what is done with.
    pub(crate) fn drive(&mut self, now: u64) {
        self.connections.retain_mut(|closing| {
            closing.connection.drive_silently();
            closing.connection.handshake_in_flight() && !past_deadline(closing.since, now)
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn is_empty(&self) -> bool {
        self.connections.is_empty()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn past_deadline(since: u64, now: u64) -> bool {
    now.saturating_sub(since) >= CLOSING_DEADLINE_MILLISECONDS
}

/// On the web a handshake in flight is never cancelled.
#[cfg(target_arch = "wasm32")]
fn past_deadline(_since: u64, _now: u64) -> bool {
    false
}

/// On the web, a transport that is dropped hands what it still closes to a task of the page, which
/// drives it as [`NetplayTransport::carry`](crate::NetplayTransport::carry) did until it is done.
#[cfg(target_arch = "wasm32")]
pub(crate) fn finish_in_background(mut closing: ClosingConnections) {
    use futures_timer::Delay;
    use std::time::Duration;

    /// A few times a second is enough for connections nobody reads.
    const DRIVE_INTERVAL: Duration = Duration::from_millis(250);

    if closing.is_empty() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        // The web has no deadline, so the time given to `drive` does not matter.
        while !closing.is_empty() {
            Delay::new(DRIVE_INTERVAL).await;
            closing.drive(0);
        }
    });
}
