//! Units in a fight: [`GameVector`], [`LocalVector`] and [`LocalScale`].
//!
//! A fight stores everything in game units, of which `[Config] GameWidth` make the
//! width of the screen. What files say is in the `localcoord` of that file. The two are
//! different types, and only a [`LocalScale`] of the same space goes between them, so
//! forgetting a conversion, or using a stage's scale on a character's value, doesn't
//! compile.
//!
//! ```compile_fail
//! use mugen_geometry::{CharacterSpace, GameVector, LocalVector};
//! // A value a file says can't be added to a position without its scale.
//! let moved = GameVector::ZERO + LocalVector::<CharacterSpace>::new(1.0, 0.0);
//! ```
//!
//! ```compile_fail
//! use mugen_geometry::{CharacterSpace, LocalScale, LocalVector, StageSpace};
//! // A stage's scale can't convert what a character's file says.
//! let scale = LocalScale::<StageSpace>::new(1280, 320);
//! let game = scale.to_game(LocalVector::<CharacterSpace>::new(1.0, 0.0));
//! ```
//!
//! Values are 64-bit, so a number written in a file reads back as that number after
//! going through game units, even at a scale such as 3.2.

use std::marker::PhantomData;
use std::ops::{Add, AddAssign, Sub};

use glam::Vec2;

/// A position, velocity or distance in game units. It means the same to every reader.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GameVector {
    pub x: f64,
    pub y: f64,
}

impl GameVector {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// For drawing, where one game unit is one output pixel.
    pub fn to_output(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }
}

impl Add for GameVector {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl AddAssign for GameVector {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for GameVector {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

/// The coordinates of a stage's file.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StageSpace {}

/// The coordinates of a character's file. Which character's is up to whoever picks the
/// scale: a state runs in the coordinates of the file it came from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CharacterSpace {}

/// A position, velocity or distance as a file says it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LocalVector<Space> {
    pub x: f64,
    pub y: f64,
    space: PhantomData<Space>,
}

impl<Space> LocalVector<Space> {
    pub const fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            space: PhantomData,
        }
    }

    pub fn from_vec2(value: Vec2) -> Self {
        Self::new(value.x as f64, value.y as f64)
    }
}

/// Game units per unit of a `localcoord`. Only widths decide it, on both axes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LocalScale<Space> {
    factor: f64,
    space: PhantomData<Space>,
}

impl<Space> LocalScale<Space> {
    /// For a file made for a width of `local_width`, in a game `game_width` wide.
    pub fn new(game_width: u32, local_width: u32) -> Self {
        Self {
            factor: game_width as f64 / local_width.max(1) as f64,
            space: PhantomData,
        }
    }

    /// The ratio itself, for how large a sprite shows.
    pub fn factor(self) -> f32 {
        self.factor as f32
    }

    /// The ratio at full precision, for the one path through which state code reads and
    /// writes, which is what takes a number out of here on purpose.
    pub fn game_units_per_local(self) -> f64 {
        self.factor
    }

    /// What a file says, in game units.
    pub fn to_game(self, local: LocalVector<Space>) -> GameVector {
        GameVector::new(local.x * self.factor, local.y * self.factor)
    }

    /// A value in game units, as this file's author would write it.
    pub fn to_local(self, game: GameVector) -> LocalVector<Space> {
        LocalVector::new(game.x / self.factor, game.y / self.factor)
    }

    /// A length a file says, in game units.
    pub fn length_to_game(self, local: f64) -> f64 {
        local * self.factor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_widths_decide_it() {
        let stage = LocalScale::<StageSpace>::new(1280, 320);
        assert_eq!(stage.factor(), 4.0);
        assert_eq!(stage.to_game(LocalVector::new(70.0, 2.0)), GameVector::new(280.0, 8.0));
        assert_eq!(stage.length_to_game(190.0), 760.0);
        assert_eq!(LocalScale::<CharacterSpace>::new(640, 1280).factor(), 0.5);
    }

    /// `Pos X = 30` after `PosSet x = 30` has to hold at every scale.
    #[test]
    fn what_a_file_writes_reads_back_the_same() {
        for (game_width, local_width) in [(1024, 320), (1000, 320), (1280, 1280), (640, 1280), (1366, 427)] {
            let scale = LocalScale::<CharacterSpace>::new(game_width, local_width);
            for written in [30.0, -70.5, 2.4, 0.44, 1.0 / 3.0] {
                let read = scale.to_local(scale.to_game(LocalVector::new(written, written)));
                assert_eq!(read.x as f32, written as f32, "{game_width} over {local_width}");
            }
        }
    }
}
