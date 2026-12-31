//! RLE8: a byte `01xxxxxx` repeats the next byte `xxxxxx` times; any other
//! byte is one pixel.

use mugen_geometry::Size;

use super::encoded_input::EncodedInput;
use super::pixel_writer::{largest_after, PixelWriter};
use super::{DecodedPixels, PixelDecoder};
use crate::SpriteError;

/// The top two bits of a byte, which say whether it starts a run.
const RUN_MASK: u8 = 0b1100_0000;
/// The top two bits of a byte that starts a run.
const RUN_FLAG: u8 = 0b0100_0000;
/// The run length, in the low six bits of a run byte.
const LENGTH_MASK: u8 = 0b0011_1111;

pub(crate) struct Rle8Decoder;

impl PixelDecoder for Rle8Decoder {
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        let mut output = PixelWriter::new(size, buffer)?;
        let mut input = EncodedInput::new(data);
        let mut largest = u8::MIN;
        while !output.is_full() {
            let is_last_byte = input.is_at_last();
            let byte = input.next_byte();
            if byte & RUN_MASK == RUN_FLAG {
                let count = byte & LENGTH_MASK;
                // An empty run as the last byte would repeat for ever; this
                // is where Ikemen-GO never finishes.
                if count == 0 && is_last_byte {
                    break;
                }
                let index = input.next_byte();
                let written = output.push_run(index, count as usize);
                largest = largest_after(largest, index, written);
            } else {
                let written = output.push(byte);
                largest = largest_after(largest, byte, written);
            }
        }
        Ok(DecodedPixels::Indices(output.finish(largest)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(data: &[u8], pixel_count: u32) -> Result<Vec<u8>, SpriteError> {
        match crate::encoding::checks::checked_known(|buffer| {
            Rle8Decoder.decode(data, Size::new(pixel_count, 1), buffer)
        })? {
            DecodedPixels::Indices(decoded) => Ok(decoded.indices),
            DecodedPixels::Rgba { .. } => panic!("indexed"),
        }
    }

    #[test]
    fn runs_and_literals() {
        assert_eq!(decode(&[0x43, 9, 1, 0xC0], 5).unwrap(), [9, 9, 9, 1, 0xC0]);
    }

    #[test]
    fn stops_when_the_image_is_full() {
        // A run of 63 into a 4-pixel image; the cut-off run byte after it
        // is never read.
        assert_eq!(decode(&[0x7F, 2, 0x41], 4).unwrap(), [2, 2, 2, 2]);
    }

    #[test]
    fn a_stream_that_stops_early_repeats_its_last_byte() {
        assert_eq!(decode(&[5], 3).unwrap(), [5, 5, 5]);
        assert_eq!(decode(&[0x42], 3).unwrap(), [0x42, 0x42, 0x42]);
        assert_eq!(decode(&[1, 2], 4).unwrap(), [1, 2, 2, 2]);
    }

    #[test]
    fn an_empty_stream_is_transparent() {
        assert_eq!(decode(&[], 2).unwrap(), [0, 0]);
    }

    #[test]
    fn an_empty_run_as_the_last_byte_stops_decoding() {
        assert_eq!(decode(&[7, 0x40], 3).unwrap(), [7, 0, 0]);
    }

    #[test]
    fn an_empty_run_before_the_last_byte_only_skips_itself() {
        assert_eq!(decode(&[0x40, 9], 2).unwrap(), [9, 9]);
    }

    use crate::encoding::reference_writer::{MadeUpNumbers, ReferenceWriter, PIXEL_COUNTS};

    /// RLE8's rules over the plain writer, a pixel at a time.
    fn reference_decode(data: &[u8], pixel_count: u32) -> Result<Vec<u8>, SpriteError> {
        let mut output = ReferenceWriter::new(Size::new(pixel_count, 1))?;
        let mut input = EncodedInput::new(data);
        while !output.is_full() {
            let is_last_byte = input.is_at_last();
            let byte = input.next_byte();
            if byte & RUN_MASK != RUN_FLAG {
                output.push(byte);
                continue;
            }
            let count = byte & LENGTH_MASK;
            if count == 0 && is_last_byte {
                break;
            }
            let index = input.next_byte();
            output.push_run(index, count as usize);
        }
        Ok(output.finish())
    }

    fn assert_matches_reference(data: &[u8], pixel_count: u32) {
        assert_eq!(
            decode(data, pixel_count),
            reference_decode(data, pixel_count),
            "{pixel_count} pixels from {data:?}"
        );
    }

    #[test]
    fn a_run_of_every_length_at_every_place_matches_the_reference() {
        // Runs from empty to the longest, after 0 to 9 single pixels, in images that end before,
        // at and after the run; then a pixel, which a run past the end never reaches.
        for pixel_count in PIXEL_COUNTS {
            for before in 0..10u8 {
                for length in 0..=LENGTH_MASK {
                    let mut data: Vec<u8> = (1..=before).collect();
                    data.extend_from_slice(&[RUN_FLAG | length, 0x80 | length, 3]);
                    assert_matches_reference(&data, pixel_count);
                    // The same stream cut right after the run, so its colour repeats.
                    data.pop();
                    assert_matches_reference(&data, pixel_count);
                }
            }
        }
    }

    #[test]
    fn made_up_streams_match_the_reference() {
        const STREAMS_PER_SIZE: usize = 300;
        const LONGEST_STREAM: usize = 200;
        let mut numbers = MadeUpNumbers::new(0x5EED_0008);
        for pixel_count in PIXEL_COUNTS {
            for _ in 0..STREAMS_PER_SIZE {
                let mut data = Vec::new();
                for _ in 0..numbers.below(LONGEST_STREAM) {
                    // Runs of any length, and bytes of any value, which are pixels or runs.
                    if numbers.chance(30) {
                        data.push(RUN_FLAG | (numbers.byte() & LENGTH_MASK));
                    }
                    data.push(numbers.byte());
                }
                assert_matches_reference(&numbers.maybe_cut(data, 20), pixel_count);
            }
        }
    }
}
