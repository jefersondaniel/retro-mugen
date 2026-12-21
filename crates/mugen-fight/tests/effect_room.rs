//! The room `mugen.cfg` gives a fight's effects, on state code written here: `ExplodMax`, which
//! hit sparks share with explods, `PlayerProjectileMax` for each root player and its helpers,
//! and `AfterImageMax`, which players and projectiles share. Below, at and past each.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_animations::AnimationFile;
use mugen_expressions::cell;
use mugen_fight::{FightRules, FightState, RoundPhase, SIDE_COUNT};
use mugen_text::TextFile;

use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;
/// The slot of the first helper of a fight of two: after the root players.
const FIRST_HELPER_SLOT: usize = SIDE_COUNT;

/// The fight's own actions: a spark that lasts.
const FIGHT_ACTIONS: &str = "\
[Begin Action 2]
0,0, 0,0, 200
";

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// `count` explods that stay, made at once as the fight starts.
fn explods(count: usize) -> String {
    (0..count)
        .map(|_| {
            "[State -1, explod]\ntype = Explod\ntrigger1 = RoundState = 2 && Var(0) = 0\nanim = 0\nremovetime = -1\n"
        })
        .collect()
}

/// Once the fight starts, `before`, then a projectile that hits with the fight's spark 2, and
/// `var(1)` set once it hit.
fn hits_after(before: &str, after_hit: &str) -> String {
    format!(
        "\
[Statedef -1]
{before}
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 7
projanim = 500
velocity = 6, 0
offset = 20, -30
attr = S, NP
damage = 50
sparkno = 2
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
[State -1, hit]
type = VarSet
trigger1 = ProjHit7 = 1
v = 1
value = 1
{after_hit}
"
    )
}

fn fight(first: &str, second: &str) -> Fight {
    let mut fight = Fight::new(first, second);
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(FIGHT_ACTIONS));
    fight
}

fn with_room(fight: &Fight, rules: FightRules) -> FightState {
    fight.start().with_rules(fight.data(), rules)
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

/// The sparks of hits showing: the explods of no one on top.
fn sparks(state: &FightState) -> usize {
    state
        .explods
        .iter()
        .filter(|explod| explod.owner.is_none() && explod.on_top)
        .count()
}

/// An explod with `id` and `removetime` as given, made when `trigger` holds.
fn explod_when(trigger: &str, id: i32, remove_time: i32) -> String {
    format!("[State -1, explod {id}]\ntype = Explod\ntrigger1 = {trigger}\nanim = 0\nid = {id}\nremovetime = {remove_time}\n")
}

/// A new explod goes after every explod still shown, even where one made before it has ended:
/// the explods keep the order they were made in, which is the order they are moved, counted and
/// drawn in. Follows Ikemen-GO.
#[test]
fn an_explod_made_after_the_first_has_ended_goes_after_the_others() {
    // The first, of id 1, ends after a few ticks; the second, of id 2, stays; the third, of id
    // 3, is made once the first has gone.
    let makes = format!(
        "[Statedef -1]\n{}{}[State -1, made]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n{}",
        explod_when("RoundState = 2 && Var(0) = 0", 1, 4),
        explod_when("RoundState = 2 && Var(0) = 0", 2, -1),
        explod_when("Var(0) = 1 && NumExplod(1) = 0 && NumExplod(3) = 0", 3, -1),
    );
    let fight = fight(&makes, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "the first two", |state| state.explods.len() == 2);
    let ids = |state: &FightState| state.explods.iter().map(|explod| explod.id).collect::<Vec<_>>();
    assert_eq!(ids(&state), [1, 2]);
    fight.until(&mut state, PATIENCE, "the third", |state| {
        state.explods.iter().any(|explod| explod.id == 3)
    });
    assert_eq!(ids(&state), [2, 3], "the third after the second");
}

#[test]
fn explods_past_explod_max_arent_made() {
    let rules = FightRules {
        explod_maximum: 8,
        ..FightRules::default()
    };
    for (asked, made) in [(7, 7), (8, 8), (9, 8), (20, 8)] {
        let counts = format!(
            "{}[State -1, count]\ntype = VarSet\ntrigger1 = 1\nv = 2\nvalue = NumExplod\n",
            explods(asked)
        );
        let fight = fight(&hits_after(&counts, ""), STANDS);
        let mut state = with_room(&fight, rules);
        fight.until(&mut state, PATIENCE, "made", |state| var(state, 0, 0) == 1);
        state.tick(&fight.data(), NOTHING);
        assert_eq!(state.explods.len(), made, "{asked} asked for");
        assert_eq!(var(&state, 0, 2), made as i32, "NumExplod counts them");
    }
}

#[test]
fn a_hit_spark_takes_a_place_among_the_explods() {
    let rules = FightRules {
        explod_maximum: 3,
        ..FightRules::default()
    };
    // With room for one more, the spark shows, and then an explod finds none.
    let late = "[State -1, late]\ntype = Explod\ntrigger1 = Var(1) = 1\nanim = 0\nremovetime = -1\n\
                [State -1, count]\ntype = VarSet\ntrigger1 = 1\nv = 2\nvalue = NumExplod\n";
    let fight = fight(&hits_after(&explods(2), late), STANDS);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "hit", |state| state.players[1].life() < 1000);
    assert_eq!(sparks(&state), 1);
    let spark = state.explods.iter().find(|explod| explod.is_the_fights_own());
    assert_eq!(
        spark.map(|explod| explod.sprite_priority),
        Some(i32::MIN),
        "under all else on top"
    );
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.explods.len(), 3);
    assert_eq!(var(&state, 0, 2), 2, "the late explod wasn't made");
    // With the room full of explods, the hit lands and shows no spark.
    let fight = self::fight(&hits_after(&explods(3), ""), STANDS);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "hit", |state| state.players[1].life() < 1000);
    assert_eq!(sparks(&state), 0);
    assert_eq!(state.explods.len(), 3);
}

/// Fires a projectile that stays where it is every tick, and counts its player's in `var(2)`.
const KEEPS_FIRING: &str = "\
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2
projanim = 500
velocity = 0, 0
offset = -40, -30
attr = S, NP
damage = 0
[State -1, count]
type = VarSet
trigger1 = 1
v = 2
value = NumProj
";

#[test]
fn projectiles_past_player_projectile_max_arent_fired_and_a_helpers_count_for_its_root() {
    let rules = FightRules {
        projectile_maximum: 5,
        ..FightRules::default()
    };
    let parent = format!(
        "[Statedef -1]\n{KEEPS_FIRING}[State -1, helper]\ntype = Helper\ntrigger1 = RoundState = 2 && NumHelper = 0\n\
         stateno = 1000\n[Statedef 1000]\n{}",
        KEEPS_FIRING.replace("[State -1", "[State 1000")
    );
    let other = format!("[Statedef -1]\n{KEEPS_FIRING}").replace(
        "trigger1 = RoundState = 2\n",
        "trigger1 = RoundState = 2 && NumProj = 0\n",
    );
    let fight = fight(&parent, &other);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.round.phase() == RoundPhase::Fight
    });
    for _ in 0..20 {
        state.tick(&fight.data(), NOTHING);
    }
    assert!(state.players[FIRST_HELPER_SLOT].in_use, "the helper fires too");
    assert_eq!(state.players[0].projectiles.len(), 5, "the root's and its helper's");
    assert!(state.players[FIRST_HELPER_SLOT].projectiles.is_empty());
    assert_eq!(var(&state, 0, 2), 5);
    assert_eq!(
        state.players[1].projectiles.len(),
        1,
        "the other side's room is its own"
    );
}

/// An after-image of `time` ticks once the fight starts, and again whenever its player has none
/// that runs: `var(3)` says when it has one.
fn after_image(time: i32) -> String {
    format!(
        "\
[Statedef -1]
[State -1, after]
type = AfterImage
trigger1 = RoundState = 2 && Var(0) = 0
time = {time}
length = 4
[State -1, started]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
"
    )
}

#[test]
fn after_images_share_after_image_max_and_a_free_place_is_taken_again() {
    let rules = FightRules {
        after_image_maximum: 1,
        ..FightRules::default()
    };
    // The first side's runs for 10 ticks, the second's asks for one every tick.
    let again = after_image(-1).replace(
        "trigger1 = RoundState = 2 && Var(0) = 0\ntime",
        "trigger1 = RoundState = 2\ntime",
    );
    let fight = fight(&after_image(10), &again);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "started", |state| var(state, 0, 0) == 1);
    assert_eq!(state.players[0].after_image, Some(0));
    assert_eq!(state.players[1].after_image, None, "no room left");
    fight.until(&mut state, PATIENCE, "the first ended", |state| {
        state.players[0].after_image.is_none()
    });
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[1].after_image, Some(0), "the place it gave back");
    assert_eq!(state.after_images.running_count(), 1);
}

/// A projectile with an after-image, fired once, which ends after `remove_time` ticks.
fn fires_with_after_image(remove_time: i32) -> String {
    format!(
        "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projanim = 500
velocity = 2, 0
offset = 20, -30
projremovetime = {remove_time}
attr = S, NP
damage = 0
afterimage.time = -1
afterimage.length = 6
afterimage.framegap = 1
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
"
    )
}

#[test]
fn a_projectile_runs_an_after_image_of_its_own_until_it_ends() {
    let fight = fight(&fires_with_after_image(20), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    let projectile = state.players[0].projectiles[0];
    let after_image = state.after_images.get(projectile.after_image).expect("running");
    let images: Vec<_> = after_image.images(projectile.sprite_priority).collect();
    assert_eq!(images.len(), 5, "one for each record it keeps");
    // Each where the projectile was, the newest where it is, then 2 a tick behind, at its size.
    assert_eq!(images[0].record.position.x, projectile.position.x);
    assert_eq!(images[1].record.position.x, projectile.position.x - 2.0);
    assert_eq!(images[0].record.scale, projectile.drawn_scale);
    assert_eq!(state.players[0].after_image, None, "the player runs none of its own");
    fight.until(&mut state, PATIENCE, "ended", |state| {
        state.players[0].projectiles.is_empty()
    });
    assert_eq!(state.after_images.running_count(), 0, "its place is free again");
}

#[test]
fn a_projectile_finds_no_after_image_when_the_room_is_full() {
    let rules = FightRules {
        after_image_maximum: 1,
        ..FightRules::default()
    };
    // The first side fires a few ticks after the second side's player took the only place.
    let late = fires_with_after_image(20).replace(
        "trigger1 = RoundState = 2 && Var(0) = 0\nprojanim",
        "trigger1 = RoundState = 2 && Var(0) = 0 && Var(4) >= 3\nprojanim",
    ) + "[State -1, wait]\ntype = VarAdd\ntrigger1 = RoundState = 2\nv = 4\nvalue = 1\n";
    let late = late.replace("v = 0\nvalue = 1\n", "v = 0\nvalue = Var(4) >= 3\n");
    let fight = fight(&late, &after_image(-1));
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    assert_eq!(state.players[1].after_image, Some(0));
    assert_eq!(state.players[0].projectiles[0].after_image, None);
}

#[test]
fn a_helpers_after_image_is_drawn_at_the_helpers_own_size() {
    let parent = "\
[Statedef -1]
[State -1, helper]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0
stateno = 1000
size.xscale = 2
size.yscale = 3
[Statedef 1000]
[State 1000, after]
type = AfterImage
trigger1 = Time = 0
time = -1
length = 4
framegap = 1
";
    let fight = fight(parent, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an image", |state| {
        state
            .after_images
            .get(state.players[FIRST_HELPER_SLOT].after_image)
            .is_some_and(|after_image| after_image.images(0).count() > 0)
    });
    let helper = &state.players[FIRST_HELPER_SLOT];
    let image = state
        .after_images
        .get(helper.after_image)
        .unwrap()
        .images(0)
        .next()
        .unwrap();
    assert_eq!(
        image.record.scale, helper.size.scale,
        "a game as wide as its character's units"
    );
    assert_eq!(helper.size.scale, mugen_geometry::Vec2::new(2.0, 3.0));
}

#[test]
fn a_helpers_projectile_is_scaled_as_its_own_proj_doscale_says() {
    // The character doesn't scale its projectiles; its helper, twice as wide, says it does.
    let parent = format!(
        "[Statedef -1]\n[State -1, helper]\ntype = Helper\ntrigger1 = RoundState = 2 && NumHelper = 0\n\
         stateno = 1000\nsize.xscale = 2\nsize.yscale = 3\nsize.proj.doscale = 1\n[Statedef 1000]\n{}",
        KEEPS_FIRING.replace("[State -1", "[State 1000").replace(
            "trigger1 = RoundState = 2\n",
            "trigger1 = RoundState = 2 && NumProj = 0\n"
        )
    );
    let fight = fight(&parent, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "the helper's projectile", |state| {
        !state.players[0].projectiles.is_empty()
    });
    assert_eq!(
        state.players[0].projectiles[0].drawn_scale,
        mugen_geometry::Vec2::new(2.0, 3.0),
        "the helper's own size, as its own size.proj.doscale says"
    );
}

#[test]
fn a_helpers_after_image_frees_its_place_when_the_helper_goes() {
    let rules = FightRules {
        after_image_maximum: 1,
        ..FightRules::default()
    };
    let parent = "\
[Statedef -1]
[State -1, helper]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 0
stateno = 1000
[State -1, once]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
[Statedef 1000]
[State 1000, after]
type = AfterImage
trigger1 = Time = 0
time = -1
[State 1000, gone]
type = DestroySelf
trigger1 = Time = 5
";
    let fight = fight(parent, STANDS);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "an after-image", |state| {
        state.after_images.running_count() == 1
    });
    fight.until(&mut state, PATIENCE, "gone", |state| {
        !state.players[FIRST_HELPER_SLOT].in_use
    });
    assert_eq!(state.after_images.running_count(), 0);
}

/// Everything above at once, in small rooms, on both sides.
const BUSY: &str = "\
[Statedef -1]
[State -1, explod]
type = Explod
trigger1 = RoundState = 2 && GameTime % 3 = 0
anim = 0
removetime = 30
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && GameTime % 4 = 0
projanim = 500
velocity = 5, 0
offset = 20, -30
attr = S, NP
damage = 1
sparkno = 2
afterimage.time = 8
afterimage.length = 5
[State -1, after]
type = AfterImage
trigger1 = RoundState = 2 && GameTime % 9 = 0
time = 6
";

#[test]
fn a_restored_fight_in_small_rooms_goes_on_as_it_did() {
    let rules = FightRules {
        explod_maximum: 8,
        projectile_maximum: 5,
        after_image_maximum: 2,
        ..FightRules::default()
    };
    let fight = fight(BUSY, BUSY);
    let mut state = with_room(&fight, rules);
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.round.phase() == RoundPhase::Fight
    });
    for _ in 0..60 {
        state.tick(&fight.data(), NOTHING);
    }
    let saved = state.clone();
    let mut straight = Vec::new();
    for _ in 0..120 {
        state.tick(&fight.data(), NOTHING);
        straight.push(state.clone());
    }
    assert!(
        straight.iter().any(|state| state.explods.len() == 8),
        "the explods fill their room"
    );
    assert!(straight.iter().any(|state| state.after_images.running_count() == 2));
    state.clone_from(&saved);
    for expected in &straight {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(&state, expected);
    }
}

#[test]
fn an_explod_keeps_its_helpers_colours_after_it_goes_and_the_slot_is_taken_again() {
    let parent = "\
[Statedef -1]
[State -1, made]
type = VarAdd
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) < 2
v = 0
value = 1
[State -1, helper]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) <= 2 && Var(0) > Var(8)
stateno = 1000
ownpal = 1
[State -1, counted]
type = VarSet
trigger1 = RoundState = 2
v = 8
value = Var(0)
[Statedef 1000]
[State 1000, colours]
type = PalFX
trigger1 = Time = 0
time = -1
add = 40, 20, 10
[State 1000, explod]
type = Explod
trigger1 = Time = 1
anim = 0
removetime = -1
[State 1000, count]
type = VarSet
trigger1 = 1
v = 1
value = NumExplod
[State 1000, gone]
type = DestroySelf
trigger1 = Time = 4 && Var(9) = 0
";
    let fight = fight(parent, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an explod", |state| !state.explods.is_empty());
    let shown = state.players[FIRST_HELPER_SLOT].palette_effect.colors();
    assert_eq!(shown.add, [40, 20, 10]);
    assert_eq!(state.explods[0].kept_colors, None, "its owner is there");
    fight.until(&mut state, PATIENCE, "made again", |state| var(state, 0, 0) == 2);
    for _ in 0..2 {
        state.tick(&fight.data(), NOTHING);
    }
    let explod = &state.explods[0];
    assert_eq!(
        explod.kept_colors,
        Some(shown),
        "the colours it showed as its helper went"
    );
    assert_eq!(explod.owner_in(&state.players), None, "no one owns it");
    assert!(state.players[FIRST_HELPER_SLOT].in_use, "the slot is taken again");
    assert_eq!(
        var(&state, FIRST_HELPER_SLOT, 1),
        1,
        "the new helper counts only its own"
    );
}

/// An explod of a helper showing its parent's colours goes on following its parent's palette
/// effect once the helper has gone, whoever takes the slot after.
#[test]
fn an_explod_of_a_helper_without_its_own_palette_follows_its_parent_after_it_goes() {
    let parent = "\
[Statedef -1]
[State -1, colours]
type = PalFX
trigger1 = RoundState = 2 && Var(0) = 0
time = -1
add = 40, 20, 10
[State -1, made]
type = VarAdd
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) < 2
v = 0
value = 1
[State -1, helper]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) <= 2 && Var(0) > Var(8)
stateno = 1000
[State -1, counted]
type = VarSet
trigger1 = RoundState = 2
v = 8
value = Var(0)
[State -1, other colours]
type = PalFX
trigger1 = Var(0) = 2 && Var(7) = 0
time = -1
add = 5, 5, 5
[State -1, changed]
type = VarSet
trigger1 = Var(0) = 2
v = 7
value = 1
[Statedef 1000]
[State 1000, explod]
type = Explod
trigger1 = Time = 1
anim = 0
removetime = -1
[State 1000, gone]
type = DestroySelf
trigger1 = Time = 4
";
    let fight = fight(parent, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "an explod", |state| !state.explods.is_empty());
    assert_eq!(state.explods[0].colors_from(&state.players), Some(FIRST_HELPER_SLOT));
    fight.until(&mut state, PATIENCE, "made again", |state| var(state, 0, 0) == 2);
    for _ in 0..2 {
        state.tick(&fight.data(), NOTHING);
    }
    assert!(state.players[FIRST_HELPER_SLOT].in_use, "the slot is taken again");
    let explod = &state.explods[0];
    assert_eq!(explod.owner_in(&state.players), None, "no one owns it");
    assert_eq!(explod.colors_from(&state.players), Some(0), "its parent's colours");
    assert_eq!(explod.kept_colors, None, "none kept");
    assert_eq!(
        state.players[0].palette_effect.colors().add,
        [5, 5, 5],
        "as they are now"
    );
}

/// The slot of a helper's own helper, after its parent's.
const CHILD_SLOT: usize = FIRST_HELPER_SLOT + 1;
/// Ticks after which colours that change would have changed: past the palette effect's `time`.
const LATER: usize = 40;

/// Root states that make a helper with `parent_parameters`, which runs `parent_states` in its
/// state 1000, makes a helper of its own on its second tick and goes without it on its fifth.
fn parent_and_child(root_states: &str, parent_parameters: &str, parent_states: &str) -> String {
    format!(
        "\
[Statedef -1]
{root_states}
[State -1, parent]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 0
id = 1000
stateno = 1000
{parent_parameters}
[State -1, made]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
[Statedef 1000]
{parent_states}
[State 1000, child]
type = Helper
trigger1 = Time = 1
id = 2000
stateno = 2000
[State 1000, gone]
type = DestroySelf
trigger1 = Time = 4
[Statedef 2000]
[State 2000, stays]
type = Null
trigger1 = 0
"
    )
}

/// A helper showing its parent's colours, which are its root's, goes on following its root's
/// palette effect once its parent has gone without it.
#[test]
fn a_helper_without_its_own_palette_follows_the_root_after_its_parent_goes() {
    let root_states = "\
[State -1, colours]
type = PalFX
trigger1 = RoundState = 2 && Var(0) = 0
time = -1
add = 40, 20, 10
[State -1, other colours]
type = PalFX
trigger1 = Var(0) = 1 && NumHelper(2000) = 1 && NumHelper(1000) = 0 && Var(7) = 0
time = -1
add = 5, 5, 5
[State -1, changed]
type = VarSet
trigger1 = Var(0) = 1 && NumHelper(2000) = 1 && NumHelper(1000) = 0
v = 7
value = 1
";
    let fight = fight(&parent_and_child(root_states, "", ""), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a child", |state| {
        state.players[CHILD_SLOT].in_use
    });
    assert_eq!(state.players.palette_owner(CHILD_SLOT), 0, "through its parent");
    fight.until(&mut state, PATIENCE, "its parent gone", |state| {
        !state.players[FIRST_HELPER_SLOT].in_use
    });
    assert!(state.players[CHILD_SLOT].in_use, "it stays");
    assert_eq!(state.players.palette_owner(CHILD_SLOT), 0, "still the root's");
    fight.until(&mut state, PATIENCE, "other colours", |state| var(state, 0, 7) == 1);
    let owner = state.players.palette_owner(CHILD_SLOT);
    assert_eq!(owner, 0);
    assert_eq!(
        state.players[owner].palette_effect.colors().add,
        [5, 5, 5],
        "as they are now"
    );
}

/// A helper showing the colours of its parent's own palette keeps them, as they were when its
/// parent went, from then on.
#[test]
fn a_helper_keeps_the_colours_of_its_parents_own_palette_still_after_its_parent_goes() {
    let parent_states = "\
[State 1000, colours]
type = PalFX
trigger1 = Time = 0
time = 30
add = 40, 20, 10
";
    let fight = fight(&parent_and_child("", "ownpal = 1", parent_states), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a child", |state| {
        state.players[CHILD_SLOT].in_use
    });
    assert_eq!(state.players.palette_owner(CHILD_SLOT), FIRST_HELPER_SLOT);
    fight.until(&mut state, PATIENCE, "its parent gone", |state| {
        !state.players[FIRST_HELPER_SLOT].in_use
    });
    assert_eq!(state.players.palette_owner(CHILD_SLOT), CHILD_SLOT, "its own now");
    for _ in 0..LATER {
        state.tick(&fight.data(), NOTHING);
    }
    assert!(state.players[CHILD_SLOT].in_use, "it stays");
    assert_eq!(
        state.players[CHILD_SLOT].palette_effect.colors().add,
        [40, 20, 10],
        "past the time they had left"
    );
}
