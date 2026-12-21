//! The columns of a catalog's ways rule out of a decision only moves it would find no way of
//! from where its player is: the shortlist is the same with them as without, from wherever a
//! test catalog's moves are made.

use mugen_characters::MoveCatalog;
use mugen_expressions::StateType;

use super::slips_tests::with_planner_seeing;
use super::{Planner, Shortlist};
use crate::planner_tests::{show, sight, standing_at};
use crate::recent_starts::Rested;
use crate::test_character::{
    catalog, catalog_with_a_cancel, catalog_with_a_cancel_and_a_pair, catalog_with_a_cancel_on_the_punchs_button,
    catalog_with_a_low_kick, catalog_with_a_release_of_down, catalog_with_a_shot, catalog_with_a_sister,
    catalog_with_a_sweep, catalog_with_a_sweep_left_sooner_on_a_hit, catalog_with_a_throw, catalog_with_an_air_kick,
    catalog_with_an_air_kick_and_motion, catalog_with_an_attack_on_down_held_when, catalog_with_button_motions,
    catalog_with_button_motions_as_cancels, catalog_with_presses_together, catalog_with_twins,
};
use crate::{MoveExperiences, Sight};

/// Every test catalog with moves to weigh.
fn catalogs() -> Vec<MoveCatalog> {
    vec![
        catalog(),
        catalog_with_a_sister(),
        catalog_with_a_cancel(),
        catalog_with_a_cancel_on_the_punchs_button(),
        catalog_with_a_cancel_and_a_pair(),
        catalog_with_presses_together(),
        catalog_with_button_motions(),
        catalog_with_button_motions_as_cancels(),
        catalog_with_a_release_of_down(),
        catalog_with_an_air_kick_and_motion(),
        catalog_with_an_air_kick(),
        catalog_with_a_low_kick(),
        catalog_with_a_sweep(),
        catalog_with_a_sweep_left_sooner_on_a_hit(),
        catalog_with_a_shot(),
        catalog_with_twins(),
        catalog_with_a_throw(),
        // Ways that ask for power, one from control and one after a touch, each its own.
        catalog_with_an_attack_on_down_held_when("trigger1 = ctrl\ntrigger1 = power >= 1000\n"),
        catalog_with_an_attack_on_down_held_when(
            "trigger1 = statetype = S\ntrigger1 = power >= 2500\ntrigger2 = movecontact\ntrigger2 = power >= 500\n",
        ),
    ]
}

/// Where a player of `mine` is seen from: standing, crouching, in the air and lying down, in
/// each state its moves lead to and the one after it, or standing still, with control and
/// without, with no power, a level, a full bar and the power each of its ways asks and one
/// short of it, before its move touched and after, with its opponent near and far.
fn sights_of(mine: &MoveCatalog) -> Vec<Sight> {
    let mut states: Vec<i32> = mine
        .moves()
        .iter()
        .flat_map(|profile| [profile.state, profile.state + 1])
        .collect();
    states.push(0);
    states.sort_unstable();
    states.dedup();
    let mut powers: Vec<i32> = (mine.moves().iter())
        .flat_map(|profile| mine.ways_of(profile))
        .flat_map(|way| [way.least_power - 1, way.least_power])
        .chain([0, 1000, 3000])
        .collect();
    powers.sort_unstable();
    powers.dedup();
    let mut sights = Vec::new();
    for state in states {
        for state_type in [
            StateType::Standing,
            StateType::Crouching,
            StateType::Air,
            StateType::LyingDown,
        ] {
            for control in [true, false] {
                for power in powers.iter().copied() {
                    for move_contact in [false, true] {
                        for apart in [40, 150] {
                            let mut seen = sight();
                            seen.me.body.state = state;
                            seen.me.body.state_type = state_type;
                            seen.me.body.state_time = 20;
                            seen.me.control = control;
                            seen.me.power = power;
                            seen.me.power_maximum = 3000;
                            seen.me.move_contact = move_contact;
                            show(&mut seen, standing_at(apart));
                            sights.push(seen);
                        }
                    }
                }
            }
        }
    }
    sights
}

/// The moves `kept` holds, the most promising first.
fn indices(kept: &Shortlist) -> Vec<u16> {
    kept.most_promising_first().map(|prospect| prospect.index).collect()
}

#[test]
fn the_columns_of_the_ways_rule_out_only_moves_no_way_of_which_is_found() {
    let mut ruled_out = 0;
    let mut weighed = 0;
    for mine in &catalogs() {
        for seen in sights_of(mine) {
            with_planner_seeing(
                mine,
                50,
                &Rested::NOTHING,
                &MoveExperiences::default(),
                &seen,
                |planner| {
                    for cancels_made in [0, planner.difficulty.cancels] {
                        let planner = Planner {
                            cancels_made,
                            ..*planner
                        };
                        let question = planner.way_question_here();
                        let columns = planner.mine.way_columns();
                        for (index, profile) in planner.mine.moves().iter().enumerate() {
                            let first = index - index % mugen_characters::COLUMN_RUN;
                            let may_have = question.map_or(u16::MAX, |question| columns.may_have(&question, first));
                            if may_have >> (index - first) & 1 == 0 {
                                ruled_out += 1;
                                assert_eq!(
                                    planner.prospect(index as u16, profile),
                                    None,
                                    "move {index} ruled out from {:?}",
                                    seen.me
                                );
                            }
                        }
                        let mut with_the_columns = Shortlist::empty();
                        planner.shortlist(&mut with_the_columns);
                        let mut without = Shortlist::empty();
                        planner.shortlist_asking(&mut without, None);
                        assert_eq!(indices(&with_the_columns), indices(&without), "from {:?}", seen.me);
                        let prospects = |kept: &Shortlist| kept.most_promising_first().copied().collect::<Vec<_>>();
                        assert_eq!(prospects(&with_the_columns), prospects(&without));
                        weighed += 1;
                    }
                },
            );
        }
    }
    assert!(
        ruled_out > 10_000,
        "{ruled_out} moves ruled out by the columns in {weighed} decisions"
    );
}
