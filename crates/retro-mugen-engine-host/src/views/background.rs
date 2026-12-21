//! The parts of a [`BackgroundView`](crate::views::background_view::BackgroundView):
//! how an element's copies are planned, and one view per way an element is
//! drawn.

pub(crate) mod copy_plan;
pub(crate) mod moving_sprite;
pub(crate) mod parallax;
pub(crate) mod still_layer;
