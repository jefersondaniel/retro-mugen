//! Firing, moving, hitting and clashing projectiles, and explods, after-images and dust, allocate
//! nothing, and neither does saving a fight that holds them.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use counting_allocator::allocations;
use mugen_animations::AnimationFile;
use mugen_fight::FightRules;
use mugen_text::TextFile;
use synthetic_fight::{Fight, NOTHING};

/// Fires a projectile every 6 ticks, which hit, clash and go off the screen.
const FIRES: &str = "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && GameTime % 6 = 0
projanim = 500
projhitanim = 501
projremanim = 501
velocity = 5, 0
offset = 20, -30
attr = S, NP
damage = 1
[State -1, explod]
type = Explod
trigger1 = RoundState = 2 && GameTime % 2 = 0
anim = 0
removetime = 40
[State -1, after]
type = AfterImage
trigger1 = RoundState = 2 && GameTime % 50 = 0
time = 30
length = 60
[State -1, dust]
type = MakeDust
trigger1 = RoundState = 2
";

#[test]
fn projectiles_and_saving_them_allocate_nothing() {
    // The first side's win every clash, and go on to hit.
    let stronger = FIRES.replace("damage = 1\n", "damage = 1\nprojpriority = 50\nprojhits = 50\n");
    let fight = Fight::new(&stronger, FIRES);
    let mut state = fight.start();
    let mut saved = state.clone();
    // Long enough for every list to have held all it will.
    for _ in 0..120 {
        state.tick(&fight.data(), NOTHING);
    }
    saved.clone_from(&state);
    let before = allocations();
    for _ in 0..600 {
        state.tick(&fight.data(), NOTHING);
        saved.clone_from(&state);
    }
    assert_eq!(allocations() - before, 0);
    assert!(state.players[1].life() < 1000, "they hit");
}

#[test]
fn full_rooms_projectile_after_images_and_sparks_allocate_nothing() {
    // Small rooms that fill: projectiles with after-images, and the sparks of their hits.
    let busy = FIRES.replace(
        "damage = 1\n",
        "damage = 1\nprojpriority = 50\nprojhits = 50\nsparkno = 2\nafterimage.time = 10\nafterimage.length = 8\n",
    );
    let mut fight = Fight::new(&busy, FIRES);
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse("[Begin Action 2]\n0,0, 0,0, 30\n"));
    let rules = FightRules {
        explod_maximum: 8,
        projectile_maximum: 5,
        after_image_maximum: 2,
        ..FightRules::default()
    };
    let mut state = fight.start().with_rules(fight.data(), rules);
    let mut saved = state.clone();
    for _ in 0..120 {
        state.tick(&fight.data(), NOTHING);
    }
    saved.clone_from(&state);
    let mut most_explods = 0;
    let before = allocations();
    for _ in 0..600 {
        state.tick(&fight.data(), NOTHING);
        saved.clone_from(&state);
        most_explods = most_explods.max(state.explods.len());
    }
    assert_eq!(allocations() - before, 0);
    assert_eq!(most_explods, 8, "the explods' room fills");
}
