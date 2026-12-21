//! Small SFF v2 files written by tests: uncompressed indexed sprites, each on a palette of the
//! file, and palettes of one colour each, with the ids and in the order a test gives.

use mugen_sprites::{Color, PaletteId, SpriteFile, SpriteId};

/// Where the SFF v2 header keeps what a test file needs, in bytes from the file's start.
const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
const MAJOR_VERSION: usize = 15;
const SPRITE_TABLE: usize = 36;
const SPRITE_COUNT: usize = 40;
const PALETTE_TABLE: usize = 44;
const PALETTE_COUNT: usize = 48;
const LITERAL_DATA: usize = 52;
/// The header's length in files the stock tools write.
const HEADER_LENGTH: usize = 512;

/// A sprite's node in the sprite table, and where its fields are in it.
const SPRITE_NODE_LENGTH: usize = 28;
const SPRITE_GROUP: usize = 0;
const SPRITE_IMAGE: usize = 2;
const SPRITE_WIDTH: usize = 4;
const SPRITE_HEIGHT: usize = 6;
const SPRITE_FORMAT: usize = 14;
const SPRITE_COLOR_DEPTH: usize = 15;
const SPRITE_DATA_OFFSET: usize = 16;
const SPRITE_DATA_LENGTH: usize = 20;
const SPRITE_PALETTE: usize = 24;
/// Uncompressed palette indices.
const RAW_FORMAT: u8 = 0;
/// Bits per pixel of an indexed sprite of 256 colours, as the stock tools write it.
pub(crate) const INDEXED_DEPTH: u8 = 8;

/// A palette's node in the palette table, and where its fields are in it.
const PALETTE_NODE_LENGTH: usize = 16;
const PALETTE_GROUP: usize = 0;
const PALETTE_ITEM: usize = 2;
const PALETTE_COLOR_COUNT: usize = 4;
const PALETTE_DATA_OFFSET: usize = 8;
const PALETTE_DATA_LENGTH: usize = 12;
const COLOR_COUNT: usize = 256;
/// Red, green, blue and a byte of padding.
const COLOR_STRIDE: usize = 4;

/// A sprite every pixel of which is palette index `index`, drawn on the file's palette number
/// `palette` (its place in the palette table, from 0).
pub(crate) struct WrittenSprite {
    pub(crate) id: SpriteId,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) index: u8,
    pub(crate) palette: usize,
    /// Bits per pixel its header says: [`INDEXED_DEPTH`] as most files write it.
    pub(crate) color_depth: u8,
}

/// A palette every colour of which is `color`, whose header says it has `color_count` of them.
pub(crate) struct WrittenPalette {
    pub(crate) id: PaletteId,
    pub(crate) color: Color,
    pub(crate) color_count: usize,
}

/// An SFF v2 file of `sprites` and `palettes`, in the order given, read back.
pub(crate) fn sprite_file(sprites: &[WrittenSprite], palettes: &[WrittenPalette]) -> SpriteFile {
    let put_u16 = |bytes: &mut [u8], offset: usize, value: usize| {
        bytes[offset..offset + 2].copy_from_slice(&(value as u16).to_le_bytes())
    };
    let put_u32 = |bytes: &mut [u8], offset: usize, value: usize| {
        bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes())
    };
    let palette_length = COLOR_COUNT * COLOR_STRIDE;
    let palette_table = HEADER_LENGTH + sprites.len() * SPRITE_NODE_LENGTH;
    let mut bytes = vec![0u8; HEADER_LENGTH];
    bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
    bytes[MAJOR_VERSION] = 2;
    put_u32(&mut bytes, SPRITE_TABLE, HEADER_LENGTH);
    put_u32(&mut bytes, SPRITE_COUNT, sprites.len());
    put_u32(&mut bytes, PALETTE_TABLE, palette_table);
    put_u32(&mut bytes, PALETTE_COUNT, palettes.len());
    put_u32(
        &mut bytes,
        LITERAL_DATA,
        palette_table + palettes.len() * PALETTE_NODE_LENGTH,
    );
    // The literal data: every palette's colours, then every sprite's indices.
    let mut data_offset = palettes.len() * palette_length;
    for sprite in sprites {
        let length = sprite.width as usize * sprite.height as usize;
        let mut node = vec![0u8; SPRITE_NODE_LENGTH];
        put_u16(&mut node, SPRITE_GROUP, sprite.id.group as usize);
        put_u16(&mut node, SPRITE_IMAGE, sprite.id.image as usize);
        put_u16(&mut node, SPRITE_WIDTH, sprite.width as usize);
        put_u16(&mut node, SPRITE_HEIGHT, sprite.height as usize);
        node[SPRITE_FORMAT] = RAW_FORMAT;
        node[SPRITE_COLOR_DEPTH] = sprite.color_depth;
        put_u32(&mut node, SPRITE_DATA_OFFSET, data_offset);
        put_u32(&mut node, SPRITE_DATA_LENGTH, length);
        put_u16(&mut node, SPRITE_PALETTE, sprite.palette);
        bytes.extend_from_slice(&node);
        data_offset += length;
    }
    for (number, palette) in palettes.iter().enumerate() {
        let mut node = vec![0u8; PALETTE_NODE_LENGTH];
        put_u16(&mut node, PALETTE_GROUP, palette.id.group as usize);
        put_u16(&mut node, PALETTE_ITEM, palette.id.item as usize);
        put_u16(&mut node, PALETTE_COLOR_COUNT, palette.color_count);
        put_u32(&mut node, PALETTE_DATA_OFFSET, number * palette_length);
        put_u32(&mut node, PALETTE_DATA_LENGTH, palette_length);
        bytes.extend_from_slice(&node);
    }
    for palette in palettes {
        for _ in 0..COLOR_COUNT {
            bytes.extend_from_slice(&[palette.color.red, palette.color.green, palette.color.blue, 0]);
        }
    }
    for sprite in sprites {
        bytes.extend(std::iter::repeat_n(
            sprite.index,
            sprite.width as usize * sprite.height as usize,
        ));
    }
    SpriteFile::parse(bytes.into()).unwrap()
}
