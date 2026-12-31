//! RLE5: packets of a run length, a data length with a "colour follows"
//! flag, an optional colour, then data bytes of 3 run bits and 5 colour
//! bits. Runs count one more than their stored value.

use mugen_geometry::Size;

use super::encoded_input::EncodedInput;
use super::pixel_writer::{largest_after, PixelWriter};
use super::{DecodedPixels, PixelDecoder};
use crate::{Palette, SpriteError};

/// Set in the data length byte when a colour byte follows it. Without it,
/// the packet's first run is transparent.
const COLOR_FOLLOWS: u8 = 0b1000_0000;
/// The number of data bytes, in the low seven bits of the data length.
const DATA_LENGTH_MASK: u8 = 0b0111_1111;
/// The colour, in the low five bits of a data byte.
const COLOR_MASK: u8 = 0b0001_1111;
/// The run length, in the top three bits of a data byte.
const RUN_SHIFT: u32 = 5;
/// Every stored run length is one less than the pixels it writes.
const RUN_BIAS: usize = 1;

pub(crate) struct Rle5Decoder;

impl PixelDecoder for Rle5Decoder {
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        let mut output = PixelWriter::new(size, buffer)?;
        let mut input = EncodedInput::new(data);
        let mut largest = u8::MIN;
        while !output.is_full() {
            let run_length = input.next_byte();
            let data_length = input.next_byte();
            let color = if data_length & COLOR_FOLLOWS != 0 {
                input.next_byte()
            } else {
                Palette::TRANSPARENT_INDEX
            };
            let written = output.push_run(color, run_length as usize + RUN_BIAS);
            largest = largest_after(largest, color, written);
            for _ in 0..(data_length & DATA_LENGTH_MASK) {
                let byte = input.next_byte();
                let color = byte & COLOR_MASK;
                let written = output.push_run(color, (byte >> RUN_SHIFT) as usize + RUN_BIAS);
                largest = largest_after(largest, color, written);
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
            Rle5Decoder.decode(data, Size::new(pixel_count, 1), buffer)
        })? {
            DecodedPixels::Indices(decoded) => Ok(decoded.indices),
            DecodedPixels::Rgba { .. } => panic!("indexed"),
        }
    }

    #[test]
    fn runs_with_colour_and_data() {
        // Run of 2 of colour 7, then one data byte: 2 pixels of colour 3.
        assert_eq!(decode(&[1, 0x81, 7, 0b001_00011], 4).unwrap(), [7, 7, 3, 3]);
    }

    #[test]
    fn long_runs() {
        // A first run of 256 (255 + 1) without a colour byte, so
        // transparent; then a data byte with the longest data run, 8 of
        // colour 31.
        let output = decode(&[255, 0x01, 0b111_11111], 264).unwrap();
        assert!(output[..256].iter().all(|&index| index == 0));
        assert_eq!(output[256..], [31; 8]);
    }

    #[test]
    fn a_stream_that_stops_early_repeats_its_last_byte() {
        // The data byte is read again for the second data run.
        assert_eq!(decode(&[0, 0x82, 4, 0b000_00001], 3).unwrap(), [4, 1, 1]);
    }

    #[test]
    fn an_empty_stream_is_transparent() {
        assert_eq!(decode(&[], 2).unwrap(), [0, 0]);
    }

    use crate::encoding::reference_writer::{MadeUpNumbers, ReferenceWriter, PIXEL_COUNTS};

    /// RLE5's rules over the plain writer, a pixel at a time.
    fn reference_decode(data: &[u8], pixel_count: u32) -> Result<Vec<u8>, SpriteError> {
        let mut output = ReferenceWriter::new(Size::new(pixel_count, 1))?;
        let mut input = EncodedInput::new(data);
        while !output.is_full() {
            let run_length = input.next_byte() as usize + RUN_BIAS;
            let data_length = input.next_byte();
            let mut color = Palette::TRANSPARENT_INDEX;
            if data_length & COLOR_FOLLOWS != 0 {
                color = input.next_byte();
            }
            output.push_run(color, run_length);
            for _ in 0..data_length & DATA_LENGTH_MASK {
                let byte = input.next_byte();
                output.push_run(byte & COLOR_MASK, (byte >> RUN_SHIFT) as usize + RUN_BIAS);
            }
        }
        Ok(output.finish())
    }

    #[test]
    fn made_up_streams_match_the_reference() {
        // No sprite file at hand uses RLE5, so streams of any bytes stand in for real ones.
        const STREAMS_PER_SIZE: usize = 300;
        const LONGEST_STREAM: usize = 100;
        let mut numbers = MadeUpNumbers::new(0x5EED_0005);
        for pixel_count in PIXEL_COUNTS {
            for _ in 0..STREAMS_PER_SIZE {
                let data: Vec<u8> = (0..numbers.below(LONGEST_STREAM)).map(|_| numbers.byte()).collect();
                assert_eq!(
                    decode(&data, pixel_count),
                    reference_decode(&data, pixel_count),
                    "{pixel_count} pixels from {data:?}"
                );
            }
        }
    }
}
