//! [`StateDefinition`]: a `[Statedef]`, and what entering it does.

use mugen_expressions::{ExpressionId, MoveType, StateProgram, StateType};

use crate::Physics;

/// A state: where its controllers are, and what entering it changes. A parameter that isn't
/// written changes nothing, except those whose default is a value: `type`, `movetype` and
/// `physics` have to be written `U` to stay as they were.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StateDefinition {
    pub number: i32,
    pub program: StateProgram,
    /// `None` keeps it.
    pub state_type: Option<StateType>,
    /// `None` keeps it.
    pub move_type: Option<MoveType>,
    /// `None` keeps it.
    pub physics: Option<Physics>,
    /// `anim`: the number of the character's action entering it plays, an expression as a state
    /// change's is ([`StateChange::animation`](crate::StateChange::animation)).
    pub animation: Option<ExpressionId>,
    pub velocity_x: Option<ExpressionId>,
    pub velocity_y: Option<ExpressionId>,
    pub control: Option<ExpressionId>,
    pub power_add: Option<ExpressionId>,
    pub juggle: Option<ExpressionId>,
    pub face_opponent: Option<ExpressionId>,
    pub hit_definition_persist: Option<ExpressionId>,
    pub move_hit_persist: Option<ExpressionId>,
    pub hit_count_persist: Option<ExpressionId>,
    pub sprite_priority: Option<ExpressionId>,
    /// Whether a player in it can make a hit: one of its controllers can
    /// ([`ControllerKind::can_hit`](crate::ControllerKind::can_hit)), or it may keep the
    /// attack of the state before with `hitdefpersist`, whatever that is written as. It is
    /// read from what its code holds, not from what fires: a state that can't, never does.
    pub can_hit: bool,
    /// Whether a player in it is on its way to a hit: it can hit, or a change of state its
    /// code makes (`ChangeState`, `SelfState`, a `HitOverride`'s `stateno`) leads, however many
    /// changes on, to a state that can. A change whose state isn't a number known before the
    /// fight, or names a state the character hasn't, counts as one that leads to a hit.
    pub leads_to_a_hit: bool,
    /// Whether a player in it may send out what is on its way to a hit, its own body or not: a
    /// helper it makes (`Helper`) starts in, or runs on every tick, a state that leads to a hit
    /// or sends out what does, or a change of state its code makes leads to a state that sends.
    /// A helper that starts where the fight works out counts as one that does.
    pub sends_what_leads_to_a_hit: bool,
    /// How many cells its controllers count their waits in, from the first such cell of the
    /// character. Entering the state clears them.
    pub persistence_cell_count: u16,
}
