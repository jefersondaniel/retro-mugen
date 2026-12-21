//! [`HandshakeTimeline`]: the connection log of a seat's signalling, which the signaller writes as
//! each frame passes: the signal socket opened, the other player announced, the offer and the
//! answer each way with a summary of their candidates, the candidates trickled after them, and the
//! other player leaving. Each line gives the time since the signal socket opened and since the
//! line before, on the transport's clock (`transport_clock`).
//!
//! A description that is handed to the signal socket more than [`SLOW_DESCRIPTION_MILLISECONDS`]
//! after it could have been is warned of, on the side that was slow, and an answer that arrives
//! that late on the side that waited for it. What held it up depends on the platform. In a
//! browser, matchbox 0.15 hands over its offer or answer only once the browser has listed all its
//! network addresses (`wait_for_ice_gathering_complete`), which a STUN or TURN server that never
//! answers holds up for tens of seconds: that is the likely cause there. Natively it hands them
//! over as soon as they are made, before the addresses are listed, so the time is only that of
//! making them. The other player's platform is not known, so for its answer the cause is said as a
//! possibility. The browser's own lines (`browser_peer_watch`) measure the listing itself.
//!
//! Trickled candidates come one signal each, so they are never a line each: the first one each way
//! is told, the end of them when a side says so, and the totals in the outcome's line
//! ([`HandshakeProgress`]).

use std::fmt;

use matchbox_socket::PeerSignal;

use crate::candidate_summary::{CandidateSummary, TrickledCandidate};

/// What likely held up this machine's own slow description, after the time it took.
#[cfg(target_arch = "wasm32")]
const OWN_SLOW_DESCRIPTION_CAUSE: &str = "; matchbox waits until the browser has listed its network addresses, so a STUN or TURN server of the seat is probably unreachable from this machine (the browser peer connection lines name it)";
/// Natively matchbox does not wait for the addresses: nothing is known but the time.
#[cfg(not(target_arch = "wasm32"))]
const OWN_SLOW_DESCRIPTION_CAUSE: &str = "";

/// Where to look when this machine's own description had not been handed over by the deadline.
/// The timeline knows only that: in a browser matchbox may still be applying the offer, making the
/// answer or listing the addresses, which the browser's own lines tell apart.
#[cfg(target_arch = "wasm32")]
const OWN_PENDING_DESCRIPTION_NOTE: &str =
    " (the browser peer connection lines tell whether it was listing its network addresses)";
#[cfg(not(target_arch = "wasm32"))]
const OWN_PENDING_DESCRIPTION_NOTE: &str = "";

/// How far the two descriptions got, as this side can know it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DescriptionExchange {
    /// A description this side needed did not pass.
    Incomplete,
    /// This side offered and saw the answer arrive: both descriptions crossed.
    Crossed,
    /// This side answered: the offer arrived and the answer was handed to the signal socket, but
    /// whether the room passed it on is not known here.
    AnswerHandedOver,
}

/// How long a description may take to be handed over after it could have been before the log
/// calls it slow.
/// Listing a machine's addresses takes well under a second when its STUN and TURN servers answer;
/// one that does not answer holds the list until the browser gives up on it, 10 to 40 seconds.
pub(crate) const SLOW_DESCRIPTION_MILLISECONDS: u64 = 3_000;

/// One of the two games of the handshake.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    ThisGame,
    OtherGame,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Side::ThisGame => "this game",
            Side::OtherGame => "the other game",
        }
    }
}

/// The time from `since` to `now`, when it is longer than [`SLOW_DESCRIPTION_MILLISECONDS`].
pub(crate) fn slow_wait(since: u64, now: u64) -> Option<u64> {
    let took = now.saturating_sub(since);
    (took > SLOW_DESCRIPTION_MILLISECONDS).then_some(took)
}

/// What the signalling has done so far, with the times on the transport's clock (0 at the seat).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HandshakeTimeline {
    socket_opened_at: Option<u64>,
    previous_step_at: u64,
    announced_at: Option<u64>,
    /// The side that makes the offer: this game when the room announced the other seat to it, the
    /// other game when its offer was the announcement.
    offerer: Option<Side>,
    /// This game's offer or answer.
    our_description_left_at: Option<u64>,
    /// The other game's offer or answer.
    their_description_arrived_at: Option<u64>,
    trickled_sent: CandidateSummary,
    trickled_received: CandidateSummary,
    peer_left_at: Option<u64>,
}

/// When a line's step happened: since the signal socket opened, and since the line before.
struct StepTime {
    since_opened: u64,
    since_previous: u64,
}

impl fmt::Display for StepTime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "at {} ms (+{} ms)", self.since_opened, self.since_previous)
    }
}

impl HandshakeTimeline {
    /// Moves the line before to `now`, and says when `now` is.
    fn step(&mut self, now: u64) -> StepTime {
        let since_previous = now.saturating_sub(self.previous_step_at);
        self.previous_step_at = now;
        StepTime {
            since_opened: now.saturating_sub(self.socket_opened_at.unwrap_or_default()),
            since_previous,
        }
    }

    pub(crate) fn socket_opened(&mut self, now: u64) {
        if self.socket_opened_at.is_some() {
            return;
        }
        self.socket_opened_at = Some(now);
        self.previous_step_at = now;
        log::info!("online play: signalling at 0 ms: the signal socket opened, {now} ms after the seat");
    }

    /// The room named the other seat: this game makes the offer when it was told of a new peer,
    /// the other game when its offer came first.
    pub(crate) fn peer_announced(&mut self, offerer: Side, now: u64) {
        if self.announced_at.is_some() {
            return;
        }
        self.announced_at = Some(now);
        self.offerer = Some(offerer);
        let time = self.step(now);
        log::info!(
            "online play: signalling {time}: the other player was announced; {} makes the offer",
            offerer.name()
        );
    }

    /// `signal` to the other game was handed to the signal socket.
    pub(crate) fn signal_sent(&mut self, signal: &PeerSignal, now: u64) {
        match signal {
            PeerSignal::Offer(description) => self.description_sent("offer", description, self.announced_at, now),
            PeerSignal::Answer(description) => {
                self.description_sent("answer", description, self.their_description_arrived_at, now);
            }
            PeerSignal::IceCandidate(text) => self.candidate_trickled(Side::ThisGame, text, now),
        }
    }

    /// This game's `kind` of description was handed to the signal socket, which it could have been
    /// from `could_leave_at`.
    fn description_sent(&mut self, kind: &str, description: &str, could_leave_at: Option<u64>, now: u64) {
        self.our_description_left_at.get_or_insert(now);
        let time = self.step(now);
        log::info!(
            "online play: signalling {time}: this game's {kind} was handed to the signal socket, with {}",
            CandidateSummary::of_description(description)
        );
        if let Some(took) = could_leave_at.and_then(|since| slow_wait(since, now)) {
            log::warn!("online play: this machine took {took} ms to produce its {kind}{OWN_SLOW_DESCRIPTION_CAUSE}");
        }
    }

    /// The other game sent `signal`.
    pub(crate) fn signal_received(&mut self, signal: &PeerSignal, now: u64) {
        match signal {
            PeerSignal::Offer(description) => {
                self.peer_announced(Side::OtherGame, now);
                self.description_received("offer", description, now);
            }
            PeerSignal::Answer(description) => {
                self.description_received("answer", description, now);
                if let Some(took) = self.our_description_left_at.and_then(|since| slow_wait(since, now)) {
                    log::warn!(
                        "online play: the other player's machine answered {took} ms after this game's offer; if it is a browser, it may have been listing its network addresses past an unreachable STUN or TURN server"
                    );
                }
            }
            PeerSignal::IceCandidate(text) => self.candidate_trickled(Side::OtherGame, text, now),
        }
    }

    /// `sender` trickled the candidate signal `text`: counted, and told when it is the first or
    /// the end of them.
    fn candidate_trickled(&mut self, sender: Side, text: &str, now: u64) {
        let summary = match sender {
            Side::ThisGame => &mut self.trickled_sent,
            Side::OtherGame => &mut self.trickled_received,
        };
        let first = summary.total() == 0;
        let read = summary.count_trickled(text);
        let summary = *summary;
        match read {
            TrickledCandidate::Candidate(kind) if first => {
                let time = self.step(now);
                log::info!(
                    "online play: signalling {time}: {} trickles candidates, the first {kind}",
                    sender.name()
                );
            }
            TrickledCandidate::EndOfCandidates => {
                let time = self.step(now);
                log::info!(
                    "online play: signalling {time}: {} has trickled all its candidates: {summary}",
                    sender.name()
                );
            }
            TrickledCandidate::Candidate(_) | TrickledCandidate::Unreadable => {}
        }
    }

    fn description_received(&mut self, kind: &str, description: &str, now: u64) {
        self.their_description_arrived_at.get_or_insert(now);
        let time = self.step(now);
        log::info!(
            "online play: signalling {time}: the other game's {kind} arrived, with {}",
            CandidateSummary::of_description(description)
        );
    }

    pub(crate) fn peer_left(&mut self, now: u64) {
        if self.peer_left_at.is_some() {
            return;
        }
        self.peer_left_at = Some(now);
        let time = self.step(now);
        log::info!("online play: signalling {time}: the other player left the room");
    }

    /// How long ago the other player was announced, if it was.
    pub(crate) fn since_announced(&self, now: u64) -> Option<u64> {
        self.announced_at.map(|announced| now.saturating_sub(announced))
    }

    /// The candidates trickled each way so far.
    pub(crate) fn trickled(&self) -> TrickledTotals {
        TrickledTotals {
            sent: self.trickled_sent,
            received: self.trickled_received,
        }
    }

    /// How far the handshake got by `now`, for the outcome's line.
    pub(crate) fn progress(&self, now: u64) -> HandshakeProgress {
        HandshakeProgress { timeline: *self, now }
    }
}

/// The candidates trickled each way, said as `trickled: sent …, received …`.
pub(crate) struct TrickledTotals {
    sent: CandidateSummary,
    received: CandidateSummary,
}

impl fmt::Display for TrickledTotals {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "trickled: sent {}, received {}", self.sent, self.received)
    }
}

/// How far a handshake got, said in a line: each step with its time since the signal socket
/// opened, the step that did not come with whose machine it waited on, and the trickled
/// candidates each way.
pub(crate) struct HandshakeProgress {
    timeline: HandshakeTimeline,
    now: u64,
}

impl HandshakeProgress {
    /// How far the descriptions got: past that, what is left is the connection's, and the
    /// greeting.
    pub(crate) fn description_exchange(&self) -> DescriptionExchange {
        let timeline = &self.timeline;
        let both = timeline.our_description_left_at.is_some() && timeline.their_description_arrived_at.is_some();
        match timeline.offerer {
            Some(Side::ThisGame) if both => DescriptionExchange::Crossed,
            Some(Side::OtherGame) if both => DescriptionExchange::AnswerHandedOver,
            _ => DescriptionExchange::Incomplete,
        }
    }

    /// The time `at` since the signal socket opened.
    fn since_opened(&self, at: u64) -> u64 {
        at.saturating_sub(self.timeline.socket_opened_at.unwrap_or_default())
    }

    fn describe_descriptions(
        &self,
        formatter: &mut fmt::Formatter<'_>,
        offerer: Side,
        announced_at: u64,
    ) -> fmt::Result {
        let timeline = &self.timeline;
        let ours = timeline.our_description_left_at;
        let theirs = timeline.their_description_arrived_at;
        match (offerer, ours, theirs) {
            (Side::ThisGame, None, _) => write!(
                formatter,
                "; this game's offer had not been handed over {} ms later{OWN_PENDING_DESCRIPTION_NOTE}",
                self.now.saturating_sub(announced_at)
            ),
            (Side::ThisGame, Some(offer), None) => write!(
                formatter,
                "; this game's offer was handed over at {} ms; no answer {} ms later (a browser answers only once it has listed its network addresses)",
                self.since_opened(offer),
                self.now.saturating_sub(offer)
            ),
            (Side::ThisGame, Some(offer), Some(answer)) => write!(
                formatter,
                "; this game's offer was handed over at {} ms, the answer arrived at {} ms: the descriptions crossed",
                self.since_opened(offer),
                self.since_opened(answer)
            ),
            (Side::OtherGame, None, _) => {
                let offer = theirs.unwrap_or(announced_at);
                write!(
                    formatter,
                    "; the other game's offer arrived at {} ms; this game's answer had not been handed over {} ms later{OWN_PENDING_DESCRIPTION_NOTE}",
                    self.since_opened(offer),
                    self.now.saturating_sub(offer)
                )
            }
            (Side::OtherGame, Some(answer), theirs) => write!(
                formatter,
                "; the other game's offer arrived at {} ms, this game's answer was handed to the signal socket at {} ms",
                self.since_opened(theirs.unwrap_or(announced_at)),
                self.since_opened(answer)
            ),
        }
    }
}

impl fmt::Display for HandshakeProgress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let timeline = &self.timeline;
        if timeline.socket_opened_at.is_none() {
            return formatter.write_str("the signal socket never opened");
        }
        match (timeline.announced_at, timeline.offerer) {
            (Some(announced_at), Some(offerer)) => {
                write!(
                    formatter,
                    "the other player was announced at {} ms, {} makes the offer",
                    self.since_opened(announced_at),
                    offerer.name()
                )?;
                self.describe_descriptions(formatter, offerer, announced_at)?;
            }
            _ => formatter.write_str("the signal socket opened, but the other player was never announced")?,
        }
        if let Some(left_at) = timeline.peer_left_at {
            write!(
                formatter,
                "; the other player left the room at {} ms",
                self.since_opened(left_at)
            )?;
        }
        write!(formatter, "; {}", timeline.trickled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFER: &str = "a=candidate:1 1 udp 2122260223 192.0.2.1 54321 typ host\r\n";

    #[test]
    fn a_wait_is_slow_only_past_the_threshold() {
        assert_eq!(slow_wait(1_000, 1_000 + SLOW_DESCRIPTION_MILLISECONDS), None);
        assert_eq!(slow_wait(1_000, 40_750), Some(39_750));
        // A clock read out of order is no wait.
        assert_eq!(slow_wait(5_000, 1_000), None);
    }

    #[test]
    fn an_answer_that_never_left_names_this_machine() {
        let mut timeline = HandshakeTimeline::default();
        timeline.socket_opened(200);
        timeline.signal_received(&PeerSignal::Offer(OFFER.into()), 1_200);
        let line = timeline.progress(31_200).to_string();
        assert!(
            line.starts_with("the other player was announced at 1000 ms, the other game makes the offer"),
            "{line}"
        );
        assert!(
            line.contains("this game's answer had not been handed over 30000 ms later"),
            "{line}"
        );
        assert!(
            line.ends_with("trickled: sent no candidates, received no candidates"),
            "{line}"
        );
    }

    #[test]
    fn an_answer_that_never_came_names_the_other_machine() {
        let mut timeline = HandshakeTimeline::default();
        timeline.socket_opened(0);
        timeline.peer_announced(Side::ThisGame, 100);
        timeline.signal_sent(&PeerSignal::Offer(OFFER.into()), 400);
        timeline.signal_received(
            &PeerSignal::IceCandidate(r#"{"candidate":"candidate:2 1 udp 1 203.0.113.7 5000 typ srflx"}"#.into()),
            500,
        );
        let line = timeline.progress(30_100).to_string();
        assert!(
            line.contains("this game's offer was handed over at 400 ms; no answer 29700 ms later (a browser"),
            "{line}"
        );
        assert!(line.contains("received 1 candidate: 0 host, 1 srflx"), "{line}");
    }

    #[test]
    fn only_the_offering_side_says_the_descriptions_crossed() {
        let mut answering = HandshakeTimeline::default();
        answering.socket_opened(0);
        answering.signal_received(&PeerSignal::Offer(OFFER.into()), 100);
        answering.signal_sent(&PeerSignal::Answer(OFFER.into()), 300);
        let progress = answering.progress(30_100);
        assert_eq!(progress.description_exchange(), DescriptionExchange::AnswerHandedOver);
        assert!(!progress.to_string().contains("crossed"), "{progress}");

        let mut offering = HandshakeTimeline::default();
        offering.socket_opened(0);
        offering.peer_announced(Side::ThisGame, 100);
        offering.signal_sent(&PeerSignal::Offer(OFFER.into()), 300);
        assert_eq!(
            offering.progress(400).description_exchange(),
            DescriptionExchange::Incomplete
        );
        offering.signal_received(&PeerSignal::Answer(OFFER.into()), 500);
        assert_eq!(
            offering.progress(30_100).description_exchange(),
            DescriptionExchange::Crossed
        );
    }

    #[test]
    fn the_announcement_is_kept_once() {
        let mut timeline = HandshakeTimeline::default();
        timeline.socket_opened(0);
        timeline.peer_announced(Side::ThisGame, 100);
        timeline.signal_received(&PeerSignal::Offer(OFFER.into()), 900);
        assert_eq!(timeline.since_announced(1_100), Some(1_000));
        assert_eq!(timeline.offerer, Some(Side::ThisGame));
    }

    #[test]
    fn a_socket_that_never_opened_says_so() {
        assert_eq!(
            HandshakeTimeline::default().progress(10).to_string(),
            "the signal socket never opened"
        );
    }
}
