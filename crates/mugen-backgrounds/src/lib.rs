//! M.U.G.E.N backgrounds: a `[<Name>BGdef]` section and the `[<Name>BG …]`
//! element sections after it, as used by motif screens, storyboards and
//! stages.
//!
//! - Data: [`BackgroundDefinition`] and its [`BackgroundElement`]s, each
//!   with what it shows ([`BackgroundKind`]), how it is tiled ([`Tiling`]),
//!   blended ([`Transparency`]) and moved ([`Sine`]). [`BackgroundRules`] says how a stage's
//!   camera scrolls them: WinMUGEN's way, for an older stage, or today's.
//! - State: [`BackgroundState`] is what changes every tick;
//!   [`BackgroundState::step`] moves it. [`ElementMotion`] says, from the
//!   definition, what can change at all.
//! - What is shown: [`ElementLook`] is what an element shows this tick, so
//!   presentation can compare it with what it last drew.
//! - Where things land on screen: [`BackgroundZoom`] zooms a look with a stage's camera,
//!   [`tile_positions`] and [`parallax_rows`]
//!   turn an element's position into where its copies or rows are drawn.
//!   They are engine-free; only the drawing calls are left to the engine.
//!
//! Positions are in the content's coordinates (`localcoord`), with `x`
//! measured from the horizontal centre of the screen and `y` from the top.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod background_rules;
mod clear_color;
mod controller;
mod definition;
mod element;
mod element_kind;
mod layer;
mod look;
mod motion;
mod parallax_rows;
mod sine;
mod state;
mod tile_positions;
mod tiling;
mod transparency;
mod window;
mod zoom;

pub use background_rules::{BackgroundRules, StageVersion};
pub use clear_color::{ClearColorParts, NO_CLEAR_RED};
pub use controller::{Axes, BackgroundController, BackgroundControllerKind, FIRST_TICK, NEVER_LOOPS};
pub use definition::BackgroundDefinition;
pub use element::BackgroundElement;
pub use element_kind::{BackgroundKind, BackgroundType, ParallaxPicture, ParallaxWidths};
pub use layer::BackgroundLayer;
pub use look::{ElementLook, ElementPicture, ElementPlacement};
pub use motion::{CameraMotion, ElementMotion};
pub use parallax_rows::{parallax_row_height, parallax_rows, ParallaxRow};
pub use sine::Sine;
pub use state::{BackgroundElementState, BackgroundState};
pub use tile_positions::{sprite_bounds, tile_grid, tile_positions, TileArea, TileGrid, TilePositions};
pub use tiling::{TileCount, Tiling, ONE_WAY_COPIES};
pub use transparency::Transparency;
pub use zoom::BackgroundZoom;

#[cfg(test)]
mod tests;
