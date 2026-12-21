//! What a press of a move's buttons comes out as: [`MoveCatalog::press_makes`].
//!
//! One press can make several of a command file's entries true at once: the move's own, and
//! others its buttons make as well, a motion's last button among them. The engine runs its
//! negative states every tick, -3, then -2, then -1, each from the top, and in -1 the first
//! change of state whose conditions hold is what comes out: it stops the rest of -1, and only
//! of -1. So a press is laid out at load as every controller of the negative states that its
//! buttons can make pass and that can change what an entry reads ([`PressEntry`]), in the
//! order they run, each with the ways its triggers pass with the press's commands true.
//!
//! The order is read hard only within -1, and only as far as the reading goes. Each entry is
//! known false, known to pass, or possible: known false when every way has a condition that
//! fails over everything the press may meet, known to pass when a way asks nothing unread and
//! all it asks holds over all of that, possible otherwise. An entry below one known to pass is
//! never reached; one above it that is possible still may be. Anything earlier that may change
//! what an entry reads leaves that entry possible: nothing here runs the controllers to see
//! what they would write.
//!
//! A change of state in -3 or -2 that may happen, a command asking for it or not, stops the
//! rest of its own state only, and -1 still runs. Then -1 reads the player either as it was or
//! in the state it was changed to: the number is another, the state type and power are as they
//! were until the new state is entered, after -1, control is what the change gives, and a
//! player whose opponent was behind is turned towards it. So the reading is read for both: an
//! entry's condition on the state's number, or on where the opponent stands where the player
//! may be turned, is unknown; a change that takes control away has -1 read with control and
//! without, and one that gives what is worked out as the fight runs leaves control unknown.
//! What the reading settles holds whether the change happened or not. A press is then never
//! read to make a particular other move for sure, only never its own. A change to a state
//! worked out as the fight runs leaves the press unread.
//!
//! What a press's player stands in when its last buttons go in is read from what is held on
//! the way to them ([`MoveCatalog::stance_at_the_button`]): crouching only where down was held,
//! with control, for as long as crouching takes. Where that isn't settled, the press is read
//! standing and crouching, and told only where both say the same.
//!
//! A motion's last frame is laid out once more as it goes in by itself, the frames before it
//! not held ([`MoveCatalog::last_press_alone_makes`]): hands that get a motion wrong press
//! that, and what it makes may be neither the motion nor the move of its buttons alone, as a
//! button pressed with forward held may finish a command of forward and that button.
//!
//! Nothing here is folded into the catalog's digest: it is read from the same files as the
//! moves, as the route out of a fall is.

use mugen_commands::{CommandNeed, HeldBefore, LeadIn};
use mugen_expressions::StateType;
use mugen_input::PlayerButton;
use mugen_states::{Changes, ControlAfter, StateRange};

use crate::move_refinement::witness_proves;
use crate::{MoveCatalog, MoveProfile, MoveWay, RehearsedMove};

/// How near a bound a distance has to be to settle nothing, in game units: a bound is turned
/// into game units at load by dropping its fraction, which is less than one unit off.
pub const BOUND_ROUNDING: i32 = 1;

/// A controller of the negative states, as one press meets it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PressEntry {
    /// The negative state it is in: -3, -2 or -1.
    pub negative_state: i8,
    /// What it can change of its player.
    pub changes: Changes,
    /// It changes the state its player is in.
    pub changes_state: bool,
    /// The state a change of state leads to, where that is the state of a move of the catalog.
    /// `None` for one worked out as the fight runs, or that no move of the catalog is in.
    pub destination: Option<i32>,
    /// It leads to a state that isn't worked out as the fight runs, but that no move of the
    /// catalog is in.
    pub leads_elsewhere: bool,
    /// What a change of state leaves of its player's control.
    pub control_after: ControlAfter,
    /// Where its ways are among the catalog's entry ways, and how many.
    pub first_way: u32,
    pub way_count: u16,
    /// Its triggers have more ways than are kept: it is never known false.
    pub more_ways_than_kept: bool,
    /// The move of the catalog all of its ways are ways of, when there is one: a rehearsal
    /// that saw that move come out proved those of them made standing free, as it does the
    /// move's own.
    pub ways_of_move: Option<u16>,
    /// What its ways read of its player, all of them together ([`WaysRead::of`]).
    pub ways_read: WaysRead,
}

/// What any of an entry's ways read of its player, worked out once as the entry is laid out:
/// whether something a controller before it may change is read by one of them is then asked of
/// the entry, without its ways. A press reads that of most entries it meets, most often with
/// something changed by then on a character whose -3 and -2 set anything.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WaysRead {
    /// What any of them reads of its player ([`reads`]).
    pub changes: Changes,
    /// Any of them reads the number of the state its player is in.
    pub state_number: bool,
}

impl WaysRead {
    /// What `ways` read, any of them.
    pub(crate) fn of(ways: &[MoveWay]) -> Self {
        ways.iter().fold(Self::default(), |read, way| Self {
            changes: read.changes.with(reads(way)),
            state_number: read.state_number || reads_the_state_number(way),
        })
    }
}

/// Where a move's press is laid out among the catalog's entries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PressSlice {
    /// Where its entries of -1 are, and how many.
    pub first_entry: u32,
    pub entry_count: u16,
    /// Where its entries of -3 and -2 are, which run before those of -1, and how many. Presses
    /// that meet the same ones, as presses of most characters do, share them.
    pub first_before_minus_one: u32,
    pub before_minus_one: u16,
    /// A change of state outside the negative states leads to its state on its commands too:
    /// the state's own code may make it, after all of them.
    pub made_outside_the_negative_states: bool,
}

/// The most entries below a move's own that a press of its buttons is followed to
/// ([`FallThroughs`]): a press its own entry doesn't take is nearly always caught by the next,
/// the plain attack of its last button or another motion's entry.
pub const MOST_FALL_THROUGHS: usize = 4;

/// The moves a press of a move's buttons comes out as where its own entries don't pass, in the
/// order -1 reads their entries below the first of its own: what catches the press next.
/// Only an entry the press meets through a command of its own is followed, its plain button's
/// entry above all: one that asks for no command, as a character's own press markers do, is what
/// the press markers and the move's verdict answer for. Worked out from the press's entries as
/// the catalog is built, so that nothing walks them as a fight runs. An entry met so that leads
/// to a state worked out as the fight runs ends them: what comes after it is never told.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FallThroughs {
    caught: [FallThrough; MOST_FALL_THROUGHS],
    count: u8,
}

/// One entry below a move's own that catches its press, and the move it leads to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FallThrough {
    /// The move, by its place in the catalog.
    pub move_index: u16,
    /// The entry, by its place among the press's entries.
    entry: u16,
}

impl FallThroughs {
    pub const NONE: Self = Self {
        caught: [FallThrough {
            move_index: 0,
            entry: 0,
        }; MOST_FALL_THROUGHS],
        count: 0,
    };

    /// What catches the press, in its order.
    pub fn caught(&self) -> &[FallThrough] {
        &self.caught[..self.count as usize]
    }

    /// What catches the press laid out as `entries` below the first that leads to `own`, a
    /// move's state, where its own don't: `met` says, by entry, whether the press meets it
    /// through a command of its own, and `move_in` names the move of the catalog an entry leads
    /// to, where one does.
    pub(crate) fn below(
        entries: &[PressEntry],
        met: &[bool],
        own: i32,
        move_in: impl Fn(&PressEntry) -> Option<u16>,
    ) -> Self {
        let mut found = Self::NONE;
        let minus_one = (entries.iter().zip(met).enumerate())
            .filter(|(_, (entry, _))| entry.negative_state == MINUS_ONE && entry.changes_state);
        let mut below = minus_one
            .skip_while(|(_, (entry, _))| entry.destination != Some(own))
            .skip(1);
        while (found.count as usize) < MOST_FALL_THROUGHS {
            let Some((place, (entry, met))) = below.next() else {
                break;
            };
            if !*met || entry.destination == Some(own) {
                continue;
            }
            let Some(move_index) = move_in(entry) else { break };
            found.caught[found.count as usize] = FallThrough {
                move_index,
                entry: place as u16,
            };
            found.count += 1;
        }
        found
    }
}

/// What a press's commands are on the tick its last buttons go in, by their numbers, and on the
/// tick before: what tells an entry met through a command of its own.
#[derive(Clone, Copy)]
pub(crate) struct OnThePress<'a> {
    pub(crate) true_then: &'a [bool],
    pub(crate) true_before: &'a [bool],
}

impl OnThePress<'_> {
    /// Nothing is met: for a press whose fall-throughs aren't followed.
    pub(crate) const NOTHING: Self = Self {
        true_then: &[],
        true_before: &[],
    };

    /// Whether `needs` are all met then, one of them a command the last buttons made true: not
    /// a direction held on the way, as a command of forward held is.
    pub(crate) fn meets(&self, needs: &[CommandNeed]) -> bool {
        let then = |need: &CommandNeed| self.true_then.get(need.name as usize).copied().unwrap_or(false);
        let before = |need: &CommandNeed| self.true_before.get(need.name as usize).copied().unwrap_or(false);
        let made_by_the_buttons = needs.iter().any(|need| need.wanted && then(need) && !before(need));
        made_by_the_buttons && needs.iter().all(|need| then(need) == need.wanted)
    }
}

/// The last frame of a move's buttons as it goes in by itself, the frames before it not held
/// ([`MoveCatalog::last_press_alone_makes`]): where it is laid out among the catalog's entries,
/// and how it can follow directions held before it, as a move's recipe can
/// ([`MoveProfile::lead_in_after`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LastPressAlone {
    pub press: PressSlice,
    pub lead_ins: [LeadIn; HeldBefore::COUNT],
}

/// How far the front of a player's body is from its axis, and its back, standing, in game
/// units, as `P2BodyDist` counts them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BodyEdges {
    pub front: i32,
    pub back: i32,
}

/// How fast a player of the character can come nearer along the ground, and go away, by
/// whatever it was measured to get about by: walking, dashing, running or jumping. In
/// sixteenths of a game unit a tick, both above 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GroundPace {
    pub toward: i32,
    pub away: i32,
}

/// What a pace is kept in: sixteenths of a game unit a tick, as a walk's is measured.
const PACE_FRACTION: i32 = 16;

impl GroundPace {
    /// Takes in `speed`, toward the opponent when `forward`.
    fn take(&mut self, speed: i32, forward: bool) {
        if forward {
            self.toward = self.toward.max(speed.abs());
        } else {
            self.away = self.away.max(speed.abs());
        }
    }
}

/// The least and the most a distance can be, in game units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DistanceSpan {
    pub least: i32,
    pub most: i32,
}

impl DistanceSpan {
    /// Exactly `distance`.
    pub const fn at(distance: i32) -> Self {
        Self {
            least: distance,
            most: distance,
        }
    }

    /// `distance`, give or take `nearer` one way and `farther` the other.
    pub const fn around(distance: i32, nearer: i32, farther: i32) -> Self {
        Self {
            least: distance - nearer,
            most: distance + farther,
        }
    }
}

/// What a player has when a press's buttons go in, with control, as far as it is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PressedFrom {
    pub state_type: StateType,
    pub power: i32,
    /// The state it is in then. `None` where that isn't known.
    pub state: Option<i32>,
    /// What `P2BodyDist X` can answer then, in game units. `None` where that isn't known.
    pub between_bodies: Option<DistanceSpan>,
    /// What `P2Dist X` can answer then.
    pub between_axes: Option<DistanceSpan>,
}

/// What a press comes out as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PressOutcome {
    /// The move whose buttons they are, and nothing else.
    ThisMove,
    /// Never the move whose buttons they are: an entry above its own is known to pass, or its
    /// own are all known false. `comes_out` is the state that does, where that is known.
    AnotherMove { comes_out: Option<i32> },
    /// Either, as far as anything read says.
    CantTell,
}

/// Where a press's player is when its last buttons go in, by what is held on the way to them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StanceAtTheButton {
    /// Nothing is held down on the way: as the press is read from.
    AsReadFrom,
    /// Down is held with the buttons, and was before them, with control, for as long as
    /// crouching takes.
    Crouching,
    /// Standing or crouching, as far as what is held says: down comes with the buttons, or
    /// isn't held long enough before them, or is let go before them, or is held with no
    /// control.
    Either,
    /// Up is held before the buttons: the player may be leaving the ground.
    Unknown,
}

/// What the controllers of -3 and -2 that may run before -1 may change of what an entry reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct MayChange {
    changes: Changes,
    /// The state's number alone, by a change of state: its type is the old one until the new
    /// state is entered, after -1.
    state_number: bool,
}

impl MayChange {
    const NOTHING: Self = Self {
        changes: Changes::NOTHING,
        state_number: false,
    };

    fn with(self, changes: Changes) -> Self {
        Self {
            changes: self.changes.with(changes),
            ..self
        }
    }

    /// Whether `way` reads anything of it.
    #[cfg(any(test, debug_assertions))]
    fn is_read_by(self, way: &MoveWay) -> bool {
        reads(way).meets(self.changes) || self.state_number && reads_the_state_number(way)
    }

    /// Whether any of the ways that read `read` reads anything of it: what asking each of them
    /// [`is_read_by`](Self::is_read_by) says, as each part of it is asked of any of them.
    fn is_read_by_any(self, read: WaysRead) -> bool {
        read.changes.meets(self.changes) || self.state_number && read.state_number
    }
}

/// What reading one entry, or one of its ways, comes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    False,
    Possible,
    Passes,
}

impl MoveCatalog {
    /// What may catch a press of the buttons of the move at `index` where its own entries don't
    /// pass, in the order the character's -1 reads them ([`FallThroughs`]).
    pub fn fall_throughs_of(&self, index: u16) -> &[FallThrough] {
        self.fall_throughs.get(index as usize).map_or(&[], FallThroughs::caught)
    }

    /// Whether a press of the buttons of the move at `index`, from `from` with `control` or
    /// none, its player `stance` as its last buttons go in, may be caught, where its own entries
    /// don't take it, by a move `rests` says of, before an entry sure to catch it. Each
    /// entry below is read as [`press_makes`](Self::press_makes) reads one: one that can't
    /// pass from there is passed over, and one that may pass or not goes on to the next. Where
    /// the stance is either, both are read; where it can't be told, nothing is.
    pub fn falls_through_to(
        &self,
        index: u16,
        from: &PressedFrom,
        stance: StanceAtTheButton,
        control: bool,
        rests: impl Fn(u16) -> bool,
    ) -> bool {
        let crouching = PressedFrom {
            state_type: StateType::Crouching,
            state: None,
            ..*from
        };
        let read = |from: &PressedFrom| self.falls_through_from(index, from, control, &rests);
        match stance {
            StanceAtTheButton::AsReadFrom => read(from),
            StanceAtTheButton::Crouching => read(&crouching),
            StanceAtTheButton::Either => {
                let standing = PressedFrom {
                    state_type: StateType::Standing,
                    ..*from
                };
                read(&standing) || read(&crouching)
            }
            StanceAtTheButton::Unknown => false,
        }
    }

    /// The same from `from` as it stands. What -3 and -2 may change before is left out: they
    /// are read for the press's own entries.
    fn falls_through_from(&self, index: u16, from: &PressedFrom, control: bool, rests: &impl Fn(u16) -> bool) -> bool {
        let (Some(press), Some(fall_throughs)) =
            (self.presses.get(index as usize), self.fall_throughs.get(index as usize))
        else {
            return false;
        };
        let entries = self.entries_of_press(press).1;
        for caught in fall_throughs.caught() {
            let Some(entry) = entries.get(caught.entry as usize) else {
                return false;
            };
            match self.verdict(entry, from, MayChange::NOTHING, control) {
                Verdict::False => {}
                _ if rests(caught.move_index) => return true,
                Verdict::Passes => return false,
                Verdict::Possible => {}
            }
        }
        false
    }

    /// What the buttons of the move at `index` come out as, pressed with control from
    /// `from`. See the module's notes. A press a rehearsal contradicted is never told.
    pub fn press_makes(&self, index: u16, from: &PressedFrom) -> PressOutcome {
        let (Some(profile), Some(press)) = (self.moves.get(index as usize), self.presses.get(index as usize)) else {
            return PressOutcome::CantTell;
        };
        if self.measurements.press_was_contradicted(index) {
            return PressOutcome::CantTell;
        }
        self.read_press(profile, press, from)
    }

    /// What the last frame of the buttons of the move at `index` comes out as when it goes in by
    /// itself, its frames before passing with nothing held but down where it holds down from the
    /// ground, pressed with control from `from` where its player is `stance` then: read for the
    /// move at `taken_as`, which [`PressOutcome::ThisMove`] is. As hands that get a motion
    /// wrong press it. Nothing is told of a move of one frame, of one found by pressing buttons,
    /// or for a move whose own press a rehearsal contradicted.
    pub fn last_press_alone_makes(
        &self,
        index: u16,
        taken_as: u16,
        from: &PressedFrom,
        stance: StanceAtTheButton,
    ) -> PressOutcome {
        let (Some(Some(alone)), Some(profile), Some(its_own)) = (
            self.last_presses_alone.get(index as usize),
            self.moves.get(taken_as as usize),
            self.presses.get(taken_as as usize),
        ) else {
            return PressOutcome::CantTell;
        };
        if self.measurements.press_was_contradicted(taken_as) {
            return PressOutcome::CantTell;
        }
        // What the state code of the move it is read for makes of its commands is that move's.
        let press = PressSlice {
            made_outside_the_negative_states: its_own.made_outside_the_negative_states,
            ..alone.press
        };
        self.read_from(from, stance, |from| self.read_press(profile, &press, from))
    }

    /// How the last frame of the buttons of the move at `index`, going in by itself, can follow
    /// `held`, so that it reads as it does for a player who held nothing first: what
    /// [`last_press_alone_makes`](Self::last_press_alone_makes) reads. For directions that are
    /// none of [`HeldBefore`], `None`, the most demanding of those. `None` for a move of one
    /// frame, or one found by pressing buttons.
    pub fn last_press_alone_lead_in(&self, index: u16, held: Option<HeldBefore>) -> Option<LeadIn> {
        let alone = self.last_presses_alone.get(index as usize).copied().flatten()?;
        Some(match held {
            Some(held) => alone.lead_ins[held.index()],
            None => {
                let [first, rest @ ..] = alone.lead_ins;
                rest.into_iter().fold(first, LeadIn::or)
            }
        })
    }

    /// What a press laid out as `press` comes out as, read for `profile`, from `from`.
    fn read_press(&self, profile: &MoveProfile, press: &PressSlice, from: &PressedFrom) -> PressOutcome {
        let outcome = self.read_press_entries(profile, press, from);
        #[cfg(debug_assertions)]
        assert_eq!(
            outcome,
            self.read_press_as_it_was(profile, press, from),
            "a press read as it was from {from:?}"
        );
        outcome
    }

    /// [`read_press`](Self::read_press), read.
    fn read_press_entries(&self, profile: &MoveProfile, press: &PressSlice, from: &PressedFrom) -> PressOutcome {
        if press.entry_count == 0 && press.before_minus_one == 0 {
            return PressOutcome::CantTell;
        }
        let (before_minus_one, minus_one) = self.entries_of_press(press);
        let mut may_change = MayChange::NOTHING;
        // -3 and -2 run first, whatever -1 then does. A change of state there that may happen
        // leaves what it may set unknown to every entry after it, and one that takes control
        // away has -1 read both with control and without (see the module's notes).
        let mut state_may_change = false;
        let mut control_may_go = false;
        for entry in before_minus_one {
            // What comes after a change that may take control away may run with none.
            let before_it = if control_may_go {
                may_change.with(CONTROL)
            } else {
                may_change
            };
            if self.verdict(entry, from, before_it, true) == Verdict::False {
                continue;
            }
            if !entry.changes_state {
                may_change = may_change.with(entry.changes);
                continue;
            }
            let Some(changed) = what_changing_state_may_change(entry, from) else {
                return PressOutcome::CantTell;
            };
            may_change = may_change.with(changed.changes);
            may_change.state_number = true;
            state_may_change = true;
            control_may_go |= changed.takes_control;
        }
        let with_control = self.read_minus_one(profile, press, minus_one, from, may_change, true);
        if !control_may_go {
            return match with_control {
                PressOutcome::AnotherMove { comes_out } => PressOutcome::AnotherMove {
                    comes_out: comes_out.filter(|_| !state_may_change),
                },
                outcome => outcome,
            };
        }
        let without_control = self.read_minus_one(profile, press, minus_one, from, may_change, false);
        match both_say(with_control, without_control) {
            PressOutcome::AnotherMove { .. } => PressOutcome::AnotherMove { comes_out: None },
            outcome => outcome,
        }
    }

    /// What -1 makes of the press of `profile`, laid out as `press` with `entries` those of -1, from
    /// `from` with `control` or none, once what -3 and -2 may change is `may_change`.
    fn read_minus_one(
        &self,
        profile: &MoveProfile,
        press: &PressSlice,
        entries: &[PressEntry],
        from: &PressedFrom,
        mut may_change: MayChange,
        control: bool,
    ) -> PressOutcome {
        let mut mine_possible = false;
        let mut others_possible = false;
        for entry in entries {
            let verdict = self.verdict(entry, from, may_change, control);
            if !entry.changes_state {
                if verdict != Verdict::False {
                    may_change = may_change.with(entry.changes);
                }
                continue;
            }
            let mine = entry.destination == Some(profile.state);
            // A state worked out as the fight runs may be this move's or another's.
            let unknown = entry.destination.is_none() && !entry.leads_elsewhere;
            match verdict {
                Verdict::False => {}
                Verdict::Possible => {
                    mine_possible |= mine || unknown;
                    others_possible |= !mine;
                    // With both possible, nothing below tells the press: an entry below that
                    // passes, its own or another's, finds the other possible above it, and the
                    // end of -1 finds its own possible.
                    if mine_possible && others_possible {
                        return PressOutcome::CantTell;
                    }
                }
                Verdict::Passes if mine => {
                    return if others_possible {
                        PressOutcome::CantTell
                    } else {
                        PressOutcome::ThisMove
                    };
                }
                Verdict::Passes => {
                    return if mine_possible {
                        PressOutcome::CantTell
                    } else {
                        PressOutcome::AnotherMove {
                            comes_out: entry.destination.filter(|_| !others_possible),
                        }
                    };
                }
            }
        }
        if mine_possible || press.made_outside_the_negative_states {
            PressOutcome::CantTell
        } else {
            PressOutcome::AnotherMove { comes_out: None }
        }
    }

    /// What the buttons of the move at `index` come out as, pressed with control from `from`,
    /// where its player is `stance` when they go in. Where that is either standing or
    /// crouching, the press is read both ways, and told only where both say the same.
    pub fn press_makes_from(&self, index: u16, from: &PressedFrom, stance: StanceAtTheButton) -> PressOutcome {
        self.read_from(from, stance, |from| self.press_makes(index, from))
    }

    /// What `read` says of a press from `from` where its player is `stance` as the buttons go
    /// in: read both standing and crouching where that is either, and told only where both say
    /// the same.
    fn read_from(
        &self,
        from: &PressedFrom,
        stance: StanceAtTheButton,
        read: impl Fn(&PressedFrom) -> PressOutcome,
    ) -> PressOutcome {
        // Whichever state a crouching player is in, it isn't the one a standing one is.
        let crouching = PressedFrom {
            state_type: StateType::Crouching,
            state: None,
            ..*from
        };
        match stance {
            StanceAtTheButton::AsReadFrom => read(from),
            StanceAtTheButton::Crouching => read(&crouching),
            StanceAtTheButton::Unknown => PressOutcome::CantTell,
            StanceAtTheButton::Either => {
                let standing = PressedFrom {
                    state_type: StateType::Standing,
                    ..*from
                };
                both_say(read(&standing), read(&crouching))
            }
        }
    }

    /// Where the player of `profile` is when the last buttons of its recipe go in, by what the
    /// recipe holds on the way to them. `crouched_before`: it was crouching with control, down
    /// held, as the recipe started, having got into the move's stance first. `crouch_ticks`:
    /// for how many ticks of down held its player gets from standing with control to crouching
    /// with control, as a rehearsal measured; `None` where none did. `control`: whether it has
    /// control meanwhile, without which the engine doesn't crouch it.
    pub fn stance_at_the_button(
        &self,
        profile: &MoveProfile,
        crouched_before: bool,
        crouch_ticks: Option<i32>,
        control: bool,
    ) -> StanceAtTheButton {
        let Some((buttons, before)) = self.frames_of(profile).split_last() else {
            return StanceAtTheButton::AsReadFrom;
        };
        let mut any_down = crouched_before;
        let mut crouched = crouched_before;
        let mut down_ticks = 0;
        for frame in before {
            if frame.held.contains(PlayerButton::Up) {
                return StanceAtTheButton::Unknown;
            }
            if frame.held.contains(PlayerButton::Down) {
                any_down = true;
                down_ticks += i32::from(frame.ticks.max(1));
                crouched |= crouch_ticks.is_some_and(|ticks| down_ticks >= ticks);
            } else {
                down_ticks = 0;
                crouched = false;
            }
        }
        match (buttons.held.contains(PlayerButton::Down), any_down) {
            (true, _) if crouched && control => StanceAtTheButton::Crouching,
            (false, false) => StanceAtTheButton::AsReadFrom,
            _ => StanceAtTheButton::Either,
        }
    }

    /// Whether the buttons of `profile` hold a direction anywhere: a player that holds one
    /// on the ground walks or crouches as they go in, and is in another state by the press.
    pub fn press_holds_a_direction(&self, profile: &MoveProfile) -> bool {
        self.frames_of(profile).iter().any(|frame| frame.holds_a_direction())
    }

    /// The entries of -1 the press of the move at `index` meets, in the order they run.
    pub fn press_entries_of(&self, index: u16) -> &[PressEntry] {
        let Some(press) = self.presses.get(index as usize) else {
            return &[];
        };
        self.entries_of_press(press).1
    }

    /// The entries `press` meets, those of -3 and -2 and those of -1, each in the order they
    /// run.
    pub(crate) fn entries_of_press(&self, press: &PressSlice) -> (&[PressEntry], &[PressEntry]) {
        let before = press.first_before_minus_one as usize;
        let first = press.first_entry as usize;
        (
            &self.press_entries[before..before + press.before_minus_one as usize],
            &self.press_entries[first..first + press.entry_count as usize],
        )
    }

    /// The ways of `entry`.
    pub fn ways_of_entry(&self, entry: &PressEntry) -> &[MoveWay] {
        let first = entry.first_way as usize;
        &self.entry_ways[first..first + entry.way_count as usize]
    }

    /// How fast a player of the character was measured to get nearer or away at most, worked
    /// out of the measurements, which keep it ([`MoveCatalog::ground_pace`]). `None` until a
    /// rehearsal measured how it walks.
    pub(crate) fn work_out_ground_pace(&self) -> Option<GroundPace> {
        let mobility = self.mobility();
        let (walk_forward, walk_back) = (mobility.walk_forward?, mobility.walk_back?);
        let mut pace = GroundPace {
            toward: walk_forward.abs(),
            away: walk_back.abs(),
        };
        let jumps = [(mobility.jump_forward, true), (mobility.jump_back, false)];
        for (arc, forward) in jumps {
            let Some(arc) = arc else {
                continue;
            };
            let ticks = (arc.take_off_ticks + arc.air_ticks).max(1);
            pace.take(arc.travel * PACE_FRACTION / ticks, forward);
        }
        for movement in &self.measurements.movements {
            let Some(ticks) = movement.ticks.filter(|ticks| *ticks > 0) else {
                continue;
            };
            let speed = movement.travel * PACE_FRACTION / ticks;
            pace.take(speed, speed > 0);
        }
        Some(pace)
    }

    /// How far a player of the character reaches from its axis, as `P2BodyDist` counts it.
    /// `None` when its states set a width of their own somewhere: then that isn't only what
    /// its constants say.
    pub fn body_edges(&self) -> Option<BodyEdges> {
        self.body_edges
    }

    /// What `entry` comes to from `from`, with `control` or none, once what the controllers
    /// before it may change is `may_change`.
    #[inline]
    fn verdict(&self, entry: &PressEntry, from: &PressedFrom, may_change: MayChange, control: bool) -> Verdict {
        // Something earlier may have changed what it reads: it may pass or not. What its ways
        // read was worked out as it was laid out. That is most of what a press meets, asked
        // here where the press is read; its ways are read apart.
        if may_change.is_read_by_any(entry.ways_read) {
            return Verdict::Possible;
        }
        self.verdict_of_ways(entry, from, control)
    }

    /// [`verdict`](Self::verdict) of an entry nothing changed before it is read by: what its
    /// ways come to.
    #[inline(never)]
    fn verdict_of_ways(&self, entry: &PressEntry, from: &PressedFrom, control: bool) -> Verdict {
        let ways = self.ways_of_entry(entry);
        let proven_by = entry.ways_of_move.and_then(|index| {
            let came_out = self.measurements.moves.get(index as usize) == Some(&RehearsedMove::CameOut);
            self.moves.get(index as usize).filter(|_| came_out)
        });
        let standing_free = proven_by.map_or(0, |profile| self.ways_made_standing_free(profile).count());
        let mut verdict = if entry.more_ways_than_kept {
            Verdict::Possible
        } else {
            Verdict::False
        };
        for way in ways {
            let proven = proven_by.is_some_and(|profile| witness_proves(way, profile, standing_free));
            match self.way_verdict(way, from, proven, control) {
                Verdict::Passes => verdict = Verdict::Passes,
                Verdict::Possible if verdict == Verdict::False => verdict = Verdict::Possible,
                _ => {}
            }
        }
        // A change of state to where no move of the catalog is, or to where nobody can tell,
        // is never taken to be what comes out for sure.
        let told = !entry.changes_state || entry.destination.is_some();
        if verdict == Verdict::Passes && !told {
            Verdict::Possible
        } else {
            verdict
        }
    }

    /// What `way` comes to from `from`, with `control` or none. `proven` says a rehearsal
    /// proved what it asks that isn't read, with control.
    fn way_verdict(&self, way: &MoveWay, from: &PressedFrom, proven: bool, control: bool) -> Verdict {
        let wrong_control = way.control.is_some_and(|wanted| wanted != control);
        if !way.state_types.contains(from.state_type) || wrong_control || from.power < way.least_power {
            return Verdict::False;
        }
        let names_states = way.allowed_count > 0 || way.refused_count > 0;
        if let Some(state) = from.state {
            if !self.entry_way_allows_state(way, state) {
                return Verdict::False;
            }
        }
        let span = match way.distance_measure {
            mugen_states::DistanceMeasure::BetweenBodies => from.between_bodies,
            mugen_states::DistanceMeasure::BetweenAxes => from.between_axes,
        };
        let asks_a_distance = way.opponent_within.is_some() || way.opponent_beyond.is_some();
        let mut distance_holds = !asks_a_distance;
        if let (Some(span), true) = (span, asks_a_distance) {
            let too_far = way
                .opponent_within
                .is_some_and(|within| span.least > within + BOUND_ROUNDING);
            let too_near = way
                .opponent_beyond
                .is_some_and(|beyond| span.most < beyond - BOUND_ROUNDING);
            if too_far || too_near {
                return Verdict::False;
            }
            let near_enough = way
                .opponent_within
                .is_none_or(|within| span.most < within - BOUND_ROUNDING);
            let far_enough = way
                .opponent_beyond
                .is_none_or(|beyond| span.least > beyond + BOUND_ROUNDING);
            distance_holds = near_enough && far_enough;
        }
        let unread = (way.unproven && !(proven && control))
            || (way.unread_without_control && !control)
            || way.power_unread
            || way.asks_of_the_opponents_state
            || way.asks_what_kind_of_fight
            // What the fight decides of it, a press read at load can't tell.
            || way.condition.is_some()
            || way.after_contact
            || way.least_time > 0
            || names_states && from.state.is_none();
        if unread || !distance_holds {
            Verdict::Possible
        } else {
            Verdict::Passes
        }
    }

    /// Whether the entry way `way` can pass in state `number`, as far as the states it names
    /// go.
    fn entry_way_allows_state(&self, way: &MoveWay, number: i32) -> bool {
        let first = way.first_range as usize;
        let ranges: &[StateRange] = &self.entry_ranges;
        let allowed = &ranges[first..first + way.allowed_count as usize];
        let refused_from = first + way.allowed_count as usize;
        let refused = &ranges[refused_from..refused_from + way.refused_count as usize];
        let is_allowed = allowed.is_empty() || allowed.iter().any(|range| range.contains(number));
        is_allowed && !refused.iter().any(|range| range.contains(number))
    }
}

/// The negative state of commands, whose order is read.
pub(crate) const MINUS_ONE: i8 = -1;

/// What a change of state may change of what -1 reads, beside the state's number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ChangeOfState {
    /// What becomes unknown: control where it is worked out as the fight runs, and where the
    /// player stands against its opponent where it may be turned round.
    changes: Changes,
    /// It takes control away.
    takes_control: bool,
}

/// Control alone, as what may change.
const CONTROL: Changes = Changes {
    control: true,
    ..Changes::NOTHING
};

/// What the change of state `entry`, in -3 or -2, may change of what -1 reads if it happens,
/// to a press read from `from`. `None` for a change to a state worked out as the fight runs,
/// after which nobody here can tell what -1 reads.
fn what_changing_state_may_change(entry: &PressEntry, from: &PressedFrom) -> Option<ChangeOfState> {
    if entry.destination.is_none() && !entry.leads_elsewhere {
        return None;
    }
    // A change of state turns a player towards its opponent when that is behind it.
    let opponent_in_front = from.between_axes.is_some_and(|axes| axes.least > 0);
    // A press is read with control: giving it changes nothing.
    Some(ChangeOfState {
        changes: Changes {
            control: entry.control_after == ControlAfter::Unread,
            position: !opponent_in_front,
            ..Changes::NOTHING
        },
        takes_control: entry.control_after == ControlAfter::Sets(false),
    })
}

/// What two readings of one press say together: what both say, and nothing told where they
/// don't, nor which other move comes out where that isn't the same.
fn both_say(first: PressOutcome, second: PressOutcome) -> PressOutcome {
    match (first, second) {
        (PressOutcome::ThisMove, PressOutcome::ThisMove) => PressOutcome::ThisMove,
        (PressOutcome::AnotherMove { comes_out: first }, PressOutcome::AnotherMove { comes_out: second }) => {
            PressOutcome::AnotherMove {
                comes_out: first.filter(|_| first == second),
            }
        }
        _ => PressOutcome::CantTell,
    }
}

/// Whether `way`'s conditions read the number of the state its player is in.
fn reads_the_state_number(way: &MoveWay) -> bool {
    way.allowed_count > 0 || way.refused_count > 0 || way.least_time > 0
}

/// What of its player `way`'s conditions read.
fn reads(way: &MoveWay) -> Changes {
    Changes {
        state: way.state_types != mugen_states::StateTypes::ALL
            || way.allowed_count > 0
            || way.refused_count > 0
            || way.least_time > 0,
        control: way.control.is_some() || way.unread_without_control,
        power: way.least_power > 0 || way.power_unread,
        position: way.opponent_within.is_some() || way.opponent_beyond.is_some(),
    }
}

/// The press read as it was before the readings were made quicker, entry by entry and way by
/// way: what [`MoveCatalog::press_makes`] is held to, in tests and in every build with debug
/// assertions, on every press it reads. What a way comes to by itself (`way_verdict`)
/// is the one both read with.
#[cfg(any(test, debug_assertions))]
impl MoveCatalog {
    /// [`press_makes`](Self::press_makes) as it was read.
    #[cfg(test)]
    pub(crate) fn press_makes_as_it_was(&self, index: u16, from: &PressedFrom) -> PressOutcome {
        let (Some(profile), Some(press)) = (self.moves.get(index as usize), self.presses.get(index as usize)) else {
            return PressOutcome::CantTell;
        };
        if self.measurements.press_was_contradicted(index) {
            return PressOutcome::CantTell;
        }
        self.read_press_as_it_was(profile, press, from)
    }

    /// What a press laid out as `press` comes out as, read for `profile`, from `from`.
    pub(crate) fn read_press_as_it_was(
        &self,
        profile: &MoveProfile,
        press: &PressSlice,
        from: &PressedFrom,
    ) -> PressOutcome {
        // Its entries as they were laid out, -3 and -2 first, then -1, one after another.
        // Chained rather than joined: debug builds read every press this way as well, and a
        // fight's tick allocates nothing in them either.
        let (before_minus_one, minus_one) = self.entries_of_press(press);
        let entries = || before_minus_one.iter().chain(minus_one);
        if before_minus_one.is_empty() && minus_one.is_empty() {
            return PressOutcome::CantTell;
        }
        let mut may_change = MayChange::NOTHING;
        // -3 and -2 run first, whatever -1 then does. A change of state there that may happen
        // leaves what it may set unknown to every entry after it, and one that takes control
        // away has -1 read both with control and without (see the module's notes).
        let mut state_may_change = false;
        let mut control_may_go = false;
        for entry in entries().filter(|entry| entry.negative_state != MINUS_ONE) {
            // What comes after a change that may take control away may run with none.
            let before_it = if control_may_go {
                may_change.with(CONTROL)
            } else {
                may_change
            };
            if self.verdict_as_it_was(entry, from, before_it, true) == Verdict::False {
                continue;
            }
            if !entry.changes_state {
                may_change = may_change.with(entry.changes);
                continue;
            }
            let Some(changed) = what_changing_state_may_change(entry, from) else {
                return PressOutcome::CantTell;
            };
            may_change = may_change.with(changed.changes);
            may_change.state_number = true;
            state_may_change = true;
            control_may_go |= changed.takes_control;
        }
        let with_control = self.read_minus_one_as_it_was(profile, press, entries(), from, may_change, true);
        if !control_may_go {
            return match with_control {
                PressOutcome::AnotherMove { comes_out } => PressOutcome::AnotherMove {
                    comes_out: comes_out.filter(|_| !state_may_change),
                },
                outcome => outcome,
            };
        }
        let without_control = self.read_minus_one_as_it_was(profile, press, entries(), from, may_change, false);
        match both_say(with_control, without_control) {
            PressOutcome::AnotherMove { .. } => PressOutcome::AnotherMove { comes_out: None },
            outcome => outcome,
        }
    }

    /// What -1 makes of it, as [`read_press_as_it_was`](Self::read_press_as_it_was) reads it.
    fn read_minus_one_as_it_was<'a>(
        &self,
        profile: &MoveProfile,
        press: &PressSlice,
        entries: impl Iterator<Item = &'a PressEntry>,
        from: &PressedFrom,
        mut may_change: MayChange,
        control: bool,
    ) -> PressOutcome {
        let mut mine_possible = false;
        let mut others_possible = false;
        for entry in entries.filter(|entry| entry.negative_state == MINUS_ONE) {
            let verdict = self.verdict_as_it_was(entry, from, may_change, control);
            if !entry.changes_state {
                if verdict != Verdict::False {
                    may_change = may_change.with(entry.changes);
                }
                continue;
            }
            let mine = entry.destination == Some(profile.state);
            // A state worked out as the fight runs may be this move's or another's.
            let unknown = entry.destination.is_none() && !entry.leads_elsewhere;
            match verdict {
                Verdict::False => {}
                Verdict::Possible => {
                    mine_possible |= mine || unknown;
                    others_possible |= !mine;
                }
                Verdict::Passes if mine => {
                    return if others_possible {
                        PressOutcome::CantTell
                    } else {
                        PressOutcome::ThisMove
                    };
                }
                Verdict::Passes => {
                    return if mine_possible {
                        PressOutcome::CantTell
                    } else {
                        PressOutcome::AnotherMove {
                            comes_out: entry.destination.filter(|_| !others_possible),
                        }
                    };
                }
            }
        }
        if mine_possible || press.made_outside_the_negative_states {
            PressOutcome::CantTell
        } else {
            PressOutcome::AnotherMove { comes_out: None }
        }
    }

    /// What `entry` comes to, each of its ways asked what a change before it may make of it.
    fn verdict_as_it_was(
        &self,
        entry: &PressEntry,
        from: &PressedFrom,
        may_change: MayChange,
        control: bool,
    ) -> Verdict {
        let ways = self.ways_of_entry(entry);
        // Something earlier may have changed what it reads: it may pass or not.
        if ways.iter().any(|way| may_change.is_read_by(way)) {
            return Verdict::Possible;
        }
        let proven_by = entry.ways_of_move.and_then(|index| {
            let came_out = self.measurements.moves.get(index as usize) == Some(&RehearsedMove::CameOut);
            self.moves.get(index as usize).filter(|_| came_out)
        });
        let standing_free = proven_by.map_or(0, |profile| self.ways_made_standing_free(profile).count());
        let mut verdict = if entry.more_ways_than_kept {
            Verdict::Possible
        } else {
            Verdict::False
        };
        for way in ways {
            let proven = proven_by.is_some_and(|profile| witness_proves(way, profile, standing_free));
            match self.way_verdict(way, from, proven, control) {
                Verdict::Passes => verdict = Verdict::Passes,
                Verdict::Possible if verdict == Verdict::False => verdict = Verdict::Possible,
                _ => {}
            }
        }
        // A change of state to where no move of the catalog is, or to where nobody can tell,
        // is never taken to be what comes out for sure.
        let told = !entry.changes_state || entry.destination.is_some();
        if verdict == Verdict::Passes && !told {
            Verdict::Possible
        } else {
            verdict
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_states::{DistanceMeasure, StateTypes};

    use super::*;
    use crate::press_entries_tests::{catalog_of_many_kinds, places_read_from};

    /// Every way of changing what an entry reads, alone and together.
    fn every_change() -> impl Iterator<Item = MayChange> {
        (0u32..1 << 5).map(|which| {
            let has = |part: u32| which & (1 << part) != 0;
            MayChange {
                changes: Changes {
                    state: has(0),
                    control: has(1),
                    power: has(2),
                    position: has(3),
                },
                state_number: has(4),
            }
        })
    }

    #[test]
    fn an_entry_comes_to_what_it_came_to_its_ways_asked_one_by_one() {
        let catalog = catalog_of_many_kinds();
        let mut compared = 0;
        for entry in &catalog.press_entries {
            assert_eq!(entry.ways_read, WaysRead::of(catalog.ways_of_entry(entry)));
            for from in places_read_from() {
                for may_change in every_change() {
                    for control in [true, false] {
                        assert_eq!(
                            catalog.verdict(entry, &from, may_change, control),
                            catalog.verdict_as_it_was(entry, &from, may_change, control),
                            "{entry:?} from {from:?} after {may_change:?} with control {control}"
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert!(compared > 100_000, "{compared} verdicts compared");
    }

    /// What nothing changes is read by no way, whatever the way reads: so a verdict needn't
    /// ask each way of an entry when nothing earlier may change anything.
    #[test]
    fn nothing_changed_is_read_by_no_way() {
        // Each of the eleven things a way can read, there or not.
        let readings = 11;
        for which in 0u32..1 << readings {
            let reads = |reading: u32| which & (1 << reading) != 0;
            let way = MoveWay {
                state_types: if reads(0) { StateTypes::ALL } else { StateTypes::NONE },
                control: reads(1).then_some(true),
                least_power: i32::from(reads(2)),
                first_range: 0,
                allowed_count: u16::from(reads(3)),
                refused_count: u16::from(reads(4)),
                after_contact: false,
                least_time: i32::from(reads(5)),
                opponent_within: reads(6).then_some(0),
                opponent_beyond: reads(7).then_some(0),
                distance_measure: DistanceMeasure::BetweenBodies,
                unproven: false,
                power_unread: reads(8),
                unread_without_control: reads(9),
                asks_of_the_opponents_state: reads(10),
                asks_what_kind_of_fight: false,
                // Neither is asked of a change: what the opponent's screen hides, and a condition
                // only the fight answers.
                reads_the_opponents_unseen: false,
                condition: None,
            };
            assert!(!MayChange::NOTHING.is_read_by(&way), "{way:?}");
        }
    }
}
