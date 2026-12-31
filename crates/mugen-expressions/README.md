# mugen-expressions

`mugen-expressions` reads and evaluates the conditions and calculations in M.U.G.E.N character states.
Use it to check a condition against a player, such as whether the player has spent three ticks in the current state.

You supply the expression as text. To evaluate it, you also supply the player values by implementing the `TriggerSource` trait. You can use the parser on its own in a tool that inspects character files.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-expressions = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A state is what the character is doing, such as standing or punching. `Time` counts the ticks, or simulation steps, since the player entered it. This program checks `Time >= 3` twice against the same player. The condition is false at two ticks and true at three.

```rust
use mugen_expressions::{
    cell, parse_expression, ExpressionError, Machine, Names, PlayerIndex, ProgramBuilder,
    Redirection, StoredValue, Trigger, TriggerSource, Value,
};

struct PlayerState {
    facts: [i32; cell::FACT_COUNT],
}

fn main() -> Result<(), ExpressionError> {
    let mut names = Names::default();
    let condition = parse_expression("Time >= 3", &mut names)?;
    let mut builder = ProgramBuilder::new();
    let expression = builder.add_expression(&condition)?;
    let program = builder.build(&names);

    const PLAYER: PlayerIndex = 0;
    let mut player = PlayerState { facts: [0; cell::FACT_COUNT] };
    let mut machine = Machine::new();

    player.facts[cell::TIME] = 2;
    assert_eq!(machine.evaluate(&program, expression, PLAYER, &mut player), Value::FALSE);

    player.facts[cell::TIME] = 3;
    assert_eq!(machine.evaluate(&program, expression, PLAYER, &mut player), Value::TRUE);
    Ok(())
}

// This source models one player. Time is one of the integer facts in cells().
impl TriggerSource for PlayerState {
    fn cells(&self, _: PlayerIndex) -> &[i32] {
        &self.facts
    }

    fn read(&mut self, _: PlayerIndex, _: &Trigger, _: Value) -> StoredValue {
        StoredValue::Bottom
    }

    fn text_matches(&self, _: PlayerIndex, _: &Trigger, _: &str) -> bool {
        false
    }

    fn opponent(&self, _: PlayerIndex) -> Option<PlayerIndex> {
        None
    }

    fn redirect(&self, _: PlayerIndex, _: Redirection, _: Option<i32>) -> Option<PlayerIndex> {
        None
    }

    fn scale(&self, _: PlayerIndex) -> f64 {
        1.0
    }

    fn set_variable(&mut self, _: PlayerIndex, _: usize, _: i32) {
        unreachable!("this condition only reads Time")
    }

    fn set_float_variable(&mut self, _: PlayerIndex, _: usize, _: f32) {
        unreachable!("this condition only reads Time")
    }
}
```

## Using it in a host

Parse a character's expressions at load time, all with the same `Names`, and pass that `Names` to `build`. An expression such as `Command = "fireball"` asks whether the player has just entered a button motion. Those motions are named in the character's `.cmd` file. Give the names to `Names::new` before you parse, because an unknown command is an error. Keep the program and its expression IDs together.

An `ExpressionError` has a message and the byte position where reading stopped. For an unknown name, that is just after the name.

Keep one `Machine`. On a tick, give `evaluate` the index of the player whose code is running. The example's `TriggerSource` answers only `Time`. In a real fight:

- `cells` returns the integers read most often. The [`cell`](src/cell.rs) module gives their order: facts such as `TIME`, then the player's variables, then the ticks each command stays active, in the order of `Names::commands`. A missing cell reads as 0.
- `read` answers the other triggers, such as position and velocity. Answer lengths in your fight's units: the machine converts them. Return `StoredValue::Bottom` when there is no answer.
- `text_matches` answers comparisons with a text, such as `Name != "Ryu"`. Apply the `!=` yourself: the trigger's `negated` field tells you.
- `opponent` and `redirect` find other players. If players have different command lists, implement `redirected_command` too.
- `scale` returns how many of your fight's units one unit of the character's coordinates is worth: the game's width divided by the character's `localcoord` width. The machine divides the lengths from `read` by it.
- `set_variable` and `set_float_variable` store what an expression assigns with `:=`. Write a `set_variable` value to the player's cells, where `Var` reads it.

`Value::Bottom` is the result of a failed calculation or lookup, such as a division by zero or a question about a player who isn't there. `Value::is_true` treats it as false. Comparisons with `=`, `<` and `>` count it as 0, so `1/0 = 0` is true.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-expressions --open`. [Public exports](src/lib.rs)
- Read how conditions are written in character files. [Expression reference](https://jefersondaniel.com/retro-mugen/reference/expressions/)
- See how to load whole character states, or find another part of the engine. [mugen-states](../mugen-states/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
