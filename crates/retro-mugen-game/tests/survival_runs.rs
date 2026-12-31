//! Survival and survival co-op on the stock content, from the title: a run whose person, with a
//! team of four in turns, pressing buttons at random as the computer does at its hardest, beats
//! several of the computer's members one after another, each read into its seat while the round
//! before is fought, then lets the computer win, sees the results on the stage, and the run ends
//! as a lost arcade run does, back on the title, the stock motif having no game over storyboard
//! and no intro; the same with two people's buttons in survival co-op; and memory at survival's
//! select screen from one run to the next, and from one member to the next within a run. Along
//! the way, the game's state is saved, restored and played again.
//!
//! The computer's members come from the stock `select.def`'s two characters, drawn again and
//! again. Its ramp starts later than the stock `mugen.cfg`'s, so that its first members play at
//! the easiest level and the people can beat several. Everything is the same from the same seed.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::{Path, PathBuf};

use mugen_fight::{survival_turns_life, Controller, RoundPhase, ENDLESS_SEATS, ENDLESS_WINS_NEEDED};
use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::{MainMenuOption, PlayedBy, SelectMode, TeamMode};
use retro_mugen_game::{CombatScene, GameData, GameEvent, GameState, RetroMugenGame, Screen, StoryboardArrival};

thread_local! {
    /// Bytes allocated and not yet freed on this thread: tests run side by side, each on its
    /// own.
    static LIVE_BYTES: Cell<isize> = const { Cell::new(0) };
}

/// Counts the bytes each thread holds.
struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE_BYTES.with(|live| live.set(live.get() + layout.size() as isize));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE_BYTES.with(|live| live.set(live.get() - layout.size() as isize));
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE_BYTES.with(|live| live.set(live.get() + size as isize - layout.size() as isize));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn live_bytes() -> isize {
    LIVE_BYTES.with(Cell::get)
}

/// Longer than any run here: half an hour of play.
const MOST_TICKS: u32 = 60 * 60 * 30;
/// How often the state is saved, restored and played again, in ticks.
const TICKS_BETWEEN_ROLLBACKS: u32 = 211;
/// How many ticks are played again after each restore.
const ROLLBACK_LENGTH: usize = 20;
/// How much more memory a later run may leave held at survival's select screen than the one
/// before: what the first leaves includes what is kept for good once made, such as fonts.
const MEMORY_LEFT_PER_RUN: isize = 64 * 1024;
/// How much more memory may be held as a later member of the computer's team comes in than as an
/// earlier one did: the fight's own rooms grow to what its largest round asked for.
const MEMORY_PER_MEMBER: isize = 256 * 1024;
/// Longer than any of the stock motif's fades, so that a press lands on a screen ready for it.
const SETTLE_TICKS: usize = 30;
/// How many rounds the people win before they stop pressing and let the computer win: more than
/// the computer's team has seats, so a seat is read into again.
const ROUNDS_TO_WIN: i32 = ENDLESS_SEATS as i32 + 1;
/// How many members the person's team has in turns: the most, which the computer has to beat one
/// after another.
const TURNS_MEMBERS: usize = 4;
/// The life of every stock character.
const STOCK_CHARACTER_LIFE: i32 = 1000;
/// The first person's keys, and the second's.
const FIRST: usize = 0;
const SECOND: usize = 1;
/// The lose pose's state, which fewer rounds won than the stock `roundstowin` give.
const LOSE_POSE: i32 = 170;
/// The stock `mugen.cfg`'s survival ramp, and the one played here: it stays at its easiest for six
/// rounds, then rises to the stock end.
const STOCK_RAMP_START: &str = "survival.AIramp.start = 0, -3";
const LATER_RAMP_START: &str = "survival.AIramp.start = 6, -3";

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Answers a request as a desktop host would, ranges included.
fn answer(content: &Path, request: &FileRequest, config: &str) -> FileAnswer {
    if request.path == "data/mugen.cfg" {
        return FileAnswer::Found(config.as_bytes().into());
    }
    let whole = match std::fs::read(content.join(&request.path)) {
        Ok(bytes) => FileAnswer::Found(bytes.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
        Err(error) => FileAnswer::Failed(error.to_string()),
    };
    let Some(range) = request.range else {
        return whole;
    };
    let FileAnswer::Found(bytes) = whole else {
        return whole;
    };
    if range.start > bytes.len() as u64 {
        return FileAnswer::PastEnd;
    }
    let end = range.end().min(bytes.len() as u64) as usize;
    FileAnswer::FoundRange(RangeBytes {
        start: range.start,
        bytes: bytes[range.start as usize..end].into(),
        file_length: Some(bytes.len() as u64),
    })
}

#[allow(dead_code)]
#[path = "../../mugen-ai/examples/support/test_tactics.rs"]
mod test_tactics;
use test_tactics::StandIn;

/// A game on the stock content, driven a tick at a time.
struct Run {
    content: PathBuf,
    config: String,
    game: RetroMugenGame,
    ticks: u32,
    /// Whether each person attacks in a fight, by a scripted tactic.
    attacking: [bool; 2],
    buttons: [StandIn; 2],
    /// Times a save was restored and played again.
    rollbacks: u32,
}

impl Run {
    fn new(content: PathBuf) -> Self {
        let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
        assert!(config.contains(STOCK_RAMP_START), "the stock mugen.cfg");
        let config = config.replace(STOCK_RAMP_START, LATER_RAMP_START);
        let mut run = Self {
            content,
            config,
            game: RetroMugenGame::new(SEED),
            ticks: 0,
            attacking: [false; 2],
            buttons: [7_654_321, 1_234_567].map(StandIn::new),
            rollbacks: 0,
        };
        for _ in 0..MOST_TICKS {
            run.frame([ButtonSet::EMPTY; 2]);
            if run.game.resources().is_some() {
                return run;
            }
        }
        panic!("the motif never loaded");
    }

    /// What a host does between two frames: its background workers do each job the game left
    /// at its desk, here on the spot, and the files asked for are answered.
    fn serve(&mut self) {
        while let Some(job) = self.game.move_catalogs.take_job() {
            let result = job.run();
            self.game.move_catalogs.complete(result);
        }
        for request in self.game.files.take_requests() {
            let answer = answer(&self.content, &request, &self.config);
            self.game.files.complete(request, answer);
        }
    }

    fn frame(&mut self, held: [ButtonSet; 2]) {
        let input = FrameInput {
            held,
            exit_held: false,
            ..FrameInput::NONE
        };
        let events = self.game.update(retro_mugen_game::TICK, input).unwrap();
        for event in &events {
            if let GameEvent::Warning(warning) = event {
                eprintln!("{warning}");
            }
        }
        self.serve();
        self.ticks += 1;
    }

    fn idle(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.frame([ButtonSet::EMPTY; 2]);
        }
    }

    /// `person` presses and lets go of `button`.
    fn tap(&mut self, person: usize, button: PlayerButton) {
        let mut held = [ButtonSet::EMPTY; 2];
        held[person] = ButtonSet::EMPTY.with(button);
        self.frame(held);
        self.idle(1);
    }

    /// What each person holds on this tick: in a fight, as they play; elsewhere nothing.
    fn people_buttons(&mut self) -> [ButtonSet; 2] {
        let fight = match (self.game.screen(), self.game.fight()) {
            (Screen::Fight(state), Some(fight)) if state.scene.is_none() => {
                Some((&state.fight, fight.data(), &fight.briefs))
            }
            _ => None,
        };
        std::array::from_fn(|person| match &fight {
            Some((fight, data, briefs)) if self.attacking[person] => {
                self.buttons[person].next_for_person(fight, data, briefs, person)
            }
            _ => ButtonSet::EMPTY,
        })
    }

    /// Plays until `reached`, saving, restoring and playing the state again now and then.
    fn play_until(&mut self, reached: impl Fn(&Run) -> bool) {
        let start = self.ticks;
        while !reached(self) {
            assert!(self.ticks - start < MOST_TICKS, "never reached");
            if self.ticks.is_multiple_of(TICKS_BETWEEN_ROLLBACKS) {
                self.save_restore_and_replay();
            }
            let held = self.people_buttons();
            self.frame(held);
        }
    }

    /// Saves the game's state, plays on, then restores the save and plays the same ticks again
    /// from it, by the state alone: each tick must come out the same. Only while nothing
    /// arrives that the screen waits for.
    fn save_restore_and_replay(&mut self) {
        if self.game.storyboard().is_none() && matches!(self.game.screen(), Screen::Storyboard(_)) {
            return;
        }
        let saved: GameState = self.game.state().clone();
        let mut inputs = Vec::new();
        let mut states = Vec::new();
        for _ in 0..ROLLBACK_LENGTH {
            let held = self.people_buttons();
            inputs.push(FrameInput {
                held,
                exit_held: false,
                ..FrameInput::NONE
            });
            let mut events = Vec::new();
            self.game.tick(*inputs.last().unwrap(), &mut events);
            self.serve();
            self.ticks += 1;
            states.push(self.game.state().clone());
            if std::mem::discriminant(&self.game.state().screen) != std::mem::discriminant(&saved.screen) {
                // The screen changed: what it loads next isn't the data the save played with.
                return;
            }
        }
        let data = GameData {
            resources: self.game.resources().unwrap(),
            session: self.game.session(),
            match_loaded: self.game.fight().is_some(),
            fight: self.game.fight(),
            storyboard: self
                .game
                .storyboard()
                .map_or(StoryboardArrival::Waiting, StoryboardArrival::Loaded),
            saved_settings: self.game.saved_settings(),
            host_remaps_controls: false,
            offered_option_rows: Default::default(),
        };
        let mut replayed = saved;
        let mut events = Vec::new();
        for (input, expected) in inputs.iter().zip(&states) {
            replayed.tick(data, *input, &mut events);
            assert_eq!(&replayed, expected, "a restored state played again went another way");
        }
        self.rollbacks += 1;
    }

    /// From the settled title, the first person chooses `item`, and the select screen settles.
    fn choose_on_the_title(&mut self, item: MainMenuOption) {
        self.play_until(|run| matches!(run.game.screen(), Screen::Title(_)));
        self.idle(SETTLE_TICKS);
        for _ in 0..MainMenuOption::ALL.len() {
            let Screen::Title(state) = self.game.screen() else {
                panic!("the title")
            };
            if self.game.resources().unwrap().motif.title.menu.items[state.selected].kind == item {
                break;
            }
            self.tap(FIRST, PlayerButton::Down);
        }
        self.tap(FIRST, PlayerButton::A);
        self.wait_for_select();
    }

    fn wait_for_select(&mut self) {
        self.play_until(|run| matches!(run.game.screen(), Screen::Select(_)));
        self.idle(SETTLE_TICKS);
    }

    /// Plays until the run has ended on the title, then checks that it let go of the run, its
    /// session and its fight, with `item`, the mode played, selected.
    fn play_to_the_title(&mut self, item: MainMenuOption) {
        self.play_until(|run| matches!(run.game.screen(), Screen::Title(_)));
        let Screen::Title(state) = self.game.screen() else {
            panic!("the title")
        };
        let selected = self.game.resources().unwrap().motif.title.menu.items[state.selected].kind;
        assert_eq!(selected, item);
        assert!(self.game.state().survival.is_none(), "the run is over");
        assert!(self.game.session().is_none(), "the session has gone");
        assert!(self.game.fight().is_none(), "the fight has gone");
    }

    /// On survival's select screen: Turns of [`TURNS_MEMBERS`], from where the menu is, its count
    /// growing with Right on the first side's layout; the cell under the cursor for each, a
    /// computer's team of one, and the stage under its cursor.
    fn choose_survival_in_turns(&mut self) {
        let menu = |run: &Run| match run.game.screen() {
            Screen::Select(state) => state.players[FIRST].team_menu,
            _ => panic!("the select screen"),
        };
        while menu(self).mode != TeamMode::Turns {
            self.tap(FIRST, PlayerButton::Down);
        }
        while menu(self).turns_members < TURNS_MEMBERS {
            self.tap(FIRST, PlayerButton::Right);
        }
        self.tap(FIRST, PlayerButton::A);
        for _ in 0..TURNS_MEMBERS + 2 {
            self.tap(FIRST, PlayerButton::A);
        }
    }

    /// On survival co-op's select screen: the first person's pick, the second's, a computer's
    /// team of one, and the stage, the last two with the first person's keys.
    fn choose_survival_together(&mut self) {
        self.tap(FIRST, PlayerButton::A);
        self.tap(SECOND, PlayerButton::A);
        self.tap(FIRST, PlayerButton::A);
        self.tap(FIRST, PlayerButton::A);
    }

    fn fight(&self) -> &retro_mugen_game::CombatScreenState {
        match self.game.screen() {
            Screen::Fight(state) => state,
            _ => panic!("a fight"),
        }
    }

    /// The fight is on and fought, past its intro.
    fn is_fighting(&self) -> bool {
        matches!(self.game.screen(), Screen::Fight(state) if state.scene.is_none() && state.fight.round.phase() == RoundPhase::Fight)
    }

    /// Whether every seat of the computer's team holds the member the run drew for it.
    fn seats_read(&self) -> bool {
        let (Some(run), Some(fight)) = (&self.game.state().survival, self.game.fight()) else {
            return false;
        };
        (0..ENDLESS_SEATS).all(|seat| run.seats[seat].is_none_or(|seated| fight.seat_holds(seat, seated.number)))
    }

    /// The people win rounds until they have `rounds` and the next round is fought, noting the
    /// memory held as each member comes in, once the seat of the one after it is read. False
    /// when their team lost first: their buttons are random, so whether they win depends on the
    /// tick each press lands on.
    fn win_rounds(&mut self, rounds: i32, held_by_member: &mut Vec<isize>) -> bool {
        let mut noted = 0;
        loop {
            self.play_until(|run| run.is_fighting());
            let number = self.fight().fight.endless_team().unwrap().fighting_number;
            if number >= noted {
                self.play_until(|run| run.seats_read() || !run.is_fighting());
                noted = number + 1;
                held_by_member.push(live_bytes());
            }
            let fight = self.fight();
            let wins = fight.fight.score.wins[FIRST];
            if wins >= rounds {
                return true;
            }
            let round = fight.fight.score.round_number;
            self.play_until(|run| match run.game.screen() {
                Screen::Fight(state) => state.fight.score.round_number > round || state.scene.is_some(),
                _ => true,
            });
            if !matches!(self.game.screen(), Screen::Fight(state) if state.scene.is_none()) {
                return false;
            }
        }
    }
}

fn is_results(run: &Run) -> bool {
    matches!(run.game.screen(), Screen::Fight(state) if matches!(state.scene, Some(CombatScene::SurvivalResults { .. })))
}

/// The game's seed. From it the computer, at the easiest level, wins the round it fights the
/// people's last member standing still, as the run in turns asks: from many seeds it never hits
/// them in the round's time, and the round is a draw. Every draw of the game, the palettes the
/// computer's members are drawn in included, comes from it, so what an SFF v2 file lets them be
/// drawn in changes which seeds do.
const SEED: i32 = 9;

/// The stock `mugen.cfg`'s `Difficulty` and `Time`, in counts.
const STOCK_DIFFICULTY: i32 = 4;
const STOCK_ROUND_TIME: i32 = 99;
/// What [`LATER_RAMP_START`] adds to the difficulty until six of the computer's members are
/// beaten: every member a run here meets plays at the difficulty and this.
const RAMP_START_OFFSET: i32 = -3;

/// A round of a survival run, as it began to be fought.
#[derive(Debug)]
struct FoughtRound {
    round_number: i32,
    /// Rounds the people had won as it began.
    people_wins: i32,
    /// The computer's member fighting it, by number from 0, and who plays it.
    member_number: u32,
    member_controller: Controller,
    /// The life the people's member fighting it starts its rounds with.
    people_life_maximum: i32,
    round_time: i32,
}

impl Run {
    /// Plays the run to its results: the first person wins rounds until they have
    /// `rounds_to_win`, then lets the computer win. Notes each round as it begins to be fought,
    /// and the memory held as each of the computer's members comes in, once the seat of the one
    /// after it is read.
    fn play_to_the_results(&mut self, rounds_to_win: i32, held_by_member: &mut Vec<isize>) -> Vec<FoughtRound> {
        let mut fought = Vec::new();
        let mut noted = 0;
        loop {
            self.play_until(|run| run.is_fighting() || is_results(run));
            if is_results(self) {
                return fought;
            }
            let fight = &self.fight().fight;
            let endless = fight.endless_team().expect("survival's computer team");
            let round = FoughtRound {
                round_number: fight.score.round_number,
                people_wins: fight.score.wins[FIRST],
                member_number: endless.fighting_number,
                member_controller: endless.fighting.controllers[0],
                people_life_maximum: fight.players[FIRST].life_maximum(),
                round_time: fight.round_time,
            };
            self.attacking[FIRST] = round.people_wins < rounds_to_win;
            let number = round.round_number;
            if round.member_number >= noted {
                self.play_until(|run| run.seats_read() || !run.is_fighting());
                noted = round.member_number + 1;
                held_by_member.push(live_bytes());
            }
            fought.push(round);
            self.play_until(|run| !run.is_fighting() || run.fight().fight.score.round_number != number);
        }
    }
}

#[test]
fn a_survival_run_in_turns_beats_changing_opponents_then_loses_to_its_results_and_the_title() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::Survival);
    assert_eq!(run.game.state().mode, SelectMode::Survival { side: FIRST });
    let roster = run.game.session().expect("the session").data.characters.len();
    run.choose_survival_in_turns();
    run.play_until(|run| matches!(run.game.screen(), Screen::Fight(_)));
    let fight = run.fight();
    let people = fight.parameters.teams[FIRST];
    assert_eq!((people.mode, people.members().len()), (TeamMode::Turns, TURNS_MEMBERS));
    assert_eq!(
        fight.fight.score.wins_needed[FIRST], ENDLESS_WINS_NEEDED,
        "the run goes on until the people lose"
    );
    let round_ticks = run
        .game
        .fight()
        .unwrap()
        .fight_screen
        .time
        .round_ticks(STOCK_ROUND_TIME);

    let mut held_by_member = Vec::new();
    let fought = run.play_to_the_results(ROUNDS_TO_WIN, &mut held_by_member);
    eprintln!("survival in turns: {fought:#?}");
    eprintln!("held as each member came in: {held_by_member:?}");
    let won = fought.last().unwrap().people_wins;
    assert!(won >= ROUNDS_TO_WIN, "the people won {won} rounds");
    // Each of the people's members shares out one character's life, and every round has the
    // options' time.
    let shared_life = (STOCK_CHARACTER_LIFE as f32 * survival_turns_life(TURNS_MEMBERS)) as i32;
    assert!(fought.iter().all(|round| round.people_life_maximum == shared_life));
    assert!(fought.iter().all(|round| round.round_time == round_ticks));
    // A new member of the computer's comes in for each round the people win, at the level the
    // ramp gives as it comes in.
    for pair in fought.windows(2) {
        assert_eq!(
            pair[1].member_number - pair[0].member_number,
            (pair[1].people_wins - pair[0].people_wins) as u32,
            "{pair:?}"
        );
    }
    let ramp_level = Controller::Computer {
        level: STOCK_DIFFICULTY + RAMP_START_OFFSET,
    };
    assert!(fought.iter().all(|round| round.member_controller == ramp_level));
    assert!(
        fought.last().unwrap().member_number >= ENDLESS_SEATS as u32,
        "a seat was read into again"
    );
    // A character's first fight decodes its sprites. Survival's roster brings each of the
    // stock roster's characters, every one of order 1, once before any comes again: from the
    // member after the first `roster - 1`, each has fought.
    assert!(
        held_by_member[roster - 1..]
            .windows(2)
            .all(|pair| pair[1] - pair[0] < MEMORY_PER_MEMBER),
        "{held_by_member:?}"
    );

    // The results, with fewer rounds won than the stock `roundstowin`: the people's member
    // shows its lose pose. The results ask for the draw pose's state first, whose stock code
    // goes on to the lose pose's when it first runs, for a character without a draw pose
    // animation: one tick of the results is played, since the results may be seen before it.
    let state = run.fight();
    assert!(matches!(
        state.scene,
        Some(CombatScene::SurvivalResults { rounds_won, .. }) if rounds_won == state.fight.score.wins[FIRST]
    ));
    run.idle(1);
    assert_eq!(run.fight().fight.players[FIRST].state_number(), LOSE_POSE);
    // Then the run ends as a lost arcade run does: the stock motif has no game over storyboard
    // and no intro, so the title comes next.
    run.play_to_the_title(MainMenuOption::Survival);
    eprintln!("survival in turns: {} ticks, {} rollbacks", run.ticks, run.rollbacks);
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}

#[test]
fn survival_coop_is_played_with_both_peoples_buttons() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::SurvivalCoop);
    assert_eq!(run.game.state().mode, SelectMode::SurvivalCoop { side: FIRST });
    run.choose_survival_together();
    run.play_until(|run| matches!(run.game.screen(), Screen::Fight(_)));
    let fight = run.fight();
    let people = fight.parameters.teams[FIRST];
    assert_eq!(people.mode, TeamMode::Simul);
    assert_eq!(
        people
            .members()
            .iter()
            .map(|member| member.played_by)
            .collect::<Vec<_>>(),
        [PlayedBy::Person { input: FIRST }, PlayedBy::Person { input: SECOND }]
    );
    assert_eq!(run.game.fight().unwrap().teams.roots().len(), 3, "P1, P3, and P2");
    run.attacking = [true; 2];
    let mut held_by_member = Vec::new();
    assert!(
        run.win_rounds(2, &mut held_by_member),
        "the people lost before winning 2 rounds"
    );
    run.attacking = [false; 2];
    run.play_until(is_results);
    let fight = run.fight();
    assert!(
        [0, 1].iter().all(|slot| fight.fight.players[*slot].in_use),
        "both people's characters stay"
    );
    run.play_to_the_title(MainMenuOption::SurvivalCoop);
    eprintln!("survival co-op: {} ticks, {} rollbacks", run.ticks, run.rollbacks);
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}

#[test]
fn memory_doesnt_climb_from_one_survival_run_to_the_next() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::Survival);
    let mut held_at_select = Vec::new();
    let mut held_by_member = Vec::new();
    for _ in 0..3 {
        run.choose_survival_in_turns();
        run.attacking[FIRST] = true;
        // What a run leaves held doesn't depend on how far it got.
        run.win_rounds(ROUNDS_TO_WIN, &mut held_by_member);
        run.attacking[FIRST] = false;
        // The run ends on the title, and survival is chosen there again.
        run.play_to_the_title(MainMenuOption::Survival);
        run.choose_on_the_title(MainMenuOption::Survival);
        held_at_select.push(live_bytes());
    }
    eprintln!("held at survival's select screen after each run: {held_at_select:?}");
    eprintln!("held as each member came in: {held_by_member:?}");
    assert!(
        held_at_select[2] - held_at_select[1] < MEMORY_LEFT_PER_RUN,
        "{held_at_select:?}"
    );
}
