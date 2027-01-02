//! A WebSocket on native hosts and consoles: `tungstenite` over the standard library's TCP, on a
//! thread of its own, which ends when the socket closes or its owner lets go of it.
//!
//! The thread waits for the other end for [`READ_WAIT`] at a time and looks in between for frames to
//! send, so that it needs nothing but a socket with a timeout, which the PlayStation Vita has too.
//! The sockets carry a few frames while two players meet and next to nothing afterwards. TLS is
//! `rustls` with `ring` and the bundled web roots. A certificate is always checked.
//!
//! Opening a socket is a request to the lobby: it takes a seat in a room, or a player out of the queue.
//! So nothing is asked for a game that has given up, however long the name took to look up ([`Attempt`]).

use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::mpsc::{TryRecvError, UnboundedReceiver, UnboundedSender};
use rustls::CertificateError;
use tungstenite::client::IntoClientRequest;
use tungstenite::error::{CapacityError, Error as SocketError};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{HandshakeError, Message, WebSocket};

use crate::web_socket::{WebSocketEvent, WEB_SOCKET_CONNECT_TIMEOUT};

const THREAD_NAME: &str = "online-web-socket";
/// What the TLS handshake needs, with room to spare: a console's own default is not enough.
const THREAD_STACK_BYTES: usize = 512 * 1024;

/// The longest a frame to send waits while nothing arrives, and how soon a socket that is being opened
/// notices that its owner let go: about one frame of the game.
const READ_WAIT: Duration = Duration::from_millis(20);
/// How long the other end may take no bytes before the socket counts as broken.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

const SECURE_SCHEME: &str = "wss";
const SECURE_PORT: u16 = 443;
const PLAIN_PORT: u16 = 80;

type Socket = WebSocket<MaybeTlsStream<ServiceStream>>;

/// The opening of a socket, for as long as its owner waits for it.
#[derive(Clone)]
struct Attempt {
    deadline: Instant,
    /// Closed once the owner let go of the socket.
    incoming: UnboundedSender<WebSocketEvent>,
}

impl Attempt {
    /// It starts now, as the owner's own wait does.
    fn new(incoming: UnboundedSender<WebSocketEvent>) -> Self {
        Self {
            deadline: Instant::now() + WEB_SOCKET_CONNECT_TIMEOUT,
            incoming,
        }
    }

    /// An error once the time is over, or the owner let go.
    fn time_left(&self) -> io::Result<Duration> {
        if self.incoming.is_closed() {
            return Err(io::Error::new(ErrorKind::ConnectionAborted, "the game gave up on it"));
        }
        let left = self.deadline.saturating_duration_since(Instant::now());
        match left.is_zero() {
            true => Err(ErrorKind::TimedOut.into()),
            false => Ok(left),
        }
    }
}

/// The connection under a socket. While the socket is being opened it looks at the attempt before each
/// write and while it waits for the other end: after TLS's own messages, the request is a write too.
struct ServiceStream {
    stream: TcpStream,
    /// None once the socket is open.
    opening: Option<Attempt>,
}

impl Read for ServiceStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.stream.read(buffer);
            let Some(attempt) = &self.opening else {
                return read;
            };
            attempt.time_left()?;
            match read {
                Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                read => return read,
            }
        }
    }
}

impl Write for ServiceStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(attempt) = &self.opening {
            attempt.time_left()?;
        }
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

pub(super) fn run_web_socket(
    address: String,
    largest_frame: usize,
    outgoing: UnboundedReceiver<String>,
    incoming: UnboundedSender<WebSocketEvent>,
) {
    let report = incoming.clone();
    let attempt = Attempt::new(incoming.clone());
    let spawned = thread::Builder::new()
        .name(THREAD_NAME.into())
        .stack_size(THREAD_STACK_BYTES)
        .spawn(move || {
            let end = carry_socket(&address, largest_frame, attempt, outgoing, &incoming).unwrap_or_else(|error| {
                // The text of an error names no address: the socket is given one that is looked up already.
                log::info!("online play: a socket of the service ended: {error}");
                end_of(&error)
            });
            let _ = incoming.unbounded_send(end);
        });
    if spawned.is_err() {
        let _ = report.unbounded_send(WebSocketEvent::Failed);
    }
}

/// Opens the socket and carries its frames to its end, or until the owner lets go of it.
fn carry_socket(
    address: &str,
    largest_frame: usize,
    attempt: Attempt,
    mut outgoing: UnboundedReceiver<String>,
    incoming: &UnboundedSender<WebSocketEvent>,
) -> Result<WebSocketEvent, SocketError> {
    let mut socket = connect(address, largest_frame, attempt, engine_net::look_up_name)?;
    let _ = incoming.unbounded_send(WebSocketEvent::Opened);
    loop {
        loop {
            match outgoing.try_recv() {
                Ok(text) => socket.send(Message::text(text))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Closed) => {
                    socket.close(None)?;
                    socket.flush()?;
                    return Ok(WebSocketEvent::Closed);
                }
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let _ = incoming.unbounded_send(WebSocketEvent::Text(text.as_str().to_string()));
            }
            Ok(Message::Close(frame)) => {
                let code = frame.map_or(CloseCode::Status, |frame| frame.code);
                log::info!("online play: the service closed a socket, code {code}");
                // Its answer.
                let _ = socket.flush();
                return Ok(WebSocketEvent::Closed);
            }
            // Pings are answered by tungstenite itself; binary frames are not the service's.
            Ok(_) => {}
            Err(SocketError::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(error),
        }
    }
}

fn end_of(error: &SocketError) -> WebSocketEvent {
    match error {
        // tungstenite stops reading a message past the limit before it holds all of it.
        SocketError::Capacity(CapacityError::MessageTooLong { size, .. }) => WebSocketEvent::TooLong(*size),
        SocketError::ConnectionClosed | SocketError::AlreadyClosed => WebSocketEvent::Closed,
        SocketError::Io(error) if is_clock_error(error) => WebSocketEvent::WrongClock,
        _ => WebSocketEvent::Failed,
    }
}

/// Whether TLS refused the certificate only for the time it is valid.
fn is_clock_error(error: &io::Error) -> bool {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>());
    matches!(
        inner,
        Some(rustls::Error::InvalidCertificate(
            CertificateError::NotValidYet
                | CertificateError::NotValidYetContext { .. }
                | CertificateError::Expired
                | CertificateError::ExpiredContext { .. }
        ))
    )
}

/// The open socket at `address`, within the time of `attempt`. `look_up` finds the addresses of a name.
/// The system may take longer than that for it and can't be stopped, but nothing is sent then.
fn connect(
    address: &str,
    largest_frame: usize,
    attempt: Attempt,
    look_up: impl FnOnce(&str, u16) -> io::Result<Vec<SocketAddr>>,
) -> Result<Socket, SocketError> {
    let request = address.into_client_request()?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
    let default_port = match uri.scheme_str() {
        Some(SECURE_SCHEME) => SECURE_PORT,
        _ => PLAIN_PORT,
    };
    let places = look_up(host, uri.port_u16().unwrap_or(default_port))?;
    let stream = connect_to_one(&places, &attempt)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(READ_WAIT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let stream = ServiceStream {
        stream,
        opening: Some(attempt),
    };
    let configuration = WebSocketConfig::default()
        .max_frame_size(Some(largest_frame))
        .max_message_size(Some(largest_frame));
    let opened = tungstenite::client_tls_with_config(request, stream, Some(configuration), None);
    let (mut socket, _response) = opened.map_err(|error| match error {
        HandshakeError::Failure(error) => error,
        HandshakeError::Interrupted(_) => io::Error::from(ErrorKind::TimedOut).into(),
    })?;
    let stream = match socket.get_mut() {
        MaybeTlsStream::Rustls(secure) => &mut secure.sock,
        MaybeTlsStream::Plain(stream) => stream,
        _ => return Err(io::Error::from(ErrorKind::Unsupported).into()),
    };
    stream.opening = None;
    Ok(socket)
}

/// A connection to the first of `places` that answers. Each gets its share of the time, so that one
/// that says nothing, as an IPv6 address in many networks, leaves some for the next.
fn connect_to_one(places: &[SocketAddr], attempt: &Attempt) -> io::Result<TcpStream> {
    let mut last = io::Error::from(ErrorKind::NotFound);
    for (tried, place) in places.iter().enumerate() {
        let share = attempt.time_left()? / (places.len() - tried) as u32;
        match TcpStream::connect_timeout(place, share) {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::mpsc;

    use futures::channel::mpsc::UnboundedReceiver;

    use super::*;
    use crate::web_socket::WebSocketConnection;

    const LARGEST_FRAME: usize = 100;
    const TEST_LIMIT: Duration = Duration::from_secs(20);

    /// A server for one socket on this machine, and the address it is at.
    fn serve(play: impl FnOnce(WebSocket<TcpStream>) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("ws://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            play(tungstenite::accept(stream).unwrap());
        });
        address
    }

    fn next(incoming: &mut UnboundedReceiver<WebSocketEvent>) -> Option<WebSocketEvent> {
        let started = Instant::now();
        loop {
            match incoming.try_recv() {
                Ok(event) => return Some(event),
                Err(TryRecvError::Closed) => return None,
                Err(TryRecvError::Empty) => assert!(started.elapsed() < TEST_LIMIT, "nothing came"),
            }
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn carries_frames_both_ways_and_closes_when_let_go() {
        let (heard, hears) = mpsc::channel();
        let address = serve(move |mut server| {
            server.send(Message::text("welcome")).unwrap();
            while let Ok(message) = server.read() {
                heard.send(message).unwrap();
            }
        });
        let mut connection = WebSocketConnection::open(address, LARGEST_FRAME);
        assert_eq!(next(&mut connection.incoming), Some(WebSocketEvent::Opened));
        assert_eq!(
            next(&mut connection.incoming),
            Some(WebSocketEvent::Text("welcome".into()))
        );
        for text in ["one", "two"] {
            connection.outgoing.unbounded_send(text.into()).unwrap();
        }
        assert_eq!(hears.recv_timeout(TEST_LIMIT).unwrap(), Message::text("one"));
        assert_eq!(hears.recv_timeout(TEST_LIMIT).unwrap(), Message::text("two"));
        drop(connection);
        assert!(hears.recv_timeout(TEST_LIMIT).unwrap().is_close());
    }

    #[test]
    fn a_close_ends_it_and_a_long_frame_is_not_kept() {
        let address = serve(|mut server| {
            server.close(None).unwrap();
            while server.read().is_ok() {}
        });
        let mut connection = WebSocketConnection::open(address, LARGEST_FRAME);
        assert_eq!(next(&mut connection.incoming), Some(WebSocketEvent::Opened));
        assert_eq!(next(&mut connection.incoming), Some(WebSocketEvent::Closed));
        assert_eq!(next(&mut connection.incoming), None);

        let address = serve(|mut server| {
            server.send(Message::text("x".repeat(LARGEST_FRAME + 1))).unwrap();
            while server.read().is_ok() {}
        });
        let mut connection = WebSocketConnection::open(address, LARGEST_FRAME);
        assert_eq!(next(&mut connection.incoming), Some(WebSocketEvent::Opened));
        assert_eq!(
            next(&mut connection.incoming),
            Some(WebSocketEvent::TooLong(LARGEST_FRAME + 1))
        );
    }

    #[test]
    fn a_place_where_nothing_answers_fails() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        for address in [format!("ws://{free}"), "not an address".into()] {
            let mut connection = WebSocketConnection::open(address, LARGEST_FRAME);
            assert_eq!(next(&mut connection.incoming), Some(WebSocketEvent::Failed));
        }
    }

    /// An attempt, and what its owner holds.
    fn attempt() -> (Attempt, UnboundedReceiver<WebSocketEvent>) {
        let (incoming, held) = futures::channel::mpsc::unbounded();
        (Attempt::new(incoming), held)
    }

    fn kind_of(result: Result<Socket, SocketError>) -> ErrorKind {
        match result {
            Err(SocketError::Io(error)) => error.kind(),
            Err(error) => panic!("{error}"),
            Ok(_) => panic!("it opened"),
        }
    }

    /// Nobody connected to it.
    fn nobody_came(listener: &TcpListener) -> bool {
        listener.set_nonblocking(true).unwrap();
        matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock)
    }

    #[test]
    fn a_name_found_after_the_owner_gave_up_or_the_time_was_over_is_not_used() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let place = listener.local_addr().unwrap();

        let (given_up, held) = attempt();
        let opened = connect("ws://lobby.test", LARGEST_FRAME, given_up, |_, _| {
            drop(held);
            Ok(vec![place])
        });
        assert_eq!(kind_of(opened), ErrorKind::ConnectionAborted);

        let (mut late, _held) = attempt();
        late.deadline = Instant::now() + Duration::from_millis(20);
        let opened = connect("ws://lobby.test", LARGEST_FRAME, late, |_, _| {
            thread::sleep(Duration::from_millis(40));
            Ok(vec![place])
        });
        assert_eq!(kind_of(opened), ErrorKind::TimedOut);
        assert!(nobody_came(&listener));
    }

    #[test]
    fn nothing_is_written_once_the_owner_gave_up() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (attempt, held) = attempt();
        let mut stream = ServiceStream {
            stream: connect_to_one(&[listener.local_addr().unwrap()], &attempt).unwrap(),
            opening: Some(attempt.clone()),
        };
        drop(held);
        let refused = stream.write(b"GET /").unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::ConnectionAborted);
        assert_eq!(
            connect_to_one(&[listener.local_addr().unwrap()], &attempt)
                .unwrap_err()
                .kind(),
            ErrorKind::ConnectionAborted
        );
        drop(stream);
        let mut received = Vec::new();
        listener.accept().unwrap().0.read_to_end(&mut received).unwrap();
        assert!(received.is_empty());
    }

    /// A service that accepts and then says nothing, over TLS: the request would follow its answer.
    #[test]
    fn letting_go_while_the_service_is_silent_ends_the_attempt_soon() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("wss://{}", listener.local_addr().unwrap());
        let connection = WebSocketConnection::open(address, LARGEST_FRAME);
        let (mut stream, _) = listener.accept().unwrap();
        let mut first = [0; 1];
        stream.read_exact(&mut first).unwrap();
        drop(connection);
        let started = Instant::now();
        let mut rest = Vec::new();
        let _ = stream.read_to_end(&mut rest);
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    #[test]
    fn only_the_time_of_a_certificate_blames_the_clock() {
        let refused = |reason| {
            let error = io::Error::new(ErrorKind::InvalidData, rustls::Error::InvalidCertificate(reason));
            end_of(&SocketError::Io(error))
        };
        assert_eq!(refused(CertificateError::NotValidYet), WebSocketEvent::WrongClock);
        assert_eq!(refused(CertificateError::Expired), WebSocketEvent::WrongClock);
        assert_eq!(refused(CertificateError::UnknownIssuer), WebSocketEvent::Failed);
    }
}
