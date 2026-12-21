//! What an element shows ([`BackgroundKind`]), read from its `type` and
//! the keys that go with it.

use mugen_sprites::SpriteId;
use mugen_text::{FromValue, TextSection, ValueList, ValueSource};

/// `yscalestart` is a percent; this one leaves rows at their own height.
pub(crate) const UNSCALED_PERCENT: f32 = 100.0;
/// The lowest action number an `actionno` plays: one below it is read as not written.
const FIRST_ACTION: i32 = 0;

/// The `type` key of an element.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackgroundType {
    /// `normal`: a sprite.
    Normal,
    /// `anim`: an action.
    Animated,
    /// `parallax`: a sprite drawn row by row.
    Parallax,
    /// `dummy`: shows nothing.
    Dummy,
}

/// Only the first letter counts, ignoring case: `n`, `a`, `p` or `d`, the four types the
/// documentation lists. Absent for anything else, and for a blank value: such a section reads as
/// no element (see `BackgroundElement::blank`). Follows Ikemen-GO, without its video type.
impl FromValue for BackgroundType {
    fn from_value(value: &str) -> Option<Self> {
        match value.chars().next()?.to_ascii_lowercase() {
            'n' => Some(Self::Normal),
            'a' => Some(Self::Animated),
            'p' => Some(Self::Parallax),
            'd' => Some(Self::Dummy),
            // Every other first letter, `h` and `v` among them, is the same unknown type: no
            // word gets a reading of its own. Ikemen-GO's `v` is its video extra and stays out.
            _ => None,
        }
    }
}

/// What an element shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BackgroundKind {
    Normal {
        sprite: SpriteId,
    },
    /// An action from the file the background is in.
    Animated {
        action: i32,
    },
    /// A sprite drawn row by row, wider at the bottom, like a floor.
    Parallax {
        picture: ParallaxPicture,
        widths: ParallaxWidths,
        /// `yscalestart`, a percent.
        vertical_scale_start: f32,
        /// `yscaledelta`: how many percent it changes per pixel the camera moves.
        vertical_scale_delta: f32,
    },
    /// Shows nothing; only a target for controllers.
    Dummy,
}

/// What a parallax element draws row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParallaxPicture {
    /// `spriteno`, without an `actionno`.
    Sprite(SpriteId),
    /// `actionno`, which wins when both are given: each frame of the action in turn.
    Action(i32),
}

impl BackgroundKind {
    /// Reads `type` with `spriteno` and `actionno`. A `normal` element
    /// without a sprite shows its action, and an `anim` element without an
    /// action shows its sprite; with neither, it shows nothing. A parallax
    /// shows its action, else its sprite, else nothing; without any of its width keys it reads
    /// as an `xscale` of 1, 1 ([`ParallaxWidths::UNSKEWED`]). An animated parallax with
    /// `xscale`, which the documentation rules out, animates with the shear `xscale` gives,
    /// whether it has a `spriteno` or not. Absent for a missing, blank or unknown type (such as
    /// `video`): the section is no element. Follows Ikemen-GO.
    pub fn from_section(section: &TextSection) -> Option<Self> {
        let written_type = section.get::<BackgroundType>("type")?;
        let sprite = section.get::<SpriteId>("spriteno");
        let action = read_action(section);
        let kind = match written_type {
            BackgroundType::Normal => sprite.map(Self::normal).or(action.map(Self::animated)),
            BackgroundType::Animated => action.map(Self::animated).or(sprite.map(Self::normal)),
            BackgroundType::Parallax => action
                .map(ParallaxPicture::Action)
                .or(sprite.map(ParallaxPicture::Sprite))
                .map(|picture| Self::Parallax {
                    picture,
                    widths: ParallaxWidths::from_section(section).unwrap_or(ParallaxWidths::UNSKEWED),
                    vertical_scale_start: section.get_or("yscalestart", UNSCALED_PERCENT),
                    vertical_scale_delta: section.get_or("yscaledelta", 0.0),
                }),
            BackgroundType::Dummy => None,
        };
        Some(kind.unwrap_or(Self::Dummy))
    }

    /// The action an animated element, or a parallax drawing one, plays.
    pub fn action(&self) -> Option<i32> {
        match *self {
            Self::Animated { action }
            | Self::Parallax {
                picture: ParallaxPicture::Action(action),
                ..
            } => Some(action),
            _ => None,
        }
    }

    /// The sprite an element draws without an animation.
    pub fn still_sprite(&self) -> Option<SpriteId> {
        match *self {
            Self::Normal { sprite }
            | Self::Parallax {
                picture: ParallaxPicture::Sprite(sprite),
                ..
            } => Some(sprite),
            _ => None,
        }
    }

    fn normal(sprite: SpriteId) -> Self {
        Self::Normal { sprite }
    }

    fn animated(action: i32) -> Self {
        Self::Animated { action }
    }
}

/// `actionno`: absent when it is missing or blank, as Ikemen-GO reads it, or when its number is
/// below [`FIRST_ACTION`]: our own rule, after the -1 that means no animation elsewhere, so the
/// element falls back on its sprite, or shows nothing, instead of refusing the stage.
fn read_action(section: &TextSection) -> Option<i32> {
    section.integer("actionno").filter(|action| *action >= FIRST_ACTION)
}

/// How a parallax element widens from its top row to its bottom row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ParallaxWidths {
    /// `width`: rows are stretched and centred on the sprite.
    Centered { top: f32, bottom: f32 },
    /// `xscale`: rows keep their width; only their motion is skewed.
    Skewed { top: f32, bottom: f32 },
}

/// The scale a part `xscale` leaves out reads as.
const UNSCALED: f32 = 1.0;

impl ParallaxWidths {
    /// Rows at the sprite's own width, all moving as the top one does: an `xscale` of 1, 1.
    pub const UNSKEWED: Self = Self::Skewed {
        top: UNSCALED,
        bottom: UNSCALED,
    };

    /// The widths from `width` or `xscale`, taken in that order; a blank key counts as missing.
    /// A width is two whole numbers, a missing part 0, and a width of 0, 0 is no width: the rows
    /// keep the sprite's own (an `xscale` of 1, 1), and `xscale` isn't read. `xscale` is two
    /// decimals, a missing part 1. Absent when neither is written. Follows Ikemen-GO.
    pub fn from_section(section: &TextSection) -> Option<Self> {
        let whole_widths = |key: &str| {
            let list = ValueList::new(section.text(key)?);
            let part = |index: usize| list.integer(index).unwrap_or(0) as f32;
            Some((part(0), part(1)))
        };
        let unscaled = Self::UNSKEWED;
        // These two keys alone widen the rows, `width` read first and `xscale` only when it is
        // missing, as Ikemen-GO reads them and the documentation lists them; any other key in the
        // section changes neither which applies nor what it gives.
        if let Some((top, bottom)) = whole_widths("width") {
            return Some(if top == 0.0 && bottom == 0.0 {
                unscaled
            } else {
                Self::Centered { top, bottom }
            });
        }
        let scales = ValueList::new(section.text("xscale")?);
        let part = |index: usize| scales.float(index).unwrap_or(UNSCALED);
        Some(Self::Skewed {
            top: part(0),
            bottom: part(1),
        })
    }
}
