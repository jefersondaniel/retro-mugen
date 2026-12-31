//! Whole arcade runs on the stock content, from the title back to it: a run won, which meets
//! its opponents in the order drawn, shows the victory screen between matches and plays KFM's
//! ending, and a run lost, which asks to continue, fights the same opponent again, and ends
//! with game over and the intro. Along the way, the game's state is saved, restored and played
//! again, and memory is measured at the title after each run.
//!
//! The same for team arcade, a Simul team against the computer's team in turns, won and lost,
//! and for team co-op, whose partner the second person picks and plays.
//!
//! The player's side plays a scripted tactic against the computer at its easiest; or presses
//! nothing, to lose. Both are the same from the same seed. In team co-op the second person
//! does the same.
//!
//! Team co-op is also played by two people with a pad each: a match won carries both into the
//! next, a continue lets both pick again, and East on the pad of whoever didn't choose the mode,
//! or didn't pause the fight, leaves nothing. Its log names both people, and has the room for a
//! long match of two against two.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::{Path, PathBuf};

use mugen_fight::Controller;
use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, HeldDifference, PlayerButton};
use mugen_screens::{CharacterReference, ContinueChoice, MainMenuOption, PlayedBy, SelectMode, TeamChoice, TeamMode};
use retro_mugen_game::{
    CombatScene, GameData, GameEvent, GameState, RetroMugenGame, Screen, StoryboardArrival, StoryboardKind,
    StoryboardScreen,
};

#[allow(dead_code)]
#[path = "../../mugen-ai/examples/support/test_tactics.rs"]
mod test_tactics;
use test_tactics::StandIn;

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

/// Longer than any run: half an hour of play. Two matches of three rounds that the timer ends
/// last about twenty minutes.
const MOST_TICKS: u32 = 60 * 60 * 30;
/// How often the state is saved, restored and played again, in ticks.
const TICKS_BETWEEN_ROLLBACKS: u32 = 211;
/// How many ticks are played again after each restore.
const ROLLBACK_LENGTH: usize = 20;
/// How much more memory a second run may leave held at the title than the first: what the
/// first leaves includes what is kept for good once made, such as fonts.
const MEMORY_LEFT_PER_RUN: isize = 64 * 1024;
/// Longer than any of the stock motifs' fades, so that a press lands on a screen ready for it.
const SETTLE_TICKS: usize = 30;
/// A few ticks of the versus screen, well inside the time the stock motifs show it for.
const VERSUS_SETTLE_TICKS: usize = 5;
/// The first person's keys, and the second's.
const FIRST: usize = 0;
const SECOND: usize = 1;
/// KFM's walking forward.
const WALK_STATE: i32 = 20;
/// The continue screen's state.
const CONTINUE_STATE: i32 = 5500;
/// How many members Turns starts on in a team menu.
const TURNS_START: usize = 2;
/// `[Options] Life` in the stock `mugen.cfg`.
const STOCK_LIFE_PERCENT: i32 = 100;

/// East on `person`'s own pad, as a host reads it on the default layout: B in a fight, no
/// button in menus or when picking, the back button of menus, and whose pad it is.
fn pad_east(person: usize) -> FrameInput {
    let east = ButtonSet::EMPTY.with(PlayerButton::B);
    let mut input = FrameInput {
        menu_back_held: true,
        ..FrameInput::NONE
    };
    input.held[person] = east;
    input.menu_difference[person] = HeldDifference::between(east, ButtonSet::EMPTY);
    input.picking_difference[person] = HeldDifference::between(east, ButtonSet::EMPTY);
    input.pad_back_held[person] = true;
    input
}

/// Start on `person`'s own pad, as a host reads it: it pauses, holds no button, and says whose
/// pad it is.
fn pad_start(person: usize) -> FrameInput {
    let mut input = FrameInput {
        pause_held: true,
        ..FrameInput::NONE
    };
    input.pad_pause_held[person] = true;
    input
}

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

/// What a run went through, to compare runs and check their order.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Seen {
    Versus {
        opponent: CharacterReference,
        match_number: Option<i32>,
    },
    Victory,
    Continue,
    Storyboard(&'static str),
    Title,
}

/// A match's log as the game handed it over.
#[derive(Clone, PartialEq, Eq, Debug)]
struct LogSeen {
    number: u32,
    text: String,
    finished: bool,
}

/// How the player's side plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Player {
    /// Presses at random, as the computer at its hardest does.
    Attacking,
    /// Presses nothing.
    Idle,
}

/// A game on the stock content, driven a tick at a time.
struct Run {
    content: PathBuf,
    config: String,
    game: RetroMugenGame,
    ticks: u32,
    seen: Vec<Seen>,
    player: Player,
    buttons: StandIn,
    /// How the second person plays: in team co-op, the partner.
    second: Player,
    second_buttons: StandIn,
    /// Times a save was restored and played again.
    rollbacks: u32,
    /// Every log the game handed over, in order.
    logs: Vec<LogSeen>,
    /// A motif's path and the text served for it in place of its file's.
    motif_text: Option<(String, String)>,
}

impl Run {
    /// Loads with `motif` and the computer at `difficulty`.
    fn new(content: PathBuf, motif: &str, difficulty: i32) -> Self {
        Self::with_life(content, motif, difficulty, STOCK_LIFE_PERCENT)
    }

    /// Loads with `motif`, whose text `edit` changes, and the computer at `difficulty`.
    fn with_edited_motif(content: PathBuf, motif: &str, difficulty: i32, edit: impl Fn(&str) -> String) -> Self {
        let text = std::fs::read_to_string(content.join(motif)).unwrap();
        Self::loaded(
            content,
            motif,
            difficulty,
            STOCK_LIFE_PERCENT,
            Some((motif.to_string(), edit(&text))),
        )
    }

    /// Loads with `motif`, the computer at `difficulty` and `[Options] Life` at `life_percent`.
    fn with_life(content: PathBuf, motif: &str, difficulty: i32, life_percent: i32) -> Self {
        Self::loaded(content, motif, difficulty, life_percent, None)
    }

    /// Loads with `motif`, served as `motif_text` when it is given, the computer at `difficulty`
    /// and `[Options] Life` at `life_percent`.
    fn loaded(
        content: PathBuf,
        motif: &str,
        difficulty: i32,
        life_percent: i32,
        motif_text: Option<(String, String)>,
    ) -> Self {
        let config = std::fs::read_to_string(content.join("data/mugen.cfg")).unwrap();
        let stock_life = format!("Life = {STOCK_LIFE_PERCENT}");
        assert!(config.contains(&stock_life), "the stock life");
        let config = config
            .replace("motif = data/mugen1/system.def", &format!("motif = {motif}"))
            .replace("Difficulty = 4", &format!("Difficulty = {difficulty}"))
            .replace(&stock_life, &format!("Life = {life_percent}"));
        let mut run = Self {
            content,
            config,
            game: RetroMugenGame::new(7),
            ticks: 0,
            seen: Vec::new(),
            player: Player::Idle,
            buttons: StandIn::new(1_234_567),
            second: Player::Idle,
            second_buttons: StandIn::new(7_654_321),
            rollbacks: 0,
            logs: Vec::new(),
            motif_text,
        };
        for _ in 0..MOST_TICKS {
            run.frame(ButtonSet::EMPTY);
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
            let answer = match &self.motif_text {
                Some((path, text)) if request.path == *path && request.range.is_none() => {
                    FileAnswer::Found(text.as_bytes().into())
                }
                _ => answer(&self.content, &request, &self.config),
            };
            self.game.files.complete(request, answer);
        }
    }

    /// One tick, the player holding `held`.
    fn frame(&mut self, held: ButtonSet) {
        self.frame_both([held, ButtonSet::EMPTY]);
    }

    /// One tick, each person holding theirs.
    fn frame_both(&mut self, held: [ButtonSet; 2]) {
        self.frame_input(FrameInput {
            held,
            exit_held: false,
            ..FrameInput::NONE
        });
    }

    /// One tick with `input`, as a host read it.
    fn frame_input(&mut self, input: FrameInput) {
        let events = self.game.update(retro_mugen_game::TICK, input).unwrap();
        for event in &events {
            if let GameEvent::Warning(warning) = event {
                eprintln!("{warning}");
            }
        }
        self.note_logs(&events);
        self.serve();
        self.ticks += 1;
        self.note_screen();
    }

    fn tap(&mut self, button: PlayerButton) {
        self.frame(ButtonSet::EMPTY.with(button));
        self.frame(ButtonSet::EMPTY);
    }

    /// `person` presses and lets go of `button`.
    fn tap_as(&mut self, person: usize, button: PlayerButton) {
        let mut held = [ButtonSet::EMPTY; 2];
        held[person] = ButtonSet::EMPTY.with(button);
        self.frame_both(held);
        self.frame(ButtonSet::EMPTY);
    }

    /// Holds `input` for a tick, then nothing for one: a press of a pad's button.
    fn tap_input(&mut self, input: FrameInput) {
        self.frame_input(input);
        self.frame(ButtonSet::EMPTY);
    }

    fn idle(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.frame(ButtonSet::EMPTY);
        }
    }

    /// Notes each log among `events`.
    fn note_logs(&mut self, events: &[GameEvent]) {
        for event in events {
            if let GameEvent::PlayLog { number, text, finished } = event {
                self.logs.push(LogSeen {
                    number: *number,
                    text: text.clone(),
                    finished: *finished,
                });
            }
        }
    }

    /// Notes each screen as it starts.
    fn note_screen(&mut self) {
        let seen = match self.game.screen() {
            Screen::Versus(state) => Some(Seen::Versus {
                opponent: state.parameters.leader(1).character.reference,
                match_number: state.parameters.match_number,
            }),
            Screen::Victory(_) => Some(Seen::Victory),
            Screen::Fight(state) if matches!(state.scene, Some(CombatScene::Continue { .. })) => Some(Seen::Continue),
            Screen::Storyboard(StoryboardScreen { kind, .. }) => Some(Seen::Storyboard(match kind {
                StoryboardKind::Intro { .. } => "intro",
                StoryboardKind::CharacterIntro { .. } => "character intro",
                StoryboardKind::CharacterEnding { .. } => "character ending",
                StoryboardKind::DefaultEnding => "default ending",
                StoryboardKind::Credits => "credits",
                StoryboardKind::GameOver => "game over",
            })),
            Screen::Title(_) => Some(Seen::Title),
            _ => None,
        };
        if let Some(seen) = seen {
            if self.seen.last() != Some(&seen) {
                self.seen.push(seen);
            }
        }
    }

    /// What the player holds on this tick: in a fight, as it plays; elsewhere nothing.
    fn player_buttons(&mut self) -> ButtonSet {
        match (self.game.screen(), self.game.fight(), self.player) {
            (Screen::Fight(state), Some(fight), Player::Attacking) if state.scene.is_none() => self
                .buttons
                .next_for_person(&state.fight, &fight.data(), &fight.briefs, 0),
            _ => ButtonSet::EMPTY,
        }
    }

    /// What both people hold on this tick.
    fn people_buttons(&mut self) -> [ButtonSet; 2] {
        let first = self.player_buttons();
        let second = match (self.game.screen(), self.game.fight(), self.second) {
            (Screen::Fight(state), Some(fight), Player::Attacking) if state.scene.is_none() => self
                .second_buttons
                .next_for_person(&state.fight, &fight.data(), &fight.briefs, 1),
            _ => ButtonSet::EMPTY,
        };
        [first, second]
    }

    /// Plays until `reached`, saving, restoring and playing the state again now and then.
    fn play_until(&mut self, reached: impl Fn(&Screen) -> bool) {
        let start = self.ticks;
        while !reached(self.game.screen()) {
            assert!(
                self.ticks - start < MOST_TICKS,
                "never reached; on {:?}, now {}",
                self.seen,
                screen_name(self.game.screen())
            );
            if self.ticks.is_multiple_of(TICKS_BETWEEN_ROLLBACKS) {
                self.save_restore_and_replay();
            }
            let held = self.people_buttons();
            self.frame_both(held);
        }
    }

    /// Saves the game's state, plays on, then restores the save and plays the same ticks again
    /// from it, by the state alone: each tick must come out the same. Only while nothing
    /// arrives that the screen waits for; a stretch ends early where a fight's scene begins.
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
            self.note_logs(&events);
            self.serve();
            self.ticks += 1;
            self.note_screen();
            states.push(self.game.state().clone());
            let state = self.game.state();
            if std::mem::discriminant(&state.screen) != std::mem::discriminant(&saved.screen)
                || state.wanted_storyboard() != saved.wanted_storyboard()
            {
                // The screen changed, or the storyboard it plays: what it loads next isn't the
                // data the save played with.
                return;
            }
            if scene_of(&state.screen) != scene_of(&saved.screen) {
                // A fight's scene began, which a run waits for and acts on from its first tick:
                // played on past it, a continue screen would have faded in unseen. The screen is
                // the same and so is what it loaded, so the shorter stretch is still compared.
                break;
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

    /// From the title: Arcade, and the cell under the cursor.
    fn start_arcade(&mut self, player: Player) {
        self.player = player;
        // The title's menu takes presses once its fade-in is over.
        self.play_until(|screen| matches!(screen, Screen::Title(title) if title.is_waiting()));
        // The title starts on Arcade.
        self.tap(PlayerButton::A);
        self.play_until(|screen| matches!(screen, Screen::Select(_)));
        self.choose_character();
    }

    /// Plays to the title, continuing after any match lost.
    fn play_to_the_title(&mut self) {
        let continuing = |screen: &Screen| matches!(screen, Screen::Fight(state) if matches!(state.scene, Some(CombatScene::Continue { .. })));
        loop {
            self.play_until(|screen| matches!(screen, Screen::Title(_)) || continuing(screen));
            if !continuing(self.game.screen()) {
                return;
            }
            for _ in 0..30 {
                self.frame(ButtonSet::EMPTY);
            }
            self.tap(PlayerButton::A);
            self.play_until(|screen| matches!(screen, Screen::Select(_)));
            self.choose_character();
        }
    }

    fn choose_character(&mut self) {
        // Wait out the select screen's fade-in.
        for _ in 0..30 {
            self.frame(ButtonSet::EMPTY);
        }
        self.tap(PlayerButton::A);
    }

    /// From the settled title, the first person chooses `item`, and the select screen settles.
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
            self.tap(PlayerButton::Down);
        }
        self.tap(PlayerButton::A);
        self.play_until(|screen| matches!(screen, Screen::Select(_)));
        self.idle(SETTLE_TICKS);
    }

    /// Team arcade from the title, the first person playing as `player`: `own`, Simul or
    /// Single, the cell under the cursor for each pick, then the computer's team in turns of
    /// `members`.
    fn start_team_arcade(&mut self, player: Player, own: TeamMode, members: usize) {
        self.player = player;
        self.choose_on_the_title(MainMenuOption::TeamArcade);
        assert_eq!(self.game.state().mode, SelectMode::TeamArcade { side: FIRST });
        // Follows Ikemen-GO: a team menu starts on its first item, Single, with Simul under it.
        if own == TeamMode::Simul {
            self.tap(PlayerButton::Down);
        }
        self.tap(PlayerButton::A);
        for _ in 0..picks_of(own) {
            self.tap(PlayerButton::A);
        }
        self.choose_turns_for_the_computer(members);
    }

    /// Team co-op from the title, chosen by the first person, who plays as `first` beside the
    /// second, who plays as `second`: the cell under the cursor for the first, the next for the
    /// second, then the computer's team, `computer`, of two in turns.
    fn start_team_coop(&mut self, first: Player, second: Player, computer: TeamMode) {
        self.player = first;
        self.second = second;
        self.choose_on_the_title(MainMenuOption::TeamCoop);
        assert_eq!(self.game.state().mode, SelectMode::TeamCoop { side: FIRST });
        self.tap_as(FIRST, PlayerButton::A);
        self.tap_as(SECOND, PlayerButton::Right);
        self.tap_as(SECOND, PlayerButton::A);
        match computer {
            // Follows Ikemen-GO: the menu starts on its first item, Single, with Simul under it.
            TeamMode::Single => self.tap(PlayerButton::A),
            TeamMode::Simul => {
                self.tap(PlayerButton::Down);
                self.tap(PlayerButton::A);
            }
            TeamMode::Turns => self.choose_turns_for_the_computer(TURNS_START),
        }
    }

    /// Plays until the round is fought, each person as they play.
    fn play_until_the_round_is_fought(&mut self) {
        self.play_until(
            |screen| matches!(screen, Screen::Fight(state) if state.fight.round.phase() == mugen_fight::RoundPhase::Fight),
        );
    }

    /// Who plays each member of the people's team, and as which character.
    fn people(&self) -> Vec<(PlayedBy, CharacterReference)> {
        self.fight().parameters.teams[FIRST]
            .members()
            .iter()
            .map(|member| (member.played_by, member.character.reference))
            .collect()
    }

    /// On the computer's team menu, starting on its first item, Single, as Ikemen-GO's does:
    /// Turns, the third, of `members`, which grow with Left on the second side's layout.
    fn choose_turns_for_the_computer(&mut self, members: usize) {
        self.tap(PlayerButton::Down);
        self.tap(PlayerButton::Down);
        for _ in TURNS_START..members {
            self.tap(PlayerButton::Left);
        }
        self.tap(PlayerButton::A);
    }

    /// After a continue: the menus confirm themselves, and the first person picks `own`'s
    /// characters again.
    fn pick_again(&mut self, own: TeamMode) {
        self.play_until(|screen| matches!(screen, Screen::Select(_)));
        self.idle(SETTLE_TICKS);
        for _ in 0..picks_of(own) {
            self.tap(PlayerButton::A);
        }
    }

    /// Plays to the title, continuing after any match lost.
    fn play_team_arcade_to_the_title(&mut self) {
        loop {
            self.play_until(|screen| matches!(screen, Screen::Title(_)) || is_continue(screen));
            if !is_continue(self.game.screen()) {
                return;
            }
            self.idle(SETTLE_TICKS);
            self.tap(PlayerButton::A);
            self.pick_again(TeamMode::Simul);
        }
    }

    fn fight(&self) -> &retro_mugen_game::CombatScreenState {
        match self.game.screen() {
            Screen::Fight(state) => state,
            other => panic!("a fight, not {}", screen_name(other)),
        }
    }
}

/// How many characters a team of `mode` picks here: two in Simul, one alone.
fn picks_of(mode: TeamMode) -> usize {
    match mode {
        TeamMode::Simul => 2,
        TeamMode::Single | TeamMode::Turns => 1,
    }
}

/// Which scene a fight shows over its stage, if any: the continue screen, say.
fn scene_of(screen: &Screen) -> Option<std::mem::Discriminant<CombatScene>> {
    match screen {
        Screen::Fight(state) => state.scene.as_ref().map(std::mem::discriminant),
        _ => None,
    }
}

fn is_continue(screen: &Screen) -> bool {
    matches!(screen, Screen::Fight(state) if matches!(state.scene, Some(CombatScene::Continue { .. })))
}

fn screen_name(screen: &Screen) -> String {
    match screen {
        Screen::Fight(state) => format!(
            "a fight: phase {:?} for {:?}, over {}, scene {}, round {}, time left {}, slow {:?}, pauses {:?}, \
             assertions {:?}, demo {:?}, rules {:?}, states {:?}, lives {:?}, result {:?}",
            state.fight.round.phase(),
            state.fight.round.fight_ticks().or(state.fight.round.ending_ticks()),
            state.fight.score.is_over(),
            state.scene.is_some(),
            state.fight.score.round_number,
            state.fight.round.time_left,
            state.fight.round.slow_motion,
            state.fight.pauses,
            state.fight.assertions,
            state.demo,
            state.fight.rules,
            state
                .fight
                .players
                .roots()
                .iter()
                .map(|player| player.state_index)
                .collect::<Vec<_>>(),
            state
                .fight
                .players
                .roots()
                .iter()
                .map(|player| player.life())
                .collect::<Vec<_>>(),
            state.fight.round.result(),
        ),
        Screen::Versus(state) => format!("versus, tick {}", state.tick),
        other => format!("{:?}", std::mem::discriminant(other)),
    }
}

fn versus_matches(seen: &[Seen]) -> Vec<(CharacterReference, Option<i32>)> {
    seen.iter()
        .filter_map(|seen| match seen {
            Seen::Versus { opponent, match_number } => Some((*opponent, *match_number)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_won_run_meets_its_opponents_in_order_and_ends_with_the_characters_ending() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content.clone(), "data/mugen1/system.def", 1);
    run.start_arcade(Player::Attacking);
    run.play_until(|screen| matches!(screen, Screen::Versus(_)));
    let roster = run
        .game
        .state()
        .arcade
        .as_ref()
        .expect("a run")
        .roster
        .opponents
        .clone();
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "won run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );

    let matches = versus_matches(&run.seen);
    assert_eq!(roster.len(), 2, "the stock roster's two characters, both of order 1");
    let expected: Vec<_> = roster
        .iter()
        .zip(1..)
        .map(|(opponent, number)| (*opponent, Some(number)))
        .collect();
    assert_eq!(matches, expected, "each opponent in the order drawn, numbered");
    let victories = run.seen.iter().filter(|seen| **seen == Seen::Victory).count();
    assert_eq!(victories, 1, "between the matches, not after the last");
    assert!(run.seen.contains(&Seen::Storyboard("character intro")));
    assert!(run.seen.contains(&Seen::Storyboard("character ending")));
    assert!(!run.seen.contains(&Seen::Continue));
    assert_eq!(run.seen.last(), Some(&Seen::Title));
    assert!(run.game.state().arcade.is_none(), "the run is over");
    assert!(run.game.session().is_none(), "and what it loaded has gone");
    assert!(run.rollbacks > 10, "{} rollbacks", run.rollbacks);
    let counters = run.game.move_catalogs.counters;
    assert_eq!(counters.rehearsed, 2, "each of the stock roster's characters, once");
    assert_eq!(
        counters.rehearsed + counters.rehearsals_kept,
        counters.catalogs,
        "and every other time one was read, its rehearsed catalog was the one kept"
    );
    assert_eq!(
        counters.dropped + counters.failed,
        0,
        "every job the run's workers were given came back and was waited for"
    );
    assert_eq!(run.game.move_catalogs.outstanding(), 0, "and none is left at the desk");
    assert!(
        counters.rehearsals_kept > 0,
        "the player's own character is met in the run"
    );

    // The same again, from the same seed, goes the same way.
    let mut again = Run::new(content, "data/mugen1/system.def", 1);
    again.start_arcade(Player::Attacking);
    again.play_until(|screen| matches!(screen, Screen::Versus(_)));
    again.play_until(|screen| matches!(screen, Screen::Title(_)));
    assert_eq!(again.seen, run.seen);
    assert_eq!(again.ticks, run.ticks);
}

#[test]
fn the_computer_of_a_runs_next_match_knows_what_the_last_learned_of_the_person() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    run.start_arcade(Player::Attacking);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert!(
        run.game.state().habits_of_people.is_empty(),
        "nothing is known of someone who just chose a mode"
    );
    let persons_character = |run: &Run| {
        let character = run.fight().fight.players[FIRST].character;
        let fight = run.game.fight().expect("the fight's files");
        fight.data().characters.get(character).moves.digest()
    };
    let first_character = persons_character(&run);

    // The first match is won, and what its computer learned of the person is kept.
    run.play_until(|screen| matches!(screen, Screen::Victory(_)));
    let learned = run.game.state().habits_of_people;
    let of_the_person = learned
        .of_character(first_character)
        .expect("something learned of the person's character");

    // The second match's computer starts from it: its intro adds nothing.
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_eq!(persons_character(&run), first_character, "a run keeps its character");
    let computer = run.fight().computers.player(SECOND).expect("the computer's player");
    assert_eq!(computer.opponent_habits(), of_the_person);

    // The title lets go of it: whoever chooses a mode there is someone new.
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    assert!(run.game.state().habits_of_people.is_empty());
    assert!(run.rollbacks > 10, "{} rollbacks", run.rollbacks);
}

/// More than the log of a match of two quick rounds takes: a third of the megabyte a host
/// keeps for one, so that a match three times as long still fits.
const MOST_BYTES_OF_A_SHORT_MATCH: usize = 340 * 1024;

/// The kind of a log's line, which is its first field: `{"t":"kind",`.
fn kind_of(line: &str) -> &str {
    let rest = line.strip_prefix("{\"t\":\"").expect("a line starts with its kind");
    assert!(line.ends_with('}'), "a line is one object: {line}");
    rest.split('"').next().expect("a kind")
}

/// The number a line holds under `key`.
fn number_in(line: &str, key: &str) -> Option<i64> {
    let after = line.split(&format!("\"{key}\":")).nth(1)?;
    let end = after
        .find(|character: char| character != '-' && !character.is_ascii_digit())
        .unwrap_or(after.len());
    after[..end].parse().ok()
}

#[test]
fn each_match_of_a_run_leaves_a_log_of_how_it_was_played() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content.clone(), "data/mugen1/system.def", 1);
    run.game.play_log.set_recording(true);
    run.start_arcade(Player::Attacking);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));

    let finished: Vec<&LogSeen> = run.logs.iter().filter(|log| log.finished).collect();
    let numbers: Vec<u32> = finished.iter().map(|log| log.number).collect();
    assert_eq!(numbers, [1, 2], "one log for each match of the stock run, in order");
    for log in &finished {
        let lines: Vec<&str> = log.text.lines().collect();
        let count = |kind: &str| lines.iter().filter(|line| kind_of(line) == kind).count();
        assert_eq!(kind_of(lines[0]), "match", "a log starts by saying what the match is");
        assert!(lines[0].contains("\"policy\":"), "{}", lines[0]);
        assert!(lines[0].contains("\"mode\":\"Arcade"), "{}", lines[0]);
        assert_eq!(count("match"), 1);
        assert_eq!(count("player"), 2, "both root players are told of");
        let people = lines.iter().filter(|line| line.contains("\"played_by\":\"person\""));
        assert_eq!(people.count(), 1);
        let computers: Vec<&&str> = lines
            .iter()
            .filter(|line| line.contains("\"played_by\":\"computer\""))
            .collect();
        assert_eq!(computers.len(), 1);
        assert!(computers[0].contains("\"moves_digest\":\""), "{}", computers[0]);
        assert!(count("round") >= 2, "the person won two rounds at least");
        assert_eq!(count("round"), count("round_end"), "every round that was fought ended");
        assert_eq!(
            count("habits"),
            count("round_end"),
            "what the computer learned, round by round"
        );
        assert_eq!(count("counts"), count("round_end"));
        assert_eq!(count("match_end"), 1);
        assert_eq!(count("match_left"), 0);
        // What the computer watched of its one enemy's moves, once, as the match is won.
        assert_eq!(count("watched"), 1);
        let watched = lines.iter().find(|line| kind_of(line) == "watched").unwrap();
        assert!(
            number_in(watched, "sightings").is_some_and(|sightings| sightings > 0),
            "{watched}"
        );
        assert!(watched.contains("\"of\":"), "{watched}");
        eprintln!("match {}: what was watched, {} bytes", log.number, watched.len());
        assert_eq!(count("cut_short"), 0, "a match of this length has the room");
        let end = lines.iter().find(|line| kind_of(line) == "match_end").unwrap();
        assert_eq!(number_in(end, "winner"), Some(FIRST as i64), "the person's side won");
        for kind in ["in", "st", "life", "ai", "out"] {
            assert!(count(kind) > 10, "{} lines of {kind}", count(kind));
        }
        // A computer's decisions are told with what it expected, and outcomes with what came.
        let decision = lines.iter().find(|line| kind_of(line) == "ai").unwrap();
        assert!(decision.contains("\"action\":\"") && decision.contains("\"expected\":"));
        // Each says whether it was made while the computer's player could do anything, and
        // the counts at a round's end split the decisions the same way.
        let decisions = lines.iter().filter(|line| kind_of(line) == "ai");
        assert!(decisions.clone().all(|line| line.contains("\"helpless\":")));
        assert!(decisions.clone().any(|line| line.contains("\"helpless\":false")));
        let counts = lines.iter().rfind(|line| kind_of(line) == "counts").unwrap();
        assert_eq!(
            number_in(counts, "decisions_free")
                .zip(number_in(counts, "decisions_helpless"))
                .map(|(free, helpless)| free + helpless),
            number_in(counts, "decisions"),
            "{counts}"
        );
        // Each says whether it was what was chosen for getting up, and the counts say how
        // many were, with the falls the computer's player had a way out of, those it
        // pressed for it in, and those it was seen out of on its feet or in the air.
        assert!(decisions.clone().all(|line| line.contains("\"for_getting_up\":")));
        // Each says which enemy it was made against: here the one enemy there is.
        assert!(decisions.clone().all(|line| line.contains("\"against\":")));
        let for_getting_up = decisions.filter(|line| line.contains("\"for_getting_up\":true"));
        assert_eq!(
            Some(for_getting_up.count() as i64),
            number_in(counts, "wake_up_choices"),
            "{counts}"
        );
        let counted = |key: &str| number_in(counts, key).unwrap_or_else(|| panic!("no {key} in {counts}"));
        // A press made in the move before is counted as a cancel, as format 4 names it, and
        // never under the name the formats before it gave it.
        assert!(counted("cancels_entered") <= counted("cancels_tried"), "{counts}");
        assert_eq!(number_in(counts, "links_tried"), None, "{counts}");
        assert!(
            counted("recoveries_tried") <= counted("falls_with_a_way_out"),
            "{counts}"
        );
        // A fall is tried once and recovered from once, and a line is written for each.
        let recover = |what: &str| {
            let said = format!("\"what\":\"{what}\"");
            let lines = lines.iter().filter(|line| kind_of(line) == "recover");
            lines.filter(|line| line.contains(&said)).count() as i64
        };
        assert_eq!(recover("tried"), counted("recoveries_tried"), "{counts}");
        assert_eq!(recover("ground"), counted("ground_recoveries"), "{counts}");
        assert_eq!(recover("air"), counted("air_recoveries"), "{counts}");
        // What its falls cost it is told with the share of them it presses in by now, which
        // is never above a hundred.
        for key in ["declined_falls_costed", "declined_cost", "ground_cost", "air_cost"] {
            assert!(counted(key) >= 0, "{counts}");
        }
        // Of the tries counted, no more came to a recovery than there were.
        for way in ["ground", "air"] {
            let tries = counted(&format!("{way}_tries_costed"));
            assert!(counted(&format!("{way}_tries_recovered")) <= tries, "{counts}");
        }
        assert!((0..=100).contains(&counted("ground_percent")), "{counts}");
        assert!((0..=100).contains(&counted("recovery_percent")), "{counts}");
        let outcome = lines.iter().find(|line| kind_of(line) == "out").unwrap();
        assert!(outcome.contains("\"came_to\":"), "{outcome}");
        // Ticks never go back.
        let ticks: Vec<i64> = lines.iter().filter_map(|line| number_in(line, "tick")).collect();
        assert!(ticks.windows(2).all(|pair| pair[0] <= pair[1]));
        // The score a round's end tells of has the round in it.
        let mut round_ends = lines.iter().filter(|line| kind_of(line) == "round_end");
        assert!(round_ends
            .clone()
            .all(|line| number_in(line, "winner") == Some(FIRST as i64)));
        assert!(round_ends.next_back().unwrap().contains("\"wins\":[2,0]"));
        assert!(log.text.len() < MOST_BYTES_OF_A_SHORT_MATCH, "{} bytes", log.text.len());
        eprintln!("match {}: {} lines, {} bytes", log.number, lines.len(), log.text.len());
    }
    // A log is handed over as each round ends too, in case the game is closed before the
    // match is over: each time, what was handed over before and more.
    for number in numbers {
        let of_match: Vec<&LogSeen> = run.logs.iter().filter(|log| log.number == number).collect();
        assert!(of_match.len() >= 3, "{} hand-overs of match {number}", of_match.len());
        assert!(of_match.windows(2).all(|pair| pair[1].text.starts_with(&pair[0].text)));
        assert!(of_match.last().unwrap().finished);
        assert_eq!(of_match.iter().filter(|log| log.finished).count(), 1);
    }

    // Recording watches the game and changes nothing in it: the same run without it goes the
    // same way, and hands over no log.
    let mut unrecorded = Run::new(content, "data/mugen1/system.def", 1);
    unrecorded.start_arcade(Player::Attacking);
    unrecorded.play_until(|screen| matches!(screen, Screen::Title(_)));
    assert_eq!(unrecorded.seen, run.seen);
    assert_eq!(unrecorded.ticks, run.ticks);
    assert!(unrecorded.logs.is_empty());

    // For whoever wants to look at one: RETRO_MUGEN_PLAY_LOG_OUT names a file to write the
    // first log to.
    if let Some(out) = std::env::var_os("RETRO_MUGEN_PLAY_LOG_OUT") {
        std::fs::write(out, &finished[0].text).unwrap();
    }
}

#[test]
fn a_lost_run_continues_against_the_same_opponent_then_ends_with_game_over() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    // The KFM motif has a logo, an intro, a continue screen and game over.
    let mut run = Run::new(content, "data/kfm/system.def", 4);
    run.start_arcade(Player::Idle);
    let is_continue = |screen: &Screen| matches!(screen, Screen::Fight(state) if matches!(state.scene, Some(CombatScene::Continue { .. })));
    run.play_until(is_continue);
    let first = run.game.state().arcade.as_ref().expect("still a run").current;
    // Yes: the same opponent, from select.
    for _ in 0..60 {
        run.frame(ButtonSet::EMPTY);
    }
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    run.choose_character();
    run.play_until(is_continue);
    assert_eq!(
        run.game.state().arcade.as_ref().unwrap().current,
        first,
        "the same match again"
    );
    // No: game over, then the intro, then the title.
    run.tap(PlayerButton::Right);
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "lost run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );

    let matches = versus_matches(&run.seen);
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0], matches[1], "the same opponent, still match 1");
    assert_eq!(matches[0].1, Some(1));
    let continues = run.seen.iter().filter(|seen| **seen == Seen::Continue).count();
    assert_eq!(continues, 2);
    // The character intro plays once, after the run's first choice: choosing again to continue
    // doesn't play it again.
    let intros = run
        .seen
        .iter()
        .filter(|seen| **seen == Seen::Storyboard("character intro"))
        .count();
    assert_eq!(intros, 1, "{:?}", run.seen);
    let tail: Vec<&Seen> = run.seen.iter().rev().take(3).collect();
    assert_eq!(
        tail,
        [&Seen::Title, &Seen::Storyboard("intro"), &Seen::Storyboard("game over")],
        "game over, the intro, the title"
    );
    assert!(run.game.state().arcade.is_none());
}

#[test]
fn a_lost_run_without_the_continue_screen_ends_with_game_over() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    // The KFM motif with its continue screen disabled: nobody can answer Yes.
    const ENABLED: &str = "[Continue Screen]\nenabled = 1";
    let mut run = Run::with_edited_motif(content, "data/kfm/system.def", 4, |text| {
        let text = text.replace("\r\n", "\n");
        assert!(text.contains(ENABLED), "the stock continue screen");
        text.replace(ENABLED, "[Continue Screen]\nenabled = 0")
    });
    assert!(!run.game.resources().unwrap().motif.continue_screen.enabled);
    run.start_arcade(Player::Idle);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!("lost run without continuing: {:?}", run.seen);
    assert!(!run.seen.contains(&Seen::Continue), "{:?}", run.seen);
    assert_eq!(versus_matches(&run.seen).len(), 1, "one match, lost");
    assert!(!run.seen.contains(&Seen::Victory), "{:?}", run.seen);
    let tail: Vec<&Seen> = run.seen.iter().rev().take(3).collect();
    assert_eq!(
        tail,
        [&Seen::Title, &Seen::Storyboard("intro"), &Seen::Storyboard("game over")],
        "game over, the intro, the title"
    );
    assert!(run.game.state().arcade.is_none());
}

#[test]
fn memory_doesnt_climb_from_one_run_to_the_next() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    let mut held_at_title = Vec::new();
    for _ in 0..3 {
        run.start_arcade(Player::Attacking);
        run.play_until(|screen| matches!(screen, Screen::Versus(_)));
        run.play_to_the_title();
        // Files let go of are dropped once their answers are in.
        for _ in 0..10 {
            run.frame(ButtonSet::EMPTY);
        }
        held_at_title.push(live_bytes());
    }
    eprintln!("held at the title after each run: {held_at_title:?}");
    assert!(
        held_at_title[2] - held_at_title[1] < MEMORY_LEFT_PER_RUN,
        "{held_at_title:?}"
    );
}

/// The people's team in team arcade, `own`: the first person's leader, and in Simul the
/// computer's partner, against the computer's in turns of `members`.
fn assert_team_arcade(run: &Run, own: TeamMode, members: usize) {
    let fight = run.fight();
    let teams = fight.parameters.teams;
    assert_eq!((teams[0].mode, teams[1].mode), (own, TeamMode::Turns));
    let level = teams[1].leader().played_by;
    assert!(matches!(level, PlayedBy::Computer { .. }));
    let mut people = vec![PlayedBy::Person { input: FIRST }, level];
    people.truncate(picks_of(own));
    assert_eq!(
        teams[0]
            .members()
            .iter()
            .map(|member| member.played_by)
            .collect::<Vec<_>>(),
        people,
        "a partner at the computer team's level"
    );
    assert!(teams[1].members().iter().all(|member| member.played_by == level));
    let data = run.game.fight().unwrap().data();
    assert_eq!(data.home_side, 1, "IsHomeTeam is the computer's");
    let run_state = run.game.state().arcade.as_ref().expect("a run");
    assert_eq!(
        run_state.computer_team,
        TeamChoice {
            mode: TeamMode::Turns,
            character_count: members
        }
    );
    assert_eq!(
        teams[1]
            .members()
            .iter()
            .map(|member| member.character.reference)
            .collect::<Vec<_>>(),
        run_state.current.opponents()
    );
}

#[test]
fn a_won_team_arcade_run_meets_the_computers_team_and_ends_with_the_leaders_ending() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    run.start_team_arcade(Player::Attacking, TeamMode::Simul, TURNS_START);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_team_arcade(&run, TeamMode::Simul, TURNS_START);
    let roster = run.game.state().arcade.as_ref().unwrap().roster.opponents.clone();
    assert_eq!(
        roster.len(),
        2,
        "the stock team.maxmatches' four teams of order 1 take both characters once"
    );
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "won team arcade run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );

    let matches = versus_matches(&run.seen);
    assert_eq!(
        matches,
        [(roster[0], Some(1))],
        "one match, against the team's first member"
    );
    assert!(run.seen.contains(&Seen::Storyboard("character intro")));
    assert!(
        run.seen.contains(&Seen::Storyboard("character ending")),
        "{:?}",
        run.seen
    );
    assert!(!run.seen.contains(&Seen::Continue));
    assert_eq!(run.seen.last(), Some(&Seen::Title));
    assert!(run.game.state().arcade.is_none(), "the run is over");
    assert!(run.game.session().is_none());
    assert!(run.rollbacks > 10, "{} rollbacks", run.rollbacks);
}

/// The text a line holds under `key`.
fn text_in<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let after = line.split(&format!("\"{key}\":\"")).nth(1)?;
    after.split('"').next()
}

/// The fewest decisions each member of the computer's team has to have logged for the log
/// to show where one's fighting ends and the next one's begins.
const FEWEST_DECISIONS_OF_A_MEMBER: usize = 3;

#[test]
fn a_log_says_who_fights_when_the_next_member_of_a_team_in_turns_comes_in() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    run.game.play_log.set_recording(true);
    run.start_team_arcade(Player::Attacking, TeamMode::Single, TURNS_START);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));

    let log = run.logs.iter().find(|log| log.finished).expect("the match's log");
    let lines: Vec<&str> = log.text.lines().collect();
    let computers: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| kind_of(line) == "player" && line.contains("\"played_by\":\"computer\""))
        .map(|(index, line)| (index, *line))
        .collect();
    assert_eq!(
        computers.len(),
        2,
        "the team's two members, each told of once: {computers:?}"
    );
    let (first_index, first) = computers[0];
    let (second_index, second) = computers[1];
    assert_eq!(
        number_in(first, "slot"),
        number_in(second, "slot"),
        "they fight in one slot"
    );
    assert_ne!(
        text_in(first, "name"),
        text_in(second, "name"),
        "and are two characters"
    );
    assert_ne!(text_in(first, "moves_digest"), text_in(second, "moves_digest"));
    assert!(number_in(second, "tick") > number_in(first, "tick"));
    // The second is told of where it comes in: after the first's fighting, before its own.
    let decisions_between = lines[first_index..second_index]
        .iter()
        .filter(|line| kind_of(line) == "ai")
        .count();
    let decisions_after = lines[second_index..]
        .iter()
        .filter(|line| kind_of(line) == "ai")
        .count();
    // A member that is beaten quickly decides little: it decides nothing while it is hit or
    // down, and the easiest level takes its time once it is up.
    let some = |decisions: usize| decisions >= FEWEST_DECISIONS_OF_A_MEMBER;
    assert!(
        some(decisions_between) && some(decisions_after),
        "{decisions_between}, {decisions_after}"
    );
    let slot = number_in(second, "slot");
    let first_state_after = lines[second_index..]
        .iter()
        .find(|line| kind_of(line) == "st" && number_in(line, "slot") == slot)
        .expect("the second member's states");
    assert!(number_in(first_state_after, "tick") >= number_in(second, "tick"));
    assert_eq!(lines.iter().filter(|line| kind_of(line) == "match_end").count(), 1);
}

#[test]
fn a_lost_team_arcade_run_continues_with_its_menus_set_then_ends_with_game_over() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    // One character alone, its person idle, against two in turns.
    let mut run = Run::new(content, "data/kfm/system.def", 4);
    run.start_team_arcade(Player::Idle, TeamMode::Single, TURNS_START);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_team_arcade(&run, TeamMode::Single, TURNS_START);
    run.play_until(is_continue);
    let first = run.game.state().arcade.as_ref().unwrap().current;
    run.idle(SETTLE_TICKS);
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    run.idle(1);
    let Screen::Select(select) = run.game.screen() else {
        unreachable!()
    };
    assert_eq!(
        select.players[0].team,
        Some(TeamChoice::SINGLE),
        "the person's menu confirmed what it chose by itself"
    );
    run.pick_again(TeamMode::Single);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_team_arcade(&run, TeamMode::Single, TURNS_START);
    run.play_until(is_continue);
    assert_eq!(
        run.game.state().arcade.as_ref().unwrap().current,
        first,
        "the same match again"
    );
    run.idle(SETTLE_TICKS);
    run.tap(PlayerButton::Right);
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "lost team arcade run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );

    let matches = versus_matches(&run.seen);
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0], matches[1], "the same opponents, still match 1");
    assert_eq!(run.seen.iter().filter(|seen| **seen == Seen::Continue).count(), 2);
    let tail: Vec<&Seen> = run.seen.iter().rev().take(3).collect();
    assert_eq!(
        tail,
        [&Seen::Title, &Seen::Storyboard("intro"), &Seen::Storyboard("game over")]
    );
    assert!(run.game.state().arcade.is_none());
    assert!(run.rollbacks > 10, "{} rollbacks", run.rollbacks);
}

#[test]
fn team_coops_partner_is_picked_and_played_by_the_second_person() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/kfm/system.def", 4);
    run.choose_on_the_title(MainMenuOption::TeamCoop);
    assert_eq!(run.game.state().mode, SelectMode::TeamCoop { side: FIRST });
    run.tap_as(FIRST, PlayerButton::A);
    run.tap_as(SECOND, PlayerButton::Right);
    run.tap_as(SECOND, PlayerButton::A);
    run.choose_turns_for_the_computer(TURNS_START);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let teams = run.fight().parameters.teams;
    assert_eq!(
        teams[0]
            .members()
            .iter()
            .map(|member| member.played_by)
            .collect::<Vec<_>>(),
        [PlayedBy::Person { input: FIRST }, PlayedBy::Person { input: SECOND }]
    );
    let roots = run.game.fight().unwrap().teams;
    assert_eq!(roots.roots()[1].player_number, 3, "the partner is P3");
    assert_eq!(roots.roots()[1].controller, Controller::Person { input: SECOND });

    // Once the round is fought, the second person's forward walks the partner, and the first
    // person's leader, left alone, doesn't walk.
    run.play_until(
        |screen| matches!(screen, Screen::Fight(state) if state.fight.round.phase() == mugen_fight::RoundPhase::Fight),
    );
    let mut partner_walked = false;
    for _ in 0..SETTLE_TICKS {
        run.frame_both([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)]);
        let roots = run.fight().fight.players.roots();
        partner_walked |= roots[1].state_number() == WALK_STATE;
        assert_ne!(
            roots[0].state_number(),
            WALK_STATE,
            "the leader isn't walked by the second person's keys"
        );
    }
    assert!(partner_walked, "the partner walks with the second person's keys");

    // Both people stand still from here, and lose: the continue screen shows them both, and only
    // the first person answers it. Where each stood and faced on the last tick fought is kept.
    let last_fought = std::cell::Cell::new(None);
    run.play_until(|screen| {
        if let Screen::Fight(state) = screen {
            if state.scene.is_none() {
                let roots = state.fight.players.roots();
                last_fought.set(Some([0, 1].map(|slot| (roots[slot].position.x, roots[slot].facing))));
            }
        }
        is_continue(screen)
    });
    let roots = run.fight().fight.players.roots();
    assert_eq!(
        roots.iter().map(|player| player.in_use).collect::<Vec<_>>(),
        [true, true, false]
    );
    // Follows Ikemen-GO: the continue screen only changes the people's states; each keeps where
    // the match left it and the way it faced, as the fight's own scene tests pin. The old
    // places the scene stood them in, the leader behind and the partner in front facing each
    // other, were a rule of our own that is gone.
    assert!(roots[..2].iter().all(|player| player.state_number() == CONTINUE_STATE));
    assert_eq!(
        Some([0, 1].map(|slot| (roots[slot].position.x, roots[slot].facing))),
        last_fought.get(),
        "the leader and the partner where the fight left them"
    );
    run.idle(SETTLE_TICKS);
    run.tap_as(SECOND, PlayerButton::Right);
    run.tap_as(SECOND, PlayerButton::A);
    run.idle(SETTLE_TICKS);
    assert!(is_continue(run.game.screen()), "the second person's keys don't answer");
    run.tap(PlayerButton::Right);
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "team co-op run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );
    let tail: Vec<&Seen> = run.seen.iter().rev().take(3).collect();
    assert_eq!(
        tail,
        [&Seen::Title, &Seen::Storyboard("intro"), &Seen::Storyboard("game over")]
    );
    assert!(run.game.state().arcade.is_none());
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}

/// Both people's team as team co-op has it: the first person's leader and the second's partner.
const BOTH_PEOPLE: [PlayedBy; 2] = [PlayedBy::Person { input: FIRST }, PlayedBy::Person { input: SECOND }];

/// For `ticks`, the second person holds forward and the first nothing: the partner walks, and
/// the leader doesn't.
fn assert_the_second_person_walks_the_partner_alone(run: &mut Run, ticks: usize) {
    let mut partner_walked = false;
    for _ in 0..ticks {
        run.frame_both([ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)]);
        let roots = run.fight().fight.players.roots();
        partner_walked |= roots[1].state_number() == WALK_STATE;
        assert_ne!(
            roots[0].state_number(),
            WALK_STATE,
            "the leader isn't walked by the second person's keys"
        );
    }
    assert!(partner_walked, "the partner walks with the second person's keys");
}

#[test]
fn a_team_coop_match_won_carries_both_people_into_the_next_and_its_log_names_them() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    run.game.play_log.set_recording(true);
    // Against one character at a time, the run is of the stock roster's two matches.
    run.start_team_coop(Player::Attacking, Player::Attacking, TeamMode::Single);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let first_people = run.people();
    assert_eq!(
        first_people.iter().map(|(played_by, _)| *played_by).collect::<Vec<_>>(),
        BOTH_PEOPLE
    );
    let first_opponents = run.fight().parameters.teams[SECOND].leader().character.reference;

    // The first match is won: no select screen comes before the second, which both people
    // go into as they were, each still playing their own character.
    run.play_until(|screen| matches!(screen, Screen::Victory(_)));
    assert!(!run.seen.contains(&Seen::Continue), "{:?}", run.seen);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_eq!(run.people(), first_people, "the same people as the same characters");
    assert_eq!(run.fight().parameters.match_number, Some(2));
    assert_ne!(
        run.fight().parameters.teams[SECOND].leader().character.reference,
        first_opponents,
        "against the next opponent"
    );
    let roots = run.game.fight().unwrap().teams;
    assert_eq!(
        roots.roots()[..2]
            .iter()
            .map(|root| root.controller)
            .collect::<Vec<_>>(),
        [
            Controller::Person { input: FIRST },
            Controller::Person { input: SECOND }
        ]
    );
    run.play_until_the_round_is_fought();
    assert_the_second_person_walks_the_partner_alone(&mut run, SETTLE_TICKS);

    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    eprintln!(
        "won team co-op run: {:?}, {} ticks, {} rollbacks",
        run.seen, run.ticks, run.rollbacks
    );
    assert!(!run.seen.contains(&Seen::Continue), "{:?}", run.seen);
    assert_eq!(
        versus_matches(&run.seen)
            .iter()
            .map(|(_, number)| *number)
            .collect::<Vec<_>>(),
        [Some(1), Some(2)]
    );
    assert!(
        run.seen.contains(&Seen::Storyboard("character ending")),
        "the leader's ending: {:?}",
        run.seen
    );
    assert!(run.game.state().arcade.is_none(), "the run is over");
    assert!(run.rollbacks > 10, "{} rollbacks", run.rollbacks);

    // Each match's log says how the teams fight, and which slot each person plays: their
    // `in` lines are of that slot's player.
    let finished: Vec<&LogSeen> = run.logs.iter().filter(|log| log.finished).collect();
    assert_eq!(finished.len(), 2, "one log for each match");
    for log in finished {
        let lines: Vec<&str> = log.text.lines().collect();
        let of_the_match = lines[0];
        assert_eq!(kind_of(of_the_match), "match");
        assert!(of_the_match.contains("\"mode\":\"TeamCoop"), "{of_the_match}");
        assert!(
            of_the_match.contains("\"team_modes\":[\"Simul\",\"Single\"]"),
            "{of_the_match}"
        );
        assert!(of_the_match.contains("\"team_members\":[2,1]"), "{of_the_match}");
        let players: Vec<&&str> = lines.iter().filter(|line| kind_of(line) == "player").collect();
        assert_eq!(players.len(), 3, "two people and the computer's one");
        for (person, player) in players[..2].iter().enumerate() {
            assert_eq!(text_in(player, "played_by"), Some("person"), "{player}");
            assert_eq!(number_in(player, "slot"), Some(person as i64), "{player}");
            assert_eq!(number_in(player, "person"), Some(person as i64), "{player}");
            assert_eq!(number_in(player, "side"), Some(FIRST as i64), "{player}");
        }
        assert_eq!(text_in(players[2], "played_by"), Some("computer"), "{}", players[2]);
        assert_eq!(number_in(players[2], "side"), Some(SECOND as i64));
        for person in [FIRST, SECOND] {
            let held = lines
                .iter()
                .filter(|line| kind_of(line) == "in" && number_in(line, "p") == Some(person as i64));
            assert!(held.count() > 10, "what person {person} held");
        }
        assert_eq!(lines.iter().filter(|line| kind_of(line) == "match_end").count(), 1);
        assert_eq!(lines.iter().filter(|line| kind_of(line) == "cut_short").count(), 0);
    }
}

#[test]
fn a_team_coop_run_continued_lets_both_pick_again_and_only_its_choosers_east_answers_or_leaves() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    // The motif whose roster has two characters, so that the second person can pick another.
    let mut run = Run::new(content, "data/mugen1/system.def", 4);
    run.choose_on_the_title(MainMenuOption::TeamCoop);
    assert_eq!(run.game.state().mode, SelectMode::TeamCoop { side: FIRST });
    let is_select = |run: &Run| matches!(run.game.screen(), Screen::Select(state) if !state.fade.is_fading_out());

    // On the select screen the second person's East, which picks nothing, doesn't go back.
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert!(is_select(&run), "before anyone picked");
    run.tap_as(FIRST, PlayerButton::A);
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert!(is_select(&run), "while the second person picks");
    run.tap_as(SECOND, PlayerButton::Right);
    run.tap_as(SECOND, PlayerButton::A);
    run.choose_turns_for_the_computer(TURNS_START);

    // On the versus screen the second person's East neither goes back nor skips it: the screen
    // goes on as it was, and the fight comes with the run still on.
    run.play_until(|screen| matches!(screen, Screen::Versus(_)));
    let versus_fades_out = |run: &Run| match run.game.screen() {
        Screen::Versus(state) => state.fade.is_fading_out(),
        other => panic!("the versus screen, not {}", screen_name(other)),
    };
    run.idle(VERSUS_SETTLE_TICKS);
    run.tap_input(pad_east(SECOND));
    run.idle(VERSUS_SETTLE_TICKS);
    assert!(!versus_fades_out(&run), "the second person's East leaves the screen be");
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let first_people = run.people();
    let first_match = run.game.state().arcade.as_ref().expect("a run").current;

    // The second person pauses with Start: the first person's East, their fighter's B, doesn't
    // leave the fight, and any Start lets it go on.
    run.play_until_the_round_is_fought();
    run.tap_input(pad_start(SECOND));
    assert!(run.fight().paused);
    let tick = run.fight().fight.tick;
    run.tap_input(pad_east(FIRST));
    run.idle(SETTLE_TICKS);
    assert!(
        run.fight().paused && !run.fight().fade.is_fading_out(),
        "not the pad that paused"
    );
    assert_eq!(run.fight().fight.tick, tick, "the fight stands still");
    assert!(run.game.state().arcade.is_some(), "and the run goes on");
    run.tap_input(pad_start(FIRST));
    assert!(!run.fight().paused, "any Start unpauses");

    // Both stand still and lose. East pressed on either pad as the continue screen fades in,
    // left over from the fight, answers nothing; nor does the second person's once it has.
    run.play_until(is_continue);
    let choice = |run: &Run| match &run.fight().scene {
        Some(CombatScene::Continue { state, .. }) => (state.choice, state.fade.is_fading_out()),
        _ => panic!("the continue screen"),
    };
    run.tap_input(pad_east(FIRST));
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert_eq!(
        choice(&run),
        (ContinueChoice::Yes, false),
        "East while it fades in answers nothing"
    );
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert_eq!(
        choice(&run),
        (ContinueChoice::Yes, false),
        "the second person's East answers nothing"
    );

    // The first person answers Yes: both pick again, the second person another character,
    // and the same opponents come back.
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    run.idle(SETTLE_TICKS);
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert!(is_select(&run), "the second person's East still doesn't go back");
    run.tap_as(FIRST, PlayerButton::A);
    // The second person's cursor is on the cell they picked last, and moves back.
    run.idle(SETTLE_TICKS);
    run.tap_as(SECOND, PlayerButton::Left);
    run.tap_as(SECOND, PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let people = run.people();
    assert_eq!(
        people.iter().map(|(played_by, _)| *played_by).collect::<Vec<_>>(),
        BOTH_PEOPLE,
        "both people play again"
    );
    assert_eq!(people[0], first_people[0], "the first person picked the same");
    assert_ne!(people[1].1, first_people[1].1, "the second person picked another");
    assert_eq!(
        run.game.state().arcade.as_ref().expect("the run goes on").current,
        first_match,
        "the same match again"
    );
    run.play_until_the_round_is_fought();
    assert_the_second_person_walks_the_partner_alone(&mut run, SETTLE_TICKS);

    // The first person pauses: the second person's East leaves nothing, and the first's
    // leaves the fight for the mode's select screen, where the run starts over.
    run.tap_input(pad_start(FIRST));
    assert!(run.fight().paused);
    run.tap_input(pad_east(SECOND));
    run.idle(SETTLE_TICKS);
    assert!(run.fight().paused && !run.fight().fade.is_fading_out());
    run.frame_input(pad_east(FIRST));
    assert!(run.fight().fade.is_fading_out(), "the pad that paused leaves");
    // Follows Ikemen-GO, where leaving ends the match at once: the fight is gone on the next
    // tick, with no fade to wait for.
    run.frame(ButtonSet::EMPTY);
    assert!(!matches!(run.game.screen(), Screen::Fight(_)), "left at once");
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    assert!(run.game.state().arcade.is_none(), "the run starts over");
    assert_eq!(run.game.state().mode, SelectMode::TeamCoop { side: FIRST });

    // Both pick again and the computer's team is confirmed as it was: on the versus screen of
    // the new run the first person's East goes back to select, as Esc does.
    run.idle(SETTLE_TICKS);
    run.tap_as(FIRST, PlayerButton::A);
    run.idle(SETTLE_TICKS);
    run.tap_as(SECOND, PlayerButton::A);
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Versus(_)));
    assert!(run.game.state().arcade.is_some(), "a new run");
    run.idle(VERSUS_SETTLE_TICKS);
    run.tap_input(pad_east(FIRST));
    assert!(versus_fades_out(&run), "the first person's East goes back");
    run.play_until(|screen| matches!(screen, Screen::Select(_)));
    assert!(run.game.state().arcade.is_none(), "and the run starts over");

    // There the first person's East goes back to the title.
    run.idle(SETTLE_TICKS);
    run.tap_input(pad_east(FIRST));
    run.play_until(|screen| matches!(screen, Screen::Title(_)));
    assert!(run.rollbacks > 5, "{} rollbacks", run.rollbacks);
}

/// A match of team co-op against the computer's two at once, at its hardest, where it decides
/// most often, each person pressing as often as it does: four root players and two computer
/// players write the most a match of two against two does. Played from the fight's start until
/// the match is over; says how many ticks that took.
fn play_a_match_of_two_against_two(run: &mut Run) -> u32 {
    run.game.play_log.set_recording(true);
    run.start_team_coop(Player::Attacking, Player::Attacking, TeamMode::Simul);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    assert_eq!(run.fight().computers.seats().len(), 2, "two computer players");
    let start = run.ticks;
    run.play_until(|screen| !matches!(screen, Screen::Fight(state) if state.scene.is_none()));
    run.ticks - start
}

/// How many lines of `kind` a log has.
fn count_of(lines: &[&str], kind: &str) -> usize {
    lines.iter().filter(|line| kind_of(line) == kind).count()
}

/// The hardest level, where the computer decides most often.
const HARDEST: i32 = 8;

#[test]
fn the_log_of_a_match_of_two_people_against_two_has_the_room() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", HARDEST);
    let ticks = play_a_match_of_two_against_two(&mut run);
    let log = run.logs.last().expect("the match's log");
    let lines: Vec<&str> = log.text.lines().collect();
    eprintln!(
        "a match of two against two at stock life: {} bytes, {} rounds, {ticks} ticks",
        log.text.len(),
        count_of(&lines, "round_end"),
    );
    // The format that tells a fight enemy by enemy, what was watched of each and calls a press
    // made in the move before a cancel, says so on its first line.
    assert_eq!(number_in(lines[0], "format"), Some(4), "{}", lines[0]);
    assert!(
        lines[0].contains("\"team_modes\":[\"Simul\",\"Simul\"]"),
        "{}",
        lines[0]
    );
    assert!(lines[0].contains("\"team_members\":[2,2]"), "{}", lines[0]);
    assert_eq!(count_of(&lines, "player"), 4, "every root player is told of");
    assert_eq!(count_of(&lines, "cut_short"), 0, "a match at stock life has the room");
    let end = lines
        .iter()
        .find(|line| kind_of(line) == "match_end")
        .expect("it ended");
    assert!(end.contains("\"cut_short\":false"), "{end}");
    // Each of the two computer players tells what it watched of each of its two enemies.
    assert_eq!(count_of(&lines, "watched"), 2 * 2);
    let watched = lines.iter().filter(|line| kind_of(line) == "watched");
    let longest = watched.map(|line| line.len()).max().unwrap_or(0);
    eprintln!("the longest line of what was watched: {longest} bytes");
}

/// `[Options] Life` for a match made too long for its log's room: with ten times their life,
/// four characters that never stop attacking don't knock a side out before the clock ends the
/// round, and two such rounds of two against two at the hardest level write more than a host
/// keeps for one match.
const LIFE_PERCENT_OF_A_MATCH_TOO_LONG: i32 = 1000;
/// What a host's storage takes for one match's log, the line it adds included.
const MOST_BYTES_A_HOST_KEEPS: usize = 1024 * 1024;

#[test]
fn the_log_of_a_match_of_four_too_long_for_its_room_says_so_and_still_ends_as_every_log_does() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::with_life(
        content,
        "data/mugen1/system.def",
        HARDEST,
        LIFE_PERCENT_OF_A_MATCH_TOO_LONG,
    );
    let ticks = play_a_match_of_two_against_two(&mut run);
    let log = run.logs.last().expect("the match's log");
    let lines: Vec<&str> = log.text.lines().collect();
    let round_ends: Vec<&&str> = lines.iter().filter(|line| kind_of(line) == "round_end").collect();
    eprintln!(
        "a match of two against two too long for its room: {} bytes, {} rounds, {ticks} ticks",
        log.text.len(),
        round_ends.len(),
    );
    assert!(round_ends.len() >= 2, "a match is two rounds at least");
    assert!(
        round_ends.iter().all(|line| text_in(line, "end") == Some("TimeOver")),
        "every round went to the end of the clock: {round_ends:?}"
    );
    assert_eq!(count_of(&lines, "cut_short"), 1, "it says once that the room ran out");
    assert!(log.text.len() < MOST_BYTES_A_HOST_KEEPS, "{} bytes", log.text.len());
    // The lines of the fighting stop there; every round's end and the match's are still told,
    // with what both computer players learned and did.
    let cut = lines.iter().position(|line| kind_of(line) == "cut_short").unwrap();
    for kind in ["in", "st", "life", "ai", "out"] {
        assert_eq!(count_of(&lines[cut..], kind), 0, "{kind} after the room ran out");
    }
    // Each of the two computer players tells what it learned of each of its two enemies.
    assert_eq!(count_of(&lines, "habits"), 2 * 2 * round_ends.len());
    let habits = lines.iter().filter(|line| kind_of(line) == "habits");
    assert!(
        habits.clone().all(|line| line.contains("\"of\":")),
        "each says whose they are"
    );
    let longest = |kind: &str| {
        let of_kind = lines.iter().filter(|line| kind_of(line) == kind);
        of_kind.map(|line| line.len()).max().unwrap_or(0)
    };
    eprintln!(
        "the longest lines of a round's end: habits {} bytes, counts {} bytes, round_end {} bytes",
        longest("habits"),
        longest("counts"),
        longest("round_end"),
    );
    assert_eq!(count_of(&lines, "counts"), 2 * round_ends.len());
    assert_eq!(
        count_of(&lines, "watched"),
        2 * 2,
        "what was watched is told as the match ends"
    );
    eprintln!("the longest line of what was watched: {} bytes", longest("watched"));
    let end = lines.last().expect("a last line");
    assert_eq!(kind_of(end), "match_end", "{end}");
    assert!(end.contains("\"cut_short\":true"), "{end}");
}

#[test]
fn memory_doesnt_climb_from_one_team_arcade_run_to_the_next() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut run = Run::new(content, "data/mugen1/system.def", 1);
    let mut held_at_title = Vec::new();
    for _ in 0..3 {
        run.start_team_arcade(Player::Attacking, TeamMode::Simul, TURNS_START);
        run.play_until(|screen| matches!(screen, Screen::Versus(_)));
        run.play_team_arcade_to_the_title();
        // Files let go of are dropped once their answers are in.
        run.idle(10);
        held_at_title.push(live_bytes());
    }
    eprintln!("held at the title after each team arcade run: {held_at_title:?}");
    assert!(
        held_at_title[2] - held_at_title[1] < MEMORY_LEFT_PER_RUN,
        "{held_at_title:?}"
    );
}
