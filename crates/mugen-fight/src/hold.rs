//! [`Hold`]: one player held in place by another, and how holds start, place whom they hold, and
//! end.

use mugen_expressions::cell;
use mugen_geometry::GameVector;

use crate::fight_tick::FightWorld;
use crate::player_slots::SlotFlags;
use crate::state_digest::{StateDigest, StateHasher};
use crate::{Facing, Player};

/// What holds a player in place: a `TargetBind`, a `BindToTarget` or a hit's `snap` of one that
/// has it as a target, or, for a helper, its own `BindToParent` or `BindToRoot`. It is kept by the
/// one held, so one is held by one holder at a time.
///
/// Whatever made it, it holds its player as a target while its holder has it as one, and ends once
/// the holder lets go of that target; else it holds a helper to its family. Follows Ikemen-GO.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hold {
    /// The `ID` of the one it goes with, which outlives where that one is among players.
    pub holder_id: i32,
    /// From the holder's axis, `x` forward of where it faces, in game units. An axis without one
    /// isn't held.
    pub offset_x: Option<f64>,
    pub offset_y: Option<f64>,
    pub facing: HeldFacing,
    pub time: HoldTime,
}

/// Which way one held faces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeldFacing {
    /// As it did.
    Own,
    /// As its holder does on each tick.
    AsHolder,
    /// The other way than its holder.
    AgainstHolder,
}

/// How long more a hold lasts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoldTime {
    /// More ticks of being put in place, at least one.
    Ticks(i32),
    /// Until something ends it.
    WithoutEnd,
    /// Over: the one held is put in place no more, and is let go of on its holder's next tick.
    RanOut,
}

impl HoldTime {
    /// What a controller's `time` says: any below 0 holds without end, and 0 holds nothing.
    pub(crate) fn of_controller(time: i32) -> Option<Self> {
        match time {
            0 => None,
            1.. => Some(Self::Ticks(time)),
            _ => Some(Self::WithoutEnd),
        }
    }

    /// A tick less.
    fn counted_down(self) -> Self {
        match self {
            Self::Ticks(..=1) => Self::RanOut,
            Self::Ticks(left) => Self::Ticks(left - 1),
            other => other,
        }
    }
}

impl HeldFacing {
    /// What `facing` of `BindToParent` and `BindToRoot` says.
    pub(crate) fn of_controller(facing: i32) -> Self {
        match facing.signum() {
            1 => Self::AsHolder,
            -1 => Self::AgainstHolder,
            _ => Self::Own,
        }
    }
}

impl Hold {
    /// Whether it keeps its player from moving by its velocity across, and up and down: on the axes
    /// it holds, until its time is over.
    pub(crate) fn keeps_still_x(&self) -> bool {
        self.offset_x.is_some() && self.time != HoldTime::RanOut
    }

    pub(crate) fn keeps_still_y(&self) -> bool {
        self.offset_y.is_some() && self.time != HoldTime::RanOut
    }

    /// Puts `held` where this holds it from `holder`.
    fn place(&self, held: &mut Player, holder: &HolderPlace) {
        if let Some(x) = self.offset_x {
            held.position.x = holder.position.x + x * holder.facing.sign() as f64;
        }
        if let Some(y) = self.offset_y {
            held.position.y = holder.position.y + y;
        }
        match self.facing {
            HeldFacing::Own => {}
            HeldFacing::AsHolder => held.set_facing(holder.facing),
            HeldFacing::AgainstHolder => held.set_facing(holder.facing.turned()),
        }
    }

    /// `held` takes the velocity of the holder that takes it along, on the axes it is held on, and
    /// where a hit was to move it along them no longer counts.
    fn take_along(&self, held: &mut Player, holder: &HolderPlace) {
        if self.offset_x.is_some() {
            held.velocity.x = holder.velocity.x;
            held.get_hit.offset.x = 0.0;
        }
        if self.offset_y.is_some() {
            held.velocity.y = holder.velocity.y;
            held.get_hit.offset.y = 0.0;
        }
    }
}

/// Where a holder is, and how it moves.
struct HolderPlace {
    position: GameVector,
    velocity: GameVector,
    facing: Facing,
}

impl HolderPlace {
    fn of(player: &Player) -> Self {
        Self {
            position: player.position,
            velocity: player.velocity,
            facing: player.facing,
        }
    }
}

impl FightWorld<'_> {
    /// The player in `holder` holds its target in `held` at `offset` from itself, on the axes that
    /// has, for `time`, or, for no time, holds it no more. Follows Ikemen-GO: for no time too, what
    /// the target held it by ends.
    pub(crate) fn hold_target(&mut self, holder: usize, held: usize, offset: [Option<f64>; 2], time: Option<HoldTime>) {
        match time {
            Some(time) => {
                let [offset_x, offset_y] = offset;
                let hold = Hold {
                    holder_id: self.players[holder].cells[cell::ID],
                    offset_x,
                    offset_y,
                    facing: HeldFacing::Own,
                    time,
                };
                self.take_hold(holder, held, Some(hold));
            }
            None => {
                self.end_hold(held, holder);
                self.end_hold(holder, held);
            }
        }
    }

    /// `hold`, or nothing for none, takes the place of whatever held the player in `held`, and what
    /// that player held the one in `holder` by ends, as two can't hold each other. Follows Ikemen-GO.
    pub(crate) fn take_hold(&mut self, holder: usize, held: usize, hold: Option<Hold>) {
        self.end_hold(held, holder);
        self.players[held].hold = hold;
    }

    /// The player in `holder` holds the one in `held` no more, if it does.
    pub(crate) fn end_hold(&mut self, holder: usize, held: usize) {
        let holder_id = self.players[holder].cells[cell::ID];
        let hold = &mut self.players[held].hold;
        *hold = hold.filter(|hold| hold.holder_id != holder_id);
    }

    /// Whoever the player with `holder_id` holds is let go of, as it is gone.
    pub(crate) fn end_holds_of(&mut self, holder_id: i32) {
        for held in self.players.reached_mut() {
            held.hold = held.hold.filter(|hold| hold.holder_id != holder_id);
        }
    }

    /// Who holds the player in `held` as a target, if anyone does.
    pub(crate) fn holder_of_target(&self, held: usize) -> Option<usize> {
        let held = &self.players[held];
        self.player_with_id(held.hold?.holder_id)
            .filter(|holder| self.players[*holder].attack.target(held.id()).is_some())
    }

    /// At the end of the tick of the player in `holder`, the targets it holds go where it holds
    /// them, on the axes it holds them on, and take its velocity there; those whose time ran out
    /// before are let go of. Follows Ikemen-GO:
    ///
    /// - Every target held is put in place, whatever its state: one that has left its get-hit
    ///   states is let go of with the holder's other targets at the end of the tick, not here.
    /// - The offset across is forward of the way the holder faces now, for a `TargetBind` and a
    ///   hit's `snap` alike: a holder that turns takes its targets round with it.
    pub(crate) fn place_held_targets(&mut self, holder: usize) {
        let holder_id = self.players[holder].cells[cell::ID];
        let place = HolderPlace::of(&self.players[holder]);
        for index in 0..self.players[holder].attack.targets.len() {
            let target = self.players[holder].attack.targets[index].id;
            let Some(held) = self.player_with_id(target) else {
                continue;
            };
            let held = &mut self.players[held];
            let Some(hold) = held.hold.filter(|hold| hold.holder_id == holder_id) else {
                continue;
            };
            if hold.time == HoldTime::RanOut {
                held.hold = None;
                continue;
            }
            hold.place(held, &place);
            hold.take_along(held, &place);
        }
    }

    /// Puts helpers where their `BindToParent` or `BindToRoot` holds them, once everyone has
    /// moved, in slot order, but those held as targets, which their holders have put in place.
    ///
    /// A helper a pause stops, which `runs` doesn't mark, isn't put in place, and can jump once the
    /// pause is over. Follows Ikemen-GO.
    ///
    /// Being put there is all it does: the helper isn't kept on the stage then, and the
    /// camera doesn't move for it, so hits this tick find it where it is held, past the
    /// stage's edge if that is where. The camera's step later in the tick keeps it on the stage as
    /// it does everyone. Follows Ikemen-GO.
    pub(crate) fn place_helpers_held_to_family(&mut self, runs: &SlotFlags) {
        for (slot, _) in runs
            .iter()
            .enumerate()
            .take(self.players.reach())
            .skip(self.players.root_count())
            .filter(|(_, runs)| **runs)
        {
            let player = &self.players[slot];
            let Some(hold) = player.hold.filter(|_| player.in_use) else {
                continue;
            };
            if self.holder_of_target(slot).is_some() {
                continue;
            }
            let Some(holder) = self.player_with_id(hold.holder_id) else {
                continue;
            };
            let place = HolderPlace::of(&self.players[holder]);
            hold.place(&mut self.players[slot], &place);
        }
    }

    /// Counts a tick off every hold, once the hits of the tick have been looked for: that of a target
    /// on the ticks its holder runs, a helper's to its family on those the helper does, as a pause
    /// stops the time with whoever it stops. A hold on a target that is over goes on its holder's
    /// next tick, so that it is still read until then; one to the family goes at once, and so does
    /// one to someone who has gone. Follows Ikemen-GO.
    pub(crate) fn count_down_holds(&mut self) {
        for held in 0..self.players.reach() {
            let Some(hold) = self.players[held].hold.filter(|_| self.players[held].in_use) else {
                continue;
            };
            let target_holder = self.holder_of_target(held);
            let counts = self.runs[target_holder.unwrap_or(held)];
            let time = if counts { hold.time.counted_down() } else { hold.time };
            let is_over =
                target_holder.is_none() && (time == HoldTime::RanOut || self.player_with_id(hold.holder_id).is_none());
            self.players[held].hold = (!is_over).then_some(Hold { time, ..hold });
        }
    }
}

crate::digest_fields!(Hold {
    holder_id,
    offset_x,
    offset_y,
    facing,
    time,
});
crate::digest_variants!(HeldFacing {
    Own => 0,
    AsHolder => 1,
    AgainstHolder => 2,
});

impl StateDigest for HoldTime {
    fn digest_into(&self, hasher: &mut StateHasher) {
        match self {
            Self::Ticks(left) => {
                hasher.write_word(0);
                left.digest_into(hasher);
            }
            Self::WithoutEnd => hasher.write_word(1),
            Self::RanOut => hasher.write_word(2),
        }
    }
}
