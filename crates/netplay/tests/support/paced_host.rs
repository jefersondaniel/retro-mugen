//! [`PacedHost`]: a peer driven as a real host drives it, on a clock of its own: a loop that wakes
//! now and then, counts the ticks that came due, takes what the network brought and runs them.
//!
//! Two shapes of host are told apart by [`HostScript`]: the bot, whose loop wakes every
//! millisecond and sends a tick's datagram at once, and a game, whose loop is a display frame and
//! whose datagram leaves when the next frame carries the desk. The program no longer waits that
//! frame: it sends what the game's update wrote in the same frame (`NetplayTransport::send`), so
//! [`HostScript::GAME`] models a game a frame slower to send than the real one, the worse case.

use mugen_random::Random;
use netplay::{DatagramBytes, NewTick, SeatSet, SessionSettings, TransportRequest};

use super::peers::{ButtonScript, Peer};
use super::timed_path::{TimedPath, MICROSECONDS_PER_MILLISECOND};

pub const MICROSECONDS_PER_SECOND: u64 = 1_000_000;
pub const TICKS_PER_SECOND: u64 = 60;
/// A tick at 60 a second, as the game's clock counts it.
pub const TICK_MICROSECONDS: u64 = MICROSECONDS_PER_SECOND / TICKS_PER_SECOND;
/// The most ticks a host runs in one wake to catch up; what is left past them is dropped. The
/// game's clock and the bot's do the same.
const MOST_TICKS_PER_WAKE: u32 = 6;
/// The ticks a match's start is over by: its first two seconds.
pub const START_TICKS: u32 = 2 * TICKS_PER_SECOND as u32;
/// Parts in a million, for clocks that run a little fast or slow.
const MILLION: i64 = 1_000_000;

/// How a host paces itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HostScript {
    /// Real time between two wakes of the loop.
    pub wake_microseconds: u64,
    /// Each wake comes up to this much later, drawn evenly.
    pub wake_jitter_microseconds: u64,
    /// A tick's datagram leaves on the next wake, as a game's desk is carried once a frame; it
    /// leaves at once when false, as the bot's does within a millisecond.
    pub sends_on_next_wake: bool,
    /// How much faster than real time this host's clock runs, in parts per million.
    pub clock_parts_per_million: i64,
    /// A wake that comes late by `hiccup_microseconds` happens this long after the last one, give
    /// or take half; 0 for never.
    pub hiccup_every_microseconds: u64,
    pub hiccup_microseconds: u64,
    /// Real time at which the host's fight begins: its tick 0 is due then.
    pub begins_at_microseconds: u64,
}

impl HostScript {
    /// The bot: a wake every millisecond, datagrams sent at once.
    pub const BOT: HostScript = HostScript {
        wake_microseconds: MICROSECONDS_PER_MILLISECOND,
        wake_jitter_microseconds: 0,
        sends_on_next_wake: false,
        clock_parts_per_million: 0,
        hiccup_every_microseconds: 0,
        hiccup_microseconds: 0,
        begins_at_microseconds: 0,
    };

    /// A game on a 60 Hz display: a wake every frame, datagrams sent by the next. The program sends
    /// in the frame that wrote the datagram (`NetplayTransport::send`); this keeps the older model,
    /// a frame slower to send.
    pub const GAME: HostScript = HostScript {
        wake_microseconds: TICK_MICROSECONDS,
        wake_jitter_microseconds: 0,
        sends_on_next_wake: true,
        clock_parts_per_million: 0,
        hiccup_every_microseconds: 0,
        hiccup_microseconds: 0,
        begins_at_microseconds: 0,
    };
}

/// What a host's session did over a run.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HostCounts {
    pub ran: u32,
    pub stalled: u32,
    pub skipped: u32,
    /// Skips while the session was on a tick before [`START_TICKS`].
    pub skipped_at_the_start: u32,
    /// The tick the session was on at its latest skip.
    pub latest_skip_at_tick: u32,
    pub replayed_ticks: u32,
    pub corrections: u32,
    pub deepest_correction: u32,
    /// How many new ticks ran this many ticks past the confirmed one, the tick itself counted.
    pub predicted: Vec<u32>,
    /// Ticks the host's clock dropped because a wake came too late to catch up.
    pub dropped_ticks: u32,
    /// Wakes that ran more than one tick.
    pub bursts: u32,
}

impl HostCounts {
    /// Adds another run's counts to these.
    pub fn add(&mut self, other: &HostCounts) {
        self.ran += other.ran;
        self.stalled += other.stalled;
        self.skipped += other.skipped;
        self.skipped_at_the_start += other.skipped_at_the_start;
        self.latest_skip_at_tick = self.latest_skip_at_tick.max(other.latest_skip_at_tick);
        self.replayed_ticks += other.replayed_ticks;
        self.corrections += other.corrections;
        self.deepest_correction = self.deepest_correction.max(other.deepest_correction);
        self.dropped_ticks += other.dropped_ticks;
        self.bursts += other.bursts;
        if self.predicted.len() < other.predicted.len() {
            self.predicted.resize(other.predicted.len(), 0);
        }
        for (total, count) in self.predicted.iter_mut().zip(&other.predicted) {
            *total += count;
        }
    }

    /// The mean of ticks past the confirmed one, over the new ticks.
    pub fn mean_predicted(&self) -> f64 {
        let total: u64 = self
            .predicted
            .iter()
            .enumerate()
            .map(|(ticks, count)| ticks as u64 * u64::from(*count))
            .sum();
        total as f64 / f64::from(self.ran.max(1))
    }

    /// The ticks past the confirmed one that `percent` of the new ticks ran at or under.
    pub fn predicted_percentile(&self, percent: u32) -> usize {
        /// The most a percentage is.
        const ALL_PERCENT: u64 = 100;
        let total: u64 = self.predicted.iter().map(|count| u64::from(*count)).sum();
        let mut under = 0;
        for (ticks, count) in self.predicted.iter().enumerate() {
            under += u64::from(*count);
            if under * ALL_PERCENT >= total * u64::from(percent) {
                return ticks;
            }
        }
        self.most_predicted()
    }

    pub fn most_predicted(&self) -> usize {
        self.predicted.iter().rposition(|count| *count > 0).unwrap_or(0)
    }
}

pub struct PacedHost {
    pub peer: Peer,
    pub script: HostScript,
    pub counts: HostCounts,
    random: Random,
    next_wake: u64,
    next_hiccup: u64,
    /// The host's clock when ticks were last counted.
    counted_until: u64,
    /// Time counted that no tick has used yet.
    unspent: u64,
    waiting_to_send: Vec<DatagramBytes>,
    received: Vec<DatagramBytes>,
    begun: bool,
}

impl PacedHost {
    pub fn new(
        seed: i32,
        script: HostScript,
        settings: SessionSettings,
        local: SeatSet,
        remote: SeatSet,
        buttons: ButtonScript,
        logged_ticks: usize,
    ) -> Self {
        let mut host = Self {
            peer: Peer::with_logged_ticks(settings, local, remote, buttons, logged_ticks),
            script,
            counts: HostCounts {
                predicted: vec![0; settings.prediction_window as usize + 1],
                ..HostCounts::default()
            },
            random: Random::new(seed),
            next_wake: script.begins_at_microseconds,
            next_hiccup: u64::MAX,
            counted_until: 0,
            unspent: 0,
            waiting_to_send: Vec::new(),
            received: Vec::new(),
            begun: false,
        };
        host.counted_until = host.clock(script.begins_at_microseconds);
        host.draw_next_hiccup(script.begins_at_microseconds);
        host
    }

    /// Real time of the next wake.
    pub fn next_wake(&self) -> u64 {
        self.next_wake
    }

    /// The host's own clock at real time `now`.
    fn clock(&self, now: u64) -> u64 {
        let fast = now as i64 * self.script.clock_parts_per_million / MILLION;
        (now as i64 + fast) as u64
    }

    fn draw(&mut self, most: u64) -> u64 {
        if most == 0 {
            return 0;
        }
        self.random.new_int(0, most.min(i32::MAX as u64) as i32) as u64
    }

    fn draw_next_hiccup(&mut self, after: u64) {
        let every = self.script.hiccup_every_microseconds;
        self.next_hiccup = if every == 0 {
            u64::MAX
        } else {
            after + every / 2 + self.draw(every)
        };
    }

    /// One wake at real time `now`: sends what waited, takes what `incoming` brought, and runs
    /// the ticks that came due, sending each one's datagram on `outgoing`.
    pub fn wake(&mut self, now: u64, incoming: &mut TimedPath, outgoing: &mut TimedPath) {
        for datagram in self.waiting_to_send.drain(..) {
            outgoing.send(now, datagram);
        }
        // What comes before the fight begins finds no session to take it.
        let begun = std::mem::replace(&mut self.begun, true);
        while let Some(datagram) = incoming.take_arrived(now) {
            if begun {
                self.received.push(datagram);
            }
        }
        let clock = self.clock(now);
        let now_milliseconds = (clock - self.clock(self.script.begins_at_microseconds)) / MICROSECONDS_PER_MILLISECOND;
        self.unspent += clock - self.counted_until;
        self.counted_until = clock;
        let mut ticks = 0;
        while self.unspent >= TICK_MICROSECONDS && ticks < MOST_TICKS_PER_WAKE {
            self.unspent -= TICK_MICROSECONDS;
            ticks += 1;
        }
        if self.unspent >= TICK_MICROSECONDS {
            self.counts.dropped_ticks += (self.unspent / TICK_MICROSECONDS) as u32;
            self.unspent = 0;
        }
        if ticks > 1 {
            self.counts.bursts += 1;
        }
        // The bot hands the session what came on every wake; a game does before each tick.
        if !self.script.sends_on_next_wake || ticks > 0 {
            for datagram in self.received.drain(..) {
                self.peer.session.receive(datagram.as_slice(), now_milliseconds);
            }
        }
        for _ in 0..ticks {
            self.run_tick(now, now_milliseconds, outgoing);
        }
        let mut wait = self.script.wake_microseconds + self.draw(self.script.wake_jitter_microseconds);
        if now >= self.next_hiccup {
            wait += self.script.hiccup_microseconds;
            self.draw_next_hiccup(now + wait);
        }
        self.next_wake = now + wait;
    }

    fn run_tick(&mut self, now: u64, now_milliseconds: u64, outgoing: &mut TimedPath) {
        let report = self.peer.advance(now_milliseconds);
        while let Some(request) = self.peer.desk.next_request() {
            let TransportRequest::Datagram(datagram) = request else {
                continue;
            };
            if self.script.sends_on_next_wake {
                self.waiting_to_send.push(datagram);
            } else {
                outgoing.send(now, datagram);
            }
        }
        match report.new_tick {
            NewTick::Ran => {
                self.counts.ran += 1;
                let session = &self.peer.session;
                let past_confirmed = session.current_tick().saturating_sub(self.peer.confirmed_until());
                let most = self.counts.predicted.len() - 1;
                self.counts.predicted[(past_confirmed as usize).min(most)] += 1;
            }
            NewTick::Stalled => self.counts.stalled += 1,
            NewTick::Skipped => {
                self.counts.skipped += 1;
                self.counts.latest_skip_at_tick = self.peer.session.current_tick();
                if self.counts.latest_skip_at_tick < START_TICKS {
                    self.counts.skipped_at_the_start += 1;
                }
            }
        }
        if report.replayed_ticks > 0 {
            self.counts.corrections += 1;
            self.counts.replayed_ticks += report.replayed_ticks;
            self.counts.deepest_correction = self.counts.deepest_correction.max(report.replayed_ticks);
        }
    }
}

/// Runs two hosts over two paths for `real_microseconds`, each wake in the order of real time.
pub fn run(hosts: &mut [PacedHost; 2], paths: &mut [TimedPath; 2], real_microseconds: u64) {
    loop {
        let index = if hosts[0].next_wake() <= hosts[1].next_wake() {
            0
        } else {
            1
        };
        let now = hosts[index].next_wake();
        if now >= real_microseconds {
            return;
        }
        // `paths[index]` carries what host `index` sends.
        let (first, second) = paths.split_at_mut(1);
        let (outgoing, incoming) = if index == 0 {
            (&mut first[0], &mut second[0])
        } else {
            (&mut second[0], &mut first[0])
        };
        hosts[index].wake(now, incoming, outgoing);
    }
}
