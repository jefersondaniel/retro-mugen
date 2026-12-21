//! [`PeerPath`]: whether the connection to the other player is direct or goes through a relay,
//! and [`SeatNote`]: what a seat brought for it.

/// How the packets reach the other player, as ICE chose. Known about a second after the peer
/// connected, and on hosts whose WebRTC tells which candidate pair it uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PeerPath {
    /// From one machine to the other, through their routers.
    Direct,
    /// Through a TURN relay, the service's or one the peer's network uses.
    Relayed,
}

/// What the host's log says when a seat arrives; the game is not shown it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatNote {
    /// The relay the service gave the seat, by name, if it gave a usable one.
    pub relay: Option<String>,
    /// How many of the seat's ICE servers were left out because a browser would refuse them.
    pub unusable_ice_servers: usize,
    /// What the browser said when it refused the seat's servers all together: they were all left
    /// out then, and the peer connection tries with its own addresses only.
    pub browser_refusal: Option<String>,
    /// The ICE server URLs the peer connection is given, as it is given them: scheme, host, port
    /// and transport only, never a credential, which travels apart.
    pub ice_servers: Vec<String>,
}
