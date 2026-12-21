//! [`MatchMessage`]: every step of the match flow, as it travels on the reliable lane.

use netplay_protocol::MatchKey;
use serde::{Deserialize, Serialize};

use crate::match_flow::after_choice::AfterChoice;
use crate::match_flow::loaded_digests::LoadedDigests;
use crate::match_flow::match_description::{MatchDescription, Pick};
use crate::match_flow::match_event::ProtocolError;
use crate::match_flow::match_result::MatchResult;
use crate::match_flow::match_rules::MatchRules;
use crate::match_flow::refusal_reason::RefusalReason;

/// The longest name a peer shows, in bytes. A longer one is cut on receipt, on a character
/// boundary.
pub const MAXIMUM_NAME_LENGTH: usize = 32;

/// The longest message, in bytes. The largest, a description with the longest rules, takes a
/// little over a kilobyte; a peer's message longer than this ends the flow unread.
pub const MAXIMUM_MESSAGE_LENGTH: usize = 4096;

/// `Hello` is the first variant, and its key its first field, in every version, so that a peer of
/// another version is told its key differs rather than that it speaks nonsense.
const HELLO_VARIANT: u32 = 0;

/// Whether a person or a program plays at that peer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum PeerKind {
    Person,
    Bot,
}

/// One step of the flow. The steps, in their order: greeting, rules, picking, the agreed
/// description, loading, start, the fight, the result, what comes after.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MatchMessage {
    /// Both ways, first. Keep it the first variant, with the key first.
    Hello {
        key: MatchKey,
        kind: PeerKind,
        name: String,
    },
    /// Seat 0 only.
    Rules(MatchRules),
    /// This peer's cursor moved on the select screen.
    Cursor {
        cell: u32,
    },
    Pick(Pick),
    /// Seat 0 only, and only in a room.
    StageCursor {
        index: u32,
    },
    /// Seat 0 only, and only in a room.
    StagePick {
        index: u32,
    },
    /// Seat 0 only.
    Agreed(MatchDescription),
    Loaded(LoadedDigests),
    /// Seat 0 only, once both loaded the same.
    Start,
    Leave,
    Result(MatchResult),
    After(AfterChoice),
    /// Why this peer ends the flow; it leaves after.
    Refused(RefusalReason),
}

/// Which step a message is, for reporting one that does not belong.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MessageKind {
    Hello,
    Rules,
    Cursor,
    Pick,
    StageCursor,
    StagePick,
    Agreed,
    Loaded,
    Start,
    Leave,
    Result,
    After,
    Refused,
}

impl MessageKind {
    /// Whether only seat 0 may send it.
    pub fn is_owner_only(self) -> bool {
        matches!(
            self,
            MessageKind::Rules
                | MessageKind::StageCursor
                | MessageKind::StagePick
                | MessageKind::Agreed
                | MessageKind::Start
        )
    }

    /// Whether it is of the stage select, which a queue match has none of.
    pub fn is_of_stage_select(self) -> bool {
        matches!(self, MessageKind::StageCursor | MessageKind::StagePick)
    }
}

/// The start of a `Hello` of any version.
#[derive(Deserialize)]
struct HelloPrefix {
    variant: u32,
    key: MatchKey,
}

impl MatchMessage {
    pub fn kind(&self) -> MessageKind {
        match self {
            MatchMessage::Hello { .. } => MessageKind::Hello,
            MatchMessage::Rules(_) => MessageKind::Rules,
            MatchMessage::Cursor { .. } => MessageKind::Cursor,
            MatchMessage::Pick(_) => MessageKind::Pick,
            MatchMessage::StageCursor { .. } => MessageKind::StageCursor,
            MatchMessage::StagePick { .. } => MessageKind::StagePick,
            MatchMessage::Agreed(_) => MessageKind::Agreed,
            MatchMessage::Loaded(_) => MessageKind::Loaded,
            MatchMessage::Start => MessageKind::Start,
            MatchMessage::Leave => MessageKind::Leave,
            MatchMessage::Result(_) => MessageKind::Result,
            MatchMessage::After(_) => MessageKind::After,
            MatchMessage::Refused(_) => MessageKind::Refused,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        postcard::to_allocvec(self).expect("a match message is made of types postcard always encodes")
    }

    /// The message `bytes` hold, checked against every bound: at most
    /// [`MAXIMUM_MESSAGE_LENGTH`] bytes, nothing after the message, rules within their bound, a
    /// description a session takes, each loaded component exactly once. A name longer than
    /// [`MAXIMUM_NAME_LENGTH`] is cut.
    pub fn decode(bytes: &[u8]) -> Result<MatchMessage, ProtocolError> {
        if bytes.len() > MAXIMUM_MESSAGE_LENGTH {
            return Err(ProtocolError::TooLarge);
        }
        let (message, rest) = postcard::take_from_bytes::<MatchMessage>(bytes).map_err(|_| ProtocolError::Malformed)?;
        if !rest.is_empty() {
            return Err(ProtocolError::Malformed);
        }
        match message {
            MatchMessage::Hello { key, kind, name } => Ok(MatchMessage::Hello {
                key,
                kind,
                name: cut_name(name),
            }),
            MatchMessage::Rules(ref rules) if !rules.is_within_bound() => Err(ProtocolError::TooLarge),
            MatchMessage::Agreed(ref description) if !description.has_valid_settings() => {
                Err(ProtocolError::SettingsOutOfRange)
            }
            MatchMessage::Loaded(ref digests) if !digests.is_well_formed() => Err(ProtocolError::Malformed),
            message => Ok(message),
        }
    }

    /// The key of a `Hello` from a peer of any version, when the whole message could not be read.
    pub(crate) fn hello_key_of_any_version(bytes: &[u8]) -> Option<MatchKey> {
        let (prefix, _) = postcard::take_from_bytes::<HelloPrefix>(bytes).ok()?;
        (prefix.variant == HELLO_VARIANT).then_some(prefix.key)
    }
}

/// `name`, cut to [`MAXIMUM_NAME_LENGTH`] bytes on a character boundary.
pub(crate) fn cut_name(mut name: String) -> String {
    if name.len() > MAXIMUM_NAME_LENGTH {
        let end = (0..=MAXIMUM_NAME_LENGTH)
            .rev()
            .find(|index| name.is_char_boundary(*index))
            .unwrap_or(0);
        name.truncate(end);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_cut_on_a_character_boundary() {
        let name = "é".repeat(MAXIMUM_NAME_LENGTH);
        let cut = cut_name(name);
        assert!(cut.len() <= MAXIMUM_NAME_LENGTH);
        assert_eq!(cut, "é".repeat(MAXIMUM_NAME_LENGTH / "é".len()));
    }

    #[test]
    fn trailing_bytes_are_malformed() {
        let mut bytes = MatchMessage::Start.encode();
        bytes.push(0);
        assert_eq!(MatchMessage::decode(&bytes), Err(ProtocolError::Malformed));
    }
}
