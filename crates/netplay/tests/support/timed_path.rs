//! [`TimedPath`]: one direction of a network between two hosts, in microseconds of real time: a
//! trip of a given length, jitter drawn from a seed, and now and then a stall, after which what
//! was held arrives at once, as a wireless hop or a busy router does. It may keep a queue that
//! most datagrams wait in and a few find empty, and hold everything back when the match begins.

use mugen_random::Random;
use netplay::DatagramBytes;

/// What a path does to the datagrams it carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PathScript {
    /// The shortest trip.
    pub trip_microseconds: u64,
    /// Each datagram takes up to this much longer, drawn evenly.
    pub jitter_microseconds: u64,
    /// A stall starts this long after the last one ended, on average; 0 for never.
    pub stall_every_microseconds: u64,
    /// How long a stall holds what is sent during it, on average. Both are drawn long-tailed:
    /// most are shorter than the average and a few are several times it.
    pub stall_microseconds: u64,
    /// Of every hundred datagrams, how many are lost.
    pub loss_percent: u32,
    /// A burst of loss starts this long after the last one ended, on average; 0 for never.
    pub loss_burst_every_microseconds: u64,
    /// How long a burst loses everything that is sent, on average; long-tailed, as the stalls.
    pub loss_burst_microseconds: u64,
    /// How long a datagram waits in the path's queue, besides its trip.
    pub queue_microseconds: u64,
    /// One datagram in this many finds the queue empty and comes straight; 0 for none.
    pub straight_every: u32,
    /// What is sent before this is held until then, and goes together.
    pub held_until_microseconds: u64,
}

impl PathScript {
    /// A trip of `trip_milliseconds`, nothing else.
    pub const fn steady(trip_milliseconds: u64) -> Self {
        Self {
            trip_microseconds: trip_milliseconds * MICROSECONDS_PER_MILLISECOND,
            jitter_microseconds: 0,
            stall_every_microseconds: 0,
            stall_microseconds: 0,
            loss_percent: 0,
            loss_burst_every_microseconds: 0,
            loss_burst_microseconds: 0,
            queue_microseconds: 0,
            straight_every: 0,
            held_until_microseconds: 0,
        }
    }
}

pub const MICROSECONDS_PER_MILLISECOND: u64 = 1_000;

/// The most a percentage is.
const ALL_PERCENT: i32 = 100;

/// Sixteen equally likely lengths, in thousandths of the average, spread as waiting times are:
/// the middles of sixteen equal shares of an exponential distribution.
const LONG_TAILED_THOUSANDTHS: [u64; 16] = [
    32, 98, 170, 247, 330, 421, 521, 633, 758, 901, 1_068, 1_269, 1_520, 1_856, 2_367, 3_466,
];
const THOUSAND: u64 = 1_000;

/// What sets the seed of a path's bursts of loss apart from the seed of its other draws.
const LOSS_SEED_OFFSET: i32 = 7_919;

struct InFlight {
    arrives_at: u64,
    datagram: DatagramBytes,
}

pub struct TimedPath {
    script: PathScript,
    random: Random,
    /// What the stalls are drawn from, apart from the rest: two paths made with the same stall
    /// seed stall at the same times, as the two ways of one troubled hop do.
    stall_random: Random,
    in_flight: Vec<InFlight>,
    stall_starts_at: u64,
    stall_ends_at: u64,
    loss_random: Random,
    loss_burst_starts_at: u64,
    loss_burst_ends_at: u64,
    /// Datagrams the path took, lost or not.
    sent: u32,
}

impl TimedPath {
    pub fn new(seed: i32, stall_seed: i32, script: PathScript) -> Self {
        let mut path = Self {
            script,
            random: Random::new(seed),
            stall_random: Random::new(stall_seed),
            in_flight: Vec::new(),
            stall_starts_at: u64::MAX,
            stall_ends_at: 0,
            loss_random: Random::new(seed.wrapping_add(LOSS_SEED_OFFSET)),
            loss_burst_starts_at: u64::MAX,
            loss_burst_ends_at: 0,
            sent: 0,
        };
        path.draw_next_stall(0);
        path.draw_next_loss_burst(0);
        path
    }

    fn draw_next_loss_burst(&mut self, after: u64) {
        let every = self.script.loss_burst_every_microseconds;
        if every == 0 {
            self.loss_burst_starts_at = u64::MAX;
            return;
        }
        let mut draw = |average: u64| {
            let share = self.loss_random.new_int(0, LONG_TAILED_THOUSANDTHS.len() as i32 - 1) as usize;
            average * LONG_TAILED_THOUSANDTHS[share] / THOUSAND
        };
        let starts_at = after + draw(every);
        let ends_at = starts_at + draw(self.script.loss_burst_microseconds);
        self.loss_burst_starts_at = starts_at;
        self.loss_burst_ends_at = ends_at;
    }

    fn draw(&mut self, most: u64) -> u64 {
        if most == 0 {
            return 0;
        }
        self.random.new_int(0, most.min(i32::MAX as u64) as i32) as u64
    }

    fn draw_next_stall(&mut self, after: u64) {
        let every = self.script.stall_every_microseconds;
        if every == 0 {
            self.stall_starts_at = u64::MAX;
            return;
        }
        self.stall_starts_at = after + self.draw_long_tailed(every);
        self.stall_ends_at = self.stall_starts_at + self.draw_long_tailed(self.script.stall_microseconds);
    }

    fn draw_long_tailed(&mut self, average: u64) -> u64 {
        let share = self.stall_random.new_int(0, LONG_TAILED_THOUSANDTHS.len() as i32 - 1) as usize;
        average * LONG_TAILED_THOUSANDTHS[share] / THOUSAND
    }

    /// Takes a datagram sent at `now`.
    pub fn send(&mut self, now: u64, datagram: DatagramBytes) {
        self.sent += 1;
        let every = self.script.straight_every;
        let queued = if every != 0 && self.sent.is_multiple_of(every) {
            0
        } else {
            self.script.queue_microseconds
        };
        if self.random.new_int(0, ALL_PERCENT - 1) < self.script.loss_percent as i32 {
            return;
        }
        while now >= self.loss_burst_ends_at && self.loss_burst_starts_at != u64::MAX {
            self.draw_next_loss_burst(self.loss_burst_ends_at);
        }
        if now >= self.loss_burst_starts_at {
            return;
        }
        // Each stall is drawn from the end of the one before, whatever is sent and when.
        while now >= self.stall_ends_at && self.stall_starts_at != u64::MAX {
            self.draw_next_stall(self.stall_ends_at);
        }
        let held_until = if now >= self.stall_starts_at {
            self.stall_ends_at
        } else {
            now
        };
        let held_until = held_until.max(self.script.held_until_microseconds);
        let trip = self.script.trip_microseconds + queued;
        let arrives_at = held_until + trip + self.draw(self.script.jitter_microseconds);
        self.in_flight.push(InFlight { arrives_at, datagram });
    }

    /// The datagram that arrived first among those here by `now`, if any.
    pub fn take_arrived(&mut self, now: u64) -> Option<DatagramBytes> {
        let earliest = self
            .in_flight
            .iter()
            .enumerate()
            .filter(|(_, in_flight)| in_flight.arrives_at <= now)
            .min_by_key(|(_, in_flight)| in_flight.arrives_at)
            .map(|(index, _)| index)?;
        Some(self.in_flight.remove(earliest).datagram)
    }
}
