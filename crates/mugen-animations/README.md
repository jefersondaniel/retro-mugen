# mugen-animations

`mugen-animations` reads M.U.G.E.N animations and plays them one *tick* at a time. A tick is one step of the game, normally 60 a second.
Use it to find out which sprite of a character to draw now, and where to draw it.

You supply the text of an `.air` file, which lists a character's animations, and decide when a tick passes. The crate gives back a sprite number with its offset, flip, blending, scale and angle. It doesn't load or draw the picture: [mugen-sprites](../mugen-sprites/) reads the sprite file that the number refers to.

## Add the crate

Add these entries to your application's `Cargo.toml`. `mugen-text` splits the file into the sections that this crate reads.

```toml
[dependencies]
mugen-animations = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

M.U.G.E.N calls an animation an *action* and gives it a number. Each line of an action is an *element*: a sprite's group and image numbers, its x and y offset, and how many ticks it stays.

Action 0 below shows sprite `0,0` for two ticks and sprite `0,1` for three, then starts again.

```rust
use mugen_animations::{AnimationFile, AnimationState};
use mugen_text::TextFile;

const ACTIONS: &str = "
[Begin Action 0]
0,0, 0,0, 2
0,1, 4,0, 3
";

fn main() {
    let animations = AnimationFile::from_text(&TextFile::parse(ACTIONS));
    let standing = animations.get(0).expect("the text has action 0");
    assert_eq!(standing.total_time(), Some(5));

    let mut state = AnimationState::new();
    let mut images = Vec::new();
    for _tick in 0..6 {
        state.step(standing);
        images.push(state.frame(standing).sprite.image);
    }

    assert_eq!(images, [0, 0, 1, 1, 1, 0]);
    assert!(state.looped());
}
```

## Using it in a host

**When a character loads**, read its file with `TextFile::from_bytes` and keep the `AnimationFile`. `Animation::sprites` lists the sprites an action needs, so you can decode them early. `AnimationFile::problems` reports mistakes in the file's lists of collision boxes, with their line numbers. The rest of the file still loads.

**On each tick**, call `step` once for everything that is animated. Each player or effect has its own `AnimationState`, and they can all share one `AnimationFile`. To change to another action, start a new `AnimationState`.

**When you draw**, call `frame`. Place the sprite's axis at the character's position plus the frame's `offset`, where y grows downwards. `angle` is in degrees, and a positive one turns the sprite counter-clockwise.

**To check hits**, take the element being shown, `animation.elements()[state.element()]`. An attack hits when one of its `attack_boxes` touches one of the opponent's `hurt_boxes`. Both are measured from the character's axis. `CollisionTable` holds the boxes of a whole file, already scaled, for a game that checks them on every tick.

Frames and boxes are written for a character that faces right. When it faces left, mirror them.

Stages, screenpacks (a game's menus) and storyboards keep actions in their `.def` files. `AnimationFile::from_text` reads those too.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-animations --open`. [Public exports](src/lib.rs)
- Read how to write actions, loops, blending and collision boxes. [Animations (.air)](https://jefersondaniel.com/retro-mugen/reference/formats/animations/)
- Load the pictures, or find another part of the engine. [mugen-sprites](../mugen-sprites/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
