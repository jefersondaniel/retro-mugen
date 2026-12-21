//! [`hold_off_lost_moves`]: what a computer player's hands hold in place of buttons that would
//! start, by themselves, a move its character's rehearsal saw never give its player back.
//!
//! Some files are broken in one move: its state never gives control back and never stops its
//! player's fall, and the player sinks through the floor and is out of the fight until the round
//! ends ([`MoveMeasurements::lost_moves`]), for anyone who enters that move. A computer player
//! never sets about one, but its buttons for other things can make one's commands all the same: a
//! guard let go and held again a few ticks later is back, nothing, back, a back dash on many
//! characters. So the hands read what they are about to hold after what they held lately
//! ([`HeldChanges::read_names`]), by the commands' own reading, and where that would make the
//! commands of a lost move true, they go on holding what they held on the tick before, which
//! presses and lets go of nothing; or, where that makes them true as well, they hold nothing. A
//! guard pressed again is held off for those ticks only: once the first press is too old for the
//! command to read, back is back again. A lost move is read only where its buttons can make it: one
//! made on the ground for buttons pressed there, as a press of the resting rule is
//! ([`Rested::finished_by`]).
//!
//! What is about to be held is read as its player faces now, and turned around as well: the
//! fight turns a player whose opponent has crossed to its back before it reads that tick's
//! buttons, and its hands, which see that opponent late, can't tell the tick. Turned, forward is
//! back, and what was held stays held on its new side, pressing nothing, so a walk in pressed
//! soon after a guard let go is held off as the guard pressed again is, for as long.
//!
//! It is the computer's own hands and nothing else: a person who presses those buttons gets the
//! move. Nothing is decided differently, and a character with no lost move has
//! nothing held off.
//!
//! [`MoveMeasurements::lost_moves`]: mugen_characters::MoveMeasurements::lost_moves
//! [`Rested::finished_by`]: crate::Rested::finished_by

use mugen_characters::MoveCatalog;
use mugen_commands::NamesReading;
use mugen_input::ButtonSet;

use crate::recent_starts::made_where_pressed;
use crate::HeldChanges;

/// What its hands hold on its player's tick `now` in place of `held`, forward and back as its
/// player faces, after `changes`, what they held lately: `held` itself, unless it makes the
/// commands of a lost move of `mine` true on `now`, pressed `in_the_air` or not. Then what they
/// held on the tick before, or nothing, whichever is first to make none true; `held` where both
/// do.
pub(crate) fn hold_off_lost_moves(
    held: ButtonSet,
    changes: &HeldChanges,
    now: u32,
    mine: &MoveCatalog,
    in_the_air: bool,
) -> ButtonSet {
    let measurements = mine.measurements();
    if measurements.lost_moves().next().is_none() {
        return held;
    }
    let starts_one = |candidate: ButtonSet| {
        measurements
            .lost_moves()
            .any(|index| makes_true(mine, index, changes, now, in_the_air, candidate))
    };
    if !starts_one(held) {
        return held;
    }
    [changes.newest(), ButtonSet::EMPTY]
        .into_iter()
        .find(|instead| !starts_one(*instead))
        .unwrap_or(held)
}

/// Whether holding `candidate` on `now`, after `changes`, makes the commands of the move at
/// `index` of `mine` true, pressed `in_the_air` or not, read as its player faces or turned
/// around. Where what they would read back to was pushed out of what the hands keep, any press
/// that may end one of them counts as making them, as it does for commands more than one reading
/// follows step by step ([`NamesReading::is_exact`]). A move that no command of the files names,
/// or that asks more names true at once than one reading follows, isn't read.
fn makes_true(
    mine: &MoveCatalog,
    index: u16,
    changes: &HeldChanges,
    now: u32,
    in_the_air: bool,
    candidate: ButtonSet,
) -> bool {
    let Some(profile) = mine.moves().get(index as usize) else {
        return false;
    };
    let names = mine.command_names_of(index);
    if names.is_empty() || !made_where_pressed(mine, profile, in_the_air) {
        return false;
    }
    let commands = mine.commands();
    // Read as facing left, a set has its left and right swapped.
    let turned = candidate.relative_to_facing(true);
    let facing_left_now = changes.faces_left_now();
    match changes.read_names(commands, names, now) {
        Some(reading) => [(candidate, facing_left_now), (turned, !facing_left_now)]
            .into_iter()
            .any(|(held, facing_left)| {
                let mut then = reading;
                then.turn_to(facing_left);
                then.hold(commands, held)
            }),
        None => NamesReading::new(commands, names).is_some_and(|reading| {
            [candidate, turned]
                .into_iter()
                .any(|held| reading.may_come_true_holding(commands, [held]))
        }),
    }
}

#[cfg(test)]
mod tests {
    use mugen_input::PlayerButton;

    use super::*;
    use crate::test_character::{catalog_with_a_back_dash, move_to, BACK_DASH_STATE};

    const BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
    const NOTHING: ButtonSet = ButtonSet::EMPTY;
    /// For how many ticks each decision is held: guard back, wait, guard back, as traced.
    const DECISION_TICKS: u32 = 5;
    const GUARDED_TICKS: u32 = 4 * DECISION_TICKS;

    /// What the decisions hold on `tick`, counted from 0: a guard, nothing, then a guard again
    /// for as long as the rest.
    fn decided_on(tick: u32) -> ButtonSet {
        if (DECISION_TICKS..2 * DECISION_TICKS).contains(&tick) {
            NOTHING
        } else {
            BACK
        }
    }

    /// What the hands hold, tick by tick, for those decisions of a player of `mine` facing left
    /// or right, standing.
    fn held_by_the_hands(mine: &MoveCatalog, facing_left: bool) -> Vec<ButtonSet> {
        let mut changes = HeldChanges::NONE;
        // Its first tick is 1, as the hands' are.
        (1..=GUARDED_TICKS)
            .map(|tick| {
                changes.faces_now(facing_left);
                let held = hold_off_lost_moves(decided_on(tick - 1), &changes, tick, mine, false);
                changes.held_facing(held, facing_left, tick);
                held
            })
            .collect()
    }

    fn back_dash_comes_true(mine: &MoveCatalog, held: &[ButtonSet]) -> bool {
        let names = mine.command_names_of(move_to(mine, BACK_DASH_STATE));
        assert!(!names.is_empty(), "the back dash has a command");
        mine.commands().first_true(names, held.iter().copied(), 0).is_some()
    }

    #[test]
    fn a_guard_let_go_and_held_again_never_makes_a_back_dash_that_never_ends() {
        let mine = catalog_with_a_back_dash(true);
        let decided: Vec<ButtonSet> = (0..GUARDED_TICKS).map(decided_on).collect();
        assert!(
            back_dash_comes_true(&mine, &decided),
            "as decided, back, nothing, back is the back dash"
        );
        for facing_left in [false, true] {
            let held = held_by_the_hands(&mine, facing_left);
            assert!(!back_dash_comes_true(&mine, &held), "facing left: {facing_left}");
            // Only the second guard is held off, and only until the first is too old to count.
            let first_differing = held.iter().zip(&decided).position(|(held, decided)| held != decided);
            assert_eq!(first_differing, Some(2 * DECISION_TICKS as usize));
            assert_eq!(
                held[..2 * DECISION_TICKS as usize],
                decided[..2 * DECISION_TICKS as usize]
            );
            assert_eq!(held.last(), Some(&BACK), "the guard is held again");
        }
    }

    #[test]
    fn a_back_dash_that_ends_is_not_held_off() {
        let mine = catalog_with_a_back_dash(false);
        assert_eq!(mine.measurements().lost_moves().count(), 0);
        let decided: Vec<ButtonSet> = (0..GUARDED_TICKS).map(decided_on).collect();
        for facing_left in [false, true] {
            assert_eq!(held_by_the_hands(&mine, facing_left), decided);
        }
    }

    #[test]
    fn a_walk_in_soon_after_a_guard_let_go_is_held_off_as_a_turn_reads_it_as_back() {
        const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
        let mine = catalog_with_a_back_dash(true);
        let mut changes = HeldChanges::NONE;
        for tick in 1..2 * DECISION_TICKS {
            changes.held(decided_on(tick - 1), tick);
        }
        let now = 2 * DECISION_TICKS;
        assert_eq!(hold_off_lost_moves(FORWARD, &changes, now, &mine, false), NOTHING);
        let ends = catalog_with_a_back_dash(false);
        assert_eq!(hold_off_lost_moves(FORWARD, &changes, now, &ends, false), FORWARD);
    }

    #[test]
    fn a_back_dash_made_standing_is_not_held_off_in_the_air() {
        let mine = catalog_with_a_back_dash(true);
        let mut changes = HeldChanges::NONE;
        for tick in 1..2 * DECISION_TICKS {
            changes.held(decided_on(tick - 1), tick);
        }
        let now = 2 * DECISION_TICKS;
        assert_eq!(hold_off_lost_moves(BACK, &changes, now, &mine, false), NOTHING);
        assert_eq!(hold_off_lost_moves(BACK, &changes, now, &mine, true), BACK);
    }
}
