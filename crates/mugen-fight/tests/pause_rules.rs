//! Who moves on each tick of a `Pause` and of a `SuperPause`: players, helpers, projectiles and
//! explods, with and without a time to move in it, one pause inside the other, and a save
//! restored on any of its ticks.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{FightState, Player};

use synthetic_fight::{Fight, NOTHING};

/// Longer than a round takes to reach its fight.
const PATIENCE: usize = 600;
/// The slot of the first helper: the two root players come before it.
const FIRST_HELPER: usize = 2;
/// How far a projectile and an explod go in a tick, and where they start from their player.
const SPEED: f64 = 1.0;
const FORWARD: f64 = 10.0;
/// An explod's `id` here, which tells it from what a super pause shows.
const EXPLOD: i32 = 5;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// A kind of pause, as state code writes it.
#[derive(Clone, Copy, Debug)]
struct Kind {
    controller: &'static str,
    /// What says how long a helper, a projectile or an explod moves in it.
    move_time: &'static str,
}

const PAUSE: Kind = Kind {
    controller: "Pause",
    move_time: "pausemovetime",
};
const SUPER_PAUSE: Kind = Kind {
    controller: "SuperPause",
    move_time: "supermovetime",
};
const BOTH_KINDS: [Kind; 2] = [PAUSE, SUPER_PAUSE];

impl Kind {
    /// The controller that pauses for `time` ticks and lets its player move for `move_time`.
    fn pauses(self, time: i32, move_time: i32) -> String {
        format!("type = {}\ntime = {time}\nmovetime = {move_time}\n", self.controller)
    }

    /// A helper that moves in this kind of pause for `move_time`, and in the other not at all.
    fn helper(self, move_time: i32) -> String {
        format!("type = Helper\nstateno = 0\n{} = {move_time}\n", self.move_time)
    }

    fn projectile(self, move_time: i32) -> String {
        format!(
            "type = Projectile\nprojanim = 500\nvelocity = {SPEED}, 0\noffset = {FORWARD}, -30\nattr = S, NP\n{} = {move_time}\n",
            self.move_time
        )
    }

    fn explod(self, move_time: i32) -> String {
        format!(
            "type = Explod\nanim = 0\nid = {EXPLOD}\npostype = p1\npos = {FORWARD}, -30\nvel = {SPEED}, 0\nremovetime = -1\n{} = {move_time}\n",
            self.move_time
        )
    }
}

/// A fight whose first player runs each of `controllers` on the tick of its own named with it,
/// counted from 0, the first of the fight.
fn fight(controllers: &[(i32, String)]) -> Fight {
    let mut states = String::from("[Statedef -2]\n");
    for (tick, controller) in controllers {
        let (kind, parameters) = controller.split_once('\n').expect("its type, then the rest");
        states += &format!("[State -2, a]\n{kind}\ntrigger1 = RoundState = 2 && Var(0) = {tick}\n{parameters}");
    }
    states += "[State -2, count]\ntype = VarAdd\ntrigger1 = RoundState = 2\nv = 0\nvalue = 1\n";
    Fight::new(&states, STANDS)
}

/// The fight's state after its tick 0.
fn started(fight: &Fight) -> FightState {
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.players[0].cells[cell::FIRST_VARIABLE] == 1
    });
    state
}

/// What `seen` sees after each of `ticks` ticks, from tick 1 on.
fn after_each_tick<T>(controllers: &[(i32, String)], ticks: usize, seen: impl Fn(&FightState) -> T) -> Vec<T> {
    let fight = fight(controllers);
    let mut state = started(&fight);
    (0..ticks)
        .map(|_| {
            state.tick(&fight.data(), NOTHING);
            seen(&state)
        })
        .collect()
}

/// On which of `ticks` ticks, from tick 1 on, the player in `slot` runs its states: `R` for one
/// it runs on, `-` for one it doesn't.
fn runs(controllers: &[(i32, String)], ticks: usize, slot: usize) -> String {
    runs_from(controllers, ticks, slot, |_| {})
}

/// The same with the state after tick 0 changed by `change`.
fn runs_from(controllers: &[(i32, String)], ticks: usize, slot: usize, change: impl FnOnce(&mut FightState)) -> String {
    let fight = fight(controllers);
    let mut state = started(&fight);
    change(&mut state);
    let time_of = |player: &Player| player.in_use.then(|| player.cells[cell::TIME]);
    (0..ticks)
        .map(|_| {
            let before = time_of(&state.players[slot]);
            state.tick(&fight.data(), NOTHING);
            if time_of(&state.players[slot]) == before {
                '-'
            } else {
                'R'
            }
        })
        .collect()
}

/// How many ticks' worth of way the first player's projectile has gone, if it has been fired.
fn projectile_moved(state: &FightState) -> Option<f64> {
    let player = &state.players[0];
    let projectile = player.projectiles.first()?;
    Some((projectile.position.x - player.position.x - FORWARD) / SPEED)
}

/// The same of its explod.
fn explod_moved(state: &FightState) -> Option<f64> {
    let explod = state.explods.iter().find(|explod| explod.id == EXPLOD)?;
    Some((explod.position.x - state.players[0].position.x - FORWARD) / SPEED)
}

fn moved(ticks: &[i32]) -> Vec<Option<f64>> {
    ticks.iter().map(|ticks| Some(f64::from(*ticks))).collect()
}

/// A pause holds everyone from the tick after its controller for its `time`, and who made it
/// moves through its first `movetime` ticks.
#[test]
fn a_pause_stops_everyone_but_who_made_it_for_its_move_time() {
    for kind in BOTH_KINDS {
        let still = [(0, kind.pauses(4, 0))];
        assert_eq!(runs(&still, 6, 0), "----RR", "{kind:?}, no time to move");
        assert_eq!(runs(&still, 6, 1), "----RR", "{kind:?}, the other");
        let moving = [(0, kind.pauses(4, 2))];
        assert_eq!(runs(&moving, 6, 0), "RR--RR", "{kind:?}, 2 ticks to move");
        assert_eq!(runs(&moving, 6, 1), "----RR", "{kind:?}, the other");
        let throughout = [(0, kind.pauses(4, 4))];
        assert_eq!(runs(&throughout, 6, 0), "RRRRRR", "{kind:?}, all of it");
        let out_of_range = [(0, kind.pauses(4, 5))];
        assert_eq!(runs(&out_of_range, 6, 0), "----RR", "{kind:?}, more than it lasts");
    }
}

/// A super pause made during a pause holds the fight from the next tick; the pause and what is
/// left of moving through it wait, and go on once it is over.
#[test]
fn a_super_pause_inside_a_pause_holds_it_until_it_is_over() {
    let controllers = [(0, PAUSE.pauses(6, 3)), (2, SUPER_PAUSE.pauses(4, 2))];
    // The pause on ticks 1 and 2, the super pause on 3 to 6, the pause again on 7 to 10.
    assert_eq!(runs(&controllers, 12, 0), "RRRR--R---RR");
    assert_eq!(runs(&controllers, 12, 1), "----------RR");
}

/// A pause made during a super pause starts once that is over, with all of its time.
#[test]
fn a_pause_inside_a_super_pause_waits_for_its_end() {
    let controllers = [(0, SUPER_PAUSE.pauses(4, 3)), (2, PAUSE.pauses(3, 2))];
    // The super pause on ticks 1 to 4, the pause on 5 to 7.
    assert_eq!(runs(&controllers, 9, 0), "RRR-RR-RR");
    assert_eq!(runs(&controllers, 9, 1), "-------RR");
}

/// A pause made during one of its own kind takes its place, and gives a tick less to move.
#[test]
fn a_pause_inside_one_of_its_kind_replaces_it() {
    for kind in BOTH_KINDS {
        let controllers = [(0, kind.pauses(8, 5)), (2, kind.pauses(3, 2))];
        assert_eq!(runs(&controllers, 7, 0), "RRR--RR", "{kind:?}");
        assert_eq!(runs(&controllers, 7, 1), "-----RR", "{kind:?}");
    }
}

/// A player's hit pause goes on through its time to move, which isn't spent in it.
#[test]
fn a_hit_pause_doesnt_spend_the_time_to_move() {
    for kind in BOTH_KINDS {
        let ran = runs_from(&[(0, kind.pauses(7, 2))], 8, 0, |state| {
            state.players[0].cells[cell::HIT_PAUSE_TIME] = 3;
        });
        assert_eq!(ran, "---RR--R", "{kind:?}");
    }
}

/// A helper moves through the first ticks of a pause its `pausemovetime` or `supermovetime`
/// says, counted in ticks of pauses and not since it was made, and only of that kind; a negative
/// time is never spent.
#[test]
fn a_helper_moves_for_its_time_in_each_kind_of_pause() {
    for (kind, other) in [(PAUSE, SUPER_PAUSE), (SUPER_PAUSE, PAUSE)] {
        let pausing = |move_time| [(0, kind.helper(move_time)), (2, kind.pauses(4, 0))];
        assert_eq!(runs(&pausing(0), 8, FIRST_HELPER), "RR----RR", "{kind:?}");
        assert_eq!(runs(&pausing(2), 8, FIRST_HELPER), "RRRR--RR", "{kind:?}");
        assert_eq!(runs(&pausing(-1), 8, FIRST_HELPER), "RRRRRRRR", "{kind:?}");
        let another = [(0, other.helper(3)), (2, kind.pauses(4, 0))];
        assert_eq!(
            runs(&another, 8, FIRST_HELPER),
            "RR----RR",
            "{kind:?}, time for {other:?}"
        );
        let twice = [(0, kind.helper(3)), (1, kind.pauses(2, 0)), (2, kind.pauses(3, 0))];
        assert_eq!(runs(&twice, 8, FIRST_HELPER), "RRRRR--R", "{kind:?}, over two pauses");
    }
}

/// A helper made during a pause runs on the tick it is made, with time to move or without.
#[test]
fn a_helper_made_in_a_pause_runs_on_that_tick() {
    for kind in BOTH_KINDS {
        let made_inside = |move_time| [(0, kind.pauses(5, 1)), (1, kind.helper(move_time))];
        assert_eq!(runs(&made_inside(0), 7, FIRST_HELPER), "R----RR", "{kind:?}");
        assert_eq!(runs(&made_inside(2), 7, FIRST_HELPER), "RRR--RR", "{kind:?}");
    }
}

/// How many ticks' worth of way the projectile of `controllers` has gone by the end of each tick
/// from the one it is fired on to the last of the pause made on `paused_on`, and on the two after.
fn moved_to_past_the_pause(controllers: &[(i32, String)], fired_on: i32, paused_on: i32) -> (Vec<f64>, [f64; 2]) {
    let last = (paused_on + LONG_PAUSE) as usize;
    let mut moved: Vec<f64> = after_each_tick(controllers, last + 2, projectile_moved)
        .into_iter()
        .skip(fired_on.max(1) as usize - 1)
        .map(|moved| moved.expect("fired"))
        .collect();
    let after = moved.split_off(moved.len() - 2);
    (moved, [after[0], after[1]])
}

/// Longer than a projectile here has time to move.
const LONG_PAUSE: i32 = 10;

/// A projectile moves on the tick it is fired on and for as many more as its time to move says
/// before a pause holds it. Those before the pause count too, and it goes on once the pause is
/// over. -1 moves it through all of it, and a time below that not at all. Follows Ikemen-GO.
#[test]
fn a_projectile_fired_before_a_pause_moves_for_its_time_from_its_first_tick() {
    const WITHOUT_END: i32 = LONG_PAUSE + 10;
    for kind in BOTH_KINDS {
        // How many ticks it moves in all by the end of the pause, with each time to move: fired on
        // the tick the pause is made, then 2 ticks before it, when it moves 3 whatever its time.
        for (move_time, at_once, earlier) in [
            (0, 1, 3),
            (1, 2, 3),
            (5, 6, 6),
            (-1, WITHOUT_END, WITHOUT_END),
            (-2, 1, 3),
        ] {
            for (paused_on, in_all) in [(0, at_once), (2, earlier)] {
                let controllers = [(0, kind.projectile(move_time)), (paused_on, kind.pauses(LONG_PAUSE, 0))];
                let (through, after) = moved_to_past_the_pause(&controllers, 0, paused_on);
                let expected: Vec<f64> = (2..)
                    .take(through.len())
                    .map(|ticks: i32| f64::from(ticks.min(in_all)))
                    .collect();
                let about = format!("{kind:?}, time {move_time}, the pause made on {paused_on}");
                assert_eq!(through, expected, "{about}");
                let last = expected[expected.len() - 1];
                assert_eq!(after, [last + 1.0, last + 2.0], "{about}, over");
            }
        }
    }
}

/// One fired during a pause, by a player that may move in it, moves on that tick and for its time
/// after it, as one fired before does; with a time below -1, not even on that tick. Follows
/// Ikemen-GO. One that says nothing moves as with 0, the documentation's default.
#[test]
fn a_projectile_fired_in_a_pause_moves_on_that_tick_and_for_its_time() {
    const FIRED_ON: i32 = 3;
    const WITHOUT_END: i32 = LONG_PAUSE + 10;
    for kind in BOTH_KINDS {
        let unwritten = kind.projectile(0).replace(&format!("{} = 0\n", kind.move_time), "");
        for (projectile, in_all) in [
            (unwritten, 1),
            (kind.projectile(0), 1),
            (kind.projectile(1), 2),
            (kind.projectile(5), 6),
            (kind.projectile(-1), WITHOUT_END),
            (kind.projectile(-2), 0),
        ] {
            let controllers = [(0, kind.pauses(LONG_PAUSE, FIRED_ON)), (FIRED_ON, projectile.clone())];
            let (through, after) = moved_to_past_the_pause(&controllers, FIRED_ON, 0);
            let expected: Vec<f64> = (1..)
                .take(through.len())
                .map(|ticks: i32| f64::from(ticks.min(in_all)))
                .collect();
            assert_eq!(through, expected, "{kind:?}, {projectile}");
            let last = expected[expected.len() - 1];
            assert_eq!(after, [last + 1.0, last + 2.0], "{kind:?}, {projectile}, over");
        }
    }
}

/// How many ticks' worth of way a projectile has gone after each of `ticks` ticks, from the one it
/// is fired on. It moves for `move_time` in a pause of `kind` made on the tick `paused_on` for 6,
/// and reaches the second player on the tick `lands_on`, which stops it for 3.
fn moved_by_one_that_lands(kind: Kind, move_time: i32, lands_on: i32, paused_on: i32, ticks: usize) -> Vec<f64> {
    /// How far apart the middles of a projectile's box and of a player's are as they come to touch.
    const REACH: f64 = 16.0;
    let projectile = kind.projectile(move_time)
        + "projhits = 3\nprojmisstime = 90\npausetime = 3, 0\ndamage = 0\nground.velocity = 0, 0\n";
    // Fired a tick after the fight's first, once the second player has been put where it lands.
    let fight = fight(&[(1, projectile), (paused_on + 1, kind.pauses(6, 0))]);
    let mut state = started(&fight);
    let first_reach = f64::from(lands_on + 1) * SPEED;
    state.players[1].position.x = state.players[0].position.x + FORWARD + first_reach + REACH - 0.5;
    let mut saves = vec![state.clone()];
    let mut moved = Vec::new();
    for tick in 0..ticks {
        state.tick(&fight.data(), NOTHING);
        saves.push(state.clone());
        moved.push(projectile_moved(&state).expect("fired"));
        let hits = state.players[0].projectiles[0].hits;
        assert_eq!(hits, if (tick as i32) < lands_on { 3 } else { 2 }, "lands on its tick");
    }
    for from in 0..ticks {
        let mut again = saves[from].clone();
        for expected in &saves[from + 1..] {
            again.tick(&fight.data(), NOTHING);
            assert!(
                again == *expected && again.digest() == expected.digest(),
                "from a save after {from}"
            );
        }
    }
    moved
}

/// The ticks a projectile stands still for a hit aren't taken from its time to move in a pause.
/// Follows Ikemen-GO.
#[test]
fn a_hit_pause_before_a_pause_leaves_a_projectile_its_time_to_move() {
    for kind in BOTH_KINDS {
        // It lands on its tick 1, stands still on 2 to 4 and moves on 5; the pause is on 6 to 11.
        let moved = |move_time| moved_by_one_that_lands(kind, move_time, 1, 5, 14);
        let held_at_once = [1, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 4, 5].map(f64::from);
        assert_eq!(moved(0), held_at_once, "{kind:?}, 0");
        assert_eq!(moved(1), held_at_once, "{kind:?}, 1, long spent");
        assert_eq!(
            moved(3),
            [1, 2, 2, 2, 2, 3, 4, 4, 4, 4, 4, 4, 5, 6].map(f64::from),
            "{kind:?}, 3"
        );
        assert_eq!(
            moved(5),
            [1, 2, 2, 2, 2, 3, 4, 5, 6, 6, 6, 6, 7, 8].map(f64::from),
            "{kind:?}, 5"
        );
    }
}

/// A pause that starts while a projectile stands still for a hit holds its hit pause too, once it
/// has no time left to move; with a tick left as it lands, its hit pause runs out in the pause.
/// Follows Ikemen-GO: the tick it lands isn't taken from its time, the last of its hit pause is.
#[test]
fn a_projectile_with_time_left_as_it_lands_gets_over_its_hit_in_a_pause() {
    for kind in BOTH_KINDS {
        // It lands on its tick `lands_on`, which the pause is made on, for the 6 ticks after it.
        for lands_on in [0, 1, 3] {
            let moved = |move_time| -> Vec<f64> {
                let moved = moved_by_one_that_lands(kind, move_time, lands_on, lands_on, lands_on as usize + 13);
                let as_it_lands = moved[lands_on as usize];
                moved[lands_on as usize + 1..]
                    .iter()
                    .map(|moved| moved - as_it_lands)
                    .collect()
            };
            let hit_pause_waits = [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3].map(f64::from);
            let over_in_the_pause = [0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6].map(f64::from);
            let moves_in_the_pause = [0, 0, 0, 1, 1, 1, 2, 3, 4, 5, 6, 7].map(f64::from);
            if lands_on > 0 {
                assert_eq!(moved(lands_on - 1), hit_pause_waits, "{kind:?}, {lands_on}, none left");
            }
            assert_eq!(moved(lands_on), over_in_the_pause, "{kind:?}, {lands_on}, a tick left");
            assert_eq!(moved(lands_on + 1), moves_in_the_pause, "{kind:?}, {lands_on}, 2 left");
        }
    }
}

/// A projectile's after-image records it on every tick it moves in a pause, the last one too,
/// whether or not its player moves. Follows Ikemen-GO.
#[test]
fn a_projectiles_after_image_follows_it_for_as_long_as_it_moves_in_a_pause() {
    for kind in BOTH_KINDS {
        let trailing = |move_time| {
            kind.projectile(move_time) + "afterimage.time = -1\nafterimage.length = 20\nafterimage.framegap = 1\n"
        };
        // Where its newest image shows it, in ticks' worth of way behind it.
        let behind = |state: &FightState| {
            let projectile = state.players[0].projectiles.first()?;
            let after_image = state.after_images.get(projectile.after_image)?;
            let newest = after_image.images(projectile.sprite_priority).next()?;
            Some((projectile.position.x - newest.record.position.x) / SPEED)
        };
        for player_moves in [0, 6] {
            for move_time in [0, 3, -1] {
                let controllers = [(0, trailing(move_time)), (0, kind.pauses(6, player_moves))];
                let seen = after_each_tick(&controllers, 9, behind);
                assert_eq!(seen, [Some(0.0); 9], "{kind:?}, {move_time}, its player {player_moves}");
            }
        }
    }
}

/// A projectile's time to move is for one kind of pause, the one in force.
#[test]
fn a_projectile_goes_by_its_time_for_the_pause_in_force() {
    let controllers = [
        (0, PAUSE.projectile(-1)),
        (0, PAUSE.pauses(5, 1)),
        (1, SUPER_PAUSE.pauses(2, 0)),
    ];
    // The pause on tick 1, the super pause on 2 and 3, the pause again on 4 to 7.
    assert_eq!(
        after_each_tick(&controllers, 6, projectile_moved),
        moved(&[2, 2, 2, 3, 4, 5])
    );
}

/// An explod moves through a pause until it is as old as its time to move in it; -1 and -2 move
/// it through all of it. It stands where it is placed on the tick it is made.
#[test]
fn an_explod_moves_through_a_pause_by_its_age() {
    for kind in BOTH_KINDS {
        let with = |move_time| {
            let controllers = [(0, kind.explod(move_time)), (0, kind.pauses(4, 0))];
            after_each_tick(&controllers, 6, explod_moved)
        };
        assert_eq!(with(0), moved(&[0, 0, 0, 0, 1, 2]), "{kind:?}, no time");
        assert_eq!(with(3), moved(&[1, 2, 2, 2, 3, 4]), "{kind:?}, 3");
        assert_eq!(with(-1), moved(&[1, 2, 3, 4, 5, 6]), "{kind:?}, -1");
        assert_eq!(with(-2), moved(&[1, 2, 3, 4, 5, 6]), "{kind:?}, -2");
        assert_eq!(with(-3), moved(&[0, 0, 0, 0, 1, 2]), "{kind:?}, -3");
    }
}

/// An explod's time to move is for one kind of pause, the one in force.
#[test]
fn an_explod_goes_by_its_time_for_the_pause_in_force() {
    let controllers = [
        (0, SUPER_PAUSE.explod(-1)),
        (0, PAUSE.pauses(5, 1)),
        (1, SUPER_PAUSE.pauses(2, 0)),
    ];
    assert_eq!(
        after_each_tick(&controllers, 7, explod_moved),
        moved(&[0, 1, 2, 2, 2, 2, 2])
    );
}

/// A super pause darkens on each of its ticks, unless it says not to; a pause darkens on none,
/// the one it was made during or after included.
#[test]
fn only_a_super_pause_darkens_and_on_each_of_its_ticks() {
    let darkened = |controllers: &[(i32, String)], ticks| -> String {
        after_each_tick(controllers, ticks, |state| {
            if state.pauses.darkened_by().is_some() {
                'D'
            } else {
                '-'
            }
        })
        .into_iter()
        .collect()
    };
    assert_eq!(darkened(&[(0, PAUSE.pauses(3, 0))], 5), "-----");
    assert_eq!(darkened(&[(0, SUPER_PAUSE.pauses(3, 0))], 5), "DDD--");
    let lit = format!("{}darken = 0\n", SUPER_PAUSE.pauses(3, 0));
    assert_eq!(darkened(&[(0, lit)], 5), "-----");
    let inside = [(0, PAUSE.pauses(5, 2)), (2, SUPER_PAUSE.pauses(3, 0))];
    assert_eq!(darkened(&inside, 9), "--DDD----", "inside a pause");
    let before = [(0, SUPER_PAUSE.pauses(3, 1)), (1, PAUSE.pauses(3, 0))];
    assert_eq!(darkened(&before, 8), "DDD-----", "with a pause after it");
}

/// A save taken after any tick of pauses inside each other goes on as the fight it was taken
/// from, copied anew or over another state.
#[test]
fn a_save_restored_in_a_pause_goes_on_the_same() {
    const TICKS: usize = 14;
    let controllers = [
        (0, PAUSE.helper(2)),
        (0, SUPER_PAUSE.projectile(3)),
        (0, PAUSE.explod(6)),
        (0, PAUSE.pauses(6, 3)),
        (2, SUPER_PAUSE.pauses(4, 2)),
        (4, SUPER_PAUSE.helper(1)),
    ];
    let fight = fight(&controllers);
    let mut state = started(&fight);
    let mut after = vec![state.clone()];
    for _ in 0..TICKS {
        state.tick(&fight.data(), NOTHING);
        after.push(state.clone());
    }
    let mut over_another = started(&fight);
    for from in 0..TICKS {
        let mut anew = after[from].clone();
        over_another.clone_from(&after[from]);
        for (tick, expected) in after.iter().enumerate().skip(from + 1) {
            for (restored, how) in [(&mut anew, "anew"), (&mut over_another, "over another")] {
                restored.tick(&fight.data(), NOTHING);
                assert!(*restored == *expected, "tick {tick} from a save after {from}, {how}");
                assert_eq!(
                    restored.digest(),
                    expected.digest(),
                    "tick {tick} from a save after {from}, {how}"
                );
            }
        }
    }
}
