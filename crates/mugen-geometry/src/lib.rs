//! Positions, sizes and rectangles shared by the M.U.G.E.N crates.
//!
//! Vectors come from glam with its `libm` feature, so float math gives the
//! same results on every platform.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

pub use glam::{IVec2, Vec2};

mod coordinate_space;
mod local_scale;
mod rectangle;
mod size;
mod truncation;

pub use coordinate_space::CoordinateSpace;
pub use local_scale::{CharacterSpace, GameVector, LocalScale, LocalVector, StageSpace};
pub use rectangle::Rectangle;
pub use size::Size;
pub use truncation::{
    truncate_f32_to_i16, truncate_f32_to_i32, truncate_f32_to_i32_by_bits, truncate_f64_to_i16, truncate_f64_to_i32,
    truncate_f64_to_i32_by_bits,
};
