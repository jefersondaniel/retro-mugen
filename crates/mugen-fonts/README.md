# mugen-fonts

`mugen-fonts` reads M.U.G.E.N fonts and works out where each line and letter of a text goes.
Use it to draw a menu item or a score with the font a game chose for it.

You supply the bytes of the font's files. For a bitmap font, you get the pixels, palettes and positions of its letters, ready for your renderer. For a TrueType font, you get the font's settings and line positions. Your host draws the letters with a TrueType library.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses `mugen-sprites` to open the font's pictures and `mugen-geometry` for positions.

```toml
[dependencies]
mugen-fonts = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-sprites = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A bitmap font is usually two files. A `.def` text file gives the spacing and names an `.sff` sprite file, which holds one picture per letter. The picture of `H` is sprite `0,72`, because 72 is the character code of `H`.

This program centres `HI` on column 160 and finds where to draw each letter. To run without game files, it makes a small sprite file whose letters are solid blocks.

```rust
use mugen_fonts::{
    measure_line, pen_advance, place_bitmap_lines, FontError, FontFile, FontVersion2Kind,
    RightAlignedShift, TextAlignment,
};
use mugen_geometry::{IVec2, Size, Vec2};
use mugen_sprites::{Palette, Sprite, SpriteError, SpriteFile, SpriteFileWriter, SpriteId, SpritePixels};

const DEFINITION: &[u8] = b"[Def]
Type = bitmap
Size = 3,6
Spacing = 1,0
File = letters.sff
";

fn main() -> Result<(), FontError> {
    let definition = FontFile::read_version2_definition(DEFINITION)?;
    // The definition only names the sprite file. Your host loads it.
    assert_eq!(definition.kind, FontVersion2Kind::Bitmap { sprite_file: "letters.sff".to_string() });
    let sprites = SpriteFile::parse(letters_file()?.into())?;
    let font = FontFile::from_version2(&definition, &sprites)?;

    // H is 5 pixels wide, the spacing is 1 and I is 2.
    assert_eq!(measure_line(&font, "HI"), 8.0);

    let bank = 0; // The font's first set of colours.
    let position = Vec2::new(160.0, 20.0);
    let scale = Vec2::new(1.0, 1.0);
    let mut letters = Vec::new();
    for line in place_bitmap_lines(&font, "HI", position, TextAlignment::Center, scale, RightAlignedShift::NONE) {
        let mut pen = line.position;
        for character in line.text.chars() {
            if font.drawn_glyph(bank, character).is_some() {
                letters.push((character, pen)); // Draw the glyph's pixels here.
            }
            pen.x += pen_advance(&font, bank, character) * scale.x;
        }
    }
    assert_eq!(letters, [('H', Vec2::new(156.0, 15.0)), ('I', Vec2::new(162.0, 15.0))]);
    Ok(())
}

/// Stands in for reading `letters.sff`: an H 5 pixels wide and an I 2 pixels wide.
fn letters_file() -> Result<Vec<u8>, SpriteError> {
    let mut writer = SpriteFileWriter::new();
    for (character, width) in [('H', 5), ('I', 2)] {
        let size = Size::new(width, 6);
        let pixels = SpritePixels::Indexed {
            indices: vec![255; (size.width * size.height) as usize],
            palette: Palette::grayscale().into(),
            largest_index: Some(255),
        };
        let letter = Sprite { size, axis: IVec2::ZERO, pixels };
        writer.add(SpriteId::new(0, character as i32), &letter)?;
    }
    writer.into_bytes()
}
```

The text's `y` is the bottom row of its first line, so the 6-pixel letters start at row 15 and end at row 20.

## Using it in a host

Load each font once:

1. If `FontFile::is_version1` accepts the bytes, the file is an older `.fnt` font. Pass the same bytes to `FontFile::from_version1`. It needs no other file.
2. Otherwise, read the bytes as a `.def` file. Load the file it names from the same folder.
3. For `FontVersion2Kind::Bitmap`, build the font as in the example. For `FontVersion2Kind::TrueType`, pass `TrueTypeFont::new` the definition and the file's bytes, or `None` if the file is missing.

Ask each glyph for its `pixels` once, while you load: for a font whose letters are sprites, every call reads them from the sprite file again. A letter can be a picture as large as the screen: to spread the work over several frames, ask for its `rows` and take a few with each `next_row`.

To draw a bitmap letter, subtract the glyph's `axis`, multiplied by the scale, from the pen position. That gives its top-left corner. `pixels` leaves out the empty space around the letter: `held` says which part of the glyph it covers, so add `held.corner`, multiplied by the scale too. `GlyphPixels::Indexed` holds palette indices. Colour them with `FontFile::glyph_palette` and leave index 0 transparent. `GlyphPixels::TrueColor` already holds RGBA bytes.

For TrueType text, measure each line with your own library, then pass its width and ascent to `place_truetype_line`. There, the text's `y` is the baseline of the first line.

To fit text in a box, call `wrap_text_into` before placing it. `BitmapLineMeasure` measures the lines of a bitmap font for it.

## Limits

Bitmap fonts cover only character codes 1 to 127. Any other character takes the room of a space and draws nothing.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-fonts --open`. [Public exports](src/lib.rs)
- Read how to make a font and what each key does. [Fonts reference](https://jefersondaniel.com/retro-mugen/reference/formats/fonts/)
- See how to read the sprite file, or find another part of the engine. [mugen-sprites](../mugen-sprites/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
