//! Projectiles on state code written here: what they hit, what they tell whom fired them, how
//! two meet, and how they end.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{AfterImage, FightState, ProjectileContactKind, ProjectilePhase, RoundPhase};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

use synthetic_fight::{character_with, Fight, ACTIONS, NOTHING};

/// Longer than anything here takes.
const PATIENCE: usize = 600;

/// Fires one projectile once the fight starts, forward at 4 a tick, at chest height, and keeps
/// in `var(1)` that it hit and in `var(2)` that a projectile of its was cancelled.
fn fires(extra: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, fire]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 7
projanim = 500
projhitanim = 501
velocity = 4, 0
offset = 20, -30
attr = S, NP
damage = 50
pausetime = 0, 10
{extra}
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
[State -1, cancelled]
type = VarSet
trigger1 = ProjCancelTime(0) = 0
v = 2
value = 1
"
    )
}

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// After a `RemapPal` of 1,1 to 1,3, fires two projectiles that stay where they are: `projid = 1`
/// with its own palette, `projid = 2` without. The tick after, remaps 1,1 to 1,5.
const REMAPS_AROUND_PROJECTILES: &str = "\
[Statedef -1]
[State -1, first remap]
type = RemapPal
trigger1 = RoundState = 2 && Var(0) = 0
source = 1, 1
dest = 1, 3
[State -1, own]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 1
projanim = 500
ownpal = 1
[State -1, shared]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 2
projanim = 500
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

/// Follows Ikemen-GO: a projectile with its own palette copies its owner's remaps as it is
/// fired, and later remaps of its owner don't reach it.
#[test]
fn a_projectile_with_its_own_palette_keeps_the_remaps_it_was_fired_with() {
    let fight = Fight::new(REMAPS_AROUND_PROJECTILES, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "remapped twice", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 2
    });
    let palette = |item| mugen_sprites::PaletteId::new(1, item);
    let player = &state.players[0];
    assert_eq!(player.palette_remaps.palette_for(palette(1)), palette(5));
    let projectile = |id| {
        player
            .projectiles
            .iter()
            .find(|projectile| projectile.id == id)
            .expect("fired")
    };
    let own = projectile(1).kept_remaps.expect("its own copy");
    assert_eq!(own.palette_for(palette(1)), palette(3), "as its owner was");
    assert!(projectile(2).kept_remaps.is_none(), "the owner's remaps, as they are");
}

#[test]
fn a_projectile_hits_and_tells_its_player_but_gives_it_no_move_hit() {
    let fight = Fight::new(&fires(""), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    assert_eq!(state.players[0].cells[cell::PROJECTILE_COUNT], 1);
    let start = state.players[0].projectiles[0].position.x;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].projectiles[0].position.x, start + 4.0);
    assert!(!state.players[0].projectiles[0].touched, "it has touched nobody yet");
    fight.until(&mut state, PATIENCE, "hit", |state| state.players[1].life() < 1000);
    assert_eq!(state.players[1].life(), 950);
    let projectile = state.players[0].projectiles[0];
    assert_eq!(projectile.phase, ProjectilePhase::Hit);
    assert!(projectile.touched, "it is seen to have touched on the tick it hits");
    assert_eq!(
        state.players[0].cells[cell::PROJECTILE_COUNT],
        0,
        "only those moving count"
    );
    assert_eq!(state.players[0].cells[cell::MOVE_HIT], 0);
    assert_eq!(
        state.players[0].projectile_contact.kind,
        Some(ProjectileContactKind::Hit)
    );
    assert_eq!(state.players[0].projectile_contact.id, 7);
    // `ProjHit` is true on the tick after the hit.
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 1], 1);
    // Its last action plays 4 ticks, then it is gone.
    fight.until(&mut state, PATIENCE, "gone", |state| {
        state.players[0].projectiles.is_empty()
    });
}

/// A projectile's hit that knocks out leaves for `GetHitVar(damage)` the life that was left, as a
/// player's hit does.
#[test]
fn a_projectiles_knockout_leaves_the_life_it_took_for_get_hit_var_damage() {
    const LIFE_LEFT: i32 = 1;
    let reads = "\
[Statedef 5000]
type = S
movetype = H
[State 5000, read]
type = VarSet
trigger1 = 1
persistent = 0
v = 1
value = GetHitVar(damage)
";
    let fight = Fight::new(&fires(""), reads);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    state.players[1].cells[cell::LIFE] = LIFE_LEFT;
    fight.until(&mut state, PATIENCE, "read", |state| {
        state.players[1].cells[cell::FIRST_VARIABLE + 1] != 0
    });
    assert_eq!(state.players[1].cells[cell::FIRST_VARIABLE + 1], LIFE_LEFT);
    assert_eq!(state.players[1].cells[cell::ALIVE], 0, "knocked out");
}

/// The state the second side's player goes to when its attack cancels a projectile.
const STRUCK: i32 = 700;

/// Stands, once the fight starts, in an attack with hitflag `P` whose box reaches 60 in front of
/// it, and goes to [`STRUCK`] by its `p1stateno`.
const STRIKES_PROJECTILES: &str = "\
[Statedef -1]
[State -1, strike]
type = ChangeState
trigger1 = RoundState = 2 && StateNo = 0
value = 600
[Statedef 600]
type = S
movetype = A
physics = S
anim = 600
ctrl = 0
[State 600, strike]
type = HitDef
trigger1 = Time = 0
attr = S, NA
hitflag = MAFP
damage = 10
p1stateno = 700
[Statedef 700]
type = S
movetype = I
physics = S
anim = 0
ctrl = 0
[State 700, 1]
type = Null
trigger1 = 0
";

/// The action of [`STRIKES_PROJECTILES`]'s attack.
const STRIKE_ACTION: &str = "
[Begin Action 600]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -60, 60, 0
0,0, 0,0, -1
";

/// An attack with hitflag `P` whose box touches a projectile cancels it, whatever hits it has
/// left: the projectile ends as one another projectile cancelled, and its player is told so and
/// not of a hit. The attacker takes its `p1stateno`, and has no contact. Follows Ikemen-GO.
#[test]
fn an_attack_that_hits_projectiles_cancels_one_it_touches() {
    let mut fight = Fight::new(&fires("projcancelanim = 501\nprojhits = 2"), STANDS);
    fight.second = character_with("", STRIKES_PROJECTILES, &format!("{ACTIONS}{STRIKE_ACTION}"));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "struck", |state| {
        state.players[0]
            .projectiles
            .first()
            .is_some_and(|projectile| projectile.phase != ProjectilePhase::Live)
    });
    assert_eq!(state.players[0].projectiles[0].phase, ProjectilePhase::Cancelled);
    assert_eq!(
        state.players[0].projectile_contact.kind,
        Some(ProjectileContactKind::Cancelled)
    );
    assert_eq!(state.players[0].projectile_contact.id, 7);
    assert_eq!(state.players[1].state_number(), STRUCK);
    assert_eq!(state.players[1].cells[cell::MOVE_CONTACT], 0);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        state.players[0].cells[cell::FIRST_VARIABLE + 2],
        1,
        "ProjCancelTime(0) = 0"
    );
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 1], 0, "no ProjHit");
    assert_eq!(state.players[0].life(), 1000);
    assert_eq!(state.players[1].life(), 1000);
}

#[test]
fn projectiles_of_equal_priority_cancel_each_other() {
    let fight = Fight::new(&fires(""), &fires(""));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "cancelled", |state| {
        state.players[0]
            .projectiles
            .first()
            .is_some_and(|projectile| projectile.phase == ProjectilePhase::Cancelled)
    });
    assert_eq!(state.players[1].projectiles[0].phase, ProjectilePhase::Cancelled);
    assert_eq!(
        state.players[0].projectile_contact.kind,
        Some(ProjectileContactKind::Cancelled)
    );
    assert_eq!(state.players[0].projectile_contact.id, 7);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 2], 1);
    assert_eq!(state.players[1].life(), 1000);
    assert_eq!(state.players[0].life(), 1000);
}

#[test]
fn a_stronger_projectile_wins_and_loses_a_priority() {
    let fight = Fight::new(&fires("projpriority = 3\nprojhits = 2"), &fires(""));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "clashed", |state| {
        state.players[1]
            .projectiles
            .first()
            .is_some_and(|projectile| projectile.phase == ProjectilePhase::Cancelled)
    });
    let winner = state.players[0].projectiles[0];
    assert_eq!(winner.phase, ProjectilePhase::Live);
    assert_eq!((winner.priority, winner.hits), (2, 2));
    // It stands still for its pause, then goes on and hits.
    fight.until(&mut state, PATIENCE, "hit", |state| state.players[1].life() < 1000);
}

#[test]
fn a_projectile_going_away_is_removed_off_the_screen() {
    let fight = Fight::new(
        &fires("projremanim = 501").replace("velocity = 4, 0", "velocity = -6, 0"),
        STANDS,
    );
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    fight.until(&mut state, PATIENCE, "removed", |state| {
        state.players[0].projectiles[0].phase == ProjectilePhase::Removing
    });
    let x = state.players[0].projectiles[0].position.x;
    let screen_left = state.camera.position().x - 160.0;
    assert!(
        x < screen_left - 40.0,
        "{x} is past 40 off the screen's left at {screen_left}"
    );
    fight.until(&mut state, PATIENCE, "gone", |state| {
        state.players[0].projectiles.is_empty()
    });
    assert_eq!(state.players[1].life(), 1000);
}

/// The synthetic fight's `boundleft` and `boundright`.
const BOUND_LEFT: i32 = -100;
const BOUND_RIGHT: i32 = 100;
/// The `projstagebound` of the projectile that flies to the stage's wall.
const STAGE_BOUND: f64 = 40.0;
/// How fast it flies backwards, toward its player's own wall, in game units a tick.
const WALL_SPEED: f64 = 6.0;
const FIRST_SIDE: usize = 0;
const SECOND_SIDE: usize = 1;

/// The synthetic fight's stage, zooming out as far as `zoom_out`.
fn stage_zooming_out_to(zoom_out: f64) -> StageDefinition {
    let text = format!(
        "\
[Info]
name = \"Zooming\"
[Camera]
boundleft = {BOUND_LEFT}
boundright = {BOUND_RIGHT}
zoomout = {zoom_out}
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
"
    );
    StageDefinition::from_text("zooming.def", &TextFile::parse(&text), mugen_text::NO_LANGUAGE)
}

/// Where a projectile flying past the stage's wall is removed.
struct Removal {
    /// The projectile's stage bound on the side it flew to.
    bound: f64,
    /// Where it was on the tick it was removed.
    x: f64,
}

/// A projectile of the player on `side` flying backwards to that side's wall, with the stage
/// bound and no edge bound to speak of, on a stage that zooms out to `zoom_out`: the first
/// side's goes left, the second's right, and nobody stands in their way.
fn removed_past_the_stage_wall(side: usize, zoom_out: f64) -> Removal {
    let fires_backwards = fires(&format!(
        "projstagebound = {STAGE_BOUND}\nprojedgebound = 100000\nprojremanim = 501"
    ))
    .replace("velocity = 4, 0", &format!("velocity = {}, 0", -WALL_SPEED));
    let mut fight = if side == FIRST_SIDE {
        Fight::new(&fires_backwards, STANDS)
    } else {
        Fight::new(STANDS, &fires_backwards)
    };
    fight.stage = stage_zooming_out_to(zoom_out);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[side].projectiles.is_empty()
    });
    fight.until(&mut state, PATIENCE, "removed", |state| {
        state.players[side].projectiles[0].phase == ProjectilePhase::Removing
    });
    let projectile = state.players[side].projectiles[0];
    Removal {
        bound: if side == FIRST_SIDE {
            projectile.bounds.stage_left
        } else {
            projectile.bounds.stage_right
        },
        x: projectile.position.x,
    }
}

#[test]
fn the_stage_bound_counts_from_the_stage_wall_at_the_stages_zoomout() {
    // The wall is half of what the screen shows at the stage's `zoomout` left of `boundleft`,
    // 160 at 1 and 320 at a half.
    for (zoom_out, wall) in [(1.0, -260.0), (0.5, -420.0)] {
        let removal = removed_past_the_stage_wall(FIRST_SIDE, zoom_out);
        assert_eq!(removal.bound, wall - STAGE_BOUND, "zoomout {zoom_out}");
        assert!(
            removal.x < removal.bound && removal.x >= removal.bound - WALL_SPEED,
            "zoomout {zoom_out}: removed at {}, not on the first tick past {}",
            removal.x,
            removal.bound
        );
    }
    // The right is the left's mirror.
    for (zoom_out, wall) in [(1.0, 260.0), (0.5, 420.0)] {
        let removal = removed_past_the_stage_wall(SECOND_SIDE, zoom_out);
        assert_eq!(removal.bound, wall + STAGE_BOUND, "zoomout {zoom_out}");
        assert!(
            removal.x > removal.bound && removal.x <= removal.bound + WALL_SPEED,
            "zoomout {zoom_out}: removed at {}, not on the first tick past {}",
            removal.x,
            removal.bound
        );
    }
}

#[test]
fn a_projectile_ends_at_its_time() {
    let fight = Fight::new(
        &fires("projremovetime = 3").replace("velocity = 4, 0", "velocity = 0, 0"),
        STANDS,
    );
    let mut state = fight.start();
    let fired = fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    let ended = fight.until(&mut state, PATIENCE, "ended", |state| {
        state.players[0]
            .projectiles
            .first()
            .is_none_or(|projectile| !projectile.is_live())
    });
    // The tick it is fired, and three more.
    assert_eq!(ended, 3, "fired on tick {fired}");
}

/// Fires, once the fight starts, a projectile with `projid = 1` that soon ends and one with
/// `projid = 2` that stays, and a third with `projid = 3` that stays once `var(6)` is 1. None of
/// them moves.
const FIRES_THREE: &str = "\
[Statedef -1]
[State -1, ends]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 1
projanim = 500
projremovetime = 2
offset = 20, -30
attr = S, NP
damage = 50
[State -1, stays]
type = Projectile
trigger1 = RoundState = 2 && Var(0) = 0
projid = 2
projanim = 500
offset = 20, -30
attr = S, NP
damage = 50
[State -1, fired]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
[State -1, later]
type = Projectile
trigger1 = Var(6) = 1
projid = 3
projanim = 500
offset = 20, -30
attr = S, NP
damage = 50
[State -1, fired later]
type = VarSet
trigger1 = Var(6) = 1
v = 6
value = 2
";

/// A projectile fired after an earlier one ended goes after those still there, so a player's
/// projectiles keep the order they were fired in. Follows Ikemen-GO.
#[test]
fn a_projectile_fired_after_an_earlier_one_ended_goes_after_the_others() {
    let fight = Fight::new(FIRES_THREE, STANDS);
    let mut state = fight.start();
    let ids = |state: &FightState| {
        state.players[0]
            .projectiles
            .iter()
            .map(|projectile| projectile.id)
            .collect::<Vec<_>>()
    };
    fight.until(&mut state, PATIENCE, "fired", |state| {
        state.players[0].projectiles.len() == 2
    });
    assert_eq!(ids(&state), [1, 2]);
    fight.until(&mut state, PATIENCE, "the first gone", |state| {
        state.players[0].projectiles.len() == 1
    });
    state.players[0].cells[cell::FIRST_VARIABLE + 6] = 1;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(ids(&state), [2, 3]);
}

#[test]
fn a_replay_from_a_save_in_flight_gives_the_same_states() {
    let fight = Fight::new(&fires("projhits = 3\nprojmisstime = 4"), &fires("projpriority = 0"));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    assert_eq!(state.round.phase(), RoundPhase::Fight);
    let mut saved = state.clone();
    let mut first_run = Vec::new();
    for _ in 0..120 {
        state.tick(&fight.data(), NOTHING);
        first_run.push(state.clone());
    }
    state.clone_from(&saved);
    for (tick, expected) in first_run.iter().enumerate() {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(&state, expected, "tick {tick}");
    }
    saved.clone_from(&state);
    assert_eq!(saved, state);
    assert!(state.players[1].life() < 1000, "it hit");
}

#[test]
fn a_guarded_projectile_says_so_and_its_triggers_count_by_id() {
    let guards = fires("guardflag = MA\n[State -1, by id]\ntype = VarSet\ntrigger1 = 1\nv = 3\nvalue = NumProjID(7)\n[State -1, guarded]\ntype = VarSet\ntrigger1 = ProjGuarded7 = 1\nv = 4\nvalue = ProjContactTime(7) + 1");
    let fight = Fight::new(&guards, STANDS);
    let mut state = fight.start();
    // The second side faces left, so holding right is holding back.
    let back = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)];
    let mut fired = false;
    for _ in 0..PATIENCE {
        state.tick(&fight.data(), back);
        fired |= state.players[0].cells[cell::FIRST_VARIABLE + 3] == 1;
        if state.players[0].projectile_contact.kind.is_some() {
            break;
        }
    }
    assert!(fired, "NumProjID(7) counted it");
    assert_eq!(
        state.players[0].projectile_contact.kind,
        Some(ProjectileContactKind::Guarded)
    );
    assert!(
        state.players[0].projectiles.iter().any(|projectile| projectile.touched),
        "a guarded one has touched too"
    );
    state.tick(&fight.data(), back);
    assert_eq!(
        state.players[0].cells[cell::FIRST_VARIABLE + 4],
        1,
        "ProjGuarded, at time 0"
    );
    assert_eq!(state.players[1].life(), 1000, "no guard damage was written");
}

/// The ID of the explod [`GLOWS`] makes that goes when its player is hit, and of the one that
/// doesn't.
const AURA: i32 = 1201;
const KEPT: i32 = 1202;

/// Makes, once the fight starts, an explod that goes when its player is hit and one that doesn't.
const GLOWS: &str = "\
[Statedef -1]
[State -1, glow]
type = Explod
trigger1 = RoundState = 2 && !Var(9)
anim = 0
id = 1201
removetime = -1
removeongethit = 1
[State -1, kept]
type = Explod
trigger1 = RoundState = 2 && !Var(9)
anim = 0
id = 1202
removetime = -1
removeongethit = 0
[State -1, made]
type = VarSet
trigger1 = RoundState = 2
v = 9
value = 1
";

/// The state of the first side's that its projectile of no type gives the player it reaches.
const GIVEN: i32 = 800;
const GIVEN_STATE: &str = "
[Statedef 800]
type = S
movetype = H
physics = N
ctrl = 0
[State 800, 1]
type = Null
trigger1 = 0
";

/// How many explods with `id` the player in `slot` shows.
fn explods_of(state: &FightState, slot: usize, id: i32) -> usize {
    state
        .explods
        .iter()
        .filter(|explod| explod.owner == Some(slot) && explod.id == id)
        .count()
}

/// A projectile of no type is no hit for the player it reaches, which keeps the explods a hit
/// would remove even when the projectile gives it a state. For its own player it shows its spark,
/// but gives no power and counts no combo. Follows Ikemen-GO.
#[test]
fn a_projectile_of_no_type_gives_its_state_but_is_no_hit() {
    let fires_no_type = fires(&format!(
        "ground.type = none\nair.type = none\nsparkno = S0\ngetpower = 100\np2stateno = {GIVEN}\np2getp1state = 1"
    ));
    let fight = Fight::new(&format!("{fires_no_type}{GIVEN_STATE}"), GLOWS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "made", |state| explods_of(state, 1, AURA) == 1);
    fight.until(&mut state, PATIENCE, "given its state", |state| {
        state.players[1].state_number() == GIVEN
    });
    assert_eq!(state.players[1].state_owner, 0, "in the first side's states");
    assert!(
        state.explods.iter().any(|explod| explod.owner.is_none()),
        "its spark shows"
    );
    assert_eq!(state.players[0].power(), 0, "no power");
    assert_eq!(state.combo_hits[0].added, 0, "no combo");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(explods_of(&state, 1, AURA), 1, "`removeongethit = 1` stays");
    assert_eq!(explods_of(&state, 1, KEPT), 1);
}

/// How a projectile of [`lands_once`] flies, in game units a tick, and how it ends.
const FLIGHT_SPEED: f64 = 4.0;
const ENDING_SPEED: f64 = 1.0;
/// The actions it flies and ends with, and the ticks the last one lasts.
const FLYING_ACTION: i32 = 500;
const HIT_ACTION: i32 = 501;
const HIT_ACTION_TICKS: usize = 4;

/// [`fires`] with `pausetime` and `guard.pausetime` of `pause`, a `remvelocity` and `extra`.
fn fires_pausing(pause: i32, extra: &str) -> String {
    fires(&format!(
        "remvelocity = {ENDING_SPEED}, 0\nguardflag = MA\nguard.pausetime = {pause}, 10\n{extra}"
    ))
    .replace("pausetime = 0, 10", &format!("pausetime = {pause}, 10"))
}

/// A projectile on one tick: the action it plays, how far it went on the tick, and what it has
/// left.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Seen {
    action: i32,
    moved: f64,
    hits: i32,
    /// Ticks since its owner's last contact, as `ProjContactTime` reads them.
    contact_time: i32,
}

/// Where the first side's only projectile is, if it is there.
fn projectile_x(state: &FightState) -> Option<f64> {
    state.players[0]
        .projectiles
        .first()
        .map(|projectile| projectile.position.x)
}

/// The first side's projectile on the tick it lands and on each of the `ticks` after it, `None`
/// once it has gone. Then the same again from a save of the tick before it lands, into a fresh
/// copy and into one that has fought on, which must give the same states.
fn seen_from_its_contact(fight: &Fight, buttons: [ButtonSet; 2], ticks: usize) -> Vec<Option<Seen>> {
    let data = fight.data();
    let mut state = fight.start();
    let mut before = state.clone();
    for _ in 0..PATIENCE {
        before.clone_from(&state);
        state.tick(&data, buttons);
        if state.players[0].projectile_contact.kind.is_some() {
            break;
        }
    }
    assert!(state.players[0].projectile_contact.kind.is_some(), "never landed");
    let seen = |state: &FightState, from: Option<f64>| {
        let player = &state.players[0];
        player.projectiles.first().map(|projectile| Seen {
            action: data.characters[0].animations.at(projectile.animation_index).number,
            moved: projectile.position.x - from.expect("where it was"),
            hits: projectile.hits,
            contact_time: player.projectile_contact.time,
        })
    };
    let mut shown = vec![seen(&state, projectile_x(&before))];
    let mut states = vec![state.clone()];
    for _ in 0..ticks {
        let from = projectile_x(&state);
        state.tick(&data, buttons);
        shown.push(seen(&state, from));
        states.push(state.clone());
    }
    for mut replayed in [before.clone(), state.clone()] {
        replayed.clone_from(&before);
        for expected in &states {
            replayed.tick(&data, buttons);
            assert_eq!(&replayed, expected);
            assert_eq!(replayed.digest(), expected.digest());
        }
    }
    shown
}

/// The second side faces left, so holding right is holding back.
const HOLDS_BACK: [ButtonSet; 2] = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)];

/// A projectile with hits left stands still for as many ticks as its `pausetime` says from the one
/// after it lands, hit or guarded, and goes on as it flew. Follows Ikemen-GO.
#[test]
fn a_projectile_that_outlives_its_hit_stands_still_for_its_pause_and_flies_on() {
    for buttons in [NOTHING, HOLDS_BACK] {
        for pause in [0, 1, 3] {
            let fight = Fight::new(&fires_pausing(pause, "projhits = 3\nprojmisstime = 90"), STANDS);
            let ticks = pause as usize + 3;
            for (after, seen) in seen_from_its_contact(&fight, buttons, ticks).iter().enumerate() {
                let still = (1..=pause as usize).contains(&after);
                let expected = Seen {
                    action: FLYING_ACTION,
                    moved: if still { 0.0 } else { FLIGHT_SPEED },
                    hits: 2,
                    contact_time: after as i32,
                };
                assert_eq!(*seen, Some(expected), "pausetime = {pause}, {after} after it lands");
            }
        }
    }
}

/// The action of [`flies_changing`]: `elements` elements of [`ELEMENT_TICKS`] ticks each, with the
/// boxes of the action 500.
fn changing_action(number: i32, elements: usize) -> String {
    let element = format!("0,0, 0,0, {ELEMENT_TICKS}\n");
    format!(
        "[Begin Action {number}]\nClsn2Default: 1\n Clsn2[0] = -6, -6, 6, 6\nClsn1Default: 1\n Clsn1[0] = -6, -6, 6, 6\n{}",
        element.repeat(elements)
    )
}

const ELEMENT_TICKS: usize = 3;
/// The actions of [`flies_changing`], flying and as it ends after its remove time.
const CHANGING_ACTION: i32 = 502;
const CHANGING_ENDING: i32 = 503;

/// A fight whose first side fires a projectile that outlives its hit, with a hit pause of `pause`
/// and an action of `elements` elements, and then as many for its ending.
fn flies_changing(pause: i32, elements: usize, extra: &str) -> Fight {
    let extra = format!("projhits = 3\nprojmisstime = 90\nprojremanim = {CHANGING_ENDING}\n{extra}");
    let states = fires_pausing(pause, &extra).replace("projanim = 500", &format!("projanim = {CHANGING_ACTION}"));
    let actions = [
        ACTIONS,
        &changing_action(CHANGING_ACTION, elements),
        &changing_action(CHANGING_ENDING, elements),
    ];
    let mut fight = Fight::new("", STANDS);
    fight.first = character_with("", &states, &actions.concat());
    fight
}

/// The first side's projectile on one tick.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Flown {
    phase: ProjectilePhase,
    element: usize,
    moved: f64,
    hits: i32,
    after_image: Option<AfterImage>,
}

/// The first side's projectile on each of `ticks` ticks, from the one it is fired on, `None` once
/// it has gone, and which of them it landed on. Every save on the way goes on the same.
fn flown(fight: &Fight, buttons: [ButtonSet; 2], ticks: usize) -> (Vec<Option<Flown>>, usize) {
    let data = fight.data();
    let mut state = fight.start();
    let mut before = state.clone();
    for _ in 0..PATIENCE {
        if !state.players[0].projectiles.is_empty() {
            break;
        }
        before.clone_from(&state);
        state.tick(&data, buttons);
    }
    let mut saves = vec![before];
    for _ in 1..ticks {
        saves.push(state.clone());
        state.tick(&data, buttons);
    }
    saves.push(state.clone());
    for from in 0..ticks {
        state.clone_from(&saves[from]);
        for expected in &saves[from + 1..] {
            state.tick(&data, buttons);
            assert!(state == *expected, "from a save after {from}");
            assert_eq!(state.digest(), expected.digest());
        }
    }
    let seen: Vec<_> = saves
        .windows(2)
        .map(|pair| {
            let projectile = pair[1].players[0].projectiles.first()?;
            Some(Flown {
                phase: projectile.phase,
                element: projectile.animation.element(),
                moved: projectile_x(&pair[0]).map_or(0.0, |from| projectile.position.x - from),
                hits: projectile.hits,
                after_image: pair[1].after_images.get(projectile.after_image).copied(),
            })
        })
        .collect();
    let landed = seen.iter().position(|seen| seen.is_some_and(|seen| seen.hits == 2));
    (seen, landed.expect("it lands"))
}

/// Ticks to see a projectile of [`flies_changing`] fly, land and fly on.
const FLIGHT_TICKS: usize = 60;

/// While a projectile stands still for its hit, hit or guarded, its action plays on as if it flew.
/// Authors found so (<https://w.atwiki.jp/mugencns/pages/257.html>), where Ikemen-GO holds the
/// action. Its after-image records nothing new until the pause's last tick, which follows
/// Ikemen-GO.
#[test]
fn a_projectiles_action_plays_on_while_it_stands_still_for_its_hit() {
    const ELEMENTS: usize = 4;
    for buttons in [NOTHING, HOLDS_BACK] {
        for pause in [0, 1, 3, 8, 20] {
            let fight = flies_changing(pause, ELEMENTS, "afterimage.time = -1\nafterimage.length = 6\n");
            let (seen, landed) = flown(&fight, buttons, FLIGHT_TICKS);
            let still = landed + 1..=landed + pause as usize;
            for (tick, seen) in seen.iter().enumerate().skip(1).take(landed + pause as usize + 8) {
                let seen = seen.expect("there");
                let about = format!("pausetime = {pause}, on {tick}, landed on {landed}");
                assert_eq!(seen.element, tick / ELEMENT_TICKS % ELEMENTS, "{about}");
                assert_eq!(seen.moved == 0.0, still.contains(&tick), "{about}");
            }
            let trail = |tick: usize| seen[tick].expect("there").after_image;
            for tick in landed..landed + pause as usize {
                assert!(
                    trail(tick) == trail(landed - 1),
                    "pausetime = {pause}, its after-image on {tick}"
                );
            }
            assert!(
                trail(landed + pause as usize) != trail(landed - 1),
                "pausetime = {pause}"
            );
        }
    }
}

/// On which of its ticks a projectile of `fight` starts ending, and on which it has gone.
fn ends_on(seen: &[Option<Flown>]) -> (Option<usize>, Option<usize>) {
    let ends = |seen: &Option<Flown>| seen.is_none_or(|seen| seen.phase != ProjectilePhase::Live);
    (seen.iter().position(ends), seen.iter().position(Option::is_none))
}

/// A projectile's remove time waits while it stands still for its hit. One that goes when its
/// action ends, flying with `projremovetime = -2` or ending already, loses no tick to the pause, but
/// when its action ends in it: then it stays until the pause is over, at the action's last element,
/// which is our own rule.
#[test]
fn a_projectile_whose_time_runs_out_in_its_hit_pause_goes_after_it() {
    const PAUSE: usize = 8;
    let long = 20;
    let (_, landed) = flown(&flies_changing(PAUSE as i32, long, ""), NOTHING, FLIGHT_TICKS);
    let pause_is_over = landed + PAUSE + 1;

    let timed = format!("projremovetime = {}", landed + 4);
    let (seen, _) = flown(&flies_changing(PAUSE as i32, long, &timed), NOTHING, FLIGHT_TICKS);
    assert_eq!(ends_on(&seen).0, Some(landed + 4 + PAUSE), "its time waits");

    for elements in [
        landed / ELEMENT_TICKS + 1,
        landed / ELEMENT_TICKS + 2,
        landed / ELEMENT_TICKS + 5,
    ] {
        let fight = flies_changing(PAUSE as i32, elements, "projremovetime = -2");
        let (seen, lands) = flown(&fight, NOTHING, FLIGHT_TICKS);
        assert_eq!(lands, landed);
        let action_ends = elements * ELEMENT_TICKS;
        let ends = action_ends.max(pause_is_over);
        assert_eq!(ends_on(&seen).0, Some(ends), "{elements} elements, landed on {landed}");
        for (tick, seen) in seen.iter().enumerate().take(ends).skip(action_ends) {
            let element = seen.expect("there").element;
            assert_eq!(element, elements - 1, "at its last element on {tick}");
        }
    }
}

/// One that lands while it ends, with hits left, plays its ending on through the pause too, and goes
/// after it.
#[test]
fn an_ending_projectile_that_lands_plays_its_ending_on_through_its_hit_pause() {
    const PAUSE: usize = 8;
    const STARTS_ENDING: usize = 4;
    let ending = format!("projremovetime = {STARTS_ENDING}");
    // As fast as it flew, to land as it did.
    let fight = |elements| {
        let mut fight = flies_changing(PAUSE as i32, elements, &ending);
        let states = fires_pausing(
            PAUSE as i32,
            &format!("projhits = 3\nprojmisstime = 90\nprojremanim = {CHANGING_ENDING}\n{ending}"),
        )
        .replace(
            &format!("remvelocity = {ENDING_SPEED}"),
            &format!("remvelocity = {FLIGHT_SPEED}"),
        );
        let actions = [ACTIONS, &changing_action(CHANGING_ENDING, elements)].concat();
        fight.first = character_with("", &states, &actions);
        fight
    };
    let (_, landed) = flown(&fight(20), NOTHING, FLIGHT_TICKS);
    assert!(landed > STARTS_ENDING + 1, "it lands as it ends: {landed}");
    let shortest = (landed - STARTS_ENDING) / ELEMENT_TICKS + 1;
    for elements in [shortest, shortest + 1, shortest + 5] {
        let (seen, _) = flown(&fight(elements), NOTHING, FLIGHT_TICKS);
        let action_ends = STARTS_ENDING + elements * ELEMENT_TICKS;
        let gone = action_ends.max(landed + PAUSE + 1);
        assert_eq!(ends_on(&seen), (Some(STARTS_ENDING), Some(gone)), "{elements} elements");
        for (tick, seen) in seen.iter().enumerate().take(gone).skip(STARTS_ENDING) {
            let element = ((tick - STARTS_ENDING) / ELEMENT_TICKS).min(elements - 1);
            assert_eq!(seen.expect("there").element, element, "{elements} elements, on {tick}");
        }
    }
}

/// A `Pause` or a `SuperPause` that holds a projectile holds its action too, in its hit pause as out
/// of it: both go on once the fight's pause is over. Follows Ikemen-GO.
#[test]
fn a_pause_holds_the_action_of_a_projectile_in_its_hit_pause() {
    const ELEMENTS: usize = 4;
    const PAUSE: usize = 8;
    const HELD: usize = 5;
    for kind in ["Pause", "SuperPause"] {
        let mut fight = flies_changing(PAUSE as i32, ELEMENTS, "");
        let states = fires_pausing(PAUSE as i32, "projhits = 3\nprojmisstime = 90")
            .replace("projanim = 500", &format!("projanim = {CHANGING_ACTION}"))
            + &format!("[State -1, pause]\ntype = {kind}\ntrigger1 = ProjContactTime(7) = 3\ntime = {HELD}\n");
        let actions = [ACTIONS, &changing_action(CHANGING_ACTION, ELEMENTS)].concat();
        fight.first = character_with("", &states, &actions);
        let (seen, landed) = flown(&fight, NOTHING, FLIGHT_TICKS);
        // Made on the third tick after the hit, in force from the next.
        let held = landed + 4..landed + 4 + HELD;
        let still = landed + 1..=landed + PAUSE + HELD;
        for (tick, seen) in seen.iter().enumerate().skip(1).take(landed + PAUSE + HELD + 4) {
            let seen = seen.expect("there");
            let steps = tick - tick.saturating_sub(held.start - 1).min(HELD);
            assert_eq!(
                seen.element,
                steps / ELEMENT_TICKS % ELEMENTS,
                "{kind}, on {tick}, landed on {landed}"
            );
            assert_eq!(
                seen.moved == 0.0,
                still.contains(&tick),
                "{kind}, on {tick}, landed on {landed}"
            );
        }
    }
}

/// A projectile waits its `projmisstime` after its pause before it hits again, and each hit
/// costs it one.
#[test]
fn a_projectile_hits_again_once_its_miss_time_is_over() {
    const PAUSE: usize = 2;
    const MISS_TIME: usize = 4;
    // Slow enough to go on reaching whom it hit.
    let slow = fires_pausing(PAUSE as i32, &format!("projhits = 3\nprojmisstime = {MISS_TIME}"))
        .replace("velocity = 4, 0", "velocity = 1, 0");
    let fight = Fight::new(&slow, STANDS);
    let hits: Vec<i32> = seen_from_its_contact(&fight, NOTHING, PAUSE + MISS_TIME + 1)
        .iter()
        .map(|seen| seen.expect("still there").hits)
        .collect();
    let again = hits.iter().position(|hits| *hits == 1);
    assert_eq!(again, Some(PAUSE + MISS_TIME), "{hits:?}");
}

/// A projectile with `projremovetime = 1` moves on one tick and ends on the next.
#[test]
fn a_projectile_with_a_remove_time_of_one_moves_once() {
    let fight = Fight::new(&fires_pausing(0, "projremovetime = 1\nprojremanim = 501"), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fired", |state| {
        !state.players[0].projectiles.is_empty()
    });
    let fired_at = state.players[0].position.x + 20.0;
    let projectile = state.players[0].projectiles[0];
    assert_eq!(projectile.phase, ProjectilePhase::Live);
    assert_eq!(projectile.position.x, fired_at + FLIGHT_SPEED);
    state.tick(&fight.data(), NOTHING);
    let projectile = state.players[0].projectiles[0];
    assert_eq!(projectile.phase, ProjectilePhase::Removing);
    assert_eq!(projectile.position.x, fired_at + FLIGHT_SPEED + ENDING_SPEED);
}

/// A player and a helper of its standing in the same place.
const STANDS_WITH_A_HELPER: &str = "\
[Statedef -1]
[State -1, helper]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0 && !IsHelper
stateno = 0
pos = 0, 0
";

/// A projectile hits no one while its player lies down, whatever it lies there for, and flies past.
/// Follows Ikemen-GO.
#[test]
fn a_projectile_hits_no_one_while_its_player_lies_down() {
    const FLIES_PAST: usize = 120;
    let life_after = |lies: &str| {
        let states = format!(
            "{}[State -1, lies]\ntype = StateTypeSet\ntrigger1 = RoundState = 2\n{lies}\n",
            fires("")
        );
        let fight = Fight::new(&states, STANDS);
        let mut state = fight.start();
        fight.until(&mut state, PATIENCE, "fired", |state| {
            !state.players[0].projectiles.is_empty()
        });
        for _ in 0..FLIES_PAST {
            state.tick(&fight.data(), NOTHING);
        }
        state.players[1].life()
    };
    assert_eq!(life_after("statetype = S"), 950, "standing, it hits");
    for lies in ["statetype = L", "statetype = L\nmovetype = H"] {
        assert_eq!(life_after(lies), 1000, "{lies}");
    }
}

/// A projectile that reaches two on one tick hits both, whatever its `pausetime`, and that costs
/// it one hit. Follows Ikemen-GO.
#[test]
fn a_projectile_that_reaches_two_on_one_tick_hits_both_for_one_hit() {
    for pause in [0, 3] {
        let fight = Fight::new(
            &fires_pausing(pause, "projhits = 3\nprojmisstime = 90"),
            STANDS_WITH_A_HELPER,
        );
        let mut state = fight.start();
        fight.until(&mut state, PATIENCE, "landed", |state| {
            state.players[0].projectile_contact.kind.is_some()
        });
        assert_eq!(state.players[0].projectiles[0].hits, 2);
        assert_eq!(state.players[0].projectiles[0].hit_pause, pause);
        // Life goes on the tick after.
        state.tick(&fight.data(), NOTHING);
        let hit = state
            .players
            .in_use()
            .filter(|slot| state.players[*slot].life() == 950)
            .count();
        assert_eq!(hit, 2, "the player and its helper");
    }
}

/// A projectile ended by its last hit has no pause, hit or guarded: on the tick after it lands it
/// plays its hit action and goes at its `remvelocity`, whatever its `pausetime`, as authors found:
/// <https://w.atwiki.jp/mugencns/pages/257.html>.
#[test]
fn a_projectile_ended_by_its_hit_plays_its_hit_action_on_the_next_tick() {
    for buttons in [NOTHING, HOLDS_BACK] {
        for pause in [0, 1, 3, 8] {
            let fight = Fight::new(&fires_pausing(pause, ""), STANDS);
            let seen = seen_from_its_contact(&fight, buttons, HIT_ACTION_TICKS + 1);
            for (after, seen) in seen.iter().enumerate() {
                let (action, moved) = match after {
                    0 => (FLYING_ACTION, FLIGHT_SPEED),
                    after if after <= HIT_ACTION_TICKS => (HIT_ACTION, ENDING_SPEED),
                    _ => {
                        assert_eq!(*seen, None, "pausetime = {pause}, its hit action over");
                        continue;
                    }
                };
                let expected = Seen {
                    action,
                    moved,
                    hits: 0,
                    contact_time: after as i32,
                };
                assert_eq!(*seen, Some(expected), "pausetime = {pause}, {after} after it lands");
            }
        }
    }
}

/// With `projhitanim = -1`, the default, a projectile ended by its hit is gone on the next tick,
/// whatever its `pausetime`.
#[test]
fn a_projectile_with_no_hit_action_is_gone_on_the_tick_after_its_hit() {
    for pause in [0, 3] {
        let no_action = fires_pausing(pause, "").replace("projhitanim = 501\n", "");
        let seen = seen_from_its_contact(&Fight::new(&no_action, STANDS), NOTHING, 1);
        assert!(seen[0].is_some(), "pausetime = {pause}: shown as it lands");
        assert_eq!(seen[1], None, "pausetime = {pause}");
    }
}

/// With no pause of its own, a projectile ended by its hit is still held by a `SuperPause`, like
/// any other with no `supermovetime`, and starts its hit action once that is over.
#[test]
fn a_super_pause_holds_a_projectile_ended_by_its_hit() {
    const SUPER_PAUSE_TIME: usize = 5;
    let pauses_as_it_lands = format!(
        "{}[State -1, pause]
type = SuperPause
trigger1 = ProjHit7 = 1
trigger1 = Var(8) = 0
anim = -1
time = {SUPER_PAUSE_TIME}
darken = 0
[State -1, paused]
type = VarSet
trigger1 = ProjHit7 = 1
v = 8
value = 1
",
        fires_pausing(3, "")
    );
    let seen = seen_from_its_contact(&Fight::new(&pauses_as_it_lands, STANDS), NOTHING, SUPER_PAUSE_TIME + 2);
    let moved: Vec<f64> = seen.iter().skip(1).map(|seen| seen.expect("there").moved).collect();
    // The pause starts on the tick after the hit, which the projectile still moves on.
    assert_eq!(moved[0], ENDING_SPEED);
    assert!(
        moved[1..SUPER_PAUSE_TIME].iter().all(|moved| *moved == 0.0),
        "held: {moved:?}"
    );
    assert_eq!(moved.last(), Some(&ENDING_SPEED), "{moved:?}");
}
