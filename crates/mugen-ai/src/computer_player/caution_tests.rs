//! What a computer player charges to its allowance for caution: the ticks its player is free
//! and holds an idle option chosen with no response needed now, thinking of attacking. Counted
//! together across changes of stance and what is between them, freed as the fight goes on,
//! and never charged for a response needed now or in a spell of hesitation, which is counted
//! apart.

use mugen_expressions::{MoveType, StateType};

use super::*;
use crate::test_character::{catalog, move_to, PUNCH_STATE};
use crate::{CAUTION_ALLOWANCE_TICKS, CAUTION_WINDOW_TICKS, HIGHEST_LEVEL};

/// Its player free on the ground.
fn free() -> OwnSight {
    OwnSight {
        control: true,
        body: BodySight {
            state_type: StateType::Standing,
            in_own_states: true,
            ..BodySight::default()
        },
        ..OwnSight::default()
    }
}

/// What a decision is set about from: its player free.
fn read() -> Read<'static> {
    Read {
        situation: Situation {
            me: free(),
            ..Situation::default()
        },
        context: TacticalContext::default(),
        against: EnemyIdentity::NOBODY,
        their_stand: None,
        my_brief: &NO_BRIEF,
        their_brief: &NO_BRIEF,
    }
}

fn decision(action: Action, needed_now: bool) -> Decision {
    Decision {
        plan: Plan {
            action,
            ..Plan::default()
        },
        caution: CautionNote {
            needed_now,
            ..CautionNote::default()
        },
        ..Decision::default()
    }
}

/// Sets `action` about as decided with or without a response needed now, and holds it for
/// `ticks` fought ticks.
fn hold(player: &mut ComputerPlayer, mine: &MoveCatalog, action: Action, needed_now: bool, ticks: u32) {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    player.set_about(decision(action, needed_now), &read(), mine, difficulty, false);
    for _ in 0..ticks {
        player.count_caution(&free(), mine);
    }
}

#[test]
fn caution_is_charged_across_changes_of_stance_and_an_attack_between_and_freed_as_the_fight_goes_on() {
    let mine = catalog();
    let punch = Action::Move(move_to(&mine, PUNCH_STATE));
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
    let piece = CAUTION_ALLOWANCE_TICKS / 3;
    hold(&mut player, &mine, Action::GuardBack, false, piece);
    hold(&mut player, &mine, Action::GuardLow, false, piece);
    // One attack between: not charged, and nothing begins again.
    hold(&mut player, &mine, punch, false, piece);
    assert_eq!(player.counters.caution_ticks, 2 * piece);
    assert!(!player.caution.is_spent());
    hold(&mut player, &mine, Action::Wait, false, piece);
    assert!(player.caution.is_spent());
    assert_eq!(player.counters.caution_ticks, CAUTION_ALLOWANCE_TICKS);
    // Fighting on frees it, whatever its player does meanwhile.
    hold(&mut player, &mine, punch, false, CAUTION_WINDOW_TICKS);
    assert!(!player.caution.is_spent());
    assert_eq!(player.caution.spent_ticks(), 0);
}

#[test]
fn a_response_needed_now_and_a_player_that_can_do_nothing_are_never_charged() {
    let mine = catalog();
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
    hold(&mut player, &mine, Action::GuardBack, true, 2 * CAUTION_ALLOWANCE_TICKS);
    assert_eq!(player.counters.caution_ticks, 0);
    assert!(!player.caution.is_spent());
    // Chosen with nothing needed now, but held in a guarded hit's pushback: not free.
    hold(&mut player, &mine, Action::GuardBack, false, 0);
    let mut pushed = free();
    pushed.control = false;
    pushed.body.move_type = MoveType::BeingHit;
    for _ in 0..CAUTION_ALLOWANCE_TICKS {
        player.count_caution(&pushed, &mine);
    }
    assert_eq!(player.counters.caution_ticks, 0);
}

/// Sets `action` about as decided with the allowance spent and nothing engaging left, so that
/// idle options were weighed after all, and holds it for `ticks` fought ticks.
fn hold_forced(player: &mut ComputerPlayer, mine: &MoveCatalog, action: Action, ticks: u32) {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let forced = Decision {
        caution: CautionNote {
            spent: true,
            nothing_engaging: Some(NothingEngaging::WithinReach),
            ..CautionNote::default()
        },
        ..decision(action, false)
    };
    player.set_about(forced, &read(), mine, difficulty, false);
    for _ in 0..ticks {
        player.count_caution(&free(), mine);
    }
}

#[test]
fn idle_weighed_only_because_nothing_engaging_was_left_is_not_charged_and_ages_out_what_was() {
    let mine = catalog();
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
    let piece = CAUTION_ALLOWANCE_TICKS / 2;
    hold(&mut player, &mine, Action::GuardBack, false, piece);
    let charged = player.caution.spent_ticks();
    assert_eq!(charged, piece);
    // A long spell of forced waiting: counted apart, never charged, and the window ages.
    hold_forced(&mut player, &mine, Action::Wait, 2 * CAUTION_WINDOW_TICKS);
    assert_eq!(player.counters.relief_ticks, 2 * CAUTION_WINDOW_TICKS);
    assert_eq!(player.counters.caution_ticks, piece);
    assert_eq!(player.caution.spent_ticks(), 0, "what was charged before has aged out");
    assert!(!player.caution.is_spent(), "not spent because of it");
    // A pause chosen afterwards is charged as ever.
    hold(&mut player, &mine, Action::GuardLow, false, 1);
    assert_eq!(player.caution.spent_ticks(), 1);
    assert_eq!(player.counters.caution_ticks, piece + 1);
}

#[test]
fn a_spell_of_hesitation_charges_nothing_and_is_counted_apart() {
    let mine = catalog();
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
    player.willingness = Willingness::thinking_of(false, true);
    hold(&mut player, &mine, Action::Wait, false, CAUTION_ALLOWANCE_TICKS);
    assert_eq!(player.counters.caution_ticks, 0);
    assert_eq!(player.counters.hesitation_ticks, CAUTION_ALLOWANCE_TICKS);
    assert!(!player.caution.is_spent());
}

#[test]
fn what_caution_was_spent_tells_two_players_apart() {
    let mine = catalog();
    let checksum = |player: &ComputerPlayer| {
        let mut folded = Vec::new();
        player.fold(|number| folded.push(number));
        folded
    };
    let mut cautious = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
    let mut attacking = cautious;
    hold(&mut cautious, &mine, Action::GuardBack, false, 1);
    hold(
        &mut attacking,
        &mine,
        Action::Move(move_to(&mine, PUNCH_STATE)),
        false,
        1,
    );
    // The same but for the tick charged and what the plan is charged to.
    attacking.execution = cautious.execution;
    attacking.awaited = cautious.awaited;
    attacking.move_span = cautious.move_span;
    attacking.counters = cautious.counters;
    attacking.notes = cautious.notes;
    attacking.starting = cautious.starting;
    assert_ne!(checksum(&cautious), checksum(&attacking));
    attacking.caution = cautious.caution;
    assert_eq!(checksum(&cautious), checksum(&attacking));
}
