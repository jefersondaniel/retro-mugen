//! The way in for measuring the computer's planner, on stock KFM: what a decision is said to
//! weigh ahead of a tick is what the tick decides, reading it changes nothing, and a copy of
//! the fight made to start another candidate starts that one and no other.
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
use mugen_fight::{FightData, FightScreenDefinition, FightState, HIGHEST_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 1_234_567;
/// About a minute of play.
const TICKS: usize = 60 * 60;
/// How many decisions have copies of the fight made for them, one in this many.
const COPIED_ONE_IN: u32 = 10;
/// The fewest decisions the minute has to show, or it showed nothing: a player decides only
/// while it can do something, which against its like at the hardest level is not half the
/// time.
const FEWEST_DECISIONS: usize = 50;
/// How long a copy is played on, to see that a copy left alone plays as the fight does.
const COPY_TICKS: usize = 48;
const MEASURED: usize = 0;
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

/// A fight with its computer players, which are saved and copied with it.
#[derive(PartialEq, Debug)]
struct Seated {
    state: FightState,
    computers: ComputerSeats,
}

impl Seated {
    fn new(data: FightData) -> Self {
        let state = FightState::new(data, Random::new(SEED), ROUND_TIME);
        let computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
        Self { state, computers }
    }

    fn tick(&mut self, data: &FightData, briefs: &CharacterBriefs) {
        self.state.tick_with(data, NOTHING, &mut self.computers.lent(briefs));
    }
}

impl Clone for Seated {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            computers: self.computers.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.state.clone_from(&source.state);
        self.computers.clone_from(&source.computers);
    }
}

#[test]
fn a_decision_read_ahead_is_the_one_the_tick_makes() {
    let Some(files) = files() else { return };
    let data = files.data().with_ai_levels([HIGHEST_AI_LEVEL; 2]);
    let mut state = Seated::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut unread = state.clone();
    let mut read_ahead = 0;
    for _ in 0..TICKS {
        let ahead = state.computers.decision_ahead(&state.state, &data, &briefs, MEASURED);
        let decisions = |state: &Seated| state.computers.player(MEASURED).unwrap().counters.decisions;
        let before = decisions(&state);
        state.tick(&data, &briefs);
        unread.tick(&data, &briefs);
        if let Some(ahead) = ahead {
            read_ahead += 1;
            let player = state.computers.player(MEASURED).unwrap();
            assert_eq!(decisions(&state), before + 1, "a decision said to come is made");
            assert_eq!(player.plan(), ahead.picked.plan, "and it starts what was said");
            let best_first = ahead.shown().windows(2).all(|pair| pair[0].score >= pair[1].score);
            assert!(best_first, "the candidates shown are in the order of their scores");
        }
    }
    assert!(read_ahead > FEWEST_DECISIONS, "the computer decided {read_ahead} times");
    assert_eq!(state, unread, "reading a decision ahead changes nothing");
}

#[test]
fn a_copy_starts_the_candidate_it_is_told_to_and_one_left_alone_plays_the_same() {
    let Some(files) = files() else { return };
    let data = files.data().with_ai_levels([HIGHEST_AI_LEVEL; 2]);
    let mut state = Seated::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut copy = state.clone();
    let mut alone = state.clone();
    let mut decisions = 0;
    let mut started = 0;
    let mut left_alone: Option<usize> = None;
    for _ in 0..TICKS {
        if left_alone == Some(0) {
            assert_eq!(alone, state, "a copy left alone plays as the fight does");
            left_alone = None;
        }
        if let Some(ahead) = state.computers.decision_ahead(&state.state, &data, &briefs, MEASURED) {
            decisions += 1;
            if decisions % COPIED_ONE_IN == 0 {
                for (place, candidate) in ahead.shown().iter().enumerate() {
                    copy.clone_from(&state);
                    copy.computers.start_instead(MEASURED, place as u8);
                    copy.tick(&data, &briefs);
                    let player = copy.computers.player(MEASURED).unwrap();
                    assert_eq!(player.plan(), candidate.plan, "the candidate at place {place}");
                    started += 1;
                }
                if left_alone.is_none() {
                    alone.clone_from(&state);
                    left_alone = Some(COPY_TICKS);
                }
            }
        }
        state.tick(&data, &briefs);
        if let Some(ticks) = left_alone.as_mut() {
            alone.tick(&data, &briefs);
            *ticks -= 1;
        }
    }
    assert!(started > 20, "{started} candidates were started in copies");
}
