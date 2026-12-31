# mugen-stages

`mugen-stages` reads a M.U.G.E.N stage definition (`.def`) and moves the camera that follows the fighters.
Use it to load a stage and find where to draw each fighter on the screen.

You supply the text of the `.def` file as a `TextFile` from `mugen-text`. You get the floor, start positions, limits, camera settings, shadow, music and background layers. Your host loads the sprite and music files that the stage names, and draws the result.

## Add the crate

Add these entries to your application's `Cargo.toml`. The examples use `mugen-geometry` for positions and sizes.

```toml
[dependencies]
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-stages = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This stage is 320 units wide, and its floor is 200 units below its top. Player 1 starts 70 units left of the middle. The program finds that spot in a game that is 640 by 480, where each stage unit is worth two pixels.

```rust
use mugen_geometry::{LocalVector, Size};
use mugen_stages::{Camera, StageDefinition};
use mugen_text::{TextFile, NO_LANGUAGE};

const DOJO: &str = r#"
[Info]
name = "Dojo"
[PlayerInfo]
p1startx = -70
[StageInfo]
localcoord = 320, 240
zoffset = 200
[BGdef]
spr = dojo.sff
"#;

fn main() {
    let text = TextFile::parse(DOJO);
    let stage = StageDefinition::from_text("stages/dojo.def", &text, NO_LANGUAGE);
    assert_eq!(stage.name, "Dojo");

    // Where to look for the sprite file, in order.
    assert_eq!(
        stage.sprite_candidates(),
        ["stages/dojo.sff", "dojo.sff", "data/dojo.sff"]
    );

    let game_size = Size::new(640, 480);
    let scale = stage.local_scale_in(game_size.width);
    let camera = Camera::new(&stage.camera, scale, game_size.width);

    let start = stage.players[0];
    let position = scale.to_game(LocalVector::new(start.start_x.into(), start.start_y.into()));
    let feet = stage.player_space(game_size).to_output(position, &camera.view());
    assert_eq!((feet.x, feet.y), (180.0, 400.0));
}
```

`NO_LANGUAGE` reads the plain sections. Pass a language such as `"en"` to read `[en.Info]` in place of `[Info]` where the file has it.

## Using it in a host

**When the stage loads.** Pass the file's path from the game folder to `from_text`, because `sprite_candidates` starts from it. Read the first candidate that exists with [mugen-sprites](../mugen-sprites/). Keep the `StageDefinition` and the `CameraRules`, which don't change during a fight.

**On each tick**, one step of the game, normally 60 a second. Give `Camera::follow` the fighters' positions. They are in game units (pixels of the game's own size), measured from the middle of the stage and the floor, with negative heights above it. This program moves the camera toward a fighter near the right edge:

```rust
use mugen_geometry::{GameVector, Size};
use mugen_stages::{Camera, CameraRules, CameraSubject, StageDefinition};
use mugen_text::{TextFile, NO_LANGUAGE};

fn main() {
    let text = TextFile::parse("[Camera]\nboundleft = -100\nboundright = 100\ntension = 50\n");
    let stage = StageDefinition::from_text("stages/dojo.def", &text, NO_LANGUAGE);
    let game_size = Size::new(640, 480);
    let scale = stage.local_scale_in(game_size.width);
    let floor = stage.camera_floor_on_screen(&stage.player_space(game_size));
    let rules = CameraRules::new(&stage.camera, scale, game_size, floor)
        .with_screen_margins(scale, stage.screen_left, stage.screen_right);

    let mut camera = Camera::new(&stage.camera, scale, game_size.width);
    assert_eq!(camera.position(), GameVector::new(0.0, 0.0));

    // The screen's right edge is at 320. Tension keeps 100 game units free beside a fighter.
    camera.follow(&rules, &[standing_at(0.0), standing_at(280.0)]);
    assert_eq!(camera.position(), GameVector::new(60.0, 0.0));
}

fn standing_at(x: f64) -> CameraSubject {
    CameraSubject {
        position: GameVector::new(x, 0.0),
        velocity_x: 0.0,
        edge_left: 0.0,
        edge_right: 0.0,
        moves_camera_x: true,
        moves_camera_y: true,
    }
}
```

The first `follow` jumps to its target. Later calls ease toward theirs. `Camera` is a small `Copy` value, so you can save it with the rest of the fight. Make a new one for each round.

**When you draw.** `player_space` places fighters, and `space` places the background. Pass both the game's size, then scale the finished picture to your window. The background layers are in `stage.background`. Move them with `BackgroundState` from [mugen-backgrounds](../mugen-backgrounds/), and scroll them by `stage.background_camera(camera.view_position(), game_size.width)`.

## Limits

`from_text` never fails. A missing key gets its default, so a file that isn't a stage still gives a `StageDefinition`. A stage that doesn't zoom needs `boundleft` or `boundright` for its camera to move sideways: both are 0 when missing.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-stages --open`. [Public exports](src/lib.rs)
- Look up every key and its default, or see what the camera keys do in a fight. [Stage definition](https://jefersondaniel.com/retro-mugen/reference/stages/) · [Stage camera](https://jefersondaniel.com/retro-mugen/reference/stages/camera/)
- Run a whole fight on a stage, camera included, or find another part of the engine. [mugen-fight](../mugen-fight/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
