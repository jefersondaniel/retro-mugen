# mugen-states

`mugen-states` reads the state files of a M.U.G.E.N character and compiles them for a fight to run.
Use it to load a character's moves, or to list what each move does without running a fight.

You supply each file as a `TextFile` from `mugen-text`, and the character's button commands as a `CommandList` from `mugen-commands`. You get a `CharacterStates`, which holds the states and their compiled conditions and doesn't change during a fight. This crate doesn't run the states. [mugen-fight](../mugen-fight/) does, or your own code can.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses all three crates.

```toml
[dependencies]
mugen-states = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-commands = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A character is always in one numbered state, such as standing or punching. A `[Statedef]` section starts a state. Each `[State]` section after it is a *controller*: an action, and the triggers that say when it happens. `Time` counts ticks since the character entered the state.

This punch hits for 30 damage at tick 3 and returns to state 0, standing, at tick 20. The program compiles it, finds it by number, then reads those facts back.

```rust
use mugen_commands::CommandList;
use mugen_states::{StateError, StateFileCursor, StatesBuilder, Timing};
use mugen_text::TextFile;

const PUNCH: &str = "
[Statedef 200]
type = S
movetype = A

[State 200, Hit]
type = HitDef
trigger1 = Time = 3
attr = S, NA
damage = 30

[State 200, End]
type = ChangeState
trigger1 = Time = 20
value = 0
";

fn main() -> Result<(), StateError> {
    // No trigger here asks for a button command, so the list can be empty.
    let mut builder = StatesBuilder::new(&CommandList::default());
    // The second argument isn't used. Pass true.
    let mut file = StateFileCursor::new(TextFile::parse(PUNCH), true);
    // Each call compiles about 400 lines. It returns true at the end of the file.
    while !builder.advance(&mut file, 400)? {}
    assert!(builder.problems().is_empty());

    let mut states = builder.finish();
    let index = states.index_of(200).expect("the file defines state 200");
    assert!(states.state(index).can_hit);
    assert_eq!(states.index_of(201), None);

    let analysis = states.take_move_analysis();
    let punch = analysis.state(200).expect("the file defines state 200");
    assert_eq!(punch.hits[0].when, Timing::AtTime(3));
    assert_eq!(punch.hits[0].damage, Some(30));
    assert_eq!(punch.exits[0].when, Timing::AtTime(20));
    assert_eq!(punch.exits[0].destination, Some(0));
    Ok(())
}
```

The move analysis comes from the text alone. A value that depends on the fight, such as damage read from a variable, is `None`.

## Using it in a host

**Loading.** Build the `CommandList` from the character's `.cmd` file with `CommandList::from_text`. A controller that asks for a command missing from the list is left out. Then pass every file to the same `StatesBuilder`: the character's state files, the `.cmd` file, which usually holds state -1, and last the common states, such as walking, that characters share. The first definition of a state number wins, so a character's own state replaces the common one. To keep your frame rate while loading, call `advance` once per frame instead of in a loop.

**Problems.** A controller or `[Statedef]` parameter that can't be read is left out, and the rest still loads. Log `StatesBuilder::problems` before you call `finish`. An `Err` from `advance` means that the character's states can't be compiled.

**Running.** `mugen-fight` takes the `CharacterStates` as part of a `CharacterData` from [mugen-characters](../mugen-characters/). To run states yourself, pass `CharacterStates::program` and a cursor from `StateDefinition::program.start()` to `Machine::next_firing` in [mugen-expressions](../mugen-expressions/). It returns the number of the next controller whose triggers pass. Look it up with `CharacterStates::controller` and carry out its `ControllerKind`. On each tick, run the states in `CharacterStates::negative_states` before the current one. Your `TriggerSource` needs `CharacterStates::cell_count` cells for each player.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-states --open`. [Public exports](src/lib.rs)
- Read how states and controllers are written. [States reference](https://jefersondaniel.com/retro-mugen/reference/characters/states/)
- Read a character's button commands, or find another part of the engine. [mugen-commands](../mugen-commands/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
