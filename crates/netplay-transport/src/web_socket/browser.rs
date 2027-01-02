//! A WebSocket in a browser: the page's `WebSocket`, whose callbacks put what happens on the
//! channel, and a task that sends the owner's frames until the owner lets go of it.

use std::cell::Cell;
use std::rc::Rc;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use futures::StreamExt;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::js_sys::JsString;
use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

use crate::web_socket::WebSocketEvent;

/// The socket's callbacks, kept alive for as long as the socket is, and taken off it when it is
/// closed.
struct SocketCallbacks {
    opened: Closure<dyn FnMut(Event)>,
    message: Closure<dyn FnMut(MessageEvent)>,
    error: Closure<dyn FnMut(Event)>,
    closed: Closure<dyn FnMut(CloseEvent)>,
}

impl SocketCallbacks {
    /// A browser reports a socket that cannot open as an error and then a close: only the first
    /// of the two reaches the owner, so nothing comes after a failure.
    fn attach(socket: &WebSocket, largest_frame: usize, incoming: &UnboundedSender<WebSocketEvent>) -> Self {
        let ended = Rc::new(Cell::new(false));
        let report = |incoming: &UnboundedSender<WebSocketEvent>, ended: &Rc<Cell<bool>>, event| {
            if !ended.get() {
                ended.set(!matches!(event, WebSocketEvent::Opened | WebSocketEvent::Text(_)));
                let _ = incoming.unbounded_send(event);
            }
        };
        let callbacks = Self {
            opened: Closure::new({
                let (incoming, ended) = (incoming.clone(), ended.clone());
                move |_: Event| report(&incoming, &ended, WebSocketEvent::Opened)
            }),
            message: Closure::new({
                let (incoming, ended) = (incoming.clone(), ended.clone());
                move |event: MessageEvent| {
                    let data = event.data();
                    let Some(text) = data.dyn_ref::<JsString>() else {
                        return;
                    };
                    // A frame has at least as many UTF-8 bytes as UTF-16 units: one with more
                    // units than the limit is too long before it is copied out of the page.
                    let units = text.length() as usize;
                    if units > largest_frame {
                        return report(&incoming, &ended, WebSocketEvent::TooLong(units));
                    }
                    let text = String::from(text);
                    let event = match text.len() > largest_frame {
                        true => WebSocketEvent::TooLong(text.len()),
                        false => WebSocketEvent::Text(text),
                    };
                    report(&incoming, &ended, event);
                }
            }),
            error: Closure::new({
                let (incoming, ended) = (incoming.clone(), ended.clone());
                move |_: Event| report(&incoming, &ended, WebSocketEvent::Failed)
            }),
            closed: Closure::new({
                let (incoming, ended) = (incoming.clone(), ended);
                move |event: CloseEvent| {
                    log::info!("online play: a socket of the service closed, code {}", event.code());
                    report(&incoming, &ended, WebSocketEvent::Closed)
                }
            }),
        };
        socket.set_onopen(Some(callbacks.opened.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(callbacks.message.as_ref().unchecked_ref()));
        socket.set_onerror(Some(callbacks.error.as_ref().unchecked_ref()));
        socket.set_onclose(Some(callbacks.closed.as_ref().unchecked_ref()));
        callbacks
    }

    fn detach(self, socket: &WebSocket) {
        socket.set_onopen(None);
        socket.set_onmessage(None);
        socket.set_onerror(None);
        socket.set_onclose(None);
    }
}

pub(super) fn run_web_socket(
    address: String,
    largest_frame: usize,
    mut outgoing: UnboundedReceiver<String>,
    incoming: UnboundedSender<WebSocketEvent>,
) {
    let Ok(socket) = WebSocket::new(&address) else {
        let _ = incoming.unbounded_send(WebSocketEvent::Failed);
        return;
    };
    let callbacks = SocketCallbacks::attach(&socket, largest_frame, &incoming);
    wasm_bindgen_futures::spawn_local(async move {
        // A send fails only on a socket that is not open, which its callbacks report already.
        while let Some(text) = outgoing.next().await {
            let _ = socket.send_with_str(&text);
        }
        callbacks.detach(&socket);
        let _ = socket.close();
    });
}
