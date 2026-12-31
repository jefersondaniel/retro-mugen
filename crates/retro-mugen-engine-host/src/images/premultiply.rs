//! [`premultiply`]: a true-colour picture's colours multiplied by their alpha.

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
/// What dividing a colour times its alpha by 255, as [`premultiply`] rounds it, is multiplying by
/// and then shifting right by [`PREMULTIPLY_SHIFT`]: exact for every colour and alpha, and vector
/// instructions have no division.
const PREMULTIPLY_FACTOR: u32 = 33025;
const PREMULTIPLY_SHIFT: u32 = 23;

/// Multiplies every colour of `rgba` by its alpha. Follows Ikemen-GO, which converts straight
/// colours as Go's colour packages do: the colour spread over 16 bits, times the alpha over 255,
/// rounded down, then its low byte dropped. So an opaque pixel keeps its colours, a transparent
/// one has none left, and the rest are at most one level brighter than the colour times the
/// alpha over 255, rounded down.
pub(crate) fn premultiply(rgba: &mut [u8]) {
    #[cfg(arm_neon)]
    let rgba = neon::premultiply_blocks(rgba);
    premultiply_pixels(rgba);
}

/// [`premultiply`], a pixel at a time.
fn premultiply_pixels(rgba: &mut [u8]) {
    let (pixels, _) = rgba.as_chunks_mut::<RGBA_BYTES>();
    for pixel in pixels {
        let [red, green, blue, alpha] = *pixel;
        *pixel = [
            premultiplied_level(red, alpha),
            premultiplied_level(green, alpha),
            premultiplied_level(blue, alpha),
            alpha,
        ];
    }
}

/// `level` multiplied by `alpha` as [`premultiply`] multiplies them.
fn premultiplied_level(level: u8, alpha: u8) -> u8 {
    let product = u16::from(level) * u16::from(alpha);
    ((u32::from(product) * PREMULTIPLY_FACTOR) >> PREMULTIPLY_SHIFT) as u8
}

/// The loop as hand-written NEON, for 32-bit ARM. Stable Rust has no NEON intrinsics there, and
/// what the compiler makes of [`premultiply_pixels`] took a Cortex-A53 12.6 ms for a picture of
/// 1280 by 720; this takes 3.9.
#[cfg(arm_neon)]
mod neon {
    use std::arch::asm;

    use super::{PREMULTIPLY_FACTOR, RGBA_BYTES};

    /// Pixels in a block.
    const BLOCK_PIXELS: usize = 8;

    /// Multiplies the whole blocks of `rgba`, with the bytes [`super::premultiply_pixels`] gives,
    /// and gives back what is left after them.
    pub(super) fn premultiply_blocks(rgba: &mut [u8]) -> &mut [u8] {
        let (blocks, rest) = rgba.as_chunks_mut::<{ BLOCK_PIXELS * RGBA_BYTES }>();
        if blocks.is_empty() {
            return rest;
        }
        // A block is held as four planes, red, green, blue and alpha in d0 to d3. Each colour
        // times the alpha is 16 bits (q8, q9 and q10), and times the factor 32 (q11 and q12). The
        // shift by 23 is one by 16 and one by 7, each as the levels are narrowed.
        //
        // SAFETY: `at` goes over the blocks, `left` of them and at least one, reading and writing
        // each whole. The registers written are all named, and none is one a caller keeps.
        unsafe {
            asm!(
                "vdup.16 d30, {factor}",
                "2:",
                "vld4.8 {{d0, d1, d2, d3}}, [{at}]",
                "vmull.u8 q8, d0, d3",
                "vmull.u8 q9, d1, d3",
                "vmull.u8 q10, d2, d3",
                "vmull.u16 q11, d16, d30",
                "vmull.u16 q12, d17, d30",
                "vshrn.u32 d16, q11, #16",
                "vshrn.u32 d17, q12, #16",
                "vmull.u16 q11, d18, d30",
                "vmull.u16 q12, d19, d30",
                "vshrn.u32 d18, q11, #16",
                "vshrn.u32 d19, q12, #16",
                "vmull.u16 q11, d20, d30",
                "vmull.u16 q12, d21, d30",
                "vshrn.u32 d20, q11, #16",
                "vshrn.u32 d21, q12, #16",
                "vshrn.u16 d0, q8, #7",
                "vshrn.u16 d1, q9, #7",
                "vshrn.u16 d2, q10, #7",
                "subs {left}, {left}, #1",
                "vst4.8 {{d0, d1, d2, d3}}, [{at}]!",
                "bne 2b",
                at = inout(reg) blocks.as_mut_ptr() => _,
                left = inout(reg) blocks.len() => _,
                factor = in(reg) PREMULTIPLY_FACTOR,
                out("q0") _, out("q1") _, out("q8") _, out("q9") _, out("q10") _,
                out("q11") _, out("q12") _, out("d30") _,
                options(nostack),
            );
        }
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_multiplied_by_alpha_as_ikemen_go_converts_them() {
        #[rustfmt::skip]
        let mut rgba = vec![
            // Opaque: as it was.
            200, 100, 1, 255,
            // Transparent: no colour left.
            200, 100, 1, 0,
            // Half: 255 at 128 is 128, and 200 at 128 a hundred.
            255, 200, 0, 128,
            // Where rounding down and rounding to the nearest part: 4 at 191 is 2.996 levels,
            // which the 16-bit spread takes to 3; 10 at 127 is 4.98 levels, kept at 4.
            4, 10, 255, 191,
            10, 4, 128, 127,
        ];
        premultiply(&mut rgba);
        #[rustfmt::skip]
        let expected = [
            200, 100, 1, 255,
            0, 0, 0, 0,
            128, 100, 0, 128,
            3, 7, 191, 191,
            4, 1, 63, 127,
        ];
        assert_eq!(rgba, expected);
    }

    #[test]
    fn every_colour_is_multiplied_by_every_alpha_as_ikemen_go_multiplies_it() {
        // Go's: the colour spread over 16 bits, times the alpha over 255, its low byte dropped.
        let expected = |level: u8, alpha: u8| ((u32::from(level) * 0x101 * u32::from(alpha) / 255) >> 8) as u8;
        for alpha in 0..=u8::MAX {
            // Each level in each colour, in one more pixel than whole blocks have.
            let levels = || (0..=u8::MAX).chain([u8::MAX]);
            let mut rgba: Vec<u8> = levels()
                .flat_map(|level| [level, u8::MAX - level, level / 2, alpha])
                .collect();
            premultiply(&mut rgba);
            for (level, pixel) in levels().zip(rgba.chunks_exact(RGBA_BYTES)) {
                let colors = [level, u8::MAX - level, level / 2].map(|level| expected(level, alpha));
                assert_eq!(pixel, [colors[0], colors[1], colors[2], alpha], "{level} by {alpha}");
            }
        }
    }
}
