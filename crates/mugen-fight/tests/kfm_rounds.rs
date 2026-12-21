//! Stock KFM against stock KFM through whole matches, with the stock `fight.def`: one won by
//! knockouts and one decided by the timer. What is expected comes from the `[Round]` of the
//! stock `fight.def` and KFM's states.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

use std::path::PathBuf;

use mugen_expressions::cell;
use mugen_fight::{
    AnnouncementKind, FightScreenDefinition, FightSoundFile, FightState, RoundPhase, RoundResult, WinIcon,
};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_sounds::SoundId;

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use fight_files::{read_character, read_stage, read_text, stock_definition, FightFiles};

const GAME_WIDTH: u32 = 640;
const FULL_LIFE: i32 = 1000;
/// The stock `[Round]` timings these tests count with, in ticks of the round's phases: control
/// comes `ctrl.time` into the fight; once a knockout decides the round, it can't be undone
/// `over.hittime` into the round's end, control and input stop `over.waittime` into it, and the
/// win poses start `over.wintime` into the last phase that follows.
const CONTROL_TIME: i32 = 30;
const OVER_HIT_TIME: i32 = 10;
const OVER_WAIT_TIME: i32 = 45;
const OVER_WIN_TIME: i32 = 45;
/// When the knockout is called and heard, in ticks from the one that decided the round, every
/// tick counted, those slow motion holds back too: `KO.time` and `KO.sndtime`, both 0, with the
/// 10 ticks Ikemen-GO adds to them for a fight screen written for 1.1.
const KNOCK_OUT_CALL_TIME: i32 = 10;
/// How long the round's fade out lasts. Follows Ikemen-GO's default.
const ROUND_FADE_TIME: usize = 30;
/// The tick a press is read on, and the one the next round starts on.
const TICKS_TO_THE_NEXT_ROUND: usize = 2;
/// Ticks before time over the first player starts holding back.
const HOLDS_BEFORE_TIME_OVER: i32 = 10;
/// The stock round time, and a short one, in counts of the timer.
const ROUND_COUNTS: i32 = 99;
const SHORT_ROUND_COUNTS: i32 = 3;
/// Ticks into the win poses a skipping press waits for, and they are watched for.
const INTO_THE_POSES: usize = 5;
/// Life the second player is left with to lose on time.
const LESS_LIFE: i32 = 500;
/// `round1.snd = 0,1`, `round2.snd = 0,2`, `fight.snd = 1,0`, `KO.snd = 2,0`, `TO.snd = 2,2`.
const FIRST_ROUND_SOUND: SoundId = SoundId::new(0, 1);
const SECOND_ROUND_SOUND: SoundId = SoundId::new(0, 2);
const FIGHT_SOUND: SoundId = SoundId::new(1, 0);
const KNOCK_OUT_SOUND: SoundId = SoundId::new(2, 0);
const TIME_OVER_SOUND: SoundId = SoundId::new(2, 2);
/// KFM's own states.
const INTRO_STATE: i32 = 191;
const STANDING: i32 = 0;
const PUNCH_STATE: i32 = 200;
const KNOCKED_OUT_STATE: i32 = 5150;
/// 180 goes on to one of KFM's win poses, 181 or more, all below its attacks' 200 and up.
const WIN_POSES: std::ops::Range<i32> = 180..190;
const LOSE_STATE: i32 = 170;
const DRAW_STATE: i32 = 175;
/// Close enough for a standing light punch to reach.
const PUNCH_DISTANCE: f64 = 136.0;
const SECOND_PLAYER_X: f64 = 140.0;
/// Longer than any part of a round takes.
const PATIENCE: usize = 2000;

fn files() -> Option<FightFiles> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap();
    let fight_screen = FightScreenDefinition::from_text(
        "fight.def",
        &read_text(&content.join("data").join("fight.def")).unwrap(),
    );
    Some(FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen,
        first: kfm(),
        second: kfm(),
        game_size: Size::new(GAME_WIDTH, 480),
    })
}

struct Match<'a> {
    files: &'a FightFiles,
    state: FightState,
    /// Every sound of the fight screen heard so far, and on which tick.
    heard: Vec<(u32, SoundId)>,
}

impl<'a> Match<'a> {
    fn new(files: &'a FightFiles, round_time: i32) -> Self {
        Self {
            files,
            state: FightState::new(files.data(), Random::new(1), round_time),
            heard: Vec::new(),
        }
    }

    fn tick(&mut self, first: ButtonSet) {
        self.state.tick(&self.files.data(), [first, ButtonSet::EMPTY]);
        for sound in &self.state.sounds {
            if sound.file == FightSoundFile::FightScreen {
                self.heard.push((sound.tick, sound.sound));
            }
        }
    }

    /// Whether the fight screen asked for `sound` on the last tick.
    fn hears(&self, sound: SoundId) -> bool {
        self.state
            .sounds
            .iter()
            .any(|heard| heard.file == FightSoundFile::FightScreen && heard.sound == sound)
    }

    /// What the first player holds as its states read it: nothing while the round's end stops
    /// its input. Follows Ikemen-GO, which stops the input of each player and not the buttons
    /// themselves, which still skip the win poses.
    fn first_holds(&self) -> ButtonSet {
        if self.state.players[0].input_stopped {
            ButtonSet::EMPTY
        } else {
            self.state.input.players[0].held
        }
    }

    /// Ticks until `done`, returning how many it took.
    fn until(&mut self, what: &str, done: impl Fn(&FightState) -> bool) -> usize {
        for count in 1..=PATIENCE {
            self.tick(ButtonSet::EMPTY);
            if done(&self.state) {
                return count;
            }
        }
        panic!("never {what}: {:?}", self.state.round);
    }

    fn phase(&self) -> RoundPhase {
        self.state.round.phase()
    }

    fn cell(&self, side: usize, which: usize) -> i32 {
        self.state.players[side].cells[which]
    }

    fn heard_since(&self, tick: u32) -> Vec<SoundId> {
        self.heard
            .iter()
            .filter(|(heard_on, _)| *heard_on >= tick)
            .map(|(_, sound)| *sound)
            .collect()
    }

    fn shows(&self, kind: AnnouncementKind) -> bool {
        self.state.announcements.iter().any(|shown| shown.kind == kind)
    }

    /// From the start of a round to both players in control.
    fn reach_control(&mut self) {
        if self.state.round.phase() != RoundPhase::Fight {
            self.until("fighting", |state| state.round.phase() == RoundPhase::Fight);
        }
        // Control comes on the tick the fight's clock reads `ctrl.time`.
        let mut controlled_on = None;
        for _ in 0..PATIENCE {
            let clock = self.state.round.fight_ticks();
            self.tick(ButtonSet::EMPTY);
            if self.state.players.roots().iter().all(|player| player.has_control()) {
                controlled_on = clock;
                break;
            }
        }
        assert_eq!(controlled_on, Some(CONTROL_TIME), "control on this tick of the fight");
        for side in 0..2 {
            assert_eq!(self.cell(side, cell::STATE_NUMBER), STANDING);
            assert_eq!(self.cell(side, cell::ROUND_STATE), 2);
        }
    }

    /// The first player knocks the second out with a light punch, from one point of life.
    fn knock_out_with_a_punch(&mut self) {
        self.state.players[0].position.x = SECOND_PLAYER_X - PUNCH_DISTANCE;
        self.state.players[1].cells[cell::LIFE] = 1;
        self.tick(ButtonSet::EMPTY.with(PlayerButton::X));
        assert_eq!(self.cell(0, cell::STATE_NUMBER), PUNCH_STATE);
        self.until("knocked out", |state| state.players[1].cells[cell::ALIVE] == 0);
        assert_eq!(self.cell(1, cell::LIFE), 0);
    }
}

impl Match<'_> {
    /// From a knockout by the first player to a few ticks into its win poses, the first player
    /// holding back all along. Follows Ikemen-GO: the round is decided on the knockout's tick or
    /// the next, and slowed, but its call keeps to every tick; `MatchOver` answers once the
    /// round's end has run `over.hittime`, if the round wins the match; control and input stop
    /// once it has run `over.waittime`, until the win poses, in which the winner reads its
    /// buttons again.
    fn see_the_knockout_through(&mut self, wins_the_match: bool) {
        if self.state.round.result().is_none() {
            self.tick(ButtonSet::EMPTY);
        }
        let result = self
            .state
            .round
            .result()
            .expect("decided by the tick after the knockout");
        assert_eq!(result, RoundResult::KnockOut { winner: 0 });
        assert_eq!(self.phase(), RoundPhase::PreOver);
        assert!(self.state.round.slow_motion.time > 0, "a knockout slows the fight");
        let back = ButtonSet::EMPTY.with(PlayerButton::Left);
        let (mut held_ticks, mut read_before_the_wait) = (0, false);
        let (mut call_heard_at, mut call_shown_at) = (None, None);
        let mut poses_at = None;
        // Every tick since the one that decided the round.
        let mut since_decided = self
            .state
            .round
            .ticks_since_decided()
            .expect("the round end's clock runs");
        for _ in 0..PATIENCE {
            let round = &self.state.round;
            let (phase, clock) = (round.phase(), round.pose_ticks().or(round.ending_ticks()));
            let clock = clock.expect("the round's end runs");
            held_ticks += i32::from(self.state.round.slow_motion.holds_next_tick());
            self.tick(back);
            since_decided += 1;
            if self.hears(KNOCK_OUT_SOUND) && call_heard_at.is_none() {
                call_heard_at = Some((since_decided, phase, clock));
            }
            if self.shows(AnnouncementKind::KnockOut) && call_shown_at.is_none() {
                call_shown_at = Some((since_decided, phase, clock));
            }
            let match_over = self.cell(0, cell::MATCH_OVER);
            match phase {
                RoundPhase::PreOver if clock < OVER_HIT_TIME - 1 => assert_eq!(match_over, 0, "tick {clock}"),
                RoundPhase::PreOver if clock >= OVER_HIT_TIME => {
                    assert_eq!(match_over, i32::from(wins_the_match), "tick {clock}")
                }
                _ => {}
            }
            if phase == RoundPhase::PreOver && clock < OVER_WAIT_TIME {
                read_before_the_wait |= self.first_holds() == back;
            }
            if phase == RoundPhase::Over && (1..OVER_WIN_TIME).contains(&clock) {
                assert!(self.first_holds().is_empty(), "input stopped, tick {clock}");
                let in_control = self.state.players.roots().iter().any(|player| player.has_control());
                assert!(!in_control, "control taken, tick {clock}");
            }
            if poses_at.is_none() && WIN_POSES.contains(&self.cell(0, cell::STATE_NUMBER)) {
                poses_at = Some((phase, clock));
                break;
            }
        }
        assert!(held_ticks > 0, "the slow motion held ticks back");
        for (what, call) in [("heard", call_heard_at), ("shown", call_shown_at)] {
            let (at, phase, clock) = call.unwrap_or_else(|| panic!("the call never {what}"));
            assert_eq!(at, KNOCK_OUT_CALL_TIME, "the call {what}, in every tick");
            assert_eq!(phase, RoundPhase::PreOver, "the call {what}");
            assert!(
                clock < KNOCK_OUT_CALL_TIME,
                "{what} as the slowed round's end has run {clock}"
            );
        }
        assert!(read_before_the_wait, "buttons read until over.waittime");
        assert_eq!(poses_at, Some((RoundPhase::Over, OVER_WIN_TIME)), "the win poses");
        assert_eq!(self.cell(1, cell::STATE_NUMBER), KNOCKED_OUT_STATE, "the loser lies");
        let mut read_in_the_poses = false;
        for _ in 0..INTO_THE_POSES {
            self.tick(back);
            read_in_the_poses |= self.first_holds() == back;
        }
        assert!(read_in_the_poses, "the winner's buttons back in its win pose");
    }

    /// Plays until the timer decides the round, the first player holding back from a few ticks
    /// before it does. Follows Ikemen-GO: the timer counts a tick at a time once players have
    /// control, and input stops as soon as it has run out.
    fn run_out_the_timer(&mut self) {
        let back = ButtonSet::EMPTY.with(PlayerButton::Left);
        let mut ticks = 0;
        while self.state.round.result().is_none() {
            let time_left = self.state.round.time_left;
            let holding = if time_left <= HOLDS_BEFORE_TIME_OVER {
                back
            } else {
                ButtonSet::EMPTY
            };
            self.tick(holding);
            if self.state.round.result().is_none() {
                assert_eq!(self.state.round.time_left, time_left - 1, "a tick a tick");
            }
            ticks += 1;
            assert!(ticks <= PATIENCE * 2, "never timed out: {:?}", self.state.round);
        }
        let result = self.state.round.result();
        assert!(matches!(result, Some(RoundResult::TimeOver { .. })), "{result:?}");
        let decided_on = self.state.tick;
        // The tick after the time ran out reads no buttons, nor any up to the win poses.
        for _ in 0..OVER_WAIT_TIME {
            self.tick(back);
            if self.phase() == RoundPhase::Over {
                break;
            }
            assert!(self.first_holds().is_empty(), "input stopped at time over");
        }
        assert!(
            self.heard_since(decided_on).contains(&TIME_OVER_SOUND),
            "time over called"
        );
    }
}

/// A match of two rounds the first player wins by knockouts: when control comes, how the round's
/// end goes, and what the score and the second round make of it.
#[test]
fn knockouts_win_a_match_in_two_rounds() {
    let Some(files) = files() else { return };
    let mut game = Match::new(&files, ROUND_COUNTS);
    game.reach_control();
    assert!(
        game.heard_since(0).contains(&FIRST_ROUND_SOUND),
        "the first round called"
    );
    assert!(game.heard_since(0).contains(&FIGHT_SOUND));
    let time_left = game.state.round.time_left;
    game.tick(ButtonSet::EMPTY);
    assert_eq!(
        game.state.round.time_left,
        time_left - 1,
        "the timer counts once players move"
    );
    game.knock_out_with_a_punch();
    game.see_the_knockout_through(false);
    let won = game.state.win_shown(0, 0).expect("the first win");
    assert_eq!(
        (won.icon, won.perfect),
        (WinIcon::Normal, true),
        "a light punch, losing nothing"
    );
    assert_eq!(game.cell(0, cell::WIN_KO), 1);
    assert_eq!(game.cell(1, cell::LOSE_KO), 1);

    let second_round_from = game.state.tick;
    game.until("the second round", |state| state.score.round_number == 2);
    assert_eq!(game.state.score.wins, [1, 0]);
    assert_eq!(game.cell(1, cell::LIFE), FULL_LIFE, "the loser starts again whole");
    game.reach_control();
    assert_eq!(game.cell(0, cell::MATCH_OVER), 0);
    let heard = game.heard_since(second_round_from);
    assert!(
        heard.contains(&SECOND_ROUND_SOUND) && !heard.contains(&FIRST_ROUND_SOUND),
        "{heard:?}"
    );
    game.knock_out_with_a_punch();
    game.see_the_knockout_through(true);
    game.until("the match over", |state| state.score.is_over());
    assert_eq!(game.state.score.winner, Some(0));
    assert_eq!(game.state.score.wins, [2, 0]);
}

/// Rounds the timer decides: equal life is a draw, which counts for neither side while the
/// stock `fight.def` allows one, and KFM's draw state goes on to its lose state, as it has no
/// action 175; less life loses, and two such rounds end the match.
#[test]
fn the_timer_decides_rounds_by_life_and_a_draw_counts_for_neither() {
    let Some(files) = files() else { return };
    let mut game = Match::new(&files, SHORT_ROUND_COUNTS);
    game.reach_control();
    game.run_out_the_timer();
    let result = game.state.round.result().unwrap();
    assert_eq!(result.winner(), None, "equal life");
    assert_eq!(game.cell(0, cell::DRAW_GAME), 1);
    game.until("the draw poses", |state| {
        state.players[0].cells[cell::STATE_NUMBER] == LOSE_STATE
    });
    for side in 0..2 {
        assert_eq!(game.cell(side, cell::STATE_NUMBER), LOSE_STATE);
        assert_eq!(game.cell(side, cell::PREVIOUS_STATE_NUMBER), DRAW_STATE);
    }
    game.until("the second round", |state| state.score.round_number == 2);
    assert_eq!((game.state.score.draws, game.state.score.wins), (1, [0, 0]));

    for round in [2, 3] {
        game.reach_control();
        game.state.players[1].cells[cell::LIFE] = LESS_LIFE;
        game.run_out_the_timer();
        let result = game.state.round.result().unwrap();
        assert_eq!(result.winner(), Some(0), "round {round}: less life loses");
        assert_eq!((game.cell(0, cell::WIN_TIME), game.cell(1, cell::LOSE_TIME)), (1, 1));
        game.until("the win poses", |state| {
            WIN_POSES.contains(&state.players[0].cells[cell::STATE_NUMBER])
        });
        assert_eq!(game.cell(1, cell::STATE_NUMBER), LOSE_STATE);
        game.until("the round's end", |state| {
            state.score.round_number > round || state.score.is_over()
        });
    }
    assert_eq!(game.state.score.winner, Some(0));
    assert_eq!((game.state.score.draws, game.state.score.wins), (1, [2, 0]));
}

/// A press while a character asserts `Intro` closes the bars and skips the intro: the players
/// are put back where the stage starts them, standing, with what the intro made gone, and the
/// round is still called. A press in the win poses goes on to the round's fade out at once.
/// Follows Ikemen-GO.
#[test]
fn a_press_skips_an_asserted_intro_and_the_win_poses() {
    let Some(files) = files() else { return };
    let press = ButtonSet::EMPTY.with(PlayerButton::A);
    let mut game = Match::new(&files, ROUND_COUNTS);
    game.until("in the intro", |state| {
        state.round.phase() == RoundPhase::Intro && !state.explods.is_empty()
    });
    assert_eq!(game.cell(0, cell::STATE_NUMBER), INTRO_STATE, "KFM asserts Intro in it");
    let pressed_on = game.state.tick;
    game.tick(press);
    assert!(game.state.round.intro_skip_pressed());
    assert_eq!(game.state.round.bars_closed(), Some(0.0), "the bars start to close");
    game.until("fighting", |state| state.round.phase() == RoundPhase::Fight);
    for side in 0..2 {
        assert_eq!(game.cell(side, cell::STATE_NUMBER), STANDING, "side {side}");
    }
    let start_x = SECOND_PLAYER_X;
    assert_eq!(
        (game.state.players[0].position.x, game.state.players[1].position.x),
        (-start_x, start_x)
    );
    assert!(game.state.explods.is_empty(), "KFM's wood is gone");
    assert!(
        game.heard_since(pressed_on).contains(&FIRST_ROUND_SOUND),
        "the round still called"
    );

    game.reach_control();
    game.knock_out_with_a_punch();
    game.until("the win poses", |state| {
        WIN_POSES.contains(&state.players[0].cells[cell::STATE_NUMBER])
    });
    for _ in 0..INTO_THE_POSES {
        game.tick(ButtonSet::EMPTY);
    }
    game.tick(press);
    let ticks = game.until("the second round", |state| state.score.round_number == 2);
    assert!(
        ticks <= ROUND_FADE_TIME + TICKS_TO_THE_NEXT_ROUND,
        "{ticks} ticks after the press"
    );
}

/// Stock KFM's state 5900, which a round starts in, remaps its first palette, 1,1, to the one its
/// player chose (`RemapPal` to `1, palno`): the only way the choice reaches its SFF v2 sprites.
/// The first palette chosen needs no remap.
#[test]
fn kfm_takes_the_palette_chosen_through_its_own_remap_as_a_round_starts() {
    let Some(files) = files() else {
        return;
    };
    const CHOSEN: [i32; 2] = [1, 4];
    let data = files.data().with_palettes(CHOSEN);
    let mut state = FightState::new(data, Random::new(1), 99);
    state.tick(&data, [ButtonSet::EMPTY; 2]);
    let palette = |item| mugen_sprites::PaletteId::new(1, item);
    for (side, chosen) in CHOSEN.into_iter().enumerate() {
        let remaps = state.players[side].palette_remaps;
        assert_eq!(remaps.palette_for(palette(1)), palette(chosen), "side {side}");
    }
    assert_eq!(
        state.players[0].palette_remaps.iter().count(),
        0,
        "1,1 to 1,1 is no remap"
    );
}
