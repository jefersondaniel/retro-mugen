//! [`MoveProfile`] and [`AttackProfile`]: what is known of one move of a character before it is
//! ever tried in a fight.
//!
//! Everything is whole numbers in the units a fight runs in, so a catalog hashes the same on
//! every host. What couldn't be read from the character's files is marked unknown in
//! [`Known`], never filled with a guess that looks like a fact.

use mugen_commands::{HeldBefore, LeadIn};
use mugen_expressions::StateType;
use mugen_states::{DistanceMeasure, StateTypes};

/// What kind of thing a move is for, which is how moves are indexed and how what is learned
/// about one is shared with others like it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MoveRole {
    /// A quick attack on the ground.
    Poke,
    /// A slower attack on the ground.
    Heavy,
    /// An attack on the ground that has to be guarded crouching.
    Low,
    /// An attack on the ground that has to be guarded standing.
    Overhead,
    /// An attack made in the air.
    AirAttack,
    Throw,
    Projectile,
    /// A special attack on the ground that fires nothing.
    Special,
    /// A hyper attack.
    Super,
    /// Running or dashing forward.
    Dash,
    /// Hopping or dashing back.
    BackDash,
    /// Something that hits nothing by itself: a taunt, a pose, a charge, a counter.
    Utility,
}

impl MoveRole {
    /// How many roles there are.
    pub const COUNT: usize = 12;

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Whether moves of this role are attacks.
    pub const fn attacks(self) -> bool {
        !matches!(self, Self::Dash | Self::BackDash | Self::Utility)
    }
}

/// Where a move is made from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Stance {
    Standing,
    Crouching,
    Air,
}

impl Stance {
    pub const fn of(state_type: StateType) -> Self {
        match state_type {
            StateType::Crouching => Self::Crouching,
            StateType::Air => Self::Air,
            StateType::Standing | StateType::LyingDown => Self::Standing,
        }
    }

    pub const fn state_type(self) -> StateType {
        match self {
            Self::Standing => StateType::Standing,
            Self::Crouching => StateType::Crouching,
            Self::Air => StateType::Air,
        }
    }
}

/// How an attack reaches whoever it hits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AttackKind {
    Strike,
    Throw,
    /// Something fired, by a `Projectile` or by a helper that hits.
    Projectile,
}

/// An attack's level, as its `attr` says.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AttackLevel {
    Normal,
    Special,
    Hyper,
}

/// Where an attack's boxes reach, from its player's position, in game units, for a player
/// that faces right: forward is positive and up is negative.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Extent {
    pub back: i32,
    pub front: i32,
    pub top: i32,
    pub bottom: i32,
}

impl Extent {
    /// The extent around this one and `other`.
    pub fn around(self, other: Self) -> Self {
        Self {
            back: self.back.min(other.back),
            front: self.front.max(other.front),
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Which of an [`AttackProfile`]'s numbers were read from the character's files, or measured in
/// a rehearsal. The others hold a cautious stand-in until a fight shows what they are.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Known {
    pub startup: bool,
    pub reach: bool,
    pub duration: bool,
    pub damage: bool,
    /// How it has to be guarded. The files say it wherever they say what hits.
    pub guard: bool,
}

impl Known {
    /// How many of them are known.
    pub const fn count(self) -> u32 {
        self.startup as u32 + self.reach as u32 + self.duration as u32 + self.damage as u32 + self.guard as u32
    }

    pub const fn everything(self) -> bool {
        self.startup && self.reach && self.duration && self.damage && self.guard
    }

    /// Whether nothing is known of when it hits, where, for how long and how hard.
    pub const fn nothing(self) -> bool {
        !(self.startup || self.reach || self.duration || self.damage)
    }
}

/// Which of standing, crouching, in the air and lying down.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Postures {
    pub standing: bool,
    pub crouching: bool,
    pub air: bool,
    /// Lying on the floor, where few attacks reach.
    pub lying_down: bool,
}

impl Postures {
    pub const fn holds(self, state_type: StateType) -> bool {
        match state_type {
            StateType::Standing => self.standing,
            StateType::Crouching => self.crouching,
            StateType::Air => self.air,
            StateType::LyingDown => self.lying_down,
        }
    }
}

/// What a guard of an attack's first `HitDef` does to the two players, in ticks and game units:
/// the attacker's pause, the guarder's shake, the guarder's ticks from its shake's end until it is
/// free (control back, or out of the guard's hit state, whichever is first), and how far the
/// guard's slide pushes it away. No decision of a computer player reads it: the measuring
/// harness's scripted opponents time their answers to a guarded attack by it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GuardHold {
    /// The attack's state.
    pub state: i32,
    pub attacker_pause: i32,
    pub guarder_pause: i32,
    pub guarder_free: i32,
    pub push: i32,
}

/// What a hit of an attack's first `HitDef` does to whoever it hits on the ground, in ticks: the
/// attacker's pause, the shake of whoever it hits, and the ticks that one then stays in its hit
/// state (`ground.hittime`), after which it is free. A computer player reads how long its own
/// hit holds the opponent by it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitHold {
    /// The attack's state.
    pub state: i32,
    pub attacker_pause: i32,
    pub hit_pause: i32,
    pub hit_time: i32,
}

impl HitHold {
    /// Ticks from the hit until whoever it hit is free: its shake, then its hit time. A hit
    /// time no fight lasts, written to hold the one hit for good, stays one.
    pub const fn holds_for(&self) -> i32 {
        self.hit_pause.saturating_add(self.hit_time)
    }
}

/// What a state that attacks does, as far as its files say: for a player's own move, and for
/// telling what an opponent seen in that state can do.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AttackProfile {
    pub state: i32,
    pub kind: AttackKind,
    pub level: AttackLevel,
    /// Ticks from entering the state until it can first hit.
    pub startup: i32,
    /// Ticks it can hit for, from then.
    pub active: i32,
    /// Ticks from entering the state until it is over.
    pub duration: i32,
    /// Where it hits on the tick it first can. For something fired, where it starts.
    pub reach: Extent,
    /// The farthest forward it hits on any of its ticks, from where its player stood as it
    /// started: past `reach.front` for a move that goes on carrying its player, or what it
    /// sent out, after it first can hit. `reach.front` itself until a rehearsal measured it.
    pub farthest_front: i32,
    /// How far forward of where it started its player is when it is free again, in game
    /// units. 0 until a rehearsal measured it.
    pub ends_forward: i32,
    /// How far forward what it fires goes each tick, in sixteenths of a game unit.
    pub projectile_speed: i32,
    pub damage: i32,
    pub guard_damage: i32,
    /// The postures it can be guarded in. None for what can't be guarded.
    pub guarded_by: Postures,
    /// The postures of an opponent it can hit.
    pub hits: Postures,
    pub knocks_down: bool,
    pub known: Known,
    /// Its files leave the state, or give control back, on other ticks as the fight goes: on a
    /// hit, at a distance, while a variable says. How long it lasts is then no one number:
    /// `duration` is the soonest its files say, which its own player times what follows by,
    /// and whoever reads the move of someone else goes by what was watched of it before that.
    #[cfg_attr(feature = "serde", serde(default))]
    pub length_varies: bool,
}

impl AttackProfile {
    /// The tick, from entering the state, after which it no longer hits.
    pub const fn active_until(&self) -> i32 {
        self.startup + self.active
    }

    /// Ticks left open after its last active tick.
    pub const fn recovery(&self) -> i32 {
        let recovery = self.duration - self.active_until();
        if recovery > 0 {
            recovery
        } else {
            0
        }
    }

    /// Whether guarding crouching is the only way to guard it.
    pub const fn must_be_guarded_low(&self) -> bool {
        self.guarded_by.crouching && !self.guarded_by.standing
    }

    /// Whether guarding standing is the only way to guard it on the ground.
    pub const fn must_be_guarded_high(&self) -> bool {
        self.guarded_by.standing && !self.guarded_by.crouching
    }

    pub const fn can_be_guarded(&self) -> bool {
        self.guarded_by.standing || self.guarded_by.crouching || self.guarded_by.air
    }
}

/// One way a move's triggers pass, in the units a fight runs in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveWay {
    pub state_types: StateTypes,
    /// `Some(true)` when it needs control, `Some(false)` when it must have none.
    pub control: Option<bool>,
    pub least_power: i32,
    /// Where the states it can be made from start in the catalog's ranges: `allowed_count` it
    /// has to be in one of, when that isn't 0, then `refused_count` it can't be in.
    pub first_range: u32,
    pub allowed_count: u16,
    pub refused_count: u16,
    /// Its player's move has to have touched the opponent.
    pub after_contact: bool,
    /// The least `Time` of the state it is made from.
    pub least_time: i32,
    /// The most the opponent's horizontal distance can be, in game units, measured as
    /// `distance_measure` says. What decisions test nearness by is
    /// [`body_within`](Self::body_within).
    pub opponent_within: Option<i32>,
    /// The least the opponent's horizontal distance can be, in game units, measured the same
    /// way.
    pub opponent_beyond: Option<i32>,
    pub distance_measure: DistanceMeasure,
    /// Its triggers ask for something that couldn't be read, so it may not pass.
    pub unproven: bool,
    /// What they ask of its player's power couldn't be read: it is unknown, not nothing.
    pub power_unread: bool,
    /// It passes whenever its player has control, and asks something that couldn't be read
    /// when it has none: see [`unproven_with`](Self::unproven_with).
    pub unread_without_control: bool,
    /// Its triggers ask something of the opponent's state type or move type, which nothing
    /// reads before the fight: it may pass or not, whatever else holds.
    pub asks_of_the_opponents_state: bool,
    /// Its triggers ask who plays, where a character is told: whether it passes is by
    /// who plays each side of the fight. A rehearsal, which people play on both sides, shows
    /// nothing of that, so it never proves the way.
    pub asks_what_kind_of_fight: bool,
    /// Some of what it leaves [unproven](Self::unproven) is the opponent's that the screen
    /// doesn't show: one of its variables, or a command. Open to a live try all the same, and
    /// counted apart.
    pub reads_the_opponents_unseen: bool,
    /// What it asks that only the fight answers, by its place among the catalog's
    /// [way conditions](crate::MoveCatalog::way_conditions): who plays, a flag of its own
    /// player's written by who plays, the state the opponent is seen in. `None` for a way that
    /// asks none of it, which is most.
    pub condition: Option<u16>,
}

impl std::hash::Hash for MoveWay {
    /// Every field in the order it is written, as a derived hash goes, and what reads the
    /// opponent's unseen and the condition only where they are: a catalog whose ways ask nothing
    /// of the fight hashes as it did before they were read, and so is rehearsed with the same
    /// random numbers.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.state_types.hash(state);
        self.control.hash(state);
        self.least_power.hash(state);
        self.first_range.hash(state);
        self.allowed_count.hash(state);
        self.refused_count.hash(state);
        self.after_contact.hash(state);
        self.least_time.hash(state);
        self.opponent_within.hash(state);
        self.opponent_beyond.hash(state);
        self.distance_measure.hash(state);
        self.unproven.hash(state);
        self.power_unread.hash(state);
        self.unread_without_control.hash(state);
        self.asks_of_the_opponents_state.hash(state);
        self.asks_what_kind_of_fight.hash(state);
        if self.reads_the_opponents_unseen {
            self.reads_the_opponents_unseen.hash(state);
        }
        if let Some(condition) = self.condition {
            condition.hash(state);
        }
    }
}

impl MoveWay {
    /// What it leaves unread beside its condition, for its verdict: `None` once it is proven.
    pub const fn left_unread(&self) -> Option<crate::Unread> {
        match (self.unproven, self.reads_the_opponents_unseen) {
            (false, _) => None,
            (true, true) => Some(crate::Unread::OpponentsUnseen),
            (true, false) => Some(crate::Unread::OwnPlayers),
        }
    }

    /// How near the opponent's body has to be, from one body's front to the other's, in game
    /// units: the most a way asks between bodies. `None` when it asks for no most, or asks
    /// it between axes.
    pub const fn body_within(&self) -> Option<i32> {
        match self.distance_measure {
            DistanceMeasure::BetweenBodies => self.opponent_within,
            DistanceMeasure::BetweenAxes => None,
        }
    }

    /// Whether its triggers may not pass for something that couldn't be read, for a player
    /// that has `control` or none.
    pub const fn unproven_with(&self, control: bool) -> bool {
        self.unproven || (self.unread_without_control && !control)
    }
}

impl MoveProfile {
    /// How its recipe can follow `held`.
    pub const fn lead_in_after(&self, held: HeldBefore) -> LeadIn {
        self.lead_ins[held.index()]
    }

    /// How its recipe can follow directions that are none of [`HeldBefore`]: as the most
    /// demanding of those.
    pub fn most_careful_lead_in(&self) -> LeadIn {
        let [first, rest @ ..] = self.lead_ins;
        rest.into_iter().fold(first, LeadIn::or)
    }
}

/// One move: a set of buttons to enter, the state it leads to, and when its triggers pass.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MoveProfile {
    /// The state its buttons lead to.
    pub state: i32,
    pub role: MoveRole,
    /// Where it is made from: what its triggers ask for, else the state type of its state.
    pub stance: Stance,
    /// Where its recipe's frames are in the catalog, and how many.
    pub first_frame: u32,
    pub frame_count: u16,
    /// How many ticks its recipe takes until its commands are true.
    pub ticks_to_enter: u16,
    /// How its recipe can follow each direction a player may have been holding, in the order
    /// of [`HeldBefore::ALL`].
    pub lead_ins: [LeadIn; HeldBefore::COUNT],
    /// For how many ticks of nothing held between its motion's directions and its last
    /// buttons those buttons still make it, by its commands' own reading: how long the
    /// directions of a motion, held for whatever reason, wait for a press that makes it.
    /// Nothing for one press.
    pub reads_back: u8,
    /// Where its ways are in the catalog, and how many.
    pub first_way: u32,
    pub way_count: u16,
    /// Where what its state hits with is among the catalog's attacks. `None` for a move that
    /// hits nothing by itself.
    pub attack: Option<u16>,
    /// The power it takes, as far as it was read.
    pub power_cost: i32,
    /// Some of what it takes couldn't be read: what it costs is unknown, not `power_cost`.
    pub power_unread: bool,
}
