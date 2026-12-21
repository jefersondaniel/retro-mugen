//! Storyboards, such as the logo shown at startup: a file of scenes, each
//! showing animation layers, sounds, music and fades for a set time.
//!
//! - [`StoryboardDefinition`] and [`SceneDefinition`]: the file as read.
//! - [`StoryboardState`]: a playing storyboard, which asks the host to play
//!   sounds and music through [`StoryboardEvent`]s.

mod definition;
mod scene;
mod state;

pub use definition::StoryboardDefinition;
pub use scene::{
    MusicChange, SceneDefinition, SceneFade, SceneLayer, SceneLayerContent, SceneSound, SceneText, LAYER_COUNT,
    SOUND_COUNT,
};
pub use state::{LayerState, StoryboardEvent, StoryboardState};

#[cfg(test)]
mod tests;
