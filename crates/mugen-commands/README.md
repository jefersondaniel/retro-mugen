# mugen-commands

`mugen-commands` reads a M.U.G.E.N character's `.cmd` file and recognizes its button motions as a player enters them.
Use it to tell on which tick a player finished a quarter circle and a punch.

You supply the text of the `.cmd` file, and on each tick (one simulation step) the buttons the player holds. You get back how many more ticks each command stays true. The crate doesn't read a keyboard or controller, and it doesn't start the move: your code decides what a command does.

## Add the crate

Add these entries to your application's `Cargo.toml`. `mugen-text` splits the file into sections, and `mugen-input` has the button types.

```toml
[dependencies]
mugen-commands = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This file gives the name `fireball` to one motion: let go of down (`~D`), then press down-forward, forward and X. The program holds the buttons of that motion tick by tick. The command becomes true on the tick X is pressed, and lasts one tick.

```rust
use mugen_commands::{CommandList, CommandState};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::{TextFile, NO_LANGUAGE};

const COMMAND_FILE: &str = "
[Command]
name = \"fireball\"
command = ~D, DF, F, x
time = 15
buffer.time = 1
";

fn main() {
    let list = CommandList::from_text(&TextFile::parse(COMMAND_FILE), NO_LANGUAGE);
    let mut state = CommandState::new(&list);
    // The ticks each name stays true, in the order of list.names().
    let mut active = vec![0; list.names().len()];

    // Right means forward, whichever way the character faces.
    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
    let held_on_each_tick =
        [down, down.union(forward), forward, forward.with(PlayerButton::X), forward];

    let mut fireball = Vec::new();
    for (tick, held) in (0..).zip(held_on_each_tick) {
        // Some(0) is an ordinary tick, on which the time left counts down.
        state.update(&list, held, tick, Some(0), &mut active);
        fireball.push(active[0]);
    }

    assert_eq!(list.names(), ["fireball"]);
    assert_eq!(fireball, [0, 0, 0, 1, 0]);
}
```

`NO_LANGUAGE` reads the plain sections. Pass a language such as `"en"` to read `[en.Defaults]` and `[en.Remap]` in place of `[Defaults]` and `[Remap]` where the file has them. The commands are the same in every language.

## Using it in a host

Read the `CommandList` once, when the character loads. Keep a `CommandState` and an `active` slice for each player, and save both if your game rewinds. The slice needs one number for each of `list.names()`.

On each tick:

1. Turn screen directions into forward and back with `ButtonSet::relative_to_facing`. It takes whether the character faces left.
2. Call `CommandState::update` with a tick number one higher than the last. Pass `None` in place of `Some(0)` while a hit freezes the player: presses still count, and commands that are true stay true.
3. Start a move when its command's number in `active` is above zero.

`CommandList::from_text` skips a command it can't read and reports no error. Its name stays in `names()` but never becomes true, unless another command with that name can be read.

Two other entry points answer different needs:

- `PlayerCommands` follows several characters' lists for one player. A fight needs this because a thrown player can run the thrower's states, which read the thrower's commands.
- `CommandList::input_recipe` works the other way: it returns the buttons to hold, tick by tick, to make a command true. A training mode or a computer player can use it.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-commands --open`. [Public exports](src/lib.rs)
- Read how to write motions, charge moves and timing in a `.cmd` file. [Command reference](https://jefersondaniel.com/retro-mugen/reference/characters/commands/)
- Collect the held buttons from your devices, or load the states that check these commands. [mugen-input](../mugen-input/) · [mugen-states](../mugen-states/)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
