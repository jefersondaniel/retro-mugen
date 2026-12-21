//! What a plain action meets on the places a move of the opponent's may begin on, counted as
//! sets of ticks held in one machine word rather than one tick at a time.
//!
//! [`Planner::plain_against`](super::Planner) counts, for each move that stands for a kind of
//! the opponent's attacks, on how many of the places its one start may lie it gets to the player
//! before he can answer it, how many of those find a jump still on the ground, and how many are
//! answered. Every test it makes of a start begun from now on is a threshold on the tick it is
//! begun on, or the player's motion held against the move's reach, which is a threshold too,
//! because a plain action takes its player one way only: each is a run of ticks, worked out once
//! a move, and the counts are those of where the runs meet. Each start before now
//! ([`crate::unseen`]) is worked out in closed form.
//!
//! A set of the window's ticks is one 32-bit word, so that it is one register on the 32-bit
//! targets as well: the counts are a few bitwise operations and a population count, on every
//! target, instead of a loop over the window with a dozen branches a tick.

use std::ops::Range;

use super::{Against, PlainMotion, ANSWER_INPUT_TICKS};
use crate::exchange::WINDOW;
use crate::MOTION_FRACTION;

/// The start of a run of ticks that has none, and the end of one that has none: no tick is
/// before the one or past the other. A hit's timing is what a character's files write, which
/// may be past a billion ticks: nothing a run is moved by is bounded short of what an `i32`
/// holds, and an end moved by it is held there ([`Ticks::sooner`]), which leaves either of
/// these past every tick of the window on its side for every move the counts are made of.
const NO_START: i32 = i32::MIN;
const NO_END: i32 = i32::MAX;

// Every tick of the window has a bit of its own in a set, and one bit is left over, so that the
// ticks below one up to the window's end are a shift that stays inside the word.
const _: () = assert!(WINDOW >= 0 && WINDOW < u32::BITS as i32);

/// Some of the ticks of the window a move may begin on from now: bit `i` stands for the start
/// begun `i` ticks from now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct TickSet(u32);

impl TickSet {
    const NONE: Self = Self(0);

    /// The window's ticks from `from` up to, and not counting, `until`: none where `until` is no
    /// later than `from`.
    fn between(from: i32, until: i32) -> Self {
        let from = from.clamp(0, WINDOW);
        let until = until.clamp(from, WINDOW);
        Self(Self::below(until) & !Self::below(from))
    }

    /// The window's ticks from `tick` on.
    fn from(tick: i32) -> Self {
        Self::between(tick, WINDOW)
    }

    /// The window's ticks before `tick`.
    fn before(tick: i32) -> Self {
        Self::between(0, tick)
    }

    /// Bits `0..tick`, for a `tick` of `0..=WINDOW`.
    fn below(tick: i32) -> u32 {
        (1u32 << tick) - 1
    }

    fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn meeting(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    fn count(self) -> i32 {
        population_count(self.0) as i32
    }
}

/// How many bits of `word` are set: what `u32::count_ones` says, in plain arithmetic. Not
/// `count_ones` itself, as WebAssembly's `i32.popcnt` is a call out of the compiled code in V8 on
/// 32-bit ARM, about five times what these shifts and adds cost there in Chromium 108 on a
/// Cortex-A7. The bits are added in pairs, then in fours, then in bytes, and the four bytes by
/// shifts: summed with the usual multiplication by `0x0101_0101` instead, the form is one LLVM
/// recognises and makes `i32.popcnt` again.
#[inline]
fn population_count(word: u32) -> u32 {
    const EVERY_OTHER_BIT: u32 = 0x5555_5555;
    const EVERY_OTHER_PAIR: u32 = 0x3333_3333;
    const EVERY_OTHER_NIBBLE: u32 = 0x0f0f_0f0f;
    /// The most a count of 32 bits can be, 32, fits the low six bits.
    const COUNT_BITS: u32 = 0x3f;
    let pairs = word - ((word >> 1) & EVERY_OTHER_BIT);
    let nibbles = (pairs & EVERY_OTHER_PAIR) + ((pairs >> 2) & EVERY_OTHER_PAIR);
    let bytes = (nibbles + (nibbles >> 4)) & EVERY_OTHER_NIBBLE;
    let halves = bytes + (bytes >> 8);
    (halves + (halves >> 16)) & COUNT_BITS
}

/// A run of ticks from now, `from` up to and not counting `until`, either end [`NO_START`] or
/// [`NO_END`] where it has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Ticks {
    pub from: i32,
    pub until: i32,
}

impl Ticks {
    const EVERY: Self = Self {
        from: NO_START,
        until: NO_END,
    };
    const NONE: Self = Self { from: 0, until: 0 };

    #[cfg(test)]
    fn contains(&self, tick: i32) -> bool {
        (self.from..self.until).contains(&tick)
    }

    /// The window's ticks a move may begin on and land on one of these, `lands_after` ticks
    /// later.
    fn begun_for(&self, lands_after: i32) -> TickSet {
        // A run with no end has none however late a move lands: `NO_END` is past its last tick,
        // and moved by a landing on the most an `i32` holds it would leave that tick out.
        let until = if self.until == NO_END {
            NO_END
        } else {
            Self::sooner(self.until, lands_after)
        };
        TickSet::between(Self::sooner(self.from, lands_after), until)
    }

    /// `end`, one end of a run, `ticks` sooner, held at the most an `i32` holds: one moved past
    /// that stays past every tick of the window on the same side, where it is clamped. No start,
    /// the least an `i32` holds, moved by any landing stays at or before the window's first
    /// tick, which a start includes.
    #[inline]
    fn sooner(end: i32, ticks: i32) -> i32 {
        end.saturating_sub(ticks)
    }
}

/// `value`, worked out in 64 bits from ticks of 32, as the nearest an `i32` holds: a tick past
/// that is past every tick a count looks at, on the same side.
#[inline]
fn nearest_tick(value: i64) -> i32 {
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl PlainMotion {
    /// The ticks by which it has taken its player at least `short_by` game units nearer the
    /// opponent: those on which a move that far short of him reaches him. The player goes one way
    /// only, so they are a run, from a tick on when he goes nearer, up to one when he goes away.
    ///
    /// [`PlainMotion::moved_by`] is `pace × moving / MOTION_FRACTION`, rounded toward 0, where
    /// `moving` is how many of the ticks it moves on are past: from 0 up to all of them.
    pub(super) fn reaching(&self, short_by: i32) -> Ticks {
        let ticks_moving = self.moves_until.max(self.moves_from) - self.moves_from;
        // How far it has taken its player once every tick it moves on is past, reckoned as
        // `moved_by` reckons it, with the same product. Past the tests against it, no product
        // below is larger than that one, so all of them fit the 32 bits `moved_by` works in: a
        // division of 64 bits is a call into the runtime on a 32-bit processor, and in
        // WebAssembly run there.
        let farthest = self.pace * ticks_moving / MOTION_FRACTION;
        let pace = self.pace;
        if pace > 0 {
            if short_by <= 0 {
                return Ticks::EVERY;
            }
            if short_by > farthest {
                return Ticks::NONE;
            }
            // Rounded down, it is at least `short_by` once `pace × moving` is at least
            // `short_by × MOTION_FRACTION`, which is no more than `pace × ticks_moving` here.
            let moving = (short_by * MOTION_FRACTION - 1) / pace + 1;
            return Ticks {
                from: self.moves_from + moving,
                until: NO_END,
            };
        }
        if pace < 0 {
            if short_by > 0 {
                return Ticks::NONE;
            }
            if short_by <= farthest {
                return Ticks::EVERY;
            }
            // Rounded toward 0, it is `-(|pace| × moving / MOTION_FRACTION)` rounded down, which
            // is at least `short_by` while `|pace| × moving` is less than `(1 - short_by) ×
            // MOTION_FRACTION`: no more than `|pace| × ticks_moving + MOTION_FRACTION` here, and
            // reached before the last tick it moves on.
            let most = (MOTION_FRACTION * (1 - short_by) - 1) / -pace;
            return Ticks {
                from: NO_START,
                until: self.moves_from + most + 1,
            };
        }
        if short_by <= 0 {
            Ticks::EVERY
        } else {
            Ticks::NONE
        }
    }
}

/// What a plain action brings to every count: the same whichever move of the opponent's it is
/// weighed against.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlainTiming {
    pub motion: PlainMotion,
    /// It is a jump; its player is in the air already.
    pub jumps: bool,
    pub already_up: bool,
    /// Ticks from asking for a jump until its player is in the air, and in the air.
    pub take_off_ticks: i32,
    pub air_ticks: i32,
    /// The level's observation delay, in ticks.
    pub delay: i32,
}

/// On how many places a move's one start may lie it gets to the player before he can answer it,
/// how many of those find him on the ground before a jump has left it, and how many are answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct TickCounts {
    pub exposed: i32,
    pub on_the_ground: i32,
    pub answered: i32,
}

impl TickCounts {
    /// Counts one start that meets the player: `answered` by then or not, and, when it isn't,
    /// whether it finds him `standing` where a jump hasn't left the ground yet or comes down.
    fn add(&mut self, answered: bool, standing: bool) {
        if answered {
            self.answered += 1;
        } else {
            self.exposed += 1;
            self.on_the_ground += i32::from(standing);
        }
    }
}

impl PlainTiming {
    /// What `against` comes to on each place its one start may lie, counted: begun on each tick
    /// of the window, and on each unseen tick before now. What is begun after the action is over
    /// finds the player standing where it ended. Begun before now, still starting, it lands when
    /// it would; active now, it meets the player on the first of its active ticks left on which
    /// the player, as this action takes him, is where it reaches and can be hit by it there; over,
    /// it touches nothing more. The starts `priced_apart`, from now on, are those a take-off's
    /// landing is priced for on its own, and are no part of the counts.
    pub(super) fn count(&self, against: &Against, priced_apart: Option<Range<i32>>) -> TickCounts {
        let theirs = &against.theirs;
        let lands_after = theirs.lands_after;
        let taking_off = self.jumps && !self.already_up;
        let reach = self.motion.reaching(theirs.short_by);
        // What lands before a jump is up catches it where it stands; and what stays where it was
        // put catches it coming down there, when it is begun late enough to last until then.
        let down_at = if self.already_up { 0 } else { self.take_off_ticks } + self.air_ticks;
        let lands_in_it = self.jumps && against.stays_put && self.motion.moved_by(down_at) <= against.past_it_after;
        // The timeline's ticks, a jump's and the move's, each fit an `i32`; what they add up to
        // or leave may not, and is worked out in 64 bits, or held at the most an `i32` holds,
        // either of which leaves it past every tick looked at where it is past that. Worked out
        // only where it is read.
        let landed_in_it_from = if lands_in_it {
            nearest_tick(i64::from(down_at) - i64::from(lands_after) - i64::from(theirs.active) + 1)
        } else {
            NO_END
        };
        // Seen, given time to answer and put the answer in, a start is answered by the tick it
        // lands on: the delay and the input both come after it is begun, so it is answered when
        // it takes longer than those to land, and lands no sooner than the player can answer.
        let answers_in_time = lands_after >= self.delay + ANSWER_INPUT_TICKS;

        // Begun from now on: it lands `lands_after` later, and reaches where the action has
        // taken the player by then, or once its own player has walked in.
        let mut met = reach.begun_for(lands_after).with(TickSet::from(theirs.reaches_from));
        if taking_off {
            if let Some(starts) = priced_apart {
                met = met.without(TickSet::between(starts.start, starts.end));
            }
        }
        let answered = if answers_in_time {
            TickSet::from((self.motion.answers_from + ANSWER_INPUT_TICKS).saturating_sub(lands_after))
        } else {
            TickSet::NONE
        };
        let mut standing = TickSet::NONE;
        if taking_off {
            standing = TickSet::before(self.take_off_ticks.saturating_sub(lands_after));
        }
        if lands_in_it {
            standing = standing.with(TickSet::from(landed_in_it_from));
        }
        let unanswered = met.without(answered);
        let mut counts = TickCounts {
            exposed: unanswered.count(),
            on_the_ground: unanswered.meeting(standing).count(),
            answered: met.meeting(answered).count(),
        };

        // Begun before now, unseen: each start's tick of contact, if it has one, as
        // [`crate::unseen::PastContacts`] tells it.
        if theirs.unseen <= 0 {
            return counts;
        }
        let reach_now = if theirs.reaches_from <= 0 { Ticks::EVERY } else { reach };
        let hittable = Hittable::of(self, theirs.needs_ground);
        let active = theirs.active.max(1);
        // A start whose last active tick was before now has no tick of contact left: the first
        // that has one is begun `lands_after + active - 1` ticks before now.
        let first_still_active = (1 - active).saturating_sub(lands_after);
        for begun in (-theirs.unseen).max(first_still_active)..0 {
            let first = begun + lands_after;
            let (from, until) = (first.max(0), first + active);
            debug_assert!(from < until, "begun {begun} is still active from now");
            let lands = if until > hittable.unknown_from {
                // Some tick of it has nothing saying where he is: its first one from now, if it
                // reaches him there.
                if from < reach_now.from || from >= reach_now.until {
                    continue;
                }
                from
            } else {
                let lands = from.max(reach_now.from);
                if lands >= until.min(reach_now.until).min(hittable.hittable_until) {
                    continue;
                }
                lands
            };
            let answered_at = (begun + self.delay).max(self.motion.answers_from) + ANSWER_INPUT_TICKS;
            let standing = (taking_off && lands < self.take_off_ticks) || (lands_in_it && begun >= landed_in_it_from);
            counts.add(lands >= answered_at, standing);
        }
        counts
    }
}

/// Where a move begun before now can hit the player, on each tick from now, as the action takes
/// him: on the ticks before `hittable_until`; on none from then; and on the ticks from
/// `unknown_from` on nothing says. A move that hits anyone anywhere can hit him on every tick; a
/// low or a throw can't once a jump is up, and nothing says when one already up comes down, or
/// when a jump whose touchdown wasn't measured lands.
#[derive(Clone, Copy, Debug)]
struct Hittable {
    hittable_until: i32,
    unknown_from: i32,
}

impl Hittable {
    fn of(timing: &PlainTiming, needs_ground: bool) -> Self {
        if !needs_ground || !(timing.jumps || timing.already_up) {
            return Self {
                hittable_until: NO_END,
                unknown_from: NO_END,
            };
        }
        if timing.already_up {
            return Self {
                hittable_until: NO_START,
                unknown_from: NO_START,
            };
        }
        Self {
            hittable_until: timing.take_off_ticks,
            unknown_from: timing.take_off_ticks + timing.air_ticks.max(0),
        }
    }
}

/// The count as it was made one tick at a time, kept for the tests to hold [`PlainTiming::count`]
/// to.
#[cfg(test)]
pub(super) fn count_tick_by_tick(
    timing: &PlainTiming,
    against: &Against,
    priced_apart: Option<Range<i32>>,
) -> TickCounts {
    use crate::unseen::{contact_tick, PastContacts};
    let PlainTiming {
        motion,
        jumps,
        already_up,
        delay,
        ..
    } = *timing;
    let (take_off_ticks, air_ticks) = (timing.take_off_ticks, timing.air_ticks);
    let theirs = &against.theirs;
    let (mut exposed, mut on_the_ground, mut answered) = (0, 0, 0);
    let priced_apart_starts = priced_apart;
    // Where the player can be hit by it, and is where it reaches, on each tick
    // from now: what a start before now meets him on.
    let hittable = |tick: i32| -> Option<bool> {
        if !theirs.needs_ground || !(jumps || already_up) {
            return Some(true);
        }
        if already_up {
            // Up already: nothing here says when he comes down.
            return None;
        }
        if tick < take_off_ticks {
            return Some(true);
        }
        if tick < take_off_ticks + air_ticks {
            return Some(false);
        }
        // A landing with no measured touchdown: can't tell.
        None
    };
    let reaches_at = |tick: i32| theirs.short_by <= motion.moved_by(tick) || theirs.reaches_from <= 0;
    let mut past_contacts = PastContacts::new(theirs.lands_after, theirs.active, reaches_at, hittable);
    // Begun on each tick of the window; what is begun after the action is
    // over finds the player standing where it ended. And on each unseen tick
    // before now: still starting, it lands when it
    // would; active now, it meets the player on the first of its active ticks
    // left on which the player, as this action takes him, is where it reaches
    // and can be hit by it there; over, it touches nothing more.
    for begun in -theirs.unseen..WINDOW {
        let lands = if begun < 0 {
            let Some(lands) = past_contacts.of(begun) else {
                continue;
            };
            lands
        } else {
            let Some(lands) = contact_tick(begun, theirs.lands_after, theirs.active) else {
                continue;
            };
            let reaches = theirs.short_by <= motion.moved_by(lands) || begun.max(0) >= theirs.reaches_from;
            if !reaches {
                continue;
            }
            lands
        };
        // What its landing is priced for is no part of this count: starts begun
        // now or later only (starts before now are never in the landing span of a
        // take-off being weighed).
        let priced_apart = priced_apart_starts
            .as_ref()
            .is_some_and(|starts| starts.contains(&begun));
        if jumps && !already_up && priced_apart {
            continue;
        }
        let answered_at = (begun + delay).max(motion.answers_from) + ANSWER_INPUT_TICKS;
        let down_at = if already_up { 0 } else { take_off_ticks } + air_ticks;
        // And by what stays where it was put until it comes down there.
        let landed_in_it = jumps
            && against.stays_put
            && begun + theirs.lands_after + theirs.active > down_at
            && motion.moved_by(down_at) <= against.past_it_after;
        if lands >= answered_at {
            answered += 1;
        } else if (jumps && !already_up && lands < take_off_ticks) || landed_in_it {
            // A jump is caught where it stands by what lands before it is up.
            exposed += 1;
            on_the_ground += 1;
        } else {
            exposed += 1;
        }
    }
    TickCounts {
        exposed,
        on_the_ground,
        answered,
    }
}

#[cfg(test)]
mod tests {
    use mugen_random::Random;

    use super::*;
    use crate::exchange::{Theirs, NEVER};

    /// Draws one of `values`.
    fn one_of<const COUNT: usize>(random: &mut Random, values: [i32; COUNT]) -> i32 {
        values[random.new_int(0, COUNT as i32 - 1) as usize]
    }

    fn either(random: &mut Random) -> bool {
        random.new_int(0, 1) == 1
    }

    /// The most ticks before now a start is placed on: the observation delay of the slowest
    /// level, and the most a delay of a level can be.
    const MOST_UNSEEN: i32 = 30;
    const MOST_DELAY: i32 = u8::MAX as i32;

    /// Ticks farther from now than a billion either way and up to what an `i32` holds, which a
    /// character's files may write, as a hit's timing, or reach as a sum of them.
    const BEYOND_FAR: [i32; 6] = [
        i32::MAX / 2 + 1,
        i32::MAX / 2 + 100,
        1_500_000_000,
        2_000_000_000,
        i32::MAX - 100,
        i32::MAX,
    ];

    /// One of `values` or of their negations, or of [`BEYOND_FAR`] or theirs.
    fn far_one_of<const COUNT: usize>(random: &mut Random, values: [i32; COUNT]) -> i32 {
        let value = if either(random) {
            one_of(random, values)
        } else {
            one_of(random, BEYOND_FAR)
        };
        if either(random) {
            value
        } else {
            value.saturating_neg()
        }
    }

    /// The soonest and the latest a move may land after its start for the count one tick at a
    /// time to take it without overflowing, `unseen` ticks of it before now, `active` ticks
    /// long, where its landing on what stays put is summed (`lands_in_it`, of a jump against
    /// what stays put). Each start of the window, the last `WINDOW - 1` ticks from now, lands
    /// `lands_after` after it; each start before now, from `unseen` ticks before now, lands as
    /// soon and, for all its active ticks, is over by `lands_after - 1 + active`; and where its
    /// landing on what stays put is summed, every start's `begun + lands_after + active` is.
    fn landings_taken(unseen: i32, active: i32, sums_the_landing: bool) -> (i64, i64) {
        let (unseen, active) = (i64::from(unseen), i64::from(active));
        let mut lowest = i64::from(i32::MIN) + unseen;
        let mut latest = i64::from(i32::MAX) - i64::from(WINDOW - 1);
        if unseen > 0 {
            latest = latest.min(i64::from(i32::MAX) + 1 - active.max(1));
        }
        if sums_the_landing {
            lowest -= active.min(0);
            latest = latest.min(i64::from(i32::MAX) - i64::from(WINDOW - 1) - active.max(0));
        }
        (lowest, latest)
    }

    /// `value` brought into `low..=high`, worked out without overflowing.
    fn within(value: i64, low: i64, high: i64) -> i32 {
        value.clamp(low, high) as i32
    }

    /// A plain action and a move of the opponent's of every kind the planner makes: walks, waits,
    /// guards and jumps, from the ground or the air, toward the opponent or away at any pace, and
    /// moves near and far, quick and slow, never reaching or reaching from some tick on, seen late
    /// or not. Its timings, a jump's ticks and the move's, go out to the most the count one tick
    /// at a time takes without overflowing, either way, and often past a billion: a hit's timing
    /// is what a character's files write, which may be past a billion ticks.
    fn drawn(random: &mut Random) -> (PlainTiming, Against, Option<Range<i32>>) {
        let moves_from = one_of(random, [0, 0, 1, 3, 6]);
        let motion = PlainMotion {
            pace: one_of(random, [-96, -80, -33, -17, -16, -1, 0, 0, 1, 15, 16, 33, 48, 96, 160]),
            moves_from,
            moves_until: one_of(random, [0, 2, 5, 8, 12, 24, 46, 52]),
            // Answered one tick after it is answered from, at the latest the last tick there is.
            answers_from: match random.new_int(0, 3) {
                0 => one_of(
                    random,
                    [NEVER, i32::MAX / 2 + 1, 2_000_000_000, i32::MAX - ANSWER_INPUT_TICKS],
                ),
                _ => one_of(random, [0, 3, 5, 8, 12, 25, 46, 52]),
            },
            landing_priced_apart: None,
        };
        let take_off_ticks = moves_from.max(match random.new_int(0, 3) {
            0 => one_of(random, [NEVER, i32::MAX / 2 + 1, 2_000_000_000, i32::MAX]),
            _ => one_of(random, [0, 1, 3, 4, 6]),
        });
        // Its landing, a tick of its own, after the take-off.
        let air_ticks = match random.new_int(0, 3) {
            0 => far_one_of(random, [NEVER, 1, 40]),
            _ => one_of(random, [-3, -1, 0, 1, 12, 20, 34, 40, 46]),
        };
        let air_ticks = within(
            i64::from(air_ticks),
            i64::from(i32::MIN),
            i64::from(i32::MAX) - i64::from(take_off_ticks),
        );
        let timing = PlainTiming {
            motion,
            jumps: either(random),
            already_up: either(random),
            take_off_ticks,
            air_ticks,
            delay: match random.new_int(0, 7) {
                0 => MOST_DELAY,
                _ => random.new_int(0, 30),
            },
        };
        let unseen = match random.new_int(0, 5) {
            0 | 1 => 0,
            2 => MOST_UNSEEN,
            3 => MOST_DELAY,
            _ => random.new_int(0, MOST_UNSEEN),
        };
        // A move active for long is drawn landing either as long before now, so that some of it
        // is left, or with nothing begun before now: the count one tick at a time looks at each
        // of its active ticks before now.
        let small_active = [0, 1, 2, 3, 5, 8, 14, 20, 30];
        let large_active = [NEVER, i32::MAX / 2 + 1, 2_000_000_000, i32::MAX - 100];
        let (active, lands_after, unseen) = match random.new_int(0, 5) {
            0 => {
                let active = one_of(random, large_active);
                (active, -active + random.new_int(-40, 40), unseen)
            }
            1 => {
                let active = one_of(random, large_active);
                (active, far_one_of(random, [NEVER, 1, 9, 40]), 0)
            }
            2 | 3 => (
                one_of(random, small_active).min(one_of(random, [-5, i32::MAX])),
                far_one_of(random, [NEVER, -40, -1, 0, 1, 9, 30]),
                unseen,
            ),
            4 => (
                one_of(random, small_active).min(one_of(random, [-5, i32::MAX])),
                // The last ticks an `i32` holds, and the first, which the loop may take as they are.
                if either(random) {
                    i32::MAX - random.new_int(0, WINDOW + 1)
                } else {
                    i32::MIN + random.new_int(0, 3)
                },
                if either(random) { 0 } else { unseen },
            ),
            _ => (
                one_of(random, small_active),
                one_of(
                    random,
                    [-NEVER, -40, -5, -1, 0, 1, 2, 4, 6, 9, 12, 15, 20, 26, 30, 40, NEVER],
                ),
                unseen,
            ),
        };
        let stays_put = either(random);
        let (lowest, latest) = landings_taken(unseen, active, timing.jumps && stays_put);
        let lands_after = within(i64::from(lands_after), lowest, latest);
        let theirs = Theirs {
            lands_after,
            active,
            free_after: 0,
            short_by: one_of(
                random,
                [
                    i32::MIN,
                    -NEVER,
                    -200,
                    -60,
                    -17,
                    -1,
                    0,
                    1,
                    2,
                    7,
                    10,
                    23,
                    37,
                    60,
                    100,
                    300,
                    NEVER,
                    i32::MAX,
                ],
            ),
            reaches_from: match random.new_int(0, 3) {
                0 => far_one_of(random, [NEVER, 0, 5]),
                _ => one_of(random, [-3, 0, 0, 1, 5, 12, 23, 24, 30, NEVER]),
            },
            needs_ground: either(random),
            unseen,
        };
        let against = Against {
            theirs,
            stays_put,
            past_it_after: one_of(random, [i32::MIN, -NEVER, -40, -1, 0, 1, 15, 60, NEVER, i32::MAX]),
            ..Against::default()
        };
        let priced_apart = if either(random) {
            // Starts from now on: those before now are never in the landing span of a take-off.
            let start = one_of(random, [0, 0, 2, 5, 10, 23]);
            Some(start..start.max(one_of(random, [0, 1, 4, 9, 17, 24, 30, NEVER, i32::MAX])))
        } else {
            None
        };
        (timing, against, priced_apart)
    }

    #[test]
    fn counted_as_sets_the_ticks_come_to_what_they_came_to_one_at_a_time() {
        let mut random = Random::new(0x5eed);
        for case in 0..400_000 {
            let (timing, against, priced_apart) = drawn(&mut random);
            assert_eq!(
                timing.count(&against, priced_apart.clone()),
                count_tick_by_tick(&timing, &against, priced_apart.clone()),
                "case {case}: {timing:?} {:?} stays put {} past it after {} priced apart {priced_apart:?}",
                against.theirs,
                against.stays_put,
                against.past_it_after,
            );
        }
    }

    #[test]
    fn the_ticks_a_motion_reaches_on_are_those_it_has_moved_far_enough_by() {
        for pace in (-100..=100).chain([-4096, -1000, -333, 333, 1000, 4096]) {
            for moves_from in [0, 3, 6] {
                for moves_until in [0, 2, 6, 12, 40, 240] {
                    let motion = PlainMotion {
                        pace,
                        moves_from,
                        moves_until,
                        answers_from: 0,
                        landing_priced_apart: None,
                    };
                    for short_by in (-300..=300).chain([-NEVER, NEVER]) {
                        let reach = motion.reaching(short_by);
                        for tick in -10..60 {
                            assert_eq!(
                                reach.contains(tick),
                                short_by <= motion.moved_by(tick),
                                "pace {pace} from {moves_from} until {moves_until} short by {short_by} tick {tick}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_population_count_in_shifts_and_adds_is_what_count_ones_says() {
        // Every value of each half of the word, with the other half empty and full.
        for half in 0..=u32::from(u16::MAX) {
            for word in [half, half << 16, half | 0xffff_0000, (half << 16) | 0xffff] {
                assert_eq!(population_count(word), word.count_ones(), "{word:#x}");
            }
        }
        // And a wide draw of whole words.
        let mut random = Random::new(0x0b17);
        for _ in 0..1_000_000 {
            let word = (random.new_int(0, i32::MAX) as u32) ^ ((random.new_int(0, 1) as u32) << 31);
            assert_eq!(population_count(word), word.count_ones(), "{word:#x}");
        }
        assert_eq!(population_count(u32::MAX), 32);
    }

    #[test]
    fn a_set_of_ticks_holds_those_of_the_window_in_its_run() {
        assert_eq!(TickSet::between(-5, 100).count(), WINDOW);
        assert_eq!(TickSet::between(3, 7).count(), 4);
        assert_eq!(TickSet::between(7, 3), TickSet::NONE);
        assert_eq!(TickSet::from(NEVER), TickSet::NONE);
        assert_eq!(TickSet::before(-NEVER), TickSet::NONE);
        assert_eq!(TickSet::from(20).with(TickSet::before(2)).count(), 6);
        assert_eq!(TickSet::from(2).without(TickSet::from(5)).count(), 3);
        assert_eq!(TickSet::from(2).meeting(TickSet::before(5)).count(), 3);
    }

    #[test]
    fn a_run_with_no_end_has_none_however_far_a_move_lands() {
        let window = TickSet::between(0, WINDOW);
        // As late as a move the counts are made of lands: on the window's last tick, at the most
        // an `i32` holds. And as soon, at the least.
        let latest = i32::MAX - (WINDOW - 1);
        let mut landings = vec![-2_000_000_000, -NEVER, -1, 0, 1, NEVER, 2_000_000_000];
        landings.extend(latest - WINDOW..=latest);
        landings.extend(i32::MIN..=i32::MIN + WINDOW);
        for lands_after in landings {
            assert_eq!(
                Ticks::EVERY.begun_for(lands_after),
                window,
                "landing {lands_after} after"
            );
            // From a tick on: a move landing later than the window's end is begun on every tick of
            // it, one landing sooner than its start on none.
            let sooner = (5 - i64::from(lands_after)).clamp(0, i64::from(WINDOW)) as i32;
            let from_five = Ticks { from: 5, until: NO_END };
            assert_eq!(
                from_five.begun_for(lands_after),
                TickSet::from(sooner),
                "landing {lands_after} after"
            );
            let until_five = Ticks {
                from: NO_START,
                until: 5,
            };
            assert_eq!(
                until_five.begun_for(lands_after),
                TickSet::before(sooner),
                "landing {lands_after} after"
            );
        }
        assert_eq!(Ticks { from: 5, until: NO_END }.begun_for(i32::MIN), TickSet::NONE);
        assert_eq!(Ticks { from: 5, until: NO_END }.begun_for(latest), window);
        assert_eq!(
            Ticks {
                from: NO_START,
                until: 5
            }
            .begun_for(latest),
            TickSet::NONE
        );
        assert_eq!(
            Ticks {
                from: NO_START,
                until: 5
            }
            .begun_for(i32::MIN),
            window
        );
    }
}
