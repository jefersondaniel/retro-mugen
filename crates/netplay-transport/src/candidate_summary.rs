//! [`CandidateSummary`]: what a session description, or the candidates trickled after it, say of
//! the ICE candidates they carry, for the connection log: how many of each type, over which
//! transports, and whether any is IPv6. Never an address, a port, an mDNS name or a username
//! fragment: those stay out of the log.
//!
//! A candidate reads `candidate:<foundation> <component> <transport> <priority> <address> <port>
//! typ <type> …` (RFC 8839, section 5.1). In a description each is an `a=candidate:` line; a
//! trickled one is matchbox's JSON of the browser's `RTCIceCandidate`, its text under `candidate`,
//! and `null`, or an empty text, says that no more come.

use std::fmt;

/// The attribute that starts a candidate's line in a session description.
const DESCRIPTION_CANDIDATE_PREFIX: &str = "a=";

/// What a candidate's own text starts with.
const CANDIDATE_PREFIX: &str = "candidate:";

/// The fields of a candidate, counted from the one that holds `candidate:` and the foundation.
const TRANSPORT_FIELD: usize = 2;
const ADDRESS_FIELD: usize = 4;
const TYPE_KEYWORD_FIELD: usize = 6;
const TYPE_FIELD: usize = 7;

/// The key of a trickled candidate's text in matchbox's JSON.
const TRICKLED_CANDIDATE_KEY: &str = "candidate";

/// What matchbox sends once a side has no more candidates to trickle.
const END_OF_CANDIDATES: &str = "null";

/// A candidate's type (RFC 8445, section 5.1.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CandidateKind {
    /// The address of one of the machine's network interfaces.
    Host,
    /// The address a STUN server saw, the router's in front of the machine.
    ServerReflexive,
    /// An address learnt from the peer's checks.
    PeerReflexive,
    /// An address on a TURN relay.
    Relay,
    /// A type this reader does not know.
    Other,
}

impl CandidateKind {
    fn from_text(text: &str) -> Self {
        match text {
            "host" => CandidateKind::Host,
            "srflx" => CandidateKind::ServerReflexive,
            "prflx" => CandidateKind::PeerReflexive,
            "relay" => CandidateKind::Relay,
            _ => CandidateKind::Other,
        }
    }
}

impl From<matchbox_socket::CandidateType> for CandidateKind {
    fn from(kind: matchbox_socket::CandidateType) -> Self {
        match kind {
            matchbox_socket::CandidateType::Host => CandidateKind::Host,
            matchbox_socket::CandidateType::ServerReflexive => CandidateKind::ServerReflexive,
            matchbox_socket::CandidateType::PeerReflexive => CandidateKind::PeerReflexive,
            matchbox_socket::CandidateType::Relay => CandidateKind::Relay,
        }
    }
}

impl fmt::Display for CandidateKind {
    /// ICE's own short names, as browsers' tools print them.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            CandidateKind::Host => "host",
            CandidateKind::ServerReflexive => "srflx",
            CandidateKind::PeerReflexive => "prflx",
            CandidateKind::Relay => "relay",
            CandidateKind::Other => "another type",
        })
    }
}

/// What a trickled candidate signal says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TrickledCandidate {
    Candidate(CandidateKind),
    /// The side has no more candidates.
    EndOfCandidates,
    /// Not a candidate this reader understands.
    Unreadable,
}

/// The candidates counted so far, by type, and what they were over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CandidateSummary {
    host: u32,
    server_reflexive: u32,
    peer_reflexive: u32,
    relay: u32,
    other: u32,
    udp: bool,
    tcp: bool,
    /// Some candidate's address is IPv6.
    includes_ipv6: bool,
}

impl CandidateSummary {
    /// The candidates of the session description `description`.
    pub(crate) fn of_description(description: &str) -> Self {
        let mut summary = Self::default();
        for line in description.lines() {
            if let Some(candidate) = line.trim().strip_prefix(DESCRIPTION_CANDIDATE_PREFIX) {
                summary.count(candidate);
            }
        }
        summary
    }

    /// Reads the trickled candidate signal `text`, and counts the candidate it carries.
    pub(crate) fn count_trickled(&mut self, text: &str) -> TrickledCandidate {
        if text.trim() == END_OF_CANDIDATES {
            return TrickledCandidate::EndOfCandidates;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return TrickledCandidate::Unreadable;
        };
        if value.is_null() {
            return TrickledCandidate::EndOfCandidates;
        }
        match value.get(TRICKLED_CANDIDATE_KEY).and_then(serde_json::Value::as_str) {
            // A browser's last candidate has an empty text.
            Some(candidate) if candidate.trim().is_empty() => TrickledCandidate::EndOfCandidates,
            Some(candidate) => self
                .count(candidate)
                .map_or(TrickledCandidate::Unreadable, TrickledCandidate::Candidate),
            None => TrickledCandidate::Unreadable,
        }
    }

    /// Counts the candidate `text`, `candidate:…`, and says its type, or nothing when it is not
    /// one.
    fn count(&mut self, text: &str) -> Option<CandidateKind> {
        let text = text.trim().strip_prefix(CANDIDATE_PREFIX)?;
        let mut fields = [""; TYPE_FIELD + 1];
        let mut read = 0;
        // The foundation is field 0, after the prefix.
        for (slot, field) in fields.iter_mut().zip(text.split_ascii_whitespace()) {
            *slot = field;
            read += 1;
        }
        if read <= TYPE_FIELD || fields[TYPE_KEYWORD_FIELD] != "typ" {
            return None;
        }
        let kind = CandidateKind::from_text(fields[TYPE_FIELD]);
        match kind {
            CandidateKind::Host => self.host += 1,
            CandidateKind::ServerReflexive => self.server_reflexive += 1,
            CandidateKind::PeerReflexive => self.peer_reflexive += 1,
            CandidateKind::Relay => self.relay += 1,
            CandidateKind::Other => self.other += 1,
        }
        let transport = fields[TRANSPORT_FIELD];
        self.udp |= transport.eq_ignore_ascii_case("udp");
        self.tcp |= transport.eq_ignore_ascii_case("tcp");
        // An IPv4 address and an mDNS name have no colon; an IPv6 address always has.
        self.includes_ipv6 |= fields[ADDRESS_FIELD].contains(':');
        Some(kind)
    }

    /// How many candidates were counted.
    pub(crate) fn total(&self) -> u32 {
        self.host + self.server_reflexive + self.peer_reflexive + self.relay + self.other
    }
}

impl fmt::Display for CandidateSummary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.total() == 0 {
            return formatter.write_str("no candidates");
        }
        let noun = if self.total() == 1 { "candidate" } else { "candidates" };
        write!(
            formatter,
            "{} {noun}: {} host, {} srflx, {} prflx, {} relay",
            self.total(),
            self.host,
            self.server_reflexive,
            self.peer_reflexive,
            self.relay
        )?;
        if self.other > 0 {
            write!(formatter, ", {} of another type", self.other)?;
        }
        formatter.write_str(match (self.udp, self.tcp) {
            (true, true) => ", over udp and tcp",
            (true, false) => ", over udp",
            (false, true) => ", over tcp",
            (false, false) => ", over no known transport",
        })?;
        formatter.write_str(if self.includes_ipv6 {
            ", IPv6 among them"
        } else {
            ", no IPv6"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A browser's answer, its addresses made up: an mDNS host, a public IPv4 and an IPv6 one, a
    /// TCP host, and lines that are not candidates.
    const ANSWER: &str = "v=0\r\n\
        o=- 4611731400430051336 2 IN IP4 127.0.0.1\r\n\
        a=ice-ufrag:abcd\r\n\
        a=candidate:1 1 udp 2122260223 0f3c2a1e-1111-2222-3333-444455556666.local 54321 typ host generation 0\r\n\
        a=candidate:2 1 UDP 1686052607 203.0.113.7 54321 typ srflx raddr 0.0.0.0 rport 0 generation 0\r\n\
        a=candidate:3 1 udp 1686052863 2001:db8::7 54322 typ srflx raddr :: rport 0\r\n\
        a=candidate:4 1 tcp 1518280447 192.0.2.1 9 typ host tcptype active\r\n\
        a=end-of-candidates\r\n";

    #[test]
    fn a_description_is_summed_up_by_type_transport_and_family() {
        let summary = CandidateSummary::of_description(ANSWER);
        assert_eq!(summary.total(), 4);
        assert_eq!((summary.host, summary.server_reflexive, summary.relay), (2, 2, 0));
        assert!(summary.udp && summary.tcp && summary.includes_ipv6);
        assert_eq!(
            summary.to_string(),
            "4 candidates: 2 host, 2 srflx, 0 prflx, 0 relay, over udp and tcp, IPv6 among them"
        );
    }

    #[test]
    fn the_summary_carries_no_address() {
        let line = CandidateSummary::of_description(ANSWER).to_string();
        for private in ["203.0.113.7", "2001:db8", ".local", "54321", "abcd"] {
            assert!(!line.contains(private), "{line} shows {private}");
        }
    }

    #[test]
    fn a_description_without_candidates_says_so() {
        assert_eq!(
            CandidateSummary::of_description("v=0\r\na=ice-ufrag:x\r\n").to_string(),
            "no candidates"
        );
        assert_eq!(
            CandidateSummary::of_description("a=candidate:1 1 udp 1 192.0.2.1 9 typ\r\n").total(),
            0
        );
    }

    #[test]
    fn trickled_candidates_are_read_from_matchboxs_json() {
        let mut summary = CandidateSummary::default();
        let relay = r#"{"candidate":"candidate:5 1 udp 41885439 198.51.100.4 3478 typ relay raddr 203.0.113.7 rport 5000","sdpMid":"0","sdpMLineIndex":0,"usernameFragment":"abcd"}"#;
        assert_eq!(
            summary.count_trickled(relay),
            TrickledCandidate::Candidate(CandidateKind::Relay)
        );
        assert_eq!(summary.count_trickled("null"), TrickledCandidate::EndOfCandidates);
        assert_eq!(
            summary.count_trickled(r#"{"candidate":"","sdpMid":"0"}"#),
            TrickledCandidate::EndOfCandidates
        );
        assert_eq!(summary.count_trickled("not json"), TrickledCandidate::Unreadable);
        assert_eq!(
            summary.count_trickled(r#"{"sdpMid":"0"}"#),
            TrickledCandidate::Unreadable
        );
        assert_eq!(
            summary.to_string(),
            "1 candidate: 0 host, 0 srflx, 0 prflx, 1 relay, over udp, no IPv6"
        );
    }
}
