//! The PCX images inside SFF v1 and FNT v1 files, read as Ikemen-GO reads
//! them. Of the header, only the encoding, the pixel depth, the
//! image window and the bytes per line count.
//!
//! Run-length data fills the image line by line. A run stops at the end of
//! a line, and a stream that stops early repeats its last byte. Plain data
//! is the image itself, used only when its length is exactly the image's.

use mugen_geometry::Size;

use super::encoded_input::EncodedInput;
use super::pixel_writer::{largest_after, PixelWriter};
use super::{pixel_count, DecodedIndices, DecodedPixels, PixelDecoder};
use crate::bytes::{read_u16, read_u8};
use crate::{Palette, SpriteError};

/// The fixed header before the pixel data.
pub(crate) const HEADER_LENGTH: usize = 128;
/// The byte before a palette at the end of the image.
pub(crate) const PALETTE_MARKER: u8 = 0x0C;
/// Red, green and blue bytes per palette colour.
pub(crate) const COLOR_STRIDE: usize = 3;
/// The palette at the end of the image.
pub(crate) const PALETTE_LENGTH: usize = Palette::COLOR_COUNT * COLOR_STRIDE;

/// Header field offsets.
mod header {
    #[cfg(test)]
    pub const MANUFACTURER: usize = 0;
    pub const ENCODING: usize = 2;
    pub const BITS_PER_PIXEL: usize = 3;
    /// The image window: left, top, right and bottom, inclusive.
    pub const WINDOW_LEFT: usize = 4;
    pub const WINDOW_TOP: usize = 6;
    pub const WINDOW_RIGHT: usize = 8;
    pub const WINDOW_BOTTOM: usize = 10;
    #[cfg(test)]
    pub const PLANES: usize = 65;
    pub const BYTES_PER_LINE: usize = 66;
}

/// The encoding byte of run-length encoded data. Any other value means
/// plain data.
const ENCODING_RUN_LENGTH: u8 = 1;
/// The only pixel depth sprites use.
const SUPPORTED_BITS_PER_PIXEL: u8 = 8;
/// The top two bits of a byte that starts a run.
const RUN_FLAG: u8 = 0b1100_0000;
/// The run length, in the low six bits of a run byte.
const RUN_LENGTH_MASK: u8 = 0b0011_1111;

pub(crate) struct PcxDecoder;

impl PixelDecoder for PcxDecoder {
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        decode_indices(data, size, buffer).map(DecodedPixels::Indices)
    }
}

/// The image size written in a PCX header, in 16 bits like the fields it
/// comes from: a window whose end is before its start wraps around.
pub(crate) fn image_size(data: &[u8]) -> Result<Size, SpriteError> {
    let extent = |start: usize, end: usize| -> Result<u32, SpriteError> {
        let length = read_u16(data, end)?
            .wrapping_sub(read_u16(data, start)?)
            .wrapping_add(1);
        Ok(length as u32)
    };
    Ok(Size::new(
        extent(header::WINDOW_LEFT, header::WINDOW_RIGHT)?,
        extent(header::WINDOW_TOP, header::WINDOW_BOTTOM)?,
    ))
}

/// Decodes the palette indices of a PCX image, into `buffer`'s memory where it has room. Plain
/// data of the image's length is copied as it is, and its largest index isn't known.
pub(crate) fn decode_indices(data: &[u8], size: Size, mut buffer: Vec<u8>) -> Result<DecodedIndices, SpriteError> {
    if read_u8(data, header::BITS_PER_PIXEL)? != SUPPORTED_BITS_PER_PIXEL {
        return Err(SpriteError::UnsupportedFormat("PCX that is not 8-bit"));
    }
    let encoding = read_u8(data, header::ENCODING)?;
    let bytes_per_line = read_u16(data, header::BYTES_PER_LINE)? as usize;
    let pixels = data.get(HEADER_LENGTH..).unwrap_or_default();
    if encoding == ENCODING_RUN_LENGTH && bytes_per_line > 0 {
        let mut output = PixelWriter::new(size, buffer)?;
        let largest_index = decode_run_length(pixels, size.width as usize, bytes_per_line, &mut output);
        return Ok(output.finish(largest_index));
    }
    let pixel_count = pixel_count(size)?;
    buffer.clear();
    if pixels.len() == pixel_count {
        buffer.extend_from_slice(pixels);
        Ok(DecodedIndices::unscanned(buffer))
    } else {
        buffer.resize(pixel_count, Palette::TRANSPARENT_INDEX);
        Ok(DecodedIndices {
            indices: buffer,
            largest_index: Some(Palette::TRANSPARENT_INDEX),
        })
    }
}

/// Decodes run-length data into `output`; the largest index it wrote.
fn decode_run_length(pixels: &[u8], width: usize, bytes_per_line: usize, output: &mut PixelWriter) -> u8 {
    let mut input = EncodedInput::new(pixels);
    let mut column = 0;
    let mut largest = u8::MIN;
    while !output.is_full() {
        if input.is_at_last() {
            // Every read now gives this byte, so every pixel still owed is
            // this byte, whatever the lines say. Only an empty run writes
            // nothing, and that is where Ikemen-GO never finishes.
            let last = input.next_byte();
            if last != RUN_FLAG {
                let written = output.push_run(last, output.remaining());
                largest = largest_after(largest, last, written);
            }
            return largest;
        }
        let byte = input.next_byte();
        if byte & RUN_FLAG != RUN_FLAG {
            // One pixel, unless it is past the image's width, in a line's padding.
            if column < width {
                let written = output.push(byte);
                largest = largest_after(largest, byte, written);
            }
            column += 1;
            if column == bytes_per_line {
                column = 0;
            }
            continue;
        }
        let count = (byte & RUN_LENGTH_MASK) as usize;
        let value = input.next_byte();
        // A run never continues on the next line.
        let line_end = (column + count).min(bytes_per_line);
        let written = output.push_run(value, line_end.min(width).saturating_sub(column));
        largest = largest_after(largest, value, written);
        column = if line_end == bytes_per_line { 0 } else { line_end };
    }
    largest
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::encoding::checks::{checked, checked_known};
    use crate::Color;

    /// The decoder's indices, checked as every decoder's are (`checks`): run-length data goes
    /// through the pixel writer, so its largest index is known.
    fn decode_indices(data: &[u8], size: Size) -> Result<Vec<u8>, SpriteError> {
        let run_length = read_u8(data, header::ENCODING) == Ok(ENCODING_RUN_LENGTH)
            && read_u16(data, header::BYTES_PER_LINE).is_ok_and(|bytes_per_line| bytes_per_line > 0);
        let decode = |buffer| super::decode_indices(data, size, buffer).map(DecodedPixels::Indices);
        let decoded = if run_length {
            checked_known(decode)
        } else {
            checked(decode)
        };
        decoded.map(|pixels| match pixels {
            DecodedPixels::Indices(decoded) => decoded.indices,
            DecodedPixels::Rgba { .. } => panic!("indexed"),
        })
    }

    /// The "manufacturer" byte of every PCX file.
    const MANUFACTURER_ZSOFT: u8 = 10;
    const ONE_PLANE: u8 = 1;

    fn header_bytes(width: u16, height: u16, encoding: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; HEADER_LENGTH];
        bytes[header::MANUFACTURER] = MANUFACTURER_ZSOFT;
        bytes[header::ENCODING] = encoding;
        bytes[header::BITS_PER_PIXEL] = SUPPORTED_BITS_PER_PIXEL;
        bytes[header::WINDOW_RIGHT..header::WINDOW_RIGHT + 2].copy_from_slice(&(width - 1).to_le_bytes());
        bytes[header::WINDOW_BOTTOM..header::WINDOW_BOTTOM + 2].copy_from_slice(&(height - 1).to_le_bytes());
        bytes[header::PLANES] = ONE_PLANE;
        bytes[header::BYTES_PER_LINE..header::BYTES_PER_LINE + 2].copy_from_slice(&width.to_le_bytes());
        bytes
    }

    /// The palette marker and a palette where colour `i` is `(i, 0, 0)`.
    pub fn red_palette_bytes() -> Vec<u8> {
        let mut bytes = vec![PALETTE_MARKER];
        for index in 0..Palette::COLOR_COUNT {
            bytes.extend_from_slice(&[index as u8, 0, 0]);
        }
        bytes
    }

    /// A run-length encoded 8-bit PCX image without a palette.
    pub fn pcx_bytes_without_palette(width: u16, height: u16, indices: &[u8]) -> Vec<u8> {
        let mut bytes = header_bytes(width, height, ENCODING_RUN_LENGTH);
        for &index in indices {
            if index >= RUN_FLAG {
                bytes.push(RUN_FLAG | 1);
            }
            bytes.push(index);
        }
        bytes
    }

    /// A run-length encoded 8-bit PCX image with a palette where colour
    /// `i` is `(i, 0, 0)`.
    pub fn pcx_bytes(width: u16, height: u16, indices: &[u8]) -> Vec<u8> {
        let mut bytes = pcx_bytes_without_palette(width, height, indices);
        bytes.extend_from_slice(&red_palette_bytes());
        bytes
    }

    #[test]
    fn decodes_runs_and_palette() {
        let mut bytes = header_bytes(3, 1, ENCODING_RUN_LENGTH);
        bytes.extend_from_slice(&[0xC2, 7, 9]);
        bytes.extend_from_slice(&red_palette_bytes());
        let image = crate::Sprite::from_pcx(&bytes).unwrap();
        assert_eq!(image.size, Size::new(3, 1));
        let crate::SpritePixels::Indexed { indices, palette, .. } = image.pixels else {
            panic!("indexed")
        };
        assert_eq!(indices, [7, 7, 9]);
        assert_eq!(palette.color(200), Color::new(200, 0, 0));
    }

    #[test]
    fn runs_stop_at_the_end_of_a_line() {
        // Two rows of 2 pixels with 3 bytes per line: a run of 5 fills the
        // first line and its padding byte, and the rest is dropped.
        let mut bytes = header_bytes(2, 2, ENCODING_RUN_LENGTH);
        bytes[header::BYTES_PER_LINE] = 3;
        bytes.extend_from_slice(&[0xC5, 4, 1, 2, 3]);
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [4, 4, 1, 2]);
    }

    #[test]
    fn plain_data_is_used_only_when_its_length_is_the_images() {
        // Bytes at or above 0xC0 are pixels here, not runs.
        let mut bytes = header_bytes(2, 2, 0);
        bytes.extend_from_slice(&[0xC5, 4, 1, 2]);
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [0xC5, 4, 1, 2]);
        bytes.pop();
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [0, 0, 0, 0]);
    }

    #[test]
    fn any_encoding_but_run_length_is_plain() {
        let mut bytes = header_bytes(1, 2, 2);
        bytes.extend_from_slice(&[0xC5, 4]);
        assert_eq!(decode_indices(&bytes, Size::new(1, 2)).unwrap(), [0xC5, 4]);
    }

    #[test]
    fn no_bytes_per_line_is_plain() {
        let mut bytes = header_bytes(1, 2, ENCODING_RUN_LENGTH);
        bytes[header::BYTES_PER_LINE] = 0;
        bytes.extend_from_slice(&[0xC5, 4]);
        assert_eq!(decode_indices(&bytes, Size::new(1, 2)).unwrap(), [0xC5, 4]);
    }

    #[test]
    fn fewer_bytes_per_line_than_pixels_fill_the_image_in_order() {
        // One byte per line: a run stops after one pixel.
        let mut bytes = header_bytes(2, 2, ENCODING_RUN_LENGTH);
        bytes[header::BYTES_PER_LINE] = 1;
        bytes.extend_from_slice(&[0xC4, 7, 1, 2, 3]);
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [7, 1, 2, 3]);
    }

    #[test]
    fn padding_at_the_end_of_a_line_is_skipped() {
        let mut bytes = header_bytes(2, 2, ENCODING_RUN_LENGTH);
        bytes[header::BYTES_PER_LINE] = 3;
        bytes.extend_from_slice(&[1, 2, 9, 3, 4, 9]);
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_stream_that_stops_early_repeats_its_last_byte() {
        let mut bytes = header_bytes(2, 2, ENCODING_RUN_LENGTH);
        bytes.extend_from_slice(&[1, 2, 3]);
        assert_eq!(decode_indices(&bytes, Size::new(2, 2)).unwrap(), [1, 2, 3, 3]);
    }

    #[test]
    fn an_empty_stream_is_transparent() {
        let bytes = header_bytes(2, 1, ENCODING_RUN_LENGTH);
        assert_eq!(decode_indices(&bytes, Size::new(2, 1)).unwrap(), [0, 0]);
    }

    #[test]
    fn an_empty_run_as_the_last_byte_stops_decoding() {
        let mut bytes = header_bytes(3, 1, ENCODING_RUN_LENGTH);
        bytes.extend_from_slice(&[7, RUN_FLAG]);
        assert_eq!(decode_indices(&bytes, Size::new(3, 1)).unwrap(), [7, 0, 0]);
    }

    #[test]
    fn ignores_the_number_of_planes() {
        let mut bytes = header_bytes(1, 1, ENCODING_RUN_LENGTH);
        bytes[header::PLANES] = 3;
        bytes.push(5);
        assert_eq!(decode_indices(&bytes, Size::new(1, 1)).unwrap(), [5]);
    }

    #[test]
    fn rejects_other_pixel_depths() {
        let mut bytes = header_bytes(1, 1, ENCODING_RUN_LENGTH);
        bytes[header::BITS_PER_PIXEL] = 4;
        assert!(matches!(
            decode_indices(&bytes, Size::new(1, 1)),
            Err(SpriteError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn a_window_that_ends_before_it_starts_wraps_around() {
        let mut bytes = header_bytes(1, 1, ENCODING_RUN_LENGTH);
        bytes[header::WINDOW_LEFT] = 2;
        assert_eq!(image_size(&bytes).unwrap(), Size::new(u16::MAX as u32, 1));
    }

    use crate::encoding::reference_writer::{MadeUpNumbers, ReferenceWriter};

    /// PCX's rules over the plain writer, a pixel at a time: runs fill the image line by line
    /// and stop at the end of a line, the columns past the image's width are dropped, and once
    /// the stream is at its last byte that byte is every pixel still owed, unless it is an empty
    /// run. Plain data is the image when it has the image's length, else the image is
    /// transparent.
    fn reference_decode(body: &[u8], size: Size, encoding: u8, bytes_per_line: usize) -> Result<Vec<u8>, SpriteError> {
        let mut output = ReferenceWriter::new(size)?;
        let pixel_count = pixel_count(size)?;
        if encoding != ENCODING_RUN_LENGTH || bytes_per_line == 0 {
            if body.len() == pixel_count {
                body.iter().for_each(|&index| output.push(index));
            }
            return Ok(output.finish());
        }
        let mut input = EncodedInput::new(body);
        let mut column = 0;
        while !output.is_full() {
            if input.is_at_last() {
                let last = input.next_byte();
                if last != RUN_FLAG {
                    output.push_run(last, pixel_count);
                }
                break;
            }
            let byte = input.next_byte();
            let (count, value) = if byte & RUN_FLAG == RUN_FLAG {
                ((byte & RUN_LENGTH_MASK) as usize, input.next_byte())
            } else {
                (1, byte)
            };
            for _ in 0..count {
                if column == bytes_per_line {
                    break;
                }
                if column < size.width as usize {
                    output.push(value);
                }
                column += 1;
            }
            if column == bytes_per_line {
                column = 0;
            }
        }
        Ok(output.finish())
    }

    fn assert_matches_reference(body: &[u8], size: Size, encoding: u8, bytes_per_line: usize) {
        let mut bytes = header_bytes(1, 1, encoding);
        bytes[header::BYTES_PER_LINE..header::BYTES_PER_LINE + 2]
            .copy_from_slice(&(bytes_per_line as u16).to_le_bytes());
        bytes.extend_from_slice(body);
        assert_eq!(
            decode_indices(&bytes, size),
            reference_decode(body, size, encoding, bytes_per_line),
            "{size:?}, {bytes_per_line} bytes a line, encoding {encoding}, from {body:?}"
        );
    }

    /// Image widths and heights, and lines as long as the image, longer, and shorter.
    const WIDTHS: [u32; 7] = [1, 2, 3, 7, 8, 9, 17];
    const HEIGHTS: [u32; 4] = [0, 1, 2, 3];

    fn image_sizes() -> impl Iterator<Item = Size> {
        WIDTHS
            .into_iter()
            .flat_map(|width| HEIGHTS.map(|height| Size::new(width, height)))
    }

    /// None is shorter for a width of 1: a line of no bytes is read as plain data, tested apart.
    fn line_lengths(width: u32) -> [usize; 4] {
        let width = width as usize;
        [width, width + 1, width + 3, (width - 1).max(1)]
    }

    #[test]
    fn a_run_of_every_length_at_every_place_matches_the_reference() {
        for size in image_sizes() {
            for bytes_per_line in line_lengths(size.width) {
                for before in 0..10u8 {
                    for length in 0..=RUN_LENGTH_MASK {
                        // Pixels below the run flag, then a run of a colour only a run can give,
                        // then a pixel.
                        let mut body: Vec<u8> = (1..=before).collect();
                        body.extend_from_slice(&[RUN_FLAG | length, RUN_FLAG | length, 3]);
                        assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, bytes_per_line);
                        body.pop();
                        assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, bytes_per_line);
                    }
                }
            }
        }
    }

    #[test]
    fn made_up_streams_match_the_reference() {
        const STREAMS_PER_SIZE: usize = 40;
        const LONGEST_STREAM: usize = 120;
        let mut numbers = MadeUpNumbers::new(0x5EED_00C0);
        for size in image_sizes() {
            for bytes_per_line in line_lengths(size.width) {
                for _ in 0..STREAMS_PER_SIZE {
                    let mut body = Vec::new();
                    for _ in 0..numbers.below(LONGEST_STREAM) {
                        if numbers.chance(40) {
                            body.push(RUN_FLAG | (numbers.byte() & RUN_LENGTH_MASK));
                        }
                        body.push(numbers.byte());
                    }
                    let body = numbers.maybe_cut(body, 20);
                    assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, bytes_per_line);
                }
            }
            // Plain data, of the image's length and not.
            let pixels = (size.width * size.height) as usize;
            for length in [pixels, pixels + 1, pixels.saturating_sub(1)] {
                let body: Vec<u8> = (0..length).map(|_| numbers.byte()).collect();
                assert_matches_reference(&body, size, 0, size.width as usize);
                assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, 0);
            }
        }
    }

    #[test]
    fn a_large_image_matches_the_reference() {
        // Long lines of long and short runs, cut and whole, as a stage's background has.
        const WIDTH: u32 = 640;
        const HEIGHT: u32 = 48;
        const RUNS: usize = 8000;
        let mut numbers = MadeUpNumbers::new(0x5EED_0640);
        for bytes_per_line in [WIDTH as usize, WIDTH as usize + 1] {
            let mut body = Vec::new();
            for _ in 0..RUNS {
                let length = if numbers.chance(50) {
                    numbers.below(9) as u8
                } else {
                    numbers.byte()
                };
                body.extend_from_slice(&[RUN_FLAG | (length & RUN_LENGTH_MASK), numbers.byte()]);
                body.push(numbers.byte() & !RUN_FLAG);
            }
            let size = Size::new(WIDTH, HEIGHT);
            assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, bytes_per_line);
            body.truncate(body.len() / 2);
            assert_matches_reference(&body, size, ENCODING_RUN_LENGTH, bytes_per_line);
        }
    }
}
