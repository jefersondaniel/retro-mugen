//! Stock KFM played by the computer: it fights back at each level, plays a match against itself
//! to its end, answers `AILevel` and `IsHomeTeam`, and plays the same after a rollback. All it
//! does comes from the buttons the computer holds.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_expressions::cell;
use mugen_fight::{FightData, FightScreenDefinition, FightState, RoundPhase, HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 1_234_567;
/// About a minute and a half of play.
const TICKS: usize = 60 * 90;
/// KFM's attacks: its normal moves from 200, its specials from 1000 and its supers from 3000.
const FIRST_ATTACK_STATE: i32 = 200;
const LAST_ATTACK_STATE: i32 = 3999;
/// Longer than three rounds that the timer ends, with their intros and win poses.
const LONGEST_MATCH: usize = 3 * (ROUND_TIME as usize * 60 + 60 * 20);
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

fn files() -> Option<FightFiles> {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap();
    Some(FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text(
            "fight.def",
            &read_text(&content.join("data").join("fight.def")).unwrap(),
        ),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(GAME_WIDTH, 480),
    })
}

/// The fight with the computer playing the sides at `levels`, 0 for a person.
fn with_levels(files: &FightFiles, levels: [i32; 2], home_side: usize) -> FightData<'_> {
    FightData {
        home_side,
        ..files.data().with_ai_levels(levels)
    }
}

/// How many ticks `side` spent attacking, and the least life the other side was seen with,
/// over `TICKS` ticks in which no person presses anything. A round won before they are over
/// leaves the other side with a whole life bar again: what it has left at the end says
/// nothing.
fn attacks_and_least_life(data: FightData, side: usize) -> (usize, i32) {
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut attacking = 0;
    let mut least_life = i32::MAX;
    for _ in 0..TICKS {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        let attacker = &state.players.roots()[side];
        let number = attacker.cells[cell::STATE_NUMBER];
        if (FIRST_ATTACK_STATE..=LAST_ATTACK_STATE).contains(&number) {
            attacking += 1;
        }
        least_life = least_life.min(state.players.roots()[1 - side].life());
        if state.score.is_over() {
            break;
        }
    }
    (attacking, least_life)
}

/// A life some characters' files give: more than a thousandth of the largest number a cell
/// holds, so a thousand times it doesn't fit one.
const LIFE_OF_MILLIONS: i32 = 3_000_000;

#[test]
fn the_computer_plays_characters_with_a_life_of_millions() {
    let Some(mut files) = files() else { return };
    files.first.constants.life = LIFE_OF_MILLIONS;
    files.second.constants.life = LIFE_OF_MILLIONS;
    let data = with_levels(&files, [HIGHEST_AI_LEVEL, HIGHEST_AI_LEVEL], 1);
    let (attacks, least_life) = attacks_and_least_life(data, 1);
    eprintln!("attacking {attacks} ticks, the other was down to {least_life} life");
    assert!(attacks > 0, "it never attacked");
    assert!(least_life < LIFE_OF_MILLIONS, "it never hurt the other");
}

#[test]
fn the_computer_fights_back_at_each_level() {
    let Some(files) = files() else { return };
    let person = with_levels(&files, [0, 0], 0);
    let (attacks, _) = attacks_and_least_life(person, 1);
    assert_eq!(attacks, 0, "a side a person plays doesn't move by itself");
    let mut attacks_by_level = Vec::new();
    for level in [LOWEST_AI_LEVEL, 4, HIGHEST_AI_LEVEL] {
        let data = with_levels(&files, [0, level], 1);
        let (attacks, least_life) = attacks_and_least_life(data, 1);
        eprintln!("level {level}: attacking {attacks} ticks, the person was down to {least_life} life");
        assert!(attacks > 0, "level {level} never attacked");
        assert!(
            least_life < 1000,
            "level {level} never hurt the person, who didn't move"
        );
        attacks_by_level.push(attacks);
    }
    assert!(
        attacks_by_level[2] > attacks_by_level[0],
        "the hardest level attacks more than the easiest: {attacks_by_level:?}"
    );
}

#[test]
fn the_computer_plays_a_match_against_itself_to_its_end() {
    let Some(files) = files() else { return };
    let data = with_levels(&files, [4, 4], 0);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut ticks = 0;
    while !state.score.is_over() {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        ticks += 1;
        assert!(ticks < LONGEST_MATCH, "the match never ended");
    }
    assert!(state.score.round_number >= 2);
}

#[test]
fn players_answer_who_plays_them() {
    let Some(files) = files() else { return };
    let data = with_levels(&files, [0, 6], 1);
    let state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let roots = state.players.roots();
    assert_eq!(roots[0].cells[cell::AI_LEVEL], 0);
    assert_eq!(
        roots[1].cells[cell::AI_LEVEL],
        0,
        "the computer's player answers as a person's: a character's own AI code never runs"
    );
    assert_eq!(
        [0, 1].map(|slot| roots[slot].cells[cell::COMPUTER_LEVEL]),
        [0, 6],
        "what a controller that asks who plays the enemy is told"
    );
    assert_eq!(roots[0].cells[cell::IS_HOME_TEAM], 0);
    assert_eq!(
        roots[1].cells[cell::IS_HOME_TEAM],
        1,
        "the computer's side is home in arcade"
    );
}

#[test]
fn the_computer_holds_nothing_until_the_round_is_fought() {
    let Some(files) = files() else { return };
    let data = with_levels(&files, [8, 8], 0);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut fought = 0;
    for _ in 0..TICKS {
        let phase = state.round.phase();
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        if phase == RoundPhase::Fight {
            fought += 1;
        } else if state.round.slow_motion.holds_tick() {
            // A tick a knockout's slow motion holds reads no buttons: those of the last tick
            // that ran are still there, and nothing acts on them.
        } else if phase != RoundPhase::Fight && state.round.phase() != RoundPhase::Fight {
            assert_eq!(state.input.players[0].held, ButtonSet::EMPTY, "held in {phase:?}");
            assert_eq!(state.input.players[1].held, ButtonSet::EMPTY, "held in {phase:?}");
        }
    }
    assert!(fought > 0);
}

#[test]
fn going_back_and_replaying_plays_the_same() {
    let Some(files) = files() else { return };
    let data = with_levels(&files, [3, 7], 0);
    // The fight and its computer players are saved and restored together.
    let mut straight = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&straight, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut saved = None;
    let save_at = TICKS / 3;
    for tick in 0..TICKS {
        if tick == save_at {
            saved = Some((straight.clone(), computers.clone()));
        }
        straight.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    let (mut replayed, mut replayed_computers) = saved.expect("saved on the way");
    for _ in save_at..TICKS {
        replayed.tick_with(&data, NOTHING, &mut replayed_computers.lent(&briefs));
    }
    assert_eq!(replayed, straight);
    assert_eq!(replayed_computers, computers);
}
