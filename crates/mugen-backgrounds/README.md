# mugen-backgrounds

`mugen-backgrounds` reads the layered backgrounds of M.U.G.E.N stages and menu screens, and moves them tick by tick.
Use it to find out which picture each layer shows and where to draw it, such as a cloud that drifts behind a fight.

You supply the text of the `.def` file that holds the background, and the camera's position if there is a camera. You get sprite numbers, positions, scales and blending. The crate doesn't load the pictures or draw them.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example also uses `mugen-animations`, `mugen-geometry` and `mugen-text`.

```toml
[dependencies]
mugen-animations = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-backgrounds = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A background is a list of *elements*, one for each `[BG …]` section. This one is a cloud that moves 2 units right on every *tick*, one step of the game, normally 60 a second. Its `delta` makes it scroll half as far as the camera, so it looks far away.

```rust
use mugen_animations::AnimationFile;
use mugen_backgrounds::{BackgroundDefinition, BackgroundState};
use mugen_geometry::{Size, Vec2};
use mugen_text::{TextFile, NO_LANGUAGE};

const STAGE: &str = "\
[BGdef]
spr = sky.sff

[BG Cloud]
type = normal
spriteno = 1, 0
start = -40, 30
velocity = 2, 0
delta = 0.5, 0.5
";

fn main() {
    let file = TextFile::parse(STAGE);
    // "BG" is the background's name in a stage. The size is the stage's `localcoord`.
    let definition = BackgroundDefinition::from_text(&file, "BG", NO_LANGUAGE, Size::new(320, 240));
    let animations = AnimationFile::from_text(&file);
    let mut state = BackgroundState::new(&definition);

    let cloud_at = |state: &BackgroundState, camera: Vec2| {
        let look = state.elements()[0].look(&definition.elements[0], &animations, camera);
        look.expect("the cloud has a sprite").placement.position
    };
    let still_camera = Vec2::ZERO;
    assert_eq!(cloud_at(&state, still_camera), Vec2::new(-40.0, 30.0));

    state.step(&definition, &animations);
    assert_eq!(cloud_at(&state, still_camera), Vec2::new(-38.0, 30.0));

    // The camera goes 100 units right, so the cloud goes 50 units left on the screen.
    assert_eq!(cloud_at(&state, Vec2::new(100.0, 0.0)), Vec2::new(-88.0, 30.0));
}
```

`x` is measured from the middle of the screen and `y` from its top, in the file's own units.

## Using it in a host

**When the background loads**, read the definition and its animations from the same text, and keep both. `sprite_file` holds the name written in `spr`. Your host finds that file and can read it with [mugen-sprites](../mugen-sprites/). Menu screens name their backgrounds differently: the title screen's is `TitleBG`.

**On each tick**, call `BackgroundState::step` once. It also runs the file's background controllers, which move, hide or animate elements at set times. The state doesn't hold the camera. You can clone it to save it and restore it later.

**On each frame**, go through the elements in file order and ask each one for its `ElementLook`:

- Skip an element whose look is `None` or whose `shown` is false.
- Draw the elements on `BackgroundLayer::Back` before your players, and those on `Front` after them.
- Get the output position with `CoordinateSpace::centered_to_output` from `mugen-geometry`. For an animated sprite, also add the look's `frame_offset` times its `element_scale`, converted to output pixels.
- Use `tile_positions` to place the copies of an element that repeats, and `parallax_rows` to place each row of a floor drawn in perspective. Both work in output pixels.
- Clip to the element's `window`, whose `x` starts at the left of the screen. First move it by `-window_delta * camera`, and pass it through `BackgroundZoom::window` if the camera zooms. Leave out colour 0 when `masked` is true.

If the camera zooms, pass the look through `ElementLook::zoomed`. `BackgroundDefinition::motions` tells you which elements can change, so you can prepare the others once.

## Limits

Reading never returns an error. If no section has the name you gave, `elements` is empty. An element with a `type` the crate doesn't know, such as `video`, keeps its place in the list but shows nothing.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-backgrounds --open`. [Public exports](src/lib.rs)
- Look up what each key does in a `.def` file. [Backgrounds](https://jefersondaniel.com/retro-mugen/reference/formats/backgrounds/) · [Background controllers](https://jefersondaniel.com/retro-mugen/reference/formats/background-controllers/)
- Read a whole stage, with its background and camera, or find another part of the engine. [mugen-stages](../mugen-stages/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
