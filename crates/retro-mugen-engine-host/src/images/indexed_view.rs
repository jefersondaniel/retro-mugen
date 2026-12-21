//! An indexed sprite's pixels as the engine takes them to make its image: lent, not handed over,
//! with the largest index decoding found.

use engine::prelude::*;
use mugen_geometry::Size;

/// The engine's view of `indices`, an indexed sprite of `size`, with its largest index when
/// decoding knew it (`SpritePixels::Indexed`), so making its image doesn't read every pixel to
/// find it. Decoding reports it exactly, which the sprite crate's tests check against the pixels:
/// the engine trusts it, checking palettes against it.
pub(crate) fn indexed_image_view(
    size: Size,
    indices: &[u8],
    largest_index: Option<u8>,
) -> anyhow::Result<IndexedImageView<'_>> {
    let view = IndexedImageView::new(size.width, size.height, indices)?;
    Ok(match largest_index {
        Some(largest_index) => view.with_largest_index(largest_index),
        None => view,
    })
}
