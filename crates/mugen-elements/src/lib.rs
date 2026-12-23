//! The elements of M.U.G.E.N motif screens: groups of keys with one prefix, such
//! as `p1.cursor.active.spr` and `p1.cursor.active.offset`, that say what to
//! draw and how. A text element's text can have values written into it with
//! [`TextFormat`].

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod element;
mod element_animations;
mod element_state;
mod element_text;
mod element_window;
mod text_format;

pub use element::{ElementDefinition, ElementPicture, ElementType};
pub use element_animations::ElementAnimations;
pub use element_state::{DisplayTime, ElementState};
pub use element_window::{ElementWindow, WindowCorner};
pub use text_format::{FormatValue, TextFormat, MOST_FORMAT_VALUES, WIDEST_FIELD};
