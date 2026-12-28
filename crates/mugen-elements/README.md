# mugen-elements

`mugen-elements` reads the pictures and texts that a M.U.G.E.N screen file places on a menu or fight screen.
Use it to find out which sprite, animation or text a screen shows, and where to draw it.

You supply a section of the file, read with `mugen-text`, and the name of the element. You get back an `ElementDefinition` with plain values. Loading the sprites and fonts and drawing them is up to you.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses `mugen-text` to read the file.

```toml
[dependencies]
mugen-elements = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

An *element* is one thing a screen draws. In the file, it is a group of keys that start with the same prefix. Here, the prefix `p1.cursor.active` describes player 1's cursor on the character select screen. The program reads which sprite the cursor uses and its offset.

```rust
use mugen_elements::{ElementDefinition, ElementType};
use mugen_text::TextFile;

fn main() {
    let file = TextFile::parse(
        "[Select Info]
        p1.cursor.active.spr = 160, 0
        p1.cursor.active.offset = 4, -2",
    );
    let section = file.section("Select Info").expect("the text has this section");
    let cursor = ElementDefinition::from_section(section, "p1.cursor.active");

    let ElementType::Static(sprite) = cursor.element_type else {
        panic!("the cursor is written with spr");
    };
    assert_eq!((sprite.group, sprite.image), (160, 0));
    assert_eq!((cursor.offset.x, cursor.offset.y), (4.0, -2.0));

    // The file has no keys with this prefix, so there is nothing to draw.
    let missing = ElementDefinition::from_section(section, "p2.cursor.active");
    assert!(!missing.draws_something());
}
```

Sprite `160, 0` is a group and image number in the screen's sprite file. `mugen-sprites` reads that file.

## Using it in a host

Read the definitions once, when the screen loads. `ElementType` says what to draw: `Static` for a sprite, `Animation` for an action number, or `Text` for a font and its text. The offset is in the screen file's coordinates. Most screens add it to another position, such as the cursor's cell.

If the element is animated or has a `displaytime`, keep an `ElementState` for it:

1. On each tick (one step of the game, normally 60 a second), call `ElementDefinition::step` with the `AnimationFile` that holds the screen's actions, the state, and whether the element is shown. The action starts on the first tick it is shown.
2. When you draw, skip the element if `ElementState::time_is_over` returns `true`.
3. For an animation, `ElementDefinition::animation_frame` returns the frame to draw.

Some texts have a place for a value, such as the match number in `match.text = "Match %i"`. Parse the text once with `TextFormat`, then write the value into it:

```rust
use mugen_elements::{FormatValue, TextFormat};

let format = TextFormat::parse("Match %i");
assert_eq!(format.written(&[FormatValue::Integer(3)]), "Match 3");
```

If the text changes often, `TextFormat::write_into` reuses a `String` you keep.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-elements --open`. [Public exports](src/lib.rs)
- Look up every key an element can have, with its default. [Screen layout](https://jefersondaniel.com/retro-mugen/reference/screenpacks/layout/)
- Read the actions that animated elements play, or whole menu screens built from elements. [mugen-animations](../mugen-animations/) · [mugen-screens](../mugen-screens/)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
