//! Raw sprite data: one palette index per byte, row after row.

use mugen_geometry::Size;

use super::pixel_writer::{largest_after, PixelWriter};
use super::{DecodedPixels, PixelDecoder};
use crate::SpriteError;

pub(crate) struct RawDecoder;

impl PixelDecoder for RawDecoder {
    fn decode(&self, data: &[u8], size: Size, buffer: Vec<u8>) -> Result<DecodedPixels, SpriteError> {
        let mut output = PixelWriter::new(size, buffer)?;
        let mut largest = u8::MIN;
        for &index in data {
            if output.is_full() {
                break;
            }
            let written = output.push(index);
            largest = largest_after(largest, index, written);
        }
        Ok(DecodedPixels::Indices(output.finish(largest)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_short_data_and_drops_extra_bytes() {
        let decode = |data: &[u8]| match crate::encoding::checks::checked_known(|buffer| {
            RawDecoder.decode(data, Size::new(2, 2), buffer)
        }) {
            Ok(DecodedPixels::Indices(decoded)) => decoded.indices,
            _ => panic!("indexed"),
        };
        assert_eq!(decode(&[1, 2, 3]), [1, 2, 3, 0]);
        assert_eq!(decode(&[1, 2, 3, 4, 5]), [1, 2, 3, 4]);
    }
}
