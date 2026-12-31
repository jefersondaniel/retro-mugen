# retro-mugen-game

`retro-mugen-game` runs a whole M.U.G.E.N game, from its title menu to its fights, inside a program you write.
Use it to put a game made for M.U.G.E.N 1.1 in your own engine.

Your program is the *host*. It reads files, passes in time and input, draws the screens, plays the sounds and runs some work on background threads. This crate has no window, renderer or audio output. It loads the game's data, runs the menus and fights, and tells you which screen to draw and which sounds to play.

## Add the crate

The example also names types from three sibling crates, so it needs them too.

```toml
[dependencies]
retro-mugen-game = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-file-system = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-sprites = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This program is a small host. It keeps a game of three files in memory: the settings, a screenpack (the file that defines the menus) and an empty bank of pictures. It answers the game's file requests until the title menu has loaded, then holds Down for one tick and checks that the cursor moved.

```rust
use std::collections::HashMap;

use mugen_file_system::{FileAnswer, RangeBytes};
use mugen_input::{ButtonSet, FrameInput, PlayerButton};
use mugen_sprites::SpriteFileWriter;
use retro_mugen_game::{GameEvent, LoadError, RetroMugenGame, ShownScreen, TICK};

const SCREENPACK: &str = "
[Files]
spr = system.sff
[Title Info]
fadein.time = 0
menu.itemname.arcade = ARCADE
menu.itemname.versus = VERSUS
";

fn main() -> Result<(), LoadError> {
    let no_pictures = SpriteFileWriter::new().into_bytes().expect("an empty bank is valid");
    let files = HashMap::from([
        ("data/mugen.cfg", b"[Options]\nmotif = data/system.def\n".to_vec()),
        ("data/system.def", SCREENPACK.as_bytes().to_vec()),
        ("data/system.sff", no_pictures),
    ]);

    let mut game = RetroMugenGame::new(1); // The seed of its random numbers.
    let mut loaded = false;
    while !loaded {
        let events = game.update(TICK, FrameInput::NONE)?;
        loaded = events.contains(&GameEvent::Loaded);
        for request in game.files.take_requests() {
            let answer = match files.get(request.path.as_str()) {
                // A request for a part of a file. The whole file, from 0, is a valid answer.
                Some(bytes) if request.range.is_some() => FileAnswer::FoundRange(RangeBytes {
                    start: 0,
                    file_length: Some(bytes.len() as u64),
                    bytes: bytes.clone().into(),
                }),
                Some(bytes) => FileAnswer::Found(bytes.clone().into()),
                None => FileAnswer::NotFound,
            };
            game.files.complete(request, answer);
        }
    }
    assert_eq!(selected_item(&game), Some("ARCADE"));

    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    let input = FrameInput { held: [down, ButtonSet::EMPTY], ..FrameInput::NONE };
    game.update(TICK, input)?;
    assert_eq!(selected_item(&game), Some("VERSUS"));
    Ok(())
}

/// The menu item under the cursor, read from what the host would draw.
fn selected_item(game: &RetroMugenGame) -> Option<&str> {
    match game.shown_screen() {
        ShownScreen::Title { resources, state } => {
            Some(&resources.motif.title.menu.items[state.selected].name)
        }
        _ => None,
    }
}
```

## Using it in a host

A real host does the same with a game folder, once per display frame:

1. Take the new requests from `game.files`, and answer the ones whose files have been read.
2. Carry background work, as shown below.
3. Call `update` with the time since the last frame and the buttons held now. It runs the ticks (steps of the game's clock) that fit in that time: 60 a second, or a fight's own speed.
4. Carry out every `GameEvent` it returned, in order.
5. Draw `shown_screen()`. After the frame that brings `Loaded`, you can keep the last picture whenever `ticks_in_last_update()` is 0.

An `Err` from `update` means that the game can't go on, such as when the screenpack is missing. Smaller problems arrive as `GameEvent::Warning`.

| Your host's job | What to do |
|---|---|
| Files | Paths are relative to the game folder and use `/`. An answer can come many frames later. Use `NotFound` only when the file isn't there, because the game then tries another path. Use `Failed` for any other error. If `request.range` is set, read that part and answer `FoundRange`, or give the whole file as a `FoundRange` that starts at 0. If you read only a part and it would start past the end of the file, answer `PastEnd`. |
| Input | Fill a `FrameInput` with what is *held*. The game works out what was just pressed. `exit_held` is Esc or Back. When `Loaded` arrives, bind keys and pads from `game.state().settings.controls`. Bind them again on `ControlsChanged`. |
| Drawing | `output_size(&resources.space)` gives the picture's size in pixels. Each `ShownScreen` variant holds the screen's state and the sprites, fonts and definitions it uses. There is no list of draw commands: placing each picture is your code, and the largest part of a host. |
| Images | Make them on `Loaded`, `StoryboardLoaded`, `Portrait`, `FightLoaded` and `FightCharactersArrived`. The last two hand you the characters' sprites, which the game doesn't keep. A large portrait in `Portrait` comes with the places it is for. Pass every place you hold it for to `note_held_portraits`, so the game doesn't read it again for them. Events such as `FightReleased` say when to free images. |
| Sound | `PlaySound` and `PlayFightSound` name a `SoundBank` and a sound number. Find the bank's `SoundFile` in `resources()`, `fight()` or `storyboard()`, and decode it with `sample`. For `PlayMusic`, open the file at `music.path` yourself: it isn't requested through `game.files`. Apply the volumes from `VolumesChanged` to all of it, and pause the music while `shown_screen().pauses_music()` is true. |
| Settings | On `SavedSettingsWanted`, pass the text you stored under that key, or `None`, to `use_saved_settings`, and carry out the events it returns. On `SaveSettings`, store the text and report the result with `save_status`. |
| Online play | Optional. The menu shows it only when you have called `set_online_transport_available(true)`, a service is named, by `[Online] Service` in `mugen.cfg` or by `set_online_service`, and the crate was built from a Git checkout or dependency, so that it knows its commit. Then carry `game.online` to the address that `online_service()` returns, as [netplay-transport](../netplay-transport/) does. |

### Background work

Before a fight, the game studies each character's moves for the computer players. That takes too long for a display frame, so the fight waits until your host has run these jobs on another thread:

```rust
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use retro_mugen_game::{BackgroundJob, BackgroundResult, RetroMugenGame};

/// Call once, when the host starts.
fn start_worker() -> (Sender<BackgroundJob>, Receiver<BackgroundResult>) {
    let (job_sender, jobs) = channel::<BackgroundJob>();
    let (result_sender, results) = channel();
    thread::spawn(move || {
        for job in jobs {
            if result_sender.send(job.run()).is_err() {
                break; // The host has gone.
            }
        }
    });
    (job_sender, results)
}

/// Call every frame, before `update`.
fn carry_jobs(game: &mut RetroMugenGame, jobs: &Sender<BackgroundJob>, results: &Receiver<BackgroundResult>) {
    for result in results.try_iter() {
        game.move_catalogs.complete(result);
    }
    while let Some(job) = game.move_catalogs.take_job() {
        let tag = job.tag;
        if jobs.send(job).is_err() {
            game.move_catalogs.fail(tag, "the worker has stopped".to_string());
        }
    }
}
```

If a worker stops in the middle of a job, call `fail` with that job's tag, or the fight never starts. `job.run()` always finishes the job, even if the player has left that fight. [The engine host's worker](../retro-mugen-engine-host/src/move_catalogs.rs) goes step by step with `JobUnderWay` instead, so it can let go of such a job.

## Limits

- **No fight starts without background work.** On a platform with no threads or workers, call `game.move_catalogs.close(reason)`. The menus still run, and the game reports `HostNotSupported`.
- **File names must match exactly**, uppercase and lowercase included. Games made on Windows often need the [packer](../retro-mugen-packer/) first.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p retro-mugen-game --open`. [Public exports](src/lib.rs) · [Every event](src/events.rs) · [Every screen](src/shown_screen.rs)
- Follow a complete host, built on retro-game-engine. [Its frame loop](../retro-mugen/src/program.rs) · [Its answer to each event](../retro-mugen/src/events.rs) · [Its drawing, sound and input](../retro-mugen-engine-host/)
- Answer requests from a folder on disk. [mugen-file-system](../mugen-file-system/README.md#using-it-in-a-host)
- Learn what the files of a game are for. [How a M.U.G.E.N game fits together](https://jefersondaniel.com/retro-mugen/edit/)
- Take only the fights, or only the menus. [mugen-fight](../mugen-fight/) · [mugen-screens](../mugen-screens/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
