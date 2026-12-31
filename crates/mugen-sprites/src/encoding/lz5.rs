//! LZ5: a control byte gives, bit by bit from the lowest, the kind of each
//! of the next eight packets.
//!
//! - Run packet (bit 0): `rrrccccc` repeats colour `c` `r` times. When `r`
//!   is 0, the next byte plus 8 is the count.
//! - Copy packet (bit 1): `ooLLLLLL` copies earlier output.
//!   - `L` is 0 (long copy): the distance is `oo` above the next byte, plus
//!     one; the byte after that plus 3 is the length.
//!   - Otherwise (short copy): the length is `L` plus one. The two `o` bits
//!     are saved; every fourth short copy takes its distance from the four
//!     saved pairs (first pair highest), the others from the next byte. The
//!     distance is that value plus one.

use mugen_geometry::Size;

use super::encoded_input::EncodedInput;
use super::pixel_writer::{largest_after, PixelWriter};
use super::{DecodedPixels, PixelDecoder};
use crate::SpriteError;

/// One control byte describes this many packets, one bit each.
const PACKETS_PER_CONTROL: u32 = 8;

/// The count of a run packet, in its top three bits.
const RUN_COUNT_MASK: u8 = 0b1110_0000;
const RUN_COUNT_SHIFT: u32 = 5;
/// The colour of a run packet, in its low five bits.
const RUN_COLOR_MASK: u8 = 0b0001_1111;
/// A long run's count byte holds the count minus 8: shorter runs fit in
/// the packet itself.
const LONG_RUN_BIAS: usize = 8;

/// The length of a short copy, in the low six bits of a copy packet. 0
/// marks a long copy.
const COPY_LENGTH_MASK: u8 = 0b0011_1111;
/// The two high distance bits of a copy packet.
const DISTANCE_HIGH_BITS: u8 = 0b1100_0000;
/// How far a long copy moves its two high distance bits up, to sit above
/// the 8 bits of the next byte.
const DISTANCE_HIGH_SHIFT: u32 = 2;
/// A long copy's length byte holds the length minus 3.
const LONG_COPY_BIAS: usize = 3;
/// A short copy's length bits hold the length minus 1.
const SHORT_COPY_BIAS: usize = 1;
/// Every stored distance is one less than the real one.
const DISTANCE_BIAS: usize = 1;
/// Every fourth short copy takes its distance from the saved bit pairs.
const SHORT_COPIES_PER_SHARED_DISTANCE: u32 = 4;
/// Each short copy saves two distance bits.
const BITS_PER_SAVED_PAIR: u32 = 2;

pub(crate) struct Lz5Decoder;

impl PixelDecoder for Lz5Decoder {
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        let mut output = PixelWriter::new(size, buffer)?;
        let mut input = EncodedInput::new(data);
        let mut shared_distance = SharedDistance::default();
        let mut largest = u8::MIN;
        'packets: while !output.is_full() {
            let control = input.next_byte();
            for packet in 0..PACKETS_PER_CONTROL {
                if output.is_full() {
                    break 'packets;
                }
                let byte = input.next_byte();
                if control & (1 << packet) == 0 {
                    largest = read_run(byte, &mut input, &mut output, largest);
                } else {
                    read_copy(byte, &mut input, &mut shared_distance, &mut output)?;
                }
            }
        }
        Ok(DecodedPixels::Indices(output.finish(largest)))
    }
}

/// Writes a run; `largest` with what it wrote.
fn read_run(byte: u8, input: &mut EncodedInput, output: &mut PixelWriter, largest: u8) -> u8 {
    let (index, count) = if byte & RUN_COUNT_MASK == 0 {
        (byte, input.next_byte() as usize + LONG_RUN_BIAS)
    } else {
        (byte & RUN_COLOR_MASK, (byte >> RUN_COUNT_SHIFT) as usize)
    };
    let written = output.push_run(index, count);
    largest_after(largest, index, written)
}

fn read_copy(
    byte: u8,
    input: &mut EncodedInput,
    shared_distance: &mut SharedDistance,
    output: &mut PixelWriter,
) -> Result<(), SpriteError> {
    let (distance, length) = if byte & COPY_LENGTH_MASK == 0 {
        let high = ((byte & DISTANCE_HIGH_BITS) as usize) << DISTANCE_HIGH_SHIFT;
        let distance = (high | input.next_byte() as usize) + DISTANCE_BIAS;
        let length = input.next_byte() as usize + LONG_COPY_BIAS;
        (distance, length)
    } else {
        let length = (byte & COPY_LENGTH_MASK) as usize + SHORT_COPY_BIAS;
        let distance = match shared_distance.save(byte) {
            Some(distance) => distance,
            None => input.next_byte() as usize + DISTANCE_BIAS,
        };
        (distance, length)
    };
    output.copy_earlier(distance, length)
}

/// The high distance bits that short copies save, two at a time.
#[derive(Default)]
struct SharedDistance {
    bits: u8,
    saved_pairs: u32,
}

impl SharedDistance {
    /// Saves a short copy's two high bits. On the fourth pair, returns the
    /// distance they make and starts over.
    fn save(&mut self, byte: u8) -> Option<usize> {
        self.bits |= (byte & DISTANCE_HIGH_BITS) >> (self.saved_pairs * BITS_PER_SAVED_PAIR);
        self.saved_pairs += 1;
        if self.saved_pairs < SHORT_COPIES_PER_SHARED_DISTANCE {
            return None;
        }
        let distance = self.bits as usize + DISTANCE_BIAS;
        *self = Self::default();
        Some(distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(data: &[u8], pixel_count: u32) -> Result<Vec<u8>, SpriteError> {
        match crate::encoding::checks::checked_known(|buffer| {
            Lz5Decoder.decode(data, Size::new(pixel_count, 1), buffer)
        })? {
            DecodedPixels::Indices(decoded) => Ok(decoded.indices),
            DecodedPixels::Rgba { .. } => panic!("indexed"),
        }
    }

    #[test]
    fn runs_and_copies() {
        // Control 0b010: run, copy, run.
        // Run: 2 × colour 5. Short copy of 2 at distance 2. Long run: 9 × colour 1.
        let data = [0b010, 0b010_00101, 0b00_000001, 1, 0b000_00001, 1];
        let output = decode(&data, 13).unwrap();
        assert_eq!(output, [5, 5, 5, 5, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn fourth_short_copy_uses_saved_bits() {
        // Four one-pixel runs (colours 2 to 5), then four short copies of
        // length 2. The first three read their distance byte; the fourth
        // takes it from the saved bits 00, 00, 00, 11 = 3, so distance 4.
        let data = [
            0b1111_0000,
            0b001_00010,
            0b001_00011,
            0b001_00100,
            0b001_00101,
            0b00_000001,
            3,
            0b00_000001,
            3,
            0b00_000001,
            0,
            0b11_000001,
        ];
        let output = decode(&data, 12).unwrap();
        assert_eq!(output, [2, 3, 4, 5, 2, 3, 4, 5, 5, 5, 4, 5]);
    }

    #[test]
    fn long_run() {
        // A long run of 255 + 8 pixels of colour 3.
        assert_eq!(decode(&[0b0, 3, 255], 263).unwrap(), [3; 263]);
    }

    #[test]
    fn long_copy_with_high_distance_bits() {
        // 300 pixels of 1 (long runs of 255 + 8 and 29 + 8), one pixel of
        // 2, then a long copy: distance (01 above 0) + 1 = 257, length
        // 255 + 3 = 258. Each copied pixel repeats the one 257 back: 256
        // ones, the 2, then the copy's own first pixel.
        let data = [0b1000, 1, 255, 1, 29, 0b001_00010, 0b01_000000, 0, 255];
        let output = decode(&data, 301 + 258).unwrap();
        assert!(output[..300].iter().all(|&index| index == 1));
        assert_eq!(output[300], 2);
        assert!(output[301..557].iter().all(|&index| index == 1));
        assert_eq!(output[557..], [2, 1]);
    }

    #[test]
    fn overlapping_copy_repeats_what_it_writes() {
        // One pixel of 7, then a short copy of 4 at distance 1.
        assert_eq!(decode(&[0b10, 0b001_00111, 0b00_000011, 0], 5).unwrap(), [7; 5]);
    }

    #[test]
    fn copy_before_the_start_is_corrupt() {
        assert_eq!(
            decode(&[0b1, 0b00_000001, 0], 2).unwrap_err(),
            SpriteError::Corrupt("copy from before the start of the image")
        );
    }

    #[test]
    fn a_stream_that_stops_early_repeats_its_last_byte() {
        // Between packets: the run packet is read again.
        assert_eq!(decode(&[0b0, 0b001_00100], 3).unwrap(), [4, 4, 4]);
        // Inside a long run: the colour byte is also its count.
        assert_eq!(decode(&[0b0, 0b000_00100], 3).unwrap(), [4, 4, 4]);
    }

    #[test]
    fn an_empty_stream_is_transparent() {
        assert_eq!(decode(&[], 2).unwrap(), [0, 0]);
    }

    use crate::encoding::reference_writer::{MadeUpNumbers, ReferenceWriter, PIXEL_COUNTS};

    /// LZ5's rules over the plain writer, a pixel at a time.
    fn reference_decode(data: &[u8], pixel_count: u32) -> Result<Vec<u8>, SpriteError> {
        let mut output = ReferenceWriter::new(Size::new(pixel_count, 1))?;
        let mut input = EncodedInput::new(data);
        let mut saved_bits = 0u8;
        let mut saved_pairs = 0;
        while !output.is_full() {
            let control = input.next_byte();
            for packet in 0..PACKETS_PER_CONTROL {
                if output.is_full() {
                    break;
                }
                let byte = input.next_byte();
                let is_copy = control & (1 << packet) != 0;
                if !is_copy && byte & RUN_COUNT_MASK == 0 {
                    let count = input.next_byte() as usize + LONG_RUN_BIAS;
                    output.push_run(byte, count);
                } else if !is_copy {
                    output.push_run(byte & RUN_COLOR_MASK, (byte >> RUN_COUNT_SHIFT) as usize);
                } else if byte & COPY_LENGTH_MASK == 0 {
                    let high = ((byte & DISTANCE_HIGH_BITS) as usize) << DISTANCE_HIGH_SHIFT;
                    let distance = (high | input.next_byte() as usize) + DISTANCE_BIAS;
                    let length = input.next_byte() as usize + LONG_COPY_BIAS;
                    output.copy_earlier(distance, length)?;
                } else {
                    let length = (byte & COPY_LENGTH_MASK) as usize + SHORT_COPY_BIAS;
                    saved_bits |= (byte & DISTANCE_HIGH_BITS) >> (saved_pairs * BITS_PER_SAVED_PAIR);
                    saved_pairs += 1;
                    let distance = if saved_pairs == SHORT_COPIES_PER_SHARED_DISTANCE {
                        let distance = saved_bits as usize + DISTANCE_BIAS;
                        saved_bits = 0;
                        saved_pairs = 0;
                        distance
                    } else {
                        input.next_byte() as usize + DISTANCE_BIAS
                    };
                    output.copy_earlier(distance, length)?;
                }
            }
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

    /// The most a short run counts, in its three bits.
    const LONGEST_SHORT_RUN: usize = (RUN_COUNT_MASK >> RUN_COUNT_SHIFT) as usize;
    /// The least a short copy's six length bits count: none of them set marks a long copy.
    const SHORTEST_SHORT_COPY: usize = 1 + SHORT_COPY_BIAS;
    /// The most a short copy's six length bits count, and the most a distance byte says.
    const LONGEST_SHORT_COPY: usize = COPY_LENGTH_MASK as usize + SHORT_COPY_BIAS;
    /// The most a long copy's length byte counts; the least is its bias.
    const LONGEST_LONG_COPY: usize = u8::MAX as usize + LONG_COPY_BIAS;
    const LONGEST_LONG_RUN: usize = u8::MAX as usize + LONG_RUN_BIAS;
    const FARTHEST_DISTANCE_BYTE: usize = u8::MAX as usize + DISTANCE_BIAS;
    /// The farthest a long copy reaches: its two high bits above the distance byte's eight.
    const FARTHEST_LONG_COPY: usize = (1 << (u8::BITS + BITS_PER_SAVED_PAIR)) - 1 + DISTANCE_BIAS;
    /// One saved pair of distance bits, in the lowest bits.
    const PAIR_MASK: u8 = 0b11;

    /// An LZ5 stream written a packet at a time, each control byte placed before its eight.
    #[derive(Default)]
    struct StreamWriter {
        bytes: Vec<u8>,
        control: usize,
        packets: u32,
    }

    impl StreamWriter {
        fn packet(&mut self, is_copy: bool, bytes: &[u8]) {
            if self.packets.is_multiple_of(PACKETS_PER_CONTROL) {
                self.control = self.bytes.len();
                self.bytes.push(0);
            }
            if is_copy {
                self.bytes[self.control] |= 1 << (self.packets % PACKETS_PER_CONTROL);
            }
            self.packets += 1;
            self.bytes.extend_from_slice(bytes);
        }

        /// `count` pixels of `color`, which is below 32.
        fn run(&mut self, color: u8, count: usize) {
            assert!((1..=LONGEST_LONG_RUN).contains(&count), "no run is {count} long");
            if count <= LONGEST_SHORT_RUN {
                self.packet(false, &[(count << RUN_COUNT_SHIFT) as u8 | color]);
            } else {
                self.packet(false, &[color, (count - LONG_RUN_BIAS) as u8]);
            }
        }

        /// A short copy that reads its distance byte: not the fourth since the last shared one.
        fn short_copy(&mut self, distance: usize, length: usize, high_pair: u8) {
            assert_short_copy_length(length);
            let byte = high_pair << (u8::BITS - BITS_PER_SAVED_PAIR) | (length - SHORT_COPY_BIAS) as u8;
            self.packet(true, &[byte, (distance - DISTANCE_BIAS) as u8]);
        }

        /// The fourth short copy, whose distance the saved pairs make.
        fn shared_distance_copy(&mut self, length: usize, high_pair: u8) {
            assert_short_copy_length(length);
            let byte = high_pair << (u8::BITS - BITS_PER_SAVED_PAIR) | (length - SHORT_COPY_BIAS) as u8;
            self.packet(true, &[byte]);
        }

        fn long_copy(&mut self, distance: usize, length: usize) {
            assert!(
                (LONG_COPY_BIAS..=LONGEST_LONG_COPY).contains(&length),
                "no long copy is {length} long"
            );
            let stored = distance - DISTANCE_BIAS;
            let high = ((stored >> u8::BITS) << (u8::BITS - BITS_PER_SAVED_PAIR)) as u8;
            self.packet(true, &[high, stored as u8, (length - LONG_COPY_BIAS) as u8]);
        }
    }

    fn assert_short_copy_length(length: usize) {
        assert!(
            (SHORTEST_SHORT_COPY..=LONGEST_SHORT_COPY).contains(&length),
            "no short copy is {length} long"
        );
    }

    #[test]
    fn a_copy_of_every_length_at_every_distance_matches_the_reference() {
        // After 1 to 10 pixels of different colours, a copy of every length from the shortest
        // short one (2) to 20, at every distance up to one past what is written (corrupt), short
        // and, from the shortest long one (3), long; then a run, in images that end before, at
        // and after the copy.
        const FARTHEST: usize = 10;
        const LONGEST: usize = 20;
        for pixel_count in PIXEL_COUNTS {
            for before in 1..=FARTHEST {
                for distance in 1..=before + 1 {
                    for length in SHORTEST_SHORT_COPY..=LONGEST {
                        let mut forms = vec![false];
                        if length >= LONG_COPY_BIAS {
                            forms.push(true);
                        }
                        for long in forms {
                            let mut stream = StreamWriter::default();
                            for color in 1..=before {
                                stream.run(color as u8, 1);
                            }
                            if long {
                                stream.long_copy(distance, length);
                            } else {
                                stream.short_copy(distance, length, 0);
                            }
                            stream.run(RUN_COLOR_MASK, 3);
                            assert_matches_reference(&stream.bytes, pixel_count);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_run_of_every_length_at_every_place_matches_the_reference() {
        const LONGEST: usize = 40;
        for pixel_count in PIXEL_COUNTS {
            for before in 0..10 {
                for count in (1..=LONGEST).chain([u8::MAX as usize + LONG_RUN_BIAS]) {
                    let mut stream = StreamWriter::default();
                    if before > 0 {
                        stream.run(1, before);
                    }
                    stream.run(2, count);
                    stream.run(3, 1);
                    assert_matches_reference(&stream.bytes, pixel_count);
                }
            }
        }
    }

    #[test]
    fn made_up_streams_match_the_reference() {
        const STREAMS_PER_SIZE: usize = 300;
        const MOST_PACKETS: usize = 120;
        let mut numbers = MadeUpNumbers::new(0x5EED_0005);
        for pixel_count in PIXEL_COUNTS {
            for _ in 0..STREAMS_PER_SIZE {
                let mut stream = StreamWriter::default();
                // How far a copy can reach, as far as the stream says: corrupt when it is past it.
                let mut written = 0usize;
                let mut short_copies = 0;
                let mut shared = 0u8;
                for _ in 0..numbers.below(MOST_PACKETS) {
                    let reach = |numbers: &mut MadeUpNumbers, farthest: usize| {
                        if numbers.chance(3) || written == 0 {
                            numbers.below(farthest) + 1
                        } else {
                            numbers.below(written.min(farthest)) + 1
                        }
                    };
                    // Mostly short lengths, as in real files, from the shortest each form has.
                    const USUAL_LENGTHS: usize = 12;
                    let mostly_short = |numbers: &mut MadeUpNumbers, shortest: usize, longest: usize| {
                        let longest = if numbers.chance(70) {
                            longest.min(shortest + USUAL_LENGTHS - 1)
                        } else {
                            longest
                        };
                        shortest + numbers.below(longest - shortest + 1)
                    };
                    match numbers.below(4) {
                        0 => {
                            let count = numbers.below(LONGEST_SHORT_RUN) + 1;
                            stream.run(numbers.byte() & RUN_COLOR_MASK, count);
                            written += count;
                        }
                        1 => {
                            let count = numbers.below(FARTHEST_DISTANCE_BYTE) + LONG_RUN_BIAS;
                            stream.run(numbers.byte() & RUN_COLOR_MASK, count);
                            written += count;
                        }
                        2 => {
                            if short_copies == 0 {
                                shared = (reach(&mut numbers, FARTHEST_DISTANCE_BYTE) - DISTANCE_BIAS) as u8;
                            }
                            let shift = (SHORT_COPIES_PER_SHARED_DISTANCE - 1 - short_copies) * BITS_PER_SAVED_PAIR;
                            let pair = (shared >> shift) & PAIR_MASK;
                            short_copies += 1;
                            let length = mostly_short(&mut numbers, SHORTEST_SHORT_COPY, LONGEST_SHORT_COPY);
                            if short_copies == SHORT_COPIES_PER_SHARED_DISTANCE {
                                stream.shared_distance_copy(length, pair);
                                short_copies = 0;
                            } else {
                                let distance = reach(&mut numbers, FARTHEST_DISTANCE_BYTE);
                                stream.short_copy(distance, length, pair);
                            }
                            written += length;
                        }
                        _ => {
                            let distance = reach(&mut numbers, FARTHEST_LONG_COPY);
                            let length = mostly_short(&mut numbers, LONG_COPY_BIAS, LONGEST_LONG_COPY);
                            stream.long_copy(distance, length);
                            written += length;
                        }
                    }
                }
                assert_matches_reference(&numbers.maybe_cut(stream.bytes, 20), pixel_count);
            }
        }
    }
}
