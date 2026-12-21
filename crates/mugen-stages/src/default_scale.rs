//! Defaults written for a stage of the default `localcoord`, in a stage of another size.

use mugen_geometry::Size;

/// `localcoord` when it isn't given, which the defaults of `[PlayerInfo]` and `[Bound]` are
/// written for.
pub(crate) const DEFAULT_LOCAL_SIZE: Size = Size::new(320, 240);

/// `default`, written for a stage as wide as [`DEFAULT_LOCAL_SIZE`], in a stage `local_width`
/// wide. Follows Ikemen-GO: scaled by the ratio of the widths, in single precision, and cut
/// toward zero to a whole number.
pub(crate) fn scaled_default(default: i32, local_width: u32) -> i32 {
    let ratio = local_width as f32 / DEFAULT_LOCAL_SIZE.width as f32;
    (default as f32 * ratio) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_grows_with_the_stage_and_is_cut_to_a_whole_number() {
        assert_eq!(scaled_default(15, 320), 15);
        assert_eq!(scaled_default(15, 1280), 60);
        assert_eq!(scaled_default(-1000, 427), -1334, "-1334.375, cut toward zero");
        assert_eq!(scaled_default(25, 427), 33, "33.36, cut toward zero");
    }
}
