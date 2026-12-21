//! Stock KFM's moves from their buttons: each command brings its state on the tick its last button
//! is pressed, near misses don't, and moves make their sounds. What is expected comes from reading
//! its `.cmd` and `.cns`.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

use std::path::PathBuf;

use mugen_expressions::cell;
use mugen_fight::{FightScreenDefinition, FightSound, FightSoundFile, FightState, RoundPhase};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_text::TextFile;

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};

/// A pace at which a command's time is comfortably enough.
const TICKS_A_STEP: usize = 2;
/// Long enough for a jump to be in the air.
const TICKS_TO_LEAVE_THE_GROUND: usize = 6;
/// Enough for what asks for power.
const ENOUGH_POWER: i32 = 3000;
/// Long enough for its animation of crouching to end, which is what gets it to state 11.
const TICKS_TO_CROUCH: usize = 20;
const STANDING: i32 = 0;
/// From where a fight starts, at its walking speed, and it pushes on after that.
const TICKS_TO_WALK_UP_TO_THE_OPPONENT: usize = 80;

/// A `[Round]` that gives control on the fight's first tick.
const CONTROL_AT_ONCE: &str = "[Round]\nctrl.time = 0\n";
/// More ticks than a round takes to give control, whatever its other keys.
const TICKS_TO_CONTROL: usize = 600;

fn scene() -> Option<(FightFiles, FightState)> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), 640).unwrap();
    let files = FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        // Control comes as the fight starts: written, so the scene doesn't hang on the default.
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CONTROL_AT_ONCE)),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(640, 480),
    };
    let mut state = FightState::new(files.data(), Random::new(1), 99);
    state.skip_intro();
    Some((files, state))
}

fn held(written: &str) -> ButtonSet {
    let mut buttons = ButtonSet::EMPTY;
    for letter in written.chars() {
        buttons.insert(match letter {
            'U' => PlayerButton::Up,
            'D' => PlayerButton::Down,
            'F' => PlayerButton::Right,
            'B' => PlayerButton::Left,
            'a' => PlayerButton::A,
            'b' => PlayerButton::B,
            'c' => PlayerButton::C,
            'x' => PlayerButton::X,
            'y' => PlayerButton::Y,
            'z' => PlayerButton::Z,
            's' => PlayerButton::Start,
            other => panic!("no button {other}"),
        });
    }
    buttons
}

struct Play<'a> {
    files: &'a FightFiles,
    state: FightState,
}

impl Play<'_> {
    fn tick(&mut self, buttons: &str) {
        self.state.tick(&self.files.data(), [held(buttons), ButtonSet::EMPTY]);
    }

    fn state_number(&self) -> i32 {
        self.state.players[0].cells[cell::STATE_NUMBER]
    }

    /// Until it stands in control in the fight: the round's flow says when, from its `[Round]`
    /// keys and the skipped intro.
    fn settle(&mut self) {
        for _ in 0..TICKS_TO_CONTROL {
            let in_control = self.state.players[0].has_control();
            if self.state.round.phase() == RoundPhase::Fight && self.state_number() == STANDING && in_control {
                return;
            }
            self.tick("");
        }
        panic!("never standing in control: {:?}", self.state.round);
    }

    /// Each of `steps` held for a while, and the last for a single tick.
    fn perform(&mut self, steps: &[&str]) {
        let (last, before) = steps.split_last().unwrap();
        for step in before {
            for _ in 0..TICKS_A_STEP {
                self.tick(step);
            }
        }
        self.tick(last);
    }

    /// The state a move leaves it in once it is back in control, with what it asked to hear.
    fn play_out(&mut self, ticks: usize) -> Vec<FightSound> {
        let mut sounds = self.state.sounds.clone();
        for _ in 0..ticks {
            self.tick("");
            sounds.extend_from_slice(&self.state.sounds);
        }
        sounds
    }
}

fn with_scene(test: impl Fn(&FightFiles, FightState)) {
    if let Some((files, state)) = scene() {
        test(&files, state);
    }
}

/// `what`, performed from standing with full power, gives `expected` on its last tick and not
/// before: a command's last button is what starts a move.
fn assert_move(files: &FightFiles, fresh: &FightState, what: &str, steps: &[&str], expected: i32) {
    let mut play = Play {
        files,
        state: fresh.clone(),
    };
    play.settle();
    play.state.players[0].cells[cell::POWER] = ENOUGH_POWER;
    let (last, before) = steps.split_last().unwrap();
    for step in before {
        for _ in 0..TICKS_A_STEP {
            play.tick(step);
        }
    }
    assert_ne!(play.state_number(), expected, "{what}: before its last button");
    play.tick(last);
    assert_eq!(play.state_number(), expected, "{what}");
}

#[test]
fn every_ground_move_starts_on_the_tick_of_its_last_button() {
    with_scene(|files, state| {
        for (what, steps, expected) in [
            ("stand light punch", &["x"][..], 200),
            ("stand strong punch", &["y"], 210),
            ("stand light kick", &["a"], 230),
            ("stand strong kick", &["b"], 240),
            ("taunt", &["s"], 195),
            ("light palm", &["D", "DF", "F", "Fx"], 1000),
            ("strong palm", &["D", "DF", "F", "Fy"], 1010),
            ("fast palm", &["D", "DF", "F", "Fxy"], 1020),
            ("light upper", &["F", "D", "DF", "DFx"], 1100),
            ("strong upper", &["F", "D", "DF", "DFy"], 1110),
            ("fast upper", &["F", "D", "DF", "DFxy"], 1120),
            ("light blow", &["D", "DB", "B", "Bx"], 1200),
            ("strong blow", &["D", "DB", "B", "By"], 1210),
            ("fast blow", &["D", "DB", "B", "Bxy"], 1220),
            ("light zankou", &["D", "DF", "F", "Fa"], 1400),
            ("strong zankou", &["D", "DF", "F", "Fb"], 1410),
            ("far zankou", &["D", "DF", "F", "Fab"], 1420),
            ("light knee", &["F", "", "F", "Fa"], 1050),
            ("strong knee", &["F", "", "F", "Fb"], 1060),
            ("fast knee", &["F", "", "F", "Fab"], 1070),
            ("triple palm", &["D", "DF", "F", "D", "DF", "F", "Fx"], 3000),
            ("smash upper", &["D", "DB", "B", "D", "DB", "B", "Bx"], 3050),
            ("run forward", &["F", "", "F"], 100),
            ("hop back", &["B", "", "B"], 105),
        ] {
            assert_move(files, &state, what, steps, expected);
        }
    });
}

#[test]
fn every_crouching_move_starts_from_crouching() {
    with_scene(|files, state| {
        for (what, button, expected) in [
            ("light punch", "Dx", 400),
            ("strong punch", "Dy", 410),
            ("light kick", "Da", 430),
            ("strong kick", "Db", 440),
        ] {
            let mut play = Play {
                files,
                state: state.clone(),
            };
            play.settle();
            for _ in 0..TICKS_TO_CROUCH {
                play.tick("D");
            }
            assert_eq!(play.state_number(), 11, "{what}: crouching first");
            play.tick(button);
            assert_eq!(play.state_number(), expected, "{what}");
        }
    });
}

#[test]
fn every_air_move_starts_in_the_air() {
    with_scene(|files, state| {
        for (what, button, expected) in [
            ("light punch", "x", 600),
            ("strong punch", "y", 610),
            ("light kick", "a", 630),
            ("strong kick", "b", 640),
        ] {
            let mut play = Play {
                files,
                state: state.clone(),
            };
            play.settle();
            for _ in 0..TICKS_TO_LEAVE_THE_GROUND {
                play.tick("U");
            }
            assert_eq!(play.state_number(), 50, "{what}: jumping first");
            play.tick(button);
            assert_eq!(play.state_number(), expected, "{what}");
        }
    });
}

#[test]
fn its_blocking_comes_from_forward_then_a_button() {
    with_scene(|files, state| {
        for (what, steps, expected) in [
            ("standing, forward first", &["F", "Fx"][..], 1300),
            ("crouching", &["D", "DF", "DFx"], 1320),
        ] {
            assert_move(files, &state, what, steps, expected);
        }
    });
}

#[test]
fn its_throw_starts_from_the_button_with_a_direction_held() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle();
        for _ in 0..TICKS_TO_WALK_UP_TO_THE_OPPONENT {
            play.tick("F");
        }
        play.tick("Fy");
        // State 800's only box that grabs lasts its first tick, and is tested on that tick: the
        // throw lands at once and sends KFM on to 810, its opponent to KFM's 820.
        assert_eq!(play.state_number(), 810, "forward and a strong punch, close");
        assert_eq!(play.state.players[1].state_number(), 820);
        assert_eq!(
            play.state.players[1].state_owner, 0,
            "the thrown runs the thrower's states"
        );
    });
}

#[test]
fn near_misses_of_moves_stay_what_they_otherwise_are() {
    with_scene(|files, state| {
        for (what, steps, not) in [
            ("a palm with no forward", &["D", "DF", "DFx"][..], 1000),
            ("a palm backwards", &["F", "DF", "D", "Dx"], 1000),
            ("too slowly", &["D", "", "", "", "", "", "", "", "DF", "F", "Fx"], 1000),
            ("a run with forward held", &["F", "F", "F"], 100),
            ("a super with half of it", &["D", "DF", "F", "Fx"], 3000),
        ] {
            let mut play = Play {
                files,
                state: state.clone(),
            };
            play.settle();
            play.state.players[0].cells[cell::POWER] = ENOUGH_POWER;
            play.perform(steps);
            assert_ne!(play.state_number(), not, "{what}");
        }
    });
}

#[test]
fn a_move_that_asks_for_power_doesnt_come_without_it() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle();
        play.perform(&["D", "DF", "F", "Fxy"]);
        assert_ne!(play.state_number(), 1020, "its fast palm wants 330");
    });
}

#[test]
fn a_move_asks_for_its_sounds_when_its_states_say() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle();
        play.tick("x");
        assert_eq!(play.state_number(), 200);
        let entered_on = play.state.tick - 1;
        let sounds = play.play_out(3);
        let swing: Vec<_> = sounds
            .iter()
            .filter(|sound| sound.sound == SoundId::new(0, 0))
            .collect();
        assert_eq!(swing.len(), 1, "state 200 plays 0,0 when its time is 1: {sounds:?}");
        assert_eq!(swing[0].tick, entered_on + 1);
        assert_eq!(swing[0].file, FightSoundFile::Character(0));
    });
}

#[test]
fn a_super_stops_the_other_player_and_spends_its_power() {
    with_scene(|files, state| {
        let mut play = Play { files, state };
        play.settle();
        play.state.players[0].cells[cell::POWER] = ENOUGH_POWER;
        play.perform(&["D", "DF", "F", "D", "DF", "F", "Fx"]);
        assert_eq!(play.state_number(), 3000);
        // It gets as far as its second element, which starts the pause.
        let mut frozen_time = None;
        let mut sounds = Vec::new();
        for _ in 0..30 {
            play.tick("");
            sounds.extend_from_slice(&play.state.sounds);
            if play.state.players[0].cells[cell::POWER] == ENOUGH_POWER - 1000 {
                frozen_time = Some(play.state.players[1].cells[cell::TIME]);
                break;
            }
        }
        let frozen_time = frozen_time.expect("the pause spends its power");
        assert!(
            sounds
                .iter()
                .any(|sound| sound.sound == SoundId::new(20, 0) && sound.file == FightSoundFile::Common),
            "the pause's sound is the fight's: {sounds:?}"
        );
        // Next tick, nobody who wasn't given move time goes on.
        let first_element = play.state.players[0].cells[cell::TIME];
        for _ in 0..10 {
            play.tick("");
        }
        assert_eq!(play.state.players[1].cells[cell::TIME], frozen_time, "the other player");
        assert_eq!(
            play.state.players[0].cells[cell::TIME],
            first_element,
            "itself, with no move time"
        );
    });
}
