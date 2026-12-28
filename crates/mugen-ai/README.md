# mugen-ai

`mugen-ai` presses the buttons of a computer player in a M.U.G.E.N fight.
Use it to give a match an opponent that plays any character at eight difficulty levels, with no script written for that character.

On each tick you describe what the screen shows in a `Sight`, and the computer player returns the buttons it holds. If you run the match with [mugen-fight](../mugen-fight/), `ComputerSeats` builds the `Sight` for you. The computer player also needs a `MoveCatalog` from [mugen-characters](../mugen-characters/), the list of moves the character's buttons can make.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses the catalog and button types of the other two crates.

```toml
[dependencies]
mugen-ai = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-characters = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This program needs no game files. The opponent stands still, 200 units away. The catalog is empty, so the computer player can only walk, jump and guard. The program moves it from side to side with the buttons it holds. In two seconds (120 ticks) it closes in on its opponent. It starts forward only after 15 ticks, because a level 8 player sees its opponent a quarter of a second late.

```rust
use mugen_ai::{
    BodySight, BriefedCatalog, CharacterBrief, ComputerPlayer, EnemyBody, EnemyIdentity,
    EnemySight, OwnSight, OwnSpeeds, Policy, Sight, Spot, ENEMIES_SEEN, HIGHEST_LEVEL,
};
use mugen_characters::MoveCatalog;
use mugen_input::{ButtonSet, PlayerButton};

const OPPONENT_X: i32 = 200;
const OPPONENT: EnemyIdentity = EnemyIdentity::new(1, 0);

fn main() {
    let moves = MoveCatalog::empty();
    let brief = CharacterBrief::of(&moves);
    let character = BriefedCatalog::new(&moves, &brief);
    let seed = 1;
    let mut computer = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);

    let mut x = 0;
    for _ in 0..120 {
        let held = computer.step(&sight(x), character, [character; ENEMIES_SEEN], true);
        // Right means forward and Left means back, whichever way the character faces.
        if held.contains(PlayerButton::Right) {
            x += 2;
        } else if held.contains(PlayerButton::Left) {
            x -= 2;
        }
    }
    assert!((OPPONENT_X - x).abs() < 50, "it came close to its opponent, to {x}");

    // Between rounds, pass `false`: it watches and holds nothing.
    let held = computer.step(&sight(x), character, [character; ENEMIES_SEEN], false);
    assert_eq!(held, ButtonSet::EMPTY);
}

/// What the screen shows with the computer's character at `x`.
fn sight(x: i32) -> Sight {
    let opponent = BodySight {
        spot: Spot { x: OPPONENT_X, y: 0 },
        facing_left: true,
        ..BodySight::default()
    };
    Sight {
        me: OwnSight {
            body: BodySight { spot: Spot { x, y: 0 }, ..BodySight::default() },
            // Sixteenths of a unit per tick.
            speeds: OwnSpeeds { walk_forward: 32, walk_back: 32, jump_forward: 40 },
            control: true,
            life_maximum: 1000,
            ..OwnSight::default()
        },
        enemies: [
            Some(EnemySight {
                identity: OPPONENT,
                shown: EnemyBody { body: opponent, ..EnemyBody::default() },
                life_maximum: 1000,
                ..EnemySight::default()
            }),
            None,
        ],
        faced: OPPONENT,
        left_edge: -300,
        right_edge: 300,
        ..Sight::default()
    }
}
```

## Using it in a host

In a one-against-one `mugen-fight` match, choose who the computer plays with `FightData::with_ai_levels([0, 4])`: level 0 is a person, and 1 to 8 is the computer. Then keep the seats and briefs beside the fight. This code also needs `mugen-fight` in your `Cargo.toml`.

```rust
use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_fight::{FightData, FightState, PERSON_COUNT};
use mugen_input::ButtonSet;

/// Once, when the match starts.
fn seat_computers(fight: &FightState, data: &FightData) -> (ComputerSeats, CharacterBriefs) {
    let computers = ComputerSeats::for_state(fight, data, Policy::Adaptive);
    (computers, CharacterBriefs::of_fight(data))
}

/// On every tick, with the buttons people hold.
fn tick(
    fight: &mut FightState,
    data: &FightData,
    people: [ButtonSet; PERSON_COUNT],
    computers: &mut ComputerSeats,
    briefs: &CharacterBriefs,
) {
    fight.tick_with(data, people, &mut computers.lent(briefs));
}
```

- **Before the match**, call `CharacterData::catalog_moves`, or the computer has no attacks to choose from. Then `rehearse_moves` tries each move in a private fight and records its real timing and reach. It does all the work in one call, which suits a tool. A game can spread most of it over several calls with `Rehearsal::advance`. Prepare the briefs after both.
- **For rollback**, save and restore `ComputerSeats` together with `FightState`.
- **For the next match**, pass `habits_of_people()` from the old seats to `knowing_people_of` on the new ones. The computer then remembers how a person played that character.

## Limits

- It never runs the AI code in a character's own files.
- It reacts late on purpose: 30 ticks at level 1, 15 at level 8. A faster attack can't be blocked on sight.
- It doesn't simulate the fight ahead or search for combos. [What it doesn't do yet](computer-players.md#what-it-doesnt-do-yet)

## Further reading

- Learn how it sees, decides and learns, and how to measure its strength. [How the computer players work](computer-players.md)
- Compare every number of [the eight levels](computer-players.md#the-eight-levels), or see [what is fair and what isn't](computer-players.md#what-is-fair-and-what-isnt).
- Open the Rust API from the checkout with `cargo doc -p mugen-ai --open`. [Public exports](src/lib.rs)
- Change the difficulty as a player. [Computer players](https://jefersondaniel.com/retro-mugen/reference/game-files/computer-players/)
- Find another part of the engine. [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
