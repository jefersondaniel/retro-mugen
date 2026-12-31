# mugen-random

`mugen-random` draws the random numbers of a M.U.G.E.N game from a seed.
Use it to replay or rewind a fight and get the same random events again.

You supply the seed and the range of each draw. You get back a whole number or a fraction. The generator is one small `Copy` value, so you save it by copying it with the rest of your game's state. The same seed and the same draws give the same numbers on every platform. It needs no other part of the engine.

## Add the crate

Add this entry to your application's `Cargo.toml`.

```toml
[dependencies]
mugen-random = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

A M.U.G.E.N character can use `Random`, a whole number from 0 to 999, to decide what to do. This program draws that number, saves the generator, and draws twice more. Then it goes back to the saved copy and gets the same two numbers.

```rust
use mugen_random::Random;

fn main() {
    let mut random = Random::new(2026);
    assert_eq!(random.new_int(0, 999), 15);

    // Save the generator before the next two draws.
    let saved = random;
    assert_eq!(random.new_int(0, 999), 495);
    assert_eq!(random.new_int(0, 999), 856);

    // Rewind, and the draws repeat.
    random = saved;
    assert_eq!(random.new_int(0, 999), 495);
    assert_eq!(random.new_int(0, 999), 856);
}
```

## Using it in a host

Choose the seed once, when the game starts, for example from the clock. To replay a fight, keep the seed with the recorded input. In an online match, every machine must start from the same seed.

Keep the generator inside the state that you save and restore, and pass it as `&mut Random` to the code that draws. Every draw moves it on, including `new_int` with a range of one number, so one extra draw changes all that follow. Give a separate generator to anything that isn't part of the fight, such as a menu effect.

- `new_int(minimum, maximum)` includes both ends.
- `new_float(minimum, maximum)` gives an `f64` between the two.
- `random()` gives the generator's own number, from 1 to 2,147,483,646.
- `fold` passes the generator's state to your hash function, for a checksum that compares two copies of a game.

## Limits

- Don't use it for passwords, tokens or anything else that must be hard to guess. One number from `random()` is enough to work out all that follow.
- `new_int` can miss the top of a range of more than about 46,000 numbers. For example, `new_int(0, 999_999)` never gives more than 999,759.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-random --open`. [Public exports](src/lib.rs)
- Read how character files use the number. [`Random` trigger](https://jefersondaniel.com/retro-mugen/reference/triggers/random/)
- See the fight state that holds this generator, or find another part of the engine. [mugen-fight](../mugen-fight/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. The arithmetic follows Ikemen-GO. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
