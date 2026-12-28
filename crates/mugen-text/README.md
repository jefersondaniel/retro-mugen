# mugen-text

`mugen-text` reads the text files of a M.U.G.E.N game: settings, characters, stages, animations and menus.
Use it to look up a section and read its keys as numbers, switches, positions or text.

You supply the file's text or bytes, and get back its sections in file order. The format looks like INI, with `[Section]` headers, `key = value` lines and `;` comments. This crate doesn't know what a key means. If a sibling crate already reads your file, such as [mugen-animations](../mugen-animations/) for `.air`, start there.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A game keeps its settings in `data/mugen.cfg`. This program reads the game's width from a short version of that file. The height isn't written, so the program's own default stays.

```rust
use mugen_text::{TextFile, ValueSource};

const SETTINGS: &str = "
; The size of the game's picture.
[Config]
GameWidth = 960 ; in pixels
";

fn main() {
    let file = TextFile::parse(SETTINGS);
    let config = file.section("Config").expect("SETTINGS has a [Config] section");

    assert_eq!(config.get::<i32>("GameWidth"), Some(960));
    assert_eq!(config.get::<i32>("GameHeight"), None);
    assert_eq!(config.get_or("GameHeight", 720), 720);
}
```

`get` and `get_or` come from the `ValueSource` trait, so import it with `TextFile`. Section names and keys match in any letter case.

## Using it in a host

Your host reads the file and passes its bytes to `TextFile::from_bytes`. Read the values into your own types when the file loads: each lookup searches the section's lines again.

| To read | Use |
|---|---|
| A section that may be missing | `file.section_or_empty("Config")`, where every key is missing |
| Numbered sections, such as `[Begin Action 200]` | `file.numbered_sections("Begin Action")` |
| A file name, where a blank value means no file | `section.text("spr")` |
| Quoted text with codes such as `\n` | `section.string("text")` |
| Keys with a shared prefix, such as `layer0.anim` | `section.key_group("layer0")`, then `get("anim")` |
| Lines without `=`, such as animation frames | `section.lines()` |
| A key your program can't do without | `section.get_or_fail::<i32>("anim")`, whose error names the key, the section and its line |
| A type of your own | Implement `FromValue`, then call `get` |

`get` also reads `Vec2`, `IVec2` and `Size`. To name those types, add [mugen-geometry](../mugen-geometry/) to your dependencies.

## Limits

- Parsing never fails. Lines outside a valid section are dropped without a report.
- Numbers are read leniently, as game files need: `10abc` is 10, and `loud` is 0. To treat `loud` as missing, call `integer` or `float` instead of `get`.
- Text must be UTF-8. In other encodings, `from_bytes` replaces the bytes it can't read with `�`.
- The crate only reads. It has no writer, and it doesn't keep comments.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-text --open`. [Public exports](src/lib.rs)
- Learn every rule of the format, including language sections and quoted values. [File syntax](https://jefersondaniel.com/retro-mugen/reference/game-files/file-syntax/)
- Read a whole `mugen.cfg` with its defaults, or find another part of the engine. [mugen-config](../mugen-config/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
