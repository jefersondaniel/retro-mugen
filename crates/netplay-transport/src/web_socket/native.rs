//! A WebSocket on native: `async-tungstenite` on a thread of its own, which ends when the socket
//! closes or its owner lets go of it.
//!
//! The thread waits on the socket and on the frames to send at once, so it sleeps until one of
//! them has something: nothing polls. TLS is rustls with ring and the bundled web roots, the stack
//! matchbox builds already.

use std::pin::pin;
use std::thread;

use async_tungstenite::smol::{connect_async_with_config, ConnectStream};
use async_tungstenite::tungstenite::error::{CapacityError, Error as SocketError};
use async_tungstenite::tungstenite::protocol::WebSocketConfig;
use async_tungstenite::tungstenite::Message;
use async_tungstenite::WebSocketStream;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures::future::{select, Either};
use futures::StreamExt;
use futures_timer::Delay;

use crate::web_socket::{WebSocketEvent, WEB_SOCKET_CONNECT_TIMEOUT};

const THREAD_NAME: &str = "online-transport-web-socket";

/// What the thread waits for next.
enum Turn {
    /// A frame from the other end, the end of the stream, or an error.
    Received(Option<Result<Message, SocketError>>),
    /// A frame to send, or nothing when the owner let go.
    Sending(Option<String>),
}

pub(super) fn run_web_socket(
    address: String,
    largest_frame: usize,
    outgoing: UnboundedReceiver<String>,
    incoming: UnboundedSender<WebSocketEvent>,
) {
    let report = incoming.clone();
    let spawned = thread::Builder::new()
        .name(THREAD_NAME.into())
        .spawn(move || futures::executor::block_on(carry_socket(address, largest_frame, outgoing, incoming)));
    if spawned.is_err() {
        let _ = report.unbounded_send(WebSocketEvent::Failed);
    }
}

async fn carry_socket(
    address: String,
    largest_frame: usize,
    mut outgoing: UnboundedReceiver<String>,
    incoming: UnboundedSender<WebSocketEvent>,
) {
    let Some(mut stream) = connect(&address, largest_frame).await else {
        let _ = incoming.unbounded_send(WebSocketEvent::Failed);
        return;
    };
    if incoming.unbounded_send(WebSocketEvent::Opened).is_err() {
        let _ = stream.close(None).await;
        return;
    }
    loop {
        let turn = match select(stream.next(), outgoing.next()).await {
            Either::Left((received, _)) => Turn::Received(received),
            Either::Right((sending, _)) => Turn::Sending(sending),
        };
        let event = match turn {
            Turn::Received(Some(Ok(Message::Text(text)))) if text.len() > largest_frame => {
                WebSocketEvent::TooLong(text.len())
            }
            Turn::Received(Some(Ok(Message::Text(text)))) => WebSocketEvent::Text(text.as_str().to_string()),
            // tungstenite stops reading a frame or a message past `largest_frame`, before it holds
            // all of it.
            Turn::Received(Some(Err(SocketError::Capacity(CapacityError::MessageTooLong { size, .. })))) => {
                WebSocketEvent::TooLong(size)
            }
            Turn::Received(Some(Ok(Message::Close(_))) | None) => WebSocketEvent::Closed,
            // Pings are answered by tungstenite itself; binary frames are not the service's.
            Turn::Received(Some(Ok(_))) => continue,
            Turn::Received(Some(Err(_))) => WebSocketEvent::Failed,
            Turn::Sending(Some(text)) => match stream.send(Message::text(text)).await {
                Ok(()) => continue,
                Err(_) => WebSocketEvent::Failed,
            },
            Turn::Sending(None) => {
                let _ = stream.close(None).await;
                return;
            }
        };
        let terminal = !matches!(event, WebSocketEvent::Text(_));
        if incoming.unbounded_send(event).is_err() || terminal {
            let _ = stream.close(None).await;
            return;
        }
    }
}

/// The open socket at `address`, or nothing when it cannot be opened within
/// [`WEB_SOCKET_CONNECT_TIMEOUT`]. Its frames and messages are no longer than `largest_frame`.
async fn connect(address: &str, largest_frame: usize) -> Option<WebSocketStream<ConnectStream>> {
    let configuration = WebSocketConfig::default()
        .max_frame_size(Some(largest_frame))
        .max_message_size(Some(largest_frame));
    let connecting = pin!(connect_async_with_config(address, Some(configuration)));
    match select(connecting, Delay::new(WEB_SOCKET_CONNECT_TIMEOUT)).await {
        Either::Left((Ok((stream, _response)), _)) => Some(stream),
        Either::Left((Err(_), _)) | Either::Right(_) => None,
    }
}
