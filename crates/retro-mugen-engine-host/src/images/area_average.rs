//! [`shrink_by_area`]: a picture made smaller once, each pixel of the smaller one the average of
//! the area of the larger one it covers (a box filter), weighed by how much of each pixel it
//! covers.
//!
//! The average is taken of premultiplied colours, each weighed by its alpha, so a transparent
//! pixel, whatever colour it keeps, adds nothing to the colour of an edge it is averaged into:
//! a straight average would darken a picture's edges with the black of its transparent corners.
//! The engine samples the smaller picture linearly when it is drawn at its own size, so it shows
//! as sharp as the room allows, where drawing the large one shrunk would skip most of its pixels.

use mugen_geometry::Size;

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
/// Where a pixel's alpha is among its bytes.
const ALPHA_BYTE: usize = 3;
/// A channel at its fullest, as a number to multiply and divide by.
const FULL_CHANNEL: f32 = u8::MAX as f32;

/// `rgba`, straight pixels `from` big, made `to` big, no larger than it on either side:
/// premultiplied pixels, each the average of the area it covers.
pub(crate) fn shrink_by_area(rgba: &[u8], from: Size, to: Size) -> Vec<u8> {
    let premultiplied: Vec<f32> = rgba
        .chunks_exact(RGBA_BYTES)
        .flat_map(|pixel| {
            let alpha = f32::from(pixel[ALPHA_BYTE]) / FULL_CHANNEL;
            [
                f32::from(pixel[0]) * alpha,
                f32::from(pixel[1]) * alpha,
                f32::from(pixel[2]) * alpha,
                f32::from(pixel[ALPHA_BYTE]),
            ]
        })
        .collect();
    // Across, then down: a box filter is the same done one side at a time.
    let across = shrink_rows(&premultiplied, from, to.width);
    let down = shrink_columns(&across, Size::new(to.width, from.height), to.height);
    down.into_iter()
        .map(|channel| channel.round().clamp(0.0, FULL_CHANNEL) as u8)
        .collect()
}

/// Each row of `pixels`, `size` big, made `width` wide.
fn shrink_rows(pixels: &[f32], size: Size, width: u32) -> Vec<f32> {
    let row_length = size.width as usize * RGBA_BYTES;
    let mut shrunk = vec![0.0; width as usize * size.height as usize * RGBA_BYTES];
    for (row, shrunk_row) in pixels
        .chunks_exact(row_length)
        .zip(shrunk.chunks_exact_mut(width as usize * RGBA_BYTES))
    {
        for (column, shrunk_pixel) in shrunk_row.chunks_exact_mut(RGBA_BYTES).enumerate() {
            for (source, weight) in footprint(column as u32, size.width, width) {
                let pixel = &row[source * RGBA_BYTES..][..RGBA_BYTES];
                for (channel, value) in shrunk_pixel.iter_mut().zip(pixel) {
                    *channel += value * weight;
                }
            }
        }
    }
    shrunk
}

/// Each column of `pixels`, `size` big, made `height` tall.
fn shrink_columns(pixels: &[f32], size: Size, height: u32) -> Vec<f32> {
    let row_length = size.width as usize * RGBA_BYTES;
    let mut shrunk = vec![0.0; row_length * height as usize];
    for (row, shrunk_row) in shrunk.chunks_exact_mut(row_length).enumerate() {
        for (source, weight) in footprint(row as u32, size.height, height) {
            let source_row = &pixels[source * row_length..][..row_length];
            for (channel, value) in shrunk_row.iter_mut().zip(source_row) {
                *channel += value * weight;
            }
        }
    }
    shrunk
}

/// The pixels of a side `from` long that pixel `index` of the same side made `to` long covers,
/// each with the share of it its own area is: they add up to one.
fn footprint(index: u32, from: u32, to: u32) -> impl Iterator<Item = (usize, f32)> {
    let ratio = from as f32 / to.max(1) as f32;
    let start = index as f32 * ratio;
    let end = ((index + 1) as f32 * ratio).min(from as f32);
    let first = start.floor() as u32;
    let last = (end.ceil() as u32).min(from).max(first + 1);
    (first..last).map(move |source| {
        let covered = end.min((source + 1) as f32) - start.max(source as f32);
        (source as usize, covered.max(0.0) / ratio)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_pixels_become_their_average_weighed_by_alpha() {
        // An opaque red pixel and three transparent white ones: a quarter of the area is red.
        let rgba = [255, 0, 0, 255, 255, 255, 255, 0, 255, 255, 255, 0, 255, 255, 255, 0];
        let shrunk = shrink_by_area(&rgba, Size::new(2, 2), Size::new(1, 1));
        // Premultiplied: a quarter of red, and none of the white, which is transparent.
        assert_eq!(shrunk, [64, 0, 0, 64]);
    }

    #[test]
    fn a_side_shrunk_by_a_share_weighs_the_pixels_it_partly_covers() {
        // Three pixels into two: each covers one and a half.
        let close = |shares: Vec<(usize, f32)>, expected: [(usize, f32); 2]| {
            shares.len() == expected.len()
                && shares
                    .iter()
                    .zip(expected)
                    .all(|(&(source, share), (expected_source, expected_share))| {
                        source == expected_source && (share - expected_share).abs() < f32::EPSILON * 4.0
                    })
        };
        assert!(close(footprint(0, 3, 2).collect(), [(0, 2.0 / 3.0), (1, 1.0 / 3.0)]));
        assert!(close(footprint(1, 3, 2).collect(), [(1, 1.0 / 3.0), (2, 2.0 / 3.0)]));
    }

    #[test]
    fn an_opaque_picture_keeps_its_colour() {
        let rgba: Vec<u8> = [10, 120, 230, 255].repeat(9 * 6);
        let shrunk = shrink_by_area(&rgba, Size::new(9, 6), Size::new(4, 5));
        assert_eq!(shrunk, [10, 120, 230, 255].repeat(4 * 5));
    }
}
