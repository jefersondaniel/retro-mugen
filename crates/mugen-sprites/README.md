# mugen-sprites

`mugen-sprites` reads the pictures in M.U.G.E.N sprite files (`.sff`).
Use it to turn a character's, stage's or menu's sprites into pixels that your program can draw or export.

You supply the file's bytes and get each picture as RGBA, or as palette indices with their colours. The crate reads SFF v1 and v2 and writes v2. It doesn't open files or draw, and it needs no game engine.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses `mugen-geometry` for a picture's size and position.

```toml
[dependencies]
mugen-sprites = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

An SFF file is a bank of pictures. Each one is found by two numbers, its group and its image. This program decodes sprite `0,0` and gets four bytes per pixel. The bank is made in memory, so you need no game files.

```rust
use std::sync::Arc;

use mugen_geometry::{IVec2, Size};
use mugen_sprites::{
    Color, Palette, Sprite, SpriteError, SpriteFile, SpriteFileWriter, SpriteId, SpritePixels,
};

const STANDING: SpriteId = SpriteId::new(0, 0);

fn main() -> Result<(), SpriteError> {
    let bytes = sample_bank()?;
    let file = SpriteFile::parse(bytes.into())?;
    let sprite = file.decode(STANDING)?;

    assert_eq!(sprite.size, Size::new(2, 1));
    let rgba = sprite.to_rgba(true);
    assert_eq!(rgba, [0, 0, 0, 0, 255, 0, 0, 255]); // One clear pixel, then a red one.
    Ok(())
}

// Writes a bank with one picture, two pixels wide and one pixel high.
fn sample_bank() -> Result<Vec<u8>, SpriteError> {
    let mut palette = Palette::grayscale();
    palette.colors_mut()[1] = Color::new(255, 0, 0);
    let sprite = Sprite {
        size: Size::new(2, 1),
        axis: IVec2::ZERO,
        pixels: SpritePixels::Indexed {
            indices: vec![0, 1],
            palette: Arc::new(palette),
            largest_index: None,
        },
    };
    let mut writer = SpriteFileWriter::new();
    writer.add(STANDING, &sprite)?;
    writer.into_bytes()
}
```

To read a real file, replace `sample_bank()?` with the bytes from `std::fs::read` and handle its `std::io::Error`. `SpriteFile::ids` lists the sprites it holds.

## Using it in a host

Parse the file once and keep the `SpriteFile`. Parsing reads the list of sprites, and `decode` reads the pixels of one. It decodes again on every call, so keep the texture you make from the result.

- **Transparency.** `to_rgba(true)` makes palette colour 0 transparent. Pass `false` for a picture that should cover what is behind it, such as a solid background. A true-colour sprite keeps its own alpha either way.
- **Position.** `Sprite::axis` is the point of the picture that goes at the sprite's position. At normal size and facing, draw the top-left corner at the position minus the axis.
- **Other colours.** To recolour a character, keep the `indices` from `SpritePixels::Indexed` and look them up in another `Palette`. `SpriteFile::palette` finds one in an SFF v2 file, and `Palette::from_act` reads an `.act` file.
- **Large pictures.** `SpriteFile::rows` decodes a true-colour PNG sprite a row at a time, so a program can spread one over several frames. It gives `None` for a sprite that has to be decoded whole.
- **Large files.** `SpriteFileReader` finds a few sprites without the whole file in memory. It asks for byte ranges and your host supplies them.

## Limits

`SpriteFile::parse` fails when the file isn't SFF v1 or v2, or when its headers are cut short. After that, errors belong to one sprite: `decode` returns a `SpriteError` when the file doesn't hold the sprite, its pixels can't be read, or it has more pixels than 8192 × 8192. The other sprites still decode.

A sprite can also be empty, with a size of 0 × 0, so check the size before you create a texture.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-sprites --open`. [Public exports](src/lib.rs)
- Check which SFF versions and pixel formats can be read. [Sprites reference](https://jefersondaniel.com/retro-mugen/reference/formats/sprites/)
- Play sprites as an animation, or find another part of the engine. [mugen-animations](../mugen-animations/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
