//! Making helpers, which make helpers, attack, fire and go, allocates nothing, and neither does
//! saving, restoring or saving over a fight while they come and go.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use counting_allocator::allocations;
use synthetic_fight::{Fight, NOTHING};

/// A helper every 5 ticks, which makes another, makes an explod, attacks with a hit and a
/// projectile, and goes.
const MAKES: &str = "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && GameTime % 5 = 0
stateno = 1000
postype = p2
pos = -20, 0
[Statedef 1000]
type = S
movetype = A
anim = 500
[State 1000, child]
type = Helper
trigger1 = Time = 2
stateno = 1001
keyctrl = 1
[State 1000, hit]
type = HitDef
trigger1 = 1
attr = S, NA
damage = 1
[State 1000, explod]
type = Explod
trigger1 = Time = 1
anim = 0
removetime = 20
[State 1000, fire]
type = Projectile
trigger1 = Time = 3
projanim = 500
velocity = 4, 0
attr = S, NP
damage = 1
[State 1000, go]
type = DestroySelf
trigger1 = Time = 12
[Statedef 1001]
type = S
[State 1001, go]
type = DestroySelf
trigger1 = Time = 7
";

#[test]
fn helpers_coming_and_going_and_saving_them_allocate_nothing() {
    let fight = Fight::new(MAKES, MAKES);
    let mut state = fight.start();
    let mut saved = state.clone();
    let mut older = state.clone();
    // Long enough for every list and slot to have held all it will.
    for _ in 0..200 {
        state.tick(&fight.data(), NOTHING);
    }
    saved.clone_from(&state);
    older.clone_from(&state);
    let before = allocations();
    for tick in 0..600 {
        state.tick(&fight.data(), NOTHING);
        saved.clone_from(&state);
        if tick % 7 == 0 {
            // A rollback: back to an older tick, and on from there.
            state.clone_from(&older);
            older.clone_from(&saved);
        }
    }
    assert_eq!(allocations() - before, 0);
    assert!(state.players.players_in_use().count() > 2, "helpers are in the fight");
    assert!(state.players[1].life() < 1000, "they hit");
}
