//! M.U.G.E.N sprite files (SFF v1 and SFF v2).
//!
//! [`SpriteFile::parse`] reads the header and the sprite index. Pixels are
//! decoded only when [`SpriteFile::decode`] asks for one sprite.
//!
//! [`SpriteFileReader`] reads chosen sprites from a file a part at a time,
//! without needing the whole file, for files too large to load just to show a
//! few of their sprites.
//!
//! [`SpriteFileWriter`] writes decoded sprites into a new SFF v2 file, which
//! both readers read back as the same sprites.
//!
//! The layout shows the two strategies inside: `format/` holds one reader
//! per file version, each producing the same sprite index, and `encoding/`
//! holds one pixel decoder per way of storing pixels (PCX, raw, RLE8,
//! RLE5, LZ5, PNG).

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod blending;
mod bytes;
mod color;
mod encoding;
mod error;
mod format;
mod ids;
mod palette;
mod palette_listing;
mod palette_table;
mod sprite;
mod sprite_file;
mod sprite_file_reader;
mod sprite_part;
mod sprite_rows;

pub use blending::{Blending, FULL_WEIGHT};
pub use color::Color;
pub use encoding::MAXIMUM_PIXEL_COUNT;
pub use error::SpriteError;
pub use format::{SpriteFileVersion, SpriteFileWriter, WriterCheckpoint};
pub use ids::{PaletteId, SpriteId};
pub use palette::{IdentifiedPalette, Palette};
pub use palette_listing::{listed_palette_ids, PaletteListing, PALETTE_LISTING_START_LENGTH};
pub use sprite::{Sprite, SpriteInfo, SpritePixels, NO_COLOR_DEPTH, PCX_COLOR_DEPTH};
pub use sprite_file::{PictureId, SpriteFile};
pub use sprite_file_reader::{
    ListedPalette, PaletteSource, ReadPalette, ReadSprite, ReadStep, SpriteFileReader, SpriteLookup,
};
pub use sprite_part::{
    copy_true_color_part, drawn_indices_part, drawn_part, keep_true_color_part, trim_indices, trim_true_color,
    SpritePart,
};
pub use sprite_rows::SpriteRows;
