//! The computer performs a finishing move in a window it sees.
//!
//! First fights of a small character written here against a copy of itself: its opponent is put
//! in a finishing window of their character's, as a hit's `p2stateno` puts it, and the computer
//! at the highest level sees it, presses the finishing move, enters it and ends the round. Then
//! the controls, where nobody chooses a finisher: a dizzy stun, an opponent at low life held in
//! nothing, a held throw lethal only once followed up, a window that runs out while the
//! computer can do nothing, and a window with another enemy alive beside the one held.
//!
//! Then a game with finishing windows, when `RETRO_MUGEN_WINDOW_GAME` names its folder: its
//! characters by their places in its roster, mirrors of each at three levels, and two pairs of
//! different ones. What each match came to is written where `RETRO_MUGEN_TRACE_FOLDER` says, when
//! it says.

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;
#[path = "support/window_game.rs"]
mod window_game;

use std::fmt::Write as _;

use mugen_ai::{put_in_own_state, rehearse_moves, CharacterBriefs, ComputerSeats, PlayerCounters, Policy};
use mugen_characters::CharacterData;
use mugen_expressions::cell;
use mugen_fight::{
    Controller, FightCharacters, FightData, FightState, RootPlayer, Teams, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL,
};
use mugen_geometry::Size;
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_HEIGHT, GAME_WIDTH, NOTHING};
use window_game::{play_match, MatchTick, WindowGame};

/// The window the fixture's finishing move names, and the move's own state.
const WINDOW: i32 = 7010;
const FINISHER: i32 = 3000;
/// A state the computer can do nothing in, for as many ticks as its file says.
const BUSY: i32 = 3100;
const BUSY_TICKS: u16 = 150;
/// How many ticks before the opponent is put in the window the computer's player is made busy
/// for its finisher to be chosen with a few ticks of the window left: freed five ticks before
/// the window ends, the highest level presses it on the window's last tick. One fewer and the
/// window is gone before it decides.
const PRESSED_AS_IT_RUNS_OUT: usize = 5;
/// The fixture's slots: the computer's, and its opponent's, whom nobody plays.
const MINE: usize = 0;
const THEIRS: usize = 1;
/// When the opponent is put in the window, the round settled by then.
const PUT_IN_AT: usize = 30;
/// How long a fixture fight is watched.
const FIXTURE_TICKS: usize = 600;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 6;
/// What is left of the opponent's life in the control at low life.
const LOW_LIFE: i32 = 2;

/// A button, the finishing move on it, made standing free with the opponent in the window.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Statedef -1]
[State -1, finisher]
type = ChangeState
value = 3000
triggerall = command = \"x\"
triggerall = p2stateno = 7010
trigger1 = statetype = S
trigger1 = ctrl
";

/// The finishing move, which takes whatever life is left of whoever it reaches, and a state its
/// player can do nothing in for a while.
const FINISHER_AND_BUSY: &str = "\
[Statedef 3000]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 3000, takes it all]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFD
damage = 9999, 0
pausetime = 0, 0
ground.type = High
ground.hittime = 20
ground.velocity = 0
[State 3000, end]
type = ChangeState
trigger1 = Time = 60
value = 0
ctrl = 1
[Statedef 3100]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 3100, free]
type = ChangeState
trigger1 = Time = 150
value = 0
ctrl = 1
";

/// A body, and the finishing move's reach, past where the two stand.
const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -80, 200, 0
0,0, 0,0, -1
";

/// A finishing window: held at two points of life, then a state that takes the rest.
const REAL_WINDOW: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, held]
type = LifeSet
trigger1 = Time = 0
value = 2
[State 7010, time is up]
type = ChangeState
trigger1 = Time = 150
value = 7011
[Statedef 7011]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7011, dies]
type = LifeAdd
trigger1 = Time = 20
value = -9999
";

/// A dizzy stun: control comes back after two seconds.
const DIZZY: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, wakes]
type = ChangeState
trigger1 = Time = 120
value = 0
ctrl = 1
";

/// A throw's hold of its victim, lethal only once the attacker follows up with the finishing
/// move; let go otherwise.
const HELD_THROW: &str = "\
[Statedef 7010]
type = S
movetype = H
physics = S
ctrl = 0
anim = 0
[State 7010, followed up]
type = LifeAdd
trigger1 = p2stateno = 3000
value = -9999
absolute = 1
[State 7010, let go]
type = ChangeState
trigger1 = Time = 150
value = 0
ctrl = 1
";

/// Someone who does nothing: the synthetic fight's own characters, whose stage and round alone
/// are used.
const STANDS: &str = "\
[Statedef -1]
[State -1, nothing]
type = Null
trigger1 = 0
";

/// The fixture character whose state [`WINDOW`] is written as `window`, rehearsed as a game
/// rehearses it.
fn fixture(window: &str) -> CharacterData {
    let mut character = character_with(COMMANDS, &format!("{FINISHER_AND_BUSY}{window}"), ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// What a fixture fight came to for the computer, and whether its opponent was knocked out
/// after its finishing move's state was entered.
#[derive(Debug, Default, Clone, Copy)]
struct Finishing {
    counters: PlayerCounters,
    finisher_entered: bool,
    knocked_out: bool,
}

/// What is done to the fixture fight at [`PUT_IN_AT`].
#[derive(Clone, Copy, Default)]
struct Setting {
    /// The opponent is put in the window.
    held: bool,
    /// The computer's player is put in [`BUSY`], this many ticks before.
    busy_before: Option<usize>,
    /// The opponent's life is set to this.
    life: Option<i32>,
}

/// One against one of `character` and its copy, the computer at the highest level against
/// nobody, `setting` done at [`PUT_IN_AT`].
fn one_against_one(character: &CharacterData, setting: Setting) -> Finishing {
    fight_of(character, character, setting, |_, _| {})
}

/// The computer at the highest level playing `mine` against `theirs`, played by nobody,
/// `setting` done at [`PUT_IN_AT`], shown each tick once it has run.
fn fight_of(
    mine: &CharacterData,
    theirs: &CharacterData,
    setting: Setting,
    mut each_tick: impl FnMut(&FightState, &ComputerSeats),
) -> Finishing {
    let ground = Fight::new(STANDS, STANDS);
    let data = FightData::versus(
        &ground.stage,
        &ground.fight_screen,
        [mine, theirs],
        Size::new(GAME_WIDTH, GAME_HEIGHT),
    )
    .with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut seen = Finishing::default();
    for tick in 0..FIXTURE_TICKS {
        if setting.busy_before.is_some_and(|before| tick + before == PUT_IN_AT) {
            put_in_own_state(&mut state, &data, MINE, BUSY);
        }
        if tick == PUT_IN_AT {
            if let Some(life) = setting.life {
                state.players[THEIRS].cells[cell::LIFE] = life;
            }
            if setting.held {
                put_in_own_state(&mut state, &data, THEIRS, WINDOW);
            }
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        let roots = state.players.roots();
        seen.finisher_entered |= roots[MINE].state_number() == FINISHER;
        seen.knocked_out |= seen.finisher_entered && roots[THEIRS].life() == 0;
        each_tick(&state, &computers);
    }
    seen.counters = computers.player(MINE).expect("the computer's").counters;
    seen
}

const HELD: Setting = Setting {
    held: true,
    busy_before: None,
    life: None,
};

#[test]
fn the_highest_level_sees_the_window_and_finishes_in_it() {
    let character = fixture(REAL_WINDOW);
    let windows = character.moves.finishing_windows();
    assert_eq!(windows.windows.len(), 1, "the window is measured");
    let seen = one_against_one(&character, HELD);
    let counters = seen.counters;
    assert_eq!(counters.windows_seen, 1, "{seen:?}");
    assert_eq!(counters.finishers_attempted, 1, "{seen:?}");
    assert_eq!(counters.finishers_entered, 1, "{seen:?}");
    assert_eq!(counters.finishers_fumbled, 0, "{seen:?}");
    assert_eq!(counters.windows_ran_out, 0, "{seen:?}");
    assert!(seen.finisher_entered && seen.knocked_out, "{seen:?}");
}

#[test]
fn a_dizzy_stun_is_no_window() {
    let character = fixture(DIZZY);
    assert!(character.moves.finishing_windows().is_empty());
    let counters = one_against_one(&character, HELD).counters;
    assert_eq!(
        (counters.windows_seen, counters.finishers_attempted),
        (0, 0),
        "{counters:?}"
    );
}

#[test]
fn low_life_held_in_nothing_is_no_window() {
    let character = fixture(REAL_WINDOW);
    let setting = Setting {
        life: Some(LOW_LIFE),
        ..Setting::default()
    };
    let seen = one_against_one(&character, setting);
    let counters = seen.counters;
    assert_eq!(
        (counters.windows_seen, counters.finishers_attempted),
        (0, 0),
        "{counters:?}"
    );
    assert!(!seen.finisher_entered);
}

#[test]
fn a_held_throw_lethal_once_followed_up_is_no_window() {
    let character = fixture(HELD_THROW);
    assert!(character.moves.finishing_windows().is_empty());
    let counters = one_against_one(&character, HELD).counters;
    assert_eq!(
        (counters.windows_seen, counters.finishers_attempted),
        (0, 0),
        "{counters:?}"
    );
}

#[test]
fn a_window_that_runs_out_while_nothing_can_be_done_is_let_go() {
    let character = fixture(REAL_WINDOW);
    let window = character.moves.finishing_windows().windows[0];
    assert!(BUSY_TICKS + 1 >= window.held_in_it, "free only once it is over");
    let setting = Setting {
        busy_before: Some(0),
        ..HELD
    };
    let seen = one_against_one(&character, setting);
    let counters = seen.counters;
    assert_eq!(counters.windows_seen, 1, "{seen:?}");
    assert_eq!(counters.finishers_attempted, 0, "{seen:?}");
    assert_eq!(counters.windows_ran_out, 1, "{seen:?}");
    assert!(!seen.finisher_entered, "{seen:?}");
}

#[test]
fn another_enemy_alive_beside_the_one_held_shows_no_window() {
    let character = fixture(REAL_WINDOW);
    let ground = Fight::new(STANDS, STANDS);
    let one = FightData::versus(
        &ground.stage,
        &ground.fight_screen,
        [&character, &character],
        Size::new(GAME_WIDTH, GAME_HEIGHT),
    );
    // Two against two: the computer and a partner nobody plays, against two nobody plays.
    let nobody = |side: usize| Controller::from_ai_level(side, PERSON_AI_LEVEL);
    let mut data = FightData {
        characters: FightCharacters::new([&character, &character, &character, &character]),
        teams: Teams::new(&[
            RootPlayer::alone_on(0),
            RootPlayer::partner_on(0, 2, nobody(0)),
            RootPlayer::alone_on(1),
            RootPlayer::partner_on(1, 3, nobody(1)),
        ]),
        ..one
    };
    let leader = data.teams.leader_of(0);
    for (slot, root) in data.teams.roots_mut().iter_mut().enumerate() {
        root.controller = if slot == leader {
            Controller::Computer {
                level: HIGHEST_AI_LEVEL,
            }
        } else {
            nobody(root.side)
        };
    }
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let enemies: Vec<usize> = (0..state.players.roots().len())
        .filter(|slot| state.players.roots()[*slot].side == 1)
        .collect();
    let mut finisher_entered = false;
    for tick in 0..FIXTURE_TICKS {
        if tick == PUT_IN_AT {
            put_in_own_state(&mut state, &data, enemies[0], WINDOW);
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        finisher_entered |= state.players.roots()[leader].state_number() == FINISHER;
    }
    let counters = computers.player(leader).expect("the computer's").counters;
    assert_eq!(
        (counters.windows_seen, counters.finishers_attempted),
        (0, 0),
        "{counters:?}"
    );
    assert!(!finisher_entered);
}

/// The fixture's states, with a helper the opponent's side summons as a round is fought, which
/// fights as a player does and stands in front of its maker in the state numbered as the
/// window: its own state, not its maker's window.
const SUMMONS_INTO_THE_WINDOWS_NUMBER: &str = "\
[Statedef -1]
[State -1, helper]
type = Helper
trigger1 = TeamSide = 2 && RoundState = 2 && NumHelper(77) = 0
helpertype = player
id = 77
stateno = 7010
pos = 60, 0
postype = p1
";

#[test]
fn a_helper_standing_in_for_its_maker_in_a_state_of_the_windows_number_shows_no_window() {
    let mine = fixture(REAL_WINDOW);
    let states = format!("{SUMMONS_INTO_THE_WINDOWS_NUMBER}{FINISHER_AND_BUSY}{REAL_WINDOW}");
    let mut theirs = character_with(COMMANDS, &states, ACTIONS);
    // What its rehearsal measured is the fixture's: the states are the same.
    theirs.moves = mine.moves.clone();
    let mut faced_the_helper = false;
    let seen = fight_of(&mine, &theirs, Setting::default(), |state, _| {
        let faced = state.players[MINE].opponent;
        faced_the_helper |= faced.is_some_and(|slot| {
            let helper = &state.players[slot];
            helper.helper.is_some() && helper.state_number() == WINDOW
        });
    });
    assert!(
        faced_the_helper,
        "the helper stands in, in the state numbered as the window"
    );
    let counters = seen.counters;
    assert_eq!(
        (counters.windows_seen, counters.finishers_attempted),
        (0, 0),
        "{counters:?}"
    );
    assert!(!seen.finisher_entered);
}

/// What the computer had learned of its kinds of action and of its moves, at some tick.
#[derive(Clone, PartialEq, Debug)]
struct Learned {
    values: Option<mugen_ai::ActionValues>,
    corrections: Vec<i32>,
}

impl Learned {
    fn of(state: &FightState, computers: &ComputerSeats, moves: usize) -> Self {
        let player = computers.player(MINE).expect("the computer's");
        let enemy = player.enemy_faced();
        let _ = state;
        Self {
            values: player.values_of(enemy).copied(),
            corrections: (0..moves as u16).map(|index| player.correction_of(index)).collect(),
        }
    }
}

/// Plays the fixture with `setting`, and gives what the computer had learned as it chose the
/// finisher and as what that came to was summed up, with the counters at the end.
fn learned_around_the_finisher(setting: Setting) -> (Learned, Learned, Finishing) {
    let character = fixture(REAL_WINDOW);
    let moves = character.moves.moves().len();
    let mut before: Option<Learned> = None;
    let mut after: Option<Learned> = None;
    let mut outcomes_at_the_choice = 0;
    let seen = fight_of(&character, &character, setting, |state, computers| {
        let counters = computers.player(MINE).expect("the computer's").counters;
        if before.is_none() && counters.finishers_attempted > 0 {
            before = Some(Learned::of(state, computers, moves));
            outcomes_at_the_choice = counters.outcomes;
        } else if before.is_some() && after.is_none() && counters.outcomes > outcomes_at_the_choice {
            after = Some(Learned::of(state, computers, moves));
        }
    });
    let before = before.expect("a finisher was chosen");
    let after = after.expect("what it came to was summed up");
    (before, after, seen)
}

#[test]
fn a_finisher_that_ends_the_round_teaches_nothing_of_ordinary_actions_and_moves() {
    let (before, after, seen) = learned_around_the_finisher(HELD);
    assert!(seen.knocked_out, "{seen:?}");
    assert_eq!(after, before);
}

#[test]
fn a_finisher_pressed_as_its_window_runs_out_teaches_nothing_either() {
    // Free a few ticks before the window ends: the finisher is chosen, and its state entered
    // as the window runs out.
    let setting = Setting {
        busy_before: Some(PRESSED_AS_IT_RUNS_OUT),
        ..HELD
    };
    let (before, after, seen) = learned_around_the_finisher(setting);
    assert_eq!(seen.counters.finishers_attempted, 1, "{seen:?}");
    assert_eq!(after, before);
}

/// What the matches of a pair came to, for both sides' computers, summed.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    matches: u32,
    windows_seen: u32,
    attempted: u32,
    entered: u32,
    fumbled: u32,
    ran_out: u32,
    /// Rounds that ended with the opponent knocked out after a finisher's state was entered.
    completed: u32,
    /// Ticks an opponent of either side spent in a window of its character's, as the fight
    /// shows it, and the times it was put in one.
    ticks_in_windows: u32,
    windows_entered: u32,
}

impl Tally {
    fn add(&mut self, other: &Tally) {
        self.matches += other.matches;
        self.windows_seen += other.windows_seen;
        self.attempted += other.attempted;
        self.entered += other.entered;
        self.fumbled += other.fumbled;
        self.ran_out += other.ran_out;
        self.completed += other.completed;
        self.ticks_in_windows += other.ticks_in_windows;
        self.windows_entered += other.windows_entered;
    }

    fn line(&self) -> String {
        format!(
            "matches {} | put in a window {} ({} ticks) | seen {} attempted {} entered {} fumbled {} completed {} ran out {}",
            self.matches,
            self.windows_entered,
            self.ticks_in_windows,
            self.windows_seen,
            self.attempted,
            self.entered,
            self.fumbled,
            self.completed,
            self.ran_out
        )
    }
}

/// The counters a trace follows, as numbers.
fn finishing_counts(counters: &PlayerCounters) -> [u32; 5] {
    [
        counters.windows_seen,
        counters.finishers_attempted,
        counters.finishers_entered,
        counters.finishers_fumbled,
        counters.windows_ran_out,
    ]
}

/// A match of `data` from `seed`, both sides by the computer: what it came to, written in
/// `trace` as it goes.
fn tally_match(data: &FightData, seed: i32, trace: &mut String) -> Tally {
    let mut tally = Tally {
        matches: 1,
        ..Tally::default()
    };
    let mut pending = [false; 2];
    let mut round_counted = false;
    let mut in_window = [false; 2];
    let mut last = [[0; 5]; 2];
    let ended = play_match(data, seed, |tick: &MatchTick| {
        let roots = tick.state.players.roots();
        for side in 0..2 {
            let them = &roots[1 - side];
            let theirs = &tick.data.characters.get(them.character).moves;
            let held =
                them.state_owner == them.character && theirs.finishing_windows().window(them.state_number()).is_some();
            tally.ticks_in_windows += held as u32;
            tally.windows_entered += (held && !in_window[side]) as u32;
            if held != in_window[side] {
                let what = if held { "put in" } else { "out of" };
                let life = them.life();
                let _ = writeln!(
                    trace,
                    "  tick {} side {side}: its opponent {what} a window, life {life}",
                    tick.tick
                );
            }
            in_window[side] = held;
            let Some(player) = tick.computers.player(side) else {
                continue;
            };
            let counts = finishing_counts(&player.counters);
            if counts != last[side] {
                let [seen, attempted, entered, fumbled, ran_out] = counts;
                let _ = writeln!(
                    trace,
                    "  tick {} side {side}: seen {seen} attempted {attempted} entered {entered} fumbled {fumbled} ran out {ran_out}",
                    tick.tick
                );
                pending[side] |= entered > last[side][2];
            }
            last[side] = counts;
        }
        let decided = tick.state.round.result().is_some();
        if decided && !round_counted {
            for side in 0..2 {
                if pending[side] && roots[1 - side].life() == 0 {
                    tally.completed += 1;
                    let _ = writeln!(trace, "  tick {} side {side}: the round ends, finished", tick.tick);
                }
                pending[side] = false;
            }
        }
        round_counted = decided;
    });
    for [seen, attempted, entered, fumbled, ran_out] in last {
        tally.windows_seen += seen;
        tally.attempted += attempted;
        tally.entered += entered;
        tally.fumbled += fumbled;
        tally.ran_out += ran_out;
    }
    let _ = writeln!(
        trace,
        "  over: winner {:?}, wins {:?}",
        ended.score.winner, ended.score.wins
    );
    tally
}

/// The matches of the characters at roster places `first` and `second`, at `level`, from
/// `seeds`, summed, with what each came to written in `trace`.
fn tally_pair(game: &WindowGame, first: usize, second: usize, level: i32, seeds: &[i32], trace: &mut String) -> Tally {
    let data = game.data(first, second, [level, level]);
    let mut tally = Tally::default();
    for &seed in seeds {
        let _ = writeln!(trace, "places {first} and {second}, level {level}, seed {seed}");
        tally.add(&tally_match(&data, seed, trace));
    }
    tally
}

/// Keeps `trace` as `name` where `RETRO_MUGEN_TRACE_FOLDER` says, when it says.
fn keep(name: &str, trace: &str) {
    let Some(folder) = window_game::trace_folder() else {
        return;
    };
    std::fs::create_dir_all(&folder).expect("the trace folder");
    std::fs::write(folder.join(name), trace).expect("the trace");
}

/// The places in the roster of the game the content tests use: an ordinary character, another,
/// and its two bosses, which have no finishing window of their own.
const ORDINARY: usize = 0;
const ANOTHER_ORDINARY: usize = 3;
const BOSSES: [usize; 2] = [15, 17];
/// The seeds of a pair's matches.
const SEEDS: [i32; 3] = [1, 2, 3];
const LEVELS: [i32; 3] = [1, 4, HIGHEST_AI_LEVEL];

#[test]
fn the_highest_level_finishes_in_a_mirror_of_an_ordinary_character() {
    let Some(folder) = window_game::given() else {
        eprintln!("RETRO_MUGEN_WINDOW_GAME is not set; skipping");
        return;
    };
    let game = WindowGame::read(&folder);
    let mut trace = String::new();
    let tally = tally_pair(&game, ORDINARY, ORDINARY, HIGHEST_AI_LEVEL, &SEEDS, &mut trace);
    let _ = writeln!(trace, "{}", tally.line());
    keep("mirror-of-an-ordinary-character.txt", &trace);
    eprintln!("{trace}");
    assert!(tally.completed >= 1, "{}", tally.line());
}

/// Every character's mirror at three levels, and two pairs: a long run, made by hand.
#[test]
#[ignore]
fn every_character_in_mirrors_by_level_and_different_pairs() {
    let Some(folder) = window_game::given() else {
        eprintln!("RETRO_MUGEN_WINDOW_GAME is not set; skipping");
        return;
    };
    let game = WindowGame::read(&folder);
    let mut trace = String::new();
    let mut summary = String::new();
    let mut by_level = [Tally::default(); LEVELS.len()];
    for place in 0..game.characters.len() {
        let measured = game.characters[place].moves.finishing_windows().windows.len();
        for (level_place, &level) in LEVELS.iter().enumerate() {
            let tally = tally_pair(&game, place, place, level, &SEEDS, &mut trace);
            let _ = writeln!(
                summary,
                "place {place:2} ({measured} windows) level {level}: {}",
                tally.line()
            );
            by_level[level_place].add(&tally);
            if BOSSES.contains(&place) {
                assert_eq!(measured, 0, "a boss has no window of its own");
                assert_eq!((tally.windows_seen, tally.attempted), (0, 0), "place {place}");
            }
        }
    }
    for (level, tally) in LEVELS.iter().zip(&by_level) {
        let _ = writeln!(summary, "all mirrors, level {level}: {}", tally.line());
    }
    let pairs = [(ORDINARY, ANOTHER_ORDINARY), (ORDINARY, BOSSES[0])];
    for (first, second) in pairs {
        let tally = tally_pair(&game, first, second, HIGHEST_AI_LEVEL, &SEEDS, &mut trace);
        let _ = writeln!(
            summary,
            "places {first} and {second} level {HIGHEST_AI_LEVEL}: {}",
            tally.line()
        );
    }
    keep("every-character.txt", &format!("{summary}\n{trace}"));
    eprintln!("{summary}");
    let highest = by_level[LEVELS.len() - 1];
    assert!(highest.completed >= 1, "{}", highest.line());
}
