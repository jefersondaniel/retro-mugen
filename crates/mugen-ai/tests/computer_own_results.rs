//! What a computer player learns from its own results, in a fight of stock KFM against itself
//! at the hardest level: every attack it begins with a guess of its touching is followed to
//! a touch, a miss, or being cut short, and most come to one of the first two. What it fires
//! is followed on sights written for it, in the crate's own tests.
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
use mugen_fight::{FightScreenDefinition, FightState, HIGHEST_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 2_024;
/// Two minutes of play.
const TICKS: usize = 2 * 60 * 60;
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

#[test]
fn what_a_computer_player_begins_is_seen_through_to_a_touch_or_a_miss() {
    let Some(files) = files() else { return };
    let data = files.data().with_ai_levels([HIGHEST_AI_LEVEL; 2]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..TICKS {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    for side in 0..2 {
        let counters = computers.player(side).unwrap().counters;
        eprintln!(
            "side {side}: {} entered, {} touched, {} missed, {} cut short, {} fired seen through",
            counters.moves_entered,
            counters.attempts_touched,
            counters.attempts_missed,
            counters.attempts_cut_short,
            counters.fired_seen_through
        );
        let ended = counters.attempts_touched + counters.attempts_missed + counters.attempts_cut_short;
        assert!(
            counters.attempts_touched > 0 && counters.attempts_missed > 0,
            "{counters:?}"
        );
        // Those whose chance was over are most: an attack is cut short by being hit first.
        assert!(
            counters.attempts_cut_short < counters.attempts_touched + counters.attempts_missed,
            "{counters:?}"
        );
        assert!(ended <= counters.moves_entered, "{counters:?}");
    }
}
