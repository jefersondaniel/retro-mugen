# mugen-config

`mugen-config` reads a M.U.G.E.N game's settings from its configuration file, `data/mugen.cfg`.
Use it to find out what a game asks for before you start it, such as its size, volumes, difficulty and each player's keys.

You supply the file's text through `TextFile` from `mugen-text`. You get back a `Config` in which every setting has a value: the one the file writes, or a default. The crate doesn't open files or apply the settings to a window or a speaker.

## Add the crate

Add these entries to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-config = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This file writes only the game's width and the music volume. The program reads both, then checks two settings the file leaves out.

```rust
use mugen_config::{Config, DEFAULT_GAME_SIZE};
use mugen_text::TextFile;

fn main() {
    let file = TextFile::parse(
        "[Config]
         GameWidth = 640
         [Sound]
         BGMVolume = 50",
    );
    let config = Config::from_text(&file);

    // Written in the file.
    assert_eq!(config.game_size.width, 640);
    assert_eq!(config.volumes.music, 50);

    // Not in the file, so these are the defaults.
    assert_eq!(config.game_size.height, DEFAULT_GAME_SIZE.height); // 720
    assert_eq!(config.difficulty, 4);
}
```

A single number left blank, or written with no digits (`GameWidth = wide`), also reads as its default. Reading never fails, so `Config` can't tell you that a key was missing or misspelled.

## Using it in a host

Read the file's bytes from `CONFIG_PATH` in the game's folder and pass them to `TextFile::from_bytes`. Keep the `Config` while the game runs. Then apply the parts your host owns:

- **Sound:** multiply effects by `config.volumes.sound_gain()` and music by `config.volumes.music_gain()`. Both run from 0.0 to 1.0 and include the master volume.
- **Input:** `config.controls` has the keys and gamepad inputs of both players, as `mugen-input` types.
- **Fight speed:** `GameSettings::fight_ticks_per_second` gives the number of simulation steps per second.
- **Size:** width and height fall back separately, so the example's game reads as 640 × 720. retro-mugen uses the width and takes the height from the proportions of the *screenpack*, the game's menu artwork.

### Save what the player changes

`GameSettings` holds the settings an options menu can change. Start it from the `Config`, and save it as text in your own storage. `mugen.cfg` stays as it was.

```rust
use mugen_config::{Config, GameSettings, SavedSettingsError, SettingsKey};
use mugen_text::TextFile;

fn main() -> Result<(), SavedSettingsError> {
    let bytes = b"[Options]\nDifficulty = 4\nTime = 60";
    let config = Config::from_text(&TextFile::from_bytes(bytes));
    let from_file = GameSettings::from_config(&config);

    // The player picks a harder computer opponent.
    let mut settings = from_file.clone();
    settings.difficulty = 7;
    let key = SettingsKey::of_config(bytes); // the name to store the text under
    let text = settings.saved_text();

    // The next time the game starts:
    assert_eq!(SettingsKey::of_config(bytes), key);
    let restored = from_file.read_saved(&text)?;
    assert_eq!(restored.difficulty, 7);
    assert_eq!(restored.round_time, 60);
    Ok(())
}
```

The key is a hash of the file's bytes. Games with different files keep their settings apart, and editing `mugen.cfg` starts again from the file. `read_saved` returns an error when the text has no version or one this crate doesn't know. In that case, keep using the settings from the file.

## Limits

`Config` holds the settings retro-mugen uses, not every key in `mugen.cfg`. To read another key, look it up in the same `TextFile`. The crate can't write a `mugen.cfg`. The [settings page](https://jefersondaniel.com/retro-mugen/reference/game-files/mugen-cfg/#not-read) lists the keys it leaves out.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-config --open`. [Public exports](src/lib.rs)
- Look up each setting, its default and its range. [Game settings (mugen.cfg)](https://jefersondaniel.com/retro-mugen/reference/game-files/mugen-cfg/)
- Read other keys from the file, or connect the controls to a keyboard and gamepad. [mugen-text](../mugen-text/) · [mugen-input](../mugen-input/)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
