//! [`OwnTicks`]: what a computer player's own player was on its last ticks.
//!
//! What it reads of an enemy it reads late, and what that enemy's move did to its own player
//! it can only tell by holding the two together on the tick the enemy was seen on: where its
//! own player stood then, what that tick took off it, and whether it was guarding. Its own
//! player as it is now says nothing of a tick some way back. So it keeps a few numbers of
//! each of its own ticks, as many ticks as the latest read goes back and the one before.
//!
//! What the screen showed of a pause is kept here too ([`Freeze`]), tick by tick: it is read
//! as late as the enemies are, and whether a freeze held its own player as its buttons went in
//! is told by it. So is how far the screen moved along the stage on each tick, which tells
//! where its edges were on a tick some way back from where they are now.

use mugen_expressions::StateType;

use crate::commitment::is_guarding;
use crate::life_scale::thousandths_of;
use crate::{Area, Freeze, Sight, LATEST_READ};

/// How many of its own ticks are kept: the latest any level reads, the tick before that one,
/// which is where a hit read on it may have come from, and the tick taken in now.
pub const OWN_TICKS_KEPT: usize = LATEST_READ + 2;

/// What its own player was on one tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnTick {
    /// Around what of its body could be hit.
    pub area: Area,
    /// What the tick took off it, in thousandths of all its life.
    pub damage: i16,
    /// Whether a hit reached it, whether it was in a state of guarding, in what stance it
    /// was, and whether a pause froze the fight and held it, in one byte: there are as many of
    /// these as ticks a level reads late.
    flags: u8,
    /// How many game units the screen's left edge moved along the stage on the tick, from
    /// where it was on the tick before, in the byte the rest leaves free: [`SCREEN_MOVED_UNKNOWN`]
    /// where that isn't known, on the first tick kept and on one it moved farther than a byte
    /// holds.
    screen_moved: i8,
}

/// What [`OwnTick`] keeps where how far the screen moved on its tick isn't known.
const SCREEN_MOVED_UNKNOWN: i8 = i8::MIN;

/// Where [`OwnTick`] keeps that a hit reached it, that it was guarding, from which bit its
/// stance is kept, as the place of its state type among the four, and that a pause froze the
/// fight and held its player.
const STRUCK: u8 = 1;
const GUARDING: u8 = 1 << 1;
const STANCE_SHIFT: u8 = 2;
const FROZEN: u8 = 1 << 4;
const HELD: u8 = 1 << 5;
const STANCES: [StateType; 4] = [
    StateType::Standing,
    StateType::Crouching,
    StateType::Air,
    StateType::LyingDown,
];

impl OwnTick {
    /// What `sight` shows of its own player.
    pub fn of(sight: &Sight) -> Self {
        let me = &sight.me;
        let damage = match sight.damage_taken {
            0 => 0,
            taken => thousandths_of(taken, me.life_maximum).clamp(0, i16::MAX as i32) as i16,
        };
        Self::new(
            me.area,
            damage,
            sight.struck,
            is_guarding(&me.body),
            me.body.state_type,
            sight.freeze,
        )
    }

    pub fn new(area: Area, damage: i16, struck: bool, guarding: bool, state_type: StateType, freeze: Freeze) -> Self {
        let stance = STANCES.iter().position(|stance| *stance == state_type).unwrap_or(0) as u8;
        let freeze = match freeze {
            Freeze::None => 0,
            Freeze::LetMove => FROZEN,
            Freeze::Held => FROZEN | HELD,
        };
        Self {
            area,
            damage,
            flags: (struck as u8 * STRUCK) | (guarding as u8 * GUARDING) | stance << STANCE_SHIFT | freeze,
            screen_moved: SCREEN_MOVED_UNKNOWN,
        }
    }

    /// A hit reached it on the tick, taken or guarded.
    pub const fn struck(&self) -> bool {
        self.flags & STRUCK != 0
    }

    /// It was in a state of guarding.
    pub const fn guarding(&self) -> bool {
        self.flags & GUARDING != 0
    }

    pub const fn state_type(&self) -> StateType {
        STANCES[(self.flags >> STANCE_SHIFT) as usize % STANCES.len()]
    }

    /// What the screen showed of a pause on the tick.
    pub const fn freeze(&self) -> Freeze {
        if self.flags & HELD != 0 {
            Freeze::Held
        } else if self.flags & FROZEN != 0 {
            Freeze::LetMove
        } else {
            Freeze::None
        }
    }

    fn fold(&self, mut fold: impl FnMut(u32)) {
        let area = self.area;
        fold(area.left as u16 as u32 | (area.top as u16 as u32) << 16);
        fold(area.right as u16 as u32 | (area.bottom as u16 as u32) << 16);
        fold(self.damage as u16 as u32 | (self.flags as u32) << 16 | (self.screen_moved as u8 as u32) << 24);
    }
}

/// Its own player on each of its last [`OWN_TICKS_KEPT`] ticks, one taken in on every tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OwnTicks {
    ticks: [OwnTick; OWN_TICKS_KEPT],
    /// The tick the last one taken in is of.
    last: u32,
    /// How many were taken in, up to [`OWN_TICKS_KEPT`].
    count: u8,
    /// Where the screen's left edge was on the stage on the last tick taken in, in game units.
    screen_left: i16,
}

impl Default for OwnTicks {
    fn default() -> Self {
        Self {
            ticks: [OwnTick::default(); OWN_TICKS_KEPT],
            last: 0,
            count: 0,
            screen_left: 0,
        }
    }
}

impl OwnTicks {
    /// Takes in its own player on `tick`, which is the tick after the last one taken in, with
    /// the screen's left edge on the stage then at `screen_left`: a tick that isn't forgets what
    /// was kept, which is of ticks that don't follow on.
    pub fn push(&mut self, tick: u32, mut own: OwnTick, screen_left: i32) {
        if self.count > 0 && tick != self.last.wrapping_add(1) {
            *self = Self::default();
        }
        let screen_left = screen_left.clamp(i16::MIN as i32, i16::MAX as i32);
        let moved = screen_left - self.screen_left as i32;
        own.screen_moved = if self.count > 0 && moved > SCREEN_MOVED_UNKNOWN as i32 && moved <= i8::MAX as i32 {
            moved as i8
        } else {
            SCREEN_MOVED_UNKNOWN
        };
        self.ticks[tick as usize % OWN_TICKS_KEPT] = own;
        self.last = tick;
        self.count = (self.count + 1).min(OWN_TICKS_KEPT as u8);
        self.screen_left = screen_left as i16;
    }

    /// Where the screen's left edge was on the stage on `tick`, while that tick is kept: where
    /// it is on the last tick taken in, less how far it moved on each tick since. `None` where
    /// how far it moved on one of them isn't known.
    pub fn screen_left_on(&self, tick: u32) -> Option<i32> {
        self.on_tick(tick)?;
        let mut left = self.screen_left as i32;
        for later in tick.wrapping_add(1)..=self.last {
            let moved = self.on_tick(later)?.screen_moved;
            if moved == SCREEN_MOVED_UNKNOWN {
                return None;
            }
            left -= moved as i32;
        }
        Some(left)
    }

    /// Its own player on `tick`, while that tick is kept.
    pub fn on_tick(&self, tick: u32) -> Option<&OwnTick> {
        let ago = self.last.checked_sub(tick)?;
        (ago < self.count as u32).then(|| &self.ticks[tick as usize % OWN_TICKS_KEPT])
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.last);
        fold(self.count as u32 | (self.screen_left as u16 as u32) << 16);
        for ago in 0..self.count as u32 {
            if let Some(own) = self.on_tick(self.last - ago) {
                own.fold(&mut fold);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hurt(damage: i16) -> OwnTick {
        OwnTick {
            damage,
            ..OwnTick::default()
        }
    }

    #[test]
    fn each_tick_is_found_by_its_number_while_it_is_kept() {
        let mut own = OwnTicks::default();
        assert!(own.on_tick(0).is_none());
        for tick in 100..200_u32 {
            own.push(tick, hurt(tick as i16), 0);
        }
        assert_eq!(own.on_tick(199).map(|own| own.damage), Some(199));
        let oldest = 200 - OWN_TICKS_KEPT as u32;
        assert_eq!(own.on_tick(oldest).map(|own| own.damage), Some(oldest as i16));
        assert!(own.on_tick(oldest - 1).is_none(), "no longer kept");
        assert!(own.on_tick(200).is_none(), "not yet");
    }

    #[test]
    fn a_tick_keeps_what_was_shown_of_a_pause_beside_the_rest() {
        let area = Area {
            left: -10,
            top: -60,
            right: 10,
            bottom: 0,
        };
        for freeze in [Freeze::None, Freeze::LetMove, Freeze::Held] {
            let own = OwnTick::new(area, 7, true, true, StateType::Crouching, freeze);
            assert_eq!(own.freeze(), freeze);
            assert!(own.struck() && own.guarding(), "{freeze:?}");
            assert_eq!(own.state_type(), StateType::Crouching, "{freeze:?}");
        }
        assert_eq!(
            OwnTick::new(area, 0, false, false, StateType::LyingDown, Freeze::Held).state_type(),
            StateType::LyingDown,
            "the stance's bits are its own"
        );
    }

    /// Where the screen was on a tick kept is told from where it is now and how far it moved
    /// on each tick since, and isn't where one of those moves is more than was kept.
    #[test]
    fn where_the_screen_was_on_a_tick_kept_is_told_back_from_where_it_is() {
        let mut own = OwnTicks::default();
        let lefts = [-160, -158, -150, -150, -170];
        for (tick, left) in (10..).zip(lefts) {
            own.push(tick, hurt(0), left);
        }
        for (tick, left) in (10..).zip(lefts) {
            assert_eq!(own.screen_left_on(tick), Some(left), "tick {tick}");
        }
        assert!(own.screen_left_on(9).is_none(), "not kept");
        own.push(15, hurt(0), 400);
        assert_eq!(own.screen_left_on(15), Some(400));
        assert!(own.screen_left_on(14).is_none(), "a jump farther than kept");
    }

    #[test]
    fn a_tick_that_does_not_follow_on_forgets_the_rest() {
        let mut own = OwnTicks::default();
        own.push(5, hurt(5), 0);
        own.push(6, hurt(6), 0);
        own.push(9, hurt(9), 0);
        assert!(own.on_tick(6).is_none());
        assert_eq!(own.on_tick(9).map(|own| own.damage), Some(9));
    }
}
