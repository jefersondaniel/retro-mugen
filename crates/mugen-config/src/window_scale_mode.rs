//! [`WindowScaleMode`]: how the game's image is scaled to fill the window.

/// `[Video] WindowScaleMode`, as Ikemen-GO names it. M.U.G.E.N 1.1 doesn't have it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowScaleMode {
    /// Even, soft pixels: each window pixel blends the nearest four. `1`, and the default.
    Linear,
    /// Hard pixels, of uneven widths when the scale isn't a whole number. `0`.
    Nearest,
}

impl WindowScaleMode {
    const LINEAR: i32 = 1;

    pub(crate) fn from_value(value: i32) -> Self {
        if value == Self::LINEAR {
            Self::Linear
        } else {
            Self::Nearest
        }
    }

    pub(crate) const fn default_value() -> i32 {
        Self::LINEAR
    }
}
