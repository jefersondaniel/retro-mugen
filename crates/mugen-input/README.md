# mugen-input

`mugen-input` turns the buttons held on a display frame into the presses and releases of one game tick.
Use it to bind keys and gamepad buttons to a fighting game's controls, and to keep a quick tap from being lost between ticks.

Your host reads the keyboard and gamepads and says which buttons each of the two players holds. The crate gives back plain values and never opens a device, so it works with any window or input library.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A *tick* is one step of the game, and a *frame* is one update of the display. On a fast display, some frames run no tick. Here player 1 taps the comma key during such a frame and has let go by the next one. The next tick still sees the press, and the tick after it sees the release.

```rust
use mugen_input::{
    ButtonBindings, ButtonSet, FrameInput, InputLatch, KeyCode, PlayerButton, TickInput,
};

fn main() {
    let mut bindings = ButtonBindings::UNBOUND;
    bindings.bind(PlayerButton::A, Some(KeyCode::Comma));

    let comma_down = read_frame(&bindings, &[KeyCode::Comma]);
    let nothing_down = read_frame(&bindings, &[]);
    let mut latch = InputLatch::default();

    // This frame runs no tick, so the latch keeps its input.
    latch.carry(comma_down);

    // The next frame runs a tick. The key is already up.
    let first_tick = TickInput::default().next_frame(latch.take(nothing_down));
    assert!(first_tick.players[0].was_pressed(PlayerButton::A));

    // The tap counts once.
    let second_tick = first_tick.next_frame(latch.take(nothing_down));
    assert!(!second_tick.players[0].was_pressed(PlayerButton::A));
    assert!(second_tick.players[0].released.contains(PlayerButton::A));
}

// Your host supplies keys_down from its own keyboard events.
fn read_frame(bindings: &ButtonBindings<KeyCode>, keys_down: &[KeyCode]) -> FrameInput {
    let mut player_one = ButtonSet::EMPTY;
    for (button, key) in bindings.bound() {
        if keys_down.contains(&key) {
            player_one.insert(button);
        }
    }
    FrameInput {
        held: [player_one, ButtonSet::EMPTY],
        ..FrameInput::NONE
    }
}
```

## Using it in a host

Load the bindings once. `KeyCode::from_name` takes W3C key names such as `ArrowUp`, and `KeyCode::from_config_code` takes the key numbers in M.U.G.E.N's settings file, `mugen.cfg`. For gamepads, use `ButtonBindings<PadInput>`. To read the whole settings file or start from the default controls, use [mugen-config](../mugen-config/).

Keep one `InputLatch` and the last `TickInput`. On each frame:

1. Fill a `FrameInput`. Count a button that went down and up within the frame as held.
2. If no tick is due, pass it to `InputLatch::carry`.
3. For each tick that is due, call `InputLatch::take`, then `TickInput::next_frame` on the previous tick's input. If the frame runs more than one tick, set `first_pressed` to `None` after the first.

`FrameInput` also has fields for back, pause and other system buttons. If a gamepad button means something else in menus, set `menu_difference` and read the frame through `for_menus`.

`Left` and `Right` are screen directions. `ButtonSet::relative_to_facing` swaps them for a player who faces left, so that `Right` always means forward. To record a replay, store `ButtonSet::bits` for each player and tick.

## Limits

- Input is for two players.
- Sticks and triggers are on or off. `PadInput` has the four directions of the left stick and none for the right.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-input --open`. [Public exports](src/lib.rs)
- Look up the names and numbers of keys and gamepad buttons. [Input names](https://jefersondaniel.com/retro-mugen/reference/game-files/input-names/)
- Recognise button motions such as a fireball, see a host that fills `FrameInput` from real devices, or find another part of the engine. [mugen-commands](../mugen-commands/) · [Engine host input](../retro-mugen-engine-host/src/input.rs) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
