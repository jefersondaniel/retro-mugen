//! Survival's endless computer team, on state code written here for each rule: the next member
//! the fight is given coming in, in its seat, after each round it loses, with its own palette and
//! level and the side's power; the wins each side needs; the life a person's team keeps and gets
//! back, by survival's rules for a team in turns; what team triggers answer; and the results'
//! poses.
//!
//! Every character is 320 wide in a game 320 wide, so their units are the game's.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::cell;
use mugen_fight::{
    round_life_recovery, survival_turns_life, Controller, EndlessMember, FightCharacters, FightData,
    FightScreenDefinition, FightState, RootPlayer, StageScene, StageSceneKind, TeamMember, Teams, ENDLESS_SEATS,
    ENDLESS_WINS_NEEDED, MOST_CHARACTERS, TEAM_LIFE_RECOVERY,
};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// Longer than anything here takes.
const PATIENCE: usize = 900;
const FULL_LIFE: i32 = 1000;
/// The first `ID` after the stock 56 helpers' and the two root players'.
const FIRST_HELPER_ID: i32 = 58;
/// The first after a third root player's.
const FIRST_HELPER_ID_OF_THREE: i32 = 59;
/// A lone person's life against the endless team, which counts as a team: `Team.1VS2Life` of
/// the stock 150 percent.
const LONE_PERSON_LIFE: i32 = FULL_LIFE * 3 / 2;
/// The win pose's state and the lose pose's.
const WIN_POSE: i32 = 180;
const LOSE_POSE: i32 = 170;
/// What the round's time left is in survival, which has no timer.
const NO_TIMER: i32 = -1;
/// Rounds a lone person wins in a row, enough to fill up again.
const WINS_IN_A_ROW: usize = 3;
/// The life a computer member is left with before it wins.
const COMPUTER_HURT_LIFE: i32 = 300;

/// The root slots of a fight of one against one.
const P1: usize = 0;
const P2: usize = 1;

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

/// Rounds that start at once.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
";

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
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
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// Standing, knocked out: lying down at once, and the win and lose poses, with no draw pose.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
anim = 0
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 170]
type = S
ctrl = 0
[State 170, 1]
type = Null
trigger1 = 0
[Statedef 180]
type = S
ctrl = 0
[State 180, 1]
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

/// What every character here runs: it writes what team triggers answer into its variables.
const WATCHES: &str = "\
[Statedef -1]
[State -1, turns]
type = VarSet
trigger1 = 1
v = 0
value = TeamMode = turns
[State -1, rounds]
type = VarSet
trigger1 = 1
v = 1
value = RoundsExisted
[State -1, partners]
type = VarSet
trigger1 = 1
v = 2
value = NumPartner
[State -1, single]
type = VarSet
trigger1 = 1
v = 3
value = TeamMode = single
";

fn character(index: usize) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::default(), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [WATCHES, COMMON] {
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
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
    data.name = format!("Character {index}");
    data
}

/// The computer's member at `level`, in palette `palette` for each of its players.
fn computer_member(level: i32, palette: i32) -> EndlessMember {
    EndlessMember {
        palette_numbers: [palette; 2],
        controllers: [Controller::Computer { level }; 2],
    }
}

/// A fight between the person's team and survival's endless team, on the second side.
struct Survival {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    characters: Vec<CharacterData>,
    teams: Teams,
}

impl Survival {
    /// One person, character 0, against the endless team, characters 1 to 3.
    fn single() -> Self {
        let teams = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer {
                controller: Controller::Computer { level: 1 },
                ..RootPlayer::alone_on(1)
            },
        ]);
        Self::with_teams(teams.with_endless_team(1))
    }

    /// A person's team in turns, of `members` from character 0 on past the endless team's seats,
    /// against the endless team, characters 1 to 3.
    fn turns(members: usize) -> Self {
        let picked: Vec<TeamMember> = (0..members)
            .map(|index| TeamMember {
                character: if index == 0 { 0 } else { ENDLESS_SEATS + index },
                palette_number: 1,
                controller: Controller::Person { input: 0 },
            })
            .collect();
        let teams = Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer {
                controller: Controller::Computer { level: 1 },
                ..RootPlayer::alone_on(1)
            },
        ])
        .with_turns(0, &picked);
        Self::with_teams(teams.with_endless_team(1))
    }

    fn with_teams(teams: Teams) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(ROUND)),
            characters: (0..MOST_CHARACTERS).map(character).collect(),
            teams,
        }
    }

    fn data(&self) -> FightData<'_> {
        FightData {
            characters: FightCharacters::new(self.characters.iter()),
            teams: self.teams,
            ..FightData::versus(
                &self.stage,
                &self.fight_screen,
                [&self.characters[0], &self.characters[1]],
                Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
            )
        }
    }

    fn start(&self) -> FightState {
        FightState::new(self.data(), Random::new(1), -1)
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

    /// Knocks out the players in `slots` once the round is fought, and plays to the next round,
    /// or to the end of the match.
    fn lose_round(&self, state: &mut FightState, slots: &[usize]) {
        self.until_fighting(state);
        for slot in slots {
            state.players[*slot].cells[cell::LIFE] = 0;
        }
        let round = state.score.round_number;
        self.until(state, "the next round", |state| {
            state.score.round_number > round || state.score.is_over()
        });
    }
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

#[test]
fn each_member_beaten_makes_way_for_the_one_given_in_the_next_seat() {
    let fight = Survival::single();
    let mut state = fight.start();
    assert_eq!(state.score.wins_needed, [ENDLESS_WINS_NEEDED, 1]);
    assert_eq!(state.round.time_left, -1, "no time limit");
    assert_eq!(state.endless_team().unwrap().fighting_number, 0);
    fight.until_fighting(&mut state);
    assert_eq!(var(&state, P2, 0), 1, "the computer's team fights in turns");
    assert_eq!(var(&state, P1, 3), 1, "the person's alone");
    state.give_next_member(computer_member(5, 3));
    state.players[P2].cells[cell::POWER] = 600;
    state.players[P2].cells[cell::FIRST_VARIABLE + 9] = 77;
    fight.lose_round(&mut state, &[P2]);
    let next = &state.players[P2];
    assert_eq!(next.character, 2, "the second seat");
    assert_eq!(next.cells[cell::PALETTE_NUMBER], 3);
    assert_eq!(next.controller, Controller::Computer { level: 5 });
    assert_eq!(next.cells[cell::AI_LEVEL], 0, "as a person's player answers");
    assert_eq!(
        next.cells[cell::COMPUTER_LEVEL],
        5,
        "which who asks of its enemy is told"
    );
    assert_eq!(next.cells[cell::ID], FIRST_HELPER_ID);
    assert_eq!(next.power(), 600, "the side's power");
    assert_eq!(next.life(), FULL_LIFE);
    assert_eq!(var(&state, P2, 9), 0, "nothing kept from the one before");
    assert_eq!(state.score.round_number, 2);
    let endless = state.endless_team().unwrap();
    assert_eq!((endless.fighting_number, endless.next), (1, None));
    assert_eq!(state.score.teams[1].fighting_member(), 1);

    for round in 0..ENDLESS_SEATS {
        state.give_next_member(computer_member(6, 1));
        fight.lose_round(&mut state, &[P2]);
        assert_eq!(
            state.players[P2].character,
            1 + (2 + round) % ENDLESS_SEATS,
            "round and round"
        );
    }
    assert_eq!(state.score.wins, [4, 0]);
    assert!(!state.score.is_over(), "the person never wins the match");
    fight.until_fighting(&mut state);
    assert_eq!(var(&state, P2, 1), 0, "a new member hasn't a round behind it");
    fight.lose_round(&mut state, &[P1]);
    assert_eq!(state.score.winner, Some(1), "one round lost ends it");
}

/// A lone person keeps their life from round to round, with the team rules' share back for each
/// round won: with no timer, the whole of it. Follows Ikemen-GO.
#[test]
fn the_person_keeps_their_life_with_what_the_team_rules_give_back() {
    let fight = Survival::single();
    let recovery = round_life_recovery(&fight.teams).expect("team rules");
    assert_eq!(recovery, TEAM_LIFE_RECOVERY);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    let mut life = LONE_PERSON_LIFE / 3;
    state.players[P1].cells[cell::LIFE] = life;
    for win in 1..=WINS_IN_A_ROW {
        state.give_next_member(computer_member(1, 1));
        fight.lose_round(&mut state, &[P2]);
        life = recovery.recovered(life, LONE_PERSON_LIFE, NO_TIMER, 0);
        assert_eq!(state.players[P1].life(), life, "into round {}", win + 1);
    }
    assert_eq!(life, LONE_PERSON_LIFE, "full again");
}

#[test]
fn a_double_knock_out_ends_a_lone_persons_run() {
    let fight = Survival::single();
    let mut state = fight.start();
    fight.lose_round(&mut state, &[P1, P2]);
    // Survival allows no draws: a draw is a win for both at once. Follows Ikemen-GO.
    assert_eq!((state.score.draws, state.score.wins), (0, [1, 1]));
    assert_eq!(state.score.winner, Some(1));
}

/// A person's team in turns shares one lone player's life among its members, and each member
/// that wins gets survival's share of its own back. A computer member that wins gets the team
/// rules' share of its own back too, whatever the person's member started the round with:
/// Ikemen-GO gives it to any side that wins a round of a match with a team in turns.
#[test]
fn a_team_in_turns_shares_its_life_and_the_computer_gets_life_back_too() {
    let fight = Survival::turns(2);
    let mut state = fight.start();
    let member_life = (FULL_LIFE as f32 * survival_turns_life(2)) as i32;
    assert_eq!(state.players[P1].life_maximum(), member_life);
    assert_eq!(state.players[P2].life_maximum(), FULL_LIFE, "the endless team's own");

    fight.until_fighting(&mut state);
    let hurt = member_life / 2;
    state.players[P1].cells[cell::LIFE] = hurt;
    state.give_next_member(computer_member(1, 1));
    fight.lose_round(&mut state, &[P2]);
    let kept = TEAM_LIFE_RECOVERY.recovered(hurt, member_life, NO_TIMER, 0);
    assert_eq!(
        state.players[P1].life(),
        kept,
        "the person's member, with its share back"
    );

    // The person's member starts this round hurt; the computer's wins it, hurt too.
    fight.until_fighting(&mut state);
    state.players[P2].cells[cell::LIFE] = COMPUTER_HURT_LIFE;
    fight.lose_round(&mut state, &[P1]);
    let computer_back = TEAM_LIFE_RECOVERY.recovered(COMPUTER_HURT_LIFE, FULL_LIFE, NO_TIMER, 0);
    assert_eq!(
        state.players[P2].life(),
        computer_back,
        "the computer's, with its share back"
    );
    assert_eq!(state.players[P1].life(), member_life, "the person's next member, whole");
}

#[test]
fn a_simul_pair_comes_in_together() {
    let teams = Teams::new(&[
        RootPlayer::alone_on(0),
        RootPlayer {
            controller: Controller::Computer { level: 1 },
            ..RootPlayer::alone_on(1)
        },
        RootPlayer::partner_on(1, 2, Controller::Computer { level: 1 }),
    ])
    .with_endless_team(1);
    let fight = Survival::with_teams(teams);
    let mut state = fight.start();
    assert_eq!(
        state.players[P1].life_maximum(),
        LONE_PERSON_LIFE,
        "a lone person facing a pair"
    );
    assert_eq!(
        (state.players[1].life_maximum(), state.players[2].life_maximum()),
        (FULL_LIFE, FULL_LIFE),
        "nothing changes the endless team's life"
    );
    let partner = 2;
    state.give_next_member(EndlessMember {
        palette_numbers: [2, 4],
        controllers: [Controller::Computer { level: 3 }; 2],
    });
    fight.lose_round(&mut state, &[P2, partner]);
    assert_eq!((state.players[P2].character, state.players[partner].character), (3, 4));
    assert_eq!(state.players[partner].cells[cell::PALETTE_NUMBER], 4);
    assert_eq!(
        [P2, partner].map(|slot| state.players[slot].cells[cell::ID]),
        [FIRST_HELPER_ID_OF_THREE, FIRST_HELPER_ID_OF_THREE + 1]
    );
}

#[test]
fn the_results_pose_as_winners_or_losers() {
    for (survived, pose) in [(true, WIN_POSE), (false, LOSE_POSE)] {
        let fight = Survival::single();
        let mut state = fight.start();
        fight.lose_round(&mut state, &[P1]);
        let life_at_the_end = state.players[P1].life();
        state.begin_stage_scene(
            fight.data(),
            StageScene {
                side: 0,
                kind: StageSceneKind::SurvivalResults { survived },
            },
        );
        assert!(state.players[P1].in_use && !state.players[P2].in_use);
        // The first pose of the scene's its character has: without a draw pose, 170 for a run
        // that ended. Follows Ikemen-GO's default motif.
        assert_eq!(state.players[P1].state_number(), pose);
        // The scene changes its state only. Follows Ikemen-GO.
        assert_eq!(state.players[P1].life(), life_at_the_end, "the life it ended with");
    }
}

#[test]
fn a_restored_tick_replays_across_a_member_coming_in() {
    let fight = Survival::single();
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.give_next_member(computer_member(4, 2));
    let saved = state.clone();
    let mut first_run = Vec::new();
    state.players[P2].cells[cell::LIFE] = 0;
    let mut replayed = saved.clone();
    replayed.players[P2].cells[cell::LIFE] = 0;
    for _ in 0..PATIENCE {
        state.tick(&fight.data(), NOTHING);
        first_run.push(state.clone());
        if state.score.round_number == 2 {
            break;
        }
    }
    assert_eq!(state.score.round_number, 2);
    for expected in &first_run {
        replayed.tick(&fight.data(), NOTHING);
        assert_eq!(&replayed, expected);
    }
}

#[test]
fn a_survival_fight_keeping_clipboards_has_room_for_them_before_its_characters_come() {
    let survival = Survival::single();
    let rules = mugen_fight::FightRules {
        keeps_clipboards: true,
        ..mugen_fight::FightRules::default()
    };
    let state = survival.start().with_rules(survival.data(), rules);
    // None of the characters known now writes one; a later member's might, mid-fight.
    assert!(state.clipboards.room() >= state.players.len());
}
