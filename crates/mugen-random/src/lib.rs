//! [`Random`]: the random numbers of a game. It lives in the game's state, so
//! the same seed and inputs give the same numbers on every platform.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod random;

pub use random::Random;
