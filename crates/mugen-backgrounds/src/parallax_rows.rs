//! Where the rows of a parallax element are drawn, in output pixels.

use mugen_geometry::{Size, Vec2};

use crate::element_kind::UNSCALED_PERCENT;
use crate::ParallaxWidths;

/// Half a row: where in its band a row's width and speed are taken.
const HALF_ROW: f32 = 0.5;

/// One row of a parallax sprite, in output pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ParallaxRow {
    /// The sprite row drawn.
    pub source_row: u32,
    pub left: f32,
    /// Where the row is placed around: the middle of a `width` row, the sprite's axis
    /// otherwise. A horizontally flipped frame mirrors the row around it.
    pub anchor: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// The rows of a parallax element whose axis is at `position.x` from the
/// screen's centre and at `position.y` from its top, in output pixels.
/// Each row is stretched to its own width and moves at its own speed, so
/// the sprite looks like a floor seen in perspective. Rows come from an
/// iterator, so listing them allocates nothing.
///
/// `flipped_vertically` mirrors the rows around the axis. A `width` row keeps the width and
/// speed of its sprite row wherever it is drawn; an `xscale` row's shear is mirrored with it, so
/// the rows drawn above the top row's place move slower than it, as the picture's mirror image
/// would. Follows Ikemen-GO.
#[allow(clippy::too_many_arguments)]
pub fn parallax_rows(
    widths: ParallaxWidths,
    vertical_scale_start: f32,
    sprite_size: Size,
    axis: Vec2,
    position: Vec2,
    scale: Vec2,
    screen: Vec2,
    flipped_vertically: bool,
) -> impl ExactSizeIterator<Item = ParallaxRow> {
    let row_height = parallax_row_height(vertical_scale_start, scale.y);
    let layout = RowLayout {
        widths,
        sprite_size,
        axis,
        position,
        scale,
        row_height,
        top: position.y - axis.y * row_height,
        centre: screen.x / 2.0,
    };
    (0..sprite_size.height).map(move |row| layout.row(row, flipped_vertically))
}

/// The height of every row of a parallax element, in output pixels, for its scale `scale`
/// (output pixels per content pixel). `yscalestart` is a percent, which the rows' height is
/// divided by. At 0, as written or as `yscaledelta` brings it there, the rows have no height,
/// so the element draws nothing. Our own rule: Ikemen-GO divides by it unguarded, which gives
/// rows of no finite height.
pub fn parallax_row_height(vertical_scale_start: f32, scale: f32) -> f32 {
    if vertical_scale_start == 0.0 {
        return NO_ROW_HEIGHT;
    }
    scale * UNSCALED_PERCENT / vertical_scale_start
}

/// The height of the rows of a parallax whose vertical percent is 0.
const NO_ROW_HEIGHT: f32 = 0.0;

/// What every row of one parallax element shares.
#[derive(Clone, Copy)]
struct RowLayout {
    widths: ParallaxWidths,
    sprite_size: Size,
    axis: Vec2,
    position: Vec2,
    scale: Vec2,
    row_height: f32,
    /// Where the top row starts.
    top: f32,
    /// The screen's horizontal centre.
    centre: f32,
}

impl RowLayout {
    fn row(&self, row: u32, flipped_vertically: bool) -> ParallaxRow {
        // Where the row is drawn, in rows from where the top row goes: a flip mirrors it
        // around the axis.
        let place = if flipped_vertically {
            2.0 * self.axis.y - row as f32 - 1.0
        } else {
            row as f32
        };
        let row_place = row as f32;
        // Where the row is placed around, how far its left edge is before that, and its width.
        let (anchor, before_anchor, width): (f32, f32, f32) = match self.widths {
            // Stretched around its middle, which goes where the element is.
            ParallaxWidths::Centered { top, bottom } => {
                let stretched = self.stretched_width(top, bottom, row_place);
                let width = stretched * self.scale.x;
                (self.stretched_middle(top, stretched), width / 2.0, width)
            }
            // At the sprite's own width, its axis where the element is, sheared as it moves.
            ParallaxWidths::Skewed { top, bottom } => {
                let mirrored = if flipped_vertically { -1.0 } else { 1.0 };
                let speed = 1.0 + mirrored * self.skew(top, bottom, row_place);
                (
                    self.centre + self.position.x * speed,
                    self.axis.x * self.scale.x,
                    self.sprite_size.width as f32 * self.scale.x,
                )
            }
        };
        ParallaxRow {
            source_row: row,
            left: anchor - before_anchor,
            anchor,
            top: self.top + place * self.row_height,
            width,
            height: self.row_height,
        }
    }

    /// How far down the sprite a row is, as a share of its height, from 0 at its top edge to 1
    /// at its bottom edge. A row is drawn as a band of one width, so it takes the width a
    /// trapezoid has halfway down the band; this way the rows together cover the trapezoid the
    /// documentation describes.
    fn depth(&self, row: f32) -> f32 {
        (row + HALF_ROW) / self.sprite_height()
    }

    /// The width of a row, in content pixels, going from `top` to `bottom`.
    fn stretched_width(&self, top: f32, bottom: f32, row: f32) -> f32 {
        top + (bottom - top) * self.depth(row)
    }

    /// The sprite's height to divide by: at least a pixel.
    fn sprite_height(&self) -> f32 {
        self.sprite_size.height.max(1) as f32
    }

    /// Where the middle of a stretched row goes: wider rows are nearer, so
    /// they move faster.
    fn stretched_middle(&self, top_width: f32, row_width: f32) -> f32 {
        let speed = if top_width != 0.0 { row_width / top_width } else { 1.0 };
        self.centre + self.position.x * speed
    }

    /// How much faster than the top row a row moves, for `xscale`: the top edge moves as the
    /// element does and the bottom edge `bottom / top` times as fast, so only the ratio of the
    /// two counts. A top of 0 shears nothing. Follows Ikemen-GO, with our own rule for a top of 0.
    fn skew(&self, top: f32, bottom: f32, row: f32) -> f32 {
        if top == 0.0 {
            return 0.0;
        }
        (bottom - top) / top * self.depth(row)
    }
}
