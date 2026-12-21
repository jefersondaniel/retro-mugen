//! What a rehearsal measured of a character's landings, after its plain jumps and its air moves:
//! how long its player can't guard crouching, or act, once it touches down. No part of the
//! digest. A computer player prices a take-off's landing from it
//! ([`crate::MoveCatalog::landing`]).

/// How many plain jumps are measured: up, forward, back.
pub const JUMP_DIRECTIONS: usize = 3;
/// What a landing takes when nothing was measured: the stock landing's four updates, a prior.
pub const LANDING_TICKS_PRIOR: i32 = 4;
/// How long a landing is watched for control: past this, none was seen.
pub const MOST_LANDING_TICKS: i32 = 30;

/// Where a landing's numbers come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LandingSource {
    /// Landed, and control was seen within [`MOST_LANDING_TICKS`].
    Measured,
    /// No jump was measured: the landing ticks are [`LANDING_TICKS_PRIOR`], assumed.
    #[default]
    Prior,
    /// Landed, and no control was seen within [`MOST_LANDING_TICKS`]: that many, the least.
    NoControlSeen,
    /// Left the ground and never came down within the jump's ticks.
    LeftOut,
}

/// One plain jump's landing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JumpLanding {
    pub source: LandingSource,
    /// Updates from the first button until the player is seen in the air, and in the air.
    pub take_off_ticks: i32,
    pub air_ticks: i32,
    /// Updates from touchdown to the first update read with control.
    pub landing_ticks: i32,
    pub landing_state: i32,
    /// 0 standing, 1 crouching, 2 air, 3 lying.
    pub landing_state_type: u8,
    pub control_aloft: bool,
    /// The catalog's arc for the same jump, in the air this long: to compare.
    pub arc_air_ticks: i32,
}

/// An air move's landing, pressed on a jump up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AirMoveLanding {
    pub move_index: u16,
    pub came_out: bool,
    /// The update it came out on, and the one it touched down on, from the first air update.
    pub came_out_at: i32,
    pub touchdown: i32,
    /// The plain jump up's updates in the air.
    pub arc_air_ticks: i32,
    pub rides_the_arc: bool,
    pub source: LandingSource,
    pub landing_ticks: i32,
    pub landing_state: i32,
    pub control_aloft: bool,
}

/// All of it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LandingFacts {
    pub rehearsed: bool,
    /// Up, forward, back.
    pub jumps: [JumpLanding; JUMP_DIRECTIONS],
    pub air_moves: Vec<AirMoveLanding>,
    /// Player-ticks of the landing rehearsal, each player and helper of its fight counted once a
    /// tick; and the rehearsal's own runs.
    pub player_ticks: u32,
    pub runs: u32,
}

impl LandingFacts {
    /// How many of the plain jumps, and of the air moves riding the jump's arc, have a landing
    /// measured (control seen, or none within the probe) rather than the stock numbers: what a
    /// fight prices a landing by. (jumps measured, air moves, air moves riding the arc measured.)
    pub fn measured_counts(&self) -> (u32, u32, u32) {
        let measured = |source: LandingSource| matches!(source, LandingSource::Measured | LandingSource::NoControlSeen);
        let jumps = self.jumps.iter().filter(|jump| measured(jump.source)).count() as u32;
        let riding = self
            .air_moves
            .iter()
            .filter(|landing| landing.rides_the_arc && measured(landing.source))
            .count() as u32;
        (jumps, self.air_moves.len() as u32, riding)
    }

    /// What tells these facts from any other's: every field, folded.
    pub fn checksum(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.rehearsed.hash(&mut hasher);
        self.jumps.hash(&mut hasher);
        self.air_moves.hash(&mut hasher);
        self.player_ticks.hash(&mut hasher);
        self.runs.hash(&mut hasher);
        hasher.finish()
    }
}
