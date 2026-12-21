//! How long the lobby waits for a relay provider, and how many times it asks in one invocation.
//! A seat never waits on a provider past these: when one runs out, the seat is made with STUN
//! only.
//!
//! These numbers are proposals, not yet measured against a deployed provider. Each covers a whole
//! exchange, from the request to the last byte of the answer's body.

use std::time::Duration;

/// The `POST /v1/clients` of a player entering the queue, who waits for `"Queued"` meanwhile, or of
/// an invite's player, within their seat's [`SEAT_CREDENTIALS_ALLOWANCE`].
pub const CLIENT_REGISTRATION_ALLOWANCE: Duration = Duration::from_millis(700);

/// The provider's part of an invite's seat, its player's `POST /v1/clients` and then its
/// `POST /v1/credentials`, or both credentials of a newcomer's pair, asked together.
pub const SEAT_CREDENTIALS_ALLOWANCE: Duration = Duration::from_millis(1_500);

/// The whole of one matchmaker alarm, which may seat several pairs one after another: once it has
/// run this long, the pairs left are seated with STUN only. A pair's own wait is
/// [`SEAT_CREDENTIALS_ALLOWANCE`] at most, and no longer than what is left of this.
pub const ALARM_ALLOWANCE: Duration = Duration::from_millis(3_000);

/// The provider calls one matchmaker alarm may make, two per pair. An invocation may make 50
/// subrequests on the Workers Free plan; this leaves 34 for the matchmaker's own, the rooms it
/// makes.
pub const PROVIDER_CALLS_PER_ALARM: u32 = 16;

/// A pair's two seats, each asked for on its own.
pub const PROVIDER_CALLS_PER_PAIR: u32 = 2;

/// What is left of an invite seat's [`SEAT_CREDENTIALS_ALLOWANCE`] for its credential once
/// registering its player took `registration`; nothing once it has run out. The two calls share
/// the seat's allowance, so the seat waits no longer than for one.
pub fn invite_credentials_allowance(registration: Duration) -> Option<Duration> {
    let left = SEAT_CREDENTIALS_ALLOWANCE.saturating_sub(registration);
    (!left.is_zero()).then_some(left)
}

/// What is left of one alarm's allowances.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AlarmAllowance {
    /// When the alarm began, in milliseconds since the Unix epoch.
    started_at: u64,
    calls_left: u32,
}

impl AlarmAllowance {
    pub fn new(started_at: u64) -> Self {
        Self {
            started_at,
            calls_left: PROVIDER_CALLS_PER_ALARM,
        }
    }

    /// How long a pair's credentials may take from `now`, its calls counted as spent; nothing
    /// once the alarm's time or calls have run out, and the pair is seated with STUN only.
    pub fn take_pair(&mut self, now: u64) -> Option<Duration> {
        let elapsed = Duration::from_millis(now.saturating_sub(self.started_at));
        let time_left = ALARM_ALLOWANCE.saturating_sub(elapsed);
        if time_left.is_zero() || self.calls_left < PROVIDER_CALLS_PER_PAIR {
            return None;
        }
        self.calls_left -= PROVIDER_CALLS_PER_PAIR;
        Some(time_left.min(SEAT_CREDENTIALS_ALLOWANCE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_700_000_000_000;

    fn milliseconds(duration: Duration) -> u64 {
        duration.as_millis() as u64
    }

    #[test]
    fn each_pair_waits_at_most_its_own_allowance_and_what_is_left_of_the_alarms() {
        let mut allowance = AlarmAllowance::new(START);
        assert_eq!(allowance.take_pair(START), Some(SEAT_CREDENTIALS_ALLOWANCE));
        let after_one_wait = START + milliseconds(SEAT_CREDENTIALS_ALLOWANCE);
        let left = ALARM_ALLOWANCE - SEAT_CREDENTIALS_ALLOWANCE;
        assert_eq!(
            allowance.take_pair(after_one_wait + 100),
            Some(left - Duration::from_millis(100))
        );
        assert_eq!(allowance.take_pair(START + milliseconds(ALARM_ALLOWANCE)), None);
        assert_eq!(allowance.take_pair(START + 10 * milliseconds(ALARM_ALLOWANCE)), None);
    }

    #[test]
    fn the_calls_run_out_before_the_matchmakers_own_subrequests() {
        let mut allowance = AlarmAllowance::new(START);
        let pairs = (0..).take_while(|_| allowance.take_pair(START).is_some()).count() as u32;
        assert_eq!(pairs, PROVIDER_CALLS_PER_ALARM / PROVIDER_CALLS_PER_PAIR);
        assert_eq!(allowance.take_pair(START), None);
    }

    /// Registering an invite's player leaves its credential the rest of the seat's allowance:
    /// never less than the registration's own allowance spares, never more than the seat's.
    #[test]
    fn an_invites_two_calls_share_its_seats_allowance() {
        assert_eq!(
            invite_credentials_allowance(Duration::ZERO),
            Some(SEAT_CREDENTIALS_ALLOWANCE)
        );
        assert_eq!(
            invite_credentials_allowance(CLIENT_REGISTRATION_ALLOWANCE),
            Some(SEAT_CREDENTIALS_ALLOWANCE - CLIENT_REGISTRATION_ALLOWANCE)
        );
        assert_eq!(invite_credentials_allowance(SEAT_CREDENTIALS_ALLOWANCE), None);
        assert_eq!(invite_credentials_allowance(10 * SEAT_CREDENTIALS_ALLOWANCE), None);
    }

    #[test]
    fn a_clock_that_goes_back_counts_as_no_time() {
        let mut allowance = AlarmAllowance::new(START);
        assert_eq!(allowance.take_pair(START - 1_000), Some(SEAT_CREDENTIALS_ALLOWANCE));
    }
}
