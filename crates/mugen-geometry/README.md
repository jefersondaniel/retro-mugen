# mugen-geometry

`mugen-geometry` converts the positions written in M.U.G.E.N files into positions on your screen.
Use it to draw a menu made for a 320 by 240 screen in a window of another size.

You supply the size the content was made for, the width of your output, and a position. You get back a position in output pixels. The crate only calculates. It reads no files and draws nothing. The other `mugen-*` crates use its `Size`, `Rectangle` and `Vec2` types in their own APIs.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

M.U.G.E.N content says which screen size it was made for in a setting called `localcoord`. This program places a 320 by 240 menu in an output 640 pixels wide. Every menu pixel becomes two output pixels, so the position (10, 20) lands on (20, 40).

```rust
use mugen_geometry::{CoordinateSpace, Size, Vec2};

fn main() {
    let menu_size = Size::new(320, 240);
    let output_width = 640;
    let space = CoordinateSpace::fit_width(menu_size, output_width);

    assert_eq!(space.scale, 2.0);
    assert_eq!(space.to_output(Vec2::new(10.0, 20.0)), Vec2::new(20.0, 40.0));

    // The whole menu, in output pixels.
    assert_eq!(space.size(), Vec2::new(640.0, 480.0));
}
```

Positions start at the top-left corner, and `y` grows downwards.

## Using it in a host

Make a `CoordinateSpace` when you load a screen, and again if its output width changes. Use it for each position you draw, and scale the pictures by `scale_per_axis()`.

- `fit_width` looks only at the width. A 320 by 240 menu in a 1280 by 720 window becomes 960 pixels tall, so its bottom is cut off. To keep all of it visible, call `CoordinateSpace::fit_width(Size::new(1280, 720), 1280).fit_inside(Size::new(320, 240))`. It scales the menu to fit the window and centres it.
- `centered_to_output` takes an `x` measured from the horizontal centre, as positions in background definitions are.

In a fight, characters and stages can each have their own `localcoord`. `LocalScale` converts their values to one shared unit, the *game unit*, and back. The types keep the two files apart: using a stage's scale on a character's value doesn't compile.

```rust
use mugen_geometry::{CharacterSpace, GameVector, LocalScale, LocalVector};

// A game 1280 units wide, and a character made for a screen 320 wide.
let scale = LocalScale::<CharacterSpace>::new(1280, 320);
let step = LocalVector::new(3.0, 0.0);
assert_eq!(scale.to_game(step), GameVector::new(12.0, 0.0));
```

`Vec2` and `IVec2` come from glam 0.30. Import them from `mugen_geometry`, because another glam version's `Vec2` is a different type. The optional `serde` feature lets you serialize them and `Size`.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-geometry --open`. [Public exports](src/lib.rs)
- Read how `localcoord` places a menu, a character or a stage. [Screen layout](https://jefersondaniel.com/retro-mugen/reference/screenpacks/layout/) · [Character size](https://jefersondaniel.com/retro-mugen/reference/characters/#character-size-localcoord) · [Stages](https://jefersondaniel.com/retro-mugen/reference/stages/)
- Read the pictures and text that a screen places, or find another part of the engine. [mugen-elements](../mugen-elements/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
