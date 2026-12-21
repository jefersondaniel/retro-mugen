//! [`TimeSync`]: how far ahead of the other peer this one runs, and when to skip a tick so the
//! two stay level.
//!
//! When a datagram arrives, this peer's tick minus the tick the sender was on is this peer's
//! advantage plus the trip's length in ticks. The other peer measures the same with the signs
//! the other way, and sends its measure; the trip cancels out of the difference, which is twice
//! how far ahead this peer is. Only the peer that is ahead does anything about it: it skips a
//! tick, then waits for the skip to show in the measures before it skips another.
//!
//! A real path holds datagrams back for a tenth of a second or more several times a second and
//! lets them go together, in both directions more often than in one, so that both peers wait
//! and stay level. That is not a lead. Nor is a datagram that, now and then, finds no queue on a
//! path where the others wait in one: the trip it measures is not the trip the inputs take. So
//! the measure is a low one of the latest, above the few lowest: a late datagram cannot raise
//! it and a rare early one cannot lower it. And a skip waits until this peer has measured itself
//! ahead on every tick for a second, which the moment between one peer's wait and the other's
//! does not last.
//!
//! The start is the exception. The peer that sends the start begins a trip before the one that
//! receives it, and more when that one's screen takes its time: a lead of several ticks, there
//! from the first tick, that would cost it deeper corrections and stalls until skips a half
//! second apart had given it up. So once both peers have measured and the lead they measure has
//! stopped moving, the one ahead skips the whole of it at once, a few frames in the fight's
//! first half second, and the usual rule takes over.
//!
//! The start's lead is all given up on one peer's word, so it is measured with more care than
//! the usual rule needs. A tick that either peer leaves out, waiting or skipping, changes the
//! lead, and the measures taken before it are of the lead that was: while the start lasts they
//! are dropped, and the lead is read from the datagrams that came since, on a due tick, when
//! everything that arrived before it is in. Two seconds after the peers first hear each other
//! the start is over, measured or not.

/// Measures the advantage is taken from: half a second of datagrams at 60 a second.
const ADVANTAGE_SAMPLES: usize = 32;

/// How many of the lowest measures are left out, of [`ADVANTAGE_SAMPLES`]: a datagram in ten may
/// come sooner than the rest without the advantage following it. The advantage is the lowest of
/// the others. A datagram that was held back measures more than the peers are apart, never
/// less, so that is the measure of one that came as most do, as long as this many and one more
/// did in that half second.
const EARLY_SAMPLES_LEFT_OUT: usize = 3;
const _: () = assert!(EARLY_SAMPLES_LEFT_OUT < ADVANTAGE_SAMPLES);

/// Ticks on which this peer must measure itself ahead, one after the other, before it skips: a
/// second at 60 a second. Other engines average their measures over 30 or 40 frames and act at
/// most once every 60 or 240.
const TICKS_AHEAD_BEFORE_A_SKIP: u32 = 60;

/// Ticks between two skips while the lead lasts: half a second at 60 a second, about what a skip
/// takes to show in this peer's measure and in the peer's.
const SKIP_SPACING_TICKS: u32 = 30;
const _: () = assert!(SKIP_SPACING_TICKS <= TICKS_AHEAD_BEFORE_A_SKIP);

/// Ahead by more than a tick, as twice the advantage, which is what the measures give.
const MOST_DOUBLED_ADVANTAGE_KEPT: i32 = 2;

/// Datagrams this peer measures before it levels the start: enough to leave the lowest out and
/// still have some that came as most do, and for the peer to have measured as many.
const SAMPLES_BEFORE_THE_START_IS_LEVELLED: usize = 8;

/// Due ticks, one after the other, on which the start's lead must measure the same before it is
/// given up. While a path lets go of what it held, each datagram moves the measures, and the
/// peer's own measure is a trip old: a lead read then may be the other peer's.
const DUE_TICKS_THE_START_LEAD_HOLDS: u32 = 3;

/// Due ticks the start lasts once this peer has heard the other: two seconds at 60 a second,
/// room for the peers to hear each other over the longest trip a match is played on and to wait
/// for each other a few times. A lead first measured later is not the start's.
const DUE_TICKS_THE_START_LASTS: u32 = 120;

/// The most ticks skipped at once to level the start: what a session runs before it stalls for
/// a peer it has not heard yet, with the default window and delay. A peer's word is not taken
/// for more; a lead beyond it is given up by the usual rule.
const MOST_SKIPS_TO_LEVEL_THE_START: u32 = 10;

/// The start of a match, while it lasts: the lead a peer begins with, and whether it has been
/// measured.
#[derive(Clone)]
struct Start {
    /// Ticks that came due since this peer first heard the other.
    due_ticks: u32,
    /// The lead measured on the last due tick, in ticks; behind when negative.
    lead: i32,
    /// Due ticks, one after the other, on which the lead measured that.
    ticks_lead_held: u32,
    /// Whether the lead held long enough and was given up, if it was this peer's.
    levelled: bool,
}

#[derive(Clone)]
pub(crate) struct TimeSync {
    samples: [i8; ADVANTAGE_SAMPLES],
    sample_count: usize,
    next_sample: usize,
    /// This peer's measure: the lowest of the samples but for the few left out, in ticks.
    local_advantage: i8,
    /// The other peer's own measure, from its newest datagram.
    remote_advantage: i32,
    /// Whether the other peer had heard from this one when it wrote that datagram: before that
    /// its measure is of nothing.
    peer_has_measured: bool,
    /// The newest tick a datagram said its sender was on.
    newest_sender_tick: Option<u32>,
    /// Ticks due, one after the other, on which this peer measured itself ahead; less
    /// [`SKIP_SPACING_TICKS`] after a skip.
    ticks_measured_ahead: u32,
    /// The start, while it lasts.
    start: Option<Start>,
    /// Skips still to make, one a tick, to give the start's lead up.
    start_skips_left: u32,
}

impl TimeSync {
    pub(crate) fn new() -> Self {
        Self {
            samples: [0; ADVANTAGE_SAMPLES],
            sample_count: 0,
            next_sample: 0,
            local_advantage: 0,
            remote_advantage: 0,
            peer_has_measured: false,
            newest_sender_tick: None,
            ticks_measured_ahead: 0,
            start: Some(Start {
                due_ticks: 0,
                lead: 0,
                ticks_lead_held: 0,
                levelled: false,
            }),
            start_skips_left: 0,
        }
    }

    /// Takes the measure of a datagram that says its sender was on `sender_tick` and measured
    /// `sender_advantage`, received while this peer is on `local_tick`. Datagrams older than the
    /// newest one are left out: they arrived late and would measure the trip, not the peers. So
    /// are those of the newest tick again, from a sender that left a tick out, but while the
    /// start lasts, when the samples begin again with them.
    /// `sender_has_measured` says the sender had heard from this peer when it wrote the datagram:
    /// before that its measure is of nothing.
    pub(crate) fn observe(
        &mut self,
        local_tick: u32,
        sender_tick: u32,
        sender_advantage: i8,
        sender_has_measured: bool,
    ) {
        match self.newest_sender_tick {
            Some(newest) if sender_tick < newest => return,
            Some(newest) if sender_tick == newest => {
                if self.start.is_none() {
                    return;
                }
                // The sender left a tick out, so this peer has gained one on it.
                self.begin_the_samples_again();
            }
            _ => self.newest_sender_tick = Some(sender_tick),
        }
        let advantage = i64::from(local_tick) - i64::from(sender_tick);
        self.samples[self.next_sample] = advantage.clamp(i64::from(i8::MIN), i64::from(i8::MAX)) as i8;
        self.next_sample = (self.next_sample + 1) % ADVANTAGE_SAMPLES;
        self.sample_count = (self.sample_count + 1).min(ADVANTAGE_SAMPLES);
        self.local_advantage = self.lowest_but_for_the_early_ones();
        self.remote_advantage = i32::from(sender_advantage);
        self.peer_has_measured = sender_has_measured;
    }

    fn begin_the_samples_again(&mut self) {
        self.sample_count = 0;
        self.next_sample = 0;
    }

    /// The tick that was due ran no new tick: this peer waited, or skipped. While the start
    /// lasts, the other peer has gained a tick that the samples do not show: the measure is
    /// lowered by it and the samples begin again.
    pub(crate) fn tick_not_run(&mut self) {
        if self.start.is_none() || self.newest_sender_tick.is_none() {
            return;
        }
        self.local_advantage = self.local_advantage.saturating_sub(1);
        self.begin_the_samples_again();
    }

    /// The lowest of the samples once the share of [`EARLY_SAMPLES_LEFT_OUT`] is left out: the
    /// lowest one whenever there are two or more, and all of them when the samples are full.
    fn lowest_but_for_the_early_ones(&self) -> i8 {
        let mut ordered = self.samples;
        // The samples fill from the first place, so these are the ones measured.
        let measured = &mut ordered[..self.sample_count];
        let Some(last) = measured.len().checked_sub(1) else {
            return 0;
        };
        let left_out = (measured.len() * EARLY_SAMPLES_LEFT_OUT).div_ceil(ADVANTAGE_SAMPLES);
        *measured.select_nth_unstable(left_out.min(last)).1
    }

    /// This peer's measure, as the wire carries it.
    pub(crate) fn local_advantage(&self) -> i8 {
        self.local_advantage
    }

    /// The other peer's measure, from its newest datagram.
    pub(crate) fn remote_advantage(&self) -> i8 {
        self.remote_advantage.clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8
    }

    /// Twice how far ahead of the other peer this one is, in ticks.
    pub(crate) fn doubled_advantage(&self) -> i32 {
        i32::from(self.local_advantage()) - self.remote_advantage
    }

    /// Whether this peer measures itself ahead of the other by more than is kept. It measures
    /// nothing until the other peer has measured too: half of the difference would be missing.
    pub(crate) fn is_ahead(&self) -> bool {
        self.peer_has_measured && self.doubled_advantage() > MOST_DOUBLED_ADVANTAGE_KEPT
    }

    /// Counts a tick that came due, whatever becomes of it. Call it when everything that
    /// arrived before the tick has been observed: the start is measured here, not datagram by
    /// datagram.
    pub(crate) fn count_due_tick(&mut self) {
        self.measure_the_start();
        self.ticks_measured_ahead = if self.is_ahead() {
            self.ticks_measured_ahead.saturating_add(1)
        } else {
            0
        };
    }

    /// Counts a due tick of the start and ends it when it has lasted its ticks. Before that,
    /// once the lead has held still, levels it: the skips that give the lead up, if this peer is
    /// the one ahead.
    fn measure_the_start(&mut self) {
        let Some(start) = &mut self.start else {
            return;
        };
        if self.newest_sender_tick.is_none() {
            return;
        }
        start.due_ticks += 1;
        if start.due_ticks > DUE_TICKS_THE_START_LASTS {
            self.start = None;
            return;
        }
        let both_measured = self.peer_has_measured && self.sample_count >= SAMPLES_BEFORE_THE_START_IS_LEVELLED;
        if start.levelled || !both_measured {
            return;
        }
        // Half the doubled advantage is the lead, rounded down: what is left is under a tick.
        let doubled_advantage = i32::from(self.local_advantage) - self.remote_advantage;
        let lead = doubled_advantage / 2;
        if lead != start.lead {
            start.lead = lead;
            start.ticks_lead_held = 0;
        }
        start.ticks_lead_held += 1;
        if start.ticks_lead_held >= DUE_TICKS_THE_START_LEAD_HOLDS {
            // A lead the usual rule keeps is kept here too, or the peer that gave up half a tick
            // too many would be answered with a skip.
            if doubled_advantage > MOST_DOUBLED_ADVANTAGE_KEPT {
                self.start_skips_left = (lead as u32).min(MOST_SKIPS_TO_LEVEL_THE_START);
            }
            start.levelled = true;
        }
    }

    /// Whether the tick that is due is to be left out: the start's lead is still being given up,
    /// or a lead has lasted long enough.
    pub(crate) fn skip_is_due(&self) -> bool {
        self.start_skips_left > 0 || self.ticks_measured_ahead >= TICKS_AHEAD_BEFORE_A_SKIP
    }

    /// The tick that was due ran no new tick. The start's skips follow one another, and the
    /// measures take half a second to show them, during which they count for nothing; a later
    /// skip waits its spacing.
    pub(crate) fn skipped(&mut self) {
        if self.start_skips_left > 0 {
            self.start_skips_left -= 1;
            self.ticks_measured_ahead = 0;
        } else {
            self.ticks_measured_ahead = TICKS_AHEAD_BEFORE_A_SKIP - SKIP_SPACING_TICKS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trip each way, in ticks.
    const TRIP: u32 = 3;

    #[test]
    fn the_trip_cancels_out() {
        let mut ahead = TimeSync::new();
        let mut behind = TimeSync::new();
        let advantage = 4;
        for tick in 100..100 + ADVANTAGE_SAMPLES as u32 {
            behind.observe(tick, tick + advantage - TRIP, ahead.local_advantage(), false);
            ahead.observe(tick + advantage, tick - TRIP, behind.local_advantage(), false);
        }
        ahead.observe(200 + advantage, 200 - TRIP, behind.local_advantage(), false);
        assert_eq!(ahead.doubled_advantage(), 2 * advantage as i32);
    }

    /// Counts `ticks` due ticks, skipping each one that may be; gives how many were.
    fn skips_over(sync: &mut TimeSync, ticks: u32) -> u32 {
        let mut skips = 0;
        for _ in 0..ticks {
            sync.count_due_tick();
            if sync.skip_is_due() {
                sync.skipped();
                sync.tick_not_run();
                skips += 1;
            }
        }
        skips
    }

    /// A time sync whose start is over, having measured the peers level; with it, the tick the
    /// peer was last heard on.
    fn past_the_start() -> (TimeSync, u32) {
        let mut sync = TimeSync::new();
        for tick in 1..=DUE_TICKS_THE_START_LASTS + 1 {
            sync.observe(tick + TRIP, tick, TRIP as i8, true);
            assert_eq!(skips_over(&mut sync, 1), 0);
        }
        (sync, DUE_TICKS_THE_START_LASTS + 1)
    }

    #[test]
    fn skips_only_when_more_than_a_tick_ahead_for_a_while_and_not_too_often() {
        let (mut level, tick) = past_the_start();
        level.observe(tick + 1 + TRIP, tick + 1, TRIP as i8, true);
        assert_eq!(skips_over(&mut level, 2 * TICKS_AHEAD_BEFORE_A_SKIP), 0);
        let (mut ahead, mut tick) = past_the_start();
        let lead = 2;
        for _ in 0..ADVANTAGE_SAMPLES {
            tick += 1;
            ahead.observe(tick + lead + TRIP, tick, TRIP as i8 - lead as i8, true);
        }
        assert_eq!(skips_over(&mut ahead, TICKS_AHEAD_BEFORE_A_SKIP - 1), 0);
        assert_eq!(skips_over(&mut ahead, 1), 1);
        assert_eq!(skips_over(&mut ahead, 2 * SKIP_SPACING_TICKS), 2);
    }

    #[test]
    fn the_lead_a_peer_begins_with_is_skipped_at_once_and_only_once() {
        let lead = 5;
        let mut ahead = TimeSync::new();
        let mut tick = 0;
        // The peer that began late measures the trip less the lead; this one, the trip and the
        // lead.
        let peers_measure = TRIP as i8 - lead as i8;
        for _ in 0..SAMPLES_BEFORE_THE_START_IS_LEVELLED - 1 {
            tick += 1;
            ahead.observe(tick + lead + TRIP, tick, peers_measure, true);
            assert_eq!(skips_over(&mut ahead, 1), 0, "not before it has measured enough");
        }
        tick += 1;
        ahead.observe(tick + lead + TRIP, tick, peers_measure, true);
        assert_eq!(
            skips_over(&mut ahead, DUE_TICKS_THE_START_LEAD_HOLDS - 1),
            0,
            "not before the lead has held"
        );
        assert_eq!(
            skips_over(&mut ahead, lead),
            lead,
            "the whole lead, a tick after the other"
        );
        assert_eq!(skips_over(&mut ahead, lead), 0, "and no more");
        // Level now, and the measures say so.
        for _ in 0..DUE_TICKS_THE_START_LASTS {
            tick += 1;
            ahead.observe(tick + TRIP, tick, TRIP as i8, true);
            assert_eq!(skips_over(&mut ahead, 1), 0);
        }
        // A lead found later is given up by the usual rule, not at once.
        for _ in 0..TICKS_AHEAD_BEFORE_A_SKIP - 1 {
            tick += 1;
            ahead.observe(tick + lead + TRIP, tick, peers_measure, true);
            assert_eq!(skips_over(&mut ahead, 1), 0);
        }
    }

    #[test]
    fn a_peers_word_levels_the_start_by_no_more_than_a_session_can_lead() {
        let mut sync = TimeSync::new();
        for tick in 1..=SAMPLES_BEFORE_THE_START_IS_LEVELLED as u32 {
            sync.observe(tick + TRIP, tick, i8::MIN, true);
        }
        let skips = skips_over(&mut sync, 2 * MOST_SKIPS_TO_LEVEL_THE_START);
        assert_eq!(skips, MOST_SKIPS_TO_LEVEL_THE_START);
    }

    #[test]
    fn the_start_keeps_the_tick_of_lead_the_usual_rule_keeps() {
        let mut sync = TimeSync::new();
        let lead = 1;
        for tick in 1..=DUE_TICKS_THE_START_LASTS {
            sync.observe(tick + lead + TRIP, tick, TRIP as i8 - lead as i8, true);
            assert_eq!(skips_over(&mut sync, 1), 0);
        }
    }

    #[test]
    fn a_peer_that_has_not_heard_yet_measures_nothing_to_skip_by() {
        let mut sync = TimeSync::new();
        for tick in 1..=2 * DUE_TICKS_THE_START_LASTS {
            sync.observe(tick + 2 * TRIP, tick, 0, false);
            assert_eq!(skips_over(&mut sync, 1), 0);
        }
    }

    #[test]
    fn a_start_not_measured_while_it_lasts_is_left_to_the_usual_rule() {
        let lead = 5;
        let peers_measure = TRIP as i8 - lead as i8;
        let mut sync = TimeSync::new();
        let mut tick = 0;
        for _ in 0..DUE_TICKS_THE_START_LASTS {
            tick += 1;
            sync.observe(tick + lead + TRIP, tick, 0, false);
            assert_eq!(skips_over(&mut sync, 1), 0);
        }
        // The peer hears at last, and says how far behind it is.
        for _ in 0..TICKS_AHEAD_BEFORE_A_SKIP - 1 {
            tick += 1;
            sync.observe(tick + lead + TRIP, tick, peers_measure, true);
            assert_eq!(skips_over(&mut sync, 1), 0, "not at once");
        }
        tick += 1;
        sync.observe(tick + lead + TRIP, tick, peers_measure, true);
        assert_eq!(skips_over(&mut sync, 1), 1);
    }

    #[test]
    fn a_tick_either_peer_leaves_out_begins_the_starts_measure_again() {
        let lead = 5;
        let peers_measure = TRIP as i8 - lead as i8;
        let enough = SAMPLES_BEFORE_THE_START_IS_LEVELLED as u32;
        let mut sync = TimeSync::new();
        let mut local_tick = lead + TRIP;
        let mut peers_tick = 0;
        let mut hear = |sync: &mut TimeSync, local_ran: bool, peer_ran: bool, peers_measure: i8| {
            if !local_ran {
                sync.tick_not_run();
            }
            local_tick += u32::from(local_ran);
            peers_tick += u32::from(peer_ran);
            sync.observe(local_tick, peers_tick, peers_measure, true);
            skips_over(sync, 1)
        };
        for _ in 1..enough {
            assert_eq!(hear(&mut sync, true, true, peers_measure), 0);
        }
        // The peer waits a tick: this one leads by one more, and measures it from the first.
        assert_eq!(hear(&mut sync, true, false, peers_measure - 1), 0);
        for _ in 1..enough {
            assert_eq!(hear(&mut sync, true, true, peers_measure - 1), 0);
        }
        // This one waits two: back to a lead of four.
        assert_eq!(hear(&mut sync, false, true, peers_measure - 1), 0);
        assert_eq!(hear(&mut sync, false, true, peers_measure), 0);
        // The lead is read on the last of the datagrams it must hold for.
        for _ in 2..enough + DUE_TICKS_THE_START_LEAD_HOLDS - 1 {
            assert_eq!(hear(&mut sync, true, true, peers_measure + 1), 0);
        }
        assert_eq!(hear(&mut sync, true, true, peers_measure + 1), 1);
        assert_eq!(skips_over(&mut sync, 2 * lead), lead - 2, "the lead that is left");
    }

    #[test]
    fn a_datagram_held_back_is_not_a_lead() {
        let mut sync = TimeSync::new();
        for tick in 100..100 + ADVANTAGE_SAMPLES as u32 {
            sync.observe(tick, tick - TRIP, TRIP as i8, false);
        }
        // The path holds eight ticks of datagrams and lets them go together.
        let held_ticks = 8;
        let arrival = 100 + ADVANTAGE_SAMPLES as u32 + held_ticks;
        for sent in arrival - held_ticks..arrival {
            sync.observe(arrival, sent - TRIP, TRIP as i8, false);
        }
        assert_eq!(sync.doubled_advantage(), 0);
    }

    #[test]
    fn a_lead_that_does_not_last_skips_nothing() {
        let (mut sync, mut tick) = past_the_start();
        tick += TRIP;
        let mut skips = 0;
        // The peer says it is three ticks behind for most of a second, again and again: it
        // stalled and caught up.
        for _ in 0..4 {
            for behind in [3, 0] {
                for _ in 0..TICKS_AHEAD_BEFORE_A_SKIP - 1 {
                    tick += 1;
                    sync.observe(tick, tick - TRIP, TRIP as i8 - behind, true);
                    skips += skips_over(&mut sync, 1);
                }
            }
        }
        assert_eq!(skips, 0);
    }

    #[test]
    fn the_start_is_measured_once_a_ticks_datagrams_are_all_in() {
        // The peer ran on for want of this one's word, and the path let twenty ticks of its
        // datagrams go together: the oldest say this peer leads, the newest that it trails.
        let mut sync = TimeSync::new();
        let local_tick = 10;
        for sent in 1..=2 * local_tick {
            sync.observe(local_tick, sent, 0, true);
        }
        assert_eq!(
            skips_over(&mut sync, SKIP_SPACING_TICKS),
            0,
            "the peer behind skips nothing"
        );
    }

    /// A datagram on its way between the peers of a [`Pair`].
    struct Travelling {
        arrives_at_step: u32,
        sender_tick: u32,
        sender_advantage: i8,
        sender_has_measured: bool,
    }

    /// Two peers' time syncs on equal clocks and the datagrams between them, a tick of real time
    /// at a step.
    struct Pair {
        syncs: [TimeSync; 2],
        ticks: [u32; 2],
        skips: [u32; 2],
        /// What is on its way to each peer, in the order sent.
        travelling: [Vec<Travelling>; 2],
        sent: [u32; 2],
        step: u32,
    }

    impl Pair {
        fn new() -> Self {
            Self {
                syncs: [TimeSync::new(), TimeSync::new()],
                ticks: [0; 2],
                skips: [0; 2],
                travelling: [Vec::new(), Vec::new()],
                sent: [0; 2],
                step: 0,
            }
        }

        /// One step: each peer hears what has arrived, skips its due tick or runs it, and sends
        /// a datagram that takes `trip(sender, datagrams it sent before)` steps.
        fn step(&mut self, trip: &dyn Fn(usize, u32) -> u32) {
            self.step += 1;
            let step = self.step;
            for peer in 0..2 {
                let sync = &mut self.syncs[peer];
                let tick = &mut self.ticks[peer];
                self.travelling[peer].retain(|datagram| {
                    if datagram.arrives_at_step > step {
                        return true;
                    }
                    sync.observe(
                        *tick,
                        datagram.sender_tick,
                        datagram.sender_advantage,
                        datagram.sender_has_measured,
                    );
                    false
                });
                sync.count_due_tick();
                if sync.skip_is_due() {
                    sync.skipped();
                    sync.tick_not_run();
                    self.skips[peer] += 1;
                } else {
                    *tick += 1;
                }
                self.travelling[1 - peer].push(Travelling {
                    arrives_at_step: step + trip(peer, self.sent[peer]),
                    sender_tick: *tick,
                    sender_advantage: sync.local_advantage(),
                    sender_has_measured: sync.newest_sender_tick.is_some(),
                });
                self.sent[peer] += 1;
            }
        }
    }

    #[test]
    fn a_datagram_that_comes_early_now_and_then_does_not_keep_a_lead() {
        /// The trip of a datagram that waited in a queue, as most do, and of one that did not.
        const QUEUED_TRIP: u32 = 4;
        const STRAIGHT_TRIP: u32 = 1;
        /// One datagram in this many comes straight, on the way to the peer ahead.
        const STRAIGHT_EVERY: u32 = 75;
        /// Ticks the first peer finds itself ahead by, once the start is over.
        const LEAD: u32 = 2;
        /// Half a minute to give the lead up in.
        const TICKS_TO_LEVEL_IN: u32 = 1_800;
        let skips_with = |trip: &dyn Fn(usize, u32) -> u32| {
            let mut pair = Pair::new();
            for _ in 0..DUE_TICKS_THE_START_LASTS {
                pair.step(trip);
            }
            assert_eq!(pair.skips, [0, 0], "level from the start");
            pair.ticks[0] += LEAD;
            for _ in 0..TICKS_TO_LEVEL_IN {
                pair.step(trip);
            }
            assert_eq!(pair.skips[1], 0, "the peer behind skips nothing");
            pair.skips[0]
        };
        let over_a_steady_path = skips_with(&|_, _| QUEUED_TRIP);
        assert_eq!(over_a_steady_path, LEAD, "the whole lead");
        let with_some_straight = skips_with(&|sender, sent_before| {
            if sender == 1 && sent_before % STRAIGHT_EVERY == 0 {
                STRAIGHT_TRIP
            } else {
                QUEUED_TRIP
            }
        });
        assert_eq!(with_some_straight, over_a_steady_path);
    }
}
