//! Team matches on the stock content, from the title: team versus, a Simul side against three
//! members in turns, to the victory screen and back to select with each team menu where it was
//! confirmed; and watch mode, two Simul sides played by the computer, to the end of their match.
//! Along the way, the game's state is saved, restored and played again.
//!
//! The people press nothing once their choices are made, so the computer's partner fights for
//! the first side, and both runs are the same from the same seed.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::path::{Path, PathBuf};

use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::{MainMenuOption, PlayedBy, SelectMode, TeamChoice, TeamMode};
use retro_mugen_game::{GameData, GameState, RetroMugenGame, Screen, StoryboardArrival};

/// Longer than any match here: half an hour of play.
const MOST_TICKS: u32 = 60 * 60 * 30;
/// How often the state is saved, restored and played again, in ticks.
const TICKS_BETWEEN_ROLLBACKS: u32 = 307;
/// How many ticks are played again after each restore.
const ROLLBACK_LENGTH: usize = 20;
/// Longer than any of the stock motif's fades, so that a press lands on a screen ready for it.
const SETTLE_TICKS: usize = 30;

/// The first player's keys, and the second's.
const FIRST: usize = 0;
const SECOND: usize = 1;

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Answers a request as a desktop host would, ranges included.
fn answer(content: &Path, request: &FileRequest) -> FileAnswer {
    let whole = match std::fs::read(content.join(&request.path)) {
        Ok(bytes) => FileAnswer::Found(bytes.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => FileAnswer::NotFound,
        Err(error) => FileAnswer::Failed(error.to_string()),
    };
    let (Some(range), FileAnswer::Found(bytes)) = (request.range, &whole) else {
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

/// A game on the stock content and its mugen1 motif, driven a tick at a time.
struct Run {
    content: PathBuf,
    game: RetroMugenGame,
    ticks: u32,
    /// Times a save was restored and played again.
    rollbacks: u32,
}

impl Run {
    fn new(content: PathBuf) -> Self {
        let mut run = Self {
            content,
            game: RetroMugenGame::new(11),
            ticks: 0,
            rollbacks: 0,
        };
        while run.game.resources().is_none() {
            assert!(run.ticks < MOST_TICKS, "the motif never loaded");
            run.frame([ButtonSet::EMPTY; 2]);
        }
        run
    }

    /// What a host does between two frames: its background workers do each job the game left
    /// at its desk, here on the spot, and the files asked for are answered.
    fn serve(&mut self) {
        while let Some(job) = self.game.move_catalogs.take_job() {
            let result = job.run();
            self.game.move_catalogs.complete(result);
        }
        for request in self.game.files.take_requests() {
            let answer = answer(&self.content, &request);
            self.game.files.complete(request, answer);
        }
    }

    fn frame(&mut self, held: [ButtonSet; 2]) {
        let input = FrameInput {
            held,
            exit_held: false,
            ..FrameInput::NONE
        };
        self.game.update(retro_mugen_game::TICK, input).unwrap();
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

    /// From the settled title, the first player chooses `item`.
    fn choose_on_the_title(&mut self, item: MainMenuOption) {
        self.play_until(|screen| matches!(screen, Screen::Title(_)));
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
        self.play_until(|screen| matches!(screen, Screen::Select(_)));
        self.idle(SETTLE_TICKS);
    }

    /// Plays until `reached`, saving, restoring and playing the state again now and then.
    fn play_until(&mut self, reached: impl Fn(&Screen) -> bool) {
        let start = self.ticks;
        while !reached(self.game.screen()) {
            assert!(self.ticks - start < MOST_TICKS, "never reached");
            if self.ticks.is_multiple_of(TICKS_BETWEEN_ROLLBACKS) {
                self.save_restore_and_replay();
            }
            self.idle(1);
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
        let input = FrameInput::default();
        let mut states = Vec::new();
        for _ in 0..ROLLBACK_LENGTH {
            let mut events = Vec::new();
            self.game.tick(input, &mut events);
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
        for expected in &states {
            replayed.tick(data, input, &mut events);
            assert_eq!(&replayed, expected, "a restored state played again went another way");
        }
        self.rollbacks += 1;
    }

    fn select(&self) -> &mugen_screens::SelectScreenState {
        match self.game.screen() {
            Screen::Select(state) => state,
            other => panic!("the select screen, not {other:?}"),
        }
    }
}

/// Both people choose their teams on one screen: Simul for the first, Turns of three for the
/// second, whose layout adds members with Left. Each picks the cell under their cursor, then
/// the first chooses the stage. Follows Ikemen-GO: a team menu starts on its first item,
/// Single, then Simul and Turns under it, and the stage comes once every side has picked.
fn choose_simul_against_turns_of_three(run: &mut Run) {
    run.tap(FIRST, PlayerButton::Down);
    run.tap(FIRST, PlayerButton::A);
    run.tap(SECOND, PlayerButton::Down);
    run.tap(SECOND, PlayerButton::Down);
    run.tap(SECOND, PlayerButton::Left);
    run.tap(SECOND, PlayerButton::A);
    for _ in 0..3 {
        run.tap(FIRST, PlayerButton::A);
        run.tap(SECOND, PlayerButton::A);
    }
    run.tap(FIRST, PlayerButton::A);
}

#[test]
fn team_versus_plays_simul_against_turns_and_goes_back_to_select_with_the_menus_set() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::TeamVersus);
    assert_eq!(run.game.state().mode, SelectMode::TeamVersus);
    choose_simul_against_turns_of_three(&mut run);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let Screen::Fight(fight) = run.game.screen() else {
        unreachable!()
    };
    let teams = fight.parameters.teams;
    assert_eq!((teams[0].mode, teams[1].mode), (TeamMode::Simul, TeamMode::Turns));
    assert_eq!(teams[1].members().len(), 3);
    assert_eq!(teams[0].members()[1].played_by, PlayedBy::Computer { level: 4 });
    assert!(teams[1]
        .members()
        .iter()
        .all(|member| member.played_by == PlayedBy::Person { input: SECOND }));
    let fight_data = run.game.fight().unwrap();
    assert_eq!(fight_data.teams.roots().len(), 3, "P1, its partner P3, and P2");
    assert_eq!(fight_data.teams.member_count(1), 3);
    assert_eq!(fight_data.characters.len(), 5, "every member's character, each once");

    run.play_until(|screen| matches!(screen, Screen::Victory(_)));
    let Screen::Victory(victory) = run.game.screen() else {
        unreachable!()
    };
    assert!(victory.state.winner.is_some(), "someone won");
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    let select = run.select();
    assert_eq!(select.players[0].team_menu.choice().mode, TeamMode::Simul);
    assert_eq!(
        select.players[1].team_menu.choice(),
        TeamChoice {
            mode: TeamMode::Turns,
            character_count: 3
        },
        "each menu is back where it was confirmed"
    );
    assert_eq!(select.players[1].team, None, "and can be changed");
    eprintln!("team versus: {} ticks, {} rollbacks", run.ticks, run.rollbacks);
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}

#[test]
fn watch_mode_chooses_both_teams_and_the_computer_plays_them_all() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content);
    run.choose_on_the_title(MainMenuOption::Watch);
    assert_eq!(run.game.state().mode, SelectMode::Watch { side: FIRST });
    // The first player's keys choose both sides: Simul from Single, then two picks, twice.
    for _ in 0..2 {
        run.tap(FIRST, PlayerButton::Down);
        run.tap(FIRST, PlayerButton::A);
        run.tap(FIRST, PlayerButton::A);
        run.tap(FIRST, PlayerButton::A);
    }
    run.tap(FIRST, PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let Screen::Fight(fight) = run.game.screen() else {
        unreachable!()
    };
    let teams = fight.parameters.teams;
    assert!(teams.iter().all(|team| team.mode == TeamMode::Simul));
    assert!(teams
        .iter()
        .flat_map(|team| team.members())
        .all(|member| matches!(member.played_by, PlayedBy::Computer { .. })));
    assert_eq!(run.game.fight().unwrap().teams.roots().len(), 4);
    run.play_until(|screen| matches!(screen, Screen::Victory(_) | Screen::Select(_)));
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    assert_eq!(
        run.select().players[1].team_menu.choice().mode,
        TeamMode::Simul,
        "the other side's menu remembers too"
    );
    eprintln!("watch: {} ticks, {} rollbacks", run.ticks, run.rollbacks);
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}
