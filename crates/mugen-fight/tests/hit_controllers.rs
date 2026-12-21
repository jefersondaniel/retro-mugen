//! The controllers of hits that stock KFM uses and no other test reaches: `HitFallSet`,
//! `HitFallVel` and `TargetFacing`, on state code written here.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_fight::{Facing, FightState};
use mugen_geometry::GameVector;

use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

#[test]
fn hit_fall_set_sets_the_velocity_of_a_fall() {
    let sets = "\
[Statedef -1]
[State -1, 1]
type = HitFallSet
trigger1 = RoundState = 2
value = 1
xvel = 2
yvel = -3
";
    let fight = Fight::new(sets, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "set", |state| {
        state.players[0].get_hit.fall_velocity_x == 2.0
    });
    assert_eq!(state.players[0].get_hit.fall_velocity_y, -3.0);
}

/// On the fight's first tick, `HitFallSet` makes the player fall, and with `being_hit` it then
/// goes to the synthetic state of being hit. On the next, `HitFallSet` with a `value` below 0 sets
/// the fall's velocity, and `HitFallVel` asks for it.
fn falls(being_hit: bool) -> String {
    let hit = if being_hit {
        "[State -1, hit]\ntype = ChangeState\ntrigger1 = RoundState = 2 && Var(0) = 1\nvalue = 5000\n"
    } else {
        ""
    };
    format!(
        "\
[Statedef -1]
[State -1, falls]
type = HitFallSet
trigger1 = RoundState = 2 && Var(0) = 0
value = 1
[State -1, set]
type = HitFallSet
trigger1 = RoundState = 2 && Var(0) = 1
value = -2
xvel = 2
yvel = -3
[State -1, moves]
type = HitFallVel
trigger1 = RoundState = 2 && Var(0) = 1
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 2
v = 0
value = 1
{hit}"
    )
}

/// The fight once the fall's velocity is set.
fn fallen(being_hit: bool) -> FightState {
    let fight = Fight::new(&falls(being_hit), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "set", |state| {
        state.players[0].get_hit.fall_velocity_x == 2.0
    });
    state
}

/// `HitFallSet` with a `value` below 0 leaves whether the player falls as it is, and `HitFallVel`
/// gives the fall's velocity only to a player being hit. Follows Ikemen-GO.
#[test]
fn hit_fall_set_below_0_keeps_the_fall_and_hit_fall_vel_moves_only_one_being_hit() {
    let state = fallen(true);
    let player = &state.players[0];
    assert!(player.get_hit.fall, "still falling");
    // Forward of the way it faces, right.
    assert_eq!(player.velocity, GameVector::new(2.0, -3.0));

    let state = fallen(false);
    assert_eq!(
        state.players[0].velocity,
        GameVector::ZERO,
        "not being hit, it doesn't move"
    );
}

#[test]
fn target_facing_turns_whom_a_projectile_hit() {
    let turns = "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projanim = 500
velocity = 4, 0
offset = 20, -30
attr = S, NP
damage = 10
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
[State -1, turn]
type = TargetFacing
trigger1 = ProjHit = 1
value = 1
";
    let fight = Fight::new(turns, STANDS);
    let mut state = fight.start();
    assert_eq!(state.players[1].facing, Facing::Left);
    fight.until(&mut state, PATIENCE, "hit", |state| state.players[1].life() < 1000);
    state.tick(&fight.data(), NOTHING);
    // 1 turns it the way its attacker faces, right.
    assert_eq!(state.players[1].facing, Facing::Right);
}
