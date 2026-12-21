//! A hit pause tick by tick: what its player, its helper and its opponent read of it, what its
//! animation does, and what another hit, a `Pause` and a `SuperPause` do to it.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_characters::FIRST_CURRENT_RULES_VERSION;
use mugen_expressions::cell;
use mugen_fight::{Facing, FightState, MoveTimes, PauseKind, RoundPhase};
use mugen_input::{ButtonSet, PlayerButton};

use synthetic_fight::{character_with, Fight, ACTIONS, NOTHING};

const PATIENCE: usize = 600;
/// A `mugenversion` from before 1.0, whose pauses are a tick shorter.
const OLDER_VERSION: f32 = 0.0;
/// Close enough for each one's attack to reach the other.
const FIRST_X: f64 = -20.0;
const SECOND_X: f64 = 20.0;
/// Out of everyone's reach.
const FAR_X: f64 = 90.0;
/// Out of the reach of the first player's attack and of its projectile, on the screen.
const PAST_REACH_X: f64 = 120.0;
/// Where the helpers are: the first side's is made first.
const HELPERS: [usize; 2] = [2, 3];

/// The variables the tests write: 1 starts an attack, 1 or 2 makes a `Pause` or a `SuperPause` of
/// [`PAUSE_TICKS`] and as many more as another says, and a state number sends a standing player
/// there.
const ATTACKS: usize = 0;
const PAUSES: usize = 3;
const LONGER_BY: usize = 4;
const DEFENDS: usize = 5;
/// The variables the characters write: what one reads of its own pause, or a helper of its
/// root's, and what it reads of its opponent's.
const READS: usize = 1;
const READS_OPPONENT: usize = 2;
/// What [`READS`] and [`READS_OPPONENT`] hold after a tick their player didn't run on.
const DID_NOT_RUN: i32 = -1;

const GUARDS: i32 = 130;
const REVERSES: i32 = 700;
const PAUSE_TICKS: i32 = 3;

/// An attack that reaches 60 ahead, each element a tick.
fn attack_action() -> String {
    format!(
        "\n[Begin Action 600]\nClsn2Default: 1\n Clsn2[0] = -10, -60, 10, 0\n\
         Clsn1Default: 1\n Clsn1[0] = 0, -60, 60, 0\n{}",
        "0,0, 0,0, 1\n".repeat(20)
    )
}

/// A character with a helper, which moves through every pause, who attacks with `attack` and reverses attacks with `reversal`.
fn character_states(attack: &str, reversal: &str) -> String {
    format!(
        "\
[Statedef -2]
[State -2, own]
type = VarSet
trigger1 = 1
v = {READS}
value = HitPauseTime
ignorehitpause = 1
[State -2, opponent's]
type = VarSet
trigger1 = 1
v = {READS_OPPONENT}
value = EnemyNear, HitPauseTime
ignorehitpause = 1
[State -2, helper]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0
stateno = 1000
pausemovetime = -1
supermovetime = -1
[State -2, pause]
type = Pause
trigger1 = Var({PAUSES}) = 1
time = {PAUSE_TICKS} + Var({LONGER_BY})
ignorehitpause = 1
[State -2, super pause]
type = SuperPause
trigger1 = Var({PAUSES}) = 2
time = {PAUSE_TICKS} + Var({LONGER_BY})
anim = -1
unhittable = 0
ignorehitpause = 1
[State -2, glow]
type = Explod
trigger1 = RoundState = 2 && NumExplod({GLOW}) = 0
id = {GLOW}
anim = 0
postype = p1
removetime = -1
ignorehitpause = 0
pausemovetime = -1
supermovetime = -1
[State -2, once]
type = VarSet
trigger1 = 1
v = {PAUSES}
value = 0
ignorehitpause = 1
[State -2, commanded]
type = VarSet
trigger1 = Command = \"x\"
v = {COMMANDED}
value = 1
[State -2, attack]
type = ChangeState
trigger1 = Var({ATTACKS}) = 1 && StateNo = 0
value = 600
[State -2, defend]
type = ChangeState
trigger1 = Var({DEFENDS}) > 0 && StateNo = 0
value = Var({DEFENDS})
[Statedef 180]
type = S
ctrl = 0
[State 180, 1]
type = Null
trigger1 = 0
[Statedef 5030]
type = S
movetype = H
ctrl = 0
[State 5030, lies]
type = ChangeState
trigger1 = 1
value = 5150
[Statedef 5150]
type = S
movetype = H
ctrl = 0
[State 5150, 1]
type = Null
trigger1 = 0
[Statedef 130]
type = S
movetype = I
ctrl = 0
[State 130, 1]
type = Null
trigger1 = 0
[Statedef 150]
type = S
movetype = H
ctrl = 0
[State 150, 1]
type = Null
trigger1 = 0
[Statedef 600]
type = S
movetype = A
physics = N
anim = 600
ctrl = 0
[State 600, attack]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 50
priority = 4, Hit
hitflag = MAF
guardflag = MA
ground.hittime = 20
sparkno = -1
{attack}
[Statedef 700]
type = S
movetype = A
physics = N
anim = 600
ctrl = 0
[State 700, reversal]
type = ReversalDef
trigger1 = Time = 0
reversal.attr = SCA, NA
sparkno = -1
{reversal}
[Statedef 1000]
type = S
anim = 0
ctrl = 0
[State 1000, its root's]
type = VarSet
trigger1 = 1
v = {READS}
value = Root, HitPauseTime
[State 1000, attack]
type = ChangeState
trigger1 = Var({ATTACKS}) = 1
value = 600
[State 1000, defend]
type = ChangeState
trigger1 = Var({DEFENDS}) > 0
value = Var({DEFENDS})
"
    )
}

/// The command list of every character here, and the variable that holds 1 once the command was
/// true on a tick out of its player's hit pause.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
";
const COMMANDED: usize = 6;

/// The `id` of an explod each player has, which moves through every pause of the fight.
const GLOW: i32 = 5;

/// What a tick leaves of the pause of one player.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Seen {
    /// `HitPauseTime` as its own states, its helper's and its opponent's read it on the tick.
    reads: i32,
    helper_reads: i32,
    opponent_reads: i32,
    /// The element of its animation it shows on the tick, from 0.
    element: usize,
    /// `HitPauseTime` once the tick is over.
    left: i32,
}

impl std::fmt::Debug for Seen {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            reads,
            helper_reads,
            opponent_reads,
            element,
            left,
        } = self;
        write!(
            formatter,
            "seen({reads}, {helper_reads}, {opponent_reads}, {element}, {left})"
        )
    }
}

const fn seen(reads: i32, helper_reads: i32, opponent_reads: i32, element: usize, left: i32) -> Seen {
    Seen {
        reads,
        helper_reads,
        opponent_reads,
        element,
        left,
    }
}

fn variable(state: &mut FightState, slot: usize, variable: usize) -> &mut i32 {
    &mut state.players[slot].cells[cell::FIRST_VARIABLE + variable]
}

/// Two players of `version` side by side, and what each attacks and reverses with.
struct Scene {
    fight: Fight,
    start: FightState,
}

impl Scene {
    fn new(attacks: [&str; 2], reversal: &str, version: f32) -> Self {
        let mut fight = Fight::new("", "");
        let actions = format!("{ACTIONS}{}", attack_action());
        fight.first = character_with(COMMANDS, &character_states(attacks[0], reversal), &actions);
        fight.second = character_with(COMMANDS, &character_states(attacks[1], reversal), &actions);
        fight.first.version = version;
        fight.second.version = version;
        let mut start = fight.start();
        fight.until(&mut start, PATIENCE, "fighting", |state| {
            state.round.phase() == RoundPhase::Fight && HELPERS.iter().all(|slot| state.players[*slot].in_use)
        });
        start.players[0].position.x = FIRST_X;
        start.players[1].position.x = SECOND_X;
        for slot in HELPERS {
            start.players[slot].position.x = FAR_X;
        }
        Self { fight, start }
    }

    /// What each of `ticks` ticks leaves of the pause of the player in `whose`, `change` changing
    /// the fight before each, which it gets the number of. The ticks run again from a save taken
    /// before each, into a fresh copy and into one that went on, and must come out the same.
    fn each_tick(&self, whose: usize, ticks: usize, change: impl Fn(usize, &mut FightState)) -> Vec<Seen> {
        let run = |state: &mut FightState, tick: usize| {
            for slot in 0..state.players.reach() {
                *variable(state, slot, READS) = DID_NOT_RUN;
                *variable(state, slot, READS_OPPONENT) = DID_NOT_RUN;
            }
            change(tick, state);
            state.tick(&self.fight.data(), NOTHING);
        };
        let mut state = self.start.clone();
        let mut saves = Vec::new();
        let seen = (0..ticks)
            .map(|tick| {
                saves.push(state.clone());
                run(&mut state, tick);
                Seen {
                    reads: *variable(&mut state, whose, READS),
                    helper_reads: *variable(&mut state, HELPERS[whose], READS),
                    opponent_reads: *variable(&mut state, 1 - whose, READS_OPPONENT),
                    element: state.players[whose].animation.element(),
                    left: state.players[whose].cells[cell::HIT_PAUSE_TIME],
                }
            })
            .collect();
        let mut used = state.clone();
        for (first, save) in saves.iter().enumerate() {
            used.clone_from(save);
            for tick in first..ticks {
                run(&mut used, tick);
            }
            assert_eq!(used, state, "from before tick {first}");
            assert_eq!(used.digest(), state.digest());
        }
        seen
    }
}

/// The player in `slot` starts its attack on tick 0, which lands on it.
fn attacks_at_once(slot: usize) -> impl Fn(usize, &mut FightState) {
    move |tick, state| *variable(state, slot, ATTACKS) = i32::from(tick == 0)
}

/// The attack's parameters that pause for `ticks`, whether it is guarded or not.
fn pausing_for(ticks: i32) -> String {
    format!("pausetime = {ticks}, 0\nguard.pausetime = {ticks}, 0")
}

/// A hit's pause starts on the tick after it, whose states read it whole, and lasts its
/// `pausetime`, one tick less for a character older than 1.0; its animation stands still for as
/// long, at the element it hit with. A guarded attack's is the same.
#[test]
fn a_hit_pause_lasts_its_ticks_from_the_one_after_the_hit() {
    let of_none = vec![seen(0, 0, 0, 0, 0), seen(0, 0, 0, 1, 0), seen(0, 0, 0, 2, 0)];
    let of_1 = vec![
        seen(0, 0, 0, 0, 1),
        seen(1, 1, 1, 0, 0),
        seen(0, 0, 0, 1, 0),
        seen(0, 0, 0, 2, 0),
    ];
    let of_3 = vec![
        seen(0, 0, 0, 0, 3),
        seen(3, 3, 3, 0, 2),
        seen(2, 2, 2, 0, 1),
        seen(1, 1, 1, 0, 0),
        seen(0, 0, 0, 1, 0),
    ];
    for (version, ticks, expected) in [
        (FIRST_CURRENT_RULES_VERSION, 0, &of_none),
        (FIRST_CURRENT_RULES_VERSION, 1, &of_1),
        (FIRST_CURRENT_RULES_VERSION, 3, &of_3),
        (OLDER_VERSION, 0, &of_none),
        (OLDER_VERSION, 1, &of_none),
        (OLDER_VERSION, 2, &of_1),
        (OLDER_VERSION, 4, &of_3),
    ] {
        let pausing = pausing_for(ticks);
        let scene = Scene::new([&pausing, &pausing], "", version);
        for guards in [false, true] {
            let found = scene.each_tick(0, expected.len(), |tick, state| {
                *variable(state, 1, DEFENDS) = if guards { GUARDS } else { 0 };
                attacks_at_once(0)(tick, state);
            });
            assert_eq!(
                found, *expected,
                "pausetime {ticks}, version {version}, guarded: {guards}"
            );
        }
    }
}

/// A reversal pauses both, each for its own time: the one that reverses for the first `pausetime`
/// and the one reversed for the second.
#[test]
fn a_reversal_pauses_both_for_their_own_time() {
    let scene = Scene::new(["", ""], "pausetime = 2, 3", FIRST_CURRENT_RULES_VERSION);
    let reverses = |tick: usize, state: &mut FightState| {
        *variable(state, 1, DEFENDS) = REVERSES;
        attacks_at_once(0)(tick, state);
    };
    assert_eq!(
        scene.each_tick(0, 5, reverses),
        [
            seen(0, 0, 0, 0, 3),
            seen(3, 3, 3, 0, 2),
            seen(2, 2, 2, 0, 1),
            seen(1, 1, 1, 0, 0),
            seen(0, 0, 0, 1, 0),
        ],
        "the one reversed"
    );
    assert_eq!(
        scene.each_tick(1, 4, reverses),
        [
            seen(0, 0, 0, 0, 2),
            seen(2, 2, 2, 0, 1),
            seen(1, 1, 1, 0, 0),
            seen(0, 0, 0, 1, 0),
        ],
        "the one that reverses"
    );
}

/// Two that hit each other have no pause, as each was hit, and neither has one whose attack is of
/// no type.
#[test]
fn a_trade_and_a_hit_of_no_type_pause_no_one() {
    let expected = [seen(0, 0, 0, 0, 0), seen(0, 0, 0, 1, 0), seen(0, 0, 0, 2, 0)];
    let pausing = pausing_for(3);
    let scene = Scene::new([&pausing, &pausing], "", FIRST_CURRENT_RULES_VERSION);
    for whose in [0, 1] {
        let found = scene.each_tick(whose, expected.len(), |tick, state| {
            attacks_at_once(0)(tick, state);
            attacks_at_once(1)(tick, state);
        });
        assert_eq!(found, expected, "the player in {whose}");
    }
    let of_no_type = format!("{pausing}\nground.type = none");
    let scene = Scene::new([&of_no_type, ""], "", FIRST_CURRENT_RULES_VERSION);
    assert_eq!(scene.each_tick(0, expected.len(), attacks_at_once(0)), expected);
}

/// An attack that reaches another target in its own pause starts that one's, whatever is left of
/// the first, a pause of no time too: here on tick 2, with a tick of the first left. Follows
/// Ikemen-GO.
#[test]
fn another_target_in_the_pause_starts_its_own() {
    let attack = "pausetime = 3, 0\nguard.pausetime = 0, 0";
    let scene = Scene::new([attack, ""], "", FIRST_CURRENT_RULES_VERSION);
    let reaches_another = |defends: i32| {
        scene.each_tick(0, 7, |tick, state| {
            attacks_at_once(0)(tick, state);
            *variable(state, HELPERS[1], DEFENDS) = defends;
            if tick == 2 {
                state.players[HELPERS[1]].position.x = SECOND_X;
            }
        })
    };
    assert_eq!(
        reaches_another(0),
        [
            seen(0, 0, 0, 0, 3),
            seen(3, 3, 3, 0, 2),
            seen(2, 2, 2, 0, 3),
            seen(3, 3, 3, 0, 2),
            seen(2, 2, 2, 0, 1),
            seen(1, 1, 1, 0, 0),
            seen(0, 0, 0, 1, 0),
        ],
        "hit"
    );
    assert_eq!(
        reaches_another(GUARDS)[..5],
        [
            seen(0, 0, 0, 0, 3),
            seen(3, 3, 3, 0, 2),
            seen(2, 2, 2, 0, 0),
            seen(0, 0, 0, 1, 0),
            seen(0, 0, 0, 2, 0),
        ],
        "guarded, for no time"
    );
}

/// The other side's helper hits the first player from behind on tick 2, in that one's own pause.
fn hit_from_behind_in_its_pause(tick: usize, state: &mut FightState) {
    attacks_at_once(0)(tick, state);
    let behind = &mut state.players[HELPERS[1]];
    behind.position.x = FIRST_X - 40.0;
    behind.facing = Facing::Right;
    *variable(state, HELPERS[1], ATTACKS) = i32::from(tick == 2);
}

/// A player hit in its own pause has none any more, and starts its get-hit state on the next tick.
/// It stands still to the end of the tick of the hit: its animation, which the state keeps, shows
/// on from the element the pause held. Follows Ikemen-GO.
#[test]
fn one_hit_in_its_own_pause_is_free_of_it() {
    let scene = Scene::new([&pausing_for(5), ""], "", FIRST_CURRENT_RULES_VERSION);
    assert_eq!(
        scene.each_tick(0, 5, hit_from_behind_in_its_pause),
        [
            seen(0, 0, 0, 0, 5),
            seen(5, 5, 5, 0, 4),
            seen(4, 4, 4, 0, 0),
            seen(0, 0, 0, 1, 0),
            seen(0, 0, 0, 2, 0),
        ]
    );
}

/// A `Pause` or a `SuperPause` the opponent makes on the tick of the hit stops the attacker on the
/// next three: its hit pause waits for the end of it, and is read of it meanwhile. Follows
/// Ikemen-GO.
#[test]
fn a_pause_made_on_the_tick_of_the_hit_comes_before_the_hit_pause() {
    let scene = Scene::new([&pausing_for(2), ""], "", FIRST_CURRENT_RULES_VERSION);
    for kind in [1, 2] {
        let found = scene.each_tick(0, 7, |tick, state| {
            attacks_at_once(0)(tick, state);
            if tick == 0 {
                *variable(state, 1, PAUSES) = kind;
            }
        });
        let stopped = seen(DID_NOT_RUN, 2, DID_NOT_RUN, 0, 2);
        let expected = [
            seen(0, 0, 0, 0, 2),
            stopped,
            stopped,
            stopped,
            seen(2, 2, 2, 0, 1),
            seen(1, 1, 1, 0, 0),
            seen(0, 0, 0, 1, 0),
        ];
        assert_eq!(found, expected, "pause {kind}");
    }
}

/// An attack whose player a `Pause` or a `SuperPause` stops still reaches whoever comes into it,
/// here on tick 3, the second of the pause's three. The tick of the hit doesn't count for one who
/// didn't run on it, so its hit pause lasts a tick more. Follows Ikemen-GO.
#[test]
fn a_hit_by_an_attacker_a_pause_stops_pauses_it_once_it_runs() {
    let scene = Scene::new([&pausing_for(2), ""], "", FIRST_CURRENT_RULES_VERSION);
    for kind in [1, 2] {
        let found = scene.each_tick(0, 9, |tick, state| {
            attacks_at_once(0)(tick, state);
            state.players[1].position.x = if tick < 3 { FAR_X } else { SECOND_X };
            if tick == 1 {
                *variable(state, 1, PAUSES) = kind;
            }
        });
        let expected = [
            seen(0, 0, 0, 0, 0),
            seen(0, 0, 0, 1, 0),
            seen(DID_NOT_RUN, 0, DID_NOT_RUN, 1, 0),
            seen(DID_NOT_RUN, 0, DID_NOT_RUN, 1, 3),
            seen(DID_NOT_RUN, 3, DID_NOT_RUN, 1, 3),
            seen(3, 3, 3, 1, 2),
            seen(2, 2, 2, 1, 1),
            seen(1, 1, 1, 1, 0),
            seen(0, 0, 0, 2, 0),
        ];
        assert_eq!(found, expected, "pause {kind}");
    }
}

/// What a player presses while a pause of the fight stops it right after its hit is still true once
/// its hit pause is over, as what it presses in the hit pause is. Follows Ikemen-GO.
#[test]
fn a_command_pressed_in_a_pause_after_a_hit_is_kept_through_the_hit_pause() {
    const PRESSED_ON: usize = 2;
    let x = ButtonSet::EMPTY.with(PlayerButton::X);
    let scene = Scene::new([&pausing_for(2), ""], "", FIRST_CURRENT_RULES_VERSION);
    for kind in [1, 2] {
        let run = |state: &mut FightState, tick: usize| {
            attacks_at_once(0)(tick, state);
            if tick == 0 {
                *variable(state, 1, PAUSES) = kind;
            }
            let held = if tick == PRESSED_ON { x } else { ButtonSet::EMPTY };
            state.tick(&scene.fight.data(), [held, ButtonSet::EMPTY]);
        };
        let mut state = scene.start.clone();
        let mut pressed = None;
        for tick in 0..6 {
            if tick == PRESSED_ON + 1 {
                pressed = Some(state.clone());
            }
            run(&mut state, tick);
            assert_eq!(*variable(&mut state, 0, COMMANDED), 0, "pause {kind}, tick {tick}");
        }
        run(&mut state, 6);
        assert_eq!(*variable(&mut state, 0, COMMANDED), 1, "pause {kind}, out of both");
        let mut replayed = pressed.expect("a save from after the press");
        for tick in PRESSED_ON + 1..=6 {
            run(&mut replayed, tick);
        }
        assert_eq!(replayed, state);
        assert_eq!(replayed.digest(), state.digest());
    }
}

/// A winner whose attack lands on the tick before the win poses stands through its pause first.
/// Follows Ikemen-GO.
#[test]
fn a_winner_that_hits_on_the_last_tick_finishes_its_pause_before_it_poses() {
    const WINS: i32 = 180;
    const PAUSED: usize = 4;
    let scene = Scene::new([&pausing_for(PAUSED as i32), ""], "", FIRST_CURRENT_RULES_VERSION);
    let mut state = scene.start.clone();
    state.players[1].cells[cell::LIFE] = 0;
    let poses = |state: &FightState| state.players[0].state_number() == WINS;
    let mut before_the_pose = state.clone();
    for _ in 0..PATIENCE {
        before_the_pose.clone_from(&state);
        state.tick(&scene.fight.data(), NOTHING);
        if poses(&state) {
            break;
        }
    }
    assert!(poses(&state), "it poses");
    // The same again, with an attack that lands on the last tick before the pose.
    let mut state = scene.start.clone();
    state.players[1].cells[cell::LIFE] = 0;
    while state.tick + 1 < before_the_pose.tick {
        state.tick(&scene.fight.data(), NOTHING);
    }
    *variable(&mut state, 0, ATTACKS) = 1;
    state.tick(&scene.fight.data(), NOTHING);
    assert_eq!(state.tick, before_the_pose.tick);
    assert_eq!(state.players[0].cells[cell::MOVE_HIT], 1, "the attack landed");
    *variable(&mut state, 0, ATTACKS) = 0;
    let waited = scene.fight.until(&mut state, PATIENCE, "posing", poses);
    assert_eq!(waited, PAUSED + 1, "the pause, and the tick of the pose");
}

/// How the attack of [`struck_in_a_pause`] lands.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Struck {
    Hit,
    Guarded,
    ByAProjectile,
    ByAHitOfNoType,
}

/// The ticks of the pause in [`struck_in_a_pause`], which is in force from the fight's tick 1 on.
const LONG_PAUSE: i32 = 8;

/// The second player, standing still in a pause of `kind`, is struck on its tick 2 by an attack
/// that shakes it for `shake_time` while it has `move_time` left to move in the pause: whether it
/// runs on each of the ticks after, `R` for one it does, to the first past the pause.
fn struck_in_a_pause(struck: Struck, kind: PauseKind, shake_time: i32, move_time: i32) -> String {
    const STRUCK_ON: usize = 2;
    let pauses = format!("pausetime = 0, {shake_time}\nguard.pausetime = 0, {shake_time}\n");
    // Where the attack reaches whom: a projectile hangs past the reach of its player's own.
    let (attack, x) = match struck {
        Struck::Hit | Struck::Guarded => (pauses, SECOND_X),
        Struck::ByAHitOfNoType => (format!("{pauses}ground.type = none\n"), SECOND_X),
        Struck::ByAProjectile => (
            format!(
                "[State 600, projectile]\ntype = Projectile\ntrigger1 = Time = 0\nprojanim = 500\n\
                 offset = 80, -30\nattr = S, NP\npausemovetime = -1\nsupermovetime = -1\n{pauses}"
            ),
            FIRST_X + 80.0,
        ),
    };
    let scene = Scene::new([&attack, ""], "", FIRST_CURRENT_RULES_VERSION);
    let ticks = LONG_PAUSE as usize + 2;
    let run = |state: &mut FightState, tick: usize| {
        attacks_at_once(0)(tick, state);
        if tick == 0 {
            *variable(state, 1, DEFENDS) = if struck == Struck::Guarded { GUARDS } else { 0 };
            *variable(state, 1, PAUSES) = if kind == PauseKind::Pause { 1 } else { 2 };
            *variable(state, 1, LONGER_BY) = LONG_PAUSE - PAUSE_TICKS;
        }
        if tick == STRUCK_ON {
            // Set as the tick begins, with the one it runs on if it has any.
            let left = if move_time > 0 { move_time + 1 } else { move_time };
            *match kind {
                PauseKind::Pause => &mut state.players[1].move_times.in_pause,
                PauseKind::SuperPause => &mut state.players[1].move_times.in_super_pause,
            } = left;
        }
        state.players[1].position.x = if tick < STRUCK_ON { PAST_REACH_X } else { x };
        state.tick(&scene.fight.data(), NOTHING);
    };
    let mut state = scene.start.clone();
    let mut saved = scene.start.clone();
    let mut ran = String::new();
    for tick in 0..ticks {
        if tick == STRUCK_ON {
            saved = state.clone();
        }
        let before = state.players[1].time();
        run(&mut state, tick);
        if tick == STRUCK_ON {
            assert_eq!(state.pauses.kind_in_force(), Some(kind));
            let attacker = state.players[0].cells[cell::ID];
            assert_eq!(
                state.players[1].get_hit.attacker_id, attacker,
                "{struck:?}, {kind:?}: struck"
            );
            let other = match kind {
                PauseKind::Pause => PauseKind::SuperPause,
                PauseKind::SuperPause => PauseKind::Pause,
            };
            assert_eq!(
                state.players[1].move_times.in_kind(other),
                0,
                "only for the one in force"
            );
        } else if tick > STRUCK_ON {
            ran.push(if state.players[1].time() == before { '-' } else { 'R' });
        }
    }
    for mut replayed in [saved.clone(), state.clone()] {
        replayed.clone_from(&saved);
        for tick in STRUCK_ON..ticks {
            run(&mut replayed, tick);
        }
        assert_eq!(replayed, state);
        assert_eq!(replayed.digest(), state.digest());
    }
    ran
}

/// One struck during a pause of the fight moves through it for the ticks it shakes, then stands
/// still until the pause is over; one with more time to move than that keeps it. Follows
/// Ikemen-GO.
#[test]
fn one_struck_in_a_pause_moves_through_it_while_it_shakes() {
    for kind in [PauseKind::Pause, PauseKind::SuperPause] {
        for struck in [Struck::Hit, Struck::Guarded, Struck::ByAProjectile] {
            let ran = |shake_time, move_time| struck_in_a_pause(struck, kind, shake_time, move_time);
            let about = format!("{struck:?}, {kind:?}");
            assert_eq!(ran(0, 0), "------R", "{about}, no shake");
            assert_eq!(ran(1, 0), "R-----R", "{about}, a tick");
            assert_eq!(ran(5, 0), "RRRRR-R", "{about}, 5 ticks");
            assert_eq!(ran(1, 3), "RRR---R", "{about}, with longer to move");
            assert_eq!(ran(5, 3), "RRRRR-R", "{about}, with less");
            assert_eq!(ran(1, -1), "RRRRRRR", "{about}, with time without end");
        }
        assert_eq!(
            struck_in_a_pause(Struck::ByAHitOfNoType, kind, 5, 0),
            "------R",
            "{kind:?}, a hit of no type"
        );
    }
}

/// A pause that only starts on the tick of the hit stops the one struck all the same. Follows
/// Ikemen-GO.
#[test]
fn one_struck_as_a_pause_starts_stands_still_in_it() {
    let scene = Scene::new(["pausetime = 0, 5", ""], "", FIRST_CURRENT_RULES_VERSION);
    for kind in [1, 2] {
        let mut state = scene.start.clone();
        *variable(&mut state, 0, ATTACKS) = 1;
        *variable(&mut state, 1, PAUSES) = kind;
        state.tick(&scene.fight.data(), NOTHING);
        assert_eq!(state.players[1].get_hit.shake_time, 5, "hit");
        assert_eq!(state.players[1].move_times, MoveTimes::NONE);
        for tick in 1..=PAUSE_TICKS {
            state.tick(&scene.fight.data(), NOTHING);
            assert_eq!(state.players[1].time(), 0, "pause {kind}, tick {tick}");
        }
        state.tick(&scene.fight.data(), NOTHING);
        assert_eq!(state.players[1].time(), 1, "pause {kind} is over");
    }
}

/// An explod of a player holds on the ticks that player stands in its hit pause and on no other:
/// not on the tick of the hit; on the last of the pause; on the one a hit ends it on; and while a
/// pause of the fight stops its player, though it moves through that itself. Follows Ikemen-GO.
#[test]
fn an_explod_holds_while_its_player_stands_in_its_hit_pause() {
    // `R` for each tick the first player's explod moves on.
    let runs = |scene: &Scene, ticks: usize, change: &dyn Fn(usize, &mut FightState)| -> String {
        let mut state = scene.start.clone();
        let mut saves = Vec::new();
        let age = |state: &FightState| {
            let own = state
                .explods
                .iter()
                .find(|explod| explod.id == GLOW && explod.owner == Some(0));
            own.expect("the first player's explod").age
        };
        let run = |state: &mut FightState, tick: usize| {
            change(tick, state);
            state.tick(&scene.fight.data(), NOTHING);
        };
        let mut moved = String::new();
        for tick in 0..ticks {
            saves.push(state.clone());
            let before = age(&state);
            run(&mut state, tick);
            moved.push(if age(&state) == before { '-' } else { 'R' });
        }
        for (first, save) in saves.iter().enumerate() {
            let mut replayed = state.clone();
            replayed.clone_from(save);
            for tick in first..ticks {
                run(&mut replayed, tick);
            }
            assert_eq!(replayed, state, "from before tick {first}");
            assert_eq!(replayed.digest(), state.digest());
        }
        moved
    };
    for (pausetime, expected) in [(0, "RRRRR"), (1, "R-RRR"), (3, "R---R")] {
        let scene = Scene::new([&pausing_for(pausetime), ""], "", FIRST_CURRENT_RULES_VERSION);
        assert_eq!(runs(&scene, 5, &attacks_at_once(0)), expected, "pausetime {pausetime}");
    }
    let scene = Scene::new([&pausing_for(5), ""], "", FIRST_CURRENT_RULES_VERSION);
    assert_eq!(
        runs(&scene, 5, &hit_from_behind_in_its_pause),
        "R--RR",
        "hit in its pause on tick 2"
    );
    let scene = Scene::new([&pausing_for(1), ""], "", FIRST_CURRENT_RULES_VERSION);
    for kind in [1, 2] {
        let paused_on_the_hit = |tick: usize, state: &mut FightState| {
            attacks_at_once(0)(tick, state);
            if tick == 0 {
                *variable(state, 1, PAUSES) = kind;
            }
        };
        assert_eq!(runs(&scene, 6, &paused_on_the_hit), "R----R", "pause {kind}");
    }
}
