//! The letters a state file writes for a state's type, move type and physics.

use mugen_expressions::{MoveType, StateType};

use crate::Physics;

/// The letter that leaves a value as it was.
const UNCHANGED: u8 = b'u';

/// The first letter of a value, in lower case.
fn first_letter(written: &str) -> Option<u8> {
    written.trim().bytes().next().map(|letter| letter.to_ascii_lowercase())
}

/// A state type's letter, `None` when it isn't one.
pub(crate) fn state_type_of(written: &str) -> Option<StateType> {
    Some(match first_letter(written)? {
        b's' => StateType::Standing,
        b'c' => StateType::Crouching,
        b'a' => StateType::Air,
        b'l' => StateType::LyingDown,
        _ => return None,
    })
}

/// A move type's letter, `None` when it isn't one.
pub(crate) fn move_type_of(written: &str) -> Option<MoveType> {
    Some(match first_letter(written)? {
        b'i' => MoveType::Idle,
        b'a' => MoveType::Attack,
        b'h' => MoveType::BeingHit,
        _ => return None,
    })
}

/// Physics' letter, `None` when it isn't one.
pub(crate) fn physics_of(written: &str) -> Option<Physics> {
    Some(match first_letter(written)? {
        b's' => Physics::Standing,
        b'c' => Physics::Crouching,
        b'a' => Physics::Air,
        b'n' => Physics::None,
        _ => return None,
    })
}

/// Whether a value is the letter that leaves it as it was.
pub(crate) fn is_unchanged(written: &str) -> bool {
    first_letter(written) == Some(UNCHANGED)
}
