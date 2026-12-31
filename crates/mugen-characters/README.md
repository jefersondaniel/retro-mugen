# mugen-characters

`mugen-characters` reads the files that describe a M.U.G.E.N character.
Use it to find which sprites, animations, sounds and state files a character is made of, or to put together the data a fight needs.

You supply each text file as a `TextFile` from `mugen-text`. The crate gives back plain Rust values and the paths to look for next. It never opens a file itself, so your application decides where files come from.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses `mugen-text` to read the text.

```toml
[dependencies]
mugen-characters = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A character starts with a `.def` file. Its `[Info]` section holds the name, and its `[Files]` section names the other files. This program reads a short definition, then asks where the sprite bank (`.sff`, the character's pictures) could be.

```rust
use mugen_characters::CharacterDefinition;
use mugen_text::{TextFile, NO_LANGUAGE};

fn main() {
    let text = TextFile::parse(
        r#"
[Info]
name = "Kung Fu Man"
localcoord = 1280,720

[Files]
sprite = kfm.sff
anim = kfm.air
"#,
    );
    let definition = CharacterDefinition::from_text("chars/kfm/kfm.def", &text, NO_LANGUAGE)
        .expect("[Files] names a sprite and an animation file");

    assert_eq!(definition.name, "Kung Fu Man");
    assert_eq!(definition.local_size.width, 1280);
    assert_eq!(definition.files.animation, "kfm.air");
    assert_eq!(definition.files.sound, None);

    // Try these paths in order, from the game's root folder.
    assert_eq!(
        definition.candidates(&definition.files.sprite),
        ["chars/kfm/kfm.sff", "kfm.sff", "data/kfm.sff"]
    );
}
```

`NO_LANGUAGE` reads the plain sections. Pass a language such as `"en"` to read `[en.Info]` in place of `[Info]` where the file has it.

`localcoord` is the screen size the character was drawn for. `from_text` returns `None` when `[Files]` leaves out `sprite` or `anim`.

## Using it in a host

Pass the `.def` file's path from the game's root folder, because `candidates` starts in that file's folder. Your host opens the first candidate that exists and gives the bytes to the crate that reads that format.

| File | Read it with |
|---|---|
| Sprites (`sprite`) | [mugen-sprites](../mugen-sprites/) |
| Animations (`anim`) | [mugen-animations](../mugen-animations/) |
| Sounds (`sound`) | [mugen-sounds](../mugen-sounds/) |
| Constants (`cns`), such as life and speed | `PlayerConstants`, `CharacterSize` and `VictoryQuotes` in this crate |
| Commands (`cmd`), the button motions | [mugen-commands](../mugen-commands/) |
| States (`st`, `stcommon`), what the character does | [mugen-states](../mugen-states/) |

For a fight, pass the size, constants, animations, commands and compiled states to `CharacterData::new`. Then set its `name`, `display_name`, `author`, `version` and `quotes` fields, which `new` leaves at their defaults. Keep the result for the whole match: a fight reads it and never changes it. If you only want to show the character's animations, `CharacterData::standing` needs no constants, commands or states.

`CharacterData` starts with an empty `MoveCatalog`, the list of moves that buttons can enter. Only computer players need it. A tool can fill it with one call to `catalog_moves`. A game can make a `MoveCatalogInput` and run `MoveCatalog::build` on a background worker, so that play doesn't pause.

## Limits

`candidates` doesn't search the folder of the screenpack, the files that define a game's menus. The engine also looks there for `cns`, state files and `stcommon`. For those, use `ContentPath::CommonStates` from [mugen-file-system](../mugen-file-system/).

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-characters --open`. [Public exports](src/lib.rs)
- See every key of the `.def` file, and where the engine looks for each file. [Character definition](https://jefersondaniel.com/retro-mugen/reference/characters/def-file/) · [How characters load](https://jefersondaniel.com/retro-mugen/reference/characters/)
- Follow a complete load, from the `.def` file to `CharacterData`. [Fight example's loader](../mugen-fight/examples/support/fight_files.rs)
- Run a match with the character, or find another part of the engine. [mugen-fight](../mugen-fight/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
