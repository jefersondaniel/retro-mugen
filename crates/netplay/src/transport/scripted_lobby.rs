//! [`ScriptedLobby`]: the service's part, played in memory by a
//! [`ScriptedTransport`](super::ScriptedTransport): one room at a time, and a queue of one.

use mugen_random::Random;
use netplay_protocol::{LobbyReply, MatchKey, Refusal, RoomCode, Seat};

use crate::transport::transport_event::TransportEvent;

/// One of the two desks a scripted transport joins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    First,
    Second,
}

impl Side {
    pub(crate) fn index(self) -> usize {
        match self {
            Side::First => 0,
            Side::Second => 1,
        }
    }

    pub(crate) fn other(self) -> Side {
        match self {
            Side::First => Side::Second,
            Side::Second => Side::First,
        }
    }
}

/// What the lobby answers, for the transport to deliver now and in this order.
pub(crate) struct LobbyAnswer {
    pub(crate) to: Side,
    pub(crate) event: TransportEvent,
}

/// The seat of whoever made the room or waited longer.
const FIRST_SEAT: u8 = 0;
const SECOND_SEAT: u8 = 1;

struct ScriptedRoom {
    code: RoomCode,
    key: MatchKey,
    creator: Side,
    joined: bool,
}

struct Waiting {
    side: Side,
    key: MatchKey,
}

pub(crate) struct ScriptedLobby {
    room: Option<ScriptedRoom>,
    queued: Option<Waiting>,
}

impl ScriptedLobby {
    pub(crate) fn new() -> Self {
        Self {
            room: None,
            queued: None,
        }
    }

    /// Makes a room for `side`, which is seated in it at once, as the service's
    /// `/v1/rooms/new` does.
    pub(crate) fn create_room(&mut self, side: Side, key: MatchKey, random: &mut Random) -> Vec<LobbyAnswer> {
        let code = new_code(random);
        self.room = Some(ScriptedRoom {
            code,
            key,
            creator: side,
            joined: false,
        });
        vec![seated(side, code, FIRST_SEAT, false)]
    }

    /// Seats `side` in the room of `code`, and connects the two peers.
    pub(crate) fn join_room(&mut self, side: Side, code: RoomCode, key: &MatchKey) -> Vec<LobbyAnswer> {
        let refused = |refusal| {
            vec![LobbyAnswer {
                to: side,
                event: TransportEvent::Lobby(LobbyReply::Refused(refusal)),
            }]
        };
        let Some(room) = self
            .room
            .as_mut()
            .filter(|room| room.code == code && room.creator != side)
        else {
            return refused(Refusal::RoomNotFound);
        };
        if room.joined {
            return refused(Refusal::RoomFull);
        }
        if let Some(refusal) = room.key.refusal_to_join(key) {
            return refused(refusal);
        }
        room.joined = true;
        let mut answers = vec![seated(side, code, SECOND_SEAT, false)];
        answers.extend(connected(room.creator, side));
        answers
    }

    /// Queues `side`, or seats it with whoever waits with the same key: the one who waited
    /// longer is seat 0.
    pub(crate) fn join_queue(&mut self, side: Side, key: MatchKey, random: &mut Random) -> Vec<LobbyAnswer> {
        match self.queued.take() {
            Some(waiting) if waiting.side != side && waiting.key == key => {
                let code = new_code(random);
                let mut answers = vec![
                    seated(waiting.side, code, FIRST_SEAT, true),
                    seated(side, code, SECOND_SEAT, true),
                ];
                answers.extend(connected(waiting.side, side));
                answers
            }
            _ => {
                self.queued = Some(Waiting { side, key });
                vec![LobbyAnswer {
                    to: side,
                    event: TransportEvent::Lobby(LobbyReply::Queued),
                }]
            }
        }
    }

    /// Forgets every room and queue.
    pub(crate) fn leave(&mut self) {
        self.room = None;
        self.queued = None;
    }
}

fn new_code(random: &mut Random) -> RoomCode {
    let number = random.new_int(0, RoomCode::COUNT as i32 - 1);
    RoomCode::from_number(number as u32).expect("drawn below RoomCode::COUNT")
}

fn seated(to: Side, code: RoomCode, seat: u8, quick_match: bool) -> LobbyAnswer {
    LobbyAnswer {
        to,
        event: TransportEvent::Lobby(LobbyReply::Seated(Seat {
            code,
            seat,
            token: format!("scripted-seat-{seat}"),
            ice_servers: Vec::new(),
            quick_match,
        })),
    }
}

fn connected(first: Side, second: Side) -> [LobbyAnswer; 2] {
    [
        LobbyAnswer {
            to: first,
            event: TransportEvent::PeerConnected,
        },
        LobbyAnswer {
            to: second,
            event: TransportEvent::PeerConnected,
        },
    ]
}
