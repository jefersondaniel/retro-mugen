//! What commands do with buttons over time, tick by tick, the way a script of held buttons would.

use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::TextFile;

use crate::{CommandList, CommandRoom, CommandState, PlayerCommands};

/// Buttons as a command writes them. `F` is forward, so `Right` once relative to facing.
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

struct Fixture {
    list: CommandList,
    state: CommandState,
    active: Vec<i32>,
    tick: u32,
    facing_left: bool,
}

impl Fixture {
    fn new(file: &str) -> Self {
        Self::in_language(file, mugen_text::NO_LANGUAGE)
    }

    /// The file read in `language`.
    fn in_language(file: &str, language: &str) -> Self {
        let list = CommandList::from_text(&TextFile::parse(file), language);
        let state = CommandState::new(&list);
        let active = vec![0; list.names().len()];
        Self {
            list,
            state,
            active,
            tick: 0,
            facing_left: false,
        }
    }

    /// One command for each of `written`, named as it is written.
    fn each_named(written: &[&str]) -> Self {
        let file: String = written
            .iter()
            .map(|command| format!("[Command]\nname = \"{command}\"\ncommand = {command}\n"))
            .collect();
        Self::new(&file)
    }

    /// One command under the name `c`.
    fn one(command: &str) -> Self {
        Self::new(&format!("[Command]\nname = \"c\"\ncommand = {command}\n"))
    }

    fn step(&mut self, buttons: &str) {
        self.state
            .update(&self.list, held(buttons), self.tick, Some(0), &mut self.active);
        self.tick += 1;
    }

    /// The player turns around, as the next tick's buttons are about to be read: they are
    /// given as it faces then.
    fn turn(&mut self) {
        self.facing_left = !self.facing_left;
        self.state.turn_to(self.facing_left);
    }

    /// The names true now.
    fn true_names(&self) -> Vec<&str> {
        let names = self.list.names().iter().zip(&self.active);
        names
            .filter(|(_, time)| **time != 0)
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// One tick of a hit pause: nothing counts down.
    fn step_frozen(&mut self, buttons: &str) {
        self.state
            .update(&self.list, held(buttons), self.tick, None, &mut self.active);
        self.tick += 1;
    }

    /// One tick near a pause's end, for a player that can't move: nothing counts down.
    fn step_ending_a_pause(&mut self, buttons: &str) {
        self.state.update(
            &self.list,
            held(buttons),
            self.tick,
            Some(PAUSE_TIME_LEFT),
            &mut self.active,
        );
        self.tick += 1;
    }

    /// Holds each of `steps` for one tick and says on which of them the first name was true.
    fn true_on(&mut self, steps: &[&str]) -> Vec<usize> {
        let mut ticks = Vec::new();
        for (index, buttons) in steps.iter().enumerate() {
            self.step(buttons);
            if self.active[0] != 0 {
                ticks.push(index);
            }
        }
        ticks
    }
}

const NOTHING: &str = "";
/// What a fight gives for a player that can't move near a pause's end: any time above nothing.
const PAUSE_TIME_LEFT: i32 = 2;
/// How long a direction is held before the turn.
const TICKS_HELD_BEFORE_A_TURN: usize = 5;
/// How many ticks after the turn are read.
const TICKS_SEEN_AFTER_A_TURN: usize = 3;

#[test]
fn a_quarter_circle_fires_on_the_tick_of_the_button_and_only_then() {
    let mut fixture = Fixture::one("~D, DF, F, x");
    assert_eq!(fixture.true_on(&["D", "DF", "F", "Fx", "F", NOTHING]), [3]);
}

#[test]
fn near_misses_of_a_quarter_circle_do_not_fire() {
    for (what, steps) in [
        ("wrong button", ["D", "DF", "F", "Fy"]),
        ("no release of down first", ["F", "DF", "F", "Fx"]),
        ("skips forward", ["D", "DF", "DF", "DFx"]),
        ("backwards", ["F", "DF", "D", "Dx"]),
    ] {
        let mut fixture = Fixture::one("~D, DF, F, x");
        assert_eq!(fixture.true_on(&steps), [0usize; 0], "{what}");
    }
}

#[test]
fn a_commands_time_runs_from_its_first_step_to_its_last() {
    let command =
        |steps: &[&str]| Fixture::new("[Command]\nname = \"c\"\ncommand = x, y, z\ntime = 6\n").true_on(steps);
    let mut steps = vec!["x", NOTHING, NOTHING, "y", NOTHING, NOTHING, "z"];
    assert_eq!(command(&steps), [6], "six ticks apart");
    steps.insert(1, NOTHING);
    assert_eq!(command(&steps), [0usize; 0], "seven ticks apart");
    assert_eq!(
        command(&["x", NOTHING, "x", NOTHING, "y", NOTHING, NOTHING, "z"]),
        [7],
        "from the latest first step"
    );
    let no_time = "[Command]\nname = \"c\"\ncommand = F, x\ntime = 0\n";
    assert_eq!(Fixture::new(no_time).true_on(&["Fx"]), [0], "steps on one tick");
    assert_eq!(
        Fixture::new(no_time).true_on(&["F", "Fx"]),
        [0usize; 0],
        "no time leaves no tick between steps"
    );
}

/// With ~D, DF, F, x the change from down to down-forward starts the clock.
/// Releasing down again starts another attempt without extending the first one.
#[test]
fn another_down_does_not_buy_more_time_for_an_earlier_forward() {
    let command = "[Command]\nname = \"c\"\ncommand = ~D, DF, F, x\ntime = 30\n";
    // The first diagonal is on tick 4, forward on 16, the second release on 28.
    let mut steps = [NOTHING; 39];
    steps[..4].fill("D");
    steps[4..16].fill("DF");
    steps[16..19].fill("F");
    steps[25..28].fill("D");

    let fires = |input: &[&str]| Fixture::new(command).true_on(input);
    for (tick, expected) in [(34, true), (35, false), (38, false)] {
        let mut attempt = steps;
        attempt[tick] = "x";
        assert_eq!(fires(&attempt).contains(&tick), expected, "X on tick {tick}");
    }

    // A second diagonal still can't borrow the first forward.
    steps[28..38].fill("DF");
    steps[38] = "DFx";
    assert!(fires(&steps).is_empty());
    // But a complete second motion has its own time, even after the first expires.
    steps[33..36].fill("F");
    steps[36..38].fill(NOTHING);
    steps[38] = "x";
    assert_eq!(fires(&steps), [38]);
}

#[test]
fn restarting_before_forward_does_not_extend_the_first_diagonal() {
    let command = "[Command]\nname = \"c\"\ncommand = ~D, DF, F, x\ntime = 6\n";
    let mut steps = ["D", "DF", "D", NOTHING, NOTHING, "F", NOTHING, NOTHING, "x"];
    assert!(Fixture::new(command).true_on(&steps).is_empty());
    steps[3] = "DF";
    assert_eq!(Fixture::new(command).true_on(&steps), [8]);
}

#[test]
fn a_second_quarter_circle_can_finish_a_single_but_be_too_late_for_a_double() {
    let commands = "[Defaults]\ncommand.time = 30\n\
                    [Command]\nname = \"single\"\ncommand = ~D, DF, F, x\n\
                    [Command]\nname = \"double\"\ncommand = ~D, DF, F, D, DF, F, x\n";
    // The two diagonals start 15 ticks apart. X is 34 ticks after the first one.
    let mut steps = [NOTHING; 40];
    steps[..5].fill("D");
    steps[5..9].fill("DF");
    steps[9..13].fill("F");
    steps[16..20].fill("D");
    steps[20..24].fill("DF");
    steps[24..28].fill("F");
    steps[39] = "x";
    let mut fixture = Fixture::new(commands);
    for step in steps {
        fixture.step(step);
    }
    assert_eq!(fixture.true_names(), ["single"]);
}

#[test]
fn a_strict_button_can_chain_to_a_later_direction() {
    assert_eq!(Fixture::one("D, F, >x").true_on(&["D", NOTHING, "Fx"]), [2]);
    assert!(Fixture::one("D, F, >x").true_on(&["D", NOTHING, "Fxz"]).is_empty());
}

/// F, F is read as F, >~F, >F, so nothing else may change between the two taps, also while an
/// earlier pair of taps still waits for its button.
#[test]
fn a_second_double_tap_is_broken_by_another_key_though_an_earlier_one_waits() {
    let double_tap = |forward: &[std::ops::Range<usize>], down: Option<usize>, kick: usize| {
        let mut steps = [NOTHING; 24];
        for held in forward {
            steps[held.clone()].fill("F");
        }
        if let Some(tick) = down {
            steps[tick] = "D";
        }
        steps[kick] = "a";
        Fixture::new("[Command]\nname = \"c\"\ncommand = F, F, a\ntime = 15\n").true_on(&steps)
    };
    let (first, second, third) = (0..4, 11..13, 18..20);
    let all = [first.clone(), second.clone(), third.clone()];
    assert!(double_tap(&all, Some(14), 21).is_empty(), "down between the last two");
    assert!(double_tap(&all[1..], Some(14), 21).is_empty(), "the same without the first");
    assert_eq!(double_tap(&all, None, 21), [21], "nothing between the last two");
    // The broken second pair leaves the first as it was: in time until tick 15.
    assert_eq!(double_tap(&all[..2], Some(14), 15), [15]);
    assert!(double_tap(&all[..2], Some(14), 16).is_empty());
}

/// The same where the strict step chains to the one before it and isn't the last.
#[test]
fn a_chained_strict_step_judges_each_attempt_by_itself() {
    let fires = |steps: &[&str]| {
        Fixture::new("[Command]\nname = \"c\"\ncommand = D, F, >x, a\ntime = 6\n").true_on(steps)
    };
    // The first attempt waits for `a` from tick 2, and is over after tick 6.
    let first = ["D", NOTHING, "Fx", NOTHING];
    let then = |rest: &[&'static str]| fires(&[&first[..], rest].concat());
    assert_eq!(then(&["D", NOTHING, "Fx", NOTHING, "a"]), [8], "a whole second attempt");
    assert!(then(&["D", NOTHING, "Fxz", NOTHING, "a"]).is_empty(), "z with its last press");
    assert!(then(&["D", "F", "Fz", "Fxz", "a"]).is_empty(), "z before its last press");
    assert_eq!(then(&["D", "Fz", "a"]), [6], "the first one goes on");
}

#[test]
fn steps_are_entered_on_ticks_one_after_another_unless_they_chain() {
    assert_eq!(
        Fixture::one("x, y").true_on(&["xy", NOTHING]),
        [0usize; 0],
        "two buttons don't chain"
    );
    assert_eq!(
        Fixture::one("F, x").true_on(&["Fx", NOTHING]),
        [0],
        "a direction chains to a button"
    );
    assert_eq!(
        Fixture::one("D, DF").true_on(&["D", "DF"]),
        [1],
        "a direction to another, on the next tick"
    );
}

#[test]
fn a_direction_is_exact_unless_it_says_otherwise() {
    assert_eq!(Fixture::one("F, x").true_on(&["D", "DF", "DFx"]), [0usize; 0]);
    assert_eq!(Fixture::one("$F, x").true_on(&["D", "DF", "DFx"]), [2]);
    assert_eq!(Fixture::one("F, x").true_on(&["F", "Fx"]), [1]);
}

#[test]
fn a_release_is_what_it_names_going_away() {
    assert_eq!(Fixture::one("~x").true_on(&["x", "x", NOTHING]), [2]);
    assert_eq!(
        Fixture::one("~D").true_on(&["D", "DF", "F"]),
        [1],
        "down-forward takes down's place"
    );
    assert_eq!(Fixture::one("~$D").true_on(&["F", "DF", "F"]), [2]);
}

#[test]
fn a_strict_step_has_nothing_else_change_between_it_and_the_step_before() {
    let strict = |steps: &[&str]| Fixture::one("x, >y").true_on(steps);
    assert_eq!(strict(&["x", "x", "xy"]), [2]);
    assert_eq!(strict(&["x", NOTHING, "y"]), [0usize; 0], "x let go between");
    assert_eq!(strict(&["x", "xz", "xz", "xzy"]), [0usize; 0], "a press between");
    assert_eq!(strict(&["xz", "x", "xy"]), [0usize; 0], "a release between");
    assert_eq!(strict(&["x", "xF", "xFy"]), [0usize; 0], "a direction between");
    assert_eq!(
        strict(&["z", "zx", "zx", "zxy"]),
        [3],
        "what stays held changes nothing"
    );
    assert_eq!(
        strict(&["x", "x", "xyz"]),
        [0usize; 0],
        "another button pressed with it"
    );
    assert_eq!(
        Fixture::one("x, >F").true_on(&["x", "x", "xFz"]),
        [0usize; 0],
        "a button pressed on its tick"
    );
    assert_eq!(
        Fixture::one("D, >~D").true_on(&["Dz", "z"]),
        [1],
        "what changes on the previous step's own tick isn't between"
    );
    assert_eq!(Fixture::one("D, >~D").true_on(&["D", "Dz", "z"]), [0usize; 0]);
    assert_eq!(
        Fixture::one("F, >x").true_on(&["Fx", NOTHING]),
        [0],
        "two steps entered on one tick have nothing between"
    );
    assert_eq!(Fixture::one("F, >x").true_on(&["Fxz", NOTHING]), [0usize; 0]);
}

#[test]
fn a_strict_step_chained_to_the_one_before_may_follow_it_on_a_later_tick() {
    assert_eq!(Fixture::one("F, >x").true_on(&["F", "Fx"]), [1]);
    assert_eq!(
        Fixture::one("F, >x").true_on(&["F", "Fz", "Fzx"]),
        [0usize; 0],
        "a press between"
    );
    assert_eq!(
        Fixture::one("D, >DF").true_on(&["D", "DF"]),
        [0usize; 0],
        "down to down-forward lets go of down exactly, which is another key"
    );
}

#[test]
fn a_repeated_direction_has_to_be_let_go_in_between() {
    assert_eq!(Fixture::one("F, F").true_on(&["F", "F", "F"]), [0usize; 0], "held");
    assert_eq!(Fixture::one("F, F").true_on(&["F", NOTHING, "F"]), [2], "tapped twice");
    assert_eq!(
        Fixture::one("F, F").true_on(&["F", NOTHING, "x", NOTHING, "F"]),
        [0usize; 0],
        "something else came between"
    );
}

#[test]
fn a_charge_counts_how_long_it_was_held() {
    let script = |held_for: usize| {
        let mut steps = vec!["B"; held_for];
        steps.push("F");
        steps.push("Fx");
        steps
    };
    let command = "~30$B, F, x";
    assert_eq!(Fixture::one(command).true_on(&script(30)), [31]);
    assert_eq!(
        Fixture::one(command).true_on(&script(29)),
        [0usize; 0],
        "as the documentation says"
    );
}

#[test]
fn it_stays_true_for_its_buffer_time() {
    let file = "[Defaults]\ncommand.buffer.time = 3\n[Command]\nname = \"c\"\ncommand = x\n";
    assert_eq!(
        Fixture::new(file).true_on(&["x", NOTHING, NOTHING, NOTHING, NOTHING]),
        [0, 1, 2]
    );
    assert_eq!(Fixture::one("x").true_on(&["x", NOTHING]), [0], "one tick, by default");
}

#[test]
fn a_command_doesnt_fire_again_on_what_fired_it() {
    let mut fixture = Fixture::new("[Command]\nname = \"c\"\ncommand = x, y\ntime = 30\n");
    assert_eq!(
        fixture.true_on(&["x", NOTHING, "y", NOTHING, "y", NOTHING, "x", NOTHING, "y"]),
        [2, 8]
    );
}

#[test]
fn of_several_commands_of_a_name_done_together_the_longest_lasts() {
    let short_first = "[Command]\nname = \"c\"\ncommand = x\nbuffer.time = 3\n\
                       [Command]\nname = \"c\"\ncommand = x\nbuffer.time = 9\n";
    let long_first = "[Command]\nname = \"c\"\ncommand = x\nbuffer.time = 9\n\
                      [Command]\nname = \"c\"\ncommand = x\nbuffer.time = 3\n";
    let mut script = vec!["x"];
    script.extend([NOTHING; 12]);
    let nine_ticks: Vec<usize> = (0..9).collect();
    assert_eq!(Fixture::new(short_first).true_on(&script), nine_ticks);
    assert_eq!(Fixture::new(long_first).true_on(&script), nine_ticks);
    // Another press while it is true makes it no shorter.
    let mut again = vec!["x", NOTHING, NOTHING, NOTHING, NOTHING, "x"];
    again.extend([NOTHING; 12]);
    let file = "[Command]\nname = \"c\"\ncommand = x\nbuffer.time = 9\n\
                [Command]\nname = \"c\"\ncommand = x\nbuffer.time = 3\n";
    assert_eq!(Fixture::new(file).true_on(&again), (0..14).collect::<Vec<usize>>());
}

#[test]
fn buttons_together_are_one_event_and_apart_are_not() {
    assert_eq!(Fixture::one("x+y").true_on(&["xy", NOTHING]), [0]);
    assert_eq!(Fixture::one("x+y").true_on(&["x", "xy"]), [0usize; 0]);
    assert_eq!(
        Fixture::one("x").true_on(&["xy", NOTHING]),
        [0],
        "a button among others is still that button"
    );
}

#[test]
fn holds_are_true_while_held_with_no_time_of_their_own() {
    assert_eq!(Fixture::one("/F").true_on(&["F", "DF", "F", NOTHING]), [0, 2]);
    assert_eq!(Fixture::one("/$F").true_on(&["F", "DF", "D", NOTHING]), [0, 1]);
    assert_eq!(Fixture::one("/x").true_on(&["x", "xy", "y"]), [0, 1]);
    assert_eq!(
        Fixture::one("/x+y").true_on(&["x", "xy", "y", "xy", NOTHING]),
        [1, 3],
        "every key of it held"
    );
    assert_eq!(
        Fixture::one("/F+x").true_on(&["F", "Fx", "x", "DFx", "Fx"]),
        [1, 4],
        "the direction exactly, and the button"
    );
}

#[test]
fn a_hold_inside_a_command_is_met_on_any_tick_it_was_held() {
    assert_eq!(Fixture::one("/DB, a").true_on(&["DB", "DB", "DBa"]), [2]);
    assert_eq!(
        Fixture::one("/DB, a").true_on(&["DBa", NOTHING]),
        [0],
        "on the tick it is held"
    );
    assert_eq!(
        Fixture::one("/DB, a").true_on(&["DB", NOTHING, NOTHING, "a"]),
        [3],
        "let go since, within the time"
    );
    assert_eq!(
        Fixture::one("/DB, a").true_on(&["DB", "a"]),
        [1],
        "let go on the tick the button is pressed"
    );
    let mut long_ago = vec!["DB"];
    long_ago.extend([NOTHING; 16]);
    long_ago.push("a");
    assert_eq!(Fixture::one("/DB, a").true_on(&long_ago), [0usize; 0], "past the time");
    assert_eq!(
        Fixture::one("/DB, a").true_on(&["D", "B", "a"]),
        [0usize; 0],
        "never held"
    );
    assert_eq!(
        Fixture::one("/DB, a").true_on(&["DB", "DBa", "DB", "DBa"]),
        [1, 3],
        "held through two presses, both fire"
    );
    assert_eq!(
        Fixture::one("/B, F").true_on(&["B", "F"]),
        [1],
        "a direction after a hold, on the next tick"
    );
    assert_eq!(
        Fixture::one("x, /F").true_on(&["F", "Fx", "F"]),
        [2],
        "a command that ends on a hold, on the tick after its step before"
    );
    assert_eq!(
        Fixture::one("x, /F").true_on(&["F", "Fx", "Fx", "Fx", NOTHING]),
        [2],
        "with nothing changing, and once"
    );
}

#[test]
fn directions_changed_on_one_tick_were_never_what_neither_tick_held() {
    assert_eq!(
        Fixture::one("~D, DF, F, x").true_on(&["D", "F", "Fx"]),
        [0usize; 0],
        "down to forward on one tick never was down-forward"
    );
    assert_eq!(
        Fixture::one("~D, DB, B, y").true_on(&["DB", "B", "By"]),
        [0usize; 0],
        "down-back from nothing is no down let go"
    );
    assert_eq!(
        Fixture::one("~D, DB, B, y").true_on(&["DB", NOTHING, "y"]),
        [0usize; 0],
        "nor is down-back let go a press of back"
    );
    let double_tap = "[Command]\nname = \"c\"\ncommand = B, B\ntime = 10\n";
    assert_eq!(
        Fixture::new(double_tap).true_on(&["DB", "DB", NOTHING, NOTHING, "B"]),
        [0usize; 0],
        "a low guard let go, and then back, is back once"
    );
    assert_eq!(Fixture::new(double_tap).true_on(&["B", NOTHING, "B"]), [2]);
    // Rolled through each direction, a motion is what it was.
    assert_eq!(Fixture::one("~D, DB, B, y").true_on(&["D", "DB", "B", "By"]), [3]);
}

#[test]
fn directions_let_go_together_are_one_release_held_as_long_as_the_longest() {
    let mut steps = vec!["B"; 30];
    steps.extend(["DB", NOTHING, "F", "Fx"]);
    assert_eq!(
        Fixture::one("~30$B, $F, x").true_on(&steps),
        [33],
        "down held a tick doesn't shorten how long back was"
    );
    assert_eq!(
        Fixture::one("~DB, >F").true_on(&["DB", "F"]),
        [0usize; 0],
        "down let go of as well is a key let go of between"
    );
    assert_eq!(
        Fixture::one("~B").true_on(&["DB", NOTHING]),
        [1],
        "down-back let go of lets go of back"
    );
}

#[test]
fn a_direction_with_a_button_in_one_step_goes_in_on_one_tick() {
    assert_eq!(Fixture::one("F+x").true_on(&["Fx", NOTHING]), [0], "both on one tick");
    assert_eq!(
        Fixture::one("F+x").true_on(&["F", "Fx", NOTHING]),
        [0usize; 0],
        "forward held before x"
    );
    assert_eq!(
        Fixture::one("F+x").true_on(&["x", "Fx", NOTHING]),
        [0usize; 0],
        "x held before forward"
    );
    assert_eq!(
        Fixture::one("F+x").true_on(&["D", "Fx"]),
        [1],
        "down let go of as forward and x go in"
    );
    assert_eq!(Fixture::one("D+F").true_on(&["D", "DF", NOTHING, "DF"]), [0usize; 0]);
}

#[test]
fn a_turn_with_a_side_held_lets_it_go_and_presses_the_other() {
    let commands = ["D", "$D", "DB", "B", "$B", "F", "$F", "~F", "~$F", "~DF"];
    for (held_before, held_after, made_true) in [
        ("DF", "DB", &["$D", "DB", "$B", "~$F", "~DF"][..]),
        ("B", "F", &["F", "$F"]),
    ] {
        let mut fixture = Fixture::each_named(&commands);
        for _ in 0..TICKS_HELD_BEFORE_A_TURN {
            fixture.step(held_before);
        }
        fixture.turn();
        fixture.step(held_after);
        assert_eq!(fixture.true_names(), made_true, "{held_before} held through a turn");
        for _ in 0..TICKS_SEEN_AFTER_A_TURN {
            fixture.step(held_after);
            assert_eq!(fixture.true_names(), [""; 0], "{held_before} held through a turn");
        }
    }
}

#[test]
fn what_is_held_through_a_turn_is_held_on_its_new_side_at_once() {
    let mut fixture = Fixture::each_named(&["/F", "/B"]);
    fixture.step("F");
    assert_eq!(fixture.true_names(), ["/F"]);
    fixture.turn();
    fixture.step("B");
    assert_eq!(fixture.true_names(), ["/B"], "on the tick of the turn");
    fixture.turn();
    fixture.step("F");
    assert_eq!(fixture.true_names(), ["/F"], "and back again");
}

#[test]
fn a_press_after_a_turn_is_a_press() {
    let commands = ["D", "$D", "DB", "B", "$B", "F", "$F"];
    for (pressed, made_true) in [
        ("D", &["D", "$D"][..]),
        ("DB", &["$D", "DB", "$B"]),
        ("B", &["B", "$B"]),
        ("F", &["F", "$F"]),
    ] {
        let mut fixture = Fixture::each_named(&commands);
        fixture.step("DF");
        fixture.turn();
        fixture.step("DB");
        fixture.step(NOTHING);
        fixture.step(pressed);
        assert_eq!(fixture.true_names(), made_true, "{pressed} pressed after the turn");
    }
}

#[test]
fn what_was_entered_before_a_turn_stays_as_it_was_entered() {
    let mut fixture = Fixture::one("~D, DF, F, x");
    fixture.step("D");
    fixture.step("DF");
    fixture.step("F");
    fixture.turn();
    fixture.step("B");
    fixture.step("Bx");
    assert_eq!(fixture.active[0], 1, "the motion was forward as it was entered");
}

#[test]
fn remapped_buttons_are_what_the_file_says() {
    let file = "[Remap]\nx = y\n[Command]\nname = \"c\"\ncommand = x\n[Command]\nname = \"d\"\ncommand = y\n";
    let mut fixture = Fixture::new(file);
    assert_eq!(fixture.true_on(&["y", NOTHING, "x"]), [0]);
    let file = "[Remap]\nx = q\ny = Z\n[Command]\nname = \"c\"\ncommand = x\n\
                [Command]\nname = \"d\"\ncommand = y\n";
    let mut fixture = Fixture::new(file);
    fixture.step("x");
    assert_eq!(
        fixture.true_names(),
        ["c"],
        "a value that isn't a button leaves the button"
    );
    fixture.step(NOTHING);
    fixture.step("z");
    assert_eq!(fixture.true_names(), ["d"], "a value read without regard to case");
}

#[test]
fn language_sections_replace_the_defaults_and_the_remap_but_not_the_commands() {
    let file = "[Defaults]\ncommand.buffer.time = 3\n[Remap]\nx = y\n[ja.Defaults]\n[ja.Remap]\ny = z\n\
                [Command]\nname = \"c\"\ncommand = x\n";
    let mut japanese = Fixture::in_language(file, "ja");
    assert_eq!(
        japanese.true_on(&["x", NOTHING, "y", NOTHING, NOTHING]),
        [0],
        "x is not remapped there, and the buffer time is the default one tick"
    );
    let mut english = Fixture::in_language(file, "en");
    assert_eq!(english.true_on(&["x", NOTHING, "y", NOTHING, NOTHING]), [2, 3, 4]);
}

#[test]
fn what_cant_be_read_is_skipped_but_stays_named() {
    let list = CommandList::from_text(
        &TextFile::parse(
            "[Command]\nname = \"bad\"\ncommand = q\n[Command]\nname = \"good\"\ncommand = x\n[Command]\ncommand = y\n",
        ),
        mugen_text::NO_LANGUAGE,
    );
    assert_eq!(list.names(), ["bad", "good"]);
    assert_eq!(list.command_count(), 1);
}

/// Follows Ikemen-GO: a step written blank asks for nothing, and is entered on any tick after
/// the step before, a tick that changes nothing too: a later one, unless it chains to the step
/// after it, as it does to a button.
#[test]
fn a_blank_step_is_entered_on_any_tick() {
    let none: [usize; 0] = [];
    assert_eq!(
        Fixture::one("x,").true_on(&["x", NOTHING, NOTHING]),
        [1],
        "after a last comma"
    );
    assert_eq!(Fixture::one("x,").true_on(&["x", "x", "x"]), [1], "x still held");
    assert_eq!(Fixture::one("x,,y").true_on(&["x", "y", NOTHING]), [1], "between two");
    assert_eq!(Fixture::one("x,,y").true_on(&["x", NOTHING, NOTHING, "y"]), [3]);
    assert_eq!(
        Fixture::one("x,,y").true_on(&["xy", NOTHING]),
        none,
        "not on the tick of x"
    );
    assert_eq!(
        Fixture::one(",x").true_on(&[NOTHING, "x", NOTHING]),
        [1],
        "before the first"
    );
    assert_eq!(Fixture::one(",x").true_on(&["x"]), [0], "from the first tick");
    let mut motion = Fixture::one("~D, DF, F, x,");
    assert_eq!(motion.true_on(&["D", "DF", "F", "Fx", "F", NOTHING]), [4]);
    let mut blank = Fixture::each_named(&["", ",", "x"]);
    assert_eq!(
        blank.list.command_count(),
        1,
        "a command with no key at all is left out"
    );
    blank.step("x");
    assert_eq!(blank.true_names(), ["x"]);
}

/// A `buffer.time` as long as a file can write, done in a hit pause, is true, with no time to
/// add.
#[test]
fn the_longest_buffer_time_done_in_a_hit_pause_is_true() {
    let file = format!("[Command]\nname = \"c\"\ncommand = x\nbuffer.time = {}\n", i32::MAX);
    let mut hit = Fixture::new(&file);
    hit.step_frozen("x");
    assert_eq!(hit.active[0], i32::MAX);
    let mut pause = Fixture::new(&file);
    pause.step_ending_a_pause("x");
    pause.step(NOTHING);
    assert_eq!(pause.true_names(), ["c"]);
}

#[test]
fn it_goes_on_working_when_the_history_comes_round() {
    let mut fixture = Fixture::one("x, y");
    for _ in 0..300 {
        fixture.step("a");
        fixture.step(NOTHING);
    }
    assert_eq!(fixture.true_on(&["x", NOTHING, "y"]), [2]);
}

#[test]
fn a_command_begun_long_ago_goes_in_within_its_time() {
    let script = |time: u32| {
        let mut fixture = Fixture::new(&format!("[Command]\nname = \"c\"\ncommand = x, y\ntime = {time}\n"));
        fixture.step("x");
        for _ in 0..300 {
            fixture.step("a");
            fixture.step(NOTHING);
        }
        fixture.true_on(&["y"])
    };
    assert_eq!(script(1000), [0], "six hundred ticks and as many presses later");
    assert_eq!(script(600), [0usize; 0], "its time is over");
}

#[test]
fn a_saved_state_goes_on_as_the_original_does() {
    let mut fixture = Fixture::one("~D, DF, F, x");
    fixture.step("D");
    fixture.step("DF");
    let saved = fixture.state.clone();
    let saved_active = fixture.active.clone();
    fixture.step("U");
    fixture.step(NOTHING);
    fixture.state.clone_from(&saved);
    fixture.active = saved_active;
    assert_eq!(fixture.state, saved);
    fixture.tick = 2;
    assert_eq!(fixture.true_on(&["F", "Fx"]), [1]);
}

#[test]
fn near_a_pauses_end_what_is_true_is_held_and_what_is_done_lasts_a_tick_more() {
    let file = "[Command]\nname = \"c\"\ncommand = x\ntime = 1\nbuffer.time = 3\n";
    let mut before = Fixture::new(file);
    before.step("x");
    before.step(NOTHING);
    assert_eq!(before.active[0], 2);
    before.step_ending_a_pause(NOTHING);
    before.step_ending_a_pause(NOTHING);
    assert_eq!(before.active[0], 2, "held where it was");
    assert_eq!(before.true_on(&[NOTHING; 3]), [0], "then it counts down again");
    let mut during = Fixture::new(file);
    during.step_ending_a_pause(NOTHING);
    during.step_ending_a_pause("x");
    assert_eq!(during.active[0], 4, "its buffer.time and a tick");
    during.step_ending_a_pause(NOTHING);
    assert_eq!(
        during.true_on(&[NOTHING; 5]),
        [0, 1, 2],
        "true for its buffer.time after the pause"
    );
    let mut hit = Fixture::new(file);
    hit.step_frozen("x");
    assert_eq!(hit.active[0], 4, "a hit pause the same");
}

#[test]
fn a_buffer_time_below_one_is_one() {
    for buffer_time in [0, -5] {
        let file = format!("[Command]\nname = \"c\"\ncommand = x\nbuffer.time = {buffer_time}\n");
        assert_eq!(
            Fixture::new(&file).true_on(&["x", NOTHING, NOTHING]),
            [0],
            "{buffer_time}"
        );
    }
}

/// A list of one command, a quarter circle and x, with `time` ticks to do it in.
fn quarter_circle_with_time(time: usize) -> CommandList {
    let file = format!("[Command]\nname = \"theirs\"\ncommand = ~D, DF, F, x\ntime = {time}\n");
    CommandList::from_text(&TextFile::parse(&file), mugen_text::NO_LANGUAGE)
}

/// A quarter circle begun `begun_before` ticks before its last tick: down held, down and
/// forward on the tick it begins on, letting go of down, forward held, and x with forward last.
fn quarter_circle_begun(begun_before: usize) -> Vec<ButtonSet> {
    const TICKS_DOWN_IS_HELD: usize = 3;
    let mut script = vec![held("D"); TICKS_DOWN_IS_HELD];
    script.push(held("DF"));
    script.extend(std::iter::repeat_n(held("F"), begun_before - 1));
    script.push(held("Fx"));
    script
}

/// A list of its own for a player that starts reading another: one press, of the default
/// `time`.
fn own_list() -> CommandList {
    CommandList::from_text(
        &TextFile::parse("[Command]\nname = \"mine\"\ncommand = a\n"),
        mugen_text::NO_LANGUAGE,
    )
}

/// The numbers [`BothLists`] gives its lists, as a fight numbers its characters.
const OWN: usize = 0;
const OTHER: usize = 1;

/// A fight's player with its own list and another's, both stepped on every tick, as a fight
/// steps the list of every root player's character; it reads its own list until it switches to
/// the other's, which is only a matter of which list is read. Beside it, the other list read on
/// its own all along.
struct BothLists {
    own: CommandList,
    other: CommandList,
    commands: PlayerCommands,
    all_along: CommandState,
    all_along_active: Vec<i32>,
    tick: u32,
}

impl BothLists {
    fn new(other: CommandList) -> Self {
        let own = own_list();
        let room = CommandRoom::for_lists([&own, &other]);
        let all_along = CommandState::new(&other);
        let all_along_active = vec![0; other.names().len()];
        Self {
            own,
            other,
            commands: PlayerCommands::with_room(2, room),
            all_along,
            all_along_active,
            tick: 0,
        }
    }

    /// One tick of `buttons`: the other list, as the player reads it once it has switched, comes
    /// to what it is read on its own all along.
    fn step(&mut self, buttons: ButtonSet) {
        let lists = [(OWN, &self.own), (OTHER, &self.other)];
        self.commands.update(lists, buttons, self.tick, Some(0));
        self.all_along
            .update(&self.other, buttons, self.tick, Some(0), &mut self.all_along_active);
        assert_eq!(
            self.commands.active(OTHER),
            Some(self.all_along_active.as_slice()),
            "tick {}",
            self.tick
        );
        self.tick += 1;
    }

    /// Whether the other list's first name is true on the tick just stepped, for a player that
    /// has switched to it.
    fn other_true(&self) -> bool {
        self.commands.active(OTHER).unwrap()[0] != 0
    }
}

/// Whether the last tick of `script`, the first a player that switches to `other` reads it on,
/// makes its one name true.
fn true_on_the_first_tick_after_a_switch(other: CommandList, script: &[ButtonSet]) -> bool {
    let mut player = BothLists::new(other);
    for buttons in script {
        player.step(*buttons);
    }
    player.other_true()
}

#[test]
fn a_dash_tapped_across_a_switch_is_true_on_the_first_tick_the_other_list_is_read() {
    // Forward tapped every 9 ticks, the last time on the first tick the other list is read: the
    // first two taps make one dash before the switch, the last two another on that tick.
    const TICKS_BETWEEN_TAPS: usize = 9;
    const TAPS: usize = 4;
    let dash = CommandList::from_text(
        &TextFile::parse("[Command]\nname = \"dash\"\ncommand = F, F\n"),
        mugen_text::NO_LANGUAGE,
    );
    let mut player = BothLists::new(dash);
    let first_tick_read = TICKS_BETWEEN_TAPS * (TAPS - 1);
    let mut true_on = Vec::new();
    for tick in 0..=first_tick_read {
        let tapped = tick % TICKS_BETWEEN_TAPS == 0;
        player.step(held(if tapped { "F" } else { NOTHING }));
        if player.other_true() {
            true_on.push(tick);
        }
    }
    assert_eq!(true_on, [TICKS_BETWEEN_TAPS, first_tick_read]);
    assert_eq!(player.commands.active(OWN), Some([0].as_slice()), "a isn't pressed");
}

#[test]
fn a_motion_as_long_as_its_time_finishes_after_a_switch() {
    // The stock characters' longest, and a long motion of a character's own file.
    for time in [20, 80] {
        assert!(
            true_on_the_first_tick_after_a_switch(quarter_circle_with_time(time), &quarter_circle_begun(time)),
            "{time}: its first step long before the switch, its last on the first tick after it"
        );
        // One tick slower, it is out of time, as it is for a player that read it all along.
        assert!(
            !true_on_the_first_tick_after_a_switch(quarter_circle_with_time(time), &quarter_circle_begun(time + 1)),
            "{time}"
        );
    }
}

#[test]
fn a_restore_in_the_middle_of_a_motion_reads_on_as_without_it() {
    const TIME: usize = 80;
    let script = quarter_circle_begun(TIME);
    let (before, after) = script.split_at(script.len() / 2);
    let mut straight = BothLists::new(quarter_circle_with_time(TIME));
    for buttons in before {
        straight.step(*buttons);
    }
    let saved = straight.commands.clone();
    let saved_tick = straight.tick;
    // A rollback: a copy that went on with other buttons is put back to the save.
    let mut restored = BothLists::new(quarter_circle_with_time(TIME));
    for written in ["x", "D", NOTHING] {
        let buttons = held(written);
        restored.commands.update(
            [(OWN, &restored.own), (OTHER, &restored.other)],
            buttons,
            restored.tick,
            Some(0),
        );
        restored.tick += 1;
    }
    restored.commands.clone_from(&saved);
    restored.tick = saved_tick;
    restored.all_along = straight.all_along.clone();
    restored.all_along_active.clone_from(&straight.all_along_active);
    assert_eq!(restored.commands, straight.commands);
    for buttons in after {
        straight.step(*buttons);
        restored.step(*buttons);
        assert_eq!(restored.commands, straight.commands);
    }
    assert!(straight.other_true(), "the motion is done");
}

#[test]
fn a_list_given_in_the_place_of_another_starts_with_nothing_entered() {
    let other = quarter_circle_with_time(80);
    let script = quarter_circle_begun(10);
    let (last, before) = script.split_last().unwrap();
    let own = own_list();
    let room = CommandRoom::for_lists([&own, &other]);
    let mut commands = PlayerCommands::with_room(2, room);
    for (tick, buttons) in (0..).zip(before) {
        commands.update([(OWN, &own), (OWN, &own)], *buttons, tick, Some(0));
    }
    // A new member comes in: its list, numbered otherwise, takes the second place.
    commands.update([(OWN, &own), (OTHER, &other)], *last, before.len() as u32, Some(0));
    assert_eq!(
        commands.active(OTHER),
        Some([0].as_slice()),
        "nothing of the motion was entered in it"
    );
}
#[test]
fn a_hit_pause_holds_what_is_true_where_it_is() {
    // `time = 1` makes a press true for that tick only, until something holds it.
    let mut commands = Fixture::new("[Command]\nname = \"c\"\ncommand = x\ntime = 1\nbuffer.time = 3\n");
    commands.step("x");
    let time = commands.active[0];
    assert!(time > 0);
    commands.step_frozen("");
    commands.step_frozen("");
    assert_eq!(commands.active[0], time);
    commands.step("");
    assert_eq!(commands.active[0], time - 1);
}

/// Runs only when `RETRO_MUGEN_CONTENT` names the stock content: every command of the stock
/// characters is read, every name has a way of holding buttons its own commands take, and a
/// [`NamesReading`](crate::NamesReading) has room to follow each name's commands step by step.
#[test]
fn every_command_of_the_stock_characters_is_read_and_can_be_entered() {
    let Ok(content) = std::env::var("RETRO_MUGEN_CONTENT") else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for character in ["kfm", "kfm720"] {
        let path = std::path::Path::new(&content)
            .join("chars")
            .join(character)
            .join(format!("{character}.cmd"));
        let text = TextFile::from_bytes(&std::fs::read(&path).unwrap());
        let list = CommandList::from_text(&text, mugen_text::NO_LANGUAGE);
        assert_eq!(
            list.command_count(),
            text.sections_named("Command").count(),
            "{character}"
        );
        for (name, written) in list.names().iter().enumerate() {
            let need = crate::CommandNeed {
                name: name as u16,
                wanted: true,
            };
            assert!(list.input_recipe(&[need]).is_some(), "{character}: {written}");
            let reading = crate::NamesReading::new(&list, &[name as u16]).unwrap();
            assert!(reading.is_exact(), "{character}: {written} is read exactly");
        }
    }
}
