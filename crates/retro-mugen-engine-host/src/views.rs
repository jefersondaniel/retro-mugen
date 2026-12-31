//! Shows retro-mugen-game's screens with retained engine objects.
//!
//! A view owns the engine layers and items of a screen or a part of one. It
//! makes them once, keeps the last look it applied, and each frame changes
//! only what differs from the look the state gives now. An element that
//! never changes is set up once and never looked at again; one that does
//! has a layer of its own, so its changes rebuild nothing else.

mod announcements_view;
mod background;
mod background_view;
mod band_text;
mod box_cursor_view;
mod built_in_text;
mod debug_view;
mod draw_layer;
mod element_layers;
mod element_view;
mod environment_color_view;
mod face_view;
mod fade_bars_view;
mod fade_colors;
mod fade_cover_view;
mod fight_making;
mod fight_screen_view;
mod fight_sprite_cache;
mod fight_sprites_view;
mod fight_view;
mod frame_rate_view;
mod host_prompt_view;
mod information_box_view;
mod information_text_font;
mod item_colors;
mod layer_priorities;
mod menu_screen;
mod menu_view;
mod online_overlay_view;
mod online_screen_view;
mod online_statistics_view;
mod online_texts_view;
mod options_view;
mod overdraw_fill_view;
mod pause_view;
mod picture_plan;
mod placed_item;
mod portrait_item;
mod portrait_part;
mod portrait_view;
mod presentation;
mod prompt_box_layout;
mod prompt_box_view;
mod scene_images;
mod scene_view;
mod screen_clear;
mod screen_pause_view;
mod select_view;
mod sprite_pool;
mod sprite_shift;
mod sprite_turn;
mod stage_scene_view;
mod storyboard_view;
mod team_menu_view;
mod text;
mod title_footer_view;
mod title_view;
mod turned_letters;
mod turned_sprite;
mod versus_view;
mod victory_view;
mod view_layers;
mod waiting_view;

pub use host_prompt_view::{HostPrompt, SoundGesture};
pub use presentation::{BeforeGame, HeldImages, MadeScreen, Prepared, Presentation};

#[cfg(test)]
mod element_angle_tests;
#[cfg(test)]
mod element_view_tests;
#[cfg(test)]
mod element_wrap_tests;
#[cfg(test)]
mod glyph_axis_tests;
#[cfg(test)]
mod information_box_view_tests;
#[cfg(test)]
mod japanese_text_tests;
#[cfg(test)]
mod menu_view_tests;
#[cfg(test)]
mod online_texts_tests;
#[cfg(test)]
mod portrait_tests;
#[cfg(test)]
mod prompt_box_view_tests;
#[cfg(test)]
mod scene_view_tests;
#[cfg(test)]
mod sprite_bank_font_tests;
#[cfg(test)]
mod storyboard_view_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod trimmed_sprite_tests;
#[cfg(test)]
mod true_color_glyph_tests;
#[cfg(test)]
mod true_color_pixel_tests;
