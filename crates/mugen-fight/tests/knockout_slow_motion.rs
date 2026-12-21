//! The slow motion that follows a knockout, and `NoKOSlow`: asserted on a tick of the round's end,
//! it lets the next tick run at full speed, whenever in the round's end it comes, while the slow
//! motion's time still counts down. The round end's call counts every tick, slowed or not, and
//! the fight screen only those that run.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_fight::{AnnouncementKind, FightData, FightScreenDefinition, FightSoundFile, FightState, RoundPhase};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// Longer than any round here takes to be decided.
const PATIENCE: usize = 3000;
/// The round's end ticks counted before `NoKOSlow` comes, in the test where it comes late.
const TICKS_BEFORE_IT_COMES: i32 = 4;
/// Ticks watched once it is, or was, in force.
const TICKS_WATCHED: i32 = 10;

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
[BGdef]
";

const ACTIONS: &str = "[Begin Action 0]\n0,0, 0,0, -1\n";

/// A knockout slows the fight for 60 ticks, in a round's end long enough to watch it all.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
slow.time = 60
over.hittime = 1
over.waittime = 200
";

/// [`ROUND`], with a KO call to see and hear: an element of a sprite, shown long enough to be
/// seen whatever tick it is drawn first on, and a sound, at the default `KO.time` and
/// `KO.sndtime`.
const ROUND_WITH_A_CALL: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
slow.time = 60
over.hittime = 1
over.waittime = 200
KO.spr = 0,0
KO.displaytime = 60
KO.snd = 2,0
";
/// The KO call's sound.
const KNOCK_OUT_SOUND: SoundId = SoundId::new(2, 0);
/// When the KO call comes, in ticks from the one that decided the round: `KO.time` and
/// `KO.sndtime`, both 0, with the 10 ticks Ikemen-GO adds to them for a fight screen written for
/// 1.1.
const KNOCK_OUT_CALL_TIME: usize = 10;

/// A standing state, and a knockout that lies down at once.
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

/// Counts in `Var(1)` the round's end ticks it runs, and asserts `NoKOSlow` on those where
/// `when` holds of the count.
fn counts_and_asserts_when(when: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, 1]
type = VarAdd
trigger1 = RoundState = 3
v = 1
value = 1
[State -1, 2]
type = AssertSpecial
trigger1 = RoundState = 3 && {when}
flag = NoKOSlow
"
    )
}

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
    /// The first player counts the round's end ticks, asserting `NoKOSlow` when `when` holds;
    /// the second gives up at once.
    fn new(when: &str) -> Self {
        Self::with_round(when, ROUND)
    }

    /// [`new`](Self::new), with `round` as the fight screen's.
    fn with_round(when: &str, round: &str) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(round)),
            first: character(&counts_and_asserts_when(when)),
            second: character(GIVES_UP),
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

    /// A fight up to the tick after the one on which the first player's count reached `count`.
    fn counted_to(&self, count: i32) -> FightState {
        let mut state = FightState::new(self.data(), Random::new(1), 99 * 60);
        for _ in 0..PATIENCE {
            state.tick(&self.data(), NOTHING);
            if counted(&state) >= count {
                assert_eq!(state.round.phase(), RoundPhase::PreOver, "in the round's end");
                return state;
            }
        }
        panic!("never counted to {count}: {:?}", state.round);
    }

    /// What `ticks` ticks more do.
    fn watch(&self, state: &mut FightState, ticks: i32) -> Watched {
        let counted_before = counted(state);
        let time_before = state.round.slow_motion.time;
        for _ in 0..ticks {
            state.tick(&self.data(), NOTHING);
        }
        Watched {
            ran: counted(state) - counted_before,
            spent: time_before - state.round.slow_motion.time,
        }
    }
}

/// What some ticks of the round's end did.
struct Watched {
    /// How many of them ran.
    ran: i32,
    /// How much of the slow motion's time they spent.
    spent: i32,
}

/// The round's end ticks the first player has run.
fn counted(state: &FightState) -> i32 {
    state.players[0].cells[mugen_expressions::cell::FIRST_VARIABLE + 1]
}

#[test]
fn no_ko_slow_asserted_only_late_in_the_round_end_lets_the_ticks_after_it_run() {
    let fight = Fight::new(&format!("Var(1) >= {TICKS_BEFORE_IT_COMES}"));
    let mut state = fight.counted_to(1);
    assert!(state.round.slow_motion.time > 0, "the knockout started slow motion");
    let before = fight.watch(&mut state, TICKS_BEFORE_IT_COMES);
    assert!(
        before.ran < TICKS_BEFORE_IT_COMES,
        "slowed until it comes: {} ran",
        before.ran
    );

    let mut state = fight.counted_to(TICKS_BEFORE_IT_COMES);
    let in_force = fight.watch(&mut state, TICKS_WATCHED);
    assert_eq!(in_force.ran, TICKS_WATCHED, "every tick runs while it is in force");
    assert_eq!(
        in_force.spent, TICKS_WATCHED,
        "and each counts down the slow motion's time"
    );
}

#[test]
fn no_ko_slow_asserted_only_as_the_round_ends_leaves_the_rest_slowed() {
    let fight = Fight::new("Var(1) = 1");
    let mut state = fight.counted_to(1);
    assert!(
        state.round.slow_motion.time > 0,
        "asserted, it doesn't stop slow motion starting"
    );
    assert_eq!(
        fight.watch(&mut state, 1).ran,
        1,
        "the tick after it runs at full speed"
    );
    let after = fight.watch(&mut state, TICKS_WATCHED);
    assert!(
        after.ran < TICKS_WATCHED,
        "slowed again once it is no longer asserted: {} ran",
        after.ran
    );
    assert_eq!(after.spent, after.ran, "only the ticks that run spend its time");
}

/// The KO call shows and is heard `KO.time` and `KO.sndtime` after the tick that decided the
/// round, counted in every tick, while slow motion has let the players run fewer; and a life bar
/// moves only on the ticks that run. Follows Ikemen-GO, whose round outro keeps to every frame
/// whatever the slowdown, and whose fight screen steps only on the ticks that run.
#[test]
fn the_knockout_call_counts_every_tick_while_the_fight_and_its_bars_are_slowed() {
    let fight = Fight::with_round("0", ROUND_WITH_A_CALL);
    let mut state = FightState::new(fight.data(), Random::new(1), 99 * 60);
    for _ in 0..PATIENCE {
        state.tick(&fight.data(), NOTHING);
        if state.round.result().is_some() {
            break;
        }
    }
    assert_eq!(state.round.phase(), RoundPhase::PreOver, "decided");
    assert!(state.round.slow_motion.time > 0, "the knockout started slow motion");
    let ran_when_decided = counted(&state);
    let (mut shown_after, mut heard_after) = (None, None);
    let mut held_ticks = 0;
    for after in 1..=KNOCK_OUT_CALL_TIME {
        let held = state.round.slow_motion.holds_next_tick();
        let bars = state.fight_screen.life_bars;
        state.tick(&fight.data(), NOTHING);
        if held {
            held_ticks += 1;
            assert_eq!(state.fight_screen.life_bars, bars, "a held tick moves no bar");
        }
        let shown = state
            .announcements
            .iter()
            .any(|shown| shown.kind == AnnouncementKind::KnockOut);
        if shown && shown_after.is_none() {
            shown_after = Some(after);
        }
        let heard = state
            .sounds
            .iter()
            .any(|sound| sound.file == FightSoundFile::FightScreen && sound.sound == KNOCK_OUT_SOUND);
        if heard {
            assert!(heard_after.is_none(), "heard once");
            heard_after = Some(after);
        }
    }
    assert_eq!(
        shown_after,
        Some(KNOCK_OUT_CALL_TIME),
        "shown KO.time after, in every tick"
    );
    assert_eq!(
        heard_after,
        Some(KNOCK_OUT_CALL_TIME),
        "heard KO.sndtime after, in every tick"
    );
    assert!(held_ticks > 0, "slow motion held ticks back");
    let ran = (counted(&state) - ran_when_decided) as usize;
    assert!(ran < KNOCK_OUT_CALL_TIME, "the players ran {ran} of those ticks");
}
