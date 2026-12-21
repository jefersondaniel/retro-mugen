//! Where the copies of a tiled element are drawn, in output pixels.
//!
//! Only copies that can show are listed. An element tiled across the
//! screen is often mostly off screen or outside its window, and drawing
//! those copies would cost work every frame for nothing. Positions come
//! from an iterator, so listing them allocates nothing.

use mugen_geometry::{Rectangle, Size, Vec2};

use crate::{BackgroundElement, TileCount};

/// The `tilespacing` that leaves an animation untiled along its axis: its copies would all be
/// at one place. Any other spacing tiles it, a negative one going the other way. Follows
/// Ikemen-GO, as the documentation's history notes say.
const UNTILED_ANIMATION_SPACING: f32 = 0.0;
/// How far apart, in output pixels, copies must be for an axis to tile: closer than this to no
/// distance, a run of copies, counted or endless, draws one copy, as copies at one place would
/// only stack. Follows Ikemen-GO, whose threshold this is.
const SMALLEST_TILE_STEP: f32 = 0.01;

/// Whether copies `step` apart are at one place ([`SMALLEST_TILE_STEP`]).
fn is_no_step(step: f32) -> bool {
    step.abs() < SMALLEST_TILE_STEP
}

/// Where an element's copies go and where they can show, in output pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TileArea {
    /// Where the axis of the first copy goes.
    pub position: Vec2,
    /// What one copy covers, around the point its axis goes. See
    /// [`sprite_bounds`].
    pub copy_bounds: Rectangle,
    /// Where drawing shows: the screen, within the element's window.
    pub visible: Rectangle,
}

/// The positions at which to draw copies of an element, as the point where
/// each copy's axis goes, row by row. Copies wholly outside
/// `area.visible` are left out.
///
/// - `sprite_size`: the sprite's, in content pixels. Copies are its size
///   plus `tilespacing` apart. For an animation, pass `None`: copies are
///   then `tilespacing` apart, and an axis with a spacing of 0 isn't tiled. A
///   parallax has no `tilespacing`, so its copies, an animated parallax's
///   included, are its sprite's size apart.
/// - `scale`: content pixels to output pixels, with the element's own scale.
pub fn tile_positions(
    element: &BackgroundElement,
    sprite_size: Option<Size>,
    scale: Vec2,
    area: TileArea,
) -> TilePositions {
    let ElementTiling { horizontal, vertical } = ElementTiling::new(element, sprite_size, scale);
    TilePositions {
        columns: AxisCopies::shown(
            horizontal,
            area.position.x,
            Span::horizontal(area.copy_bounds),
            Span::horizontal(area.visible),
        ),
        rows: AxisCopies::shown(
            vertical,
            area.position.y,
            Span::vertical(area.copy_bounds),
            Span::vertical(area.visible),
        ),
        next: 0,
    }
}

/// Copies of an element laid out to sit still on a layer that moves with
/// the element: `columns × rows` copies, `step` apart, the first one at
/// `first` (in output pixels, like [`tile_positions`]).
///
/// Moving the element changes `first` only, by less than a step on an axis
/// tiled without end and by whole steps on an axis tiled a set number of
/// times, so only the layer moves. Every position [`tile_positions`] lists
/// is one of the grid's, and the grid's other copies cannot show. An axis
/// holds no more copies than can show at once, however many the element
/// asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TileGrid {
    pub first: Vec2,
    pub step: Vec2,
    pub columns: u32,
    pub rows: u32,
}

impl TileGrid {
    pub fn count(&self) -> u32 {
        self.columns * self.rows
    }

    /// Where a copy goes relative to `first`, counted row by row, as
    /// [`tile_positions`] lists them.
    pub fn offset(&self, index: u32) -> Vec2 {
        let column = index % self.columns.max(1);
        let row = index / self.columns.max(1);
        Vec2::new(column as f32 * self.step.x, row as f32 * self.step.y)
    }
}

/// The grid of an element's copies when its first copy's axis is at
/// `area.position`. Arguments are those of [`tile_positions`].
pub fn tile_grid(element: &BackgroundElement, sprite_size: Option<Size>, scale: Vec2, area: TileArea) -> TileGrid {
    let ElementTiling { horizontal, vertical } = ElementTiling::new(element, sprite_size, scale);
    let columns = AxisGrid::covering(
        horizontal,
        area.position.x,
        Span::horizontal(area.copy_bounds),
        Span::horizontal(area.visible),
    );
    let rows = AxisGrid::covering(
        vertical,
        area.position.y,
        Span::vertical(area.copy_bounds),
        Span::vertical(area.visible),
    );
    TileGrid {
        first: Vec2::new(columns.first, rows.first),
        step: Vec2::new(horizontal.step, vertical.step),
        columns: columns.count,
        rows: rows.count,
    }
}

/// What a sprite covers around the point its axis is drawn at, in output
/// pixels, when drawn `scale` times its size (a negative scale, as from a
/// flip, mirrors it) and turned `angle` degrees around its axis. A turned
/// sprite is bounded by the circle its corners sweep, which is enough to
/// tell whether it can show.
pub fn sprite_bounds(size: Size, axis: Vec2, scale: Vec2, angle: f32) -> Rectangle {
    let near_corner = -axis * scale;
    let far_corner = (size.as_vec2() - axis) * scale;
    if angle == 0.0 {
        let top_left = near_corner.min(far_corner);
        let bottom_right = near_corner.max(far_corner);
        return Rectangle::new(top_left.x, top_left.y, bottom_right.x, bottom_right.y);
    }
    let radius = near_corner.abs().max(far_corner.abs()).length();
    Rectangle::new(-radius, -radius, radius, radius)
}

/// The positions of the copies that can show, row by row. See
/// [`tile_positions`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TilePositions {
    columns: AxisCopies,
    rows: AxisCopies,
    /// The index of the next copy, counted row by row.
    next: u64,
}

impl TilePositions {
    fn total(&self) -> u64 {
        self.columns.count * self.rows.count
    }
}

impl Iterator for TilePositions {
    type Item = Vec2;

    fn next(&mut self) -> Option<Vec2> {
        if self.next >= self.total() {
            return None;
        }
        let row = self.next / self.columns.count;
        let column = self.next % self.columns.count;
        self.next += 1;
        Some(Vec2::new(self.columns.position(column), self.rows.position(row)))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = (self.total() - self.next) as usize;
        (left, Some(left))
    }
}

impl ExactSizeIterator for TilePositions {}

/// How copies repeat along one axis: how many, and how far apart.
#[derive(Clone, Copy)]
struct AxisTiling {
    count: TileCount,
    step: f32,
}

/// How an element's copies repeat along each axis.
struct ElementTiling {
    horizontal: AxisTiling,
    vertical: AxisTiling,
}

impl ElementTiling {
    /// Copies are the sprite's size plus `tilespacing` apart, or only
    /// `tilespacing` apart for an animation (`sprite_size` is `None`), which a spacing of 0
    /// leaves untiled. A parallax reads no `tilespacing`
    /// ([`BackgroundElement::tile_spacing`] is 0), so its copies are its sprite's size apart.
    fn new(element: &BackgroundElement, sprite_size: Option<Size>, scale: Vec2) -> Self {
        let spacing = element.tile_spacing;
        let length = |measure: fn(Size) -> u32| sprite_size.map(measure);
        Self {
            horizontal: AxisTiling::new(element.tiling.x, spacing.x, length(|size| size.width), scale.x),
            vertical: AxisTiling::new(element.tiling.y, spacing.y, length(|size| size.height), scale.y),
        }
    }
}

impl AxisTiling {
    /// `count` copies along one axis, `sprite_length` plus `spacing` apart, or `spacing` alone
    /// for an animation (`None`), which a spacing of [`UNTILED_ANIMATION_SPACING`] leaves
    /// untiled; `scale` turns content pixels into output pixels.
    fn new(count: TileCount, spacing: f32, sprite_length: Option<u32>, scale: f32) -> Self {
        match sprite_length {
            Some(length) => Self {
                count,
                step: (length as f32 + spacing) * scale,
            },
            None if spacing == UNTILED_ANIMATION_SPACING => Self {
                count: TileCount::Once,
                step: spacing * scale,
            },
            None => Self {
                count,
                step: spacing * scale,
            },
        }
    }
}

/// One axis of a [`TileGrid`].
struct AxisGrid {
    first: f32,
    count: u32,
}

impl AxisGrid {
    /// Enough copies along one axis to cover `visible` wherever the element
    /// is, starting at the first one [`AxisCopies::shown`] lists.
    fn covering(tiling: AxisTiling, origin: f32, copy: Span, visible: Span) -> Self {
        let AxisTiling { count, step } = tiling;
        match count {
            // A negative step tiles the other way, from the copy furthest that way that shows.
            TileCount::Infinite if !is_no_step(step) => {
                let shown = IndexRange::reaching(origin, step, copy, visible);
                Self {
                    first: origin + shown.first as f32 * step,
                    count: most_copies_reaching(step.abs(), copy, visible),
                }
            }
            // Copies that move apart: no more than can show at once, as a
            // window over the run that slides with the element and stops
            // at its ends. Moving the element moves `first` by whole steps
            // and keeps the count, so the copies already made are reused.
            TileCount::Repeated(copies) if !is_no_step(step) => {
                let window = most_copies_reaching(step.abs(), copy, visible).min(copies);
                let last_start = i64::from(copies - window);
                let start = IndexRange::reaching(origin, step, copy, visible)
                    .first
                    .clamp(0, last_start);
                Self {
                    first: origin + start as f32 * step,
                    count: window,
                }
            }
            // Copies at one place, counted or endless, are one copy.
            TileCount::Repeated(_) | TileCount::Infinite | TileCount::Once => Self {
                first: origin,
                count: 1,
            },
        }
    }
}

/// The most copies `step` apart (a positive step) that can reach into
/// `visible` at once: at most this many positions fit strictly inside the
/// span where a copy reaches it.
fn most_copies_reaching(step: f32, copy: Span, visible: Span) -> u32 {
    let reach = (visible.end - visible.start) + (copy.end - copy.start);
    libm::ceilf(reach / step).max(0.0) as u32
}

/// The copies shown along one axis: `count` copies at
/// `origin + index × step`, for indices from `first`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct AxisCopies {
    origin: f32,
    step: f32,
    first: i64,
    count: u64,
}

impl AxisCopies {
    /// The copies of `tiling`, counted from the one at `origin`, that reach
    /// into `visible` when each covers `copy` around its position.
    fn shown(tiling: AxisTiling, origin: f32, copy: Span, visible: Span) -> Self {
        let AxisTiling { count, step } = tiling;
        let tiled = match count {
            TileCount::Once => IndexRange::single(0),
            // Copies at one place, counted or endless, are one copy.
            TileCount::Infinite | TileCount::Repeated(_) if is_no_step(step) => IndexRange::single(0),
            // A negative step covers the visible area as a positive one does, the other way.
            TileCount::Infinite => IndexRange::ALL,
            TileCount::Repeated(copies) => IndexRange {
                first: 0,
                last: i64::from(copies) - 1,
            },
        };
        let shown = tiled.within(IndexRange::reaching(origin, step, copy, visible));
        Self {
            origin,
            step,
            first: shown.first,
            count: shown.len(),
        }
    }

    fn position(&self, index: u64) -> f32 {
        self.origin + (self.first + index as i64) as f32 * self.step
    }
}

/// The copy indices from `first` to `last`, both included. Empty when
/// `last < first`.
#[derive(Clone, Copy)]
struct IndexRange {
    first: i64,
    last: i64,
}

impl IndexRange {
    const ALL: Self = Self {
        first: i64::MIN,
        last: i64::MAX,
    };
    const EMPTY: Self = Self { first: 0, last: -1 };

    fn single(index: i64) -> Self {
        Self {
            first: index,
            last: index,
        }
    }

    /// The indices `i` for which a copy at `origin + i × step`, covering
    /// `copy` around that position, reaches into `visible`.
    fn reaching(origin: f32, step: f32, copy: Span, visible: Span) -> Self {
        // A copy shows when its position is strictly between these two.
        let lowest = visible.start - copy.end;
        let highest = visible.end - copy.start;
        if is_no_step(step) {
            // Every copy is where the first is: all of them show, or none.
            return if lowest < origin && origin < highest {
                Self::ALL
            } else {
                Self::EMPTY
            };
        }
        let from_lowest = (lowest - origin) / step;
        let from_highest = (highest - origin) / step;
        let (below, above) = if step > 0.0 {
            (from_lowest, from_highest)
        } else {
            (from_highest, from_lowest)
        };
        // The integers strictly between `below` and `above`.
        Self {
            first: libm::floorf(below) as i64 + 1,
            last: libm::ceilf(above) as i64 - 1,
        }
    }

    fn within(self, other: Self) -> Self {
        Self {
            first: self.first.max(other.first),
            last: self.last.min(other.last),
        }
    }

    fn len(self) -> u64 {
        if self.last < self.first {
            0
        } else {
            self.last.abs_diff(self.first) + 1
        }
    }
}

/// An extent along one axis, `start` included and `end` excluded.
#[derive(Clone, Copy)]
struct Span {
    start: f32,
    end: f32,
}

impl Span {
    fn horizontal(rectangle: Rectangle) -> Self {
        Self {
            start: rectangle.left,
            end: rectangle.right,
        }
    }

    fn vertical(rectangle: Rectangle) -> Self {
        Self {
            start: rectangle.top,
            end: rectangle.bottom,
        }
    }
}
