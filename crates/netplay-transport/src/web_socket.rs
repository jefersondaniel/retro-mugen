//! [`WebSocketConnection`]: one WebSocket of text frames, opened without waiting, read and written
//! through two channels.
//!
//! Each platform has its own way to run the socket: a thread of its own on native, the browser's
//! `WebSocket` and its callbacks on the web. Both put what happens on the same channel, so the
//! frame loop polls it.

use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};

#[cfg(not(target_arch = "wasm32"))]
#[path = "web_socket/native.rs"]
mod platform;

#[cfg(target_arch = "wasm32")]
#[path = "web_socket/browser.rs"]
mod platform;

/// How long a socket may take to open before it counts as unreachable. A service that answers at
/// all opens a socket in well under a second; a TCP connect to a host that drops packets would
/// otherwise wait for the system's own timeout, a minute or more.
pub const WEB_SOCKET_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// What happened on a socket, in order. [`Opened`](WebSocketEvent::Opened) comes first, or
/// [`Failed`](WebSocketEvent::Failed) or [`Closed`](WebSocketEvent::Closed) when it never opens;
/// nothing comes after a close or a failure.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum WebSocketEvent {
    Opened,
    /// A text frame. Binary frames are not part of what the service speaks and are skipped.
    Text(String),
    /// A text frame longer than the socket's owner accepts, of this many bytes, dropped where it
    /// came in, unread. Nothing comes after it: the socket is given up.
    TooLong(usize),
    /// The service's certificate is not valid at the time this machine has: most likely its clock is
    /// wrong. Browsers do not tell this from any other failure.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    WrongClock,
    /// The other end closed the socket.
    Closed,
    /// The socket could not be opened, or broke.
    Failed,
}

/// The two ends a socket's owner holds. Dropping `outgoing` closes the socket; dropping
/// `incoming` as well lets its platform part end.
pub(crate) struct WebSocketConnection {
    /// Text frames to send, once the socket is open.
    pub(crate) outgoing: UnboundedSender<String>,
    pub(crate) incoming: UnboundedReceiver<WebSocketEvent>,
}

impl WebSocketConnection {
    /// Starts opening the socket at `address` (`ws://` or `wss://`) and returns at once. A frame
    /// longer than `largest_frame` bytes is not kept: [`WebSocketEvent::TooLong`] takes its place,
    /// so a service, or something posing as one, cannot fill the queue while nobody reads it.
    pub(crate) fn open(address: String, largest_frame: usize) -> Self {
        let (outgoing_sender, outgoing_receiver) = futures::channel::mpsc::unbounded();
        let (incoming_sender, incoming_receiver) = futures::channel::mpsc::unbounded();
        platform::run_web_socket(address, largest_frame, outgoing_receiver, incoming_sender);
        Self {
            outgoing: outgoing_sender,
            incoming: incoming_receiver,
        }
    }

    /// The oldest event waiting, without waiting for one.
    pub(crate) fn next_event(&mut self) -> Option<WebSocketEvent> {
        self.incoming.try_recv().ok()
    }
}
