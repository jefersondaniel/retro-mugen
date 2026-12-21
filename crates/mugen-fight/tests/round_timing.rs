//! When everything of a round happens, tick by tick, where its clocks, pauses, skips and results
//! meet: what `RoundState` answers, who has control and is read, the timer, life, the score and
//! its icons, sounds, announcements and fades.
//!
//! Each fight is written out as a [`Track`] for each of those: every value it had and for how many
//! ticks. Each tick of it is also run again from a saved copy, as a rollback does.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use std::fmt::Write;

use mugen_expressions::cell;
use mugen_fight::{
    FightRules, FightScreenDefinition, FightSoundFile, FightState, StageScene, StageSceneKind, SIDE_COUNT,
};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_text::TextFile;
use synthetic_fight::{Fight, NOTHING};

/// The first player holds an attack button, which skips what can be skipped.
const ATTACK: [ButtonSet; 2] = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
/// How many places of each side's win icons are looked at.
const PLACES: usize = 3;
/// A timer whose counts are ticks.
const TIMER: &str = "[Time]\nframespercount = 1\n";

/// The states a knocked-out player falls and lies in, and the lose, draw and win poses.
const ROUND_END_STATES: &str = "\
[Statedef 5030]
[State 5030, 1]
type = ChangeState
trigger1 = 1
value = 5150
[Statedef 5150]
type = L
[State 5150, 1]
type = Null
trigger1 = 0
[Statedef 170]
type = S
ctrl = 0
[State 170, 1]
type = Null
trigger1 = 0
[Statedef 175]
type = S
ctrl = 0
[State 175, 1]
type = Null
trigger1 = 0
[Statedef 180]
type = S
ctrl = 0
[State 180, 1]
type = Null
trigger1 = 0
";

/// `[Round]`'s keys when a fight doesn't change them: short waits, each of its own length, so
/// that one taken for another shows; a sound for every call and every announcement.
const ROUND_KEYS: [(&str, &str); 24] = [
    ("match.wins", "2"),
    ("match.maxdrawgames", "1"),
    ("start.waittime", "3"),
    ("round.time", "1"),
    ("callfight.time", "4"),
    ("shutter.time", "5"),
    ("fight.time", "2"),
    ("ctrl.time", "6"),
    ("KO.time", "-8"),
    ("KO.sndtime", "-9"),
    ("slow.time", "0"),
    ("over.hittime", "4"),
    ("over.waittime", "7"),
    ("over.wintime", "5"),
    ("over.time", "40"),
    ("win.time", "1"),
    ("round.default.snd", "1,0"),
    ("fight.snd", "2,0"),
    ("KO.snd", "3,0"),
    ("DKO.snd", "3,1"),
    ("TO.snd", "3,2"),
    ("round.sndtime", "0"),
    ("fight.sndtime", "3"),
    ("round.default.displaytime", "3"),
];
const ANNOUNCEMENTS: [&str; 6] = ["fight", "KO", "DKO", "TO", "win", "draw"];

/// `[Round]` with `changed` in place of the keys of the same name, or besides them.
fn round_section(changed: &[(&str, &str)]) -> String {
    let mut section = String::from("[Round]\n");
    let is_changed = |key: &str| changed.iter().any(|(changed, _)| *changed == key);
    let kept = ROUND_KEYS.iter().filter(|(key, _)| !is_changed(key));
    for (key, value) in kept.chain(changed) {
        writeln!(section, "{key} = {value}").unwrap();
    }
    for name in ANNOUNCEMENTS.iter().chain(&["round.default"]) {
        writeln!(section, "{name}.font = 1,0\n{name}.text = \"{name}\"").unwrap();
        if *name != "round.default" {
            writeln!(section, "{name}.displaytime = 4").unwrap();
        }
    }
    section
}

/// State code that runs in every state, on every tick, with the round's end states.
fn always(controllers: &str) -> String {
    format!("[Statedef -2]\n[State -2, 0]\ntype = Null\ntrigger1 = 0\n{controllers}{ROUND_END_STATES}")
}

/// Takes its own life as `GameTime` reaches each of `ticks`.
fn gives_up_on(ticks: &[u32]) -> String {
    let mut controller = String::from("[State -2, gives up]\ntype = LifeSet\nvalue = 0\n");
    for (index, tick) in ticks.iter().enumerate() {
        writeln!(controller, "trigger{} = GameTime = {tick}", index + 1).unwrap();
    }
    controller
}

/// Sets its own life to `life` as `GameTime` reaches `tick`.
fn hurt_on(tick: u32, life: u32) -> String {
    format!("[State -2, hurt]\ntype = LifeSet\ntrigger1 = GameTime = {tick}\nvalue = {life}\n")
}

/// Asserts `flag` while `trigger` holds.
fn asserts(flag: &str, trigger: &str) -> String {
    format!("[State -2, {flag}]\ntype = AssertSpecial\ntrigger1 = {trigger}\nflag = {flag}\n")
}

/// A fight whose players run `first` and `second` on every tick, with `keys` changed.
fn fight(first: &str, second: &str, keys: &[(&str, &str)]) -> Fight {
    Fight {
        fight_screen: FightScreenDefinition::from_text(
            "fight.def",
            &TextFile::parse(&format!("{TIMER}{}", round_section(keys))),
        ),
        ..Fight::new(&always(first), &always(second))
    }
}

/// One thing seen of a fight on each of its ticks.
struct Track {
    name: &'static str,
    read: fn(&FightState) -> String,
    /// What it reads when there is nothing to say: a track that never reads anything else isn't
    /// written.
    usual: &'static str,
}

const TRACKS: [Track; 16] = [
    Track {
        name: "round",
        read: |state| state.score.round_number.to_string(),
        usual: "1",
    },
    Track {
        name: "state",
        read: |state| state.players[0].cells[cell::ROUND_STATE].to_string(),
        usual: "",
    },
    Track {
        name: "states",
        read: |state| by_side(|side| state.players[side].state_number().to_string()),
        usual: "0/0",
    },
    Track {
        name: "control",
        read: |state| by_side(|side| state.players[side].cells[cell::CONTROL].to_string()),
        usual: "",
    },
    Track {
        name: "buttons",
        read: |state| {
            String::from(if state.players[0].input_stopped {
                "stopped"
            } else {
                "read"
            })
        },
        usual: "read",
    },
    Track {
        name: "time",
        read: |state| state.round.time_left.to_string(),
        usual: "",
    },
    Track {
        name: "life",
        read: |state| by_side(|side| state.players[side].life().to_string()),
        usual: "1000/1000",
    },
    Track {
        name: "wins",
        read: |state| format!("{}/{}", state.score.wins[0], state.score.wins[1]),
        usual: "0/0",
    },
    Track {
        name: "draws",
        read: |state| state.score.draws.to_string(),
        usual: "0",
    },
    Track {
        name: "icons",
        read: |state| by_side(|side| icons(state, side)),
        usual: "-/-",
    },
    Track {
        name: "result",
        read: |state| by_side(|side| result_cells(state, side)),
        usual: "-/-",
    },
    Track {
        name: "heard",
        read: heard,
        usual: "-",
    },
    Track {
        name: "shown",
        read: announced,
        usual: "-",
    },
    Track {
        name: "dark",
        read: |state| share(state.round.darkness()),
        usual: "no",
    },
    Track {
        name: "bars",
        read: |state| state.round.bars_closed().map_or_else(|| String::from("-"), share),
        usual: "-",
    },
    Track {
        name: "helpers",
        read: |state| {
            let helpers = state.players[SIDE_COUNT..].iter().filter(|player| player.in_use);
            helpers.count().to_string()
        },
        usual: "0",
    },
];

fn by_side(read: impl Fn(usize) -> String) -> String {
    format!("{}/{}", read(0), read(1))
}

/// How far a fade has gone: the tick it starts to leave an end and the one it reaches the other
/// are what counts here, and the steps between are the fade's own tests'.
fn share(progress: f32) -> String {
    let share = match progress {
        0.0 => "no",
        1.0 => "whole",
        _ => "part",
    };
    share.to_string()
}

/// The icons of a side's places, up to the last that shows one, a perfect win's marked with `*`.
fn icons(state: &FightState, side: usize) -> String {
    let mut shown: Vec<String> = (0..PLACES)
        .map(|place| {
            state.win_shown(side, place).map_or_else(
                || String::from("-"),
                |won| format!("{:?}{}", won.icon, if won.perfect { "*" } else { "" }),
            )
        })
        .collect();
    while shown.len() > 1 && shown.last().is_some_and(|icon| icon == "-") {
        shown.pop();
    }
    shown.join("+")
}

/// What the triggers of the round's result answer `side`'s player.
fn result_cells(state: &FightState, side: usize) -> String {
    let cells = &state.players[side].cells;
    let answers = [
        (cell::WIN, "Win"),
        (cell::WIN_KO, "WinKO"),
        (cell::WIN_TIME, "WinTime"),
        (cell::WIN_PERFECT, "WinPerfect"),
        (cell::LOSE, "Lose"),
        (cell::LOSE_KO, "LoseKO"),
        (cell::LOSE_TIME, "LoseTime"),
        (cell::DRAW_GAME, "DrawGame"),
        (cell::MATCH_OVER, "MatchOver"),
    ];
    let true_ones: Vec<&str> = answers
        .iter()
        .filter(|(cell, _)| cells[*cell] != 0)
        .map(|(_, name)| *name)
        .collect();
    joined(&true_ones)
}

/// The fight screen's sounds of the tick.
fn heard(state: &FightState) -> String {
    let of_the_screen = state
        .sounds
        .iter()
        .filter(|sound| sound.file == FightSoundFile::FightScreen);
    let names: Vec<&str> = of_the_screen
        .map(|sound| match (sound.sound.group, sound.sound.number) {
            (1, _) => "round",
            (2, _) => "fight",
            (3, 0) => "KO",
            (3, 1) => "DKO",
            (3, 2) => "TO",
            other => panic!("no sound is {other:?}"),
        })
        .collect();
    joined(&names)
}

fn announced(state: &FightState) -> String {
    let kinds: Vec<String> = state
        .announcements
        .iter()
        .map(|shown| format!("{:?}", shown.kind))
        .collect();
    joined(&kinds.iter().map(String::as_str).collect::<Vec<_>>())
}

fn joined(names: &[&str]) -> String {
    if names.is_empty() {
        String::from("-")
    } else {
        names.join("+")
    }
}

/// `values` in order, each with the ticks it lasted, and numbers that fall by one a tick as
/// `from>to`.
fn written(values: &[String]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (index, value) in values.iter().enumerate() {
        match runs.last_mut() {
            Some((from, ticks)) if values[*from] == *value => *ticks += 1,
            _ => runs.push((index, 1)),
        }
    }
    let number = |run: &(usize, usize)| values[run.0].parse::<i32>().ok().filter(|_| run.1 == 1);
    let mut words: Vec<String> = Vec::new();
    let mut index = 0;
    while index < runs.len() {
        let mut last = index;
        while last + 1 < runs.len()
            && number(&runs[last]).is_some_and(|value| number(&runs[last + 1]) == Some(value - 1))
        {
            last += 1;
        }
        if last > index + 1 {
            words.push(format!("{}>{}", values[runs[index].0], values[runs[last].0]));
            index = last + 1;
            continue;
        }
        let (from, ticks) = runs[index];
        words.push(format!("{}:{ticks}", values[from]));
        index += 1;
    }
    words.join(" ")
}

/// Plays `ticks` ticks of `state`, its persons holding what `held` says on each, with `change`
/// done before each, and writes every track that has something to say, a line each. Ticks count
/// from 0, as `GameTime` does.
///
/// Every tick is run twice: from the state itself, and from a save made over an older copy, as a
/// rollback's is. Both give the same fight.
fn play(
    fight: &Fight,
    mut state: FightState,
    ticks: u32,
    held: impl Fn(u32) -> [ButtonSet; 2],
    change: impl Fn(u32, &mut FightState),
) -> String {
    let data = fight.data();
    let mut seen: [Vec<String>; TRACKS.len()] = std::array::from_fn(|_| Vec::new());
    let mut saved = state.clone();
    for tick in 0..ticks {
        change(tick, &mut state);
        saved.clone_from(&state);
        state.tick(&data, held(tick));
        saved.tick(&data, held(tick));
        assert_eq!(saved, state, "tick {tick}, run again from a save");
        assert_eq!(saved.digest(), state.digest(), "tick {tick}");
        for (track, values) in TRACKS.iter().zip(&mut seen) {
            values.push((track.read)(&state));
        }
    }
    let mut text = String::new();
    for (track, values) in TRACKS.iter().zip(&seen) {
        if values.iter().any(|value| value != track.usual) {
            writeln!(text, "{}: {}", track.name, written(values)).unwrap();
        }
    }
    text
}

fn nothing_held(_: u32) -> [ButtonSet; 2] {
    NOTHING
}

fn no_change(_: u32, _: &mut FightState) {}

/// The fight of `fight` about to start, with `time` ticks on its timer.
fn start(fight: &Fight, time: i32) -> FightState {
    FightState::new(fight.data(), Random::new(1), time)
}

/// Compares what [`play`] wrote with what is expected of it, line by line.
#[track_caller]
fn expect(found: &str, expected: &str) {
    let lines = |text: &str| -> Vec<String> { text.trim().lines().map(|line| line.trim().to_string()).collect() };
    let (found_lines, expected_lines) = (lines(found), lines(expected));
    assert!(
        found_lines == expected_lines,
        "found:\n{found}\nexpected:\n{}\n",
        expected_lines.join("\n")
    );
}

/// The first player makes a helper on the round's first tick: what a skip that lands takes away,
/// and one called off leaves.
const MAKES_A_HELPER: &str = "\
[State -2, makes]
type = Helper
trigger1 = !IsHelper && GameTime = 0
stateno = 0
";

#[test]
fn a_press_on_the_first_tick_skips_the_intro_before_the_opening_is_over() {
    let fight = fight(MAKES_A_HELPER, &asserts("Intro", "1"), &[("start.waittime", "12")]);
    let found = play(
        &fight,
        start(&fight, 50),
        30,
        |tick| if tick == 0 { ATTACK } else { NOTHING },
        no_change,
    );
    expect(
        &found,
        "\
        state: 0:5 1:16 2:9
        states: 5900/5900:5 0/0:25
        control: 0/0:5 1/1:25
        time: 50:21 49>41
        heard: -:10 round:1 -:7 fight:1 -:11
        shown: -:11 Round(1):2 -:4 Fight:3 -:10
        dark: whole:1 part:4 no:25
        bars: no:1 part:4 whole:1 part:4 no:1 -:19
        helpers: 1:5 0:25
        ",
    );
}

#[test]
fn an_intro_that_ends_while_the_bars_close_calls_the_skip_off() {
    // Asserted again once the bars have opened, which holds nothing.
    let intro = asserts("Intro", "RoundState = 1 && (GameTime < 8 || GameTime > 14)");
    let fight = fight(MAKES_A_HELPER, &intro, &[]);
    let found = play(
        &fight,
        start(&fight, 50),
        34,
        |tick| if tick == 6 { ATTACK } else { NOTHING },
        no_change,
    );
    expect(
        &found,
        "\
        state: 0:3 1:24 2:7
        states: 5900/5900:27 0/0:7
        control: 0/0:27 1/1:7
        time: 50:27 49>43
        heard: -:16 round:1 -:7 fight:1 -:9
        shown: -:17 Round(1):2 -:4 Fight:3 -:8
        dark: whole:1 part:10 no:23
        bars: -:6 no:1 part:4 whole:1 part:4 no:1 -:17
        helpers: 1:34
        ",
    );
}

#[test]
fn a_press_in_an_opening_whose_intro_is_never_asserted_again_is_called_off() {
    let intro = asserts("Intro", "GameTime = 0");
    let fight = fight(MAKES_A_HELPER, &intro, &[("shutter.time", "9")]);
    let found = play(
        &fight,
        start(&fight, 50),
        34,
        |tick| if tick == 0 { ATTACK } else { NOTHING },
        no_change,
    );
    expect(
        &found,
        "\
        state: 0:3 1:26 2:5
        states: 5900/5900:29 0/0:5
        control: 0/0:29 1/1:5
        time: 50:29 49>45
        heard: -:18 round:1 -:7 fight:1 -:7
        shown: -:19 Round(1):2 -:4 Fight:3 -:6
        dark: whole:1 part:8 no:25
        bars: no:1 part:8 whole:1 part:8 no:1 -:15
        helpers: 1:34
        ",
    );
}

#[test]
fn a_shutter_of_no_ticks_lands_the_skip_on_the_next_tick() {
    let fight = fight(MAKES_A_HELPER, &asserts("Intro", "1"), &[("shutter.time", "0")]);
    let found = play(
        &fight,
        start(&fight, 50),
        20,
        |tick| if tick == 5 { ATTACK } else { NOTHING },
        no_change,
    );
    expect(
        &found,
        "\
        state: 0:3 1:14 2:3
        states: 5900/5900:6 0/0:14
        control: 0/0:6 1/1:14
        time: 50:17 49>47
        heard: -:6 round:1 -:7 fight:1 -:5
        shown: -:7 Round(1):2 -:4 Fight:3 -:4
        dark: whole:1 part:5 no:14
        bars: -:5 whole:1 no:1 -:13
        helpers: 1:6 0:14
        ",
    );
}

#[test]
fn a_skip_asked_for_lands_at_once_in_the_opening_and_in_the_intro_and_not_in_the_call() {
    let skip_on = |asked: u32| {
        let fight = fight(MAKES_A_HELPER, &asserts("Intro", "GameTime < 7"), &[]);
        play(&fight, start(&fight, 50), 18, nothing_held, |tick, state| {
            if tick == asked {
                state.skip_intro();
                assert_eq!(state.round.bars_closed(), Some(1.0), "closed until the next tick");
            }
        })
    };
    expect(
        &skip_on(1),
        "\
        state: 0:1 1:11 2:6
        states: 5900/5900:1 0/0:17
        control: 0/0:1 1/1:17
        time: 50:12 49>44
        heard: -:1 round:1 -:7 fight:1 -:8
        shown: -:2 Round(1):2 -:4 Fight:3 -:7
        dark: whole:1 no:17
        bars: -:1 no:1 -:16
        helpers: 1:1 0:17
        ",
    );
    expect(
        &skip_on(5),
        "\
        state: 0:3 1:13 2:2
        states: 5900/5900:5 0/0:13
        control: 0/0:5 1/1:13
        time: 50:16 49:1 48:1
        heard: -:5 round:1 -:7 fight:1 -:4
        shown: -:6 Round(1):2 -:4 Fight:3 -:3
        dark: whole:1 part:4 no:13
        bars: -:5 no:1 -:12
        helpers: 1:5 0:13
        ",
    );
    expect(
        &skip_on(10),
        "\
        state: 0:3 1:15
        states: 5900/5900:18
        control: 0/0:18
        time: 50:18
        heard: -:8 round:1 -:7 fight:1 -:1
        shown: -:9 Round(1):2 -:4 Fight:3
        dark: whole:1 part:17
        helpers: 1:18
        ",
    );
}

#[test]
fn a_demo_calls_neither_the_round_nor_the_fight_and_gives_control_at_once() {
    let rules = FightRules {
        demo: true,
        ..FightRules::default()
    };
    let fight = fight("", &asserts("Intro", "GameTime < 6"), &[]);
    let state = start(&fight, 12).with_rules(fight.data(), rules);
    expect(
        &play(&fight, state, 34, nothing_held, no_change),
        "\
        state: 0:3 1:4 2:11 3:7 4:9
        states: 5900/5900:7 0/0:23 175/175:4
        control: 0/0:7 1/1:18 0/0:9
        buttons: read:18 stopped:16
        time: 12:7 11>1 0:16
        draws: 0:30 1:4
        result: -/-:18 DrawGame/DrawGame:16
        heard: -:19 TO:1 -:14
        shown: -:20 TimeOver:3 -:3 Draw:3 -:5
        dark: whole:1 part:29 no:4
        ",
    );
}

#[test]
fn the_fights_call_comes_after_control_when_it_is_written_later() {
    let fight = fight(
        "",
        "",
        &[
            ("ctrl.time", "0"),
            ("callfight.time", "0"),
            ("round.time", "0"),
            ("fight.time", "4"),
            ("fight.sndtime", "6"),
        ],
    );
    expect(
        &play(&fight, start(&fight, 50), 18, nothing_held, no_change),
        "\
        state: 0:3 1:1 2:14
        states: 5900/5900:4 0/0:14
        control: 0/0:4 1/1:14
        time: 50:4 49>36
        heard: -:4 round:1 -:5 fight:1 -:7
        shown: -:8 Fight:3 -:7
        dark: whole:1 part:17
        ",
    );
}

#[test]
fn without_a_limit_the_timer_stays_and_a_knockout_still_decides() {
    let fight = fight("", &gives_up_on(&[20]), &[("slow.time", "8")]);
    expect(
        &play(&fight, start(&fight, -1), 80, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:6 3:20 4:39
        states: 5900/5900:15 0/0:5 0/5030:1 0/5150:25 180/5150:34
        control: 0/0:15 1/1:5 1/0:21 0/0:39
        buttons: read:40 stopped:7 read:33
        time: -1:80
        life: 1000/1000:20 1000/0:60
        wins: 0/0:33 1/0:47
        icons: -/-:46 Suicide*/-:34
        result: -/-:21 Win+WinKO+WinPerfect/Lose+LoseKO:59
        heard: -:4 round:1 -:7 fight:1 -:9 KO:1 -:57
        shown: -:5 Round(1):2 -:4 Fight:3 -:9 KnockOut:3 -:16 Win(0):3 -:35
        dark: whole:1 part:29 no:23 part:27
        ",
    );
}

#[test]
fn a_round_of_no_time_is_over_as_control_is_given_though_the_timer_is_frozen() {
    let over_at_once = |first: &str| {
        let fight = fight(first, "", &[]);
        play(&fight, start(&fight, 0), 80, nothing_held, no_change)
    };
    let found = over_at_once("");
    assert_eq!(over_at_once(&asserts("TimerFreeze", "1")), found);
    expect(
        &found,
        "\
        round: 1:62 2:18
        state: 0:3 1:12 3:7 4:40 0:4 1:12 3:2
        states: 5900/5900:15 0/0:12 175/175:35 5900/5900:16 0/0:2
        control: 0/0:15 1/1:7 0/0:56 1/1:2
        buttons: read:15 stopped:47 read:16 stopped:2
        time: 0:80
        draws: 0:27 1:53
        result: -/-:15 DrawGame/DrawGame:47 -/-:16 DrawGame/DrawGame:2
        heard: -:4 round:1 -:7 fight:1 -:3 TO:1 -:50 round:1 -:7 fight:1 -:3 TO:1
        shown: -:5 Round(1):2 -:4 Fight:3 -:3 TimeOver:3 -:3 Draw:3 -:42 Round(2):2 -:4 Fight:3 -:3
        dark: whole:1 part:29 no:4 part:28 whole:2 part:16
        ",
    );
}

#[test]
fn the_last_tick_of_the_timer_decides_the_round_on_that_tick() {
    let fight = fight("", &hurt_on(4, 900), &[]);
    expect(
        &play(&fight, start(&fight, 1), 80, nothing_held, no_change),
        "\
        round: 1:62 2:18
        state: 0:3 1:12 3:7 4:40 0:4 1:12 3:2
        states: 5900/5900:15 0/0:12 180/170:35 5900/5900:16 0/0:2
        control: 0/0:15 1/1:7 0/0:56 1/1:2
        buttons: read:15 stopped:47 read:16 stopped:2
        time: 1:15 0:47 1:16 0:2
        life: 1000/1000:4 1000/900:58 1000/1000:18
        wins: 0/0:18 1/0:62
        icons: -/-:27 Time*/-:53
        result: -/-:15 Win+WinTime+WinPerfect/Lose+LoseTime:47 -/-:16 DrawGame/DrawGame:2
        heard: -:4 round:1 -:7 fight:1 -:3 TO:1 -:50 round:1 -:7 fight:1 -:3 TO:1
        shown: -:5 Round(1):2 -:4 Fight:3 -:3 TimeOver:3 -:3 Win(0):3 -:42 Round(2):2 -:4 Fight:3 -:3
        dark: whole:1 part:29 no:4 part:28 whole:2 part:16
        ",
    );
}

#[test]
fn a_knockout_on_the_tick_the_time_runs_out_goes_before_the_time() {
    // Control comes on tick 15 with 5 ticks left: the timer runs out on tick 19. The second
    // player's life goes on tick 18.
    let fight = fight("", &gives_up_on(&[18]), &[("slow.time", "8")]);
    expect(
        &play(&fight, start(&fight, 5), 60, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:7 4:34
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:29
        control: 0/0:15 1/1:3 1/0:8 0/0:34
        buttons: read:19 stopped:41
        time: 5:15 4>1 0:41
        life: 1000/1000:18 1000/0:42
        wins: 0/0:22 1/0:38
        icons: -/-:31 Suicide*/-:29
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:41
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:39
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:30
        dark: whole:1 part:29 no:8 part:22
        ",
    );
}

#[test]
fn both_knocked_out_as_the_time_runs_out_is_a_double_knockout() {
    let fight = fight(&gives_up_on(&[18]), &gives_up_on(&[18]), &[]);
    expect(
        &play(&fight, start(&fight, 5), 60, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:7 4:34
        states: 5900/5900:15 0/0:3 5030/5030:1 5150/5150:41
        control: 0/0:15 1/1:3 0/0:42
        buttons: read:19 stopped:41
        time: 5:15 4>1 0:41
        life: 1000/1000:18 0/0:42
        draws: 0:31 1:29
        result: -/-:19 DrawGame/DrawGame:41
        heard: -:4 round:1 -:7 fight:1 -:7 DKO:1 -:39
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 DoubleKnockOut:3 -:36
        dark: whole:1 part:29 no:8 part:22
        ",
    );
}

/// The round counts on tick 22. The second goes on the last tick before it, with the knockout called
/// already: the call that shows becomes the double knockout's, without its sound.
#[test]
fn a_second_knockout_makes_it_a_double_one_until_the_round_is_counted() {
    let on = |second: u32| {
        let fight = fight(&gives_up_on(&[second]), &gives_up_on(&[18]), &[]);
        play(&fight, start(&fight, 50), 36, nothing_held, no_change)
    };
    expect(
        &on(19),
        "\
        state: 0:3 1:12 2:4 3:7 4:10
        states: 5900/5900:15 0/0:3 0/5030:1 5030/5150:1 5150/5150:16
        control: 0/0:15 1/1:3 1/0:1 0/0:17
        buttons: read:25 stopped:7 read:4
        time: 50:15 49>46 45:17
        life: 1000/1000:18 1000/0:1 0/0:17
        draws: 0:31 1:5
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:1 DrawGame/DrawGame:16
        heard: -:4 round:1 -:7 fight:1 -:7 DKO:1 -:15
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 DoubleKnockOut:3 -:12
        dark: whole:1 part:29 no:6
        ",
    );
    expect(
        &on(21),
        "\
        state: 0:3 1:12 2:4 3:7 4:10
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:2 5030/5150:1 5150/5150:14
        control: 0/0:15 1/1:3 1/0:3 0/0:15
        buttons: read:25 stopped:7 read:4
        time: 50:15 49>46 45:17
        life: 1000/1000:18 1000/0:3 0/0:15
        draws: 0:31 1:5
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:3 DrawGame/DrawGame:14
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:15
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:1 DoubleKnockOut:2 -:12
        dark: whole:1 part:29 no:6
        ",
    );
}

/// What gives up in a pause that stops everyone else, of `kind`, from tick 18.
fn gives_up_in(kind: &str, time: u32) -> String {
    format!(
        "[State -2, stops]\ntype = {kind}\ntrigger1 = GameTime = 18\ntime = {time}\nmovetime = {time}\n{}",
        gives_up_on(&[20]),
    )
}

#[test]
fn a_knockout_in_a_pause_decides_the_round_while_the_timer_stands() {
    for kind in ["Pause", "SuperPause"] {
        let fight = fight("", &gives_up_in(kind, 12), &[("slow.time", "20")]);
        let found = play(&fight, start(&fight, 50), 80, nothing_held, no_change);
        expect(
            &found,
            "\
        state: 0:3 1:12 2:6 3:28 4:31
        states: 5900/5900:15 0/0:5 0/5030:1 0/5150:40 180/5150:19
        control: 0/0:15 1/1:5 1/0:29 0/0:31
        buttons: read:45 stopped:17 read:18
        time: 50:15 49>47 46:62
        life: 1000/1000:20 1000/0:60
        wins: 0/0:33 1/0:47
        icons: -/-:61 Suicide*/-:19
        result: -/-:21 Win+WinKO+WinPerfect/Lose+LoseKO:59
        heard: -:4 round:1 -:7 fight:1 -:9 KO:1 -:57
        shown: -:5 Round(1):2 -:4 Fight:3 -:9 KnockOut:3 -:24 Win(0):3 -:27
        dark: whole:1 part:29 no:40 part:10
        ",
        );
    }
}

#[test]
fn a_knockout_with_the_timer_frozen_slows_the_fight_on_into_the_win_poses() {
    let fight = fight(
        &asserts("TimerFreeze", "1"),
        &gives_up_on(&[20]),
        &[("slow.time", "30"), ("over.waittime", "4")],
    );
    expect(
        &play(&fight, start(&fight, 50), 100, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:6 3:16 4:63
        states: 5900/5900:15 0/0:5 0/5030:1 0/5150:36 180/5150:43
        control: 0/0:15 1/1:5 1/0:17 0/0:63
        buttons: read:33 stopped:28 read:39
        time: 50:100
        life: 1000/1000:20 1000/0:80
        wins: 0/0:33 1/0:67
        icons: -/-:57 Suicide*/-:43
        result: -/-:21 Win+WinKO+WinPerfect/Lose+LoseKO:79
        heard: -:4 round:1 -:7 fight:1 -:9 KO:1 -:77
        shown: -:5 Round(1):2 -:4 Fight:3 -:9 KnockOut:3 -:12 Win(0):3 -:59
        dark: whole:1 part:29 no:45 part:25
        ",
    );
}

#[test]
fn a_result_stands_open_until_over_hittime_even_in_the_win_poses() {
    // The time runs out on tick 19 with the second player hurt. The first is hurt more in the
    // win poses, which start on tick 24, and the round counts on tick 33.
    let keys = [("over.hittime", "15"), ("over.waittime", "2"), ("over.wintime", "3")];
    let fight = fight(&hurt_on(28, 100), &hurt_on(10, 900), &keys);
    expect(
        &play(&fight, start(&fight, 5), 44, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:2 4:23
        states: 5900/5900:15 0/0:9 180/170:20
        control: 0/0:15 1/1:6 0/0:23
        buttons: read:19 stopped:25
        time: 5:15 4>1 0:25
        life: 1000/1000:10 1000/900:18 100/900:16
        wins: 0/0:33 0/1:11
        icons: -/-:33 -/Time:11
        result: -/-:19 Win+WinTime+WinPerfect/Lose+LoseTime:10 Lose+LoseTime/Win+WinTime:15
        heard: -:4 round:1 -:7 fight:1 -:7 TO:1 -:23
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 TimeOver:1 TimeOver+Win(0):2 Win(0):1 -:19
        dark: whole:1 part:29 no:3 part:11
        ",
    );
}

#[test]
fn a_winner_found_in_the_win_poses_gets_the_round_and_reads_perfect_from_it() {
    // The first round is the second player's, perfect. In the second, which control comes to on
    // tick 77, the first player leads as the win poses start, and loses the lead after.
    let keys = [("over.hittime", "15"), ("over.waittime", "2"), ("over.wintime", "3")];
    let first = format!("{}{}", hurt_on(10, 900), hurt_on(90, 100));
    let fight = fight(&first, &hurt_on(72, 900), &keys);
    expect(
        &play(&fight, start(&fight, 5), 104, nothing_held, no_change),
        "\
        round: 1:61 2:43
        state: 0:3 1:12 2:4 3:2 4:40 0:4 1:12 2:4 3:2 4:21
        states: 5900/5900:15 0/0:9 170/180:37 5900/5900:16 0/0:9 180/170:18
        control: 0/0:15 1/1:6 0/0:56 1/1:6 0/0:21
        buttons: read:19 stopped:42 read:20 stopped:23
        time: 5:15 4>1 0:42 5:16 4>1 0:23
        life: 1000/1000:10 900/1000:51 1000/1000:11 1000/900:18 100/900:14
        wins: 0/0:33 0/1:62 0/2:9
        icons: -/-:33 -/Time*:62 -/Time*+Time:9
        result: -/-:19 Lose+LoseTime/Win+WinTime+WinPerfect:42 -/-:20 Win+WinTime+WinPerfect/Lose+LoseTime:10 Lose+LoseTime/Win+WinTime:4 Lose+LoseTime+MatchOver/Win+WinTime+MatchOver:9
        heard: -:4 round:1 -:7 fight:1 -:7 TO:1 -:45 round:1 -:7 fight:1 -:7 TO:1 -:21
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 TimeOver:1 TimeOver+Win(1):2 Win(1):1 -:42 Round(2):2 -:4 Fight:3 -:7 TimeOver:1 TimeOver+Win(0):2 Win(0):1 -:17
        dark: whole:1 part:29 no:3 part:28 whole:2 part:29 no:3 part:9
        ",
    );
}

/// A `ctrl.time` below 0 is for a game whose characters must never be given control. The round then
/// gives none, and starts as for 0: `RoundState` 2 and the timer come with the fight's call. A
/// character can still give itself control.
#[test]
fn a_control_time_below_0_leaves_control_to_the_characters_and_the_round_starts_at_the_call() {
    let gives_itself_control = "[State -2, control]\ntype = CtrlSet\ntrigger1 = RoundState = 2 && !Ctrl\nvalue = 1\n";
    let fight = fight("", gives_itself_control, &[("ctrl.time", "-1")]);
    expect(
        &play(&fight, start(&fight, 50), 20, nothing_held, no_change),
        "\
        state: 0:3 1:6 2:11
        states: 5900/5900:20
        control: 0/0:9 0/1:11
        time: 50:9 49>39
        heard: -:4 round:1 -:7 fight:1 -:7
        shown: -:5 Round(1):2 -:4 Fight:3 -:6
        dark: whole:1 part:19
        ",
    );
}

#[test]
fn a_demo_with_a_control_time_below_0_gives_no_control_either() {
    let fight = fight("", "", &[("ctrl.time", "-1")]);
    let rules = FightRules {
        demo: true,
        ..FightRules::default()
    };
    let mut state = start(&fight, 50).with_rules(fight.data(), rules);
    for tick in 0..20 {
        state.tick(&fight.data(), NOTHING);
        let control = [0, 1].map(|side| state.players[side].cells[cell::CONTROL]);
        assert_eq!(control, [0, 0], "tick {tick}");
    }
    assert!(state.round.time_left < 50, "the fight has started");
}

#[test]
fn control_comes_as_long_after_the_fights_call_as_its_time_says() {
    let played = |control_time: &str| {
        let fight = fight("", "", &[("ctrl.time", control_time)]);
        play(&fight, start(&fight, 50), 20, nothing_held, no_change)
    };
    expect(
        &played("0"),
        "\
        state: 0:3 1:6 2:11
        states: 5900/5900:9 0/0:11
        control: 0/0:9 1/1:11
        time: 50:9 49>39
        heard: -:4 round:1 -:7 fight:1 -:7
        shown: -:5 Round(1):2 -:4 Fight:3 -:6
        dark: whole:1 part:19
        ",
    );
    expect(
        &played("1"),
        "\
        state: 0:3 1:7 2:10
        states: 5900/5900:10 0/0:10
        control: 0/0:10 1/1:10
        time: 50:10 49>40
        heard: -:4 round:1 -:7 fight:1 -:7
        shown: -:5 Round(1):2 -:4 Fight:3 -:6
        dark: whole:1 part:19
        ",
    );
}

#[test]
fn a_round_that_ends_before_its_win_poses_counts_as_one_that_ends_on_their_first_tick() {
    // The win poses last 30 ticks at least.
    let posing_at = |win_time: &str| {
        let fight = fight(
            "",
            &gives_up_on(&[18]),
            &[("over.time", "30"), ("over.wintime", win_time)],
        );
        play(&fight, start(&fight, 50), 64, nothing_held, no_change)
    };
    expect(
        &posing_at("30"),
        "\
        round: 1:56 2:8
        state: 0:3 1:12 2:4 3:7 4:30 0:4 1:4
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:37 5900/5900:8
        control: 0/0:15 1/1:3 1/0:8 0/0:38
        buttons: read:25 stopped:31 read:8
        time: 50:15 49>46 45:37 50:8
        life: 1000/1000:18 1000/0:38 1000/1000:8
        wins: 0/0:22 1/0:42
        icons: -/-:56 Suicide*/-:8
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:37 -/-:8
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:40 round:1 -:2
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:32 Round(2):2
        dark: whole:1 part:26 no:1 part:28 whole:2 part:6
        ",
    );
    expect(
        &posing_at("31"),
        "\
        round: 1:56 2:8
        state: 0:3 1:12 2:4 3:7 4:30 0:4 1:4
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:37 5900/5900:8
        control: 0/0:15 1/1:3 1/0:8 0/0:38
        buttons: read:25 stopped:31 read:8
        time: 50:15 49>46 45:37 50:8
        life: 1000/1000:18 1000/0:38 1000/1000:8
        wins: 0/0:22 1/0:42
        icons: -/-:56 Suicide*/-:8
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:37 -/-:8
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:40 round:1 -:2
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:32 Round(2):2
        dark: whole:1 part:26 no:1 part:28 whole:2 part:6
        ",
    );
}

#[test]
fn round_not_over_asserted_before_the_fade_out_holds_it_back() {
    let fight = fight(
        &asserts("RoundNotOver", "RoundState = 4 && GameTime < 60"),
        &gives_up_on(&[18]),
        &[],
    );
    expect(
        &play(&fight, start(&fight, 50), 100, nothing_held, no_change),
        "\
        round: 1:90 2:10
        state: 0:3 1:12 2:4 3:7 4:64 0:4 1:6
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:59 5900/5900:10
        control: 0/0:15 1/1:3 1/0:8 0/0:74
        buttons: read:25 stopped:7 read:68
        time: 50:15 49>46 45:71 50:10
        life: 1000/1000:18 1000/0:72 1000/1000:10
        wins: 0/0:22 1/0:78
        icons: -/-:31 Suicide*/-:69
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:71 -/-:10
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:74 round:1 -:4
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:66 Round(2):2 -:2
        dark: whole:1 part:29 no:32 part:28 whole:2 part:8
        ",
    );
}

#[test]
fn round_not_over_asserted_in_the_fade_out_lets_it_go_on_and_another_follows() {
    let fight = fight(
        &asserts("RoundNotOver", "RoundState = 4 && GameTime >= 45 && GameTime < 80"),
        &gives_up_on(&[18]),
        &[],
    );
    expect(
        &play(&fight, start(&fight, 50), 120, nothing_held, no_change),
        "\
        round: 1:110 2:10
        state: 0:3 1:12 2:4 3:7 4:84 0:4 1:6
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:79 5900/5900:10
        control: 0/0:15 1/1:3 1/0:8 0/0:94
        buttons: read:25 stopped:7 read:88
        time: 50:15 49>46 45:91 50:10
        life: 1000/1000:18 1000/0:92 1000/1000:10
        wins: 0/0:22 1/0:98
        icons: -/-:31 Suicide*/-:89
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:91 -/-:10
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:94 round:1 -:4
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:86 Round(2):2 -:2
        dark: whole:1 part:29 no:8 part:29 whole:1 no:14 part:28 whole:2 part:8
        ",
    );
}

#[test]
fn round_not_over_asserted_for_good_holds_the_win_poses_for_good() {
    let fight = fight(&asserts("RoundNotOver", "1"), &gives_up_on(&[18]), &[]);
    expect(
        &play(&fight, start(&fight, 50), 400, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:7 4:374
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:369
        control: 0/0:15 1/1:3 1/0:8 0/0:374
        buttons: read:25 stopped:7 read:368
        time: 50:15 49>46 45:381
        life: 1000/1000:18 1000/0:382
        wins: 0/0:22 1/0:378
        icons: -/-:31 Suicide*/-:369
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:381
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:379
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:370
        dark: whole:1 part:29 no:370
        ",
    );
}

#[test]
fn a_press_in_the_win_poses_goes_to_the_fade_out_whatever_round_not_over_says() {
    let pressed_on = |pressed: u32| {
        let fight = fight(
            &asserts("RoundNotOver", "1"),
            &gives_up_on(&[18]),
            &[("over.time", "200")],
        );
        let held = |tick| if tick >= pressed { ATTACK } else { NOTHING };
        play(&fight, start(&fight, 50), 80, held, no_change)
    };
    // Held since before the win poses, it skips them on the tick they start.
    expect(
        &pressed_on(16),
        "\
        round: 1:62 2:18
        state: 0:3 1:12 2:4 3:7 4:36 0:4 1:12 2:2
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:31 5900/5900:16 0/0:2
        control: 0/0:15 1/1:3 1/0:8 0/0:52 1/1:2
        buttons: read:25 stopped:7 read:48
        time: 50:15 49>46 45:43 50:16 49:1 48:1
        life: 1000/1000:18 1000/0:44 1000/1000:18
        wins: 0/0:22 1/0:58
        icons: -/-:31 Suicide*/-:49
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:43 -/-:18
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:46 round:1 -:7 fight:1 -:4
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:38 Round(2):2 -:4 Fight:3 -:3
        dark: whole:1 part:29 no:4 part:28 whole:2 part:16
        ",
    );
    expect(
        &pressed_on(40),
        "\
        round: 1:71 2:9
        state: 0:3 1:12 2:4 3:7 4:45 0:4 1:5
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:40 5900/5900:9
        control: 0/0:15 1/1:3 1/0:8 0/0:54
        buttons: read:25 stopped:7 read:48
        time: 50:15 49>46 45:52 50:9
        life: 1000/1000:18 1000/0:53 1000/1000:9
        wins: 0/0:22 1/0:58
        icons: -/-:31 Suicide*/-:49
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:52 -/-:9
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:55 round:1 -:3
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:47 Round(2):2 -:1
        dark: whole:1 part:29 no:13 part:28 whole:2 part:7
        ",
    );
}

#[test]
fn a_press_never_makes_the_win_poses_longer() {
    let fight = fight("", &gives_up_on(&[18]), &[]);
    let held = |tick| if tick == 50 { ATTACK } else { NOTHING };
    expect(
        &play(&fight, start(&fight, 50), 76, held, no_change),
        "\
        round: 1:66 2:10
        state: 0:3 1:12 2:4 3:7 4:40 0:4 1:6
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:35 5900/5900:10
        control: 0/0:15 1/1:3 1/0:8 0/0:50
        buttons: read:25 stopped:7 read:44
        time: 50:15 49>46 45:47 50:10
        life: 1000/1000:18 1000/0:48 1000/1000:10
        wins: 0/0:22 1/0:54
        icons: -/-:31 Suicide*/-:45
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:47 -/-:10
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:50 round:1 -:4
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:42 Round(2):2 -:2
        dark: whole:1 part:29 no:8 part:28 whole:2 part:8
        ",
    );
}

#[test]
fn a_winner_held_by_a_hit_pause_poses_once_it_ends() {
    const PAUSED_FROM: u32 = 28;
    let fight = fight("", &gives_up_on(&[18]), &[]);
    let found = play(&fight, start(&fight, 50), 48, nothing_held, |tick, state| {
        if tick == PAUSED_FROM {
            state.players[0].cells[cell::HIT_PAUSE_TIME] = 10;
        }
    });
    expect(
        &found,
        "\
        state: 0:3 1:12 2:4 3:7 4:22
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:19 180/5150:10
        control: 0/0:15 1/1:3 1/0:8 0/0:22
        buttons: read:25 stopped:7 read:16
        time: 50:15 49>46 45:29
        life: 1000/1000:18 1000/0:30
        wins: 0/0:22 1/0:26
        icons: -/-:31 Suicide*/-:17
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:29
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:27
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:18
        dark: whole:1 part:29 no:8 part:10
        ",
    );
}

#[test]
fn the_rounds_end_waits_for_a_player_that_is_never_ready_only_so_long() {
    let never_in_control = "[State -2, none]\ntype = CtrlSet\ntrigger1 = 1\nvalue = 0\n";
    let fight = fight(never_in_control, &gives_up_on(&[18]), &[]);
    expect(
        &play(&fight, start(&fight, 50), 970, nothing_held, no_change),
        "\
        round: 1:959 2:11
        state: 0:3 1:12 2:4 3:900 4:40 0:4 1:7
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:905 180/5150:35 5900/5900:11
        control: 0/0:15 1/1:1 0/1:2 0/0:952
        buttons: read:25 stopped:900 read:45
        time: 50:15 49>46 45:940 50:11
        life: 1000/1000:18 1000/0:941 1000/1000:11
        wins: 0/0:22 1/0:948
        icons: -/-:924 Suicide*/-:46
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:940 -/-:11
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:943 round:1 -:5
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:896 Win(0):3 -:42 Round(2):2 -:3
        dark: whole:1 part:29 no:901 part:28 whole:2 part:9
        ",
    );
}

#[test]
fn a_draw_past_those_allowed_is_a_win_for_both_and_ends_the_match() {
    let fight = fight("", "", &[("match.wins", "1")]);
    expect(
        &play(&fight, start(&fight, 1), 150, nothing_held, no_change),
        "\
        round: 1:62 2:88
        state: 0:3 1:12 3:7 4:40 0:4 1:12 3:7 4:65
        states: 5900/5900:15 0/0:12 175/175:35 5900/5900:16 0/0:12 175/175:60
        control: 0/0:15 1/1:7 0/0:56 1/1:7 0/0:65
        buttons: read:15 stopped:47 read:16 stopped:72
        time: 1:15 0:47 1:16 0:72
        wins: 0/0:81 1/1:69
        draws: 0:27 1:123
        icons: -/-:90 Time/Time:60
        result: -/-:15 DrawGame/DrawGame:47 -/-:16 DrawGame/DrawGame:3 DrawGame+MatchOver/DrawGame+MatchOver:69
        heard: -:4 round:1 -:7 fight:1 -:3 TO:1 -:50 round:1 -:7 fight:1 -:3 TO:1 -:70
        shown: -:5 Round(1):2 -:4 Fight:3 -:3 TimeOver:3 -:3 Draw:3 -:42 Round(2):2 -:4 Fight:3 -:3 TimeOver:3 -:3 Draw:3 -:61
        dark: whole:1 part:29 no:4 part:28 whole:2 part:29 no:4 part:28 whole:25
        ",
    );
}

#[test]
fn a_scene_on_the_stage_stops_the_round_where_it_is() {
    let scene_on = |started: u32| {
        let fight = fight("", &gives_up_on(&[18]), &[]);
        play(
            &fight,
            start(&fight, 50),
            started + 12,
            |_| ATTACK,
            |tick, state| {
                if tick == started {
                    let scene = StageScene {
                        side: 0,
                        kind: StageSceneKind::WinPose,
                    };
                    state.begin_stage_scene(fight.data(), scene);
                }
            },
        )
    };
    expect(
        &scene_on(16),
        "\
        state: 0:3 1:12 2:13
        states: 5900/5900:15 0/0:1 180/0:12
        control: 0/0:15 1/1:1 0/1:12
        time: 50:15 49:13
        heard: -:4 round:1 -:7 fight:1 -:15
        shown: -:5 Round(1):2 -:4 Fight:3 -:14
        dark: whole:1 part:15 no:12
        ",
    );
    expect(
        &scene_on(35),
        "\
        state: 0:3 1:12 2:4 3:7 4:21
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:16
        control: 0/0:15 1/1:3 1/0:8 0/0:21
        buttons: read:25 stopped:7 read:15
        time: 50:15 49>46 45:28
        life: 1000/1000:18 1000/0:29
        wins: 0/0:22 1/0:25
        icons: -/-:31 Suicide*/-:16
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:28
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:26
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:17
        dark: whole:1 part:29 no:4 part:1 no:12
        ",
    );
}

/// The round's end as the stock `fight.def` times it, but for `over.time`. Fight screens have been
/// published with one of 20, below `over.wintime`: their rounds have no win poses.
/// <https://mugenguild.com/forum/topics/vf5-lifebars-71397.msg593018.html#msg593018>
fn with_stock_end_times(over_time: &'static str) -> [(&'static str, &'static str); 5] {
    [
        ("match.wins", "1"),
        ("over.hittime", "10"),
        ("over.waittime", "45"),
        ("over.wintime", "45"),
        ("over.time", over_time),
    ]
}

#[test]
fn a_round_counts_at_over_hittime_and_ends_the_match_with_or_without_win_poses() {
    let won = |over_time| {
        let fight = fight("", &gives_up_on(&[18]), &with_stock_end_times(over_time));
        play(&fight, start(&fight, 50), 300, nothing_held, no_change)
    };
    expect(
        &won("210"),
        "\
        state: 0:3 1:12 2:4 3:45 4:236
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:90 180/5150:191
        control: 0/0:15 1/1:3 1/0:46 0/0:236
        buttons: read:63 stopped:47 read:190
        time: 50:15 49>46 45:281
        life: 1000/1000:18 1000/0:282
        wins: 0/0:28 1/0:272
        icons: -/-:109 Suicide*/-:191
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:9 Win+WinKO+WinPerfect+MatchOver/Lose+LoseKO+MatchOver:272
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:279
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:41 Win(0):3 -:232
        dark: whole:1 part:29 no:216 part:28 whole:26
        ",
    );
    expect(
        &won("20"),
        "\
        state: 0:3 1:12 2:4 3:45 4:236
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:281
        control: 0/0:15 1/1:3 1/0:46 0/0:236
        buttons: read:63 stopped:237
        time: 50:15 49>46 45:281
        life: 1000/1000:18 1000/0:282
        wins: 0/0:28 1/0:272
        icons: -/-:94 Suicide*/-:206
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:9 Win+WinKO+WinPerfect+MatchOver/Lose+LoseKO+MatchOver:272
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:279
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:41 Win(0):3 -:232
        dark: whole:1 part:29 no:36 part:28 whole:206
        ",
    );
}

/// Follows Ikemen-GO: from the tick that counts the round, `over.hittime` into its end, its winner
/// can't take its own life, so it wins the match and gets to its win pose.
#[test]
fn a_winner_cant_be_knocked_out_from_the_tick_that_counts_its_round() {
    const DECIDED_ON: u32 = 19;
    let winner_running = |controllers: &str| {
        let fight = fight(
            controllers,
            &gives_up_on(&[DECIDED_ON - 1]),
            &with_stock_end_times("210"),
        );
        play(&fight, start(&fight, 50), 120, nothing_held, no_change)
    };
    let left_alone = winner_running("");
    assert!(left_alone.contains("180/5150"), "its win pose: {left_alone}");
    for ticks_into_the_end in [9, 11] {
        let gives_up = gives_up_on(&[DECIDED_ON + ticks_into_the_end]);
        assert_eq!(winner_running(&gives_up), left_alone, "on tick {ticks_into_the_end}");
    }
}

/// The ticks of the round's end, from 0, that [`answers`] reads: past where the win poses start.
const TICKS_READ: usize = 110;

/// What the first player's triggers answer in the round's end, each with the ticks it does from 0,
/// the last left out when it goes on; its pose, and whether it is alive at the end. Every tick is
/// also run from a save made over an older copy.
fn answers(fight: &Fight, mut state: FightState) -> String {
    let data = fight.data();
    let mut saved = state.clone();
    let mut seen: Vec<(&str, usize, usize)> = Vec::new();
    let mut ticks = 0;
    while ticks < TICKS_READ {
        saved.clone_from(&state);
        state.tick(&data, NOTHING);
        saved.tick(&data, NOTHING);
        assert_eq!(saved, state, "tick {}, run again from a save", state.tick);
        if state.round.result().is_none() {
            continue;
        }
        let cells = &state.players[0].cells;
        let true_ones = [
            (cells[cell::WIN] != 0, "Win"),
            (cells[cell::WIN_KO] != 0, "WinKO"),
            (cells[cell::WIN_TIME] != 0, "WinTime"),
            (cells[cell::LOSE] != 0, "Lose"),
            (cells[cell::DRAW_GAME] != 0, "DrawGame"),
            (cells[cell::MATCH_OVER] != 0, "MatchOver"),
            (state.players[0].state_number() == 180, "win pose"),
            (state.players[0].state_number() == 170, "lose pose"),
        ];
        for (_, name) in true_ones.iter().filter(|(answers, _)| *answers) {
            match seen.iter_mut().find(|(seen, _, _)| seen == name) {
                Some((_, _, last)) => {
                    assert_eq!(*last + 1, ticks, "{name} stops only once");
                    *last = ticks;
                }
                None => seen.push((name, ticks, ticks)),
            }
        }
        ticks += 1;
    }
    let mut found: Vec<String> = seen
        .iter()
        .map(|(name, first, last)| match *last + 1 {
            TICKS_READ => format!("{name} {first}-"),
            _ => format!("{name} {first}-{last}"),
        })
        .collect();
    let alive = state.players[0].cells[cell::ALIVE] != 0;
    found.push(String::from(if alive { "alive" } else { "dead" }));
    found.join(", ")
}

/// The winner of a knockout that loses its own life before the round is counted, on tick 9 of its
/// end, makes it a draw, as authors found: <https://w.atwiki.jp/mugencns/pages/108.html>. From that
/// tick on nothing happens to it.
#[test]
fn a_knockouts_winner_knocked_out_before_the_count_makes_a_draw() {
    const DECIDED_ON: u32 = 19;
    for (tick, expected) in [
        (0, "Win 0-0, WinKO 0-0, DrawGame 1-, dead"),
        (1, "Win 0-1, WinKO 0-1, DrawGame 2-, dead"),
        (5, "Win 0-5, WinKO 0-5, DrawGame 6-, dead"),
        (8, "Win 0-8, WinKO 0-8, DrawGame 9-, dead"),
        (9, "Win 0-, WinKO 0-, MatchOver 9-, win pose 90-, alive"),
    ] {
        let first = gives_up_on(&[DECIDED_ON + tick]);
        let fight = fight(&first, &gives_up_on(&[DECIDED_ON - 1]), &with_stock_end_times("210"));
        assert_eq!(answers(&fight, start(&fight, 50)), expected, "on tick {tick}");
    }
}

/// An `over.hittime` of 0 is read as 1, and the round counts on the tick that decides it, so nothing
/// after that tick changes it.
#[test]
fn with_the_least_over_hittime_no_later_knockout_makes_a_draw() {
    for over_hit_time in ["0", "1"] {
        let seen = |first: &str| {
            let keys = [("match.wins", "1"), ("over.hittime", over_hit_time)];
            let fight = fight(first, &gives_up_on(&[18]), &keys);
            play(&fight, start(&fight, 50), 60, nothing_held, no_change)
        };
        let left_alone = seen("");
        assert!(left_alone.contains("MatchOver"), "{left_alone}");
        assert_eq!(seen(&gives_up_on(&[19])), left_alone, "over.hittime = {over_hit_time}");
    }
}

/// A deadly hit on the winner of a knockout makes a draw until the round is counted, on tick 9 of
/// its end: the stock `fight.def` gives `over.hittime` "for double KO". From that tick on it knocks
/// the winner down, but takes no life, which follows Ikemen-GO. It lands on the tick after its
/// projectile is fired, by the one knocked out, standing here all the while.
#[test]
fn a_deadly_hit_after_a_knockout_makes_a_draw_until_the_count_and_then_takes_no_life() {
    const DECIDED_ON: u32 = 19;
    let hit_by_one_fired_on = |tick: u32| {
        let second = format!(
            "{}[State -2, stands]\ntype = StateTypeSet\ntrigger1 = 1\nstatetype = S\n\
             [State -2, fires]\ntype = Projectile\ntrigger1 = GameTime = {}\nprojanim = 500\npostype = p2\n\
             offset = 0, -30\nattr = S, NP\ndamage = 2000\nhitflag = MAF\nfall = 1\n",
            gives_up_on(&[DECIDED_ON - 1]),
            DECIDED_ON + tick
        );
        let fight = fight("", &second, &with_stock_end_times("210"));
        let mut state = start(&fight, 50);
        let found = answers(&fight, state.clone());
        for _ in 0..TICKS_READ {
            state.tick(&fight.data(), NOTHING);
        }
        assert_eq!(
            state.players[0].state_number(),
            5000,
            "hit, by one fired on tick {tick}"
        );
        (found, state.players[0].cells[cell::LIFE])
    };
    for tick in [2, 5, 7] {
        let last = tick + 1;
        let draw = format!("Win 0-{last}, WinKO 0-{last}, DrawGame {}-, dead", last + 1);
        assert_eq!(hit_by_one_fired_on(tick), (draw, 0), "fired on tick {tick}");
    }
    for tick in [8, 9, 12] {
        let won = String::from("Win 0-, WinKO 0-, MatchOver 9-, alive");
        assert_eq!(hit_by_one_fired_on(tick), (won, 1000), "fired on tick {tick}");
    }
}

/// One knocked out that gets life back before the round is counted has lost it all the same, as it
/// isn't alive again. Follows Ikemen-GO.
#[test]
fn life_given_back_after_a_knockout_changes_nothing() {
    const DECIDED_ON: u32 = 19;
    let given_back = format!("{}{}", gives_up_on(&[DECIDED_ON - 1]), hurt_on(DECIDED_ON + 3, 500));
    let keys = with_stock_end_times("210");
    let after_a_knockout = fight("", &given_back, &keys);
    let start_of_it = start(&after_a_knockout, 50);
    assert_eq!(
        answers(&after_a_knockout, start_of_it),
        "Win 0-, WinKO 0-, MatchOver 9-, win pose 90-, alive"
    );
    let the_other = fight(&given_back, "", &keys);
    let start_of_it = start(&the_other, 50);
    assert_eq!(answers(&the_other, start_of_it), "Lose 0-, MatchOver 9-, dead");
    // After a time over too, where by the lives alone the first would win again.
    let given_back = |end: u32| format!("{}{}", gives_up_on(&[end + 2]), hurt_on(end + 5, 1000));
    assert_eq!(
        answers_after_a_time_over(given_back, |_| String::new()),
        "Win 0-2, WinTime 0-2, Lose 3-, MatchOver 9-, dead"
    );
}

/// The first player's answers after a time over it wins with all its life to the second's 500, with
/// each player's code told the tick the time runs out on.
fn answers_after_a_time_over(first: impl Fn(u32) -> String, second: impl Fn(u32) -> String) -> String {
    const DECIDED_ON: u32 = 19;
    let second = format!("{}{}", hurt_on(10, 500), second(DECIDED_ON));
    let fight = fight(&first(DECIDED_ON), &second, &with_stock_end_times("210"));
    answers(&fight, start(&fight, 5))
}

/// Until the round is counted, on tick 9 of its end, a time over goes by the lives as they are now,
/// which follows Ikemen-GO, and a knockout goes before it, as authors found:
/// <https://w.atwiki.jp/mugencns/pages/111.html>. `MatchOver` follows `match.maxdrawgames`, as after
/// any draw.
#[test]
fn a_time_over_goes_by_the_lives_and_knockouts_of_each_tick_until_the_count() {
    let nothing = |_: u32| String::new();
    let left_alone = "Win 0-, WinTime 0-, MatchOver 9-, win pose 90-, alive";
    assert_eq!(answers_after_a_time_over(nothing, nothing), left_alone);
    for tick in [1, 5, 8] {
        let next = tick + 1;
        assert_eq!(
            answers_after_a_time_over(|end| gives_up_on(&[end + tick]), nothing),
            format!("Win 0-{tick}, WinTime 0-{tick}, Lose {next}-, MatchOver 9-, dead"),
            "the winner knocked out on tick {tick}"
        );
        assert_eq!(
            answers_after_a_time_over(|end| hurt_on(end + tick, 100), nothing),
            format!("Win 0-{tick}, WinTime 0-{tick}, Lose {next}-, MatchOver 9-, lose pose 90-, alive"),
            "the winner hurt below the loser on tick {tick}"
        );
        assert_eq!(
            answers_after_a_time_over(nothing, |end| gives_up_on(&[end + tick])),
            format!("Win 0-, WinTime 0-{tick}, WinKO {next}-, MatchOver 9-, win pose 90-, alive"),
            "the loser knocked out on tick {tick}"
        );
        assert_eq!(
            answers_after_a_time_over(|end| gives_up_on(&[end + tick]), |end| gives_up_on(&[end + tick])),
            format!("Win 0-{tick}, WinTime 0-{tick}, DrawGame {next}-, dead"),
            "both knocked out on tick {tick}"
        );
    }
    let from_the_count = [
        answers_after_a_time_over(|end| gives_up_on(&[end + 9]), nothing),
        answers_after_a_time_over(|end| hurt_on(end + 9, 100), nothing),
        answers_after_a_time_over(nothing, |end| gives_up_on(&[end + 9])),
    ];
    assert_eq!(from_the_count, [left_alone; 3]);
}

/// The round counts on tick 22. The loser of a time over falls on the tick before, with the time
/// over called already. In the second fight `NoKO` held back its knockout from before the time ran
/// out, and nothing says then how it was won: as by a normal attack.
#[test]
fn a_time_overs_loser_knocked_out_before_the_count_gives_a_win_by_knockout() {
    let seen = |second: &str| {
        let fight = fight("", second, &[]);
        play(&fight, start(&fight, 5), 36, nothing_held, no_change)
    };
    expect(
        &seen(&gives_up_on(&[21])),
        "\
        state: 0:3 1:12 2:4 3:7 4:10
        states: 5900/5900:15 0/0:6 0/5030:1 0/5150:9 180/5150:5
        control: 0/0:15 1/1:6 1/0:5 0/0:10
        buttons: read:19 stopped:17
        time: 5:15 4>1 0:17
        life: 1000/1000:21 1000/0:15
        wins: 0/0:22 1/0:14
        icons: -/-:31 Suicide*/-:5
        result: -/-:19 DrawGame/DrawGame:3 Win+WinKO+WinPerfect/Lose+LoseKO:14
        heard: -:4 round:1 -:7 fight:1 -:7 TO:1 -:15
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 TimeOver:1 KnockOut:2 -:3 Win(0):3 -:6
        dark: whole:1 part:29 no:6
        ",
    );
    let held_back = format!("{}{}", asserts("NoKO", "GameTime < 20"), gives_up_on(&[16]));
    expect(
        &seen(&held_back),
        "\
        state: 0:3 1:12 2:4 3:7 4:10
        states: 5900/5900:15 0/0:5 0/5030:1 0/5150:10 180/5150:5
        control: 0/0:15 1/1:5 1/0:6 0/0:10
        buttons: read:19 stopped:17
        time: 5:15 4>1 0:17
        life: 1000/1000:16 1000/0:20
        wins: 0/0:22 1/0:14
        icons: -/-:31 Normal*/-:5
        result: -/-:19 Win+WinTime+WinPerfect/Lose+LoseTime:2 Win+WinKO+WinPerfect/Lose+LoseKO:15
        heard: -:4 round:1 -:7 fight:1 -:7 TO:1 -:15
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:6
        dark: whole:1 part:29 no:6
        ",
    );
}

#[test]
fn draws_in_rounds_without_win_poses_count_and_end_the_match() {
    let keys = [with_stock_end_times("20").as_slice(), &[("match.maxdrawgames", "1")]].concat();
    let fight = fight("", "", &keys);
    expect(
        &play(&fight, start(&fight, 1), 200, nothing_held, no_change),
        "\
        round: 1:90 2:110
        state: 0:3 1:12 3:45 4:30 0:4 1:12 3:45 4:49
        states: 5900/5900:15 0/0:75 5900/5900:16 0/0:94
        control: 0/0:15 1/1:45 0/0:46 1/1:45 0/0:49
        buttons: read:15 stopped:75 read:16 stopped:94
        time: 1:15 0:75 1:16 0:94
        wins: 0/0:115 1/1:85
        draws: 0:90 1:110
        icons: -/-:181 Time/Time:19
        result: -/-:15 DrawGame/DrawGame:75 -/-:16 DrawGame/DrawGame:9 DrawGame+MatchOver/DrawGame+MatchOver:85
        heard: -:4 round:1 -:7 fight:1 -:3 TO:1 -:78 round:1 -:7 fight:1 -:3 TO:1 -:92
        shown: -:5 Round(1):2 -:4 Fight:3 -:3 TimeOver:3 -:41 Draw:3 -:32 Round(2):2 -:4 Fight:3 -:3 TimeOver:3 -:41 Draw:3 -:45
        dark: whole:1 part:29 no:32 part:28 whole:2 part:29 no:32 part:28 whole:19
        ",
    );
}

#[test]
fn a_round_counts_as_it_ends_when_over_hittime_is_longer_than_its_end() {
    let fight = fight("", &gives_up_on(&[18]), &[("match.wins", "1"), ("over.hittime", "200")]);
    expect(
        &play(&fight, start(&fight, 50), 70, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:7 4:44
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:39
        control: 0/0:15 1/1:3 1/0:8 0/0:44
        buttons: read:25 stopped:7 read:38
        time: 50:15 49>46 45:51
        life: 1000/1000:18 1000/0:52
        wins: 0/0:66 1/0:4
        icons: -/-:66 Suicide*/-:4
        result: -/-:19 Win+WinKO+WinPerfect/Lose+LoseKO:51
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:49
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:40
        dark: whole:1 part:29 no:8 part:28 whole:4
        ",
    );
}

#[test]
fn an_over_hittime_of_0_counts_the_round_on_the_tick_that_decides_it() {
    let fight = fight("", &gives_up_on(&[18]), &[("match.wins", "1"), ("over.hittime", "0")]);
    expect(
        &play(&fight, start(&fight, 50), 40, nothing_held, no_change),
        "\
        state: 0:3 1:12 2:4 3:7 4:14
        states: 5900/5900:15 0/0:3 0/5030:1 0/5150:12 180/5150:9
        control: 0/0:15 1/1:3 1/0:8 0/0:14
        buttons: read:25 stopped:7 read:8
        time: 50:15 49>46 45:21
        life: 1000/1000:18 1000/0:22
        wins: 0/0:19 1/0:21
        icons: -/-:31 Suicide*/-:9
        result: -/-:19 Win+WinKO+WinPerfect+MatchOver/Lose+LoseKO+MatchOver:21
        heard: -:4 round:1 -:7 fight:1 -:7 KO:1 -:19
        shown: -:5 Round(1):2 -:4 Fight:3 -:7 KnockOut:3 -:3 Win(0):3 -:10
        dark: whole:1 part:29 no:8 part:2
        ",
    );
}

/// Follows Ikemen-GO: the fade in goes on under the bars, and ends once they have closed.
#[test]
fn a_fade_in_goes_on_under_the_bars_of_a_skip_until_they_have_closed() {
    let fight = fight("", &asserts("Intro", "1"), &[("start.waittime", "12")]);
    let found = play(
        &fight,
        start(&fight, 50),
        30,
        |tick| if tick == 3 { ATTACK } else { NOTHING },
        no_change,
    );
    expect(
        &found,
        "\
        state: 0:8 1:16 2:6
        states: 5900/5900:8 0/0:22
        control: 0/0:8 1/1:22
        time: 50:24 49>44
        heard: -:13 round:1 -:7 fight:1 -:8
        shown: -:14 Round(1):2 -:4 Fight:3 -:7
        dark: whole:1 part:7 no:22
        bars: -:3 no:1 part:4 whole:1 part:4 no:1 -:16
        ",
    );
}
