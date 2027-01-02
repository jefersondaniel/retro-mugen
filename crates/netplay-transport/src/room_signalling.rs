//! [`RoomSignalling`]: what the room's signal socket says and means: who the other player is, which
//! of the two games offers the connection, and the signals of the link between them.
//!
//! The room speaks JSON text frames, [`RoomEvent`] one way and [`RoomRequest`] the other. It names a
//! seat's socket with an id of its own, and passes `data` on without reading it: here the text of an
//! `engine_net` signal. The game that was there first offers: it hears of the other as a new peer.
//! The other game hears the offer itself.

use engine_net::Side;
use serde::{Deserialize, Serialize};

/// What the room says to a seat.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub(crate) enum RoomEvent {
    /// This seat's own id.
    IdAssigned(String),
    /// The other seat's socket opened after this one's.
    NewPeer(String),
    /// The other seat's socket closed.
    PeerLeft(String),
    Signal {
        sender: String,
        data: String,
    },
}

/// What a seat says to the room.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub(crate) enum RoomRequest {
    Signal {
        receiver: String,
        data: String,
    },
    /// Nothing: keeps a socket open that says nothing else.
    KeepAlive,
}

/// What the transport does after an event of the room.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum RoomStep {
    Wait,
    /// The other player is there: this game makes a link as this side, and gives it the signal that
    /// announced the player, if one did.
    Meet {
        side: Side,
        signal: Option<String>,
    },
    /// For the link that was made.
    Signal(String),
    /// The other player's signal socket closed, perhaps before the two games met.
    PeerGone,
}

/// The one peer of a seat, from the first the room names. Nothing of another reaches the link.
#[derive(Default)]
pub(crate) struct RoomSignalling {
    peer: Option<String>,
}

impl RoomSignalling {
    pub(crate) fn event(&mut self, event: RoomEvent) -> RoomStep {
        match event {
            RoomEvent::NewPeer(peer) if self.peer.is_none() => {
                self.peer = Some(peer);
                RoomStep::Meet {
                    side: Side::Offer,
                    signal: None,
                }
            }
            RoomEvent::Signal { sender, data } if self.peer.is_none() => {
                self.peer = Some(sender);
                RoomStep::Meet {
                    side: Side::Answer,
                    signal: Some(data),
                }
            }
            RoomEvent::Signal { sender, data } if self.peer.as_ref() == Some(&sender) => RoomStep::Signal(data),
            // A room has two seats, and no game opens its socket twice: whoever goes before anyone was
            // met is the one who was expected.
            RoomEvent::PeerLeft(peer) if self.peer.as_ref().is_none_or(|known| *known == peer) => RoomStep::PeerGone,
            _ => RoomStep::Wait,
        }
    }

    /// The link's signal `data` for the peer that was met.
    pub(crate) fn request(&self, data: String) -> Option<RoomRequest> {
        let receiver = self.peer.clone()?;
        Some(RoomRequest::Signal { receiver, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> RoomEvent {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reads_and_writes_the_rooms_frames() {
        assert_eq!(read(r#"{"IdAssigned":"a"}"#), RoomEvent::IdAssigned("a".into()));
        assert_eq!(read(r#"{"NewPeer":"b"}"#), RoomEvent::NewPeer("b".into()));
        assert_eq!(read(r#"{"PeerLeft":"b"}"#), RoomEvent::PeerLeft("b".into()));
        assert_eq!(
            read(r#"{"Signal":{"sender":"b","data":"{\"v\":1}"}}"#),
            RoomEvent::Signal {
                sender: "b".into(),
                data: r#"{"v":1}"#.into()
            }
        );
        let signal = RoomRequest::Signal {
            receiver: "b".into(),
            data: "text".into(),
        };
        assert_eq!(
            serde_json::to_string(&signal).unwrap(),
            r#"{"Signal":{"receiver":"b","data":"text"}}"#
        );
        assert_eq!(
            serde_json::to_string(&RoomRequest::KeepAlive).unwrap(),
            r#""KeepAlive""#
        );
    }

    #[test]
    fn the_first_seat_offers_once() {
        let mut room = RoomSignalling::default();
        assert_eq!(room.event(RoomEvent::IdAssigned("a".into())), RoomStep::Wait);
        assert_eq!(room.request("early".into()), None);
        let meet = RoomStep::Meet {
            side: Side::Offer,
            signal: None,
        };
        assert_eq!(room.event(RoomEvent::NewPeer("b".into())), meet);
        assert_eq!(room.event(RoomEvent::NewPeer("b".into())), RoomStep::Wait);
        assert_eq!(room.event(RoomEvent::NewPeer("c".into())), RoomStep::Wait);
        let answer = RoomEvent::Signal {
            sender: "b".into(),
            data: "answer".into(),
        };
        assert_eq!(room.event(answer), RoomStep::Signal("answer".into()));
        assert_eq!(
            room.request("route".into()),
            Some(RoomRequest::Signal {
                receiver: "b".into(),
                data: "route".into()
            })
        );
    }

    #[test]
    fn the_second_seat_answers_the_first_signal_and_hears_only_its_peer() {
        let mut room = RoomSignalling::default();
        let signal = |sender: &str, data: &str| RoomEvent::Signal {
            sender: sender.into(),
            data: data.into(),
        };
        // Whatever comes first: the link puts an early route in its place.
        let meet = RoomStep::Meet {
            side: Side::Answer,
            signal: Some("route".into()),
        };
        assert_eq!(room.event(signal("a", "route")), meet);
        assert_eq!(room.event(signal("a", "offer")), RoomStep::Signal("offer".into()));
        assert_eq!(room.event(signal("c", "offer")), RoomStep::Wait);
        assert_eq!(room.event(RoomEvent::PeerLeft("c".into())), RoomStep::Wait);
        assert_eq!(room.event(RoomEvent::PeerLeft("a".into())), RoomStep::PeerGone);
    }

    #[test]
    fn a_player_who_goes_before_the_games_meet_is_gone() {
        let mut room = RoomSignalling::default();
        assert_eq!(room.event(RoomEvent::PeerLeft("a".into())), RoomStep::PeerGone);
    }
}
