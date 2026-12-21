//! The levels as someone who plays like a person meets them, on stock KFM: a scripted
//! opponent given the numbers of matches a person played ([`Tactic::Casual`]) beats the
//! easiest level and loses to the hardest, and at the level a game starts at it ends its
//! rounds with more life against the computer's than at the hardest and less than at the
//! easiest. That opponent is weaker than the person it stands for, so where it comes out even
//! isn't asked: only that the three levels are three different things to it. The easiest
//! level is still an opponent: it attacks.
//!
//! Wins against scripts that press on the tick they mean to, and of one level over another,
//! say none of this: by them alone every level was the same wall to such a player.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/play_profile.rs"]
#[allow(dead_code)]
mod play_profile;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../examples/support/test_tactics.rs"]
#[allow(dead_code)]
mod test_tactics;

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_fight::{
    FightData, FightRules, FightScreenDefinition, FightState, RoundPhase, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL,
};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use play_profile::{PlayProfile, ProfileWatch};
use rehearsed_files::read_character;
use test_tactics::{Tactic, TacticScript};

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
/// The seeds each level is played from, with the computer on either side.
const SEEDS: [i32; 6] = [1_234_567, 20_260_062, 77, 4_100, 99_991, 31_337];
const MATCHES: u32 = SEEDS.len() as u32 * 2;
/// Longer than a match of three rounds that all run out the clock.
const LONGEST_MATCH: usize = 3 * 110 * 60;
const EASIEST: i32 = 1;
/// The level a game starts at.
const MIDDLE: i32 = 4;
/// The fewest attacks a minute at which the easiest level is still an opponent.
const LEAST_ATTACKS_A_MINUTE: u32 = 12;
const TICKS_A_MINUTE: u32 = 3600;
/// What a life bar is counted in here: hundredths.
const WHOLE_BAR: i64 = 100;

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

/// What the person-like opponent's matches against one level came to.
#[derive(Default)]
struct Met {
    /// The matches the person-like opponent won.
    won: u32,
    /// The computer's life less the person-like opponent's as each round ended, in hundredths
    /// of a bar, added up over the rounds.
    computer_ahead_by: i64,
    /// How the computer played, over all of them.
    computer: PlayProfile,
}

/// Plays the person-like opponent against the computer at `level`, from every seed and with
/// the computer on either side.
fn meet(files: &FightFiles, level: i32) -> Met {
    let mut met = Met::default();
    for seed in SEEDS {
        for computer_side in 0..2 {
            let person_side = 1 - computer_side;
            let mut levels = [PERSON_AI_LEVEL; 2];
            levels[computer_side] = level;
            let data: FightData = files.data().with_ai_levels(levels);
            let mut state =
                FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
            let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
            let briefs = CharacterBriefs::of_fight(&data);
            let mut script = TacticScript::new(Tactic::Casual, seed);
            let mut watch = ProfileWatch::default();
            let mut round_counted = false;
            for _ in 0..LONGEST_MATCH {
                let mut held = [ButtonSet::EMPTY; 2];
                held[person_side] = script.next_buttons(&state, &data, person_side);
                state.tick_with(&data, held, &mut computers.lent(&briefs));
                let roots = state.players.roots();
                let computer = &roots[computer_side];
                let catalog = &data.characters.get(computer.character).moves;
                watch.watch(computer, catalog, state.round.phase() == RoundPhase::Fight);
                let decided = state.round.result().is_some();
                if decided && !round_counted {
                    let hundredths = |side: usize| {
                        roots[side].life().max(0) as i64 * WHOLE_BAR / roots[side].life_maximum().max(1) as i64
                    };
                    met.computer_ahead_by += hundredths(computer_side) - hundredths(person_side);
                }
                round_counted = decided;
                if state.score.is_over() {
                    break;
                }
            }
            met.won += (state.score.winner == Some(person_side)) as u32;
            met.computer.add(&watch.profile());
        }
    }
    met
}

#[test]
fn someone_who_plays_like_a_person_beats_the_easiest_level_and_loses_to_the_hardest() {
    let Some(files) = files() else { return };
    let easiest = meet(&files, EASIEST);
    let middle = meet(&files, MIDDLE);
    let hardest = meet(&files, HIGHEST_AI_LEVEL);
    eprintln!(
        "of {MATCHES} matches: {} at the easiest, {} in the middle, {} at the hardest; the computer ahead by {}, {}, {}",
        easiest.won,
        middle.won,
        hardest.won,
        easiest.computer_ahead_by,
        middle.computer_ahead_by,
        hardest.computer_ahead_by
    );
    // Nearly all of the matches at the easiest and nearly none at the hardest, and the level
    // a game starts at between the two.
    assert!(
        easiest.won * 4 >= MATCHES * 3,
        "won {} of {MATCHES} at the easiest",
        easiest.won
    );
    assert!(
        hardest.won * 6 <= MATCHES,
        "won {} of {MATCHES} at the hardest",
        hardest.won
    );
    assert!(easiest.won >= middle.won && middle.won >= hardest.won);
    assert!(
        easiest.computer_ahead_by < middle.computer_ahead_by && middle.computer_ahead_by < hardest.computer_ahead_by,
        "the computer ahead by {}, {} and {}",
        easiest.computer_ahead_by,
        middle.computer_ahead_by,
        hardest.computer_ahead_by
    );
}

#[test]
fn the_easiest_level_is_still_an_opponent() {
    let Some(files) = files() else { return };
    let easiest = meet(&files, EASIEST).computer;
    let attacks_a_minute = easiest.attacks as u64 * TICKS_A_MINUTE as u64 / easiest.fought_ticks.max(1) as u64;
    assert!(
        attacks_a_minute >= LEAST_ATTACKS_A_MINUTE as u64,
        "{attacks_a_minute} attacks a minute"
    );
    // It gets about: it isn't on its feet doing nothing for half the fight.
    assert!(easiest.standing_ticks * 2 < easiest.fought_ticks, "{}", easiest.line());
}
