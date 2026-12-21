//! Where the motif is drawn on the output, and how big the output is.

use mugen_geometry::{CoordinateSpace, Size};

/// The tallest output retro-mugen asks the host for. Not a M.U.G.E.N limit:
/// a guard against a motif with an extreme `localcoord` shape asking for a
/// huge window or texture.
const MAXIMUM_OUTPUT_HEIGHT: f32 = 4096.0;

/// The motif scaled to the game width. Its height follows the motif's
/// shape, so a 4:3 motif in a 16:9 game gets a 4:3 output.
pub fn motif_space(local_size: Size, game_size: Size) -> CoordinateSpace {
    CoordinateSpace::fit_width(local_size, game_size.width)
}

/// The output size for a motif: the game width, and a height that keeps
/// the motif's shape.
pub fn output_size(space: &CoordinateSpace) -> Size {
    let size = space.size();
    Size::new(
        size.x.round() as u32,
        size.y.round().clamp(1.0, MAXIMUM_OUTPUT_HEIGHT) as u32,
    )
}
