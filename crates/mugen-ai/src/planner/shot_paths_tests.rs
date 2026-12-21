//! What its own shot's path says of whether it reaches the opponent: on the test character's
//! fired move, measured to go as each test says, against an opponent standing, lying or seen
//! from the air, on sights written here.

use mugen_characters::{
    AttackMeasurement, Extent, HostileSpan, MoveCatalog, MoveMeasurements, PathThing, PathUse, ShotPath, ThingEnd,
};

use super::{Planner, Preparation, Reach, SURE};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::test_character::{catalog_with_a_shot, move_to, SHOT_STATE};
use crate::willingness::Willingness;
use crate::{
    BodySight, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, Shares, Situation,
    Spot, TacticalContext, Threat, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// The tick of its move the shot first hits on, as its rehearsal saw it, and how fast it goes
/// forward, in game units a tick.
const STARTUP: i32 = 5;
const SPEED: i32 = 6;
/// How far forward of its player it comes out, and how high above where it is launched.
const COMES_OUT_AHEAD: i32 = 20;
const COMES_OUT_HIGH: i32 = 40;
/// Half the width and height of what it hits with.
const HALF_SIZE: i32 = 10;
/// How many ticks of its move it was followed for.
const FOLLOWED_TICKS: i32 = 60;
/// How fast a rising shot climbs, in game units a tick.
const CLIMB: i32 = 3;
/// A body near enough for the rising shot still to meet it, and one far enough for it to pass
/// over, as the gap between the two players' axes.
const NEAR: i32 = 70;
const FAR: i32 = 250;
/// How high a shot fired from the air was launched, in game units above the floor.
const IN_THE_AIR: i32 = 100;
/// The tick of its flight, from when it comes out, that a shot that comes back turns on.
const TURN: i32 = 25;
/// How far either way the players may go: farther than any shot here flies.
const STAGE_EDGE: i32 = 1000;

/// An opponent expected to do nothing.
fn idle() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Nothing.index()] = CERTAIN as u16;
    shares
}

/// Where the middle of what the shot hits with is on `tick`, forward and up from where it was
/// launched, while it is there.
type Course = fn(i32) -> Option<(i32, i32)>;

/// A path of one thing launched `launch_height` above the floor, going as `course` says and
/// ending as `end` says.
fn path(launch_height: i32, end: ThingEnd, course: Course, applies: PathUse) -> ShotPath {
    let mut path = ShotPath::begun(SHOT_STATE, launch_height);
    let thing = path
        .add_thing(PathThing {
            end,
            first_tick: STARTUP,
            start_ahead: COMES_OUT_AHEAD,
            ..PathThing::default()
        })
        .unwrap();
    for tick in STARTUP..FOLLOWED_TICKS {
        if let Some((forward, up)) = course(tick) {
            let area = Extent {
                back: forward - HALF_SIZE,
                front: forward + HALF_SIZE,
                top: -(up + HALF_SIZE),
                bottom: -(up - HALF_SIZE),
            };
            path.see(thing, tick, area);
        }
    }
    path.applies = applies;
    path
}

fn ahead(tick: i32) -> i32 {
    COMES_OUT_AHEAD + (tick - STARTUP) * SPEED
}

fn level(tick: i32) -> Option<(i32, i32)> {
    Some((ahead(tick), COMES_OUT_HIGH))
}

fn rising(tick: i32) -> Option<(i32, i32)> {
    Some((ahead(tick), COMES_OUT_HIGH + (tick - STARTUP) * CLIMB))
}

/// Up to a hundred above where it comes out, and back down, landing some 260 ahead.
fn arcing(tick: i32) -> Option<(i32, i32)> {
    let since = tick - STARTUP;
    let up = COMES_OUT_HIGH + since * (40 - since) / 4;
    (up >= 0).then_some((ahead(tick), up))
}

/// Out high, over anyone standing, and back at the height of a body.
fn returning(tick: i32) -> Option<(i32, i32)> {
    let since = tick - STARTUP;
    let forward = COMES_OUT_AHEAD + SPEED * (TURN - (TURN - since).abs());
    let up = if since < TURN { 100 } else { 30 };
    Some((forward, up))
}

/// The test character's catalog with its shot measured as `path` says.
fn measured(path: ShotPath) -> MoveCatalog {
    let mut catalog = catalog_with_a_shot();
    let first = Extent {
        back: COMES_OUT_AHEAD - HALF_SIZE,
        front: COMES_OUT_AHEAD + HALF_SIZE,
        top: -(COMES_OUT_HIGH + HALF_SIZE),
        bottom: -(COMES_OUT_HIGH - HALF_SIZE),
    };
    let sent = HostileSpan {
        first_tick: STARTUP,
        last_tick: FOLLOWED_TICKS - 1,
        reach_at_first: first,
        reach_farthest: first,
    };
    catalog.take_measurements(MoveMeasurements {
        attacks: vec![AttackMeasurement {
            sent: Some(sent),
            sent_speed: SPEED * crate::MOTION_FRACTION,
            ..AttackMeasurement::entered(SHOT_STATE)
        }],
        paths: vec![path],
        ..MoveMeasurements::default()
    });
    catalog
}

/// What the planner of the hardest level makes of the shot, as `catalog` has it, against an
/// opponent standing `away` from the player's axis, the situation changed as `change` says.
fn reach(catalog: &MoveCatalog, away: i32, change: impl Fn(&mut Situation)) -> Option<Reach> {
    let mut sight = sight();
    sight.left_edge = -STAGE_EDGE;
    sight.right_edge = STAGE_EDGE;
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x: away, y: 0 },
            facing_left: true,
            in_own_states: true,
            ..BodySight::default()
        };
    }
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let nothing_known = MoveCatalog::empty();
    let mut situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &nothing_known,
        &Watched::default(),
    );
    change(&mut situation);
    let brief = CharacterBrief::of(catalog);
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(false, false, false),
        mine: catalog,
        my_brief: &brief,
        their_brief: &brief,
        their_moves: None,
        difficulty,
        experiences: &MoveExperiences::default(),
        contact: &crate::ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(idle()),
        my_life: LifeScale::of(situation.me.life_maximum),
        their_life: LifeScale::of(situation.their_life_maximum),
        cancels_made: 0,
        rotation: 0,
        uses_modes: true,
        rested: &Rested::NOTHING,
        rested_moves: &crate::RestedMoves::NONE,
        willing: Willingness::WHOLE,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    let profile = &catalog.moves()[move_to(catalog, SHOT_STATE) as usize];
    let attack = catalog.attack_of(profile).expect("the shot attacks");
    let way = &catalog.ways_of(profile)[0];
    let mut preparation = Preparation::None;
    planner.reach_from_here(0, attack, way, attack.startup, &mut preparation, &mut None)
}

fn standing(_: &mut Situation) {}

/// Whether the shot reaches as surely as a shot that flies is taken to without a path.
fn surely(reach: Option<Reach>) -> bool {
    reach.is_some_and(|reach| reach.chance == SURE)
}

#[test]
fn a_rising_shot_reaches_a_standing_body_only_where_its_path_has_not_passed_over_it() {
    let catalog = measured(path(0, ThingEnd::Ended, rising, PathUse::TheMovesOwn));
    assert!(surely(reach(&catalog, NEAR, standing)), "near, it meets the body");
    assert_eq!(reach(&catalog, FAR, standing), None, "far, it has passed over");
}

#[test]
fn a_level_shot_reaches_as_before_and_later_by_its_flight() {
    let catalog = measured(path(0, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn));
    for away in [NEAR, FAR] {
        let found = reach(&catalog, away, standing);
        assert!(surely(found), "{away}: {found:?}");
    }
    let near = reach(&catalog, NEAR, standing).unwrap().late_by;
    let far = reach(&catalog, FAR, standing).unwrap().late_by;
    assert!(far > near, "farther is later: {near} and {far}");
}

#[test]
fn an_arcing_shot_meets_a_body_only_where_its_stretches_come_down_to_it() {
    let catalog = measured(path(0, ThingEnd::Ended, arcing, PathUse::TheMovesOwn));
    assert!(surely(reach(&catalog, 50, standing)), "near, it is still low");
    assert_eq!(reach(&catalog, 160, standing), None, "midway, it is high above");
    assert!(surely(reach(&catalog, 270, standing)), "where it comes down");
    assert_eq!(reach(&catalog, 400, standing), None, "past where it ended");
}

#[test]
fn a_shot_that_comes_back_lower_keeps_both_passes() {
    let catalog = measured(path(0, ThingEnd::Ended, returning, PathUse::TheMovesOwn));
    let found = reach(&catalog, 120, standing).expect("it meets the body on its way back");
    assert!(
        found.late_by >= TURN,
        "on its way back, not as it went out over the body: {found:?}"
    );
}

#[test]
fn a_path_not_followed_whole_rejects_nothing_beyond_where_it_was_followed() {
    let catalog = measured(path(0, ThingEnd::Touched, rising, PathUse::TheMovesOwn));
    assert!(surely(reach(&catalog, FAR, standing)), "as without a path");
}

#[test]
fn the_path_of_a_shot_worked_out_in_the_fight_is_not_used() {
    let catalog = measured(path(0, ThingEnd::Ended, rising, PathUse::WorkedOutInTheFight));
    assert!(surely(reach(&catalog, FAR, standing)), "as without a path");
}

#[test]
fn a_body_lying_now_that_will_be_up_when_the_shot_arrives_is_met() {
    let catalog = measured(path(0, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn));
    let lying = |ticks: i32| {
        move |situation: &mut Situation| {
            situation.threat = Threat::Down { ticks };
            situation.their_bottom_up = 0;
            situation.their_top_up = HALF_SIZE;
        }
    };
    // Fired at once, it arrives some thirty ticks later, by when the body is up.
    let up_by_then = reach(&catalog, FAR, lying(STARTUP));
    assert!(surely(up_by_then), "{up_by_then:?}");
}

#[test]
fn a_path_measured_from_the_air_is_set_where_the_shot_is_launched() {
    // A shot that flies level well above the floor, measured launched from that high.
    let catalog = measured(path(IN_THE_AIR, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn));
    let at_height = |height: i32| move |situation: &mut Situation| situation.me.body.spot.y = -height;
    assert_eq!(
        reach(&catalog, NEAR, at_height(IN_THE_AIR)),
        None,
        "as high as it was measured, it passes over the body"
    );
    assert!(
        surely(reach(&catalog, NEAR, at_height(0))),
        "launched near the floor, it comes at the body"
    );
}

#[test]
fn a_shot_that_comes_out_past_the_edge_it_is_removed_at_reaches_nobody() {
    // It comes out farther ahead than the screen's edge and the bound past it, with the player
    // near that edge: gone on its first tick.
    let comes_out_ahead = 90;
    let bound = 40;
    let near_the_edge = |situation: &mut Situation| {
        situation.screen_left = -300;
        situation.screen_right = 30;
    };
    let mut gone = path(0, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn);
    gone.things[0].start_ahead = comes_out_ahead;
    gone.things[0].edge_bound = Some(bound);
    gone.things[0].ends_at_once_out_of_bounds = true;
    assert_eq!(reach(&measured(gone), NEAR, near_the_edge), None);
    let with_room = |situation: &mut Situation| {
        situation.screen_left = -STAGE_EDGE;
        situation.screen_right = STAGE_EDGE;
    };
    assert!(
        surely(reach(&measured(gone), NEAR, with_room)),
        "with room before the edge"
    );
    // One that plays an ending as it is removed may still hit with it, where no path went.
    gone.things[0].ends_at_once_out_of_bounds = false;
    assert!(surely(reach(&measured(gone), NEAR, near_the_edge)), "as without a path");
}

#[test]
fn a_shot_that_comes_out_going_past_the_stage_wall_it_is_removed_at_reaches_nobody() {
    // The screen is as far over as it goes, and the wall is nearer ahead than where the shot
    // comes out and the bound past the wall: the fight removes it on its first tick.
    let comes_out_ahead = 90;
    let bound = 40;
    let mut gone = path(0, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn);
    gone.things[0].start_ahead = comes_out_ahead;
    gone.things[0].edge_bound = Some(2 * bound);
    gone.things[0].stage_bound = Some(bound);
    gone.things[0].goes_forward = true;
    gone.things[0].ends_at_once_out_of_bounds = true;
    let at_the_wall = |situation: &mut Situation| {
        situation.screen_left = -STAGE_EDGE;
        situation.screen_right = 30;
        situation.stage_left = -STAGE_EDGE;
        situation.stage_right = 30;
    };
    assert_eq!(reach(&measured(gone), NEAR, at_the_wall), None);
    // However little of it the rehearsal followed: it is gone on its first tick.
    let mut touched = gone;
    touched.things[0].end = ThingEnd::Touched;
    assert_eq!(reach(&measured(touched), NEAR, at_the_wall), None);
    // Going back toward its player, it isn't removed there.
    gone.things[0].goes_forward = false;
    assert!(surely(reach(&measured(gone), NEAR, at_the_wall)), "not going out");
}

#[test]
fn a_shot_from_a_state_the_fight_turns_its_player_around_in_goes_toward_the_opponent() {
    // The player stands with its back to the opponent and to the wall's near side: as it faces,
    // the shot would come out past the wall, where the fight removes it. Standing, it is turned
    // around before the move begins, and the shot goes at the opponent.
    let comes_out_ahead = 90;
    let bound = 40;
    let mut shot = path(0, ThingEnd::LeftTheScreen, level, PathUse::TheMovesOwn);
    shot.things[0].start_ahead = comes_out_ahead;
    shot.things[0].edge_bound = Some(bound);
    shot.things[0].stage_bound = Some(bound);
    shot.things[0].goes_forward = true;
    shot.things[0].ends_at_once_out_of_bounds = true;
    let back_to_the_wall = |state: i32| {
        move |situation: &mut Situation| {
            situation.me.body.state = state;
            situation.me.body.facing_left = true;
            situation.facing_opponent = false;
            situation.screen_left = -30;
            situation.screen_right = STAGE_EDGE;
            situation.stage_left = -30;
            situation.stage_right = STAGE_EDGE;
        }
    };
    let standing_state = 0;
    let found = reach(&measured(shot), NEAR, back_to_the_wall(standing_state));
    assert!(surely(found), "turned around, it meets the body: {found:?}");
    // In a state the fight leaves it facing as it is, the shot goes out past the wall.
    let attacking_state = 200;
    assert_eq!(reach(&measured(shot), NEAR, back_to_the_wall(attacking_state)), None);
}
