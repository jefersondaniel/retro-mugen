//! What its own fired move's path, as its rehearsal measured it ([`ShotPath`]), says of whether
//! what it sends out can meet the opponent: the path is set where the move would be launched,
//! facing as its player will be when the move begins, and each of its stretches held against
//! where the opponent's body may be over the ticks the stretch lasts.
//!
//! The body is where it was taken to be now, as late as the sight is, and anywhere between
//! there and where it is going as it was seen moving: on the jump it is on, lying until it is
//! taken to be up and standing after, or as high as it was seen. A stretch that comes within a
//! margin of it may meet it. A path followed whole that meets it nowhere says the move doesn't
//! reach; one followed only part of the way, or launched higher or lower than it was measured,
//! says so only where it meets, and is no reason to leave a move out.

use mugen_characters::{AttackProfile, PathSegment, PathThing, ShotPath, ThingEnd};

use super::{Planner, REACH_MARGIN};
use crate::{Preparation, Threat, MOTION_FRACTION};

/// How much higher or lower than its path was measured from a move may be launched, in game
/// units, for the path's ends to stand: a shot launched elsewhere goes past how high or low it
/// may go at another place. About the margin a reach is judged with.
const LAUNCH_HEIGHT_SLACK: i32 = REACH_MARGIN;
/// How near, in game units, a stretch has to come to the body for it to be taken to meet it:
/// half the margin a reach is judged with, as for a body that something passes over.
const MEETS_WITHIN: i32 = REACH_MARGIN / 2;
/// The states a player is turned around in to face its opponent, on every tick it is in
/// them: standing, crouching, walking and about to jump. And landing, as it ends: a move set
/// about from it was seen to come out after it, turned (a landing lasts a few ticks).
const TURNED_AROUND_IN: [i32; 5] = [0, 11, 20, 40, 52];

/// What a path says of a move begun now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PathVerdict {
    /// Nothing a path says: there is none, or it isn't the move's whatever the fight.
    Unknown,
    /// What it sends out may meet the body, first on this tick of the move.
    Meets { tick: i32 },
    /// Followed whole, it meets the body nowhere.
    Misses,
}

/// Where a move is launched from, as it is set about now: in how many ticks its state begins,
/// how high above the floor and how far forward of where its player is now.
#[derive(Clone, Copy, Debug)]
struct Launch {
    begins_in: i32,
    height: i32,
    forward: i32,
    /// Forward is to the right.
    facing_right: bool,
    /// The opponent is ahead of it, as it was last seen.
    faces_opponent: bool,
}

/// From where, along its player's forward, to where the body is, and how high its feet and
/// its top are, over some ticks.
#[derive(Clone, Copy, Debug)]
struct BodySpan {
    near: i32,
    far: i32,
    low: i32,
    high: i32,
}

impl Planner<'_> {
    /// What the path of `attack`, a fired move set about with `preparation` that can first hit
    /// `lands_in` ticks from now, says of whether it meets the opponent.
    pub(crate) fn path_verdict(&self, attack: &AttackProfile, lands_in: i32, preparation: Preparation) -> PathVerdict {
        let Some((_, path)) = self.mine.shot_path(attack.state) else {
            return PathVerdict::Unknown;
        };
        if !path.applies() {
            return PathVerdict::Unknown;
        }
        let Some(launch) = self.launch(attack, lands_in, preparation) else {
            return PathVerdict::Unknown;
        };
        let level_with_its_measure = (launch.height - path.launch_height).abs() <= LAUNCH_HEIGHT_SLACK;
        // Whether where each thing goes is known all the way, from here.
        let mut complete = path.thing_count > 0 && !path.things_left_out;
        let mut meets: Option<i32> = None;
        for (place, thing) in path.things().iter().enumerate() {
            if self.is_removed_as_it_comes_out(thing, &launch) {
                // Removed on its first tick, it hits nobody, however far it was followed in
                // the rehearsal; one that plays an ending first hits as that ending does
                // somewhere no path followed.
                complete &= thing.ends_at_once_out_of_bounds;
                continue;
            }
            complete &= thing.was_followed_to_its_end() && level_with_its_measure;
            let segments = path.segments().iter().filter(|segment| segment.thing as usize == place);
            for segment in segments {
                let body = self.body_over(&launch, segment.first_tick, segment.last_tick);
                if Self::stretch_meets(segment, &launch, &body) {
                    meets = Some(meets.map_or(segment.first_tick, |tick| tick.min(segment.first_tick)));
                }
            }
            // What left the screen is told of only as far as it was followed: a body farther
            // ahead than that may be where it goes on to.
            if thing.end == ThingEnd::LeftTheScreen {
                let last = Self::last_tick_of(path, place);
                let body = self.body_over(&launch, thing.first_tick, last);
                complete &= body.far + MEETS_WITHIN < thing.farthest_front;
            }
        }
        match meets {
            Some(tick) => PathVerdict::Meets { tick },
            None if complete => PathVerdict::Misses,
            None => PathVerdict::Unknown,
        }
    }

    /// Where a move begun with `preparation` is launched from, its state beginning
    /// `lands_in - attack.startup` ticks from now after its buttons. `None` for a preparation
    /// that takes its player somewhere no path can be set.
    fn launch(&self, attack: &AttackProfile, lands_in: i32, preparation: Preparation) -> Option<Launch> {
        let me = &self.situation.me;
        let enter = lands_in - attack.startup;
        // Facing away from its opponent in a state the fight turns it around in, its player is
        // turned to face it before its move begins: what it sends goes that way.
        let turned_around = !self.situation.facing_opponent && TURNED_AROUND_IN.contains(&me.body.state);
        let facing_right = me.body.facing_left == turned_around;
        let height = -me.body.spot.y;
        let launch = |begins_in: i32, height: i32, forward: i32| Launch {
            begins_in,
            height,
            forward,
            facing_right,
            faces_opponent: self.situation.facing_opponent || turned_around,
        };
        match preparation {
            Preparation::None | Preparation::Cancel => Some(launch(enter, height, 0)),
            Preparation::Crouch => {
                let crouch = self.mine.mobility().crouch_ticks.unwrap_or(super::CROUCH_TICKS);
                Some(launch(enter + crouch, height, 0))
            }
            Preparation::JumpIn => {
                let jump = &self.my_brief.jump;
                if !jump.measured {
                    return None;
                }
                let ticks = jump.take_off_ticks + jump.rise_ticks;
                Some(launch(
                    ticks + enter,
                    jump.peak_height,
                    self.jump_carries_by(jump.rise_ticks),
                ))
            }
            Preparation::TakeOff | Preparation::FromMode | Preparation::SteerTo { .. } => None,
        }
    }

    /// Whether `thing`, launched from `launch`, comes out past the edge of the screen it is
    /// removed at, as the screen is now, or going out past the stage's wall ahead and the bound
    /// beyond it: it is gone as it comes out.
    fn is_removed_as_it_comes_out(&self, thing: &PathThing, launch: &Launch) -> bool {
        let situation = self.situation;
        let sign = if launch.facing_right { 1 } else { -1 };
        let x = situation.me.body.spot.x + sign * (launch.forward + thing.start_ahead);
        let (left, right) = (situation.screen_left, situation.screen_right);
        let past_the_screen = thing
            .edge_bound
            .filter(|_| left < right)
            .is_some_and(|bound| x > right + bound || x < left - bound);
        let (left, right) = (situation.stage_left, situation.stage_right);
        let past_the_wall = thing
            .stage_bound
            .filter(|_| left < right && thing.goes_forward)
            .is_some_and(|bound| {
                if launch.facing_right {
                    x > right + bound
                } else {
                    x < left - bound
                }
            });
        past_the_screen || past_the_wall
    }

    /// The last tick the thing at `place` was followed to.
    fn last_tick_of(path: &ShotPath, place: usize) -> i32 {
        let segments = path.segments().iter().filter(|segment| segment.thing as usize == place);
        segments.map(|segment| segment.last_tick).max().unwrap_or_default()
    }

    /// Where the opponent's body may be from tick `first` to tick `last` of a move launched
    /// from `launch`, along the move's forward from where it is launched and up from the floor:
    /// anywhere from where it is taken to be now to where it was seen going by then.
    fn body_over(&self, launch: &Launch, first: i32, last: i32) -> BodySpan {
        let situation = self.situation;
        let (from, to) = (launch.begins_in + first, launch.begins_in + last.max(first));
        // How much nearer it may have come by `ticks`: as it was seen walking, and on its jump.
        let drift = |ticks: i32| {
            let on_a_jump = situation.their_jump.map_or(0, |jump| jump.nearer_in(ticks));
            (situation.closing - situation.receding) * ticks / MOTION_FRACTION + on_a_jump
        };
        let (least, most) = [0, drift(from), drift(to)]
            .into_iter()
            .fold((i32::MAX, i32::MIN), |(least, most), drift| {
                (least.min(drift), most.max(drift))
            });
        let far_edge = situation.their_near_edge.max(situation.their_front);
        let (near, far) = (situation.gap - situation.their_near_edge, situation.gap + far_edge);
        let (near, far) = if launch.faces_opponent {
            (near - most, far - least)
        } else {
            (-(far - least), -(near - most))
        };
        let (low, high) = self.heights_over(from, to);
        BodySpan {
            near: near - launch.forward,
            far: far - launch.forward,
            low,
            high,
        }
    }

    /// How low its feet and how high its top may be from `from` ticks from now to `to`.
    fn heights_over(&self, from: i32, to: i32) -> (i32, i32) {
        let situation = self.situation;
        let as_seen = (situation.their_bottom_up, situation.their_top_up);
        let standing = (0, situation.their_body_height);
        let around = |one: (i32, i32), other: (i32, i32)| (one.0.min(other.0), one.1.max(other.1));
        if let Threat::Down { ticks } = situation.threat {
            // Lying until it is taken to be up, and standing after.
            return match (to < ticks, from >= ticks) {
                (true, _) => as_seen,
                (_, true) => standing,
                _ => around(as_seen, standing),
            };
        }
        if let (Some(jump), false) = (situation.their_jump, situation.they_are_aloft) {
            let mut span = (i32::MAX, i32::MIN);
            for tick in from..=to {
                let feet = jump.height_in(tick);
                span = around(span, (feet, feet + situation.their_body_height));
            }
            return span;
        }
        as_seen
    }

    /// Whether `segment`, launched from `launch`, comes within the margin of `body`
    /// over its ticks. Its heights count from where it was launched, up being less than 0.
    fn stretch_meets(segment: &PathSegment, launch: &Launch, body: &BodySpan) -> bool {
        let bounds = segment.bounds;
        let low = launch.height - bounds.bottom;
        let high = launch.height - bounds.top;
        let along = bounds.front >= body.near - MEETS_WITHIN && bounds.back <= body.far + MEETS_WITHIN;
        let level = high >= body.low - MEETS_WITHIN && low <= body.high + MEETS_WITHIN;
        along && level
    }
}
