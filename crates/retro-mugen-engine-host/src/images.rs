//! Turns M.U.G.E.N images into engine images.
//!
//! Each screen gets a [`ScreenImages`]: an engine atlas of its own, with
//! the images of the sprites, glyphs and palettes it shows, made once and
//! cached per file. The engine draws images of one atlas page in few
//! batches whatever their palettes, and frees the whole atlas in one call
//! when the screen goes.

mod area_average;
mod bundled_faces;
mod decode_buffer;
mod engine_values;
mod font_pages;
mod font_reports;
mod font_substitutes;
mod gpu_budget;
mod illustrations;
mod indexed_view;
mod japanese_coverage;
mod japanese_face_delivery;
mod letter_sprites;
mod palette_cache;
mod portrait_images;
mod premultiply;
mod screen_fonts;
mod screen_images;
mod shared_fonts;
mod sprite_images;
mod sprite_texture;
mod sprite_use;
mod true_color;
mod warm_up;

pub(crate) use decode_buffer::DecodeBuffer;
pub use engine_values::blend_mode;
pub(crate) use engine_values::{engine_color, engine_palette, item_clip, layer_clip, MAXIMUM_CHANNEL_VALUE};
pub(crate) use illustrations::Illustration;
pub(crate) use indexed_view::indexed_image_view;
pub use portrait_images::{PortraitImages, PortraitLook, PortraitPart};
pub(crate) use screen_fonts::{BitmapGlyphKinds, DrawnGlyphs, ScreenFont};
pub(crate) use screen_images::BoundSpriteFile;
pub use screen_images::ScreenImages;
pub use shared_fonts::SharedFonts;
pub use sprite_texture::SpriteTexture;
pub(crate) use sprite_texture::{HeldPart, ItemSource};
pub(crate) use sprite_use::SpriteUse;
pub(crate) use true_color::drawn_true_color_image;
#[cfg(test)]
pub(crate) use {bundled_faces::japanese_face, japanese_face_delivery::JapaneseFaceDelivery};

#[cfg(test)]
mod tests;
