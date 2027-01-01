//! PNG sprite data (SFF v2 formats 10, 11 and 12). An indexed PNG keeps
//! its palette indices and is drawn with the sprite file's palette, not
//! the PNG's own; other PNGs become red, green, blue, alpha pixels.
//!
//! [`encode`] writes a decoded sprite's pixels back as a PNG, for the SFF v2 writer.

use std::borrow::Cow;
use std::io::Cursor;

use mugen_geometry::Size;

use super::pixel_count;
use super::pixel_writer::{largest_after, PixelWriter};
use super::{DecodedIndices, DecodedPixels, PixelDecoder};
use crate::{Palette, SpriteError, SpritePixels};

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
const OPAQUE_ALPHA: u8 = u8::MAX;

pub(crate) struct PngDecoder;

impl PixelDecoder for PngDecoder {
    /// An indexed PNG of one byte a pixel is decoded into `buffer`'s memory, and becomes the
    /// image (its largest index unknown); one of fewer bits is unpacked into it.
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        let invalid = |_| SpriteError::Corrupt("invalid PNG");
        let mut decoder = png::Decoder::new(Cursor::new(data));
        // Keep palette indices as they are; expand 16-bit channels to 8 bits.
        decoder.set_transformations(png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(invalid)?;
        let buffer_size = reader
            .output_buffer_size()
            .ok_or(SpriteError::Corrupt("PNG too large"))?;
        if let (color_type, png::BitDepth::Eight) = reader.output_color_type() {
            if matches!(
                color_type,
                png::ColorType::Rgb | png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha
            ) && !reader.info().interlaced
            {
                return rgba_by_rows(&mut reader, color_type, size);
            }
        }
        let one_byte_a_pixel = reader.output_color_type() == (png::ColorType::Indexed, png::BitDepth::Eight);
        let (mut decoded, spare) = if one_byte_a_pixel {
            (buffer, Vec::new())
        } else {
            (Vec::new(), buffer)
        };
        // Zeroed, as the PNG decoder is not relied on to write every byte; new memory comes
        // zeroed.
        let reused = decoded.capacity() >= buffer_size;
        if reused {
            decoded.clear();
            decoded.resize(buffer_size, 0);
        } else {
            decoded = vec![0; buffer_size];
        }
        let frame = reader.next_frame(&mut decoded).map_err(invalid)?;
        if one_byte_a_pixel && frame.line_size == frame.width as usize {
            return whole_rows(decoded, frame.buffer_size(), size, reused).map(DecodedPixels::Indices);
        }
        let whole_rgba = (png::ColorType::Rgba, png::BitDepth::Eight);
        if (frame.color_type, frame.bit_depth) == whole_rgba && frame.line_size == frame.width as usize * RGBA_BYTES {
            return whole_rgba_rows(decoded, frame.buffer_size(), size)
                .map(|rgba| DecodedPixels::Rgba { rgba, opaque: false });
        }
        let rows = Rows {
            bytes: &decoded[..frame.buffer_size()],
            line_size: frame.line_size,
            width: frame.width as usize,
        };
        match frame.color_type {
            png::ColorType::Indexed => rows.indices(frame.bit_depth, size, spare).map(DecodedPixels::Indices),
            color_type => {
                if frame.bit_depth != png::BitDepth::Eight {
                    return Err(SpriteError::UnsupportedFormat("PNG with less than 8 bits per channel"));
                }
                rows.rgba(color_type, size)
                    .map(|rgba| DecodedPixels::Rgba { rgba, opaque: false })
            }
        }
    }
}

/// Red, green and blue, in a PNG's palette.
const PNG_PALETTE_COLOR_STRIDE: usize = 3;

/// What an image with no pixels is written as: one pixel, the least a PNG holds.
const EMPTY_IMAGE_SIZE: Size = Size::new(1, 1);

/// `pixels`, an image of `size`, as a PNG: 8-bit indices with a palette of the colours they use,
/// or 8-bit red, green, blue and alpha. Reading it back gives the same pixels. The PNG's palette
/// is only there because the format needs one: the sprite file's palette is what draws it.
///
/// A PNG can't be empty, so an image with no pixels is written as one transparent pixel: its
/// sprite header keeps the real size, and decoding stops at that size. The same pixels always
/// give the same bytes.
pub(crate) fn encode(pixels: &SpritePixels, size: Size) -> Result<Vec<u8>, SpriteError> {
    let unwritable = |_| SpriteError::Unwritable("the PNG encoder refused the image");
    let empty = size.width == 0 || size.height == 0;
    let encoded = if empty { EMPTY_IMAGE_SIZE } else { size };
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, encoded.width, encoded.height);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let data: Cow<'_, [u8]> = match pixels {
        SpritePixels::Indexed { indices, palette, .. } => {
            encoder.set_color(png::ColorType::Indexed);
            let used_colors = indices.iter().max().map_or(1, |&highest| usize::from(highest) + 1);
            let mut png_palette = Vec::with_capacity(used_colors * PNG_PALETTE_COLOR_STRIDE);
            for color in &palette.colors()[..used_colors] {
                png_palette.extend_from_slice(&[color.red, color.green, color.blue]);
            }
            encoder.set_palette(png_palette);
            if empty {
                Cow::Owned(vec![0])
            } else {
                Cow::Borrowed(indices)
            }
        }
        SpritePixels::TrueColor { rgba, .. } => {
            encoder.set_color(png::ColorType::Rgba);
            if empty {
                Cow::Owned(vec![0; RGBA_BYTES])
            } else {
                Cow::Borrowed(rgba)
            }
        }
    };
    let mut writer = encoder.write_header().map_err(unwritable)?;
    writer.write_image_data(&data).map_err(unwritable)?;
    writer.finish().map_err(unwritable)?;
    Ok(bytes)
}

/// The indices of a PNG of one byte a pixel, whose rows follow one another with nothing between
/// them: the first `length` bytes of `buffer`, which it was decoded into, are the pixels row after
/// row, and become the sprite's image as they are, cut or padded to its size as [`Rows`] would.
/// Its largest index isn't known: finding it is reading every pixel, which an engine does.
fn whole_rows(mut buffer: Vec<u8>, length: usize, size: Size, reused: bool) -> Result<DecodedIndices, SpriteError> {
    let pixel_count = pixel_count(size)?;
    buffer.truncate(length.min(pixel_count));
    buffer.resize(pixel_count, Palette::TRANSPARENT_INDEX);
    // A sprite smaller than its PNG keeps no more than its own pixels; memory lent to decode into
    // is its lender's to keep.
    if !reused {
        buffer.shrink_to_fit();
    }
    Ok(DecodedIndices::unscanned(buffer))
}

/// The pixels of a PNG of red, green, blue and alpha bytes, as [`whole_rows`] gives indices: the
/// memory it was decoded into becomes the image. Pixels the PNG doesn't cover are transparent
/// black.
fn whole_rgba_rows(mut buffer: Vec<u8>, length: usize, size: Size) -> Result<Vec<u8>, SpriteError> {
    let rgba_length = pixel_count(size)? * RGBA_BYTES;
    buffer.truncate(length.min(rgba_length));
    buffer.resize(rgba_length, 0);
    buffer.shrink_to_fit();
    Ok(buffer)
}

/// The pixels of a PNG that isn't interlaced, of 8-bit gray, gray and alpha, or red, green and
/// blue, as red, green, blue and alpha bytes, cut or padded to `size` as [`Rows`] would. Each row
/// is decoded into memory of its own and widened from there, so the PNG's own pixels are never
/// held whole. They are opaque when the PNG has no alpha and covers the sprite.
fn rgba_by_rows<R: std::io::BufRead + std::io::Seek>(
    reader: &mut png::Reader<R>,
    color_type: png::ColorType,
    size: Size,
) -> Result<DecodedPixels, SpriteError> {
    let invalid = |_| SpriteError::Corrupt("invalid PNG");
    let rgba_length = pixel_count(size)? * RGBA_BYTES;
    let line_size = reader
        .output_line_size(reader.info().width)
        .ok_or(SpriteError::Corrupt("PNG too large"))?;
    let mut line = vec![0; line_size];
    let mut rgba = Vec::with_capacity(rgba_length);
    // Every row is read, those past the sprite too: a PNG cut short is refused whole.
    while reader.read_row(&mut line).map_err(invalid)?.is_some() {
        let left = (rgba_length - rgba.len()) / RGBA_BYTES;
        widen_line(color_type, &line, left, &mut rgba);
    }
    let opaque = color_type != png::ColorType::GrayscaleAlpha && rgba.len() == rgba_length;
    // Pixels the PNG doesn't cover are transparent black.
    rgba.resize(rgba_length, 0);
    Ok(DecodedPixels::Rgba { rgba, opaque })
}

/// Appends the first `most` pixels of `line`, a row of 8-bit gray, gray and alpha, or red, green and
/// blue, to `rgba`.
fn widen_line(color_type: png::ColorType, line: &[u8], most: usize, rgba: &mut Vec<u8>) {
    match color_type {
        png::ColorType::Grayscale => widen(line, most, rgba, |[gray]| [gray, gray, gray, OPAQUE_ALPHA]),
        png::ColorType::GrayscaleAlpha => widen(line, most, rgba, |[gray, alpha]| [gray, gray, gray, alpha]),
        _ => widen(line, most, rgba, |[red, green, blue]| [red, green, blue, OPAQUE_ALPHA]),
    }
}

/// A true-colour PNG decoded a row at a time, as [`PngDecoder`] decodes it whole.
pub(crate) struct PngRows<T: AsRef<[u8]>> {
    reader: png::Reader<Cursor<T>>,
    color_type: png::ColorType,
    /// The row last read, as the PNG has it: empty for one that has all four bytes a pixel.
    line: Vec<u8>,
    rgba: Vec<u8>,
}

impl<T: AsRef<[u8]>> PngRows<T> {
    /// Reads the PNG in `data`, `width` pixels wide. `None` for one whose rows aren't those of its
    /// sprite as they are stored: one of another width, an indexed one, an interlaced one, and one
    /// that can't be read.
    pub(crate) fn new(data: T, width: u32) -> Option<Self> {
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_transformations(png::Transformations::STRIP_16);
        let reader = decoder.read_info().ok()?;
        let (color_type, png::BitDepth::Eight) = reader.output_color_type() else {
            return None;
        };
        let info = reader.info();
        if color_type == png::ColorType::Indexed || info.interlaced || info.width != width {
            return None;
        }
        let line_size = match color_type {
            png::ColorType::Rgba => 0,
            _ => reader.output_line_size(width)?,
        };
        Some(Self {
            line: vec![0; line_size],
            rgba: vec![0; width as usize * RGBA_BYTES],
            reader,
            color_type,
        })
    }

    /// The next row, as red, green, blue and alpha bytes. `None` after the last, and where the PNG
    /// can't be read any further.
    pub(crate) fn next_row(&mut self) -> Option<&[u8]> {
        if self.color_type == png::ColorType::Rgba {
            self.reader.read_row(&mut self.rgba).ok()??;
            return Some(&self.rgba);
        }
        self.reader.read_row(&mut self.line).ok()??;
        self.rgba.clear();
        widen_line(self.color_type, &self.line, usize::MAX, &mut self.rgba);
        Some(&self.rgba)
    }
}

/// Appends the first `most` pixels of `line` to `rgba`, each as `color` widens it. Written over
/// whole arrays, which the compiler makes vector instructions of.
fn widen<const CHANNELS: usize>(
    line: &[u8],
    most: usize,
    rgba: &mut Vec<u8>,
    color: impl Fn([u8; CHANNELS]) -> [u8; RGBA_BYTES],
) {
    let (pixels, _) = line.as_chunks::<CHANNELS>();
    let pixels = &pixels[..pixels.len().min(most)];
    let start = rgba.len();
    rgba.resize(start + pixels.len() * RGBA_BYTES, 0);
    let (widened, _) = rgba[start..].as_chunks_mut::<RGBA_BYTES>();
    for (widened, &pixel) in widened.iter_mut().zip(pixels) {
        *widened = color(pixel);
    }
}

/// The decoded rows of a PNG. Pixels are read row after row and fill the
/// sprite's image in order, cut or padded to its size.
struct Rows<'a> {
    bytes: &'a [u8],
    line_size: usize,
    width: usize,
}

impl Rows<'_> {
    fn lines(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes.chunks(self.line_size.max(1))
    }

    /// Palette indices of 1, 2, 4 or 8 bits. Smaller indices are packed
    /// several to a byte, the first pixel in the highest bits. Each byte is
    /// taken apart in turn, with no division by pixel: on 32-bit ARM a
    /// division is a call.
    fn indices(&self, bit_depth: png::BitDepth, size: Size, buffer: Vec<u8>) -> Result<DecodedIndices, SpriteError> {
        let bits = bit_depth as u32;
        let mask = ((1u16 << bits) - 1) as u8;
        let mut output = PixelWriter::new(size, buffer)?;
        let mut largest = u8::MIN;
        'lines: for line in self.lines() {
            let mut columns_left = self.width;
            for &byte in line {
                let mut shift = u8::BITS;
                while shift > 0 {
                    if columns_left == 0 {
                        continue 'lines;
                    }
                    if output.is_full() {
                        break 'lines;
                    }
                    shift -= bits;
                    let index = (byte >> shift) & mask;
                    let written = output.push(index);
                    largest = largest_after(largest, index, written);
                    columns_left -= 1;
                }
            }
        }
        Ok(output.finish(largest))
    }

    /// 8-bit gray, gray and alpha, or red green blue pixels, as red, green, blue and alpha bytes;
    /// ones that have all four already are [`whole_rgba_rows`].
    fn rgba(&self, color_type: png::ColorType, size: Size) -> Result<Vec<u8>, SpriteError> {
        let rgba_length = pixel_count(size)? * RGBA_BYTES;
        let channels = color_type.samples();
        let mut rgba = Vec::with_capacity(rgba_length);
        'lines: for line in self.lines() {
            for pixel in line[..self.width * channels].chunks_exact(channels) {
                if rgba.len() == rgba_length {
                    break 'lines;
                }
                let color = match color_type {
                    png::ColorType::Grayscale => [pixel[0], pixel[0], pixel[0], OPAQUE_ALPHA],
                    png::ColorType::GrayscaleAlpha => [pixel[0], pixel[0], pixel[0], pixel[1]],
                    png::ColorType::Rgb => [pixel[0], pixel[1], pixel[2], OPAQUE_ALPHA],
                    // Red, green, blue, alpha.
                    _ => [pixel[0], pixel[1], pixel[2], pixel[3]],
                };
                rgba.extend_from_slice(&color);
            }
        }
        // Pixels the PNG doesn't cover are transparent black.
        rgba.resize(rgba_length, 0);
        Ok(rgba)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::encoding::checks::checked;

    const BITS_PER_BYTE: usize = 8;

    /// A PNG of the given colour type and depth with already packed rows.
    pub fn png_bytes(
        width: u32,
        height: u32,
        color_type: png::ColorType,
        bit_depth: png::BitDepth,
        rows: &[u8],
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color_type);
        encoder.set_depth(bit_depth);
        if color_type == png::ColorType::Indexed {
            // A PNG palette the decoder must ignore.
            encoder.set_palette(vec![255; 16 * 3]);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(rows).unwrap();
        writer.finish().unwrap();
        bytes
    }

    /// What the decoder gives, checked as every decoder's is (`checks`), without its largest
    /// index, which [`indices_of_fewer_bits_know_their_largest_index`] looks at.
    fn decode(bytes: &[u8], size: Size) -> DecodedPixels {
        match checked(|buffer| PngDecoder.decode(bytes, size, buffer)).unwrap() {
            DecodedPixels::Indices(decoded) => indices(decoded.indices),
            rgba => rgba,
        }
    }

    fn indices(indices: Vec<u8>) -> DecodedPixels {
        DecodedPixels::Indices(DecodedIndices {
            indices,
            largest_index: None,
        })
    }

    #[test]
    fn indices_of_fewer_bits_know_their_largest_index() {
        // An 8-bit PNG's rows are the image as they are: their largest index is left to find.
        let largest = |bit_depth, rows: &[u8]| match PngDecoder.decode(
            &png_bytes(2, 1, png::ColorType::Indexed, bit_depth, rows),
            Size::new(2, 1),
            Vec::new(),
        ) {
            Ok(DecodedPixels::Indices(decoded)) => decoded.largest_index,
            other => panic!("indexed, not {other:?}"),
        };
        assert_eq!(largest(png::BitDepth::Eight, &[3, 9]), None);
        assert_eq!(largest(png::BitDepth::Four, &[0b0011_1001]), Some(9));
        assert_eq!(largest(png::BitDepth::Two, &[0b0110_0000]), Some(2));
        assert_eq!(largest(png::BitDepth::One, &[0b0000_0000]), Some(0));
    }

    #[test]
    fn reads_8_bit_indices() {
        let bytes = png_bytes(2, 2, png::ColorType::Indexed, png::BitDepth::Eight, &[1, 2, 3, 4]);
        assert_eq!(decode(&bytes, Size::new(2, 2)), indices(vec![1, 2, 3, 4]));
    }

    #[test]
    fn unpacks_indices_smaller_than_a_byte() {
        // Two rows of three 2-bit pixels, each row padded to a byte.
        let rows = [0b01_10_11_00, 0b11_00_01_00];
        let bytes = png_bytes(3, 2, png::ColorType::Indexed, png::BitDepth::Two, &rows);
        assert_eq!(decode(&bytes, Size::new(3, 2)), indices(vec![1, 2, 3, 3, 0, 1]));
        let rows = [0b1010_0101];
        let bytes = png_bytes(2, 1, png::ColorType::Indexed, png::BitDepth::Four, &rows);
        assert_eq!(decode(&bytes, Size::new(2, 1)), indices(vec![10, 5]));
        let rows = [0b1011_0000];
        let bytes = png_bytes(4, 1, png::ColorType::Indexed, png::BitDepth::One, &rows);
        assert_eq!(decode(&bytes, Size::new(4, 1)), indices(vec![1, 0, 1, 1]));
    }

    #[test]
    fn reads_true_colour_as_rgba() {
        let bytes = png_bytes(1, 2, png::ColorType::Rgb, png::BitDepth::Eight, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(
            decode(&bytes, Size::new(1, 2)),
            DecodedPixels::Rgba {
                rgba: vec![1, 2, 3, 255, 4, 5, 6, 255],
                opaque: true
            }
        );
    }

    #[test]
    fn only_a_picture_without_alpha_that_covers_its_sprite_is_known_to_be_opaque() {
        let opaque = |color: png::ColorType, pixels: &[u8], size: Size| {
            let bytes = png_bytes(1, 2, color, png::BitDepth::Eight, pixels);
            match decode(&bytes, size) {
                DecodedPixels::Rgba { rgba, opaque } => (opaque, rgba.chunks_exact(4).all(|pixel| pixel[3] == 255)),
                DecodedPixels::Indices(_) => panic!("true colour"),
            }
        };
        let covered = Size::new(1, 2);
        let rgb = [1, 2, 3, 4, 5, 6];
        assert_eq!(opaque(png::ColorType::Rgb, &rgb, covered), (true, true));
        assert_eq!(opaque(png::ColorType::Rgb, &rgb, Size::new(1, 1)), (true, true));
        assert_eq!(
            opaque(png::ColorType::Rgb, &rgb, Size::new(1, 3)),
            (false, false),
            "padded"
        );
        assert_eq!(opaque(png::ColorType::Grayscale, &[7, 8], covered), (true, true));
        assert_eq!(
            opaque(png::ColorType::GrayscaleAlpha, &[7, 255, 8, 0], covered),
            (false, false)
        );
        let rgba = [1, 2, 3, 255, 4, 5, 6, 255];
        assert_eq!(
            opaque(png::ColorType::Rgba, &rgba, covered),
            (false, true),
            "not looked at"
        );
    }

    /// The rows [`PngRows`] gives of `bytes`, one after the other, when it reads them by rows.
    fn rows(bytes: &[u8], width: u32) -> Option<Vec<u8>> {
        let mut rows = PngRows::new(bytes, width)?;
        let mut read = Vec::new();
        while let Some(row) = rows.next_row() {
            read.extend_from_slice(row);
        }
        Some(read)
    }

    #[test]
    fn a_true_colour_picture_read_by_rows_has_the_pixels_of_one_read_whole() {
        let size = Size::new(3, 4);
        for (color, channels) in [
            (png::ColorType::Rgba, 4),
            (png::ColorType::Rgb, 3),
            (png::ColorType::GrayscaleAlpha, 2),
            (png::ColorType::Grayscale, 1),
        ] {
            let pixels: Vec<u8> = (0..size.width * size.height * channels)
                .map(|at| at as u8 * 5)
                .collect();
            let bytes = png_bytes(size.width, size.height, color, png::BitDepth::Eight, &pixels);
            let DecodedPixels::Rgba { rgba, .. } = decode(&bytes, size) else {
                panic!("true colour");
            };
            assert_eq!(rows(&bytes, size.width), Some(rgba), "{color:?}");
            assert_eq!(rows(&bytes, size.width + 1), None, "another width than its sprite's");
        }
        let indexed = png_bytes(2, 1, png::ColorType::Indexed, png::BitDepth::Eight, &[1, 2]);
        assert_eq!(rows(&indexed, 2), None);
        assert_eq!(rows(b"not a png", 2), None);
    }

    #[test]
    fn an_image_empty_one_way_is_written_as_one_pixel() {
        for size in [Size::new(10, 0), Size::new(0, 3), Size::new(0, 0)] {
            let pixels = SpritePixels::TrueColor {
                rgba: Vec::new(),
                opaque: false,
            };
            assert!(encode(&pixels, size).is_ok(), "{size:?}");
        }
    }

    #[test]
    fn rejects_invalid_data() {
        assert_eq!(
            PngDecoder.decode(b"not a png", Size::new(1, 1), Vec::new()),
            Err(SpriteError::Corrupt("invalid PNG"))
        );
    }

    use crate::encoding::reference_writer::{MadeUpNumbers, ReferenceWriter};

    /// The indices of packed `rows` of a PNG `width` wide, a pixel at a time, filling an image
    /// of `size` in order, cut or padded to it.
    fn reference_indices(rows: &[u8], width: usize, bits: usize, size: Size) -> Vec<u8> {
        let row_length = (width * bits).div_ceil(BITS_PER_BYTE);
        let mut output = ReferenceWriter::new(size).unwrap();
        for row in rows.chunks(row_length) {
            for column in 0..width {
                let bit = column * bits;
                let byte = row[bit / BITS_PER_BYTE];
                let shift = BITS_PER_BYTE - bits - bit % BITS_PER_BYTE;
                output.push((byte >> shift) & ((1 << bits) - 1) as u8);
            }
        }
        output.finish()
    }

    #[test]
    fn indices_of_every_depth_and_width_match_the_reference() {
        // Images the sprite's size, smaller and larger, so the PNG's pixels are cut or padded.
        const WIDTHS: std::ops::RangeInclusive<u32> = 1..=17;
        const HEIGHTS: std::ops::RangeInclusive<u32> = 1..=3;
        let mut numbers = MadeUpNumbers::new(0x5EED_0010);
        for bit_depth in [
            png::BitDepth::One,
            png::BitDepth::Two,
            png::BitDepth::Four,
            png::BitDepth::Eight,
        ] {
            let bits = bit_depth as usize;
            for width in WIDTHS {
                for height in HEIGHTS {
                    let row_length = (width as usize * bits).div_ceil(BITS_PER_BYTE);
                    let rows: Vec<u8> = (0..row_length * height as usize).map(|_| numbers.byte()).collect();
                    let bytes = png_bytes(width, height, png::ColorType::Indexed, bit_depth, &rows);
                    for size in [
                        Size::new(width, height),
                        Size::new(width, height - 1),
                        Size::new(width + 1, height),
                        Size::new(1, 1),
                        Size::new(0, 0),
                        Size::new(width + 3, height + 2),
                    ] {
                        assert_eq!(
                            decode(&bytes, size),
                            indices(reference_indices(&rows, width as usize, bits, size)),
                            "{bits} bits, {width} × {height} into {size:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_sprite_too_large_fails_after_the_png_is_read() {
        let bytes = png_bytes(1, 1, png::ColorType::Indexed, png::BitDepth::Eight, &[1]);
        assert_eq!(
            PngDecoder.decode(&bytes, Size::new(u16::MAX as u32, u16::MAX as u32), Vec::new()),
            Err(SpriteError::UnsupportedFormat(
                "sprite larger than the supported maximum"
            ))
        );
        assert_eq!(
            PngDecoder.decode(
                &bytes[..bytes.len() / 2],
                Size::new(u16::MAX as u32, u16::MAX as u32),
                Vec::new()
            ),
            Err(SpriteError::Corrupt("invalid PNG"))
        );
    }
}
