//! Simul, two players a side at once, on state code written here for each rule: where the four
//! start and their `ID`s, shared power, who pushes whom, how a round is won and lost, the life a
//! side starts with, what team triggers and redirections answer, and `affectteam`.
//!
//! Every character is 320 wide in a game 320 wide, so their units are the game's. The stage puts
//! P1 at -70 and P2 at 70, and says nothing of P3 and P4, so they start 25 further out.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::cell;
use mugen_fight::{
    AnnouncementKind, Controller, Facing, FightCharacters, FightData, FightRules, FightScreenDefinition, FightState,
    ProjectilePhase, RootPlayer, RoundPhase, RoundResult, StageScene, StageSceneKind, Teams, SIDE_COUNT,
};
use mugen_geometry::{GameVector, Size};
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// Longer than anything here takes.
const PATIENCE: usize = 1200;
const FULL_LIFE: i32 = 1000;
/// The first `ID` after the stock 56 helpers'.
const FIRST_ROOT_ID: i32 = 56;
/// What the computer plays a partner at.
const COMPUTER: Controller = Controller::Computer { level: 4 };

/// The characters' slots in a fight of two against two, in the order they are made.
const P1: usize = 0;
const P3: usize = 1;
const P2: usize = 2;
const P4: usize = 3;

/// The fight's characters, by index.
const FIRST: usize = 0;
const SECOND: usize = 1;
const THIRD: usize = 2;
const FOURTH: usize = 3;
const NAMES: [&str; 4] = ["First", "Second", "Third", "Fourth"];

const STAGE: &str = "\
[Camera]
boundleft = -100
boundright = 100
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
";

/// Rounds that start at once, with wins announced long enough to be seen.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
win.font = 1,0
win.text = \"%s Wins\"
win.displaytime = 60
win2.font = 1,0
win2.text = \"%s and %s Win\"
win2.displaytime = 60
";

fn constants(power: i32) -> String {
    format!(
        "\
[Data]
life = 1000
power = {power}
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
[Size]
ground.back = 15
ground.front = 16
air.back = 12
air.front = 12
height = 60
[Velocity]
walk.fwd = 0
walk.back = 0
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
"
    )
}

/// A body from -10 to 10, an attack whose fist reaches from 0 to 60 in front, and a projectile.
const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -50, 60, -30
0,0, 0,0, -1
[Begin Action 500]
Clsn2: 1
 Clsn2[0] = -6, -6, 6, 6
Clsn1: 1
 Clsn1[0] = -6, -6, 6, 6
0,0, 0,0, -1
[Begin Action 501]
0,0, 0,0, 4
";

/// Standing, being hit, and knocked out: lying down at once.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
anim = 0
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 5000]
type = S
movetype = H
[State 5000, 1]
type = Null
trigger1 = 0
[Statedef 5030]
type = L
movetype = H
physics = N
[State 5030, 1]
type = ChangeState
trigger1 = 1
value = 5150
[Statedef 5150]
type = L
movetype = H
physics = N
ctrl = 0
[State 5150, 1]
type = Null
trigger1 = 0
";

fn character(name: &str, states: &str, power: i32) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::default(), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [states, COMMON] {
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(&constants(power));
    let mut data = CharacterData::new(
        Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap();
    data.name = name.to_string();
    data
}

/// Up to four characters on a stage, each side's leader played by its person and a partner by
/// whom `partners` says.
struct Teamed {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    characters: Vec<CharacterData>,
    teams: Teams,
}

impl Teamed {
    /// Characters by index, with their states, and their sides' partners, if any.
    fn new(states: [&str; 4], partners: [Option<Controller>; SIDE_COUNT]) -> Self {
        Self::with_powers(states, [3000; 4], partners)
    }

    fn with_powers(states: [&str; 4], powers: [i32; 4], partners: [Option<Controller>; SIDE_COUNT]) -> Self {
        let mut roots = Vec::new();
        for (side, partner) in partners.into_iter().enumerate() {
            roots.push(RootPlayer::alone_on(side));
            if let Some(controller) = partner {
                roots.push(RootPlayer::partner_on(side, side + SIDE_COUNT, controller));
            }
        }
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(ROUND)),
            characters: (0..4)
                .map(|index| character(NAMES[index], states[index], powers[index]))
                .collect(),
            teams: Teams::new(&roots),
        }
    }

    /// Two against two, the partners played by the computer.
    fn two_against_two(states: [&str; 4]) -> Self {
        Self::new(states, [Some(COMPUTER); SIDE_COUNT])
    }

    fn data(&self) -> FightData<'_> {
        FightData {
            characters: FightCharacters::new(self.characters.iter()),
            teams: self.teams,
            ..FightData::versus(
                &self.stage,
                &self.fight_screen,
                [&self.characters[FIRST], &self.characters[SECOND]],
                Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
            )
        }
    }

    fn start(&self) -> FightState {
        FightState::new(self.data(), Random::new(1), 99)
    }

    fn start_with(&self, rules: FightRules) -> FightState {
        self.start().with_rules(self.data(), rules)
    }

    /// A match whose rounds last `round_time` counts of the timer.
    fn start_timed(&self, round_time: i32) -> FightState {
        FightState::new(self.data(), Random::new(1), round_time)
    }

    fn until(&self, state: &mut FightState, what: &str, done: impl Fn(&FightState) -> bool) {
        for _ in 0..PATIENCE {
            state.tick(&self.data(), NOTHING);
            if done(state) {
                return;
            }
        }
        panic!("never {what}");
    }

    fn until_fighting(&self, state: &mut FightState) {
        self.until(state, "fighting", |state| {
            state.round.fight_ticks().is_some_and(|ticks| ticks > 1)
        });
    }

    fn ticks(&self, state: &mut FightState, count: usize) {
        for _ in 0..count {
            state.tick(&self.data(), NOTHING);
        }
    }
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

fn set_var(state: &mut FightState, slot: usize, index: usize, value: i32) {
    state.players[slot].cells[cell::FIRST_VARIABLE + index] = value;
}

/// Knocks out the player in `slot`, as having no life does on its next tick.
fn knock_out(state: &mut FightState, slot: usize) {
    state.players[slot].cells[cell::LIFE] = 0;
}

/// Stands and does nothing else.
const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

#[test]
fn four_start_where_their_player_numbers_say_with_ids_in_the_order_they_are_made() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let state = fight.start();
    let start = |slot: usize| (state.players[slot].position.x, state.players[slot].facing);
    assert_eq!(start(P1), (-70.0, Facing::Right));
    assert_eq!(start(P3), (-95.0, Facing::Right), "25 behind P1");
    assert_eq!(start(P2), (70.0, Facing::Left));
    assert_eq!(start(P4), (95.0, Facing::Left), "25 behind P2");
    let ids: Vec<i32> = (0..4).map(|slot| state.players[slot].cells[cell::ID]).collect();
    assert_eq!(
        ids,
        [FIRST_ROOT_ID, FIRST_ROOT_ID + 1, FIRST_ROOT_ID + 2, FIRST_ROOT_ID + 3]
    );
    let sides: Vec<i32> = (0..4).map(|slot| state.players[slot].cells[cell::TEAM_SIDE]).collect();
    assert_eq!(sides, [1, 1, 2, 2]);
    assert_eq!(state.players[P3].character, THIRD);
    assert_eq!(state.players[P4].character, FOURTH);
}

#[test]
fn one_against_two_numbers_p4_after_p2() {
    let fight = Teamed::new([STANDS; 4], [None, Some(COMPUTER)]);
    let state = fight.start();
    let numbers: Vec<usize> = state
        .players
        .roots()
        .iter()
        .map(|player| player.player_number)
        .collect();
    assert_eq!(numbers, [1, 2, 4]);
    let ids: Vec<i32> = state
        .players
        .roots()
        .iter()
        .map(|player| player.cells[cell::ID])
        .collect();
    assert_eq!(ids, [FIRST_ROOT_ID, FIRST_ROOT_ID + 1, FIRST_ROOT_ID + 2]);
}

#[test]
fn partners_share_their_leaders_power() {
    const GAINS: &str = "\
[Statedef -1]
[State -1, gain]
type = PowerAdd
trigger1 = RoundState = 2 && Var(0) = 0
value = 500
[State -1, gained]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
[State -1, sees]
type = VarSet
trigger1 = 1
v = 1
value = PowerMax
";
    // The partner's own character could hold less power: the side's is its leader's.
    let fight = Teamed::with_powers(
        [STANDS, STANDS, GAINS, STANDS],
        [3000, 3000, 1000, 2000],
        [Some(COMPUTER); SIDE_COUNT],
    );
    let mut state = fight.start();
    fight.until(&mut state, "gaining", |state| var(state, P3, 0) == 1);
    fight.ticks(&mut state, 2);
    assert_eq!(state.players[P1].power(), 500, "what P3 gains is its leader's");
    assert_eq!(state.players[P3].power(), 500);
    assert_eq!(state.players[P3].power_maximum(), 3000);
    assert_eq!(var(&state, P3, 1), 3000, "PowerMax answers the leader's");
    assert_eq!(state.players[P2].power(), 0, "the other side's is its own");
    assert_eq!(state.players[P4].power_maximum(), 3000, "P2's, not its own 2000");
}

#[test]
fn partners_pass_through_each_other_and_push_their_opponents() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P1].position = GameVector::new(0.0, 0.0);
    state.players[P3].position = GameVector::new(0.0, 0.0);
    fight.ticks(&mut state, 1);
    assert_eq!(state.players[P1].position.x, 0.0, "partners don't push each other");
    assert_eq!(state.players[P3].position.x, 0.0);
    state.players[P3].position = GameVector::new(-95.0, 0.0);
    state.players[P2].position = GameVector::new(0.0, 0.0);
    fight.ticks(&mut state, 1);
    assert!(state.players[P1].position.x < 0.0, "opponents do");
    assert!(state.players[P2].position.x > 0.0);
}

/// Follows Ikemen-GO: pairs of opponents push one pair after the other, each from where the
/// pairs before left them, the pair with the lowest `ID` first, then by the other's `ID`. Here P1
/// and P2 overlap by 22 and move 11 each; then P3 and P2, where P2 now is, overlap by 16 and move
/// 8 each. The other way round, P3 and P2 would push first, by 13.5 each, and leave P1's and P2's
/// boxes apart.
#[test]
fn opponents_push_pair_after_pair_in_the_order_of_their_ids() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    for (slot, x) in [(P1, 0.0), (P3, 5.0), (P2, 10.0)] {
        state.players[slot].position = GameVector::new(x, 0.0);
    }
    fight.ticks(&mut state, 1);
    let x = |slot: usize| state.players[slot].position.x;
    assert_eq!([x(P1), x(P3), x(P2)], [-11.0, -3.0, 29.0]);
}

#[test]
fn a_knocked_out_partner_stops_pushing_and_lying_leaves_the_screen_and_the_camera() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P3);
    fight.until(&mut state, "lying knocked out", |state| {
        state.players[P3].state_number() == 5150 && state.players[P3].time() > 1
    });
    let partner = &state.players[P3];
    assert!(!partner.pushes_players, "it pushes no one");
    assert!(!partner.stays_on_screen && !partner.moves_camera_x && !partner.moves_camera_y);
    let standing = &state.players[P1];
    assert!(
        standing.pushes_players && standing.stays_on_screen,
        "its partner standing is as it was"
    );
}

#[test]
fn a_side_alone_knocked_out_keeps_pushing() {
    let fight = Teamed::new([STANDS; 4], [None, None]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let second = 1;
    knock_out(&mut state, second);
    fight.until(&mut state, "lying knocked out", |state| {
        state.players[second].state_number() == 5150 && state.players[second].time() > 1
    });
    let alone = &state.players[second];
    assert!(alone.pushes_players && alone.stays_on_screen && alone.moves_camera_x);
}

/// Who won the round, once it is decided.
fn round_winner(state: &FightState) -> Option<Option<usize>> {
    state.round.result().map(RoundResult::winner)
}

/// The rules with a side that loses once a member a person plays is knocked out, which Ikemen-GO
/// has unless told otherwise, or with every member to knock out.
fn knock_out_rules(partner_keeps_fighting: bool) -> FightRules {
    FightRules {
        ai_partner_keeps_fighting: partner_keeps_fighting,
        ..FightRules::default()
    }
}

/// Plays on from `slots` being knocked out to where the round would be decided.
fn knock_out_and_see(fight: &Teamed, state: &mut FightState, slots: &[usize]) -> Option<Option<usize>> {
    for slot in slots {
        knock_out(state, *slot);
    }
    fight.ticks(state, 2);
    round_winner(state)
}

/// Follows Ikemen-GO: a side loses once the member its person plays is knocked out, though its
/// computer partner still stands; the partner's knockout alone loses nothing.
#[test]
fn a_person_whose_computer_partner_stands_loses_when_knocked_out() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start_with(knock_out_rules(false));
    fight.until_fighting(&mut state);
    assert_eq!(knock_out_and_see(&fight, &mut state, &[P1]), Some(Some(1)));
    let result = state.round.result();
    assert!(matches!(result, Some(RoundResult::KnockOut { .. })), "{result:?}");
    assert_eq!(state.players[P3].cells[cell::ALIVE], 1, "with its partner standing");

    let mut state = fight.start_with(knock_out_rules(false));
    fight.until_fighting(&mut state);
    assert_eq!(
        knock_out_and_see(&fight, &mut state, &[P3]),
        None,
        "the computer partner alone"
    );
    assert_eq!(state.round.phase(), RoundPhase::Fight);
}

/// With the rule the other way, the computer partner fights on for its knocked out person, and
/// the side loses once both are down.
#[test]
fn with_the_rule_the_other_way_the_computer_partner_fights_on() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start_with(knock_out_rules(true));
    fight.until_fighting(&mut state);
    assert_eq!(
        knock_out_and_see(&fight, &mut state, &[P1]),
        None,
        "its partner fights on"
    );
    assert_eq!(state.round.phase(), RoundPhase::Fight);
    assert_eq!(state.players[P3].cells[cell::ALIVE], 1);
    assert_eq!(knock_out_and_see(&fight, &mut state, &[P3]), Some(Some(1)), "both down");
}

/// Two people a side, against the computer's two.
fn two_people() -> Teamed {
    let mut fight = Teamed::two_against_two([STANDS; 4]);
    fight.teams = Teams::new(&[
        RootPlayer::alone_on(0),
        RootPlayer::partner_on(0, THIRD, Controller::Person { input: 1 }),
        RootPlayer {
            controller: COMPUTER,
            ..RootPlayer::alone_on(1)
        },
        RootPlayer::partner_on(1, FOURTH, COMPUTER),
    ]);
    fight
}

/// Follows Ikemen-GO: under the rule that loses a side its person's knockout, a side of two
/// people loses with the first of them knocked out; the other way, with both.
#[test]
fn a_side_of_two_people_loses_as_the_rule_says() {
    let fight = two_people();
    let mut state = fight.start_with(knock_out_rules(false));
    fight.until_fighting(&mut state);
    assert_eq!(
        knock_out_and_see(&fight, &mut state, &[P3]),
        Some(Some(1)),
        "the partner's person"
    );

    let mut state = fight.start_with(knock_out_rules(true));
    fight.until_fighting(&mut state);
    assert_eq!(knock_out_and_see(&fight, &mut state, &[P3]), None, "one of two");
    assert_eq!(knock_out_and_see(&fight, &mut state, &[P1]), Some(Some(1)), "both");
}

#[test]
fn both_sides_knocked_out_at_once_is_a_draw() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P1);
    knock_out(&mut state, P2);
    fight.ticks(&mut state, 2);
    let result = state.round.result().unwrap();
    assert_eq!(result, RoundResult::DoubleKnockOut);
}

/// As between two players: until the round is counted, the winning side's person falling too makes it
/// a draw, under the rule that loses a side its person's knockout.
#[test]
fn a_winning_sides_person_knocked_out_before_the_count_makes_a_draw() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start_with(knock_out_rules(false));
    fight.until_fighting(&mut state);
    assert_eq!(knock_out_and_see(&fight, &mut state, &[P2, P4]), Some(Some(0)));
    knock_out(&mut state, P1);
    fight.until(&mut state, "the round counted", |state| state.round.wins().is_some());
    assert_eq!(state.round.result(), Some(RoundResult::DoubleKnockOut));
    assert_eq!(state.players[P3].cells[cell::ALIVE], 1, "with its partner standing");
}

/// Short rounds, in counts of the timer.
const SHORT_ROUND: i32 = 1;

/// The result of a round of two against two that runs out of time with each of P1, P3, P2 and
/// P4 at `lives`.
fn time_over_with(lives: [i32; 4]) -> RoundResult {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start_timed(SHORT_ROUND);
    fight.until_fighting(&mut state);
    for (slot, life) in [P1, P3, P2, P4].into_iter().zip(lives) {
        state.players[slot].cells[cell::LIFE] = life;
    }
    fight.until(&mut state, "the time over", |state| state.round.result().is_some());
    state.round.result().unwrap()
}

/// At time over the side whose members have more of their life left, on average, wins, and an
/// equal share is a draw, however it is spread over the members. Follows Ikemen-GO.
#[test]
fn a_time_over_goes_to_the_side_with_more_life_on_average() {
    // 1000 and 200 are 60% on average, 700 and 600 65%: the side with the most of any one loses.
    assert_eq!(
        time_over_with([1000, 200, 700, 600]),
        RoundResult::TimeOver { winner: Some(1) }
    );
    assert_eq!(
        time_over_with([700, 600, 1000, 200]),
        RoundResult::TimeOver { winner: Some(0) }
    );
    assert_eq!(
        time_over_with([900, 300, 600, 600]),
        RoundResult::TimeOver { winner: None },
        "60% each"
    );
}

#[test]
fn a_lone_player_against_two_starts_with_the_life_team_1vs2life_and_life_give() {
    let lives = |partners: [Option<Controller>; SIDE_COUNT], single_against_simul_life: i32, life_percent: i32| {
        let fight = Teamed::new([STANDS; 4], partners);
        let rules = FightRules {
            single_against_simul_life,
            life_percent,
            ..FightRules::default()
        };
        let state = fight.start_with(rules);
        let roots = state.players.root_count();
        (0..roots)
            .map(|slot| state.players[slot].life_maximum())
            .collect::<Vec<_>>()
    };
    // P1 and P3 against P2.
    assert_eq!(lives([Some(COMPUTER), None], 150, 100), [1000, 1000, 1500]);
    assert_eq!(lives([Some(COMPUTER), None], 200, 50), [500, 500, 1000]);
    assert_eq!(lives([Some(COMPUTER); SIDE_COUNT], 150, 100), [1000; 4], "even sides");
    assert_eq!(lives([None, None], 150, 100), [1000, 1000], "one against one");
}

/// Keeps what team triggers answer in `var`s: 0 `NumPartner`, 1 `NumEnemy`, 2 `TeamMode =
/// simul`, 3 `partner,ID`, 4 `enemy(1),ID`, 5 `enemynear,ID`, 6 `enemynear(1),ID`, 7 `P3Name`, 8
/// `P4Name`, 9 whether `enemynear(2)` is no one, 10 `enemy,ID`.
const ASKS: &str = "\
[Statedef -1]
[State -1, 0]
type = VarSet
trigger1 = 1
v = 0
value = NumPartner
[State -1, 1]
type = VarSet
trigger1 = 1
v = 1
value = NumEnemy
[State -1, 2]
type = VarSet
trigger1 = 1
v = 2
value = TeamMode = simul
[State -1, 3]
type = VarSet
trigger1 = 1
v = 3
value = partner,ID
[State -1, 4]
type = VarSet
trigger1 = 1
v = 4
value = enemy(1),ID
[State -1, 5]
type = VarSet
trigger1 = 1
v = 5
value = enemynear,ID
[State -1, 6]
type = VarSet
trigger1 = 1
v = 6
value = enemynear(1),ID
[State -1, 7]
type = VarSet
trigger1 = 1
v = 7
value = P3Name = \"Third\" || P3Name = \"First\"
[State -1, 8]
type = VarSet
trigger1 = 1
v = 8
value = P4Name = \"Fourth\"
[State -1, 9]
type = VarSet
trigger1 = 1
v = 9
value = 1
[State -1, 9 found]
type = VarSet
trigger1 = enemynear(2),ID > 0
v = 9
value = 0
[State -1, 10]
type = VarSet
trigger1 = 1
v = 10
value = enemy,ID
";

#[test]
fn team_triggers_and_redirections_see_partners_and_enemies() {
    let fight = Teamed::two_against_two([ASKS, ASKS, ASKS, STANDS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let (p1, p2, p3, p4) = (FIRST_ROOT_ID, FIRST_ROOT_ID + 2, FIRST_ROOT_ID + 1, FIRST_ROOT_ID + 3);
    let answers = |slot: usize| -> Vec<i32> { (0..=10).map(|index| var(&state, slot, index)).collect() };
    // P1 at -70: P2 at 70 is nearer than P4 at 95, and P2 is its P2, so P4 is its P4.
    assert_eq!(answers(P1), [1, 2, 1, p3, p4, p2, p4, 1, 1, 1, p2]);
    // P3 at -95 sees the same enemies, and P1 as its partner and its P3.
    assert_eq!(answers(P3), [1, 2, 1, p1, p4, p2, p4, 1, 1, 1, p2]);
    // P2 at 70: P1 at -70 is nearer than P3 at -95. Its P3 is P4, whose name isn't asked.
    assert_eq!(answers(P2), [1, 2, 1, p4, p3, p1, p3, 0, 0, 1, p1]);
}

/// Of two enemies as near, the one with the lower `ID`, P2, is the nearer. Follows Ikemen-GO.
#[test]
fn of_two_enemies_as_near_the_one_made_first_is_the_nearer() {
    let fight = Teamed::two_against_two([ASKS, STANDS, ASKS, STANDS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P4].position.x = state.players[P2].position.x;
    fight.ticks(&mut state, 2);
    let (p2, p4) = (FIRST_ROOT_ID + 2, FIRST_ROOT_ID + 3);
    for slot in [P1, P3] {
        assert_eq!((var(&state, slot, 5), var(&state, slot, 6)), (p2, p4), "slot {slot}");
    }
}

/// Keeps in `var`s whether a redirection names someone, as a trigger reading its `ID` passes or
/// not: 0 `enemy(-1)`, 1 `enemynear(-1)`, 2 `enemy(0)` and 3 `enemynear(0)`, each 1 for no one;
/// and in 4 `partner(-1),ID`. A read of no one counts as 0 in a comparison.
const ASKS_NEGATIVE: &str = "\
[Statedef -1]
[State -1, nobody]
type = VarSet
trigger1 = 1
v = 0
value = 1
[State -1, nobody]
type = VarSet
trigger1 = 1
v = 1
value = 1
[State -1, nobody]
type = VarSet
trigger1 = 1
v = 2
value = 1
[State -1, nobody]
type = VarSet
trigger1 = 1
v = 3
value = 1
[State -1, enemy -1]
type = VarSet
trigger1 = enemy(-1),ID > 0
v = 0
value = 0
[State -1, enemynear -1]
type = VarSet
trigger1 = enemynear(-1),ID > 0
v = 1
value = 0
[State -1, enemy 0]
type = VarSet
trigger1 = enemy(0),ID > 0
v = 2
value = 0
[State -1, enemynear 0]
type = VarSet
trigger1 = enemynear(0),ID > 0
v = 3
value = 0
[State -1, partner -1]
type = VarSet
trigger1 = 1
v = 4
value = partner(-1),ID
";

/// `enemy` and `enemynear` with a negative number name no one, so what reads through them gives
/// no value; `partner` with a negative number is the first partner. Follows Ikemen-GO.
#[test]
fn a_negative_enemy_is_no_one_and_a_negative_partner_the_first() {
    let fight = Teamed::two_against_two([ASKS_NEGATIVE, STANDS, STANDS, STANDS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let answers: Vec<i32> = (0..=4).map(|index| var(&state, P1, index)).collect();
    let p3 = FIRST_ROOT_ID + 1;
    assert_eq!(answers, [1, 1, 0, 0, p3]);
}

#[test]
fn a_lone_side_is_single_and_has_no_partner() {
    let fight = Teamed::new([ASKS, ASKS, STANDS, STANDS], [Some(COMPUTER), None]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let lone = state.players.leader_of(1);
    assert_eq!(var(&state, lone, 0), 0, "NumPartner");
    assert_eq!(var(&state, lone, 1), 2, "NumEnemy");
    assert_eq!(var(&state, lone, 2), 0, "TeamMode = simul");
    assert_eq!(var(&state, lone, 3), 0, "partner is no one");
    assert_eq!(var(&state, lone, 7), 0, "no P3");
    assert_eq!(var(&state, P1, 1), 1, "the other side has one");
    assert_eq!(var(&state, P1, 6), 0, "no second near enemy");
}

#[test]
fn a_helper_sees_its_roots_partner() {
    const MAKES: &str = "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = !IsHelper && RoundState = 2 && Var(0) = 0
id = 5
stateno = 1000
[State -1, made]
type = VarSet
trigger1 = !IsHelper && RoundState = 2
v = 0
value = 1
[Statedef 1000]
type = S
anim = 0
[State 1000, partner]
type = VarSet
trigger1 = 1
v = 3
value = partner,ID
[State 1000, count]
type = VarSet
trigger1 = 1
v = 4
value = NumPartner
";
    let fight = Teamed::two_against_two([MAKES, STANDS, STANDS, STANDS]);
    let mut state = fight.start();
    fight.until(&mut state, "a helper", |state| {
        state.players.reach() > 4 && var(state, 4, 3) != 0
    });
    assert_eq!(var(&state, 4, 3), FIRST_ROOT_ID + 1, "P3, not its own root");
    assert_eq!(var(&state, 4, 4), 1);
}

#[test]
fn p2_is_the_nearest_opponent() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    assert_eq!(state.players[P1].opponent, Some(P2));
    state.players[P4].position.x = -20.0;
    fight.ticks(&mut state, 1);
    assert_eq!(state.players[P1].opponent, Some(P4));
    assert_eq!(state.players[P3].opponent, Some(P4));
}

/// An enemy behind counts 30 further in a game 320 wide, so a player between two keeps facing the
/// one ahead until the other is nearer by more than that. Follows Ikemen-GO.
#[test]
fn p2_is_the_one_ahead_until_one_behind_is_nearer_by_more_than_30() {
    let opponent_with_one_behind_at = |behind: f64| {
        let fight = Teamed::two_against_two([STANDS; 4]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        state.players[P1].position.x = 0.0;
        state.players[P2].position.x = 80.0;
        state.players[P4].position.x = -behind;
        fight.ticks(&mut state, 1);
        state.players[P1].opponent
    };
    assert_eq!(opponent_with_one_behind_at(55.0), Some(P2), "nearer by 25");
    assert_eq!(opponent_with_one_behind_at(45.0), Some(P4), "nearer by 35");
}

/// Stands in its attack's action, its box out, reversing as `extra` says.
fn reverses(extra: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, action]
type = ChangeAnim
trigger1 = anim != 200 && StateNo != 900
value = 200
[State -1, reversal]
type = ReversalDef
trigger1 = StateNo != 900
reversal.attr = SCA, NA
p1stateno = 900
{extra}
[Statedef 900]
type = S
ctrl = 0
"
    )
}

/// A `ReversalDef`'s `affectteam` says whose attacks it reverses. Follows Ikemen-GO.
#[test]
fn affectteam_says_whose_attacks_a_reversal_takes() {
    // P1 reverses, and either its partner P3 or its opponent P2 swings at it.
    let reversed = |extra: &str, swinger: usize| {
        let (swinging, reversing) = (swings("affectteam = B"), reverses(extra));
        let fight = Teamed::two_against_two([&reversing, &swinging, &swinging, STANDS]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        state.players[P1].position.x = 0.0;
        state.players[P3].position.x = if swinger == P3 { -20.0 } else { -150.0 };
        state.players[P2].position.x = if swinger == P2 { 20.0 } else { 150.0 };
        set_var(&mut state, swinger, 1, 1);
        fight.ticks(&mut state, 10);
        state.players[P1].state_number() == 900
    };
    let by_either = |extra: &str| [P3, P2].map(|swinger| reversed(extra, swinger));
    assert_eq!(by_either(""), [false, true], "the other side's, by default");
    assert_eq!(by_either("affectteam = F"), [true, false], "its own side's");
    assert_eq!(by_either("affectteam = B"), [true, true]);
}

/// Fires once a projectile that stays where it is made, for each `projid`, `offset` given.
fn places_projectiles(placed: &[(i32, &str)]) -> String {
    let mut states = String::from("[Statedef -1]\n");
    for (id, offset) in placed {
        states += &format!(
            "\
[State -1, place]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = {id}
projanim = 500
projremanim = 501
offset = {offset}
attr = S, NP
damage = 50
"
        );
    }
    states
        + "\
[State -1, placed]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
"
}

/// A projectile that touches two at once meets the nearer first, up and down counting as much as
/// along. Follows Ikemen-GO.
#[test]
fn a_projectile_meets_the_nearer_of_two_first() {
    // P1's is at -10, -30. Of its opponent's, 1 is 2 along and 10 above it, and 2 is 6 along.
    let one = places_projectiles(&[(7, "60, -30")]);
    let two = places_projectiles(&[(1, "78, -40"), (2, "74, -30")]);
    let fight = Teamed::new([&one, &two, STANDS, STANDS], [None, None]);
    let mut state = fight.start();
    fight.until(&mut state, "a projectile cancelled", |state| {
        state.players[0]
            .projectiles
            .iter()
            .any(|projectile| projectile.phase == ProjectilePhase::Cancelled)
    });
    let cancelled: Vec<i32> = state.players[1]
        .projectiles
        .iter()
        .filter(|projectile| projectile.phase == ProjectilePhase::Cancelled)
        .map(|projectile| projectile.id)
        .collect();
    assert_eq!(cancelled, [2]);
}

/// A projectile with `p1stateno` passes a player it touches on the tick its owner is hit, as an
/// attack with one does, and can land on a later tick. Follows Ikemen-GO.
#[test]
fn a_projectile_with_p1stateno_misses_on_the_tick_its_owner_is_hit() {
    const FIRES: &str = "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projanim = 500
projhitanim = 501
velocity = 4, 0
offset = 20, -30
attr = S, NP
damage = 50
p1stateno = 900
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
[Statedef 900]
type = S
ctrl = 0
";
    // P1 fires at P2, and P4, behind P1, swings at it `swing_after` ticks into the fight. Answers
    // the ticks P1 was first hit on and P2 was.
    let hit_on = |swing_after: usize| {
        let swinging = swings("");
        let fight = Teamed::two_against_two([FIRES, STANDS, STANDS, &swinging]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        state.players[P4].position.x = state.players[P1].position.x - 30.0;
        let mut first_hit = [None; 2];
        for tick in 0..120 {
            if tick == swing_after {
                set_var(&mut state, P4, 1, 1);
            }
            fight.ticks(&mut state, 1);
            for (first, slot) in first_hit.iter_mut().zip([P1, P2]) {
                if first.is_none() && state.players[slot].life() < FULL_LIFE {
                    *first = Some(tick);
                }
            }
        }
        first_hit
    };
    const NEVER: usize = 1000;
    let [_, undisturbed] = hit_on(NEVER);
    let lands = undisturbed.expect("the projectile lands");
    let met = (0..=lands)
        .map(hit_on)
        .find(|[owner, _]| *owner == Some(lands))
        .expect("the owner takes a hit that lands on the tick its projectile touches");
    assert!(met[1].is_none_or(|tick| tick > lands), "missed on that tick: {met:?}");
}

/// Swings once `var(1)` is 1, with `affectteam` as `extra` says.
fn swings(extra: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, swing]
type = ChangeState
trigger1 = Var(1) = 1 && StateNo != 200
value = 200
[Statedef 200]
type = S
movetype = A
anim = 200
ctrl = 0
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 50
{extra}
"
    )
}

#[test]
fn affectteam_says_whether_partners_or_opponents_are_hit() {
    let swing = |extra: &str| {
        let swinging = swings(extra);
        let fight = Teamed::two_against_two([STANDS, STANDS, &swinging, STANDS]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        // P3 at -20 facing right reaches P1 at 0 and P2 at 30, with P4 far away.
        state.players[P3].position.x = -20.0;
        state.players[P1].position.x = 0.0;
        state.players[P2].position.x = 30.0;
        set_var(&mut state, P3, 1, 1);
        fight.ticks(&mut state, 10);
        [P1, P2].map(|slot| state.players[slot].life() < FULL_LIFE)
    };
    assert_eq!(swing(""), [false, true], "the other side's, by default");
    assert_eq!(swing("affectteam = E"), [false, true]);
    assert_eq!(swing("affectteam = F"), [true, false], "its own side's");
    assert_eq!(swing("affectteam = B"), [true, true]);
}

#[test]
fn affectteam_says_whom_a_projectile_hits() {
    let fire = |extra: &str| {
        let firing = format!(
            "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projanim = 500
projhitanim = 501
velocity = 4, 0
offset = 20, -30
attr = S, NP
damage = 50
{extra}
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
"
        );
        // P3 at -95 fires through P1 at -70 towards P2 at 70.
        let fight = Teamed::two_against_two([STANDS, STANDS, &firing, STANDS]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        fight.ticks(&mut state, 60);
        [P1, P2].map(|slot| state.players[slot].life() < FULL_LIFE)
    };
    assert_eq!(fire(""), [false, true], "through its partner, to the other side");
    assert_eq!(fire("affectteam = F"), [true, false]);
}

#[test]
fn a_partners_knockout_wins_the_round_with_a_teammate_icon() {
    const KILLS: &str = "\
[Statedef -1]
[State -1, swing]
type = ChangeState
trigger1 = Var(1) = 1 && StateNo != 200
value = 200
[Statedef 200]
type = S
movetype = A
anim = 200
ctrl = 0
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 2000
affectteam = F
";
    // P2's partner knocks P2 out, and side 1 wins: P4 is a computer partner of a person.
    let fight = Teamed::two_against_two([STANDS, STANDS, STANDS, KILLS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P4].position.x = 90.0;
    state.players[P2].position.x = 60.0;
    set_var(&mut state, P4, 1, 1);
    fight.until(&mut state, "a knockout", |state| state.round.result().is_some());
    assert_eq!(state.round.result().unwrap().winner(), Some(0));
    fight.until(&mut state, "a win icon", |state| state.win_shown(0, 0).is_some());
    let won = state.win_shown(0, 0).unwrap();
    assert_eq!(won.icon, mugen_fight::WinIcon::Teammate);
}

#[test]
fn a_side_of_two_wins_together_and_perfect_only_if_both_have_all_their_life() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P3].cells[cell::LIFE] = FULL_LIFE - 1;
    knock_out(&mut state, P2);
    // With `win.time` not written, 0, the winners are announced on the round end's tick after
    // that: before the win poses, which start `over.wintime` into it.
    let team_win = |state: &FightState| {
        state
            .announcements
            .iter()
            .any(|shown| shown.kind == AnnouncementKind::TeamWin(0))
    };
    let mut announced_at = None;
    for _ in 0..PATIENCE {
        state.tick(&fight.data(), NOTHING);
        if announced_at.is_none() && team_win(&state) {
            announced_at = state.round.pose_ticks();
        }
        if state.players[P1].state_number() == 180 {
            break;
        }
    }
    assert_eq!(announced_at, Some(1), "before the win poses");
    assert_eq!(state.players[P1].state_number(), 180, "the win poses");
    assert_eq!(state.players[P3].state_number(), 180, "both winners pose");
    assert_eq!(state.players[P4].state_number(), 170, "the loser still standing too");
    assert_eq!(state.players[P1].cells[cell::WIN], 1);
    assert_eq!(state.players[P1].cells[cell::WIN_PERFECT], 0, "P3 lost a point");
}

#[test]
fn a_perfect_win_of_two() {
    let fight = Teamed::two_against_two([STANDS; 4]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P2);
    fight.until(&mut state, "a win", |state| state.players[P1].cells[cell::WIN] == 1);
    assert_eq!(state.players[P3].cells[cell::WIN_PERFECT], 1);
}

#[test]
fn a_restored_tick_of_four_replays_to_the_same_states() {
    let fight = Teamed::new([STANDS; 4], [Some(COMPUTER), Some(Controller::Computer { level: 8 })]);
    let mut state = fight.start();
    for _ in 0..120 {
        state.tick(&fight.data(), NOTHING);
    }
    let saved = state.clone();
    let mut first_run = Vec::new();
    for _ in 0..90 {
        state.tick(&fight.data(), NOTHING);
        first_run.push(state.clone());
    }
    state.clone_from(&saved);
    for expected in &first_run {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(&state, expected);
    }
}

/// The continue screen's state.
const CONTINUE_STATE: i32 = 5500;

/// Stands, and has the continue screen's state, where it does nothing else either.
const CONTINUES: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
[Statedef 5500]
type = S
[State 5500, 1]
type = Null
trigger1 = 0
";

#[test]
fn a_scene_keeps_the_leader_and_its_partner_as_they_were_in_its_state() {
    // The scene only moves a player to a state its character has.
    let fight = Teamed::two_against_two([CONTINUES, STANDS, CONTINUES, STANDS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P3);
    let as_they_were = [P1, P3].map(|slot| {
        let player = &state.players[slot];
        (player.position, player.facing, player.life())
    });
    state.begin_stage_scene(
        fight.data(),
        StageScene {
            side: 0,
            kind: StageSceneKind::Continue,
        },
    );
    let in_use: Vec<bool> = (0..4).map(|slot| state.players[slot].in_use).collect();
    assert_eq!(
        in_use,
        [true, true, false, false],
        "the other side goes, the partner stays"
    );
    let leader = &state.players[P1];
    let partner = &state.players[P3];
    // The scene changes their states only: each stays where it was, facing as it was, with the
    // life it had, none for the partner knocked out. Follows Ikemen-GO.
    let now = [leader, partner].map(|player| (player.position, player.facing, player.life()));
    assert_eq!(now, as_they_were);
    assert!([leader, partner]
        .iter()
        .all(|player| player.cells[cell::STATE_NUMBER] == CONTINUE_STATE));
    fight.ticks(&mut state, 10);
    assert!(state.players[P3].in_use, "and stays");
}

/// The dizzy state, which the continue screen asks for of a character without its own.
const DIZZY_STATE: i32 = 5300;

/// Stands, and has the dizzy state but not the continue screen's own.
const GETS_DIZZY: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
[Statedef 5300]
type = S
[State 5300, 1]
type = Null
trigger1 = 0
";

#[test]
fn a_continue_scene_takes_the_first_of_its_states_each_character_has() {
    let fight = Teamed::two_against_two([GETS_DIZZY, STANDS, STANDS, STANDS]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let partner_was_in = state.players[P3].cells[cell::STATE_NUMBER];
    state.begin_stage_scene(
        fight.data(),
        StageScene {
            side: 0,
            kind: StageSceneKind::Continue,
        },
    );
    // Follows Ikemen-GO's default motif: 5500, else 5300, else no change.
    assert_eq!(
        state.players[P1].cells[cell::STATE_NUMBER],
        DIZZY_STATE,
        "no 5500: 5300"
    );
    assert_eq!(
        state.players[P3].cells[cell::STATE_NUMBER],
        partner_was_in,
        "with neither, it stays in its state"
    );
}

#[test]
fn leader_and_partner_each_keep_their_own_variables_into_the_next_match() {
    let mut fight = Teamed::two_against_two([STANDS; 4]);
    // From this index on, variables are kept between rounds and matches.
    const FIRST_KEPT: usize = 50;
    for character in &mut fight.characters {
        character.constants.int_persist_index = FIRST_KEPT as i32;
    }
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    set_var(&mut state, P1, FIRST_KEPT, 1);
    set_var(&mut state, P3, FIRST_KEPT, 3);
    set_var(&mut state, P3, 0, 9);
    let kept = state.team_variables(fight.data(), 0);
    let next = fight.start().with_team_variables(fight.data(), 0, kept);
    assert_eq!((var(&next, P1, FIRST_KEPT), var(&next, P3, FIRST_KEPT)), (1, 3));
    assert_eq!(var(&next, P3, 0), 0, "only past the persist index");
    assert_eq!(var(&next, P2, FIRST_KEPT), 0, "the other side starts without");
}

/// Gets up from being hit, to standing, once `var(7)` is 1.
const GETS_UP: &str = "\
[Statedef -1]
[State -1, up]
type = ChangeState
trigger1 = Var(7) = 1 && StateNo = 5000
value = 0
ctrl = 1
";

/// The `ID`s of the targets the player in `slot` holds, lowest first.
fn target_ids(state: &FightState, slot: usize) -> Vec<i32> {
    let mut ids: Vec<i32> = state.players[slot]
        .attack
        .targets
        .iter()
        .map(|target| target.id)
        .collect();
    ids.sort_unstable();
    ids
}

/// One swing hits P2 and P4. Each stops being P1's target once it is no longer being hit,
/// whichever gets up first, and the other stays one. Follows Ikemen-GO.
#[test]
fn each_target_is_let_go_as_it_recovers_whatever_the_order() {
    let (p2, p4) = (FIRST_ROOT_ID + 2, FIRST_ROOT_ID + 3);
    for (first_up, still_hit, still_target) in [(P2, P4, p4), (P4, P2, p2)] {
        let swinging = swings("");
        let fight = Teamed::two_against_two([&swinging, GETS_UP, STANDS, GETS_UP]);
        let mut state = fight.start();
        fight.until_fighting(&mut state);
        // P1 at 0 facing right reaches both, with P3 far behind.
        state.players[P1].position.x = 0.0;
        state.players[P2].position.x = 30.0;
        state.players[P4].position.x = 40.0;
        set_var(&mut state, P1, 1, 1);
        fight.until(&mut state, "both hit", |state| target_ids(state, P1) == [p2, p4]);
        // Out of the swing's reach, so that nothing hits them again.
        state.players[P2].position.x = 120.0;
        state.players[P4].position.x = 130.0;
        set_var(&mut state, first_up, 7, 1);
        fight.until(&mut state, "up", |state| state.players[first_up].state_number() == 0);
        fight.ticks(&mut state, 1);
        assert_eq!(state.players[still_hit].state_number(), 5000, "still being hit");
        assert_eq!(target_ids(&state, P1), [still_target], "slot {first_up} up first");
        set_var(&mut state, still_hit, 7, 1);
        fight.until(&mut state, "up", |state| state.players[still_hit].state_number() == 0);
        fight.ticks(&mut state, 1);
        assert!(target_ids(&state, P1).is_empty(), "both up, slot {first_up} first");
    }
}

/// Counts in `var(1)` the ticks its `P2` triggers answer, and in `var(2)` those `P2Dist` does:
/// bottom counts as 0 in what it is compared with.
const READS_P2: &str = "\
[Statedef -1]
[State -1, life]
type = VarAdd
trigger1 = P2Life >= 0 && P2StateType != A && P2MoveType != A
v = 1
value = 1
[State -1, distance]
type = VarAdd
trigger1 = P2Dist X != 0 || P2BodyDist X != 0
v = 2
value = 1
";

/// With every opponent lying knocked out, a player has no `P2`, and its `P2` triggers answer
/// bottom. Once the round is over, it still turns to the last it fought.
#[test]
fn with_its_opponent_lying_knocked_out_a_player_has_no_p2() {
    // One a side: the second side's player is in slot 1.
    const OPPONENT: usize = 1;
    let fight = Teamed::new([READS_P2, STANDS, STANDS, STANDS], [None, None]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    assert_eq!(state.players[P1].opponent, Some(OPPONENT));
    assert_eq!(var(&state, P1, 1), var(&state, P1, 2), "both answer while it stands");
    knock_out(&mut state, OPPONENT);
    fight.until(&mut state, "lying down", |state| {
        state.players[OPPONENT].state_number() == 5150 && state.players[OPPONENT].time() > 1
    });
    assert_eq!(state.players[P1].opponent, None);
    assert_eq!(state.players[P1].last_opponent.map(|last| last.slot), Some(OPPONENT));
    let (answered, measured) = (var(&state, P1, 1), var(&state, P1, 2));
    fight.ticks(&mut state, 5);
    assert_eq!((var(&state, P1, 1), var(&state, P1, 2)), (answered, measured), "bottom");

    // The round is over, so it turns to the one it fought, now behind it.
    assert_eq!(state.players[P1].facing, mugen_fight::Facing::Right);
    state.players[P1].position.x = state.players[OPPONENT].position.x + 50.0;
    // It turns on the first tick that runs: those the knockout's slow motion holds back leave
    // it as it was.
    assert!(state.round.slow_motion.time > 0, "still slowed");
    for _ in 0..PATIENCE {
        let runs = !state.round.slow_motion.holds_next_tick();
        state.tick(&fight.data(), NOTHING);
        if runs {
            break;
        }
        assert_eq!(state.players[P1].facing, mugen_fight::Facing::Right, "a held tick");
    }
    assert_eq!(state.players[P1].facing, mugen_fight::Facing::Left);
}
