//! [`Random`]: the random numbers of a game. It lives in the game's state, so
//! the same seed and inputs give the same numbers on every platform.

mod random;

pub use random::Random;
