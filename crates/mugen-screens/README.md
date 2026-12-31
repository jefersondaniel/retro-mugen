# mugen-screens

`mugen-screens` reads a M.U.G.E.N screenpack and runs its menus, from the title screen to the results after a fight.
Use it to show a game's own title menu and learn which item the player chose.

A screenpack, also called a *motif*, is the set of files that gives a game's menus their look. You supply the text of its main file, `system.def`, and the buttons held on each tick. The crate tracks the cursor, fades and backgrounds, and returns events. Your program loads the pictures, fonts and sounds, draws the screen and carries out the events.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses `mugen-text` to read the file and `mugen-input` to describe the buttons.

```toml
[dependencies]
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-screens = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This `system.def` renames the first two items of the title menu and turns off the fades. The program presses Down, then A, and gets the chosen item back.

```rust
use mugen_input::{ButtonSet, PlayerButton, TickInput};
use mugen_screens::{MainMenuOption, MotifFile, TitleScreenEvent, TitleScreenState};
use mugen_text::TextFile;

const SYSTEM_DEFINITION: &str = r#"
[Title Info]
fadein.time = 0
fadeout.time = 0
menu.itemname.arcade = "STORY"
menu.itemname.versus = "TWO PLAYERS"
"#;

fn main() {
    let text = TextFile::parse(SYSTEM_DEFINITION);
    let motif = MotifFile::from_text("data/system.def", &text, "en");
    let items = &motif.title.menu.items;
    let mut title = TitleScreenState::new(&motif.title, &motif.title_background, MainMenuOption::Arcade);
    assert_eq!(items[title.selected].name, "STORY");

    // The first player holds one button on each tick. The second player holds none.
    let mut input = TickInput::default();
    let mut tick = |title: &mut TitleScreenState, button| {
        input = input.next([ButtonSet::EMPTY.with(button), ButtonSet::EMPTY], false);
        title.tick(&motif.title, &motif.title_background, &motif.animations, &input)
    };

    tick(&mut title, PlayerButton::Down);
    assert_eq!(items[title.selected].name, "TWO PLAYERS");

    let events = tick(&mut title, PlayerButton::A);
    assert!(events.contains(&TitleScreenEvent::Chosen(MainMenuOption::Versus)));

    // With no fade-out, the screen ends on the next tick.
    let events = tick(&mut title, PlayerButton::A);
    assert_eq!(events, [TitleScreenEvent::Finished { item: MainMenuOption::Versus, player: 0 }]);
}
```

The first two calls also return a `PlaySound` event each, for the cursor's move and choice sounds.

## Using it in a host

**When the game loads,** read `system.def` once and keep the `MotifFile`. Its `files` field holds the names of the sprite, sound and font files as the screenpack writes them. `file_candidates` and `font_candidates` give the paths to try for each name, in order. The menu lists every item the screenpack doesn't hide, so remove those your game doesn't offer, such as `Online`, from `title.menu.items`.

**On each tick,** call the current screen's `tick`. Menus run at 60 ticks a second. For the title screen, handle its events this way:

| Event | What your host does |
|---|---|
| `PlaySound` | Play that sound from the screenpack's sound file. |
| `Chosen` | Start loading what the item leads to, while the title fades out. |
| `Finished` | Leave the title for the next screen. For `Exit`, quit the game. |

**On each frame,** draw from the state. `menu_look`, `item_position`, `box_cursor_look` and `fade` say what the title shows, and its `background` field holds the moving background. F1 opens a box of text over the menu. `shows_information_box` says when to draw it.

The other screens also pair a definition with a running state. `SelectScreenState` needs the characters and stages from `select.def` too, as `SelectData`, and finishes with the `GameParameters` of the match. Your host decides which screen comes next. [retro-mugen-game](../retro-mugen-game/) already does that for a whole game.

## Limits

This crate doesn't read `fight.def`, the screenpack's other main file. The life bars, timer and round announcements shown during a fight are in [mugen-fight](../mugen-fight/).

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-screens --open`. [Public exports](src/lib.rs)
- Look up what a screenpack can set. [Title screen](https://jefersondaniel.com/retro-mugen/reference/screenpacks/title-screen/) · [All screens](https://jefersondaniel.com/retro-mugen/reference/screenpacks/)
- Load the files a screenpack names. [mugen-sprites](../mugen-sprites/) · [mugen-fonts](../mugen-fonts/) · [mugen-sounds](../mugen-sounds/)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
