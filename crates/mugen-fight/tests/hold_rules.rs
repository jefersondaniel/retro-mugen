//! Who holds whom, where and for how long: `TargetBind`, `BindToTarget`, a hit's `snap`,
//! `BindToParent` and `BindToRoot`, how each ends, and what the one held reads of it. Every tick
//! of every fight here runs again from a save of the tick before.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{FightState, Player};
use mugen_geometry::GameVector;

use synthetic_fight::{character_with, Fight, NOTHING};

/// Longer than a round takes to reach its fight.
const PATIENCE: usize = 600;
/// The slots of the two root players and of the first two helpers made.
const FIRST: usize = 0;
const SECOND: usize = 1;
const HELPER: usize = 2;
const NEXT_HELPER: usize = 3;
/// Where the one held is put from its holder, far enough not to be pushed by it.
const OFFSET: (f64, f64) = (50.0, -20.0);
/// How far a holder walks on each tick: what it holds keeps its distance, and one let go doesn't.
const STEP: f64 = 2.0;
/// The states of `common1.cns` that a hit sends a player to, and one let go of by a holder that
/// was hit.
const HIT: i32 = 5000;
const LET_FALL: i32 = 5050;
const GUARDING: i32 = 130;

/// A body, and an attack that reaches the other side of the stage.
const FAR_REACHING: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -60, 300, 0
0,0, 0,0, -1
";

const OTHER_STATES: &str = "\
[Statedef 130]
type = S
[State 130, 1]
type = Null
trigger1 = 0
[Statedef 150]
type = S
movetype = H
[State 150, 1]
type = Null
trigger1 = 0
[Statedef 5050]
type = S
movetype = H
[State 5050, 1]
type = Null
trigger1 = 0
[Statedef 700]
type = S
[State 700, 1]
type = Null
trigger1 = 0
";

/// What one player does, as controllers with the ticks of its own each runs on, counted from 0:
/// the fight's second tick for a root player, as it enters state 0 after its negative states on the
/// first, and the one it is made on for a helper.
#[derive(Clone, Default)]
struct Script(String);

impl Script {
    /// One that walks [`STEP`] forward on every tick.
    fn walking() -> Self {
        Self::default().on("1", &format!("PosAdd\nx = {STEP}"))
    }

    /// `controller`, its type and then its parameters, on the ticks `when` is true of `Var(0)`.
    fn on(mut self, when: &str, controller: &str) -> Self {
        let (kind, parameters) = controller.split_once('\n').unwrap_or((controller, ""));
        self.0 += &format!("[State 1, a]\ntype = {kind}\ntrigger1 = Var(5) && ({when})\n{parameters}\n");
        self
    }

    fn at(self, tick: i32, controller: &str) -> Self {
        self.on(&format!("Var(0) = {tick}"), controller)
    }

    /// An attack that lands on `tick`, with `more` in its `HitDef`.
    fn attacks(self, tick: i32, more: &str) -> Self {
        self.at(tick, "StateTypeSet\nmovetype = A")
            .at(
                tick,
                &format!(
                    "HitDef\nattr = S, NA\nhitflag = MAFD\nguardflag = MA\npausetime = 0, 0\nsparkno = -1\n\
                     guard.sparkno = -1\nground.type = High\nground.hittime = 100\nid = 1\n{more}"
                ),
            )
            .at(tick + 1, "StateTypeSet\nmovetype = I")
    }

    /// Binds its targets to [`OFFSET`] for `time`, on `tick`.
    fn binds(self, tick: i32, time: i32) -> Self {
        self.at(tick, &target_bind(time))
    }

    fn makes_helper(self, tick: i32, state: i32, more: &str) -> Self {
        self.at(tick, &format!("Helper\nstateno = {state}\npostype = p1\n{more}"))
    }

    /// What it runs on each tick: what it reads of being bound, its controllers, its count. A
    /// root player's is in -2, which a `player` helper runs too, and which is not for it.
    fn code(&self, of_a_helper: bool) -> String {
        let (who, starts) = if of_a_helper {
            ("IsHelper", "!Var(5)")
        } else {
            ("!IsHelper", "!Var(5) && RoundState = 2")
        };
        let start = format!(
            "[State 1, from]\ntype = VarSet\ntrigger1 = {starts}\nv = 0\nvalue = -1\n\
             [State 1, start]\ntype = VarSet\ntrigger1 = {starts}\nv = 5\nvalue = 1\n"
        );
        // Counted first, as a change of state ends the list.
        let count = "[State 1, count]\ntype = VarAdd\ntrigger1 = Var(5)\nv = 0\nvalue = 1\n";
        let reads = "[State 1, bound]\ntype = VarSet\ntrigger1 = 1\nv = 3\nvalue = GetHitVar(IsBound)\n";
        let code = if of_a_helper {
            format!("{reads}{start}{count}{}", self.0)
        } else {
            format!("{reads}{count}{}{start}", self.0)
        };
        code.replace("\ntrigger1 = ", &format!("\ntriggerall = {who}\ntrigger1 = "))
    }
}

fn target_bind(time: i32) -> String {
    format!("TargetBind\ntime = {time}\npos = {}, {}", OFFSET.0, OFFSET.1)
}

/// A root player that follows `script`, with helpers that follow `helpers`, each by its state.
fn plays(script: &Script, helpers: &[(i32, &Script)]) -> String {
    let mut states = format!("[Statedef -2]\n{}{OTHER_STATES}", script.code(false));
    for (number, script) in helpers {
        states += &format!("[Statedef {number}]\ntype = S\nphysics = N\n{}", script.code(true));
    }
    states
}

/// `states` with `controllers` for its `player` helpers, each with the tick of the helper's own it
/// runs on, counted from 1, whatever state a hit puts it in: in -2, which such a helper runs too.
fn for_hit_helpers(states: &str, controllers: &[(i32, &str)]) -> String {
    let mut code = "[Statedef -2]\n\
                    [State -2, count]\ntype = VarAdd\ntrigger1 = IsHelper\nv = 6\nvalue = 1\n\
                    [State -2, bound]\ntype = VarSet\ntrigger1 = IsHelper\nv = 3\nvalue = GetHitVar(IsBound)\n"
        .to_string();
    for (tick, controller) in controllers {
        let (kind, parameters) = controller.split_once('\n').unwrap_or((controller, ""));
        code += &format!("[State -2, a]\ntype = {kind}\ntrigger1 = IsHelper && Var(6) = {tick}\n{parameters}\n");
    }
    states.replacen("[Statedef -2]\n", &code, 1)
}

/// A fight on one of its ticks, with a second state that each save is written over.
struct Scene {
    fight: Fight,
    state: FightState,
    over: FightState,
}

impl Scene {
    /// After tick 0.
    fn new(first: &str, second: &str) -> Self {
        let mut fight = Fight::new(first, second);
        fight.first = character_with("", first, FAR_REACHING);
        fight.second = character_with("", second, FAR_REACHING);
        let mut state = fight.start();
        fight.until(&mut state, PATIENCE, "fighting", |state| {
            let variables = &state.players[FIRST].cells[cell::FIRST_VARIABLE..];
            variables[5] == 1 && variables[0] == 0
        });
        let over = fight.start();
        Self { fight, state, over }
    }

    /// One tick, which a save of the last, copied anew and over another state, runs the same.
    fn tick(&mut self) {
        let mut anew = self.state.clone();
        self.over.clone_from(&self.state);
        for state in [&mut self.state, &mut anew, &mut self.over] {
            state.tick(&self.fight.data(), NOTHING);
        }
        assert!(anew == self.state && self.over == self.state, "from a save");
        assert_eq!(anew.digest(), self.state.digest(), "copied anew");
        assert_eq!(self.over.digest(), self.state.digest(), "copied over");
    }

    fn player(&self, slot: usize) -> &Player {
        &self.state.players[slot]
    }

    /// Where `held` is from `holder`.
    fn from(&self, holder: usize, held: usize) -> (f64, f64) {
        let GameVector { x, y } = self.player(held).position - self.player(holder).position;
        (x, y)
    }

    /// What the player in `slot` last read of `GetHitVar(IsBound)`.
    fn read_bound(&self, slot: usize) -> bool {
        self.player(slot).cells[cell::FIRST_VARIABLE + 3] != 0
    }

    /// `ticks` ticks of `holder` holding `held` at [`OFFSET`] or not, by where it is and by what
    /// it read: `H` for held, `-` for not.
    fn holds(&mut self, holder: usize, held: usize, ticks: usize) -> (String, String) {
        let mark = |held: bool| if held { 'H' } else { '-' };
        (0..ticks)
            .map(|_| {
                self.tick();
                (mark(self.from(holder, held) == OFFSET), mark(self.read_bound(held)))
            })
            .unzip()
    }
}

fn seen(place: &str, read: &str) -> (String, String) {
    (place.to_string(), read.to_string())
}

/// The first player holds the second as `script` says; its attack landed on tick 0.
fn first_holds(script: Script) -> Scene {
    Scene::new(&plays(&script.attacks(0, ""), &[]), &plays(&Script::default(), &[]))
}

/// A helper of the first player does, which runs after the one it holds.
fn helper_holds(script: Script) -> Scene {
    let makes = Script::default().makes_helper(0, 1000, "");
    let helper = script.attacks(0, "");
    Scene::new(&plays(&makes, &[(1000, &helper)]), &plays(&Script::default(), &[]))
}

/// `TargetBind` holds for `time` ticks, the one it runs on included, whether the holder runs
/// before its target or after it. One that runs first reads it on the tick after each.
#[test]
fn a_target_is_held_for_as_many_ticks_as_the_bind_says() {
    for (time, place, read, read_before) in [
        (1, "-H----", "-H----", "--H---"),
        (3, "-HHH--", "-HHH--", "--HHH-"),
        (-1, "-HHHHH", "-HHHHH", "--HHHH"),
    ] {
        let script = Script::walking().binds(2, time);
        assert_eq!(
            first_holds(script.clone()).holds(FIRST, SECOND, 6),
            seen(place, read),
            "{time}"
        );
        assert_eq!(
            helper_holds(script).holds(HELPER, SECOND, 6),
            seen(place, read_before),
            "{time}, by one that runs after it"
        );
    }
}

/// A throw that binds its target again on each tick holds it without a break, then misses one.
#[test]
fn a_bind_renewed_on_each_tick_never_lets_go_until_it_isnt() {
    let script = Script::walking().on("(Var(0) = [2, 5]) || Var(0) = 7", &target_bind(1));
    assert_eq!(
        first_holds(script.clone()).holds(FIRST, SECOND, 8),
        seen("-HHHH-H-", "-HHHH-H-")
    );
    assert_eq!(
        helper_holds(script).holds(HELPER, SECOND, 8),
        seen("-HHHH-H-", "--HHHH-H")
    );
}

/// The one held takes the holder's velocity and goes on with it from the first tick it isn't put in
/// place, whoever runs first.
#[test]
fn a_target_takes_its_holders_velocity() {
    let script = Script::default().at(1, "VelSet\nx = 3\ny = 0").binds(1, 2);
    for (mut scene, holder) in [(first_holds(script.clone()), FIRST), (helper_holds(script), HELPER)] {
        assert_eq!(scene.holds(holder, SECOND, 2).0, "HH");
        let let_go = scene.player(SECOND).position.x;
        for tick in 1..=3 {
            scene.tick();
            let moved = scene.player(SECOND).position.x - let_go;
            assert_eq!(moved, 3.0 * f64::from(tick), "holder {holder}");
        }
    }
}

/// `TargetBind` with `time = 0` lets go on that tick.
#[test]
fn a_bind_of_no_time_lets_go() {
    let script = Script::walking().binds(2, -1).binds(4, 0);
    assert_eq!(
        first_holds(script.clone()).holds(FIRST, SECOND, 5),
        seen("-HH--", "-HH--")
    );
    assert_eq!(helper_holds(script).holds(HELPER, SECOND, 5), seen("-HH--", "--HH-"));
}

/// A holder that turns takes its target round to its other side.
#[test]
fn a_target_goes_round_with_its_holder() {
    let script = Script::default().binds(1, -1).at(2, "Turn");
    let mut scene = first_holds(script);
    scene.tick();
    assert_eq!(scene.from(FIRST, SECOND), OFFSET);
    scene.tick();
    assert_eq!(scene.from(FIRST, SECOND), (-OFFSET.0, OFFSET.1));
}

/// `BindToTarget` moves its player to the target, then holds the target where it is from there.
/// With no `y` written the player keeps its height, and with `time = 0` it moves all the same.
#[test]
fn bind_to_target_moves_its_player_and_holds_the_target_from_there() {
    let moves = |parameters: &str| {
        let script = Script::walking().at(1, &format!("BindToTarget\n{parameters}"));
        let mut scene = first_holds(script);
        let before = scene.player(SECOND).position;
        scene.tick();
        let place = scene.from(FIRST, SECOND);
        let moved = scene.player(SECOND).position != before;
        scene.tick();
        (place, moved, scene.from(FIRST, SECOND))
    };
    // The target faces left, so in front of it is to its left.
    assert_eq!(
        moves("time = 2\npos = 50, -10"),
        ((50.0, 10.0), false, (50.0, 10.0)),
        "from its feet"
    );
    assert_eq!(
        moves("time = 0\npos = 50, -10"),
        ((50.0, 10.0), false, (48.0, 10.0)),
        "held for no time"
    );
    assert_eq!(
        moves("time = 2\npos = 50"),
        ((50.0, 0.0), false, (50.0, 0.0)),
        "its own height"
    );
}

/// Letting go of targets with `TargetDrop` ends the holds on them and leaves them as they are;
/// one kept is held on.
#[test]
fn target_drop_ends_the_holds_of_those_it_drops() {
    for (drop, place) in [("", "HH---"), ("excludeid = 1", "HHHHH"), ("excludeid = 2", "HH---")] {
        let script = Script::walking().binds(1, -1).at(3, &format!("TargetDrop\n{drop}"));
        let mut scene = first_holds(script);
        assert_eq!(scene.holds(FIRST, SECOND, 5), seen(place, place), "{drop}");
        assert_eq!(scene.player(SECOND).state_number(), HIT, "{drop}");
    }
}

/// The one held reads that it is bound from the controller on, before it is put in place, and that
/// it isn't from the one that lets it go on. A hit's `snap` is read from the tick after it lands.
#[test]
fn a_hold_is_read_as_soon_as_it_starts_or_ends() {
    let reads = |variable: i32| format!("VarSet\nv = {variable}\nvalue = 1 + (target, GetHitVar(IsBound))");
    for (lets_go, read_after) in [(target_bind(0), 1), (target_bind(-1), 2)] {
        let script = Script::default()
            .binds(2, -1)
            .at(2, &reads(7))
            .at(4, &lets_go)
            .at(4, &reads(8));
        let mut scene = first_holds(script);
        for _ in 0..5 {
            scene.tick();
        }
        let read = [7, 8].map(|variable| scene.player(FIRST).cells[cell::FIRST_VARIABLE + variable]);
        assert_eq!(read, [2, read_after]);
    }
    // Held by a helper, which runs after it.
    let makes = Script::default().makes_helper(0, 1000, "");
    let helper = Script::walking().attacks(0, "snap = 50, -20, 2").attacks(4, "");
    let mut scene = Scene::new(&plays(&makes, &[(1000, &helper)]), &plays(&Script::default(), &[]));
    assert_eq!(scene.holds(HELPER, SECOND, 5), seen("HH---", "HHH--"));
}

/// The holder's next hit ends a hold that has time left at once: as the next tick begins its target
/// is bound no more.
#[test]
fn one_hit_again_by_its_holder_is_bound_no_more_as_the_next_tick_begins() {
    let reads = "VarSet\nv = 7\nvalue = 1 + (target, GetHitVar(IsBound))";
    let mut scene = first_holds(Script::default().binds(1, -1).attacks(3, "").at(4, reads));
    for _ in 0..4 {
        scene.tick();
    }
    assert_eq!(scene.player(FIRST).cells[cell::FIRST_VARIABLE + 7], 1);
}

/// The first player hits a `player` helper of its own, which then binds itself to it for `time` and
/// stops being hit four ticks later.
fn bound_to_a_parent_that_hit_it(time: i32) -> Scene {
    let first = Script::walking()
        .attacks(1, "affectteam = F")
        .on("Var(0) >= 1", "VelSet\nx = 3\ny = 0")
        .makes_helper(0, 1000, "helpertype = player\npos = 60, 0");
    let first = for_hit_helpers(
        &plays(&first, &[(1000, &Script::default())]),
        &[
            (4, &format!("BindToParent\ntime = {time}\npos = 50, -20")),
            (8, "ChangeState\nvalue = 700"),
        ],
    );
    Scene::new(&first, &plays(&Script::default(), &[]))
}

/// A helper that its parent has as a target and that binds itself to it is held as its target: it
/// reads that it is bound, takes its parent's velocity, and is let go of once it stops being hit.
#[test]
fn a_helper_bound_to_a_parent_that_hit_it_is_held_as_its_target() {
    let mut scene = bound_to_a_parent_that_hit_it(-1);
    let (place, read): (String, String) = scene.holds(FIRST, HELPER, 9);
    assert_eq!((place.as_str(), read.as_str()), ("---HHHH--", "---HHHH--"));
    assert!(scene.player(FIRST).attack.targets.is_empty());
}

/// The tick such a helper binds itself on counts, though its parent has run by then and puts it in
/// place from the next one on only: it is there for a tick less than `time` says. Follows Ikemen-GO.
#[test]
fn the_tick_a_helper_binds_itself_to_a_parent_that_hit_it_counts() {
    for (time, place) in [(1, "------"), (3, "---HH-")] {
        assert_eq!(
            bound_to_a_parent_that_hit_it(time).holds(FIRST, HELPER, 6).0,
            place,
            "{time}"
        );
    }
}

/// The holder's next hit on its target ends the hold.
#[test]
fn a_new_hit_of_its_holder_ends_the_hold() {
    let script = Script::walking().binds(1, -1).attacks(3, "");
    let mut scene = first_holds(script);
    // Held on the tick the hit lands on, and no more.
    assert_eq!(scene.holds(FIRST, SECOND, 6).0, "HHH---");
    assert_eq!(scene.player(SECOND).state_number(), HIT);
}

/// A hit of someone else's leaves its holder holding it, and so does its holder's change of state.
#[test]
fn a_hit_by_another_or_a_change_of_state_doesnt_end_the_hold() {
    let helper = Script::default().attacks(3, "");
    let script = Script::walking()
        .attacks(0, "")
        .binds(1, -1)
        .makes_helper(0, 1000, "")
        .at(4, "ChangeState\nvalue = 700");
    let mut scene = Scene::new(&plays(&script, &[(1000, &helper)]), &plays(&Script::default(), &[]));
    assert_eq!(scene.holds(FIRST, SECOND, 6), seen("HHHHHH", "HHHHHH"));
    assert_eq!(scene.player(HELPER).attack.targets.len(), 1, "the helper hit it too");
    assert_eq!(scene.player(FIRST).state_number(), 700);
}

/// A holder that is hit lets whom it holds fall, and so does one that guards. Follows Ikemen-GO.
#[test]
fn a_holder_that_is_hit_or_guards_lets_its_target_fall() {
    for guards in [false, true] {
        let mut script = Script::walking().attacks(0, "").binds(1, -1);
        if guards {
            script = script.at(2, &format!("ChangeState\nvalue = {GUARDING}"));
        }
        // Made after the hit of tick 0, it hits the holder on the fight's tick 3.
        let helper = Script::default().attacks(2, "");
        let second = Script::default().makes_helper(1, 1000, "");
        let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[(1000, &helper)]));
        assert_eq!(scene.holds(FIRST, SECOND, 5).0, "HHH--", "guards: {guards}");
        assert_eq!(scene.player(SECOND).state_number(), LET_FALL, "guards: {guards}");
        let hit = scene.player(FIRST).state_number();
        assert_eq!(hit, if guards { 150 } else { HIT });
        assert_eq!(scene.player(FIRST).attack.targets.len(), 1, "it keeps its target");
    }
}

/// A hold on its last tick lets fall too, whatever state the one held is in, for as long as the
/// holder has it as a target.
#[test]
fn a_holder_hit_on_the_last_tick_of_its_hold_lets_its_target_fall() {
    for out_of_being_hit in [false, true] {
        // Put in place for the last time on tick 2, on which the helper hits the holder.
        let script = Script::walking().attacks(0, "").binds(1, 2);
        let helper = Script::default().attacks(1, "");
        let mut second = Script::default().makes_helper(1, 1000, "");
        if out_of_being_hit {
            second = second.at(2, "ChangeState\nvalue = 700");
        }
        let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[(1000, &helper)]));
        assert_eq!(scene.holds(FIRST, SECOND, 2).0, "HH");
        assert_eq!(scene.player(FIRST).state_number(), HIT);
        assert_eq!(scene.player(SECOND).state_number(), LET_FALL, "out: {out_of_being_hit}");
    }
}

/// A helper held by one that is hit falls as a root player does. Follows Ikemen-GO.
#[test]
fn a_helper_held_by_one_that_is_hit_falls() {
    let first = Script::walking().attacks(0, "").binds(1, -1);
    let second = Script::default()
        .on("1", "NotHitBy\nvalue = SCA\ntime = 2")
        .makes_helper(0, 1000, "pos = 30, 0")
        .makes_helper(1, 2000, "");
    let attacks = Script::default().attacks(1, "");
    let mut scene = Scene::new(
        &plays(&first, &[]),
        &plays(&second, &[(1000, &Script::default()), (2000, &attacks)]),
    );
    assert_eq!(scene.holds(FIRST, HELPER, 4).0, "HH--");
    assert_eq!(scene.player(FIRST).state_number(), HIT);
    assert_eq!(scene.player(HELPER).state_number(), LET_FALL);
}

/// A helper that leaves the fight lets whom it holds fall.
#[test]
fn a_helper_that_goes_lets_its_target_fall() {
    let mut scene = helper_holds(Script::walking().binds(1, -1).at(3, "DestroySelf"));
    assert_eq!(scene.holds(HELPER, SECOND, 2).0, "HH");
    scene.tick();
    assert!(!scene.player(HELPER).in_use);
    assert_eq!(scene.player(SECOND).state_number(), LET_FALL);
    let place = scene.player(SECOND).position;
    scene.tick();
    assert_eq!(scene.player(SECOND).position, place);
    assert!(!scene.read_bound(SECOND));
}

/// A target no longer being hit is let go at the end of that tick.
#[test]
fn a_target_out_of_being_hit_is_let_go() {
    let script = Script::walking().attacks(0, "").binds(1, -1);
    let second = Script::default().at(3, "ChangeState\nvalue = 700");
    let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[]));
    assert_eq!(scene.holds(FIRST, SECOND, 5), seen("HHH--", "HHH--"));
    assert!(scene.player(FIRST).attack.targets.is_empty());
}

/// A holder knocked out without being hit lets whom it holds fall once everyone has run, whoever
/// runs first, and has no target any more.
#[test]
fn a_holder_knocked_out_by_itself_lets_its_target_fall() {
    let script = Script::walking().binds(1, -1).at(3, "LifeSet\nvalue = 0");
    for (mut scene, holder) in [(first_holds(script.clone()), FIRST), (helper_holds(script), HELPER)] {
        assert_eq!(scene.holds(holder, SECOND, 3).0, "HHH");
        assert_eq!(scene.player(holder).cells[cell::ALIVE], 0);
        assert!(scene.player(holder).attack.targets.is_empty());
        let held = scene.player(SECOND);
        assert_eq!((held.state_number(), held.cells[cell::TIME]), (LET_FALL, 0));
        assert_eq!(scene.holds(holder, SECOND, 1).0, "-");
    }
}

/// An attack with `hitonce` that lands on someone else lets go of the others it had, and one it
/// held stays in its state. Follows Ikemen-GO.
#[test]
fn a_hitonce_hit_on_another_lets_go_of_the_one_held() {
    let script = Script::walking().attacks(0, "").binds(1, -1).attacks(3, "hitonce = 1");
    // It comes into the fight past the attack of tick 0, and only it can be hit after.
    let second = Script::default()
        .on("Var(0) >= 1", "NotHitBy\nvalue = SCA")
        .makes_helper(0, 1000, "pos = 60, 0");
    let helper = Script::default().at(0, "NotHitBy\nvalue = SCA\ntime = 2");
    let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[(1000, &helper)]));
    let (place, _) = scene.holds(FIRST, SECOND, 5);
    let targets: Vec<i32> = scene
        .player(FIRST)
        .attack
        .targets
        .iter()
        .map(|target| target.id)
        .collect();
    assert_eq!(targets, [scene.player(HELPER).cells[cell::ID]], "only the helper");
    assert_eq!(place, "HHH--");
    assert_eq!(scene.player(SECOND).state_number(), HIT);
}

/// A hit's `snap` holds its target on the axes it names for as many ticks as it says, from the one
/// after it lands; on the other the target stays.
#[test]
fn a_snap_holds_on_the_axes_it_names() {
    let snaps = |snap: &str| {
        let script = Script::walking().attacks(0, &format!("ground.velocity = 0, -5\nsnap = {snap}"));
        Scene::new(&plays(&script, &[]), &plays(&Script::default(), &[]))
    };
    let mut both = snaps("50, -20, 2");
    assert_eq!(both.holds(FIRST, SECOND, 6).0, "HH----");
    let mut across = snaps("50, , 2");
    let places: Vec<(f64, f64)> = (0..5)
        .map(|_| {
            across.tick();
            across.from(FIRST, SECOND)
        })
        .collect();
    assert_eq!(
        places,
        [(50.0, 0.0), (50.0, 0.0), (48.0, 0.0), (46.0, 0.0), (44.0, 0.0)]
    );
    let mut no_time = snaps("50, -20");
    assert_eq!(no_time.holds(FIRST, SECOND, 3).0, "---");
}

/// A pause that stops the holder stops its bind's time too, and only then: the ticks it lets the
/// holder move count. A helper bound to its family goes by its own.
#[test]
fn a_pause_that_stops_the_holder_holds_the_binds_time() {
    let script = Script::walking().binds(1, 4).at(1, "Pause\ntime = 4\nmovetime = 2");
    // Placed on ticks 1 to 3, stopped on 4 and 5, then placed for what is left.
    assert_eq!(
        first_holds(script).holds(FIRST, SECOND, 10),
        seen("HHHHHH----", "HHHHHH----")
    );
    let helper = Script::default()
        .at(1, "BindToParent\ntime = 4\npos = 50, -20")
        .at(1, "Pause\ntime = 4\nmovetime = 2");
    let script = Script::walking().makes_helper(0, 1000, "");
    let mut scene = Scene::new(&plays(&script, &[(1000, &helper)]), &plays(&Script::default(), &[]));
    assert_eq!(scene.holds(FIRST, HELPER, 10).0, "HHHHHH----");
}

/// The holder's own hit pause doesn't: it goes on holding, and counting.
#[test]
fn a_hit_pause_of_the_holder_doesnt_hold_the_binds_time() {
    let mut scene = first_holds(Script::walking().binds(1, 4));
    scene.tick();
    scene.state.players[FIRST].cells[cell::HIT_PAUSE_TIME] = 2;
    assert_eq!(scene.holds(FIRST, SECOND, 5).0, "HHH--");
}

/// One is held by one holder at a time, the last to take hold of it: the one before holds it no
/// more, even once the newer hold is over, and can only let go of what it holds itself.
#[test]
fn the_newest_hold_takes_the_place_of_the_one_before() {
    const FARTHER: (f64, f64) = (90.0, -50.0);
    let bind = format!("TargetBind\ntime = 2\npos = {}, {}", FARTHER.0, FARTHER.1);
    let helper = Script::walking().attacks(0, "").at(2, &bind);
    for lets_go in [false, true] {
        let mut first = Script::walking().attacks(0, "").binds(1, -1).makes_helper(0, 1000, "");
        if lets_go {
            first = first.at(3, &target_bind(0)).at(4, "TargetDrop");
        }
        let mut scene = Scene::new(&plays(&first, &[(1000, &helper)]), &plays(&Script::default(), &[]));
        let places: Vec<[bool; 2]> = (0..6)
            .map(|_| {
                scene.tick();
                [
                    scene.from(FIRST, SECOND) == OFFSET,
                    scene.from(HELPER, SECOND) == FARTHER,
                ]
            })
            .collect();
        let (first_alone, helper_alone, none) = ([true, false], [false, true], [false, false]);
        assert_eq!(
            places,
            [first_alone, helper_alone, helper_alone, none, none, none],
            "the first lets go: {lets_go}"
        );
    }
}

/// Two can't hold each other: a new hold ends the one the other way.
#[test]
fn one_held_that_takes_hold_of_its_holder_is_held_no_more() {
    let first = Script::walking().attacks(0, "").binds(1, -1);
    let second = Script::default().attacks(0, "").binds(3, -1);
    let mut scene = Scene::new(&plays(&first, &[]), &plays(&second, &[]));
    assert_eq!(scene.holds(FIRST, SECOND, 2), seen("HH", "HH"));
    scene.tick();
    let second_at = scene.player(SECOND).position;
    // The second faces left.
    let in_front = (-OFFSET.0, OFFSET.1);
    for _ in 0..3 {
        scene.tick();
        assert_eq!(scene.player(SECOND).position, second_at, "it stays where it is");
        assert_eq!(scene.from(SECOND, FIRST), in_front, "the second holds the first");
        assert!(!scene.read_bound(SECOND));
    }
}

/// `TargetBind` with `time = 0` ends a hold the other way, as one that holds does.
#[test]
fn a_bind_of_no_time_ends_the_hold_of_its_target() {
    let first = Script::walking().attacks(0, "").binds(1, -1);
    let second = Script::default().attacks(0, "").binds(3, 0);
    let mut scene = Scene::new(&plays(&first, &[]), &plays(&second, &[]));
    assert_eq!(scene.holds(FIRST, SECOND, 5), seen("HHH--", "HHH--"));
}

/// `BindToParent` and `BindToRoot` hold a helper for `time` ticks, the one they run on included,
/// and copy no velocity. The helper reads no `IsBound`.
#[test]
fn a_helper_bound_to_its_family_is_held_for_as_long_as_the_bind_says() {
    for controller in ["BindToParent", "BindToRoot"] {
        for (time, place) in [(1, "H-----"), (3, "HHH---"), (-1, "HHHHHH")] {
            let helper = Script::default().at(1, &format!("{controller}\ntime = {time}\npos = 50, -20"));
            let script = Script::walking().makes_helper(0, 1000, "");
            let mut scene = Scene::new(&plays(&script, &[(1000, &helper)]), &plays(&Script::default(), &[]));
            assert_eq!(
                scene.holds(FIRST, HELPER, 6),
                seen(place, "------"),
                "{controller}, {time}"
            );
            assert_eq!(scene.player(HELPER).velocity.x, 0.0);
        }
    }
}

/// A bind to the family faces as `facing` says on each tick: 1 as the other does, -1 the other way
/// round, 0 as the helper did.
#[test]
fn a_family_bind_turns_the_helper_as_its_facing_says() {
    for (facing, left) in [("facing = 1", false), ("facing = -1", true), ("", true)] {
        let helper = Script::default()
            .at(1, "Turn")
            .at(2, &format!("BindToParent\ntime = -1\npos = 50, -20\n{facing}"));
        let script = Script::walking().makes_helper(0, 1000, "");
        let mut scene = Scene::new(&plays(&script, &[(1000, &helper)]), &plays(&Script::default(), &[]));
        scene.tick();
        scene.tick();
        assert_eq!(scene.from(FIRST, HELPER), OFFSET);
        assert_eq!(scene.player(HELPER).facing.is_left(), left, "{facing}");
    }
}

/// `time = 0` ends a bind to the family, a pause that stops the helper makes it wait, and it ends
/// with the one it is to.
#[test]
fn how_a_family_bind_ends() {
    let follows = |helper: Script, first: Script| {
        let script = first.makes_helper(0, 1000, "");
        Scene::new(&plays(&script, &[(1000, &helper)]), &plays(&Script::default(), &[]))
    };
    let bind = |time: i32| format!("BindToParent\ntime = {time}\npos = 50, -20");
    let ended = Script::default().at(1, &bind(-1)).at(3, &bind(0));
    assert_eq!(follows(ended, Script::walking()).holds(FIRST, HELPER, 5).0, "HH---");
    let paused = Script::walking().at(2, "Pause\ntime = 2\nmovetime = 2");
    let bound = Script::default().at(1, &bind(4));
    // The parent walks through ticks 3 and 4, on which the helper stands still.
    assert_eq!(follows(bound, paused).holds(FIRST, HELPER, 8).0, "HH--HH--");
    // A helper of a helper, whose parent goes.
    let parent = Script::walking().makes_helper(0, 2000, "").at(3, "DestroySelf");
    let child = Script::default().at(1, &bind(-1));
    let first = Script::default().makes_helper(0, 1000, "");
    let mut scene = Scene::new(
        &plays(&first, &[(1000, &parent), (2000, &child)]),
        &plays(&Script::default(), &[]),
    );
    assert_eq!(scene.holds(HELPER, NEXT_HELPER, 2).0, "HH");
    let place = scene.player(NEXT_HELPER).position;
    for _ in 0..2 {
        scene.tick();
        assert_eq!(scene.player(NEXT_HELPER).position, place, "it stays where it was");
    }
}

/// A bind to its family and a hold as a target take each other's place, the newest counting.
#[test]
fn a_helper_held_as_a_target_and_bound_to_its_root_goes_by_the_newest() {
    for (bound_on, by_its_root) in [(1, false), (4, true)] {
        let mut scene = first_holds_a_helper(&[(bound_on, "BindToRoot\ntime = -1\npos = -60, -20")]);
        for _ in 0..5 {
            scene.tick();
        }
        if by_its_root {
            // Its root faces left.
            assert_eq!(scene.from(SECOND, HELPER), (60.0, -20.0));
        } else {
            assert_eq!(scene.from(FIRST, HELPER), OFFSET);
        }
        assert_eq!(scene.read_bound(HELPER), !by_its_root);
    }
}

/// `BindToParent` and `BindToRoot` with `time = 0` end whatever holds the helper, and do nothing
/// when there is no one to bind it to.
#[test]
fn a_family_bind_of_no_time_ends_any_hold_on_its_helper() {
    let mut scene = first_holds_a_helper(&[(5, "BindToRoot\ntime = 0")]);
    // It runs after its holder has put it in place for the third time.
    assert_eq!(scene.holds(FIRST, HELPER, 5), seen("-HHH-", "-HHH-"));
    // A helper of a helper bound to its root, whose parent has gone.
    let parent = Script::default().makes_helper(0, 2000, "").at(2, "DestroySelf");
    let child = Script::default()
        .at(1, "BindToRoot\ntime = -1\npos = 50, -20")
        .at(4, "BindToParent\ntime = 0");
    let mut scene = Scene::new(
        &plays(
            &Script::walking().makes_helper(0, 1000, ""),
            &[(1000, &parent), (2000, &child)],
        ),
        &plays(&Script::default(), &[]),
    );
    assert_eq!(scene.holds(FIRST, NEXT_HELPER, 5).0, "HHHHH");
}

/// The first player holds a `player` helper of the second, from its tick 2, without end: a helper
/// that runs `controllers` as [`for_hit_helpers`] says.
fn first_holds_a_helper(controllers: &[(i32, &str)]) -> Scene {
    let first = Script::walking().attacks(0, "").binds(2, -1);
    let second = Script::default()
        .at(0, "NotHitBy\nvalue = SCA\ntime = 2")
        .on("1", "PlayerPush\nvalue = 0")
        .makes_helper(0, 1000, "helpertype = player");
    let second = for_hit_helpers(&plays(&second, &[(1000, &Script::default())]), controllers);
    let scene = Scene::new(&plays(&first, &[]), &second);
    assert_eq!(scene.player(FIRST).attack.targets.len(), 1, "it hit the helper");
    scene
}

/// On an axis it isn't held on, one held moves by its own velocity; on one it is, it doesn't,
/// `PosFreeze` or not.
#[test]
fn one_held_on_an_axis_moves_by_its_velocity_on_the_other() {
    let velocity = "VelSet\nx = 4\ny = -3";
    let moves = |snap: &str, frozen: &str| {
        let script = Script::walking().attacks(0, &format!("snap = {snap}, -1"));
        let second = Script::default().on("Var(0) >= 1", velocity).on("1", frozen);
        let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[]));
        scene.tick();
        scene.tick();
        let (first, second) = (scene.player(FIRST).position, scene.player(SECOND).position);
        scene.tick();
        let moved = scene.player(SECOND).position - second;
        assert_eq!(scene.player(FIRST).position.x - first.x, STEP);
        (moved.x, moved.y)
    };
    // It faces left.
    for frozen in ["Null", "PosFreeze\nvalue = 0"] {
        assert_eq!(moves("50, ", frozen), (STEP, -3.0), "held across, {frozen}");
        assert_eq!(moves(", -20", frozen), (-4.0, 0.0), "held up and down, {frozen}");
        assert_eq!(moves("50, -20", frozen), (STEP, 0.0), "held on both, {frozen}");
    }
    assert_eq!(moves("50, ", "PosFreeze"), (STEP, 0.0), "held across and frozen");
}

/// One held doesn't move by its velocity, whatever sets it; `PosFreeze` goes on working by itself.
#[test]
fn one_held_doesnt_move_by_its_own_velocity() {
    let script = Script::walking().attacks(0, "").binds(1, 2);
    let second = Script::default()
        .on("Var(0) >= 1", "VelSet\nx = 3\ny = 0")
        .at(4, "PosFreeze");
    let mut scene = Scene::new(&plays(&script, &[]), &plays(&second, &[]));
    let mut places = Vec::new();
    for _ in 0..6 {
        scene.tick();
        places.push(scene.player(SECOND).position.x);
    }
    // It moves from the first tick after its bind, but for the one it froze itself on.
    let moved: Vec<f64> = places.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(moved, [STEP, -3.0, 0.0, -3.0, -3.0]);
}
