//! Fair play, on stock KFM: no computer player starts one attack a third time within the ticks
//! a start counts for, at any level, and the same fights played by no rule do, which is what
//! shows the count would catch it.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../examples/support/fair_play_report.rs"]
#[allow(dead_code)]
mod fair_play_report;
#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy, RestRule};
use mugen_fight::{FightScreenDefinition, FightState, RoundPhase, HIGHEST_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fair_play_report::{FairPlay, FairPlayWatch};
use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEEDS: [i32; 3] = [1_234_567, 20_260_062, 77];
/// The levels played: the easiest, the one a game starts at, and the hardest.
const LEVELS: [i32; 3] = [1, 4, HIGHEST_AI_LEVEL];
/// About two minutes of play: a match of the stock character against itself.
const TICKS: usize = 2 * 60 * 60;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// A fight this long has started at least this many attacks, or it showed nothing.
const LEAST_STARTS: u32 = 30;
/// Fewer decisions with an attack resting than this say nothing of what is chosen at them.
const LEAST_RESTING_DECISIONS: u32 = 100;
/// By how many decisions in a hundred a level may wait more often with an attack resting
/// than without.
const MOST_MORE_WAITING: u64 = 5;
/// The fights how often a level waits is counted over: enough for a thousand decisions with
/// an attack resting at the easiest level, which has the fewest, so that chance alone moves
/// a share by a point or two. Over the three fights above it moved one by five.
const WAITING_SEEDS: std::ops::RangeInclusive<i32> = 1..=24;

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

/// What two computer players at `level` showed of fair play in a fight from `seed`, playing
/// by `rule`: both sides' added up.
fn fair_play_of(files: &FightFiles, level: i32, seed: i32, rule: RestRule) -> FairPlay {
    let data = files.data().with_ai_levels([level; 2]);
    let mut state = FightState::new(data, Random::new(seed), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for side in 0..2 {
        computers.set_rest_rule(side, rule);
    }
    let mut watch = FairPlayWatch::default();
    for _ in 0..TICKS {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        let roots = state.players.roots();
        watch.watch(
            [&roots[0], &roots[1]],
            [0, 1].map(|side| computers.player(side)),
            [0, 1].map(|side| &data.characters.get(roots[side].character).moves),
            [0, 1].map(|side| state.input.players[side].held),
            state.tick,
            state.round.phase() == RoundPhase::Fight,
        );
        if state.score.is_over() {
            break;
        }
    }
    let mut both = watch.of(0);
    both.add(&watch.of(1));
    both
}

#[test]
fn no_computer_player_starts_one_attack_a_third_time_while_two_starts_count() {
    let Some(files) = files() else { return };
    for level in LEVELS {
        for seed in SEEDS {
            let seen = fair_play_of(&files, level, seed, RestRule::FAIR);
            assert!(
                seen.starts >= LEAST_STARTS,
                "level {level}, seed {seed}: {} starts",
                seen.starts
            );
            assert_eq!(seen.starts_over_the_rule, 0, "level {level}, seed {seed}");
            assert_eq!(
                seen.starts_over_the_rule_by_entries, 0,
                "level {level}, seed {seed}: every entry"
            );
            assert!(seen.most_at_once <= RestRule::FAIR.most_starts as u32);
            assert!(seen.most_ranged_at_once <= RestRule::FAIR.most_ranged_starts as u32);
        }
    }
}

#[test]
fn the_same_fights_played_by_no_rule_do_repeat_an_attack() {
    let Some(files) = files() else { return };
    let mut over_the_rule = 0;
    for seed in SEEDS {
        let seen = fair_play_of(&files, HIGHEST_AI_LEVEL, seed, RestRule::NONE);
        over_the_rule += seen.starts_over_the_rule;
    }
    assert!(over_the_rule > 0, "nothing was repeated: the count shows nothing");
}

#[test]
fn a_computer_player_with_an_attack_resting_waits_no_more_than_without() {
    let Some(files) = files() else { return };
    let mut resting_decisions = 0;
    // Level by level: the levels wait very differently often, and the decisions an attack
    // rests at are not spread over them as the others are, so that all of them taken
    // together would compare one level's waiting with another's.
    //
    // What is counted is waiting with its feet on the floor, which is standing still.
    // Waiting decided on the arc of a jump is the jump: a level that jumps where it would
    // have started the attack that rests waits up there, and stands no longer for it.
    for level in LEVELS {
        let mut seen = FairPlay::default();
        for seed in WAITING_SEEDS {
            seen.add(&fair_play_of(&files, level, seed, RestRule::FAIR));
        }
        let (resting, otherwise) = (seen.resting, seen.otherwise);
        resting_decisions += resting.decisions;
        let (waited_resting, waited_otherwise) = (resting.waited_on_the_floor(), otherwise.waited_on_the_floor());
        eprintln!(
            "level {level}: waited on the floor at {waited_resting} of {} decisions with an attack resting, \
             {waited_otherwise} of {} otherwise; up on a jump at {} and {}",
            resting.decisions, otherwise.decisions, resting.waited_aloft, otherwise.waited_aloft
        );
        // Shares of each kind of decision, compared without dividing.
        let hundred = |count: u32, of: u32| count as u64 * 100 * of as u64;
        let waits_more = hundred(waited_resting, otherwise.decisions)
            > hundred(waited_otherwise, resting.decisions)
                + MOST_MORE_WAITING * resting.decisions as u64 * otherwise.decisions as u64;
        assert!(
            !waits_more,
            "level {level}: waited on the floor at {waited_resting} of {} resting, {waited_otherwise} of {} otherwise",
            resting.decisions, otherwise.decisions
        );
    }
    assert!(
        resting_decisions > LEAST_RESTING_DECISIONS,
        "an attack rested at {resting_decisions} decisions"
    );
}
