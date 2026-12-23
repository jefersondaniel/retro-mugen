//! M.U.G.E.N animations: the `[Begin Action N]` sections of `.air` files,
//! also found inside `system.def`, `fight.def`, storyboards and stages.
//!
//! - [`AnimationFile`] holds every action of a file, and [`Animation`] one
//!   of them: its [`AnimationElement`]s, the parsed data.
//! - The action reader turns the lines of a section into an [`Animation`], and tells of a box
//!   list it read otherwise than as written as an [`ActionProblem`].
//! - [`AnimationState`] is the part that changes every tick, and
//!   [`AnimationState::step`] advances it.
//! - [`CollisionTable`] lays every element's boxes out flat, scaled, for hit checking.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod action_problem;
mod action_reader;
mod animation;
mod animation_file;
mod collision_box;
mod collision_table;
mod element;
mod flip;
mod state;

pub use action_problem::{ActionProblem, BoxListProblem};
pub use animation::Animation;
pub use animation_file::AnimationFile;
pub use collision_box::CollisionBox;
pub use collision_table::{CollisionTable, ElementBoxes};
pub use element::{AnimationElement, ElementDuration, Interpolation};
pub use flip::Flip;
pub use state::{AnimationFrame, AnimationState};

#[cfg(test)]
mod box_list_tests;
#[cfg(test)]
mod tests;
