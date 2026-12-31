//! What every decoder's tests check besides the pixels it gives: that a largest index it reports
//! is the largest of the indices it wrote, and that decoding into memory that held something
//! else, longer or shorter than the image, gives the same.

use super::{DecodedIndices, DecodedPixels};
use crate::SpriteError;

/// Decodes with `decode` into new memory and into used memory of several sizes, checks that they
/// agree and that a largest index reported is exact, and gives what new memory gave.
pub(crate) fn checked(
    decode: impl Fn(Vec<u8>) -> Result<DecodedPixels, SpriteError>,
) -> Result<DecodedPixels, SpriteError> {
    let fresh = decode(Vec::new());
    let length = match &fresh {
        Ok(DecodedPixels::Indices(decoded)) => decoded.indices.len(),
        Ok(DecodedPixels::Rgba { rgba, .. }) => rgba.len(),
        Err(_) => 0,
    };
    for buffer in used_buffers(length) {
        assert_eq!(decode(buffer), fresh, "decoded into used memory");
    }
    if let Ok(DecodedPixels::Indices(decoded)) = &fresh {
        assert_largest_index_is_exact(decoded);
    }
    fresh
}

/// As [`checked`], for a decoder that writes through the pixel writer, which always knows the
/// largest index: it must report one.
pub(crate) fn checked_known(
    decode: impl Fn(Vec<u8>) -> Result<DecodedPixels, SpriteError>,
) -> Result<DecodedPixels, SpriteError> {
    let decoded = checked(decode);
    if let Ok(DecodedPixels::Indices(indices)) = &decoded {
        assert!(indices.largest_index.is_some(), "the writer knows its largest index");
    }
    decoded
}

/// A largest index, when there is one, is the largest pixel; that of an image with none is 0.
pub(crate) fn assert_largest_index_is_exact(decoded: &DecodedIndices) {
    if let Some(largest_index) = decoded.largest_index {
        let scanned = decoded.indices.iter().copied().max().unwrap_or(u8::MIN);
        assert_eq!(largest_index, scanned, "the largest index reported against the pixels");
    }
}

/// Memory that held other pixels: shorter than an image of `length` and too small for it, as
/// long, longer, and shorter but with room for it. Its bytes are the largest indices, varied,
/// which a pixel left unwritten would show, in the image and in its largest index.
fn used_buffers(length: usize) -> Vec<Vec<u8>> {
    /// How many of the largest indices the bytes go through.
    const LEFTOVER_VALUES: usize = 7;
    let used = |length: usize, room: usize| {
        let mut buffer = Vec::with_capacity(room.max(length));
        buffer.extend((0..length).map(|place| u8::MAX - (place % LEFTOVER_VALUES) as u8));
        buffer
    };
    vec![
        used(length / 2, length / 2),
        used(length, length),
        used(2 * length + 1, 2 * length + 1),
        used(length / 2, 2 * length + 1),
    ]
}
