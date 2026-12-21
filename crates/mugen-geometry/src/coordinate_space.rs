//! How content authored for one resolution is placed on the output.

use glam::Vec2;

use crate::Size;

/// How content made for one size (its `localcoord`) is placed on the
/// output: scaled, then moved. Content is scaled by the same factor on both
/// axes, unless it is scaled further down than across, as a stage's
/// background is when its `yscale` differs from its `xscale`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CoordinateSpace {
    /// The content's own size.
    pub local: Size,
    /// Output pixels per content pixel, across: and down too, times
    /// `vertical_scale`.
    pub scale: f32,
    /// What `scale` is multiplied by down: [`CoordinateSpace::UNIFORM`] for
    /// content scaled alike on both axes.
    pub vertical_scale: f32,
    /// Where the content's top-left corner is, in output pixels.
    pub offset: Vec2,
}

impl CoordinateSpace {
    /// The `vertical_scale` of content scaled alike on both axes.
    pub const UNIFORM: f32 = 1.0;

    /// Content scaled to `output_width`, alike on both axes, at the top-left.
    pub fn fit_width(local: Size, output_width: u32) -> Self {
        Self {
            local,
            scale: output_width as f32 / local.width.max(1) as f32,
            vertical_scale: Self::UNIFORM,
            offset: Vec2::ZERO,
        }
    }

    /// `inner` content scaled to fit inside this space, centred. It is
    /// scaled down further than across as this space is.
    pub fn fit_inside(&self, inner: Size) -> Self {
        let local_scale = (self.local.width as f32 / inner.width.max(1) as f32)
            .min(self.local.height as f32 / inner.height.max(1) as f32);
        let fitted = Self {
            local: inner,
            scale: self.scale * local_scale,
            vertical_scale: self.vertical_scale,
            offset: self.offset,
        };
        let margin = (self.size() - fitted.size()) / 2.0;
        Self {
            offset: self.offset + margin,
            ..fitted
        }
    }

    /// Output pixels per content pixel on each axis: `scale` across, and
    /// `scale` times `vertical_scale` down.
    pub fn scale_per_axis(&self) -> Vec2 {
        Vec2::new(self.scale, self.scale * self.vertical_scale)
    }

    /// The content's size in output pixels.
    pub fn size(&self) -> Vec2 {
        self.local.as_vec2() * self.scale_per_axis()
    }

    /// A content position, from the top-left, in output pixels.
    pub fn to_output(&self, position: Vec2) -> Vec2 {
        self.offset + position * self.scale_per_axis()
    }

    /// A content position whose `x` is measured from the horizontal centre,
    /// as background positions are, in output pixels.
    pub fn centered_to_output(&self, position: Vec2) -> Vec2 {
        self.offset + Vec2::new(self.size().x / 2.0, 0.0) + position * self.scale_per_axis()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_width_then_centres_inner_content() {
        let motif = CoordinateSpace::fit_width(Size::new(320, 240), 1280);
        assert_eq!(motif.scale, 4.0);
        assert_eq!(motif.to_output(Vec2::new(10.0, 10.0)), Vec2::new(40.0, 40.0));
        assert_eq!(motif.centered_to_output(Vec2::new(-10.0, 0.0)), Vec2::new(600.0, 0.0));
        let wide = CoordinateSpace::fit_width(Size::new(1280, 720), 1280);
        let storyboard = wide.fit_inside(Size::new(320, 240));
        assert_eq!(storyboard.scale, 3.0);
        assert_eq!(storyboard.offset, Vec2::new(160.0, 0.0));
        assert_eq!(storyboard.vertical_scale, CoordinateSpace::UNIFORM);
    }

    #[test]
    fn scales_further_down_than_across_by_its_vertical_scale() {
        let stretched = CoordinateSpace {
            local: Size::new(320, 480),
            scale: 2.0,
            vertical_scale: 0.25,
            offset: Vec2::new(0.0, -10.0),
        };
        assert_eq!(stretched.scale_per_axis(), Vec2::new(2.0, 0.5));
        assert_eq!(stretched.size(), Vec2::new(640.0, 240.0));
        assert_eq!(stretched.to_output(Vec2::new(10.0, 20.0)), Vec2::new(20.0, 0.0));
        assert_eq!(
            stretched.centered_to_output(Vec2::new(-10.0, 40.0)),
            Vec2::new(300.0, 10.0),
            "x from the centre of 640 pixels"
        );
        let uniform = CoordinateSpace {
            vertical_scale: CoordinateSpace::UNIFORM,
            ..stretched
        };
        assert_eq!(uniform.to_output(Vec2::new(10.0, 20.0)), Vec2::new(20.0, 30.0));
        assert_eq!(uniform.size(), Vec2::new(640.0, 960.0));
    }
}
