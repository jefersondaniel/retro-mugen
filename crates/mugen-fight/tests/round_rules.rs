//! A round's rules on state code written here for each: what holds or ends a round, what a draw
//! counts for, what a new round keeps, and when a press skips the intro.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::cell;
use mugen_fight::{FightData, FightScreenDefinition, FightState, RoundPhase, RoundResult, WinIcon};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// Longer than any round here takes.
const PATIENCE: usize = 3000;

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
IntPersistIndex = 50
FloatPersistIndex = 30
[Size]
ground.back = 15
ground.front = 16
air.back = 12
air.front = 12
height = 60
[Velocity]
walk.fwd = 0
walk.back = 0
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

const STAGE: &str = "\
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
[Camera]
boundhigh = -25
[BGdef]
";

const ACTIONS: &str = "[Begin Action 0]\n0,0, 0,0, -1\n";

/// Short rounds that need nothing to happen in their intro, win poses after 2 ticks, and a
/// knockout that doesn't slow the fight.
///
/// `over.waittime` and `over.hittime` of 0 are read as 1, the least a part of the round's end
/// lasts (follows Ikemen-GO); nothing here counts on them being shorter.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
over.waittime = 0
over.hittime = 0
over.wintime = 2
over.time = 30
slow.time = 0
";

/// What every character has: a standing state, and a knockout that lies down at once.
const COMMON: &str = "\
[Statedef 0]
type = S
ctrl = 1
[State 0, 1]
type = Null
trigger1 = 0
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
";

/// Takes its own life on the first tick it is in control.
const GIVES_UP: &str = "\
[Statedef -1]
[State -1, 1]
type = LifeSet
trigger1 = RoundState = 2 && Ctrl
value = 0
";

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

fn character(states: &str) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::default(), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [states, COMMON] {
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        Size::new(GAME_WIDTH, 240),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap()
}

struct Fight {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    first: CharacterData,
    second: CharacterData,
}

impl Fight {
    /// `round` is added to the round's keys.
    fn new(first: &str, second: &str, round: &str) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&format!("{ROUND}{round}"))),
            first: character(first),
            second: character(second),
        }
    }

    /// [`new`](Self::new), with a knockout that slows the fight for `slow_time` ticks, and a
    /// round's end that waits as long before the win poses.
    fn slowed(first: &str, second: &str, slow_time: i32, round: &str) -> Self {
        let keys = ROUND
            .replace("slow.time = 0", &format!("slow.time = {slow_time}"))
            .replace("over.waittime = 0", &format!("over.waittime = {slow_time}"));
        let keys = format!("{keys}{round}");
        Self {
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&keys)),
            ..Self::new(first, second, "")
        }
    }

    fn data(&self) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.first, &self.second],
            Size::new(GAME_WIDTH, 240),
        )
    }

    fn start(&self, round_time: i32) -> FightState {
        FightState::new(self.data(), Random::new(1), round_time)
    }

    /// Ticks until `done`, returning how many it took.
    fn until(&self, state: &mut FightState, what: &str, done: impl Fn(&FightState) -> bool) -> usize {
        for count in 1..=PATIENCE {
            state.tick(&self.data(), NOTHING);
            if done(state) {
                return count;
            }
        }
        panic!("never {what}: {:?}", state.round);
    }
}

#[test]
fn a_player_that_takes_its_own_life_loses_by_suicide() {
    let fight = Fight::new(STANDS, GIVES_UP, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "decided", |state| state.round.result().is_some());
    let result = state.round.result().unwrap();
    assert_eq!(result, RoundResult::KnockOut { winner: 0 });
    fight.until(&mut state, "shown its win", |state| state.win_shown(0, 0).is_some());
    let won = state.win_shown(0, 0).unwrap();
    assert_eq!((won.icon, won.perfect), (WinIcon::Suicide, true));
}

#[test]
fn round_not_over_holds_the_win_poses_while_asserted_and_the_fade_out_follows() {
    // Asserted for the first 100 ticks of the win poses, past over.time = 30.
    let holds = "\
[Statedef -1]
[State -1, 1]
type = AssertSpecial
trigger1 = RoundState = 4 && Var(4) < 100
flag = RoundNotOver
[State -1, 2]
type = VarAdd
trigger1 = RoundState = 4
v = 4
value = 1
";
    let fight = Fight::new(holds, GIVES_UP, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "the win poses", |state| {
        state.round.phase() == RoundPhase::Over
    });
    let ticks = fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    // Then the fade out, of 30 ticks, from the tick after the assertion stops.
    assert!((100..=140).contains(&ticks), "{ticks} ticks");
}

#[test]
fn a_new_round_starts_the_background_again_unless_the_stage_says_resetbg_0() {
    let fight = Fight::new(STANDS, GIVES_UP, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    // Follows Ikemen-GO: the stage moves at the start of each tick that runs, never before the
    // first, and a new round starts it again as the fight started it. The tick that starts the
    // round leaves it placed, and the round's first tick moves it.
    assert_eq!(state.background.tick(), 0, "resetbg = 1 is the default");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.background.tick(), 1, "moved with the round's first tick");

    let mut kept = Fight::new(STANDS, GIVES_UP, "");
    kept.stage = StageDefinition::from_text(
        "a.def",
        &TextFile::parse(&format!("[StageInfo]\nresetbg = 0\n{STAGE}")),
        mugen_text::NO_LANGUAGE,
    );
    let mut state = kept.start(99);
    let ticks = kept.until(&mut state, "the next round", |state| state.score.round_number == 2);
    // Not moved as the fight was made, and moved on every tick since.
    assert_eq!(state.background.tick() as usize, ticks, "resetbg = 0 keeps it going");
}

#[test]
fn no_ko_keeps_a_player_with_no_life_standing() {
    let no_ko = "\
[Statedef -1]
[State -1, 1]
type = AssertSpecial
trigger1 = 1
flag = NoKO
[State -1, 2]
type = LifeSet
trigger1 = RoundState = 2 && Ctrl
value = 0
";
    let fight = Fight::new(STANDS, no_ko, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "fighting", |state| state.round.phase() == RoundPhase::Fight);
    for _ in 0..60 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.players[1].life(), 0);
    assert_eq!(state.players[1].cells[cell::ALIVE], 1);
    assert_eq!(state.round.phase(), RoundPhase::Fight);
}

#[test]
fn timer_freeze_stops_the_clock() {
    let freezes = "\
[Statedef -1]
[State -1, 1]
type = AssertSpecial
trigger1 = 1
flag = TimerFreeze
";
    let fight = Fight::new(STANDS, freezes, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "fighting", |state| state.round.phase() == RoundPhase::Fight);
    state.tick(&fight.data(), NOTHING);
    let time_left = state.round.time_left;
    for _ in 0..60 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.round.time_left, time_left);
}

#[test]
fn draws_count_as_wins_only_past_those_allowed_and_never_for_minus_one() {
    // No time at all: each round is a draw as soon as it is fought.
    let unlimited = Fight::new(STANDS, STANDS, "match.wins = 1\nmatch.maxdrawgames = -1\n");
    let mut state = unlimited.start(0);
    unlimited.until(&mut state, "a fourth round", |state| state.score.round_number == 4);
    assert_eq!((state.score.draws, state.score.wins), (3, [0, 0]));
    assert!(!state.score.is_over());

    // With none allowed, a draw is a win for both.
    let none_allowed = Fight::new(STANDS, STANDS, "match.wins = 1\nmatch.maxdrawgames = 0\n");
    let mut state = none_allowed.start(0);
    none_allowed.until(&mut state, "the match over", |state| state.score.is_over());
    assert_eq!((state.score.draws, state.score.wins), (0, [1, 1]));
    // Both sides have reached the wins they need at once, so the match is over and drawn, with
    // no winner. Follows Ikemen-GO.
    assert_eq!(state.score.winner, None, "a match both sides win at once is drawn");
}

#[test]
fn a_new_round_keeps_power_and_the_variables_past_the_persist_indexes() {
    let sets = "\
[Statedef -1]
[State -1, 1]
type = VarSet
trigger1 = RoundNo = 1
v = 1
value = 3
[State -1, 2]
type = VarSet
trigger1 = RoundNo = 1
v = 55
value = 7
[State -1, 3]
type = VarSet
trigger1 = RoundNo = 1
fv = 35
value = 2.5
[State -1, 4]
type = PowerSet
trigger1 = RoundNo = 1 && RoundState = 2
value = 500
";
    let fight = Fight::new(sets, GIVES_UP, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    let player = &state.players[0];
    assert_eq!(player.cells[cell::FIRST_VARIABLE + 1], 0, "below IntPersistIndex");
    assert_eq!(player.cells[cell::FIRST_VARIABLE + 55], 7);
    assert_eq!(player.float_variables[35], 2.5);
    assert_eq!(player.power(), 500);
    assert_eq!(player.cells[cell::ROUNDS_EXISTED], 1);
    assert_eq!(state.players[1].life(), state.players[1].life_maximum());
}

/// On the first tick it is in control, goes into a being-hit state of its own; takes its own life
/// on the next tick, and lies knocked out on the one after.
const HURT_GIVES_UP: &str = "\
[Statedef -1]
[State -1, 1]
type = ChangeState
trigger1 = RoundState = 2 && Ctrl
value = 300
[Statedef 300]
type = S
movetype = H
ctrl = 0
[State 300, 1]
type = LifeSet
trigger1 = Time = 1
value = 0
[State 300, 2]
type = ChangeState
trigger1 = Time >= 2
value = 5150
";

/// Once in each round, while the other side is being hit, adds as many hits as the round's
/// number and one more: `HitAdd` with no target goes on the combo of an opponent being hit.
const ADDS_HITS: &str = "\
[Statedef -1]
[State -1, 1]
type = HitAdd
trigger1 = RoundState = 2 && P2MoveType = H && Var(2) = 0
value = RoundNo + 1
[State -1, 2]
type = VarSet
trigger1 = RoundState = 2 && P2MoveType = H
v = 2
value = 1
";

/// A combo counter whose text, shown until the combo ends, writes the hits.
const SHOWN_COMBO: &str = "[Combo]\nteam1.counter.font = 1,0\nteam1.text.font = 1,0\nteam1.text.text = %i\n\
                           team1.text.displaytime = -1\n";

#[test]
fn a_new_round_starts_the_combo_counter_anew() {
    let fight = Fight::new(ADDS_HITS, HURT_GIVES_UP, SHOWN_COMBO);
    let mut state = fight.start(99);
    fight.until(&mut state, "a combo", |state| state.fight_screen.combos[0].shown);
    assert_eq!(state.fight_screen.combos[0].shown_hits, 2, "the first round's two hits");

    fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    let combo = state.fight_screen.combos[0];
    assert!(!combo.shown, "gone as the round starts: {combo:?}");
    assert_eq!(combo.hits, 0);

    fight.until(&mut state, "a combo in the second round", |state| {
        state.fight_screen.combos[0].shown
    });
    let combo = state.fight_screen.combos[0];
    assert_eq!(combo.shown_hits, 3, "only the second round's three hits");
}

/// The combo shown as a knockout slows the fight moves on, sliding or counting its time down,
/// only on the ticks the slow motion lets run: a tick it holds leaves the combo where it was.
/// Follows Ikemen-GO, whose fight screen steps with the ticks the fight runs.
#[test]
fn a_combo_moves_on_only_on_the_ticks_a_knockouts_slow_motion_lets_run() {
    // Two hits on the tick the other side is being hit, the tick it takes its own life.
    let fight = Fight::slowed(ADDS_HITS, HURT_GIVES_UP, 60, SHOWN_COMBO);
    let mut state = fight.start(99);
    fight.until(&mut state, "a combo", |state| state.fight_screen.combos[0].shown);
    fight.until(&mut state, "slow motion", |state| state.round.slow_motion.time > 0);
    let (mut held_ticks, mut run_ticks) = (0, 0);
    for _ in 0..PATIENCE {
        // Whether the tick is held is decided as it starts, before the round changes step.
        let held = state.round.slow_motion.holds_next_tick();
        let before = state.fight_screen.combos[0];
        state.tick(&fight.data(), NOTHING);
        if state.round.slow_motion.time == 0 {
            break;
        }
        let after = state.fight_screen.combos[0];
        let moved = (after.x(), after.timer) != (before.x(), before.timer);
        if held {
            assert!(!moved, "a held tick moved it: {before:?} to {after:?}");
            held_ticks += 1;
        } else if before.shown && before.timer > 0 {
            assert!(moved, "a tick that ran left it: {before:?}");
            run_ticks += 1;
        }
    }
    assert!(held_ticks > 0, "the slow motion held ticks");
    assert!(run_ticks > 0, "and let some run while the combo showed");
}

#[test]
fn a_palette_effect_counts_only_the_ticks_a_knockouts_slow_motion_doesnt_slow() {
    // A palette effect counts only the ticks nothing slows.
    let glows = "\
[Statedef -1]
[State -1, 1]
type = PalFX
trigger1 = RoundState = 2 && Var(3) = 0
time = -1
add = 10, 0, 0
[State -1, 2]
type = VarSet
trigger1 = RoundState = 2
v = 3
value = 1
";
    let fight = Fight::slowed(glows, GIVES_UP, 60, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "slow motion", |state| state.round.slow_motion.time > 0);
    let mut ran_uncounted = 0;
    for _ in 0..PATIENCE {
        let before = state.players[0].palette_effect.elapsed;
        // Whether it counts is decided as the tick starts, before the round changes step.
        let slow_motion = state.round.slow_motion;
        let counted = slow_motion.is_off_next_tick();
        let runs = !slow_motion.holds_next_tick();
        state.tick(&fight.data(), NOTHING);
        if state.round.slow_motion.time == 0 {
            break;
        }
        assert_eq!(state.players[0].palette_effect.elapsed - before, i32::from(counted));
        if runs && !counted {
            ran_uncounted += 1;
        }
    }
    assert_eq!(ran_uncounted, 0, "a tick slow motion lets run runs whole");
}

#[test]
fn an_explod_that_stays_goes_when_the_next_round_starts() {
    // An aura kept through everything is taken away by the next round.
    let aura = "\
[Statedef -1]
[State -1, aura]
type = Explod
trigger1 = RoundNo = 1 && RoundState = 2 && NumExplod(1201) = 0
anim = 0
id = 1201
removetime = -1
removeongethit = 0
";
    let fight = Fight::new(aura, GIVES_UP, "");
    let mut state = fight.start(99);
    fight.until(&mut state, "made", |state| !state.explods.is_empty());
    fight.until(&mut state, "posing", |state| state.round.phase() == RoundPhase::Over);
    assert_eq!(state.explods.len(), 1, "through the knockout and the win poses");
    fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    assert!(state.explods.is_empty());
}

/// Long enough, before the intro and in it, to press a button in each: the pre-intro's
/// `start.waittime`, and the round's call's `callfight.time`, which makes the intro as long with
/// nobody asserting `Intro`.
const LONG_WAIT: i32 = 30;
/// A tick on which the first player presses an attack button, which skips the intro when it can.
const PRESSES_A: [ButtonSet; 2] = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];

/// Asserts `Intro` throughout the intro.
const ASSERTS_INTRO: &str = "\
[Statedef -1]
[State -1, 1]
type = AssertSpecial
trigger1 = RoundState = 1
flag = Intro
";

/// [`Fight::new`] with a long pre-intro, and an intro as long.
fn with_long_intro(first: &str, second: &str) -> Fight {
    let keys = ROUND
        .replace("start.waittime = 1", &format!("start.waittime = {LONG_WAIT}"))
        .replace("callfight.time = 0", &format!("callfight.time = {LONG_WAIT}"));
    Fight {
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&keys)),
        ..Fight::new(first, second, "")
    }
}

/// Whether a press on the next tick starts skipping the intro: the bars close.
fn press_skips(fight: &Fight, state: &mut FightState) -> bool {
    state.tick(&fight.data(), PRESSES_A);
    let bars_close = state.round.bars_closed() == Some(0.0);
    assert_eq!(state.round.intro_skip_pressed(), bars_close);
    state.round.intro_skip_pressed()
}

#[test]
fn a_button_skips_the_intro_only_while_a_player_asserts_intro() {
    let fight = with_long_intro(STANDS, STANDS);

    // Before the intro starts, with nobody asserting `Intro`, presses skip nothing.
    let mut state = fight.start(99);
    assert_eq!(state.round.phase(), RoundPhase::PreIntro);
    while state.round.phase() == RoundPhase::PreIntro {
        assert!(
            !press_skips(&fight, &mut state),
            "before the intro, tick {}",
            state.tick
        );
        state.tick(&fight.data(), NOTHING);
    }

    // In the intro, with nobody asserting `Intro`, presses skip nothing, from its first tick on.
    let mut state = fight.start(99);
    fight.until(&mut state, "in the intro", |state| {
        state.round.phase() == RoundPhase::Intro
    });
    while state.round.phase() == RoundPhase::Intro {
        assert!(!press_skips(&fight, &mut state), "in the intro, tick {}", state.tick);
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.round.phase(), RoundPhase::Fight, "the intro played out");

    // While a player asserts `Intro`, a press in the intro skips it.
    let fight = with_long_intro(STANDS, ASSERTS_INTRO);
    let mut state = fight.start(99);
    fight.until(&mut state, "well into the intro", |state| {
        state.round.phase() == RoundPhase::Intro && state.tick as i32 > LONG_WAIT + LONG_WAIT / 2
    });
    assert!(press_skips(&fight, &mut state), "while `Intro` is asserted");
    fight.until(&mut state, "fighting", |state| state.round.phase() == RoundPhase::Fight);
}

/// Asserts `Intro` throughout the intro, and takes its own life once it has control, in every
/// round.
const ASSERTS_INTRO_THEN_GIVES_UP: &str = "\
[Statedef -1]
[State -1, 1]
type = AssertSpecial
trigger1 = RoundState = 1
flag = Intro
[State -1, 2]
type = LifeSet
trigger1 = RoundState = 2 && Ctrl
value = 0
";

/// How long the bars a press closes take to close in the first round and in the second, and how
/// long they take to open again in each, with `round` added to the round's keys.
fn skip_times(round: &str) -> [[usize; 2]; 2] {
    let fight = Fight::new(STANDS, ASSERTS_INTRO_THEN_GIVES_UP, round);
    let mut state = fight.start(99);
    let mut times = [[0; 2]; 2];
    for (index, close_and_open) in times.iter_mut().enumerate() {
        let number = index as i32 + 1;
        fight.until(&mut state, "in the round's intro", |state| {
            state.score.round_number == number && state.round.phase() == RoundPhase::Intro
        });
        assert!(press_skips(&fight, &mut state), "round {number}");
        close_and_open[0] = fight.until(&mut state, "the bars closed", |state| {
            state.round.bars_closed() == Some(1.0)
        });
        close_and_open[1] = fight.until(&mut state, "the bars open", |state| {
            state.round.bars_closed() == Some(0.0)
        });
        // The fight may be called on the tick the bars are open.
        if state.round.phase() != RoundPhase::Fight {
            fight.until(&mut state, "fighting", |state| state.round.phase() == RoundPhase::Fight);
        }
    }
    times
}

#[test]
fn a_skip_closes_the_bars_over_shutter_time_in_every_round_and_opens_them_as_long() {
    // Follows Ikemen-GO's default `shutter.time` when it isn't written.
    const DEFAULT_SHUTTER_TIME: usize = 15;
    assert_eq!(skip_times(""), [[DEFAULT_SHUTTER_TIME; 2]; 2]);
    assert_eq!(skip_times("shutter.time = 25\n"), [[25; 2]; 2]);
}

#[test]
fn the_rounds_call_and_control_wait_for_the_bars_of_a_skip_to_open() {
    // Follows Ikemen-GO, whose round stands still while the bars of a skip move.
    const SHUTTER_TIME: i32 = 20;
    const CALL_FIGHT_TIME: usize = 10;
    let keys = ROUND.replace("ctrl.time = 0", "ctrl.time = 10").replace(
        "callfight.time = 0",
        &format!("round.time = 0\ncallfight.time = {CALL_FIGHT_TIME}\nshutter.time = {SHUTTER_TIME}"),
    );
    let fight = Fight {
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&keys)),
        ..Fight::new(STANDS, ASSERTS_INTRO, "")
    };
    let mut state = fight.start(99);
    fight.until(&mut state, "in the intro", |state| {
        state.round.phase() == RoundPhase::Intro && state.round.call_ticks().is_none()
    });
    state.tick(&fight.data(), NOTHING);
    assert!(press_skips(&fight, &mut state), "while `Intro` is asserted");
    let mut ticks_moving = 0;
    while state.round.call_ticks().is_none_or(|ticks| ticks == 0) {
        assert_eq!(state.round.phase(), RoundPhase::Intro, "no fight while the bars move");
        assert!(state.round.bars_closed().is_some(), "the call waits for the bars alone");
        state.tick(&fight.data(), NOTHING);
        ticks_moving += 1;
    }
    assert!(ticks_moving >= 2 * SHUTTER_TIME as usize - 1, "closed and opened");
    // The call started on the tick the bars opened, and the fight is called `callfight.time`
    // ticks into it, though the second player still asserts `Intro` after the skip.
    let to_the_fight = fight.until(&mut state, "the fight called", |state| {
        state.round.phase() == RoundPhase::Fight
    });
    assert_eq!(to_the_fight, CALL_FIGHT_TIME);
}

/// With nobody asserting `Intro`, the ticks from the intro's first to the fight's call, with
/// `round.time` and `callfight.time` as given and `more` keys written.
fn ticks_to_the_fight_call(round_time: i32, call_fight_time: i32, more: &str) -> usize {
    let keys = ROUND.replace(
        "callfight.time = 0",
        &format!("round.time = {round_time}\ncallfight.time = {call_fight_time}\n{more}"),
    );
    let fight = Fight {
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&keys)),
        ..Fight::new(STANDS, STANDS, "")
    };
    let mut state = fight.start(99);
    fight.until(&mut state, "in the intro", |state| {
        state.round.phase() == RoundPhase::Intro
    });
    fight.until(&mut state, "the fight called", |state| {
        state.round.phase() == RoundPhase::Fight
    })
}

#[test]
fn the_fight_is_called_callfight_time_after_the_rounds_element_starts_showing() {
    // The intro's first tick is the players' own; the round's call starts on the next, its
    // element shows from `round.time` into it, and the fight is called `callfight.time` later.
    const PLAYERS_TICK: usize = 1;
    assert_eq!(ticks_to_the_fight_call(5, 12, ""), PLAYERS_TICK + 5 + 12);
    assert_eq!(ticks_to_the_fight_call(0, 0, ""), PLAYERS_TICK);
    assert_eq!(
        ticks_to_the_fight_call(5, 12, "intro.time = 1\n"),
        PLAYERS_TICK + 5 + 12,
        "a written intro.time changes nothing"
    );
}

/// In the first round's pre-intro, stands for a few ticks and is then held high; in the second
/// round, is held high from its first tick.
const HELD_HIGH: &str = "\
[Statedef -2]
[State -2, 1]
type = PosSet
trigger1 = RoundNo = 1 && RoundState = 0 && Time >= 5
trigger2 = RoundNo = 2
y = -100
";

#[test]
fn a_rounds_first_camera_move_lands_on_its_height_and_every_later_step_eases_even_before_the_intro() {
    // `verticalfollow`'s default, of a stage that doesn't write it.
    const VERTICAL_FOLLOW: f32 = 0.2;
    // What each step keeps of the old height target. Follows Ikemen-GO.
    const KEPT: f32 = 0.85;
    const HIGH: f32 = -100.0;
    let keys = ROUND.replace("start.waittime = 1", "start.waittime = 40");
    let fight = Fight {
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&keys)),
        ..Fight::new(HELD_HIGH, GIVES_UP, "")
    };
    let target = VERTICAL_FOLLOW * HIGH;
    let mut state = fight.start(99);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.camera.target_height(), 0.0, "on the floor as the round starts");

    fight.until(&mut state, "held high", |state| state.players[0].position.y < 0.0);
    assert_eq!(state.round.phase(), RoundPhase::PreIntro);
    let eased = target * (1.0 - KEPT.powi(3));
    assert!(
        (state.camera.target_height() - eased).abs() < 1e-3,
        "eased on each of the tick's three steps: {} against {eased}",
        state.camera.target_height()
    );
    let mut last = state.camera.target_height();
    while state.camera.target_height() != target {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(state.round.phase(), RoundPhase::PreIntro, "landed within the pre-intro");
        let now = state.camera.target_height();
        assert!(now < last && now >= target, "eases on towards it: {now} after {last}");
        last = now;
    }

    fight.until(&mut state, "the next round", |state| state.score.round_number == 2);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.round.phase(), RoundPhase::PreIntro);
    assert!((state.camera.target_height() - target).abs() < 1e-3);
    assert_eq!(
        state.camera.height,
        state.camera.target_height(),
        "the second round's first move lands on its target too"
    );
}

/// Holds its life below its most in the fight of every odd round, so it wins those rounds
/// without a perfect.
const HURT_IN_ODD_ROUNDS: &str = "\
[Statedef -1]
[State -1, 1]
type = LifeSet
trigger1 = RoundState = 2 && RoundNo % 2 = 1
value = 900
";

#[test]
fn a_match_needing_many_wins_records_each_with_its_icon_and_perfect_mark() {
    const WINS_NEEDED: i32 = 7;
    let fight = Fight::new(HURT_IN_ODD_ROUNDS, GIVES_UP, &format!("match.wins = {WINS_NEEDED}\n"));
    let mut state = fight.start(99);
    fight.until(&mut state, "the match won", |state| state.score.winner.is_some());
    assert_eq!(state.score.winner, Some(0));
    assert_eq!(state.score.wins[0], WINS_NEEDED);
    for index in 0..WINS_NEEDED as usize {
        let round_number = index + 1;
        let won = state.win_shown(0, index).expect("every win is recorded");
        assert_eq!(won.icon, WinIcon::Suicide, "round {round_number}");
        assert_eq!(won.perfect, round_number % 2 == 0, "round {round_number}");
    }
}

/// The state a player lies in once knocked out.
const LYING_DEFEATED: i32 = 5150;

/// Gives up as [`GIVES_UP`] does, goes from the state it lies in on to one of its own, and 60 ticks
/// later back to stay.
const LEAVES_5150_AND_COMES_BACK: &str = "\
[Statedef -1]
[State -1, 1]
type = LifeSet
trigger1 = RoundState = 2 && Ctrl
value = 0
[Statedef 5150]
type = L
[State 5150, 1]
type = ChangeState
trigger1 = Time = 1 && PrevStateNo != 700
value = 700
[Statedef 700]
type = L
movetype = H
[State 700, 1]
type = ChangeState
trigger1 = Time = 60
value = 5150
";

#[test]
fn the_win_poses_wait_for_one_that_left_5150_until_it_is_back_or_has_had_long_enough() {
    let leaves_for_good = LEAVES_5150_AND_COMES_BACK.replace("trigger1 = Time = 60", "trigger1 = 0");
    for (second, comes_back) in [(LEAVES_5150_AND_COMES_BACK, true), (leaves_for_good.as_str(), false)] {
        let round = ROUND.replace("over.waittime = 0", "over.waittime = 45");
        let fight = Fight {
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&round)),
            ..Fight::new(STANDS, second, "")
        };
        let mut state = fight.start(99);
        fight.until(&mut state, "in its own state", |state| {
            state.players[1].state_number() == 700
        });
        if comes_back {
            fight.until(&mut state, "back", |state| {
                state.players[1].state_number() == LYING_DEFEATED
            });
            assert_eq!(state.round.phase(), RoundPhase::PreOver, "they waited");
            state.tick(&fight.data(), NOTHING);
            assert_eq!(state.round.phase(), RoundPhase::Over, "as soon as it is back");
        } else {
            fight.until(&mut state, "in the win poses", |state| {
                state.round.phase() == RoundPhase::Over
            });
            assert_eq!(
                state.round.ending_ticks(),
                Some(901),
                "past the 900 ticks they wait at most"
            );
        }
        assert_eq!(state.score.round_number, 1);
    }
}
