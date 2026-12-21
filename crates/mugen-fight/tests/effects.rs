//! Effects on state code written here: explods, palette effects, after-images, shakes, dust and
//! super pauses.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_animations::AnimationFile;
use mugen_expressions::cell;
use mugen_fight::{AfterImage, ExplodAnimations, Facing, FightRules, FightState, RoundPhase};
use mugen_geometry::{GameVector, Vec2};
use mugen_states::Shadow;
use mugen_text::TextFile;

use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;

/// The fight's own actions: dust is 120 and a super pause's charge 100.
const FIGHT_ACTIONS: &str = "\
[Begin Action 100]
0,0, 0,0, 3
0,1, 0,0, 3
[Begin Action 120]
0,0, 0,0, 2
0,1, 0,0, 2
";

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// Runs `controller` once, on the first tick the fight is on, then counts in `var(1)` what it
/// asked about.
fn once(controller: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, once]
{controller}
trigger1 = RoundState = 2 && Var(0) = 0
[State -1, done]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
"
    )
}

fn fight(first: &str, second: &str) -> Fight {
    let mut fight = Fight::new(first, second);
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(FIGHT_ACTIONS));
    fight
}

/// The after-image the player in `slot` runs.
fn after_image_of(state: &FightState, slot: usize) -> &AfterImage {
    state
        .after_images
        .get(state.players[slot].after_image)
        .expect("an after-image running")
}

fn until_fighting(fight: &Fight, state: &mut FightState) {
    fight.until(state, PATIENCE, "fighting", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 1
    });
}

#[test]
fn an_explod_follows_its_player_while_bound_then_goes_when_its_time_is_up() {
    let fight = fight(
        &once("type = Explod\nanim = 0\nid = 5\npostype = p1\npos = 10, -20\nbindtime = 3\nremovetime = 6\nvel = 1, 0"),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    assert_eq!(state.explods.len(), 1);
    let explod = state.explods[0];
    assert_eq!(explod.owner, Some(0));
    assert_eq!(explod.animations, ExplodAnimations::Character(0));
    let player = state.players[0].position;
    assert_eq!(explod.position.x, player.x + 10.0, "bound once on the tick it is made");
    assert_eq!(explod.position.y, player.y - 20.0);
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    let x = state.explods[0].position.x;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.explods[0].position.x, x + 1.0, "free, it moves");
    fight.until(&mut state, PATIENCE, "gone", |state| state.explods.is_empty());
}

#[test]
fn an_explod_without_anim_plays_its_characters_action_0_as_a_flag() {
    // Games make these, scaled to nothing, so that `NumExplod` tells them something.
    let fight = fight(&once("type = Explod\nid = 7\nremovetime = -1\nscale = 0,0"), STANDS);
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    assert_eq!(state.explods.len(), 1, "made, though it names no action");
    let explod = state.explods[0];
    assert_eq!(explod.animations, ExplodAnimations::Character(0));
    assert_eq!(
        fight.data().characters[0].animations.at(explod.animation_index).number,
        0,
        "its character's action 0"
    );
}

#[test]
fn num_explod_counts_a_players_own_and_remove_explod_removes_them() {
    let counts = "\
[Statedef -1]
[State -1, make]
type = Explod
trigger1 = RoundState = 2 && Var(0) < 3
anim = 0
id = 4
removetime = -1
[State -1, made]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 3
v = 0
value = 1
[State -1, count]
type = VarSet
trigger1 = 1
v = 1
value = NumExplod(4)
[State -1, remove]
type = RemoveExplod
trigger1 = Var(0) = 3 && Var(1) = 3
id = 4
";
    let fight = fight(counts, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "made three", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE + 1] == 3
    });
    fight.until(&mut state, PATIENCE, "removed", |state| state.explods.is_empty());
}

#[test]
fn a_palette_effect_lasts_its_time() {
    let fight = fight(
        &once("type = PalFX\ntime = 3\nadd = 50, 0, 0\nmul = 256, 128, 256"),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let mut shown = Vec::new();
    for _ in 0..4 {
        shown.push(state.players[0].palette_effect.colors().add[0]);
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(shown, [50, 50, 50, 0]);
}

#[test]
fn a_palette_effect_for_ever_keeps_its_sine_going() {
    let fight = fight(&once("type = PalFX\ntime = -1\nsinadd = 100, 0, 0, 8"), STANDS);
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let mut shown = Vec::new();
    for _ in 0..4 {
        shown.push(state.players[0].palette_effect.colors().add[0]);
        state.tick(&fight.data(), NOTHING);
    }
    assert!(
        shown.windows(2).any(|pair| pair[0] != pair[1]),
        "the sine goes round: {shown:?}"
    );
}

#[test]
fn an_after_image_records_and_drains() {
    let fight = fight(
        &once("type = AfterImage\ntime = 10\nlength = 8\nframegap = 2\ntrans = add"),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    for _ in 0..6 {
        state.tick(&fight.data(), NOTHING);
    }
    assert!(after_image_of(&state, 0).images(0).count() > 0);
    fight.until(&mut state, PATIENCE, "ended", |state| {
        state.players[0].after_image.is_none()
    });
}

#[test]
fn a_shake_moves_the_stage_and_ends() {
    let fight = fight(&once("type = EnvShake\ntime = 8\nampl = -4\nfreq = 90"), STANDS);
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let mut offsets = Vec::new();
    for _ in 0..9 {
        offsets.push(state.shake.offset);
        state.tick(&fight.data(), NOTHING);
    }
    assert!(offsets.iter().any(|offset| *offset != 0.0));
    assert_eq!(state.shake.time, 0);
    assert_eq!(state.shake.offset, 0.0);
}

#[test]
fn an_env_shake_replaces_the_one_there_is_even_with_no_time() {
    let shakes = "\
[Statedef -1]
[State -1, long]
type = EnvShake
trigger1 = RoundState = 2 && Var(0) = 0
time = 10
[State -1, none]
type = EnvShake
trigger1 = RoundState = 2 && Var(0) = 1
time = 0
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 2
v = 0
value = 1
";
    let fight = fight(shakes, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "shaking", |state| state.shake.time == 10);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.shake.time, 0, "ended by one of no time");
}

/// A negative `freq` is taken as 0, and the phase that isn't written is the one for that: 0, so
/// the shake doesn't move the stage. From a `freq` of 90 the phase starts at a quarter turn.
/// Follows Ikemen-GO.
#[test]
fn an_env_shake_takes_a_negative_frequency_as_none_and_the_phase_for_none() {
    let shake = |frequency: i32| {
        let fight = fight(
            &once(&format!("type = EnvShake\ntime = 10\nampl = -4\nfreq = {frequency}")),
            STANDS,
        );
        let mut state = fight.start();
        until_fighting(&fight, &mut state);
        let mut offsets = Vec::new();
        for _ in 0..5 {
            offsets.push(state.shake.offset);
            state.tick(&fight.data(), NOTHING);
        }
        (state.shake, offsets)
    };
    let (negative, offsets) = shake(-120);
    assert_eq!(negative.frequency, 0.0);
    assert_eq!(negative.phase, 0.0);
    assert!(offsets.iter().all(|offset| *offset == 0.0), "{offsets:?}");
    let (positive, offsets) = shake(120);
    assert_eq!(positive.phase, 90.0);
    assert!(offsets.iter().any(|offset| *offset != 0.0), "{offsets:?}");
}

#[test]
fn a_super_pause_shows_its_charge_darkens_and_weakens_its_targets() {
    let super_pause = "type = SuperPause\ntime = 10\nanim = 100\npos = 0, -40";
    let fight = fight(&once(super_pause), STANDS);
    let mut state = fight.start().with_rules(
        fight.data(),
        FightRules {
            super_target_defence_multiplier: 1.5,
            ..FightRules::default()
        },
    );
    until_fighting(&fight, &mut state);
    let charge = state
        .explods
        .iter()
        .find(|explod| explod.owner.is_none() && explod.on_top);
    assert_eq!(
        charge.map(|explod| explod.sprite_priority),
        Some(0),
        "its charge shows, over any spark"
    );
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.pauses.darkened_by(), Some(0));
    assert!(state.players[0].get_hit.unhittable_time > 0, "unhittable");
    fight.until(&mut state, PATIENCE, "no longer darkened", |state| {
        state.pauses.darkened_by().is_none()
    });
}

#[test]
fn dust_rises_every_third_tick() {
    let dust = "\
[Statedef -1]
[State -1, dust]
type = MakeDust
trigger1 = RoundState = 2
pos = 0, 0
";
    let fight = fight(dust, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "dust", |state| !state.explods.is_empty());
    let dust = state.explods[0];
    assert_eq!(dust.owner, None);
    assert_eq!(dust.animations, ExplodAnimations::Fight);
    assert_eq!(
        dust.sprite_priority,
        i32::MAX,
        "in front of everything sorted by priority, as Ikemen-GO draws it"
    );
}

/// `pos` and `pos2` both place their clouds by fractions of a unit, forward of the player. Follows
/// Ikemen-GO.
#[test]
fn make_dust_places_both_its_clouds_by_fractions() {
    let dust = "\
[Statedef -1]
[State -1, dust]
type = MakeDust
trigger1 = RoundState = 2
pos = 1.5, -2.5
pos2 = 3.5, -4.25
";
    let fight = fight(dust, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "dust", |state| !state.explods.is_empty());
    let player = &state.players[0];
    let places: Vec<_> = state
        .explods
        .iter()
        .map(|dust| dust.position - player.position)
        .collect();
    let forward = player.facing.sign() as f64;
    assert_eq!(
        places,
        [(1.5, -2.5), (3.5, -4.25)].map(|(x, y)| GameVector::new(x * forward, y))
    );
}

#[test]
fn force_feedback_asks_for_a_rumble_of_the_pad_it_names() {
    let fight = fight(
        &once("type = ForceFeedback\nwaveform = square\ntime = 6\nself = 0"),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let rumble = state.rumbles[0];
    assert_eq!(rumble.pad, 1, "the opponent's pad");
    assert_eq!((rumble.strong, rumble.time), (0.0, 6));
    assert!(rumble.weak > 0.0);
}

#[test]
fn remap_palette_keeps_the_palette_a_player_is_drawn_in() {
    let fight = fight(&once("type = RemapPal\nsource = 1, 1\ndest = 1, 3"), STANDS);
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let palette = mugen_sprites::PaletteId::new(1, 1);
    assert_eq!(
        state.players[0].palette_remaps.palette_for(palette),
        mugen_sprites::PaletteId::new(1, 3)
    );
}

/// After a `RemapPal` of 1,1 to 1,3, makes three explods: `id = 1` with its own palette, `id = 2`
/// without, and `id = 3` with its own palette remapped whole to 1,7. The tick after, remaps 1,1
/// to 1,5.
const REMAPS_AROUND_EXPLODS: &str = "\
[Statedef -1]
[State -1, first remap]
type = RemapPal
trigger1 = RoundState = 2 && Var(0) = 0
source = 1, 1
dest = 1, 3
[State -1, own]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 1
ownpal = 1
removetime = -1
[State -1, shared]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 2
removetime = -1
[State -1, own remapped]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 3
ownpal = 1
remappal = 1, 7
removetime = -1
[State -1, second remap]
type = RemapPal
trigger1 = RoundState = 2 && Var(0) = 1
source = 1, 1
dest = 1, 5
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 2
v = 0
value = 1
";

/// Follows Ikemen-GO: an explod with its own palette copies its owner's remaps as it is made,
/// then `remappal` on top, and later remaps of its owner don't reach it.
#[test]
fn an_explod_with_its_own_palette_keeps_the_remaps_it_was_made_with() {
    let fight = fight(REMAPS_AROUND_EXPLODS, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "remapped twice", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 2
    });
    let palette = |item| mugen_sprites::PaletteId::new(1, item);
    assert_eq!(state.players[0].palette_remaps.palette_for(palette(1)), palette(5));
    let explod = |id| state.explods.iter().find(|explod| explod.id == id).expect("made");
    let own = explod(1).kept_remaps.expect("its own copy");
    assert_eq!(own.palette_for(palette(1)), palette(3), "as its owner was");
    assert!(explod(2).kept_remaps.is_none(), "the owner's remaps, as they are");
    let remapped = explod(3).kept_remaps.expect("its own copy");
    assert_eq!(remapped.palette_for(palette(1)), palette(7));
    assert_eq!(remapped.palette_for(palette(2)), palette(7), "every palette");
}

#[test]
fn a_replay_with_effects_gives_the_same_states() {
    let busy = "\
[Statedef -1]
[State -1, explod]
type = Explod
trigger1 = RoundState = 2 && GameTime % 5 = 0
anim = 0
random = 40, 20
removetime = 9
[State -1, palette]
type = PalFX
trigger1 = RoundState = 2 && GameTime % 7 = 0
time = 4
sinadd = 30, 30, 30, 5
[State -1, after]
type = AfterImage
trigger1 = RoundState = 2 && GameTime % 40 = 0
time = 20
[State -1, shake]
type = EnvShake
trigger1 = RoundState = 2 && GameTime % 25 = 0
time = 10
[State -1, dust]
type = MakeDust
trigger1 = RoundState = 2
";
    let fight = fight(busy, busy);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.round.phase() == RoundPhase::Fight
    });
    let saved = state.clone();
    let mut first_run = Vec::new();
    for _ in 0..200 {
        state.tick(&fight.data(), NOTHING);
        first_run.push(state.clone());
    }
    state.clone_from(&saved);
    for (tick, expected) in first_run.iter().enumerate() {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(&state, expected, "tick {tick}");
    }
}

/// An explod placed at `p2` by a player with no opponent, its only one lying knocked out, is
/// placed from the stage's origin, faces right and follows no one. Follows Ikemen-GO.
#[test]
fn an_explod_at_p2_with_no_opponent_is_placed_from_the_stages_origin() {
    let counts_then_makes = "\
[Statedef -1]
[State -1, explod]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 3
anim = 0
id = 5
postype = p2
bindtime = -1
pos = 10, -20
removetime = -1
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 4
v = 0
value = 1
";
    let lies_down = "\
[Statedef -1]
[State -1, down]
type = ChangeState
trigger1 = RoundState = 2 && StateNo = 0
value = 5150
[Statedef 5150]
type = L
[State 5150, 1]
type = Null
trigger1 = 0
";
    let fight = fight(counts_then_makes, lies_down);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "made", |state| !state.explods.is_empty());
    assert_eq!(state.players[0].opponent, None, "its only opponent lies knocked out");
    let explod = state.explods[0];
    assert_eq!(explod.position, GameVector::new(10.0, -20.0));
    assert_eq!(explod.facing, Facing::Right);
    assert_eq!(explod.bound_to, None);
}

/// With `postype = p2`, `bindid = -1` binds the explod to the player it is placed from, the
/// opponent, and its offset goes the way that player faces. Follows Ikemen-GO, where placing an
/// explod from a player binds it to that player.
#[test]
fn an_explod_bound_by_bind_id_minus_one_from_p2_follows_p2() {
    let fight = fight(
        &once(
            "type = Explod\nanim = 0\nid = 5\npostype = p2\nbindid = -1\nbindtime = -1\npos = 10, -20\nremovetime = -1",
        ),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let at_the_opponent = |state: &FightState| {
        let opponent = &state.players[1];
        // The opponent faces left, so 10 forward of it is 10 to its left.
        opponent.position.x + opponent.draw_offset.x - 10.0
    };
    let explod = state.explods[0];
    assert_eq!(explod.bound_to, Some(1), "bound to the opponent");
    assert_eq!(explod.position.x, at_the_opponent(&state));
    assert_eq!(explod.position.y, state.players[1].position.y - 20.0);
    state.players[1].position.x -= 15.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        state.explods[0].position.x,
        at_the_opponent(&state),
        "it follows the opponent"
    );
}

#[test]
fn an_explods_alpha_weights_an_addition() {
    let fight = fight(
        &once(
            "type = Explod\nanim = 0\nid = 5\ntrans = add\nalpha = 64, 192\nremovetime = -1\nxangle = 60\nyangle = 45",
        ),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    let explod = state.explods[0];
    assert_eq!(
        explod.blending,
        mugen_fight::ExplodBlending::Fixed(mugen_sprites::Blending::Add {
            source_weight: 64,
            destination_weight: 192,
        })
    );
    assert_eq!((explod.axis_angles.x, explod.axis_angles.y), (60.0, 45.0));
}

#[test]
fn a_bind_of_no_time_leaves_an_explod_where_postype_puts_it() {
    let fight = fight(
        &once("type = Explod\nanim = 0\nid = 5\npostype = none\nbindid = -1\nbindtime = 0\npos = 10, -20\nremovetime = -1"),
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    assert_eq!(
        state.explods[0].position.x, 10.0,
        "where postype = none puts it, not from its player"
    );
}

/// An explod bound to its player, then changed by `ModifyExplod` with `changes` on the tick
/// `Var(0)` is 1; `Var(0)` counts on to 3.
fn bound_then_modified(bind_time: i32, changes: &str) -> (Fight, FightState) {
    let modifies = format!(
        "\
[Statedef -1]
[State -1, make]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 5
postype = p1
pos = 10, 0
bindtime = {bind_time}
removetime = -1
[State -1, change]
type = ModifyExplod
trigger1 = RoundState = 2 && Var(0) = 2
id = 5
{changes}
[State -1, counted]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 3
v = 0
value = 1
"
    );
    let fight = fight(&modifies, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "changed", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 3
    });
    (fight, state)
}

#[test]
fn modify_explod_with_a_bind_id_keeps_the_offset() {
    // Bound for ever, then to the enemy: the same offset, from the enemy.
    let (fight, mut state) = bound_then_modified(-1, "bindid = enemy, ID");
    state.tick(&fight.data(), NOTHING);
    let explod = state.explods[0];
    assert_eq!(explod.bound_to, Some(1));
    let enemy = &state.players[1];
    assert_eq!(explod.position.x, enemy.position.x + enemy.draw_offset.x + 10.0);
}

#[test]
fn modify_explod_with_a_bind_id_gives_a_bind_that_ran_out_no_more_time() {
    // The player moves on the tick of the change, after it: a bind given another tick would
    // take the explod along.
    let (_, state) = bound_then_modified(
        1,
        "bindid = -1\n[State -1, move]\ntype = PosAdd\ntrigger1 = RoundState = 2 && Var(0) = 2\nx = 5",
    );
    let explod = state.explods[0];
    assert_eq!(explod.bind_time, 0);
    let player = &state.players[0];
    assert_eq!(
        explod.position.x,
        player.position.x + player.draw_offset.x + 10.0 - 5.0,
        "it stays where it was left, 5 behind its player"
    );
}

/// `ModifyExplod` with `bindid = -2` binds the explod to no one: it stays where it was left
/// though its bind had time left. Follows Ikemen-GO.
#[test]
fn modify_explod_with_bind_id_minus_two_lets_go_of_the_bind() {
    // Bound for ever, then let go of on the tick its player moves 5 forward.
    let (fight, mut state) = bound_then_modified(
        -1,
        "bindid = -2\n[State -1, move]\ntype = PosAdd\ntrigger1 = RoundState = 2 && Var(0) = 2\nx = 5",
    );
    let left_at = |state: &FightState| {
        let player = &state.players[0];
        player.position.x + player.draw_offset.x + 10.0 - 5.0
    };
    assert_eq!(state.explods[0].position.x, left_at(&state), "5 behind its player");
    state.players[0].position.x += 20.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        state.explods[0].position.x,
        left_at(&state) - 20.0,
        "it no longer follows its player"
    );
}

/// What an explod turned by `xangle` and `yangle` in depth, and by `angle`, is drawn turned by,
/// once written `facing` and `vfacing` mirror it: drawn mirrored one way, `angle` and `yangle`
/// turn the other way, and both ways mirrored turn as written; `xangle` never changes. Follows
/// Ikemen-GO.
#[test]
fn an_explods_turn_in_depth_is_mirrored_as_it_is_drawn_mirrored() {
    /// How an explod is drawn turned.
    #[derive(PartialEq, Debug)]
    struct Turn {
        angle: f32,
        depth_angles: Vec2,
    }
    const ANGLE: f32 = 10.0;
    const X_ANGLE: f32 = 30.0;
    const Y_ANGLE: f32 = 20.0;
    let turned = |facing: i32, vertical_facing: i32| {
        let fight = fight(
            &once(&format!(
                "type = Explod\nanim = 0\nid = 5\npostype = p1\nfacing = {facing}\nvfacing = {vertical_facing}\n\
                 angle = {ANGLE}\nxangle = {X_ANGLE}\nyangle = {Y_ANGLE}\nremovetime = -1"
            )),
            STANDS,
        );
        let mut state = fight.start();
        until_fighting(&fight, &mut state);
        let data = fight.data();
        let explod = state.explods[0];
        let placement = explod
            .look(
                explod.animation_file(&data),
                &state.camera_view(&data),
                &data.player_space,
            )
            .placement;
        Turn {
            angle: placement.angle,
            depth_angles: placement.depth_angles,
        }
    };
    let as_written = || Turn {
        angle: ANGLE,
        depth_angles: Vec2::new(X_ANGLE, Y_ANGLE),
    };
    let mirrored = || Turn {
        angle: -ANGLE,
        depth_angles: Vec2::new(X_ANGLE, -Y_ANGLE),
    };
    assert_eq!(turned(1, 1), as_written());
    assert_eq!(turned(-1, 1), mirrored(), "turned the other way");
    assert_eq!(turned(1, -1), mirrored(), "upside down");
    assert_eq!(turned(-1, -1), as_written(), "both");
}

#[test]
fn modify_explod_changes_only_what_it_writes() {
    let modifies = "\
[Statedef -1]
[State -1, make]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 5
scale = 2, 3
removetime = 20
[State -1, change]
type = ModifyExplod
trigger1 = RoundState = 2 && Var(0) = 1
id = 5
scale = 4
supermove = 1
bindid = enemy, ID
[State -1, counted]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 2
v = 0
value = 1
";
    let fight = fight(modifies, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "changed", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 2
    });
    let explod = state.explods[0];
    assert_eq!((explod.scale.x, explod.scale.y), (4.0, 3.0), "y kept");
    assert_eq!(
        explod.move_times.in_super_pause, -1,
        "supermove = 1 moves it through every super pause"
    );
    assert_eq!(explod.bound_to, Some(1), "bound to the enemy without postype");
}

/// Follows Ikemen-GO: an explod's `shadow` values make one colour, red whole and green and blue
/// a byte each, and only a colour of 0 casts no shadow; `ModifyExplod` changes only the values it
/// gives.
#[test]
fn an_explods_shadow_is_the_colour_its_values_make() {
    let shadows = "\
[Statedef -1]
[State -1, a green past a byte]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 1
shadow = 0, 256, 0
removetime = -1
[State -1, blue]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 2
shadow = 0, 0, 5
removetime = -1
[State -1, red only]
type = ModifyExplod
trigger1 = RoundState = 2 && Var(0) = 1
id = 2
shadow = 0
[State -1, counted]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 2
v = 0
value = 1
";
    let fight = fight(shadows, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "changed", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 2
    });
    let shadow_of = |id: i32| state.explods.iter().find(|explod| explod.id == id).unwrap().shadow();
    assert_eq!(shadow_of(1), Shadow::None, "the colour is 0");
    assert_eq!(
        shadow_of(2),
        Shadow::Color {
            red: 0,
            green: 0,
            blue: 5
        },
        "green and blue kept"
    );
}

#[test]
fn an_after_image_keeps_how_angle_draw_drew_the_player() {
    let fight = fight(
        "[Statedef -1]\n[State -1, image]\ntype = AfterImage\ntrigger1 = RoundState = 2 && Var(0) = 0\ntime = 10\nlength = 3\nframegap = 1\n[State -1, turn]\ntype = AngleDraw\ntrigger1 = 1\nvalue = 30\nscale = 2, 3\n[State -1, done]\ntype = VarSet\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n",
        STANDS,
    );
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    let image = after_image_of(&state, 0).images(0).next().expect("an image");
    assert!(image.record.drawing.turned);
    assert_eq!((image.record.drawing.scale.x, image.record.drawing.scale.y), (2.0, 3.0));
    assert_eq!(image.record.drawing.angle, 30.0);
}

/// The fight's actions the tests of `removetime = -2` play: one of 2 and 3 ticks, one that holds a
/// -1 element after its first, and one that ends on a -1 element.
const TIMED_ACTIONS: &str = "\
[Begin Action 130]
0,0, 0,0, 2
0,1, 0,0, 3
[Begin Action 140]
0,0, 0,0, 4
0,1, 0,0, -1
0,2, 0,0, 3
[Begin Action 150]
0,0, 0,0, 2
0,1, 0,0, -1
";
/// The action of 2 and 3 ticks, and how long it lasts.
const FIVE_TICK_ACTION: i32 = 130;
const FIVE_TICKS: usize = 5;
/// The action holding a -1 element mid-way, and its time: a -1 starts the sum again, so the 3
/// ticks after it less one.
const ACTION_HOLDING_A_STOP: i32 = 140;
const ITS_TWO_TICKS: usize = 2;
const ACTION_ENDING_ON_A_STOP: i32 = 150;

/// The ticks an explod with `explod`, made on the fight's first tick, shows for, counting the tick
/// it is made; `None` when it is still there after [`PATIENCE`] ticks. When `changes` isn't
/// empty, `ModifyExplod` runs them once the explod has shown `Var(2)` ticks, which they set.
fn ticks_shown(explod: &str, changes: &str) -> Option<usize> {
    let modifies = if changes.is_empty() {
        String::new()
    } else {
        format!(
            "[State -1, change]\ntype = ModifyExplod\ntrigger1 = Var(1) = Var(2) && Var(1) > 0\nid = 5\n{changes}\n"
        )
    };
    let states = format!(
        "\
[Statedef -1]
[State -1, make]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
id = 5
{explod}
[State -1, made]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
{modifies}[State -1, shown]
type = VarAdd
trigger1 = NumExplod(5) > 0
v = 1
value = 1
"
    );
    let mut fight = Fight::new(&states, STANDS);
    fight.fight_screen.effects = AnimationFile::from_text(&TextFile::parse(TIMED_ACTIONS));
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    assert_eq!(state.explods.len(), 1, "made");
    let mut shown = 1;
    loop {
        state.tick(&fight.data(), NOTHING);
        if state.explods.is_empty() {
            return Some(shown);
        }
        shown += 1;
        if shown > PATIENCE {
            return None;
        }
    }
}

/// `removetime = -2` shows an explod until its action has played once: as long as its elements'
/// times add up to, for an action holding a -1 element mid-way too, and for ever for one that ends
/// on a -1 element. Follows Ikemen-GO.
#[test]
fn an_explod_that_goes_with_its_action_goes_when_its_action_has_played() {
    for (action, ticks) in [(FIVE_TICK_ACTION, FIVE_TICKS), (ACTION_HOLDING_A_STOP, ITS_TWO_TICKS)] {
        assert_eq!(
            ticks_shown(&format!("anim = F{action}\nremovetime = -2"), ""),
            Some(ticks),
            "action {action}"
        );
    }
    assert_eq!(
        ticks_shown(&format!("anim = F{ACTION_ENDING_ON_A_STOP}\nremovetime = -2"), ""),
        None,
        "an action that never ends"
    );
}

/// `ModifyExplod` with `removetime = -2` counts what the explod has shown of its action already:
/// it goes when its action has played since it was made, as one made with -2 does, or at once
/// when it has played already. Follows Ikemen-GO.
#[test]
fn modify_explod_to_go_with_its_action_counts_what_it_has_shown() {
    let explod = format!("anim = F{FIVE_TICK_ACTION}\nremovetime = -1");
    let changed_after = |shown: usize| {
        format!("removetime = -2\n[State -1, when]\ntype = VarSet\ntrigger1 = Var(2) = 0\nv = 2\nvalue = {shown}")
    };
    assert_eq!(
        ticks_shown(&explod, &changed_after(2)),
        Some(FIVE_TICKS),
        "changed after 2 ticks, it goes as one made with -2"
    );
    let late = FIVE_TICKS + 3;
    let shown = ticks_shown(&explod, &changed_after(late)).expect("gone");
    assert!(
        (late..=late + 1).contains(&shown),
        "changed after {late} ticks, it goes at once: {shown}"
    );
}

/// `removetime` n shows an explod for n ticks, the one it is made on counted, whether its action
/// lasts longer or shorter. Follows Ikemen-GO and the documentation of `Explod`.
#[test]
fn an_explod_with_a_removetime_shows_for_that_many_ticks() {
    for ticks in [1, 3, FIVE_TICKS + 3] {
        assert_eq!(
            ticks_shown(&format!("anim = F{FIVE_TICK_ACTION}\nremovetime = {ticks}"), ""),
            Some(ticks),
            "removetime = {ticks}"
        );
    }
}

/// How far an explod moving at [`EXPLOD_SPEED`] goes in a tick.
const EXPLOD_SPEED: f64 = 1.0;
/// Ticks of the `Pause` the tests of `pausemovetime` make.
const PAUSE_TIME: i32 = 20;
/// Ticks looked at within that pause.
const TICKS_IN_THE_PAUSE: i32 = 10;

/// A free explod moving forward at [`EXPLOD_SPEED`], made on the fight's first tick with `more`
/// written into it, and the fight's state once it is made. `others` are controllers run on the
/// same tick, after it.
fn moving_explod(more: &str, others: &str) -> (Fight, FightState) {
    let states = format!(
        "\
[Statedef -1]
[State -1, make]
type = Explod
trigger1 = RoundState = 2 && Var(0) = 0
anim = 0
id = 5
postype = p1
pos = 10, -20
vel = {EXPLOD_SPEED}, 0
removetime = -1
{more}
{others}[State -1, made]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
"
    );
    let fight = fight(&states, STANDS);
    let mut state = fight.start();
    until_fighting(&fight, &mut state);
    assert_eq!(state.explods.len(), 1, "made");
    (fight, state)
}

/// On the tick it is made, a free explod shows where it was placed: at its offset from its player,
/// its velocity not yet taken. Follows Ikemen-GO, which moves it to where its velocity takes it
/// from the next tick on.
#[test]
fn an_explod_shows_where_it_was_placed_on_the_tick_it_is_made() {
    let (fight, mut state) = moving_explod("", "");
    let player = state.players[0].position;
    let placed = state.explods[0].position;
    assert_eq!((placed.x, placed.y), (player.x + 10.0, player.y - 20.0));
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        state.explods[0].position.x,
        placed.x + EXPLOD_SPEED,
        "the next tick, it moves"
    );
}

/// A free explod moves by its velocity on every tick after the one it is made on, and its velocity
/// takes its acceleration on each: each tick moves it by one acceleration more than the last.
#[test]
fn an_explods_velocity_takes_its_acceleration_on_every_tick_it_moves() {
    const ACCELERATION: f64 = 0.5;
    const TICKS: i32 = 6;
    let (fight, mut state) = moving_explod(&format!("accel = {ACCELERATION}, {ACCELERATION}"), "");
    let placed = state.explods[0].position;
    for tick in 1..=TICKS {
        state.tick(&fight.data(), NOTHING);
        let ticks = f64::from(tick);
        // The velocities of its ticks, the first EXPLOD_SPEED, add up to this.
        let accelerated = ACCELERATION * ticks * (ticks - 1.0) / 2.0;
        let position = state.explods[0].position;
        assert_eq!(
            position.x,
            placed.x + EXPLOD_SPEED * ticks + accelerated,
            "x on tick {tick}"
        );
        assert_eq!(position.y, placed.y + accelerated, "y on tick {tick}");
    }
}

/// The explod of [`moving_explod`] with `pausemovetime = move_time` under a `Pause` made on the
/// same tick: its age and how far it has moved once [`TICKS_IN_THE_PAUSE`] ticks of the pause
/// have run.
fn moved_in_a_pause(move_time: i32) -> (i32, f64) {
    let pause =
        format!("[State -1, pause]\ntype = Pause\ntrigger1 = RoundState = 2 && Var(0) = 0\ntime = {PAUSE_TIME}\n");
    let (fight, mut state) = moving_explod(&format!("pausemovetime = {move_time}"), &pause);
    let placed = state.explods[0].position.x;
    for _ in 0..TICKS_IN_THE_PAUSE {
        state.tick(&fight.data(), NOTHING);
        assert!(state.pauses.kind_in_force().is_some(), "paused");
    }
    let explod = state.explods[0];
    (explod.age, explod.position.x - placed)
}

/// In a `Pause`, an explod moves until it is `pausemovetime` ticks old, counted from the tick it
/// was made on, then holds; -1 and -2 move through it, and a time below that never does. Follows
/// Ikemen-GO and the documentation of `Explod`.
#[test]
fn in_a_pause_an_explod_moves_for_its_move_time_then_holds() {
    const MOVE_TIME: i32 = 4;
    // It moved once its first tick was done: from age 1 to its move time.
    let moves = f64::from(MOVE_TIME - 1);
    assert_eq!(moved_in_a_pause(MOVE_TIME), (MOVE_TIME, moves * EXPLOD_SPEED));
    let through = f64::from(TICKS_IN_THE_PAUSE);
    for always in [-1, -2] {
        assert_eq!(
            moved_in_a_pause(always),
            (TICKS_IN_THE_PAUSE + 1, through * EXPLOD_SPEED),
            "pausemovetime = {always}"
        );
    }
    assert_eq!(moved_in_a_pause(-3), (1, 0.0), "pausemovetime = -3");
}

/// An explod holds on every tick of its owner's hit pause, and moves through it with
/// `ignorehitpause`. Follows Ikemen-GO.
#[test]
fn an_explod_holds_in_its_owners_hit_pause_unless_it_ignores_hit_pauses() {
    const HIT_PAUSE: i32 = 5;
    for ignores in [false, true] {
        let (fight, mut state) = moving_explod(&format!("ignorehitpause = {}", i32::from(ignores)), "");
        state.players[0].cells[cell::HIT_PAUSE_TIME] = HIT_PAUSE;
        let mut held = 0;
        while state.players[0].cells[cell::HIT_PAUSE_TIME] > 0 {
            let before = state.explods[0];
            state.tick(&fight.data(), NOTHING);
            let explod = state.explods[0];
            let left = state.players[0].cells[cell::HIT_PAUSE_TIME];
            let still = explod.age == before.age && explod.position.x == before.position.x;
            if still {
                held += 1;
            }
            assert_eq!(still, !ignores, "ignorehitpause = {ignores}, {left} left");
        }
        let expected = if ignores { 0 } else { HIT_PAUSE };
        assert_eq!(held, expected, "ignorehitpause = {ignores}");
    }
}

/// Makes an explod of `id = 5` for each of `explods`, with what it says, on the fight's first tick,
/// runs `ModifyExplod` with `changes` on the tick after, and gives the state once it has.
fn explods_then_modified(explods: &[&str], changes: &str) -> (Fight, FightState) {
    explods_then_modified_by_id(explods, 5, changes)
}

/// [`explods_then_modified`], by a `ModifyExplod` of `id`.
fn explods_then_modified_by_id(explods: &[&str], id: i32, changes: &str) -> (Fight, FightState) {
    let mut states = String::from("[Statedef -1]\n");
    for explod in explods {
        states.push_str(&format!(
            "[State -1, make]\ntype = Explod\ntrigger1 = RoundState = 2 && Var(0) = 0\nanim = 0\nid = 5\n\
             removetime = -1\n{explod}\n"
        ));
    }
    states.push_str(&format!(
        "[State -1, change]\ntype = ModifyExplod\ntrigger1 = RoundState = 2 && Var(0) = 1\nid = {id}\n{changes}\n\
         [State -1, counted]\ntype = VarAdd\ntrigger1 = RoundState = 2 && Var(0) < 2\nv = 0\nvalue = 1\n"
    ));
    let fight = fight(&states, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "changed", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 2
    });
    assert_eq!(state.explods.len(), explods.len());
    (fight, state)
}

/// Each parameter of a `ModifyExplod`, written alone, changes what it names of every explod it
/// matches and nothing else of them.
#[test]
fn each_parameter_of_modify_explod_changes_what_it_names_of_every_match() {
    const MADE: &str = "postype = p1\npos = 10, -20\nscale = 2, 3\nangle = 5\nxangle = 6\nyangle = 7\n\
                        sprpriority = 1\nshadow = 1, 2, 3\npausemovetime = 4\nsupermovetime = 5\nbindtime = -1";
    type Change = fn(&mut mugen_fight::Explod);
    let changes: [(&str, Change); 14] = [
        ("", |_| {}),
        ("scale = 4", |explod| explod.scale.x = 4.0),
        ("angle = 50", |explod| explod.angle = 50.0),
        ("xangle = 60", |explod| explod.axis_angles.x = 60.0),
        ("yangle = 70", |explod| explod.axis_angles.y = 70.0),
        ("sprpriority = 9", |explod| explod.sprite_priority = 9),
        // Which has precedence over the `sprpriority` it had.
        ("ontop = 1", |explod| {
            explod.on_top = true;
            explod.sprite_priority = 0;
        }),
        ("shadow = 9", |explod| explod.shadow_values = [9, 2, 3]),
        ("removetime = 40", |explod| explod.remove_time = 40),
        ("pausemovetime = 41", |explod| explod.move_times.in_pause = 41),
        ("supermovetime = 42", |explod| explod.move_times.in_super_pause = 42),
        ("removeongethit = 1", |explod| explod.removed_on_get_hit = true),
        ("ignorehitpause = 0", |explod| explod.ignores_hit_pause = false),
        // Without `postype`, where it is, how it moves and how it is turned don't change.
        (
            "pos = 1, 2\nvel = 3, 4\naccel = 5, 6\nfacing = -1\nvfacing = -1\nrandom = 90, 90",
            |_| {},
        ),
    ];
    let (_, unchanged) = explods_then_modified_by_id(&[MADE, MADE], 6, "scale = 4");
    for (written, change) in changes {
        let (_, state) = explods_then_modified(&[MADE, MADE], written);
        for (explod, before) in state.explods.iter().zip(&unchanged.explods) {
            let mut expected = *before;
            change(&mut expected);
            assert_eq!(*explod, expected, "{written}");
        }
    }
}

/// `ModifyExplod` works each parameter out once, however many explods it changes, and none when it
/// matches none: one that counts counts once or not at all. Follows Ikemen-GO.
#[test]
fn modify_explod_works_its_parameters_out_once_and_only_with_a_match() {
    const COUNTS: &str = "(Var(5) := Var(5) + 1)";
    let counted = |id: i32, changes: &str, explods: &[&str]| {
        let (_, state) = explods_then_modified_by_id(explods, id, changes);
        state.players[0].cells[cell::FIRST_VARIABLE + 5]
    };
    for parameter in [
        "sprpriority",
        "bindtime",
        "pausemovetime",
        "angle",
        "postype = p1\nbindtime",
        "postype = p1\npos",
    ] {
        let changes = format!("{parameter} = {COUNTS}");
        assert_eq!(counted(5, &changes, &["", ""]), 1, "{parameter}, two explods");
        assert_eq!(counted(5, &changes, &[""]), 1, "{parameter}, one explod");
        assert_eq!(counted(6, &changes, &[""]), 0, "{parameter}, none");
    }
}

/// Explods changed together by one `ModifyExplod` with `random` go to the same place, as its
/// offset is drawn once, so they take no more from the fight's chance than one does. Follows
/// Ikemen-GO.
#[test]
fn explods_modified_together_with_random_stay_together() {
    const CHANGES: &str = "postype = p1\nrandom = 100, 100\nbindtime = 1 + (Random % 100)";
    let (fight, mut state) = explods_then_modified(&["pos = 1, 2", "pos = 30, 40"], CHANGES);
    let (_, alone) = explods_then_modified(&["pos = 1, 2"], CHANGES);
    assert_eq!(state.explods[0].position, state.explods[1].position);
    assert_eq!(state.explods[0].bind_time, state.explods[1].bind_time);
    assert_eq!(state.explods[0].position, alone.explods[0].position);
    assert_eq!(state.random, alone.random, "no more drawn for two");
    // The same again from a save, into a fresh copy and into one that went on.
    let saved = state.clone();
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    let expected = state.clone();
    for mut replayed in [saved.clone(), state] {
        replayed.clone_from(&saved);
        for _ in 0..5 {
            replayed.tick(&fight.data(), NOTHING);
        }
        assert_eq!(replayed, expected);
        assert_eq!(replayed.digest(), expected.digest());
    }
}

/// How `ModifyExplod` turns an explod, with `postype`: one that looks right is turned as its new
/// place and the `facing` written say. One that looks left takes its new place's facing and keeps
/// the turn of its own it was made with, whatever `facing` is written. One upside down stays so.
/// Follows Ikemen-GO.
#[test]
fn modify_explod_writes_the_facing_only_of_an_explod_that_looks_right() {
    let flipped = |made: &str, changes: &str| explods_then_modified(&[made], changes).1.explods[0].flipped;
    // Its player faces right, and the opponent left.
    for (made, changes, looks_left) in [
        ("postype = p1", "postype = p1", false),
        ("postype = p1", "postype = p1\nfacing = -1", true),
        ("postype = p1", "postype = p2", true),
        ("postype = p1", "postype = p2\nfacing = -1", false),
        ("postype = p1\nfacing = -1", "postype = p1", true),
        ("postype = p1\nfacing = -1", "postype = p1\nfacing = 1", true),
        ("postype = p1\nfacing = -1", "postype = p1\nfacing = -1", true),
        ("postype = p2", "postype = p1\nfacing = 1", false),
        ("postype = p2", "postype = p1\nfacing = -1", false),
        ("postype = p2", "postype = p2\nfacing = -1", true),
    ] {
        assert_eq!(flipped(made, changes), looks_left, "made {made:?}, then {changes:?}");
    }
    let upside_down = |made: &str, changes: &str| explods_then_modified(&[made], changes).1.explods[0].upside_down;
    assert!(upside_down("", "postype = p1\nvfacing = -1"));
    assert!(upside_down("vfacing = -1", "postype = p1\nvfacing = 1"));
}

/// `ModifyExplod`'s `remappal` draws palette 1,1 of an explod that has its own palette in the one
/// it names, and -1 draws it as itself again. One that follows its player's palettes goes on doing
/// so. Follows Ikemen-GO.
#[test]
fn modify_explod_remaps_the_palette_of_an_explod_with_its_own() {
    let palette = |item| mugen_sprites::PaletteId::new(1, item);
    let remaps = |made: &str, changes: &str| explods_then_modified(&[made], changes).1.explods[0].kept_remaps;
    for (made, changes, first, second) in [
        ("ownpal = 1", "", 1, 2),
        ("ownpal = 1", "remappal = 1, 3", 3, 2),
        ("ownpal = 1\nremappal = 1, 7", "", 7, 7),
        ("ownpal = 1\nremappal = 1, 7", "remappal = 1, 3", 3, 7),
        ("ownpal = 1\nremappal = 1, 7", "remappal = -1, 0", 1, 7),
        ("ownpal = 1", "remappal = 1, -3", 1, 2),
    ] {
        let kept = remaps(made, changes).expect("its own");
        assert_eq!(
            (kept.palette_for(palette(1)), kept.palette_for(palette(2))),
            (palette(first), palette(second)),
            "made {made:?}, then {changes:?}"
        );
    }
    assert_eq!(remaps("ownpal = 0", "remappal = 1, 3"), None, "its player's palettes");
    assert_eq!(
        remaps("ownpal = 0", "ownpal = 1\nremappal = 1, 3"),
        None,
        "`ownpal` isn't modified"
    );
}

/// `ModifyExplod` with `postype` and no `bindtime` keeps the bind time an explod has left, and
/// gives a tick to one that has none: one bound for ever goes on following its player from its new
/// place. Follows Ikemen-GO.
#[test]
fn modify_explod_with_a_postype_keeps_the_bind_time_left() {
    const MOVES_TO: &str = "postype = p1\npos = 0, -80";
    for (made, changes, left) in [
        ("bindtime = -1", MOVES_TO, -1),
        // Of 10, two ticks are gone once the tick of the change has run.
        ("bindtime = 10", MOVES_TO, 8),
        // A bind that had run out gets one tick, which the tick of the change takes.
        ("bindtime = 1", MOVES_TO, 0),
        ("bindtime = -1", "postype = p1\npos = 0, -80\nbindtime = 5", 4),
        ("bindtime = -1", "postype = p1\npos = 0, -80\nbindtime = 0", 0),
    ] {
        let (fight, mut state) = explods_then_modified(&[&format!("postype = p1\n{made}")], changes);
        assert_eq!(state.explods[0].bind_time, left, "made {made:?}, then {changes:?}");
        let player = state.players[0].position;
        let placed = state.explods[0].position;
        assert_eq!((placed.x, placed.y), (player.x, player.y - 80.0));
        state.players[0].position.x += 20.0;
        state.tick(&fight.data(), NOTHING);
        let followed = state.explods[0].position.x - placed.x;
        let expected = if left == 0 { 0.0 } else { 20.0 };
        assert_eq!(followed, expected, "made {made:?}, then {changes:?}");
    }
}

/// An explod put on the stage where it follows nobody, with no `bindtime` written, stays there
/// while the bind time it had left lasts, and its velocity moves it after that. On the screen
/// nothing holds it. Follows Ikemen-GO.
#[test]
fn modify_explod_to_a_place_that_follows_nobody_holds_the_explod_for_its_bind_time_left() {
    let moves = |bind_time: i32, changes: &str| {
        let (fight, mut state) = explods_then_modified(&[&format!("postype = p1\nbindtime = {bind_time}")], changes);
        let placed = state.explods[0].position.x;
        state.tick(&fight.data(), NOTHING);
        state.explods[0].position.x - placed
    };
    assert_eq!(moves(-1, "postype = none\nvel = 3, 0"), 0.0);
    assert_eq!(moves(1, "postype = none\nvel = 3, 0"), 3.0, "its bind is over");
    assert_eq!(moves(-1, "postype = none\nvel = 3, 0\nbindtime = 0"), 3.0, "let go");
    assert_eq!(moves(-1, "postype = p1\nvel = 3, 0"), 0.0);
    assert_eq!(moves(-1, "postype = left\nvel = 3, 0"), 3.0, "on the screen");
}
