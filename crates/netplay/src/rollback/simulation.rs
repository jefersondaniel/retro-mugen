//! [`Simulation`]: what the session runs. A fight under a session is one, and so is the toy the
//! tests use.

use mugen_input::ButtonSet;

/// The seats a session carries buttons for. The first version plays two, one per peer; the wire
/// and the session are written for four.
pub const INPUT_SEATS: usize = 4;

/// Anything that can save, restore, advance and digest itself.
///
/// It must be a pure function of its state and the buttons it is given: two simulations that
/// start equal and are given the same buttons stay equal, on every machine.
pub trait Simulation {
    /// Room for one saved state, made once before the match.
    type Saved;

    fn new_saved(&self) -> Self::Saved;

    /// Must not allocate once warm.
    fn save(&self, into: &mut Self::Saved);

    fn restore(&mut self, from: &Self::Saved);

    /// Runs one tick with every seat's buttons. `replayed` is true when the tick ran before with
    /// other buttons.
    fn advance(&mut self, buttons: &[ButtonSet; INPUT_SEATS], replayed: bool);

    /// A hash of the whole state, equal on two machines when their states are.
    fn digest(&self) -> u64;
}
