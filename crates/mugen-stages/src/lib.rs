//! M.U.G.E.N stages.
//!
//! - Data: [`StageDefinition`] is what a stage's `.def` file says: its background,
//!   its camera limits ([`StageCamera`]), where players start ([`StagePlayer`]), its
//!   shadow ([`StageShadow`]) and its music.
//! - State: [`Camera`] is where the camera is, the part that changes. The stage's
//!   background keeps its own state,
//!   [`BackgroundState`](mugen_backgrounds::BackgroundState).
//! - Where things land on the output: [`StageDefinition::space`] places the stage,
//!   with its top or bottom cut when the output's shape isn't the stage's
//!   ([`StageCamera::crop`]), and [`StageDefinition::player_space`] places what
//!   stands on it, which is in game units. The output's size is not part of any state, so peers whose
//!   screens differ still run the same match.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod camera;
mod default_scale;
mod definition;
mod player;
mod player_space;
mod shadow;
mod stage_camera;

pub use camera::{Camera, CameraRules, CameraSubject, CameraView, ZoomRequest};
pub use definition::StageDefinition;
pub use player::{StagePlayer, PLAYER_COUNT};
pub use player_space::PlayerSpace;
pub use shadow::StageShadow;
pub use stage_camera::{CameraCrop, HeightFollowing, OverdrawFill, ScreenEdge, StageCamera, UNZOOMED};
