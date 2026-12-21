//! The queue's one rule, without sockets or clocks: two waiting players meet when they are on the
//! same continent, or when both have waited long enough to accept anyone.

use netplay_protocol::MatchKey;
use serde::{Deserialize, Serialize};

use crate::relay_provider_contract::ClientToken;

/// How long a player looks for someone on their own continent before accepting anyone. A player
/// who has widened is still found at once by a newcomer from their continent.
pub const QUEUE_WIDENING_MILLISECONDS: u64 = 20_000;

/// The first wait before the matchmaker tries again to seat a pair it could not, for example
/// because no room could be made.
pub const FIRST_RETRY_MILLISECONDS: u64 = 1_000;
/// The longest wait between two tries: the backoff doubles up to it and stays there for as long
/// as the pair waits.
pub const LONGEST_RETRY_MILLISECONDS: u64 = 30_000;

/// What a waiting socket remembers through hibernation. Its sockets outlive a deployment, so a
/// field added later needs a default, and fields an older version wrote are ignored.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Waiter {
    /// When it arrived, in milliseconds since the Unix epoch, by the service's clock: the one who
    /// waited longer gets the first seat, and it widens [`QUEUE_WIDENING_MILLISECONDS`] later.
    pub arrived_at: u64,
    /// It has been sent its seat and is closing; it is no longer waiting.
    #[serde(default)]
    pub seated: bool,
    /// The continent Cloudflare placed its request on. Nothing when unknown: such a player has no
    /// continent to look in, so it accepts anyone from the start, and meets the others of unknown
    /// continent at once.
    #[serde(default)]
    pub continent: Option<String>,
    /// The lobby protocol its client reads. Absent, so 0, in a waiter an older version queued:
    /// such a waiter is refused rather than paired.
    #[serde(default)]
    pub lobby_version: u16,
    /// The key the queue is for, so the matchmaker can make a room when its alarm pairs two
    /// waiters with no request at hand.
    pub match_key: MatchKey,
    /// The relay provider's token for the player, given when it entered the queue: the provider
    /// knows the player's address and place by it, which the matchmaker never holds. Absent without a
    /// provider, when the provider gave none, and in a waiter an older version queued.
    #[serde(default)]
    pub client_token: Option<ClientToken>,
    /// When the provider stops honouring the token, in seconds since the Unix epoch. A token
    /// without it is not used.
    #[serde(default)]
    pub client_token_expires_at: Option<u64>,
    /// Random, made as the player entered the queue: what a relay asked for this waiter is matched
    /// by, since two waiters may be alike in everything else. Absent in a waiter an older version
    /// queued, which may still be paired but is never given a relay.
    #[serde(default)]
    pub entry_identifier: Option<String>,
}

impl Waiter {
    /// Its token, when it has one the provider still honours at `now`, in seconds since the Unix
    /// epoch. The waiter's socket sends nothing while it waits, so an expired token cannot be
    /// replaced: the waiter is seated without a relay.
    pub fn usable_client_token(&self, now: u64) -> Option<ClientToken> {
        let expires_at = self.client_token_expires_at?;
        (now < expires_at).then(|| self.client_token.clone()).flatten()
    }

    /// Whether it has waited long enough to meet a player from anywhere.
    pub fn accepts_anyone(&self, now: u64) -> bool {
        self.continent.is_none() || now.saturating_sub(self.arrived_at) >= QUEUE_WIDENING_MILLISECONDS
    }

    /// When it starts to accept anyone, if it does not already.
    pub fn widens_at(&self) -> Option<u64> {
        self.continent
            .as_ref()
            .map(|_| self.arrived_at.saturating_add(QUEUE_WIDENING_MILLISECONDS))
    }

    pub fn can_meet(&self, other: &Waiter, now: u64) -> bool {
        self.continent == other.continent || (self.accepts_anyone(now) && other.accepts_anyone(now))
    }
}

/// The waiters, oldest first, that `newcomer` may meet now.
pub fn partners_for<'a>(newcomer: &'a Waiter, waiters: &'a [Waiter], now: u64) -> impl Iterator<Item = usize> + 'a {
    (0..waiters.len()).filter(move |&index| newcomer.can_meet(&waiters[index], now))
}

/// The first two waiters the rule lets meet, taking the oldest waiter first: the older's index,
/// then the younger's. `waiters` is oldest first.
pub fn first_pair(waiters: &[Waiter], now: u64) -> Option<(usize, usize)> {
    (0..waiters.len()).find_map(|older| {
        (older + 1..waiters.len())
            .find(|&younger| waiters[older].can_meet(&waiters[younger], now))
            .map(|younger| (older, younger))
    })
}

/// The next moment after `now` at which a waiter widens, when the rule may let two more meet.
pub fn next_widening(waiters: &[Waiter], now: u64) -> Option<u64> {
    waiters
        .iter()
        .filter_map(Waiter::widens_at)
        .filter(|&moment| moment > now)
        .min()
}

/// How long to wait before the next try, after `failures` tries in a row left a pair unseated.
pub fn retry_delay(failures: u32) -> u64 {
    let mut delay = FIRST_RETRY_MILLISECONDS;
    // Stops at the bound, so a long run of failures costs a few doublings.
    for _ in 0..failures {
        if delay >= LONGEST_RETRY_MILLISECONDS {
            break;
        }
        delay = delay.saturating_mul(2);
    }
    delay.min(LONGEST_RETRY_MILLISECONDS)
}

#[cfg(test)]
mod tests {
    use netplay_protocol::GameDataDigest;

    use super::*;

    const START: u64 = 1_000_000;

    fn waiter(arrived_at: u64, continent: Option<&str>) -> Waiter {
        Waiter {
            arrived_at,
            seated: false,
            continent: continent.map(String::from),
            lobby_version: netplay_protocol::LOBBY_PROTOCOL_VERSION,
            match_key: MatchKey {
                protocol_version: 1,
                engine_version: "0.1.0".into(),
                game_data_digest: GameDataDigest::from_bytes([0; 32]),
            },
            client_token: None,
            client_token_expires_at: None,
            entry_identifier: None,
        }
    }

    #[test]
    fn a_newcomer_meets_a_waiter_of_its_continent_at_once_however_long_it_waited() {
        let waiters = [waiter(START, Some("SA"))];
        for waited in [0, QUEUE_WIDENING_MILLISECONDS - 1, 10 * QUEUE_WIDENING_MILLISECONDS] {
            let now = START + waited;
            let newcomer = waiter(now, Some("SA"));
            assert_eq!(
                partners_for(&newcomer, &waiters, now).next(),
                Some(0),
                "after {waited} ms"
            );
        }
    }

    #[test]
    fn a_newcomer_from_elsewhere_looks_near_home_first() {
        let widened = START + QUEUE_WIDENING_MILLISECONDS;
        let waiters = [waiter(START, Some("SA"))];
        let newcomer = waiter(widened, Some("EU"));
        assert_eq!(partners_for(&newcomer, &waiters, widened).next(), None);

        let both = [waiters[0].clone(), newcomer];
        assert_eq!(first_pair(&both, widened + QUEUE_WIDENING_MILLISECONDS - 1), None);
        assert_eq!(
            next_widening(&both, widened),
            Some(widened + QUEUE_WIDENING_MILLISECONDS)
        );
        assert_eq!(first_pair(&both, widened + QUEUE_WIDENING_MILLISECONDS), Some((0, 1)));
    }

    #[test]
    fn an_unknown_continent_accepts_anyone_from_the_start() {
        let unknown = waiter(START, None);
        assert!(unknown.accepts_anyone(START));
        assert_eq!(unknown.widens_at(), None);
        assert!(unknown.can_meet(&waiter(START, None), START));
        assert!(!unknown.can_meet(&waiter(START, Some("SA")), START));
        let widened = START + QUEUE_WIDENING_MILLISECONDS;
        assert!(unknown.can_meet(&waiter(START, Some("SA")), widened));
    }

    #[test]
    fn the_oldest_waiter_is_paired_first() {
        let now = START + 3 * QUEUE_WIDENING_MILLISECONDS;
        let waiters = [
            waiter(START, Some("SA")),
            waiter(now - 2, Some("EU")),
            waiter(now - 1, Some("SA")),
            waiter(now, Some("SA")),
        ];
        // The first waiter has widened, the second has not: the first meets its own continent.
        assert_eq!(first_pair(&waiters, now), Some((0, 2)));
        let newcomer = waiter(now, Some("SA"));
        assert_eq!(partners_for(&newcomer, &waiters, now).collect::<Vec<_>>(), [0, 2, 3]);
    }

    #[test]
    fn the_retry_backs_off_to_a_bound() {
        assert_eq!(retry_delay(0), FIRST_RETRY_MILLISECONDS);
        assert_eq!(retry_delay(1), 2 * FIRST_RETRY_MILLISECONDS);
        assert_eq!(retry_delay(5), LONGEST_RETRY_MILLISECONDS);
        assert_eq!(retry_delay(63), LONGEST_RETRY_MILLISECONDS);
        assert_eq!(retry_delay(u32::MAX), LONGEST_RETRY_MILLISECONDS);
    }

    #[test]
    fn a_pair_that_cannot_be_seated_leaves_the_next_pair_to_be_found() {
        // Both of the first pair widened long ago, so they give no future widening: only a retry
        // wakes the matchmaker for them. Once a waiter who could not be told is gone, the next
        // pair is found among the rest.
        let now = START + 3 * QUEUE_WIDENING_MILLISECONDS;
        let waiters = [
            waiter(START, Some("EU")),
            waiter(START + 1, Some("SA")),
            waiter(START + 2, Some("OC")),
        ];
        assert_eq!(first_pair(&waiters, now), Some((0, 1)));
        assert_eq!(next_widening(&waiters, now), None);
        assert_eq!(first_pair(&waiters[1..], now), Some((0, 1)));
    }

    #[test]
    fn reads_a_waiter_without_the_fields_added_later() {
        let key = waiter(0, None).match_key.to_query();
        let match_key = serde_json::to_string(&MatchKey::from_query(&key).unwrap()).unwrap();
        let text = format!(r#"{{"arrived_at":7,"pairing":true,"match_key":{match_key}}}"#);
        let read: Waiter = serde_json::from_str(&text).unwrap();
        assert_eq!((read.arrived_at, read.seated, read.continent), (7, false, None));
        // An older version's waiter says no lobby version: it counts as old.
        assert_eq!(read.lobby_version, 0);
    }

    /// What the version before the relay provider wrote: no client token, and the coordinates a
    /// waiter no longer keeps, which are ignored.
    #[test]
    fn reads_a_waiter_written_before_client_tokens_and_entry_identifiers() {
        let key = waiter(0, None).match_key.to_query();
        let match_key = serde_json::to_string(&MatchKey::from_query(&key).unwrap()).unwrap();
        let text = format!(
            r#"{{"arrived_at":7,"seated":false,"continent":"EU","coordinates":{{"latitude":50.1,"longitude":8.7}},"lobby_version":3,"match_key":{match_key}}}"#
        );
        let read: Waiter = serde_json::from_str(&text).unwrap();
        assert_eq!((read.lobby_version, &read.client_token), (3, &None));
        assert_eq!(read.entry_identifier, None);
        assert_eq!(read.continent.as_deref(), Some("EU"));

        let mut with_token = read.clone();
        with_token.client_token = ClientToken::new("opaque-token_1");
        with_token.client_token_expires_at = Some(1_700_001_800);
        let written = serde_json::to_string(&with_token).unwrap();
        assert!(written.contains(r#""client_token":"opaque-token_1""#));
        assert!(!written.contains("latitude"));
        assert_eq!(serde_json::from_str::<Waiter>(&written).unwrap(), with_token);
        // A token that is not one makes the attachment unreadable, as any malformed field does.
        let malformed = written.replace("opaque-token_1", "not a token");
        assert!(serde_json::from_str::<Waiter>(&malformed).is_err());
    }

    #[test]
    fn a_waiters_token_is_used_only_while_it_lasts() {
        let mut waiting = waiter(START, Some("EU"));
        let token = ClientToken::new("opaque-token_1");
        waiting.client_token = token.clone();
        // A token whose expiry is unknown is not used.
        assert_eq!(waiting.usable_client_token(1_700_000_000), None);
        waiting.client_token_expires_at = Some(1_700_001_800);
        assert_eq!(waiting.usable_client_token(1_700_000_000), token);
        assert_eq!(waiting.usable_client_token(1_700_001_800), None);
        waiting.client_token = None;
        assert_eq!(waiting.usable_client_token(1_700_000_000), None);
    }
}
