//! [`SeatNote`]: what a seat brought for the connection to the other player.

/// What the host's log says when a seat arrives; the game is not shown it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SeatNote {
    /// The relay the service gave the seat, by name, if it gave a usable one.
    pub relay: Option<String>,
    /// How many of the seat's ICE servers were left out because a browser would refuse them.
    pub unusable_ice_servers: usize,
    /// What the browser said when it refused the seat's servers all together: they were all left
    /// out then, and the connection tries with this machine's own addresses only.
    pub browser_refusal: Option<String>,
    /// The ICE server URLs the connection is given: scheme, host, port and transport only, never a
    /// credential, which travels apart.
    pub ice_servers: Vec<String>,
}
