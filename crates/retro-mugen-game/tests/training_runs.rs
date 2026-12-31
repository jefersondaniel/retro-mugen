//! Training on the stock content, from the title: the first person picks their character, then
//! the dummy's with their own keys, then the stage; hits the dummy, pressing buttons at random as
//! the computer does at its hardest, for a long while, with nobody knocked out and life filling
//! up again; pauses and gives the dummy to the computer, then pauses again and gives it its
//! cooperative script with Guard Auto, which guards; then Esc goes back to training's select
//! screen, and Esc there to the title. Along the way, the game's state is saved, restored and
//! played again.
//!
//! Life is a twentieth of the stock's, so the person's hits take all the dummy's life, which in
//! training knocks nobody out.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::path::{Path, PathBuf};

use mugen_expressions::cell;
use mugen_fight::{is_common_guard_state, DummyControl, DummySettings, GuardMode, RoundPhase, PERSON_AI_LEVEL};
use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::{MainMenuOption, PlayedBy, SelectMode, TeamMode};
use retro_mugen_game::{GameData, GameEvent, GameState, RetroMugenGame, Screen, StoryboardArrival};

/// Longer than any run here: half an hour of play.
const MOST_TICKS: u32 = 60 * 60 * 30;
/// How often the state is saved, restored and played again, in ticks.
const TICKS_BETWEEN_ROLLBACKS: u32 = 211;
/// How many ticks are played again after each restore.
const ROLLBACK_LENGTH: usize = 20;
/// Longer than any of the stock motif's fades, so that a press lands on a screen ready for it.
const SETTLE_TICKS: usize = 30;
/// How long the person hits the dummy in each part of the run: a minute.
const HITTING_TICKS: u32 = 60 * 60;
/// The first person's keys, who chooses training, and the dummy's slot, on the second side.
const FIRST: usize = 0;
const DUMMY: usize = 1;
/// The stock `mugen.cfg`'s `Difficulty`, which the menu's AI page starts at.
const STOCK_DIFFICULTY: i32 = 4;
/// The stock `mugen.cfg`'s life, and the one played here: 5% of each character's.
const STOCK_LIFE: &str = "Life = 100";
const LITTLE_LIFE: &str = "Life = 5";
/// The least life a player has in training: all of it can go, without a knockout.
const LIFE_FLOOR: i32 = 0;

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

/// What happened to the dummy while the person hit it.
#[derive(Debug, Default)]
struct DummyRecord {
    lowest_life: i32,
    /// Times its life went back to full after it had less.
    refills: u32,
    /// Ticks it spent guarding.
    guarding_ticks: u32,
}

#[allow(dead_code)]
#[path = "../../mugen-ai/examples/support/test_tactics.rs"]
mod test_tactics;
use test_tactics::{Tactic, TacticScript};

/// How a person of these runs fights: the same from the same seed.
const PERSON_TACTIC: Tactic = Tactic::Mixed;

/// A game on the stock content, driven a tick at a time.
struct Run {
    content: PathBuf,
    config: String,
    game: RetroMugenGame,
    ticks: u32,
    /// Whether the first person attacks in a fight, by a scripted tactic.
    attacking: bool,
    buttons: TacticScript,
    /// Times a save was restored and played again.
    rollbacks: u32,
    /// The log of each match that ended, as the game handed it over.
    finished_logs: Vec<String>,
}

impl Run {
    fn new(content: PathBuf) -> Self {
        let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
        assert!(config.contains(STOCK_LIFE), "the stock mugen.cfg");
        let config = config.replacen(STOCK_LIFE, LITTLE_LIFE, 1);
        let mut run = Self {
            content,
            config,
            game: RetroMugenGame::new(5),
            ticks: 0,
            attacking: false,
            buttons: TacticScript::new(PERSON_TACTIC, 1_234_567),
            rollbacks: 0,
            finished_logs: Vec::new(),
        };
        run.game.play_log.set_recording(true);
        for _ in 0..MOST_TICKS {
            run.frame(FrameInput::default());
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

    fn frame(&mut self, input: FrameInput) {
        let events = self.game.update(retro_mugen_game::TICK, input).unwrap();
        for event in &events {
            if let GameEvent::Warning(warning) = event {
                eprintln!("{warning}");
            }
        }
        self.note_logs(&events);
        self.serve();
        self.ticks += 1;
    }

    /// Keeps each finished log among `events`.
    fn note_logs(&mut self, events: &[GameEvent]) {
        for event in events {
            if let GameEvent::PlayLog {
                text, finished: true, ..
            } = event
            {
                self.finished_logs.push(text.clone());
            }
        }
    }

    fn idle(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.frame(FrameInput::default());
        }
    }

    /// The first person presses and lets go of `button`.
    fn tap(&mut self, button: PlayerButton) {
        self.frame(FrameInput {
            held: [ButtonSet::EMPTY.with(button), ButtonSet::EMPTY],
            ..FrameInput::default()
        });
        self.idle(1);
    }

    fn tap_pause(&mut self) {
        self.frame(FrameInput {
            pause_held: true,
            ..FrameInput::default()
        });
        self.idle(1);
    }

    fn tap_exit(&mut self) {
        self.frame(FrameInput {
            exit_held: true,
            ..FrameInput::default()
        });
        self.idle(1);
    }

    /// What the people hold on this tick: in a fight, the first as they play; elsewhere nothing.
    fn people_input(&mut self) -> FrameInput {
        let first = match self.game.screen() {
            Screen::Fight(state) if !state.paused && self.attacking => self.buttons.next_for_person(&state.fight, 0),
            _ => ButtonSet::EMPTY,
        };
        FrameInput {
            held: [first, ButtonSet::EMPTY],
            ..FrameInput::default()
        }
    }

    /// Plays `ticks` or until `reached`, saving, restoring and playing the state again now and
    /// then, and calling `watch` after each tick.
    fn play(&mut self, ticks: u32, reached: impl Fn(&Run) -> bool, mut watch: impl FnMut(&Run)) {
        let start = self.ticks;
        while !reached(self) && self.ticks - start < ticks {
            if self.ticks.is_multiple_of(TICKS_BETWEEN_ROLLBACKS) {
                self.save_restore_and_replay();
            }
            let input = self.people_input();
            self.frame(input);
            watch(self);
        }
    }

    fn play_until(&mut self, reached: impl Fn(&Run) -> bool) {
        self.play(MOST_TICKS, &reached, |_| {});
        assert!(reached(self), "never reached");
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
            inputs.push(self.people_input());
            let mut events = Vec::new();
            self.game.tick(*inputs.last().unwrap(), &mut events);
            self.note_logs(&events);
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
            self.tap(PlayerButton::Down);
        }
        self.tap(PlayerButton::A);
        self.wait_for_select();
    }

    fn wait_for_select(&mut self) {
        self.play_until(|run| matches!(run.game.screen(), Screen::Select(_)));
        self.idle(SETTLE_TICKS);
    }

    fn fight(&self) -> &retro_mugen_game::CombatScreenState {
        match self.game.screen() {
            Screen::Fight(state) => state,
            _ => panic!("a fight"),
        }
    }

    fn is_fighting(&self) -> bool {
        matches!(self.game.screen(), Screen::Fight(state) if state.fight.round.phase() == RoundPhase::Fight)
    }

    /// The person hits the dummy for [`HITTING_TICKS`], and what happened to it.
    fn hit_the_dummy(&mut self) -> DummyRecord {
        self.attacking = true;
        let mut record = DummyRecord {
            lowest_life: i32::MAX,
            ..DummyRecord::default()
        };
        let mut last_life = self.fight().fight.players[DUMMY].life();
        self.play(
            HITTING_TICKS,
            |_| false,
            |run| {
                let dummy = &run.fight().fight.players[DUMMY];
                record.lowest_life = record.lowest_life.min(dummy.life());
                if dummy.life() == dummy.life_maximum() && last_life < dummy.life_maximum() {
                    record.refills += 1;
                }
                last_life = dummy.life();
                if is_common_guard_state(dummy.state_number()) {
                    record.guarding_ticks += 1;
                }
            },
        );
        self.attacking = false;
        record
    }

    /// Pauses with the training menu showing, and the first person presses `presses` on it.
    fn on_the_menu(&mut self, presses: &[PlayerButton]) {
        self.tap_pause();
        assert!(self.fight().paused);
        assert!(self.fight().training_menu.unwrap().shown);
        for button in presses {
            self.tap(*button);
            assert!(self.fight().paused, "the menu stays");
        }
    }
}

/// The dummy's `AILevel` where its states don't ask who plays it, and where they do.
fn dummy_ai_levels(run: &Run) -> [i32; 2] {
    let player = &run.fight().fight.players[DUMMY];
    [cell::AI_LEVEL, cell::COMPUTER_LEVEL].map(|index| player.cells[index])
}

#[test]
fn training_hits_a_dummy_that_never_falls_then_plays_it_by_the_menu() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::Training);
    assert_eq!(run.game.state().mode, SelectMode::Training { side: FIRST });
    let Screen::Select(select) = run.game.screen() else {
        panic!("the select screen")
    };
    assert_eq!(select.mode.title(), "Training Mode");
    // Their own character, the dummy's with their keys, and the stage.
    for _ in 0..3 {
        run.tap(PlayerButton::A);
    }
    run.play_until(|run| run.is_fighting());
    let fight = run.fight();
    assert!(fight.parameters.teams.iter().all(|team| team.mode == TeamMode::Single));
    assert_eq!(
        fight.parameters.teams[DUMMY].members()[0].played_by,
        PlayedBy::Person { input: DUMMY },
        "the dummy is on the second person's keys"
    );
    assert_eq!(fight.fight.round.time_left, -1, "no time limit");
    // Until its menu first shows, the dummy is played as training starts it, and the menu's AI
    // page waits at the options' difficulty. Who plays it then is the training rules' choice:
    // unless that is the computer, no computer plays it yet. The dummy has a computer seat from
    // the start, so that the computer can come to play it, but the seat plays only while the
    // menu says the computer does: the level the fight tells it is a person's.
    let as_started = DummySettings::at_start(STOCK_DIFFICULTY);
    assert_eq!(fight.fight.training_dummy(), Some(as_started));
    if as_started.control != DummyControl::Computer {
        assert_eq!(
            fight.fight.players[DUMMY].cells[cell::COMPUTER_LEVEL],
            PERSON_AI_LEVEL,
            "no computer plays it yet"
        );
    }
    let player = &fight.fight.players[DUMMY];
    assert_eq!(
        [cell::AI_LEVEL, cell::MATCH_NUMBER, cell::IS_HOME_TEAM].map(|index| player.cells[index]),
        [0, 1, 0]
    );

    let hit = run.hit_the_dummy();
    eprintln!("as training starts the dummy: {hit:?}");
    let fight = &run.fight().fight;
    assert_eq!(hit.lowest_life, LIFE_FLOOR, "hit down to none, nobody is knocked out");
    assert!(hit.refills > 0, "its life filled up again");
    assert_eq!(hit.guarding_ticks, 0, "nobody pressed back for it");
    assert_eq!(fight.round.phase(), RoundPhase::Fight);
    assert_eq!((fight.score.round_number, fight.score.wins), (1, [0, 0]));

    // To the computer: the first row's next value.
    run.on_the_menu(&[PlayerButton::Right]);
    assert_eq!(
        run.fight().fight.training_dummy().unwrap().control,
        DummyControl::Computer
    );
    run.tap(PlayerButton::A);
    assert!(!run.fight().paused);
    run.play(60, |_| false, |_| {});
    // The engine's computer plays it at the options' difficulty.
    assert_eq!(
        run.fight().computers.player(DUMMY).map(|player| player.level()),
        Some(STOCK_DIFFICULTY)
    );
    // Its character is told: `AILevel`, where its states ask who plays it, gives the menu's
    // level; its own AI switch stays off.
    assert_eq!(dummy_ai_levels(&run), [PERSON_AI_LEVEL, STOCK_DIFFICULTY]);

    // Back to its script, with Guard Auto, the fourth row: it starts on the first row again.
    run.on_the_menu(&[
        PlayerButton::Left,
        PlayerButton::Down,
        PlayerButton::Down,
        PlayerButton::Down,
        PlayerButton::Right,
    ]);
    let dummy = run.fight().fight.training_dummy().unwrap();
    assert_eq!(
        (dummy.control, dummy.guard),
        (DummyControl::Cooperative, GuardMode::Auto)
    );
    run.tap(PlayerButton::A);
    // Played by its script, nobody's computer plays it.
    assert_eq!(dummy_ai_levels(&run), [PERSON_AI_LEVEL, PERSON_AI_LEVEL]);
    let guarded = run.hit_the_dummy();
    eprintln!("cooperative, guarding: {guarded:?}");
    assert!(guarded.guarding_ticks > 0, "it guards");
    assert!(guarded.lowest_life >= LIFE_FLOOR);

    run.tap_exit();
    run.wait_for_select();
    assert_eq!(run.game.state().mode, SelectMode::Training { side: FIRST });
    run.tap_exit();
    run.play_until(|run| matches!(run.game.screen(), Screen::Title(_)));
    eprintln!("training: {} ticks, {} rollbacks", run.ticks, run.rollbacks);
    assert!(run.rollbacks > 20, "{} rollbacks", run.rollbacks);

    // The match's log says who played the dummy each time the menu changed it: its script at
    // first, as training starts the dummy as Ikemen-GO's training menu starts (cooperative), then
    // the computer at the options' difficulty, then its script again. The
    // computer's decisions come after the line that says the computer plays it and before
    // the one that says its script does.
    assert_eq!(run.finished_logs.len(), 1, "one match was played");
    let lines: Vec<&str> = run.finished_logs[0].lines().collect();
    let of_the_dummy = "\"t\":\"player\",\"tick\":";
    let dummy_lines: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(of_the_dummy) && line.contains(&format!("\"slot\":{DUMMY},")))
        .map(|(index, line)| (index, *line))
        .collect();
    let played_by: Vec<&str> = dummy_lines
        .iter()
        .map(|(_, line)| {
            line.split("\"played_by\":\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(played_by, ["script", "computer", "script"], "{dummy_lines:?}");
    assert!(dummy_lines[1].1.contains(&format!("\"level\":{STOCK_DIFFICULTY},")));
    let decisions: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("{\"t\":\"ai\""))
        .map(|(index, _)| index)
        .collect();
    assert!(!decisions.is_empty(), "the computer decided something for the dummy");
    assert!(decisions
        .iter()
        .all(|index| (dummy_lines[1].0..dummy_lines[2].0).contains(index)));
    assert!(
        lines.last().unwrap().contains("\"t\":\"match_left\""),
        "training is left, not won"
    );
}
