//! What the Worker and the matchmaker ask a [`Room`](crate::Room), as JSON bodies. They never
//! leave Cloudflare.

use netplay_protocol::{MatchKey, Refusal};
use serde::{Deserialize, Serialize};

/// Any host: a Durable Object stub only reads the path and query.
pub const ROOM_ORIGIN: &str = "https://room";
pub const CREATE_PATH: &str = "/create";
pub const JOIN_PATH: &str = "/join";
pub const SIGNAL_PATH: &str = "/signal";
/// The query field that carries a seat's token to the signal socket.
pub const TOKEN_FIELD: &str = "token";

/// The number of seats in a room.
pub const SEATS: usize = 2;
/// The seat of whoever made the room, or waited longer in the queue.
pub const FIRST_SEAT: usize = 0;
/// The seat of whoever joined.
pub const SECOND_SEAT: usize = 1;

#[derive(Serialize, Deserialize)]
pub struct CreateRoom {
    pub match_key: MatchKey,
    /// The queue made it, so both seats are taken already.
    pub quick_match: bool,
}

#[derive(Serialize, Deserialize)]
pub enum CreateOutcome {
    Created {
        tokens: [String; SEATS],
        /// When the room ends, in seconds since the Unix epoch: both seats' relay credentials
        /// expire then. For a few minutes after a deploy, a room still running the version before
        /// answers without it, and its seats get no relay.
        #[serde(default)]
        expires_at_seconds: Option<u64>,
    },
    /// The code already names a room; try another.
    CodeInUse,
}

#[derive(Serialize, Deserialize)]
pub struct JoinRoom {
    pub match_key: MatchKey,
}

#[derive(Serialize, Deserialize)]
pub enum JoinOutcome {
    Joined {
        token: String,
        /// As in [`CreateOutcome::Created`].
        #[serde(default)]
        expires_at_seconds: Option<u64>,
    },
    Refused(Refusal),
}
