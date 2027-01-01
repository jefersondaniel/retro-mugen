//! How sprite pixels are stored. Each encoding is a strategy, a
//! [`PixelDecoder`], and [`SpriteEncoding`] picks the strategy for a
//! sprite.
//!
//! The SFF RLE8, RLE5 and LZ5 schemes exist only in sprite files, so no
//! crate implements them. These decoders and the PCX one behave as
//! Ikemen-GO's do. PNG uses the `png` crate.

use mugen_geometry::Size;

use crate::{Palette, SpriteError};

#[cfg(test)]
pub(crate) mod checks;
mod encoded_input;
mod lz5;
pub(crate) mod pcx;
mod pixel_writer;
pub(crate) mod png;
mod raw;
#[cfg(test)]
pub(crate) mod reference_writer;
mod rle5;
mod rle8;

pub(crate) use lz5::Lz5Decoder;
pub(crate) use pcx::PcxDecoder;
pub(crate) use png::{PngDecoder, PngRows};
pub(crate) use raw::RawDecoder;
pub(crate) use rle5::Rle5Decoder;
pub(crate) use rle8::Rle8Decoder;

/// The largest image a sprite may decode to. Width and height are 16-bit,
/// so a corrupt header could otherwise ask for 4 billion pixels. Real
/// sprites are far smaller: the largest stock sprite, a stage background,
/// has about 4.5 million. This limit is our own, not part of the format.
/// Other readers of pictures, a font's glyphs among them, hold theirs to it too.
pub const MAXIMUM_PIXEL_COUNT: usize = 8192 * 8192;

/// Decoded pixels, before the sprite file gives indexed ones a palette.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum DecodedPixels {
    Indices(DecodedIndices),
    /// Red, green, blue and alpha bytes per pixel, and whether every pixel is known to be opaque.
    Rgba {
        rgba: Vec<u8>,
        opaque: bool,
    },
}

/// One palette index per pixel, and the largest of them where the decoder knows it from what it
/// wrote, without reading the pixels again.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct DecodedIndices {
    pub indices: Vec<u8>,
    /// Exactly the largest of `indices`, never more: an engine checks palettes against it, and
    /// SFF v2 palettes can be short. `None` where the decoder didn't see each pixel it wrote. An
    /// image of no pixels has 0, the least, as an engine takes it.
    pub largest_index: Option<u8>,
}

impl DecodedIndices {
    /// Indices the decoder took as they were, whose largest isn't known unless there are none.
    pub fn unscanned(indices: Vec<u8>) -> Self {
        let largest_index = indices.is_empty().then_some(Palette::TRANSPARENT_INDEX);
        Self { indices, largest_index }
    }
}

/// Turns one encoding's bytes into pixels.
pub(crate) trait PixelDecoder {
    /// `data` is the sprite's payload only: readers strip any container
    /// header, such as the decoded-length prefix of SFF v2. The result has
    /// exactly `size.width × size.height` pixels. `buffer` is memory to decode into, such as
    /// a decoded sprite's indices given back: what it holds doesn't matter, and an empty one is
    /// as good as none.
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError>;
}

/// The encoding of a sprite's pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum SpriteEncoding {
    /// An SFF v1 PCX image.
    Pcx,
    Raw,
    Rle8,
    Rle5,
    Lz5,
    /// SFF v2 formats 10, 11 and 12 (PNG8, PNG24, PNG32): the PNG itself
    /// says how its pixels are stored.
    Png,
    /// A format byte this reader doesn't know. Reading the file still
    /// works; decoding the sprite fails.
    Unknown(u8),
}

impl SpriteEncoding {
    /// The encoding named by the format byte of an SFF v2 sprite. Byte 1 is
    /// listed as invalid by the format and reads as unknown.
    pub fn from_version2_format(format: u8) -> Self {
        const RAW: u8 = 0;
        const RLE8: u8 = 2;
        const RLE5: u8 = 3;
        const LZ5: u8 = 4;
        const PNG8: u8 = 10;
        const PNG24: u8 = 11;
        const PNG32: u8 = 12;
        match format {
            RAW => Self::Raw,
            RLE8 => Self::Rle8,
            RLE5 => Self::Rle5,
            LZ5 => Self::Lz5,
            PNG8 | PNG24 | PNG32 => Self::Png,
            other => Self::Unknown(other),
        }
    }

    /// The most bytes a pixel takes once decoded, before it is: a PNG can be true colour, red,
    /// green, blue and alpha, and every other encoding is one palette index.
    pub fn most_bytes_per_pixel(self) -> u64 {
        const INDEX_BYTES: u64 = 1;
        const RGBA_BYTES: u64 = 4;
        match self {
            Self::Png => RGBA_BYTES,
            Self::Pcx | Self::Raw | Self::Rle8 | Self::Rle5 | Self::Lz5 | Self::Unknown(_) => INDEX_BYTES,
        }
    }

    /// The pixels of `data`, decoded into `buffer`'s memory where it has room (see
    /// [`PixelDecoder::decode`]).
    pub fn decode(self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        match self {
            Self::Pcx => PcxDecoder.decode(data, size, buffer),
            Self::Raw => RawDecoder.decode(data, size, buffer),
            Self::Rle8 => Rle8Decoder.decode(data, size, buffer),
            Self::Rle5 => Rle5Decoder.decode(data, size, buffer),
            Self::Lz5 => Lz5Decoder.decode(data, size, buffer),
            Self::Png => PngDecoder.decode(data, size, buffer),
            Self::Unknown(_) => Err(SpriteError::UnsupportedFormat("unknown SFF v2 sprite format")),
        }
    }
}

/// The number of pixels of an image, refused above
/// [`MAXIMUM_PIXEL_COUNT`].
pub(crate) fn pixel_count(size: Size) -> Result<usize, SpriteError> {
    let count = size.width as usize * size.height as usize;
    if count > MAXIMUM_PIXEL_COUNT {
        return Err(SpriteError::UnsupportedFormat(
            "sprite larger than the supported maximum",
        ));
    }
    Ok(count)
}

/// `buffer` made `length` bytes long, for a decoder that writes every one of them: its memory when
/// it has room, where only bytes past its present length are written (zeroed); else new memory,
/// and `buffer` goes. What it held stays in the bytes it keeps, for the decoder to write over.
pub(crate) fn buffer_of_length(mut buffer: Vec<u8>, length: usize) -> Vec<u8> {
    if buffer.capacity() < length {
        // Growing it would copy what it holds, which nothing needs.
        return vec![Palette::TRANSPARENT_INDEX; length];
    }
    buffer.resize(length, Palette::TRANSPARENT_INDEX);
    buffer
}
