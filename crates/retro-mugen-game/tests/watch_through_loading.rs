//! Watch-mode matches on the stock content, from the title, through the game's own loading, at
//! the easiest, a middle and the hardest level: the move catalogs and rehearsals are jobs at the
//! game's desk, done here a step a frame as a worker of the host's would do them, and each fight
//! starts when loading lets it. Each match is played to its end. What the fight's catalogs hold of
//! the jump-in and landing rehearsals is checked, and a line a level says what the match came to:
//! its end tick, the decisions each computer player made, and the jump-ins and plain jumps set
//! about, as its play log has them.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../../mugen-ai/tests/support/test_content.rs"]
mod test_content;

use std::path::{Path, PathBuf};

use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_screens::MainMenuOption;
use retro_mugen_game::{FightResources, GameEvent, JobUnderWay, RetroMugenGame, Screen};

/// Longer than any match here: half an hour of play.
const MOST_TICKS: u32 = 60 * 60 * 30;
/// Longer than any of the stock motif's fades, so that a press lands on a screen ready for it.
const SETTLE_TICKS: usize = 30;
/// The levels the computer plays both sides at, one match each: the easiest, which weighs no
/// landing, a middle one and the hardest.
const LEVELS: [u8; 3] = [1, 4, 8];
/// The game's seed for every match.
const SEED: i32 = 1;
/// The difficulty the stock configuration is written with, replaced by the level of a match.
const STOCK_DIFFICULTY: &str = "Difficulty = 4";
/// The sides of a fight, each played by a computer player in watch mode.
const SIDES: usize = 2;

fn content() -> Option<PathBuf> {
    test_content::given()
}

/// Answers a request as a desktop host would, ranges included; `mugen.cfg` with `level` as its
/// difficulty.
fn answer(content: &Path, request: &FileRequest, level: u8) -> FileAnswer {
    let whole = match std::fs::read(content.join(&request.path)) {
        Ok(bytes) if request.path == "data/mugen.cfg" => {
            let text = String::from_utf8_lossy(&bytes).replace(STOCK_DIFFICULTY, &format!("Difficulty = {level}"));
            FileAnswer::Found(text.into_bytes().into())
        }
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

/// What the finished play logs of a match said.
#[derive(Default, Debug)]
struct LogCounts {
    decisions: u32,
    jump_ins: u32,
    plain_jumps: u32,
}

/// A game on the stock content and its mugen1 motif, driven a tick at a time.
struct Run {
    content: PathBuf,
    level: u8,
    game: RetroMugenGame,
    ticks: u32,
    /// The job a stand-in worker has under way, one step of it a frame, and whether it is a
    /// rehearsal.
    under_way: Option<(JobUnderWay, bool)>,
    /// The tick each rehearsal came back on.
    rehearsals: Vec<u32>,
    counts: LogCounts,
    /// The decisions each side's computer player had made, as last seen in the fight.
    decisions: [Option<u32>; SIDES],
}

impl Run {
    fn new(content: PathBuf, level: u8) -> Self {
        let mut run = Self {
            content,
            level,
            game: RetroMugenGame::new(SEED),
            ticks: 0,
            under_way: None,
            rehearsals: Vec::new(),
            counts: LogCounts::default(),
            decisions: [None; SIDES],
        };
        while run.game.resources().is_none() {
            assert!(run.ticks < MOST_TICKS, "the motif never loaded");
            run.frame(ButtonSet::EMPTY);
        }
        run
    }

    /// A worker of the host's, stood in for: one step of the job under way a frame, as a worker
    /// that has the job does it while the game's frames go on; files answered.
    fn serve(&mut self) {
        if self.under_way.is_none() {
            if let Some(job) = self.game.move_catalogs.take_job() {
                let rehearsal = matches!(job.work, retro_mugen_game::BackgroundWork::Rehearsal(_));
                self.under_way = Some((JobUnderWay::begin(job), rehearsal));
            }
        }
        if let Some((job, rehearsal)) = &mut self.under_way {
            let rehearsal = *rehearsal;
            if let Some(result) = job.step() {
                self.under_way = None;
                if rehearsal {
                    self.rehearsals.push(self.ticks);
                }
                self.game.move_catalogs.complete(result);
            }
        }
        for request in self.game.files.take_requests() {
            let answer = answer(&self.content, &request, self.level);
            self.game.files.complete(request, answer);
        }
    }

    fn frame(&mut self, held: ButtonSet) {
        let input = FrameInput {
            held: [held, ButtonSet::EMPTY],
            exit_held: false,
            ..FrameInput::NONE
        };
        let events = self.game.update(retro_mugen_game::TICK, input).unwrap();
        if let Screen::Fight(state) = self.game.screen() {
            for (side, decisions) in self.decisions.iter_mut().enumerate() {
                if let Some(player) = state.computers.player(side) {
                    *decisions = Some(player.counters.decisions);
                }
            }
        }
        self.note_logs(&events);
        self.serve();
        self.ticks += 1;
    }

    /// Counts what each finished log says, line by line.
    fn note_logs(&mut self, events: &[GameEvent]) {
        for event in events {
            let GameEvent::PlayLog {
                text, finished: true, ..
            } = event
            else {
                continue;
            };
            for line in text.lines().filter(|line| line.starts_with("{\"t\":\"ai\"")) {
                self.counts.decisions += 1;
                self.counts.jump_ins += line.contains("\"preparation\":\"JumpIn\"") as u32;
                let action = text_in(line, "action").unwrap_or_default();
                self.counts.plain_jumps += action.starts_with("jump_") as u32;
            }
        }
    }

    fn idle(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.frame(ButtonSet::EMPTY);
        }
    }

    fn tap(&mut self, button: PlayerButton) {
        self.frame(ButtonSet::EMPTY.with(button));
        self.idle(1);
    }

    fn play_until(&mut self, reached: impl Fn(&Screen) -> bool) {
        let start = self.ticks;
        while !reached(self.game.screen()) {
            assert!(self.ticks - start < MOST_TICKS, "never reached");
            self.idle(1);
        }
    }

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
}

/// The text a line holds under `key`.
fn text_in(line: &str, key: &str) -> Option<String> {
    let after = line.split(&format!("\"{key}\":\"")).nth(1)?;
    Some(after.chars().take_while(|c| *c != '"').collect())
}

/// Checks that each character of `fight` was loaded with its jump-in and landing rehearsals, and
/// says what they hold.
fn rehearsed_facts(fight: &FightResources, level: u8) {
    for (index, character) in fight.characters.iter().enumerate() {
        let jump_ins = character.moves.jump_ins();
        let (moves, complete) = jump_ins.measured_counts();
        assert!(
            jump_ins.rehearsed && moves > 0,
            "the fight's catalog holds the jump-ins"
        );
        let landing = character.moves.landing();
        let (jumps, air_moves, _) = landing.measured_counts();
        assert!(landing.rehearsed, "the fight's catalog holds the landings");
        eprintln!(
            "level {level} character {index}: jump-ins {moves} moves, {complete} options complete, checksum \
             {:016x}; landings {jumps} jumps and {air_moves} air moves measured, checksum {:016x}",
            jump_ins.checksum(),
            landing.checksum()
        );
    }
}

/// Plays one watch-mode match at `level`, one against one, to its end, and says what it came to.
fn watch_a_match(content: PathBuf, level: u8) {
    let mut run = Run::new(content, level);
    run.game.play_log.set_recording(true);
    run.choose_on_the_title(MainMenuOption::Watch);
    // One against one: each side's Single confirmed and its first cell picked, then the stage.
    for _ in 0..SIDES {
        run.tap(PlayerButton::A);
        run.tap(PlayerButton::A);
    }
    run.tap(PlayerButton::A);
    run.play_until(|screen| matches!(screen, Screen::Fight(_)));
    let fight_tick = run.ticks;
    let back_by = run.rehearsals.iter().copied().max().expect("a rehearsal was done");
    assert!(
        back_by < fight_tick,
        "loading held the fight until every rehearsal was back"
    );
    rehearsed_facts(run.game.fight().expect("the fight has loaded"), level);
    run.play_until(|screen| matches!(screen, Screen::Victory(_) | Screen::Select(_)));
    run.idle(SETTLE_TICKS);
    let decisions = run
        .decisions
        .map(|decisions| decisions.expect("a computer played the side"));
    let counts = &run.counts;
    assert_eq!(
        counts.decisions,
        decisions.iter().sum::<u32>(),
        "the play log has every decision"
    );
    eprintln!(
        "level {level}: fight shown at tick {fight_tick}, match over at tick {}, decisions {} ({} and {}), \
         jump-ins set about {}, plain jumps set about {}",
        run.ticks, counts.decisions, decisions[0], decisions[1], counts.jump_ins, counts.plain_jumps
    );
}

#[test]
fn watched_matches_through_the_games_loading_play_to_their_end_at_every_kind_of_level() {
    let Some(content) = content() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for level in LEVELS {
        watch_a_match(content.clone(), level);
    }
}
