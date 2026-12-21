//! [`MatchActionError`]: why the flow refused what the game asked of it.

use crate::match_flow::match_phase::MatchPhase;

/// Why an action of the local player was refused. A refused action changes nothing and sends
/// nothing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MatchActionError {
    /// The flow is over.
    Ended,
    /// The phase the flow is in does not take this action.
    WrongPhase(MatchPhase),
    /// Only seat 0 does this.
    NotTheOwner,
    /// A queue match has no stage select: the stage is drawn from the seed.
    NoStageInQuickMatch,
    /// This peer did it already in this phase.
    AlreadyDone,
    /// Seat 0 agreed before both picks, and the stage in a room, were known.
    NotReadyToAgree,
    /// The description's picks, stage or rules are not those chosen.
    DescriptionDisagrees,
    /// An input delay or prediction window no session takes.
    SettingsOutOfRange,
    /// The description's match sequence is not greater than the last agreed.
    StaleMatchSequence,
    /// The loaded digests do not list each component exactly once.
    MalformedDigests,
    /// The message would be longer than [`MAXIMUM_MESSAGE_LENGTH`](crate::MAXIMUM_MESSAGE_LENGTH).
    TooLarge,
    /// The desk is full; try again once the host has emptied it.
    DeskFull,
}
