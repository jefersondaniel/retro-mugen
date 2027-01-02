//! [`LobbyWatch`]: what a lobby socket's events and the clock mean for the game, without the
//! socket.

use netplay::TransportFailure;
use netplay_protocol::{LobbyReply, Refusal, Seat, LARGEST_LOBBY_REPLY_BYTES};

use crate::web_socket::{WebSocketEvent, WEB_SOCKET_CONNECT_TIMEOUT};

/// How long an open socket may stay silent before its first reply: the service answers a room
/// request, or puts a player in a queue, at once.
pub const LOBBY_REPLY_TIMEOUT_MILLISECONDS: u64 = 10_000;

/// What a lobby socket is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LobbyPurpose {
    /// Make or join a room: one reply, then the socket closes.
    Room,
    /// Wait in a queue: `Queued`, later `Seated`. The service decides when the queue widens from
    /// the player's continent to everyone; the socket stays the same.
    Queue,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LobbyPhase {
    Connecting {
        since: u64,
    },
    Open {
        since: u64,
    },
    Queued,
    /// Seated, refused or failed: nothing more is expected of the socket.
    Finished,
}

/// What the transport does after an event or a frame.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum LobbyStep {
    Wait,
    /// The player is in the queue; told to the game once.
    Queued,
    Seated(Seat),
    Refused(Refusal),
    Failed(TransportFailure),
}

/// One lobby request, from opening its socket to its last reply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LobbyWatch {
    purpose: LobbyPurpose,
    phase: LobbyPhase,
    queued_told: bool,
}

const CONNECT_TIMEOUT_MILLISECONDS: u64 = WEB_SOCKET_CONNECT_TIMEOUT.as_millis() as u64;

impl LobbyWatch {
    /// A socket for `purpose`, starting to open at `now`.
    pub(crate) fn new(purpose: LobbyPurpose, now: u64) -> Self {
        Self {
            purpose,
            phase: LobbyPhase::Connecting { since: now },
            queued_told: false,
        }
    }

    pub(crate) fn socket_event(&mut self, event: WebSocketEvent, now: u64) -> LobbyStep {
        match (self.phase, event) {
            (LobbyPhase::Finished, _) => LobbyStep::Wait,
            (LobbyPhase::Connecting { .. }, WebSocketEvent::Opened) => {
                self.phase = LobbyPhase::Open { since: now };
                LobbyStep::Wait
            }
            (_, WebSocketEvent::Opened) => LobbyStep::Wait,
            // Longer than any reply: dropped where it came in, and the request has failed.
            (_, WebSocketEvent::TooLong(length)) => {
                log::warn!(
                    "online play: a lobby frame of {length} bytes was dropped, longer than any reply ({LARGEST_LOBBY_REPLY_BYTES})"
                );
                self.finish(TransportFailure::ServiceClosed)
            }
            (_, WebSocketEvent::WrongClock) => self.finish(TransportFailure::WrongClock),
            (_, WebSocketEvent::Text(text)) => match serde_json::from_str::<LobbyReply>(&text) {
                Ok(reply) => self.reply(reply),
                // Not a reply of this protocol: the service's next frame, or its close, decides.
                Err(_) => LobbyStep::Wait,
            },
            (LobbyPhase::Connecting { .. }, WebSocketEvent::Closed | WebSocketEvent::Failed) => {
                self.finish(TransportFailure::ServiceUnreachable)
            }
            (_, WebSocketEvent::Closed | WebSocketEvent::Failed) => self.finish(TransportFailure::ServiceClosed),
        }
    }

    /// The deadlines: opening, and the first reply. A queued player waits as long as it likes.
    pub(crate) fn tick(&mut self, now: u64) -> LobbyStep {
        match self.phase {
            LobbyPhase::Connecting { since } if now.saturating_sub(since) >= CONNECT_TIMEOUT_MILLISECONDS => {
                self.finish(TransportFailure::ServiceUnreachable)
            }
            LobbyPhase::Open { since } if now.saturating_sub(since) >= LOBBY_REPLY_TIMEOUT_MILLISECONDS => {
                self.finish(TransportFailure::ServiceUnreachable)
            }
            _ => LobbyStep::Wait,
        }
    }

    fn reply(&mut self, reply: LobbyReply) -> LobbyStep {
        match reply {
            LobbyReply::Queued if self.purpose == LobbyPurpose::Queue => {
                self.phase = LobbyPhase::Queued;
                if std::mem::replace(&mut self.queued_told, true) {
                    LobbyStep::Wait
                } else {
                    LobbyStep::Queued
                }
            }
            // A room is never a queue: the frame is not for this socket.
            LobbyReply::Queued => LobbyStep::Wait,
            LobbyReply::Seated(seat) => {
                self.phase = LobbyPhase::Finished;
                LobbyStep::Seated(seat)
            }
            LobbyReply::Refused(refusal) => {
                self.phase = LobbyPhase::Finished;
                LobbyStep::Refused(refusal)
            }
        }
    }

    fn finish(&mut self, failure: TransportFailure) -> LobbyStep {
        self.phase = LobbyPhase::Finished;
        LobbyStep::Failed(failure)
    }
}

#[cfg(test)]
mod tests {
    use netplay_protocol::{IceServer, RoomCode};

    use super::*;

    const START: u64 = 1_000;

    fn text(reply: &LobbyReply) -> WebSocketEvent {
        WebSocketEvent::Text(serde_json::to_string(reply).unwrap())
    }

    fn seat() -> Seat {
        Seat {
            code: RoomCode::from_number(42).unwrap(),
            seat: 0,
            token: "00ff".into(),
            ice_servers: vec![IceServer::Open("stun:stun.cloudflare.com:3478".into())],
            quick_match: true,
        }
    }

    #[test]
    fn a_room_reply_is_delivered_once() {
        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        assert_eq!(watch.socket_event(WebSocketEvent::Opened, START + 1), LobbyStep::Wait);
        assert_eq!(
            watch.socket_event(text(&LobbyReply::Seated(seat())), START + 2),
            LobbyStep::Seated(seat())
        );
        assert_eq!(watch.socket_event(WebSocketEvent::Closed, START + 3), LobbyStep::Wait);
        assert_eq!(watch.tick(START + 1_000_000), LobbyStep::Wait);

        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        let refused = LobbyReply::Refused(Refusal::RoomFull);
        assert_eq!(
            watch.socket_event(text(&refused), START),
            LobbyStep::Refused(Refusal::RoomFull)
        );
    }

    #[test]
    fn a_socket_that_never_opens_is_unreachable() {
        for event in [WebSocketEvent::Failed, WebSocketEvent::Closed] {
            let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
            assert_eq!(
                watch.socket_event(event, START),
                LobbyStep::Failed(TransportFailure::ServiceUnreachable)
            );
        }
        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        assert_eq!(watch.tick(START + CONNECT_TIMEOUT_MILLISECONDS - 1), LobbyStep::Wait);
        assert_eq!(
            watch.tick(START + CONNECT_TIMEOUT_MILLISECONDS),
            LobbyStep::Failed(TransportFailure::ServiceUnreachable)
        );
    }

    #[test]
    fn a_socket_that_closes_without_a_reply_was_closed_by_the_service() {
        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        watch.socket_event(WebSocketEvent::Opened, START);
        assert_eq!(
            watch.socket_event(WebSocketEvent::Text("not a reply".into()), START),
            LobbyStep::Wait
        );
        assert_eq!(
            watch.socket_event(WebSocketEvent::Closed, START),
            LobbyStep::Failed(TransportFailure::ServiceClosed)
        );

        let mut watch = LobbyWatch::new(LobbyPurpose::Queue, START);
        watch.socket_event(WebSocketEvent::Opened, START);
        watch.socket_event(text(&LobbyReply::Queued), START);
        assert_eq!(
            watch.socket_event(WebSocketEvent::Failed, START),
            LobbyStep::Failed(TransportFailure::ServiceClosed)
        );
    }

    #[test]
    fn a_frame_longer_than_any_reply_fails_the_request() {
        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        watch.socket_event(WebSocketEvent::Opened, START);
        assert_eq!(
            watch.socket_event(WebSocketEvent::TooLong(LARGEST_LOBBY_REPLY_BYTES + 1), START),
            LobbyStep::Failed(TransportFailure::ServiceClosed)
        );
        assert_eq!(
            watch.socket_event(text(&LobbyReply::Seated(seat())), START),
            LobbyStep::Wait
        );
    }

    #[test]
    fn a_silent_open_socket_is_unreachable() {
        let mut watch = LobbyWatch::new(LobbyPurpose::Room, START);
        watch.socket_event(WebSocketEvent::Opened, START);
        assert_eq!(
            watch.tick(START + LOBBY_REPLY_TIMEOUT_MILLISECONDS - 1),
            LobbyStep::Wait
        );
        assert_eq!(
            watch.tick(START + LOBBY_REPLY_TIMEOUT_MILLISECONDS),
            LobbyStep::Failed(TransportFailure::ServiceUnreachable)
        );
    }

    #[test]
    fn a_queued_player_waits_on_one_socket_until_seated() {
        /// Long past any deadline the watch keeps.
        const AN_HOUR: u64 = 60 * 60 * 1_000;
        let mut watch = LobbyWatch::new(LobbyPurpose::Queue, START);
        watch.socket_event(WebSocketEvent::Opened, START);
        assert_eq!(watch.socket_event(text(&LobbyReply::Queued), START), LobbyStep::Queued);
        assert_eq!(watch.tick(START + AN_HOUR), LobbyStep::Wait);
        // Told to the game once.
        assert_eq!(
            watch.socket_event(text(&LobbyReply::Queued), START + AN_HOUR),
            LobbyStep::Wait
        );
        assert_eq!(
            watch.socket_event(text(&LobbyReply::Seated(seat())), START + AN_HOUR),
            LobbyStep::Seated(seat())
        );
        assert_eq!(
            watch.socket_event(WebSocketEvent::Closed, START + AN_HOUR),
            LobbyStep::Wait
        );
    }
}
