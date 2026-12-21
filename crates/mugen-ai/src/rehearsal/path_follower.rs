//! [`PathFollower`]: where each thing a move sends out goes, followed by itself while the move
//! is tried, into a [`ShotPath`].
//!
//! Each projectile of the player's side, and each helper of it that attacks, is told from the
//! others by where it is kept and the tick it came: two shots of one move are two things, and
//! the same shot is the same thing on every tick, wherever it comes in its list. A thing's
//! hitting area is taken on every tick it can hit, as it flies and as it ends: a projectile
//! being removed still hits until its ending is played through. A thing is followed until it
//! touches the one it is tried on, is gone, or the try is over.

use mugen_characters::{MoveCatalog, PathThing, PathUse, ShotPath, ThingEnd, MOST_PATH_THINGS};
use mugen_expressions::cell;

use super::hostile_boxes::{attacks, Standpoint};
use super::move_probe::SUBJECT;
use mugen_fight::{FightData, FightState, ProjectilePhase};

use crate::fight_readings::ProjectileReadings;

/// Where a projectile is kept that a helper isn't: helpers are told by their slot and the tick
/// they came, projectiles by their player's slot, their place in its list and that tick.
const NOT_A_PROJECTILE: u16 = u16::MAX;

/// What tells one thing followed from every other.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct ThingName {
    slot: u16,
    place: u16,
    born: u32,
}

/// One thing followed, beside its part of the path.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Followed {
    name: ThingName,
    /// The state the player that rehearses was in as it came out.
    came_out_in: i32,
    /// Whether it is over: touched, gone or followed no further.
    over: bool,
    /// Where it was last seen, along the floor, in the fight's coordinates.
    last_x: f64,
    /// How far past the screen's edge it is removed: a projectile's bound, nothing for a helper.
    edge_bound: f64,
}

/// Every thing a move sent out while it was tried, followed apart.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct PathFollower {
    /// Where the player was, and which way it faced, on the move's first tick: what the path
    /// counts from. `None` until then.
    launch: Option<Standpoint>,
    path: ShotPath,
    followed: [Followed; MOST_PATH_THINGS],
}

impl PathFollower {
    /// Nothing followed, for the move that attacks in `state`.
    pub fn new(state: i32) -> Self {
        Self {
            launch: None,
            path: ShotPath::begun(state, 0),
            followed: [Followed::default(); MOST_PATH_THINGS],
        }
    }

    /// Takes in a tick of the move, its own tick `move_time`: where each thing of the player's
    /// side that can hit is, and which of those followed are over.
    pub fn follow(&mut self, sandbox: &FightState, data: &FightData, move_time: i32) {
        let me = &sandbox.players[SUBJECT];
        let launch = match self.launch {
            Some(launch) => launch,
            None => {
                // Up is less than 0, from the floor.
                self.path.launch_height = (-me.position.y) as i32;
                *self.launch.insert(Standpoint::of(me))
            }
        };
        let mut seen = [false; MOST_PATH_THINGS];
        let side = me.side;
        for at in sandbox.players.in_use() {
            let player = &sandbox.players[at];
            if player.side != side {
                continue;
            }
            for projectile in &player.projectiles {
                let name = ThingName {
                    slot: at as u16,
                    place: projectile.place,
                    born: projectile.born,
                };
                let can_hit = matches!(projectile.phase, ProjectilePhase::Live | ProjectilePhase::Removing)
                    && projectile.hits > 0;
                let boxes = &data.characters.get(projectile.animation_owner).collision;
                let element = boxes.element(projectile.boxes_from + projectile.animation.element() as u32);
                let area = (can_hit && element.has_attack())
                    .then(|| launch.extent_of(projectile.position, element.attack_bounds, projectile.facing.is_left()));
                let thing = || PathThing {
                    is_helper: false,
                    first_tick: move_time,
                    start_ahead: launch.forward_to(projectile.position.x) as i32,
                    edge_bound: Some(projectile.bounds.edge as i32),
                    stage_bound: Some((projectile.bounds.stage_right - data.stage_wall_right()).round() as i32),
                    goes_forward: launch.forward_to(projectile.position.x + projectile.velocity.x)
                        > launch.forward_to(projectile.position.x),
                    ends_at_once_out_of_bounds: projectile.ends_at_once_out_of_bounds(),
                    ..PathThing::default()
                };
                let turning_back = projectile.acceleration.x * projectile.velocity.x < 0.0;
                self.take(
                    name,
                    area,
                    projectile.touched,
                    projectile.position.x,
                    turning_back,
                    move_time,
                    me.state_number(),
                    thing,
                    &mut seen,
                );
            }
            let Some(helper) = &player.helper else {
                continue;
            };
            let name = ThingName {
                slot: at as u16,
                place: NOT_A_PROJECTILE,
                born: helper.born,
            };
            let boxes = &data.characters.get(player.animation_owner).collision;
            let element = boxes.element(player.boxes_from + player.animation.element() as u32);
            let origin = player.position + player.draw_offset;
            let area = (attacks(player) && element.has_attack())
                .then(|| launch.extent_of(origin, element.attack_bounds, player.facing.is_left()));
            let thing = || PathThing {
                is_helper: true,
                first_tick: move_time,
                start_ahead: launch.forward_to(player.position.x) as i32,
                ..PathThing::default()
            };
            let touched = player.cells[cell::MOVE_CONTACT] != 0;
            self.take(
                name,
                area,
                touched,
                player.position.x,
                false,
                move_time,
                me.state_number(),
                thing,
                &mut seen,
            );
        }
        // What was followed and is gone ended: past the edge of the screen it is removed at, or
        // where it was.
        let camera_x = sandbox.camera.position().x;
        let half_width = sandbox.camera.half_width(data.game_width);
        let count = self.path.thing_count as usize;
        let followed = self.followed[..count].iter_mut().zip(&mut self.path.things);
        for ((followed, thing), seen) in followed.zip(seen) {
            if followed.over || seen {
                continue;
            }
            followed.over = true;
            let past_the_screen = (followed.last_x - camera_x).abs() > half_width + followed.edge_bound;
            thing.end = if past_the_screen {
                ThingEnd::LeftTheScreen
            } else {
                ThingEnd::Ended
            };
        }
    }

    /// Takes in one thing on this tick: `area` where it can hit, if it can, and whether it has
    /// `touched` someone. Something not followed yet is followed from the first tick it can
    /// hit, as `thing` says it is.
    #[allow(clippy::too_many_arguments)]
    fn take(
        &mut self,
        name: ThingName,
        area: Option<mugen_characters::Extent>,
        touched: bool,
        x: f64,
        turning_back: bool,
        move_time: i32,
        state: i32,
        thing: impl FnOnce() -> PathThing,
        seen: &mut [bool; MOST_PATH_THINGS],
    ) {
        let count = self.path.thing_count as usize;
        let known = self.followed[..count].iter().position(|followed| followed.name == name);
        let place = match (known, area) {
            (Some(place), _) => place,
            // What can't hit yet isn't followed yet. What touched before it could be is
            // followed as having touched, which says nothing of where it went.
            (None, area) if area.is_some() || touched => {
                let Some(place) = self.path.add_thing(thing()) else {
                    return;
                };
                self.followed[place as usize] = Followed {
                    name,
                    came_out_in: state,
                    over: false,
                    last_x: x,
                    edge_bound: 0.0,
                };
                let edge_bound = self.path.things[place as usize].edge_bound.unwrap_or_default();
                self.followed[place as usize].edge_bound = edge_bound as f64;
                place as usize
            }
            (None, _) => return,
        };
        seen[place] = true;
        let followed = &mut self.followed[place];
        if followed.over {
            return;
        }
        followed.last_x = x;
        self.path.things[place].turning_back = turning_back;
        if touched {
            followed.over = true;
            self.path.things[place].end = ThingEnd::Touched;
            return;
        }
        if let Some(area) = area {
            self.path.see(place as u8, move_time, area);
        }
    }

    /// The path, once the try is over: what is still followed was still there, and whether it
    /// is the move's whatever the fight is told by `catalog`, for the move entered in
    /// `entered_state`. `None` when nothing came out.
    pub fn finish(mut self, catalog: &MoveCatalog, entered_state: i32) -> Option<ShotPath> {
        if self.path.thing_count == 0 {
            return None;
        }
        let count = self.path.thing_count as usize;
        for (followed, thing) in self.followed[..count].iter().zip(&mut self.path.things) {
            if !followed.over {
                thing.end = ThingEnd::StillThere;
            }
        }
        let attack_state = self.path.state;
        let things = self.path.things;
        let followed = &self.followed[..count];
        let own_state = |state: i32| state == entered_state || state == attack_state;
        self.path.applies = if things[..count].iter().any(|thing| thing.is_helper) {
            PathUse::SentByAHelper
        } else if !followed.iter().all(|followed| own_state(followed.came_out_in)) {
            PathUse::FromAnotherState
        } else if !followed
            .iter()
            .all(|followed| catalog.fires_as_written(followed.came_out_in))
        {
            PathUse::WorkedOutInTheFight
        } else {
            PathUse::TheMovesOwn
        };
        Some(self.path)
    }
}
