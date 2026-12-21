//! What holds a finisher back: its way is held to what any pressed way is held to, and it is
//! priced only where it was measured to work, in the valuation and in the range its player walks
//! to alike. On a character written here with three finishing moves of one window: two that ask
//! the opponent near, one of them power too, and one that asks no distance at all.

use mugen_characters::{FinishingWindows, MeasuredFinisher, MeasuredWindow, MoveCatalog, MoveMeasurements, Stance};
use mugen_expressions::StateType;

use super::Planner;
use crate::planner_tests::{show, sight, standing_at};
use crate::recent_starts::Rested;
use crate::test_character::{catalog_of_text, move_to, plain_attack_and_action};
use crate::willingness::Willingness;
use crate::{
    CharacterBrief, Commitment, ContactRecord, Difficulty, LifeScale, MoveExperiences, RestedMoves, SeenWindow, Shares,
    Situation, TacticalContext, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// The window both finishing moves name, and their states.
const WINDOW: i32 = 7010;
const FINISHER: i32 = 3000;
const DEAR_FINISHER: i32 = 3001;
const FROM_ANYWHERE: i32 = 3002;
/// The power the dear one asks, and how near both ask the opponent's body to be.
const POWER_ASKED: i32 = 1000;
const NEAR: i32 = 40;
/// How late the hardest level sees, in ticks.
const DELAY: i32 = 15;
/// What was measured of each: pressed this far from the body, its state entered this many
/// ticks after its first button, and the opponent dead this many after that.
const PRESSED_AT: i16 = 20;
const ENTERED_AFTER: u16 = 5;
const DIED_AFTER: u16 = 10;
/// How long the window was measured to hold its fighter.
const HELD_IN_IT: u16 = 151;
/// Where the opponent stands: within the band, well beyond it, and farther than touching.
const NEAR_ENOUGH_AT: i32 = 40;
const FAR_AT: i32 = 200;
const NOT_TOUCHING_AT: i32 = 70;
/// What was measured of a finisher that works only touching.
const TOUCHING: i16 = 0;
/// Where, between the bodies, its band lets the finisher be pressed from, farther than it was
/// pressed from in its rehearsal.
const FAR_IN_THE_BAND: i32 = 35;

const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
time = 1
[Command]
name = \"z\"
command = z
time = 1
[Statedef -1]
[State -1, finisher]
type = ChangeState
value = 3000
triggerall = command = \"x\"
triggerall = p2stateno = 7010
triggerall = p2bodydist x < 40
trigger1 = statetype = S
trigger1 = ctrl
[State -1, dear finisher]
type = ChangeState
value = 3001
triggerall = command = \"y\"
triggerall = p2stateno = 7010
triggerall = p2bodydist x < 40
triggerall = power >= 1000
trigger1 = statetype = S
trigger1 = ctrl
[State -1, from anywhere]
type = ChangeState
value = 3002
triggerall = command = \"z\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
";

/// The character, with `finishers` of its moves, by their states, measured as finishers of the
/// window, pressed from [`PRESSED_AT`].
fn character_finishing_with(finishers: &[i32]) -> MoveCatalog {
    character_finishing_from(finishers, PRESSED_AT)
}

/// The same, pressed from `pressed_at`.
fn character_finishing_from(finishers: &[i32], pressed_at: i16) -> MoveCatalog {
    character_measured(finishers, pressed_at, false)
}

/// The same, pressed from `pressed_at`, and found to fall short of their bands when
/// `falls_short`.
fn character_measured(finishers: &[i32], pressed_at: i16, falls_short: bool) -> MoveCatalog {
    let (finisher, finisher_action) = plain_attack_and_action(FINISHER, 40);
    let (dear, dear_action) = plain_attack_and_action(DEAR_FINISHER, 40);
    let (anywhere, anywhere_action) = plain_attack_and_action(FROM_ANYWHERE, 40);
    let mut catalog = catalog_of_text(
        COMMANDS,
        &format!("{finisher}{dear}{anywhere}"),
        &format!("{finisher_action}{dear_action}{anywhere_action}"),
    );
    let measured: Vec<MeasuredFinisher> = finishers
        .iter()
        .map(|state| MeasuredFinisher {
            move_index: move_to(&catalog, *state),
            way: 0,
            stance: Stance::Standing,
            pressed_at,
            entered_after: ENTERED_AFTER,
            opponent_died_after: Some(DIED_AFTER),
            falls_short_of_its_band: falls_short,
        })
        .collect();
    let windows = FinishingWindows {
        windows: vec![MeasuredWindow {
            state: WINDOW,
            held_in_it: HELD_IN_IT,
            dies_after: HELD_IN_IT + DIED_AFTER,
            first_finisher: 0,
            finisher_count: measured.len() as u16,
        }],
        finishers: measured,
    };
    catalog.take_measurements(MoveMeasurements {
        finishing_windows: windows,
        ..Default::default()
    });
    catalog
}

/// What the player sees: the opponent standing at `at`, held in the window with `ticks_left` of
/// it left, its own player with `power` and in `state_type`.
#[derive(Clone, Copy)]
struct Seeing {
    at: i32,
    ticks_left: i32,
    power: i32,
    state_type: StateType,
}

const NEAR_AND_IN_TIME: Seeing = Seeing {
    at: NEAR_ENOUGH_AT,
    ticks_left: HELD_IN_IT as i32,
    power: 0,
    state_type: StateType::Standing,
};

/// What `weigh` makes of the planner of the hardest level seeing as `seeing` says.
fn with_planner<R>(mine: &MoveCatalog, seeing: Seeing, weigh: impl FnOnce(&Planner) -> R) -> R {
    let mut sight = sight();
    show(&mut sight, standing_at(seeing.at));
    sight.me.power = seeing.power;
    sight.me.body.state_type = seeing.state_type;
    let mut situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        mine,
        &Watched::default(),
    );
    situation.window = Some(SeenWindow {
        state: WINDOW,
        ticks_left: seeing.ticks_left,
    });
    let mut nothing = [0; Commitment::COUNT];
    nothing[Commitment::Nothing.index()] = CERTAIN as u16;
    let difficulty = *Difficulty::of_level(HIGHEST_LEVEL);
    let brief = CharacterBrief::of(mine);
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(true, false, false),
        mine,
        my_brief: &brief,
        their_brief: &brief,
        their_moves: None,
        difficulty: &difficulty,
        experiences: &MoveExperiences::default(),
        contact: &ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(nothing),
        my_life: LifeScale::of(situation.me.life_maximum),
        their_life: LifeScale::of(situation.their_life_maximum),
        cancels_made: 0,
        rotation: 0,
        uses_modes: true,
        rested: &Rested::NOTHING,
        rested_moves: &RestedMoves::NONE,
        willing: Willingness::WHOLE,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    weigh(&planner)
}

/// Whether the move whose state is `state` is set about as a finisher of the window.
fn set_about_as_a_finisher(planner: &Planner, state: i32) -> bool {
    let index = move_to(planner.mine, state);
    let profile = &planner.mine.moves()[index as usize];
    matches!(planner.finishing(index, profile), Some(Some(_)))
}

#[test]
fn within_its_band_and_in_time_a_finisher_is_set_about() {
    let mine = character_finishing_with(&[FINISHER]);
    with_planner(&mine, NEAR_AND_IN_TIME, |planner| {
        assert!(set_about_as_a_finisher(planner, FINISHER));
        assert_eq!(planner.finishing_gap(), None, "nowhere to walk to: it is in reach");
    });
    let far = Seeing {
        at: FAR_AT,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&mine, far, |planner| {
        assert!(!set_about_as_a_finisher(planner, FINISHER));
        assert!(planner.finishing_gap().is_some(), "it walks in for it");
    });
}

#[test]
fn an_expired_window_neither_sets_a_finisher_about_nor_sets_a_range_to_walk_to() {
    let mine = character_finishing_with(&[FINISHER]);
    let expired = Seeing {
        ticks_left: ENTERED_AFTER as i32,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&mine, expired, |planner| {
        assert!(!set_about_as_a_finisher(planner, FINISHER));
    });
    let expired_and_far = Seeing { at: FAR_AT, ..expired };
    with_planner(&mine, expired_and_far, |planner| {
        assert_eq!(planner.finishing_gap(), None);
    });
}

#[test]
fn a_finisher_it_cannot_pay_for_neither_is_set_about_nor_sets_a_range_to_walk_to() {
    let mine = character_finishing_with(&[DEAR_FINISHER]);
    with_planner(&mine, NEAR_AND_IN_TIME, |planner| {
        assert!(!set_about_as_a_finisher(planner, DEAR_FINISHER));
    });
    let far = Seeing {
        at: FAR_AT,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&mine, far, |planner| assert_eq!(planner.finishing_gap(), None));
    let paid = Seeing {
        power: POWER_ASKED,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&mine, paid, |planner| {
        assert!(set_about_as_a_finisher(planner, DEAR_FINISHER));
    });
}

#[test]
fn a_finisher_is_set_about_from_the_ground_only() {
    let mine = character_finishing_with(&[FINISHER]);
    let aloft = Seeing {
        state_type: StateType::Air,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&mine, aloft, |planner| {
        assert!(!set_about_as_a_finisher(planner, FINISHER));
    });
    let aloft_and_far = Seeing { at: FAR_AT, ..aloft };
    with_planner(&mine, aloft_and_far, |planner| {
        assert_eq!(planner.finishing_gap(), None)
    });
}

/// The band both ways ask, for whoever reads the tests against the commands.
#[test]
fn the_ways_ask_what_the_tests_say() {
    let mine = character_finishing_with(&[FINISHER, DEAR_FINISHER]);
    for state in [FINISHER, DEAR_FINISHER] {
        let profile = &mine.moves()[move_to(&mine, state) as usize];
        let way = &mine.ways_of(profile)[0];
        assert_eq!(way.body_within(), Some(NEAR), "{state}");
    }
    let dear = &mine.moves()[move_to(&mine, DEAR_FINISHER) as usize];
    assert_eq!(mine.ways_of(dear)[0].least_power, POWER_ASKED);
}

#[test]
fn a_finisher_asking_no_distance_measured_to_work_only_touching_is_priced_only_touching() {
    let mine = character_finishing_from(&[FROM_ANYWHERE], TOUCHING);
    let farther = Seeing {
        at: NOT_TOUCHING_AT,
        ..NEAR_AND_IN_TIME
    };
    let fronts = with_planner(&mine, farther, |planner| {
        let fronts = planner.situation.me.size.front as i32 + planner.situation.their_front;
        assert!(planner.situation.gap > fronts, "not touching");
        assert!(
            !set_about_as_a_finisher(planner, FROM_ANYWHERE),
            "not where it was measured to work"
        );
        assert_eq!(
            planner.finishing_gap(),
            Some(TOUCHING as i32 + fronts),
            "it walks in to touch"
        );
        fronts
    });
    let touching = Seeing {
        at: TOUCHING as i32 + fronts,
        ..farther
    };
    with_planner(&mine, touching, |planner| {
        assert!(
            set_about_as_a_finisher(planner, FROM_ANYWHERE),
            "touching, it is set about"
        );
        assert_eq!(planner.finishing_gap(), None);
    });
}

#[test]
fn a_finisher_found_to_fall_short_of_its_band_is_priced_only_as_near_as_it_killed_from() {
    let fronts = with_planner(&character_finishing_with(&[FINISHER]), NEAR_AND_IN_TIME, |planner| {
        planner.situation.me.size.front as i32 + planner.situation.their_front
    });
    let far_in_the_band = Seeing {
        at: FAR_IN_THE_BAND + fronts,
        ..NEAR_AND_IN_TIME
    };
    let killed_from_the_far_edge = character_measured(&[FINISHER], PRESSED_AT, false);
    with_planner(&killed_from_the_far_edge, far_in_the_band, |planner| {
        assert!(set_about_as_a_finisher(planner, FINISHER), "it reaches across its band");
    });
    let short = character_measured(&[FINISHER], PRESSED_AT, true);
    with_planner(&short, far_in_the_band, |planner| {
        assert!(
            !set_about_as_a_finisher(planner, FINISHER),
            "farther than it killed from"
        );
        assert_eq!(
            planner.finishing_gap(),
            Some(PRESSED_AT as i32 + fronts),
            "it walks in to where it did"
        );
    });
    let where_it_killed = Seeing {
        at: PRESSED_AT as i32 + fronts,
        ..NEAR_AND_IN_TIME
    };
    with_planner(&short, where_it_killed, |planner| {
        assert!(set_about_as_a_finisher(planner, FINISHER));
        assert_eq!(planner.finishing_gap(), None);
    });
}
