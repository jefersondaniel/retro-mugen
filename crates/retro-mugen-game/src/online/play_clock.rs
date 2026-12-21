//! [`PlayClock`]: online play's clock, and [`OnlineClock`], the host's clock it may follow.
//!
//! Without a host clock it is the frames' lengths added up, and it does not move within a frame.
//! A datagram that waits inside the program, for the frame's update or for the frame after, would
//! then count as the network's time in the round trip the peer measures from the echo (the echo
//! says how long this peer held the clock it echoes). With a host clock it is read whenever online
//! play needs the time, so it moves within a frame and the wait is counted as held.

use std::time::Duration;

/// A monotonic clock of the host's, finer than a frame, which online play reads for the time
/// between two moments of the same frame. Nothing it reads changes what a fight does: only the
/// round trip measured, and when the other player is found quiet.
pub trait OnlineClock {
    /// The time since any fixed moment.
    fn now(&self) -> Duration;
}

/// The time since the game started, each step at most `longest_step`: a frame held up here, by a
/// slow load or a window put aside, isn't the peer's silence.
pub(crate) struct PlayClock {
    elapsed: Duration,
    longest_step: Duration,
    host: Option<Box<dyn OnlineClock>>,
    /// When `host` was last read, on its own clock.
    host_read_at: Option<Duration>,
}

impl PlayClock {
    pub(crate) fn new(longest_step: Duration) -> Self {
        Self {
            elapsed: Duration::ZERO,
            longest_step,
            host: None,
            host_read_at: None,
        }
    }

    /// From now on the clock follows `host`.
    pub(crate) fn follow_host(&mut self, host: Box<dyn OnlineClock>) {
        self.host = Some(host);
        self.host_read_at = None;
    }

    /// A frame of `frame` began: the clock moves on by it, or by what the host's clock says
    /// passed since it was last read.
    pub(crate) fn add_frame(&mut self, frame: Duration) {
        if self.host.is_some() {
            self.catch_up();
        } else {
            self.elapsed += frame.min(self.longest_step);
        }
    }

    /// Moves on by what the host's clock says passed since it was last read; nothing without
    /// one.
    pub(crate) fn catch_up(&mut self) {
        let Some(host) = &self.host else {
            return;
        };
        let now = host.now();
        if let Some(last) = self.host_read_at {
            self.elapsed += now.saturating_sub(last).min(self.longest_step);
        }
        self.host_read_at = Some(now);
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.elapsed
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    const LONGEST: Duration = Duration::from_millis(500);
    const FRAME: Duration = Duration::from_millis(16);

    struct HandClock(Rc<Cell<Duration>>);

    impl OnlineClock for HandClock {
        fn now(&self) -> Duration {
            self.0.get()
        }
    }

    #[test]
    fn adds_up_frames_without_a_host_clock() {
        let mut clock = PlayClock::new(LONGEST);
        clock.add_frame(FRAME);
        clock.catch_up();
        clock.add_frame(Duration::from_secs(3));
        assert_eq!(clock.elapsed(), FRAME + LONGEST);
    }

    #[test]
    fn moves_within_a_frame_with_a_host_clock() {
        let time = Rc::new(Cell::new(Duration::from_secs(100)));
        let mut clock = PlayClock::new(LONGEST);
        clock.follow_host(Box::new(HandClock(time.clone())));
        clock.add_frame(FRAME);
        assert_eq!(clock.elapsed(), Duration::ZERO);
        time.set(time.get() + Duration::from_millis(3));
        clock.catch_up();
        assert_eq!(clock.elapsed(), Duration::from_millis(3));
        // The frame's own length is not added again: the host's clock says what passed.
        time.set(time.get() + Duration::from_millis(14));
        clock.add_frame(FRAME);
        assert_eq!(clock.elapsed(), Duration::from_millis(17));
    }

    #[test]
    fn a_long_wait_on_the_host_clock_counts_as_the_longest_step() {
        let time = Rc::new(Cell::new(Duration::ZERO));
        let mut clock = PlayClock::new(LONGEST);
        clock.follow_host(Box::new(HandClock(time.clone())));
        clock.catch_up();
        time.set(Duration::from_secs(5));
        clock.add_frame(FRAME);
        assert_eq!(clock.elapsed(), LONGEST);
    }
}
