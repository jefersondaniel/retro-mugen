//! [`Persistence`]: how often a controller can fire.

/// The longest wait there is: past it, a controller fires on every tick.
const LONGEST_WAIT: i32 = 128;

/// The written value that fires on every tick.
const EVERY_TICK: i32 = 1;

/// `persistent` of a controller. It applies only in states numbered 0 and up: in the negative
/// states a controller can fire on every tick, whatever it writes, and is given no cell to wait
/// in. Follows Ikemen-GO, which reads `persistent` only in states numbered 0 and up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Persistence {
    /// It can fire on every tick.
    EveryTick,
    /// It can fire once each time the state is entered.
    OnceInState,
    /// After firing, it waits until this many ticks have gone by.
    Every(i32),
}

impl Persistence {
    /// From what a file writes.
    ///
    /// Follows Ikemen-GO: 0 or less fires once per entry into the state, 1 and anything above
    /// the longest wait fire on every tick, and n in between every n-th time. Nothing wraps.
    pub fn from_written(written: i32) -> Self {
        match written {
            ..=0 => Self::OnceInState,
            EVERY_TICK => Self::EveryTick,
            wait if wait > LONGEST_WAIT => Self::EveryTick,
            wait => Self::Every(wait),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_a_file_writes() {
        assert_eq!(Persistence::from_written(1), Persistence::EveryTick);
        assert_eq!(Persistence::from_written(0), Persistence::OnceInState);
        assert_eq!(Persistence::from_written(-3), Persistence::OnceInState);
        assert_eq!(Persistence::from_written(2), Persistence::Every(2));
        assert_eq!(Persistence::from_written(128), Persistence::Every(128));
        assert_eq!(Persistence::from_written(129), Persistence::EveryTick);
        assert_eq!(Persistence::from_written(255), Persistence::EveryTick);
        assert_eq!(Persistence::from_written(256), Persistence::EveryTick);
        assert_eq!(Persistence::from_written(257), Persistence::EveryTick);
    }

    /// Values past the longest wait don't wrap round into short waits: 258 or 513 would be 2 or
    /// 1 if they counted round a byte, and each fires on every tick instead.
    #[test]
    fn a_written_wait_past_the_longest_fires_on_every_tick() {
        for written in [LONGEST_WAIT + 1, 258, 300, 384, 513, 1000, i32::MAX] {
            assert_eq!(Persistence::from_written(written), Persistence::EveryTick, "{written}");
        }
        assert_eq!(
            Persistence::from_written(LONGEST_WAIT),
            Persistence::Every(LONGEST_WAIT)
        );
        assert_eq!(Persistence::from_written(i32::MIN), Persistence::OnceInState);
    }
}
