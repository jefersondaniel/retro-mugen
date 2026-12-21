//! Turns, a team's members fighting one at a time, on state code written here for each rule: the
//! next member coming in after a lost round, the life a side keeps and gets back, draws, the wins
//! each side needs and the life it starts with, the order a person turns, the match's end, and
//! what team triggers answer.
//!
//! Every character is 320 wide in a game 320 wide, so their units are the game's.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::{cell, TeamMode};
use mugen_fight::{
    Controller, FightCharacters, FightData, FightScreenDefinition, FightState, RootPlayer, RoundPhase, TeamMember,
    Teams, MOST_CHARACTERS, SIDE_COUNT, TEAM_LIFE_RECOVERY,
};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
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
/// What the stock `fight.def` says a match is won with.
const MATCH_WINS: i32 = 2;
/// The life a winner is left with before its knockout.
const HURT_LIFE: i32 = 400;
/// How long the slower of two wins is fought for before its knockout.
const SLOW_WIN_TICKS: usize = 600;

/// The root slots of a fight of one against one, which are those of each side's one root player
/// when a side fights in turns.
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
IntPersistIndex = 10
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

/// Standing, and knocked out: lying down at once.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
anim = 0
[State 0, 1]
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
    character_running(index, "")
}

/// One that also runs `code`, and keeps its variables from 10 on from round to round.
fn character_running(index: usize, code: &str) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::default(), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [code, WATCHES, COMMON] {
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

/// A member played by the person whose keys are `side`'s.
fn member_of(side: usize, character: usize) -> TeamMember {
    TeamMember {
        character,
        palette_number: 1,
        controller: Controller::Person { input: side },
    }
}

/// A fight on the stage, between teams of eight characters at most.
struct Turns {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    characters: Vec<CharacterData>,
    teams: Teams,
}

impl Turns {
    /// Each side with `sizes` members: one fights alone. Characters are numbered by side: the
    /// first side's members are 0, 2, 4…, the second's 1, 3, 5…, so that a side's first member is
    /// the character it starts with.
    fn new(sizes: [usize; SIDE_COUNT]) -> Self {
        let mut teams = Teams::versus();
        for (side, size) in sizes.into_iter().enumerate() {
            if size > 1 {
                let members: Vec<_> = (0..size)
                    .map(|index| member_of(side, side + index * SIDE_COUNT))
                    .collect();
                teams = teams.with_turns(side, &members);
            }
        }
        Self::with_teams(teams)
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
        FightState::new(self.data(), Random::new(1), 99)
    }

    fn until_held(&self, state: &mut FightState, held: [ButtonSet; 2], what: &str, done: impl Fn(&FightState) -> bool) {
        for _ in 0..PATIENCE {
            state.tick(&self.data(), held);
            if done(state) {
                return;
            }
        }
        panic!("never {what}");
    }

    fn until(&self, state: &mut FightState, what: &str, done: impl Fn(&FightState) -> bool) {
        self.until_held(state, NOTHING, what, done);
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

    /// Plays on until how the round was won is settled, and gives the life the root player in
    /// `slot` should have from what it had, `life`, and what the team rules give back for the
    /// round: the share of the round's time left.
    fn recovered_as_settled(&self, state: &mut FightState, slot: usize, life: i32) -> i32 {
        self.until(state, "the round settled", |state| state.round.is_settled());
        let round = state.round;
        TEAM_LIFE_RECOVERY.recovered(
            life,
            state.players[slot].life_maximum(),
            round.time_left,
            round.fought_ticks,
        )
    }

    /// Plays to the next round, or to the end of the match.
    fn until_next_round(&self, state: &mut FightState) {
        let round = state.score.round_number;
        self.until(state, "the next round", |state| {
            state.score.round_number > round || state.score.is_over()
        });
    }

    /// Knocks out the players in `slots` once the round is fought, and plays to the next round.
    fn lose_round(&self, state: &mut FightState, slots: &[usize]) {
        self.until_fighting(state);
        for slot in slots {
            knock_out(state, *slot);
        }
        self.until_next_round(state);
    }
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

/// Knocks out the player in `slot`, as having no life does on its next tick.
fn knock_out(state: &mut FightState, slot: usize) {
    state.players[slot].cells[cell::LIFE] = 0;
}

#[test]
fn the_next_member_comes_in_after_a_lost_round_as_a_new_player() {
    let fight = Turns::new([3, 1]);
    let mut state = fight.start();
    assert_eq!(state.players[P1].character, 0);
    assert_eq!(state.players[P1].cells[cell::ID], 56);
    fight.until_fighting(&mut state);
    state.players[P1].cells[cell::POWER] = 700;
    state.players[P2].cells[cell::LIFE] = 400;
    knock_out(&mut state, P1);
    fight.until_next_round(&mut state);
    let member = &state.players[P1];
    assert_eq!(member.character, 2, "the second member");
    assert_eq!(member.cells[cell::ID], FIRST_HELPER_ID, "the next ID of the match");
    assert_eq!(member.power(), 700, "the power of the one it takes over from");
    assert_eq!(member.life(), member.life_maximum(), "full life");
    assert_eq!(state.score.round_number, 2);
    assert_eq!(state.score.teams[0].fighting_member(), 1);
    assert_eq!(state.score.teams[0].knocked_out(), [0]);
    assert_eq!(state.score.teams[0].waiting(), [2]);
    assert_eq!(state.players[P2].cells[cell::ID], 57, "the winner stays who it was");
    assert!(state.players[P2].life() > 400, "and keeps its life, with some back");
}

/// Two teams of three: the first's first member, left with `HURT_LIFE`, knocks out the second's
/// after `fought` ticks. The life it fights the next round with, what the team rules say it should
/// be, and the life of the second side's next member.
fn win_after(fought: usize) -> (i32, i32, i32) {
    let fight = Turns::new([3, 3]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    fight.ticks(&mut state, fought);
    state.players[P1].cells[cell::LIFE] = HURT_LIFE;
    knock_out(&mut state, P2);
    let expected = fight.recovered_as_settled(&mut state, P1, HURT_LIFE);
    fight.until_next_round(&mut state);
    (state.players[P1].life(), expected, state.players[P2].life())
}

/// The winner of a round between teams in turns keeps its life into the next, with the team
/// rules' share back, more the quicker it won; the loser's next member comes in whole. Follows
/// Ikemen-GO.
#[test]
fn the_winner_keeps_its_life_with_what_a_quick_win_gives_back() {
    let (quick, expected, next_member) = win_after(0);
    assert_eq!(quick, expected);
    assert!(quick > HURT_LIFE, "some back: {quick}");
    assert_eq!(next_member, FULL_LIFE, "the loser's next member");
    let (slow, expected, _) = win_after(SLOW_WIN_TICKS);
    assert_eq!(slow, expected);
    assert!(slow < quick, "less for a slower win: {slow} against {quick}");
}

/// What a win gives back doesn't depend on how hurt the beaten side started the round. Follows
/// Ikemen-GO, whose share has nothing of the beaten side in it.
#[test]
fn a_win_against_a_side_that_started_hurt_gives_as_much_back() {
    let fight = Turns::new([2, 2]);
    let mut state = fight.start();
    // The second side's first member wins the first round, hurt, and starts the second so.
    fight.until_fighting(&mut state);
    state.players[P2].cells[cell::LIFE] = HURT_LIFE;
    knock_out(&mut state, P1);
    fight.until_next_round(&mut state);
    assert!(
        state.players[P2].life() < FULL_LIFE,
        "it started hurt: {}",
        state.players[P2].life()
    );
    fight.until_fighting(&mut state);
    state.players[P1].cells[cell::LIFE] = HURT_LIFE;
    knock_out(&mut state, P2);
    let expected = fight.recovered_as_settled(&mut state, P1, HURT_LIFE);
    fight.until_next_round(&mut state);
    assert_eq!(state.players[P1].life(), expected, "the whole of the round's share");
}

#[test]
fn outside_team_rules_nothing_comes_back_and_life_starts_full() {
    let fight = Turns::new([1, 1]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P1].cells[cell::LIFE] = 300;
    knock_out(&mut state, P2);
    fight.until(&mut state, "the round settled", |state| state.round.is_settled());
    assert_eq!(state.players[P1].life(), 300);
    fight.until_next_round(&mut state);
    assert_eq!(state.players[P1].life(), FULL_LIFE);
}

/// Draws between teams in turns count for neither side while the match allows them, one here, as
/// `match.maxdrawgames` is when not written, and as a win for both past that. A match both sides
/// win at once is over and drawn, with no winner. Follows Ikemen-GO.
#[test]
fn draws_between_teams_count_for_both_only_past_those_allowed() {
    let fight = Turns::new([2, 2]);
    let mut state = fight.start();
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!((state.score.draws, state.score.wins), (1, [0, 0]), "the draw allowed");
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!(
        (state.score.draws, state.score.wins),
        (1, [1, 1]),
        "past it, a win for both"
    );
    assert!(!state.score.is_over());
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!(state.score.wins, [2, 2], "both have the wins they need");
    assert!(state.score.is_over(), "the match is over");
    assert_eq!(state.score.winner, None, "a drawn match has no winner");
}

/// A drawn round is a loss for a side in turns only once draws count as wins: while the match
/// allows the draw, both sides keep their fighting member, whole again; past it, the next member
/// of each comes in. Follows Ikemen-GO.
#[test]
fn a_draw_brings_in_the_next_members_only_once_draws_count_as_wins() {
    let fight = Turns::new([3, 3]);
    let mut state = fight.start();
    let started_with = [P1, P2].map(|slot| state.players[slot].character);
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!(state.score.draws, 1, "the draw allowed");
    for (side, slot) in [P1, P2].into_iter().enumerate() {
        assert_eq!(
            state.score.teams[side].fighting_member(),
            0,
            "side {side} keeps its member"
        );
        let player = &state.players[slot];
        assert_eq!(player.character, started_with[side]);
        assert_eq!(player.life(), player.life_maximum(), "whole again");
    }
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!(state.score.wins, [1, 1], "past the draw allowed");
    for side in 0..SIDE_COUNT {
        assert_eq!(
            state.score.teams[side].fighting_member(),
            1,
            "side {side}'s next member"
        );
    }
}

/// A double knockout between a team in turns and a lone player is a draw as any other, which
/// counts for neither while the match allows it, and the lone player starts the next round
/// whole. Follows Ikemen-GO.
#[test]
fn a_draw_against_a_lone_player_counts_as_any_other() {
    let fight = Turns::new([2, 1]);
    let mut state = fight.start();
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!((state.score.draws, state.score.wins), (1, [0, 0]));
    let lone = &state.players[P2];
    assert_eq!(lone.life(), lone.life_maximum(), "the lone player starts again whole");
    fight.lose_round(&mut state, &[P1, P2]);
    assert_eq!(
        (state.score.draws, state.score.wins),
        (1, [1, 1]),
        "past the draw allowed"
    );
}

#[test]
fn each_side_needs_as_many_wins_as_the_other_has_members() {
    let wins_needed = |sizes: [usize; SIDE_COUNT]| Turns::new(sizes).start().score.wins_needed;
    assert_eq!(wins_needed([1, 1]), [MATCH_WINS, MATCH_WINS]);
    assert_eq!(wins_needed([3, 1]), [MATCH_WINS, 3]);
    assert_eq!(wins_needed([1, 4]), [4, MATCH_WINS]);
    assert_eq!(wins_needed([3, 2]), [2, 3]);
    let simul_against_turns = Teams::new(&[
        RootPlayer::alone_on(0),
        RootPlayer::partner_on(0, 2, Controller::Computer { level: 4 }),
        RootPlayer::alone_on(1),
    ])
    .with_turns(1, &[member_of(1, 1), member_of(1, 3), member_of(1, 5)]);
    let fight = Turns::with_teams(simul_against_turns);
    assert_eq!(fight.start().score.wins_needed, [3, MATCH_WINS]);
}

#[test]
fn only_a_lone_player_against_a_team_in_turns_starts_with_more_life() {
    // Follows Ikemen-GO: Team.1VS2Life raises a lone player facing a team; how many wins each
    // side needs changes no one's life.
    let lives = |sizes: [usize; SIDE_COUNT]| {
        let state = Turns::new(sizes).start();
        [state.players[P1].life_maximum(), state.players[P2].life_maximum()]
    };
    assert_eq!(lives([3, 1]), [1000, 1500]);
    assert_eq!(lives([1, 4]), [1500, 1000]);
    assert_eq!(lives([2, 3]), [1000, 1000]);
}

/// Simul against Turns: P1 and P3 against the members of the second side.
fn simul_against_turns(members: usize) -> Turns {
    let picked: Vec<_> = (0..members).map(|index| member_of(1, 3 + index)).collect();
    let teams = Teams::new(&[
        RootPlayer::alone_on(0),
        RootPlayer::partner_on(0, 2, Controller::Computer { level: 4 }),
        RootPlayer::alone_on(1),
    ])
    .with_turns(1, &picked);
    Turns::with_teams(teams)
}

#[test]
fn a_simul_side_and_a_turns_side_keep_their_life_whatever_their_sizes() {
    for members in 2..=4 {
        let state = simul_against_turns(members).start();
        for slot in 0..state.players.root_count() {
            assert_eq!(
                state.players[slot].life_maximum(),
                1000,
                "{members} members, slot {slot}"
            );
        }
    }
}

/// The slots of simul against turns: the simul side's leader and partner, then the side in turns.
const SIMUL_PARTNER: usize = 1;
const IN_TURNS: usize = 2;

/// Every root player of the side that wins a round gets back the team rules' share, a partner
/// lying knocked out too, which fights the next round with it. Follows Ikemen-GO.
#[test]
fn a_knocked_out_partner_of_the_winning_side_gets_life_back_from_nothing() {
    let fight = simul_against_turns(2);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, SIMUL_PARTNER);
    fight.until(&mut state, "lying knocked out", |state| {
        state.players[SIMUL_PARTNER].state_number() == 5150
    });
    assert_eq!(state.round.result(), None, "its leader stands");
    knock_out(&mut state, IN_TURNS);
    let expected = fight.recovered_as_settled(&mut state, SIMUL_PARTNER, 0);
    assert!(expected > 0);
    fight.until_next_round(&mut state);
    let partner = &state.players[SIMUL_PARTNER];
    assert_eq!(partner.life(), expected, "what it got back");
    assert_eq!(partner.cells[cell::ALIVE], 1);
}

/// What a person of the first side holds to turn its order forward or back, and the second's.
fn holding(side: usize, button: PlayerButton) -> [ButtonSet; 2] {
    let mut held = NOTHING;
    held[side] = ButtonSet::EMPTY.with(button);
    held
}

#[test]
fn holding_a_direction_as_the_match_starts_turns_the_order() {
    let play = |side: usize, button: PlayerButton| {
        let fight = Turns::new([3, 3]);
        let mut state = fight.start();
        state.tick(&fight.data(), holding(side, button));
        let order = state.score.teams[side].order().to_vec();
        (
            order,
            state.players[side].character,
            state.players[side].cells[cell::ID],
        )
    };
    // The first side faces right: right is forward.
    assert_eq!(play(0, PlayerButton::Right), (vec![1, 2, 0], 2, 56));
    assert_eq!(play(0, PlayerButton::Left), (vec![2, 0, 1], 4, 56));
    // The second faces left: left is forward.
    assert_eq!(play(1, PlayerButton::Left), (vec![1, 2, 0], 3, 57));
    assert_eq!(play(1, PlayerButton::Right), (vec![2, 0, 1], 5, 57));
    assert_eq!(play(0, PlayerButton::Up).0, [0, 1, 2], "up needs four left");
}

#[test]
fn the_computer_turns_nothing() {
    let members: Vec<_> = (0..3)
        .map(|index| TeamMember {
            controller: Controller::Computer { level: 4 },
            ..member_of(0, index * SIDE_COUNT)
        })
        .collect();
    let fight = Turns::with_teams(Teams::versus().with_turns(0, &members));
    let mut state = fight.start();
    state.tick(&fight.data(), holding(0, PlayerButton::Right));
    assert_eq!(state.score.teams[0].order(), [0, 1, 2]);
}

#[test]
fn holding_a_direction_after_a_lost_round_turns_the_members_left() {
    let fight = Turns::new([4, 1]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P1);
    let round = state.score.round_number;
    fight.until_held(&mut state, holding(0, PlayerButton::Up), "the next round", |state| {
        state.score.round_number > round
    });
    // Three left: up does nothing, so the order stays.
    assert_eq!(state.score.teams[0].order(), [0, 1, 2, 3]);
    assert_eq!(state.players[P1].character, 2);
    fight.until_fighting(&mut state);
    knock_out(&mut state, P1);
    let round = state.score.round_number;
    fight.until_held(&mut state, holding(0, PlayerButton::Right), "the next round", |state| {
        state.score.round_number > round
    });
    assert_eq!(
        state.score.teams[0].order(),
        [0, 1, 3, 2],
        "the last fights before the third"
    );
    assert_eq!(state.score.teams[0].fighting_member(), 3);
    assert_eq!(state.players[P1].character, 6);
}

#[test]
fn the_match_ends_when_a_side_has_no_member_left() {
    let fight = Turns::new([3, 1]);
    let mut state = fight.start();
    fight.lose_round(&mut state, &[P1]);
    fight.lose_round(&mut state, &[P1]);
    assert!(!state.score.is_over());
    assert_eq!(state.players[P1].character, 4, "the last member");
    fight.lose_round(&mut state, &[P1]);
    assert_eq!(state.score.winner, Some(1));
    assert_eq!(state.score.wins, [0, 3]);
    assert_eq!(state.score.teams[0].fighting_member(), 2);
}

#[test]
fn a_team_wins_with_the_wins_the_match_asks_for() {
    let fight = Turns::new([3, 1]);
    let mut state = fight.start();
    fight.lose_round(&mut state, &[P2]);
    fight.lose_round(&mut state, &[P2]);
    assert_eq!(state.score.winner, Some(0));
    assert_eq!(state.score.teams[0].fighting_member(), 0, "its first member won both");
}

#[test]
fn team_triggers_see_a_side_that_fights_in_turns() {
    let fight = Turns::new([2, 1]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    assert_eq!(var(&state, P1, 0), 1, "TeamMode = turns");
    assert_eq!(var(&state, P2, 0), 0);
    assert_eq!(var(&state, P2, 3), 1, "a lone player is single");
    assert_eq!(var(&state, P1, 2), 0, "no partner in turns");
    fight.lose_round(&mut state, &[P1]);
    fight.until_fighting(&mut state);
    assert_eq!(var(&state, P1, 1), 0, "RoundsExisted of a member that just came in");
    assert_eq!(var(&state, P2, 1), 1, "the winner has a round behind it");
    assert_eq!(state.players[P1].cells[cell::ROUNDS_EXISTED], 0);
}

#[test]
fn a_restored_tick_replays_across_a_member_coming_in() {
    let fight = Turns::new([3, 2]);
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    knock_out(&mut state, P1);
    fight.until(&mut state, "the round over", |state| {
        state.round.phase() == RoundPhase::Over
    });
    let saved = state.clone();
    let mut first_run = Vec::new();
    let held = holding(0, PlayerButton::Right);
    while state.score.round_number < 2 || first_run.len() < 120 {
        state.tick(&fight.data(), held);
        first_run.push(state.clone());
    }
    assert_eq!(state.players[P1].character, 4, "the order turned");
    state.clone_from(&saved);
    for expected in &first_run {
        state.tick(&fight.data(), held);
        assert_eq!(&state, expected);
    }
}

#[test]
fn turns_is_not_single() {
    let teams = Turns::new([2, 1]).teams;
    assert_eq!(teams.mode_of(0), TeamMode::Turns);
    assert_eq!(teams.mode_of(1), TeamMode::Single);
}

#[test]
fn each_member_keeps_its_own_variables_into_the_next_match_and_takes_them_as_it_comes_in() {
    let mut fight = Turns::new([3, 1]);
    // From this index on, variables are kept between rounds and matches.
    const FIRST_KEPT: usize = 50;
    for character in &mut fight.characters {
        character.constants.int_persist_index = FIRST_KEPT as i32;
    }
    let mut state = fight.start();
    fight.until_fighting(&mut state);
    state.players[P1].cells[cell::FIRST_VARIABLE + FIRST_KEPT] = 11;
    fight.lose_round(&mut state, &[P1]);
    assert_eq!(
        var(&state, P1, FIRST_KEPT),
        0,
        "the second member has none of the first's"
    );
    fight.until_fighting(&mut state);
    state.players[P1].cells[cell::FIRST_VARIABLE + FIRST_KEPT] = 22;
    let kept = state.team_variables(fight.data(), 0);

    let mut next = fight.start().with_team_variables(fight.data(), 0, kept);
    fight.until_fighting(&mut next);
    assert_eq!(var(&next, P1, FIRST_KEPT), 11, "the first member's own");
    fight.lose_round(&mut next, &[P1]);
    assert_eq!(var(&next, P1, FIRST_KEPT), 22, "the second's, as it comes in");
    fight.until_fighting(&mut next);
    fight.lose_round(&mut next, &[P1]);
    assert_eq!(var(&next, P1, FIRST_KEPT), 0, "the third never had any");

    // A team turned around takes its places with it.
    let turned = fight
        .start()
        .with_team_variables(fight.data(), 0, kept.in_order(&[1, 2, 0]));
    assert_eq!(var(&turned, P1, FIRST_KEPT), 22);
}

/// Two teams of two, with `[Round]`'s `keys` besides [`ROUND`]'s.
fn with_round_keys(keys: &str) -> Turns {
    let mut fight = Turns::new([2, 2]);
    let text = format!("{ROUND}{keys}");
    fight.fight_screen = FightScreenDefinition::from_text("fight.def", &TextFile::parse(&text));
    fight
}

/// Plays until the round is fought, leaves the first side's member with [`HURT_LIFE`], and has it
/// knock out the second side's.
fn win_hurt(fight: &Turns, state: &mut FightState) {
    fight.until_fighting(state);
    state.players[P1].cells[cell::LIFE] = HURT_LIFE;
    knock_out(state, P2);
}

/// The first side's life on each tick left of the round, the last of which starts the next one or
/// ends the match.
fn life_to_the_rounds_end(fight: &Turns, state: &mut FightState) -> Vec<i32> {
    let round = state.score.round_number;
    let mut lives = Vec::new();
    while state.score.round_number == round && !state.score.is_over() {
        assert!(lives.len() < PATIENCE, "the round goes on");
        state.tick(&fight.data(), NOTHING);
        lives.push(state.players[P1].life());
    }
    lives
}

/// What the winner gets back comes three points a tick from the start of `RoundState` 4, the last
/// tick what is left. Follows Ikemen-GO. It doesn't hold the round, which is our own rule.
#[test]
fn a_rounds_winner_gets_its_life_back_a_little_at_a_time_from_round_state_4() {
    let fight = with_round_keys("");
    let mut state = fight.start();
    win_hurt(&fight, &mut state);
    let all_back = fight.recovered_as_settled(&mut state.clone(), P1, HURT_LIFE);
    fight.until(&mut state, "its life coming back", |state| {
        state.players[P1].life() != HURT_LIFE
    });
    assert_eq!(state.players[P1].cells[cell::ROUND_STATE], 4);
    assert!(state.players[P1].state_number() != 180, "before its win pose");
    let mut lives = vec![HURT_LIFE, state.players[P1].life()];
    lives.extend(life_to_the_rounds_end(&fight, &mut state));
    // The knockout's slow motion holds some ticks back.
    lives.dedup();
    assert_eq!(lives.last(), Some(&all_back), "into the next round");
    let (last, steps) = lives
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect::<Vec<_>>()
        .split_last()
        .map(|(last, steps)| (*last, steps.to_vec()))
        .unwrap();
    assert!(steps.iter().all(|step| *step == 3), "{steps:?}");
    assert!((1..=3).contains(&last), "{last}");
}

/// Our own rule: what a round too short for it all leaves of the life it gives back is given as it
/// ends.
#[test]
fn a_winner_of_a_short_round_gets_what_is_left_of_its_life_back_as_the_round_ends() {
    let fight = with_round_keys("over.wintime = 45\nover.time = 20\n");
    let mut state = fight.start();
    win_hurt(&fight, &mut state);
    let lives = life_to_the_rounds_end(&fight, &mut state);
    let (next_round, this_round) = lives.split_last().unwrap();
    let before_the_end = this_round.last().copied().unwrap_or(HURT_LIFE);
    assert!((HURT_LIFE..HURT_LIFE + 270).contains(&before_the_end), "{this_round:?}");
    // 27.5% of its life but for a point or so of the little time fought.
    assert!((HURT_LIFE + 270..=HURT_LIFE + 275).contains(next_round), "{next_round}");
}

/// Whenever the round is counted: before the win poses' part starts, during it, or as it ends.
#[test]
fn the_winner_of_a_matchs_last_round_gets_no_life_back() {
    for keys in [
        "",
        "over.hittime = 10\nover.waittime = 1\nover.wintime = 1\nover.time = 1\n",
        "over.hittime = 200\nover.waittime = 1\nover.wintime = 1\nover.time = 1\n",
    ] {
        let fight = with_round_keys(keys);
        let mut state = fight.start();
        win_hurt(&fight, &mut state);
        fight.until_next_round(&mut state);
        assert!(state.players[P1].life() > HURT_LIFE, "the match goes on: {keys}");
        win_hurt(&fight, &mut state);
        let mut lives = life_to_the_rounds_end(&fight, &mut state);
        assert_eq!(state.score.winner, Some(0));
        lives.dedup();
        assert_eq!(lives, [HURT_LIFE], "{keys}");
    }
}

/// How characters keep the life they won a round with: one notes it while the round is fought and
/// sets it back from `RoundState` 3 on.
/// <https://mugenguild.com/forum/topics/disable-life-gain-win-survivalteam-turns-145490.msg1656997.html#msg1656997>
const SETS_ITS_LIFE_BACK_AT_THE_ROUNDS_END: &str = "\
[Statedef -2]
[State -2, notes]
type = VarSet
trigger1 = RoundState = 2
v = 10
value = Life
[State -2, sets back]
type = LifeSet
trigger1 = RoundState >= 3
value = Var(10)
";

/// Another notes it in `RoundState` 3 and sets it back as the next round is fought.
/// <https://mugenguild.com/forum/topics/disable-life-gain-win-survivalteam-turns-145490.msg1657074.html#msg1657074>
const SETS_ITS_LIFE_BACK_IN_THE_NEXT_ROUND: &str = "\
[Statedef -2]
[State -2, sets back]
type = LifeSet
trigger1 = RoundState = 2 && RoundNo > 1 && Var(11) != RoundNo
value = Var(10)
[State -2, once]
type = VarSet
trigger1 = RoundState = 2
v = 11
value = RoundNo
[State -2, notes]
type = VarSet
trigger1 = RoundState = 3
v = 10
value = Life
";

#[test]
fn a_character_that_sets_its_life_back_keeps_the_life_it_won_with() {
    for code in [
        SETS_ITS_LIFE_BACK_AT_THE_ROUNDS_END,
        SETS_ITS_LIFE_BACK_IN_THE_NEXT_ROUND,
    ] {
        let mut fight = with_round_keys("");
        fight.characters[0] = character_running(0, code);
        let mut state = fight.start();
        win_hurt(&fight, &mut state);
        fight.until_next_round(&mut state);
        fight.until_fighting(&mut state);
        assert_eq!(state.players[P1].life(), HURT_LIFE, "{code}");
    }
}
