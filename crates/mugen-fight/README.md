# mugen-fight

`mugen-fight` runs a M.U.G.E.N match one tick at a time, from the buttons the players hold.
Use it to put two characters on a stage and find out, after each tick, where they are, who was hit and who won.

You supply the characters, the stage and the fight screen (the life bars and the round's timings), already read by the sibling crates. You also decide when a tick passes. The crate gives back plain values that say what to draw and which sounds to play. It opens no files, draws nothing and plays nothing.

## Add the crate

Add these entries to your application's `Cargo.toml`. The example uses all of them, because it builds a whole character from text.

```toml
[dependencies]
mugen-fight = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-animations = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-characters = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-commands = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-geometry = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-input = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-random = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-stages = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-states = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
mugen-text = { git = "https://github.com/jefersondaniel/retro-mugen.git" }
```

## First example

This program fights a character against a copy of itself. The first player presses X, the punch lands, and the second player loses 50 of 1000 life. It needs no game files: the character and the stage are the short texts at the end.

```rust
use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_fight::{FightData, FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::{TextFile, NO_LANGUAGE};

const GAME_SIZE: Size = Size::new(320, 240);

fn main() {
    // What you load and keep. The match never changes it.
    let stage = StageDefinition::from_text("stages/room.def", &TextFile::parse(STAGE), NO_LANGUAGE);
    let fight_screen = FightScreenDefinition::from_text("data/fight.def", &TextFile::default());
    let boxer = read_character();
    let data = FightData::versus(&stage, &fight_screen, [&boxer, &boxer], GAME_SIZE);

    // What changes: one value for the whole match.
    let seed = 1;
    let round_time = 99; // where the timer starts
    let mut fight = FightState::new(data, Random::new(seed), round_time);

    // The round is announced first. Players can act once they have control.
    let nothing = [ButtonSet::EMPTY; 2];
    while !fight.players[0].has_control() {
        fight.tick(&data, nothing);
    }
    assert_eq!(fight.players[1].life(), 1000);

    let first_player_punches = [ButtonSet::EMPTY.with(PlayerButton::X), ButtonSet::EMPTY];
    fight.tick(&data, first_player_punches);

    assert_eq!(fight.players[0].state_number(), 200); // the punch
    assert_eq!(fight.players[1].state_number(), 5000); // being hit
    assert_eq!(fight.sounds.len(), 1); // the punch's hitsound, for you to play

    fight.tick(&data, nothing); // the life goes on the next tick
    assert_eq!(fight.players[1].life(), 950);
}

fn read_character() -> CharacterData {
    let constants = TextFile::parse("[Data]\nlife = 1000");
    let commands = CommandList::from_text(&TextFile::parse(COMMANDS), NO_LANGUAGE);
    let mut states = StatesBuilder::new(&commands);
    // The second argument isn't used. Pass true.
    let mut state_file = StateFileCursor::new(TextFile::parse(STATES), true);
    states.advance(&mut state_file, usize::MAX).expect("the states are well formed");
    CharacterData::new(
        GAME_SIZE, // the screen size the character was drawn for
        CharacterSize::from_text(&constants, NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_SIZE.width, NO_LANGUAGE).expect("known constants"),
        AnimationFile::from_text(&TextFile::parse(ANIMATIONS)),
        commands,
        states.finish(),
        GAME_SIZE.width,
    )
    .expect("the character has an animation")
}

const STAGE: &str = "
[PlayerInfo]
p1startx = -20
p2startx = 20

[StageInfo]
zoffset = 200 ; how far down the screen the floor is
";

const COMMANDS: &str = "
[Command]
name = \"punch\"
command = x
";

// State -1 runs on every tick, 0 is standing and 200 is the punch.
const STATES: &str = "
[Statedef -1]
[State -1, Punch]
type = ChangeState
trigger1 = command = \"punch\" && ctrl
value = 200

[Statedef 0]
type = S
anim = 0

[Statedef 200]
type = S
movetype = A
anim = 200
ctrl = 0
[State 200, Hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 50
hitsound = 5, 0
[State 200, End]
type = ChangeState
trigger1 = AnimTime = 0
value = 0
ctrl = 1
";

// Clsn2 boxes can be hit. Clsn1 boxes hit.
const ANIMATIONS: &str = "
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10,-60, 10,0
0,0, 0,0, -1

[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10,-60, 10,0
Clsn1: 1
 Clsn1[0] = 0,-50, 50,-40
200,0, 0,0, 10
";
```

## Using it in a host

**When a match loads**, read the files and keep the `StageDefinition`, the `FightScreenDefinition` and each `CharacterData` for the whole match. `FightData` only borrows them, so store the definitions and build the same `FightData` whenever you tick or draw. That is cheap. [`fight_files.rs`](examples/support/fight_files.rs) shows how to load a character from a game folder.

**To start**, create a `FightState`. To change settings such as the life percentage or training mode, call `with_rules` before the first tick.

**On each tick**, call `tick` with what each person holds. Left and right are the directions on the screen, whichever way the player faces. A fight normally runs at 60 ticks per second, and your host keeps that time. When a round ends, the next one starts in the same `FightState`. The match is over when `score.is_over()` returns true, and `score.winner` holds the winning side, 0 or 1, or `None` after a draw.

**After each tick**, play its sounds before you run another, because every tick replaces the lists. If `stops_sounds` is true, stop everything. Then carry out `sound_stops`, and after them `sounds` and `sound_pans`, together in their `order`. `FightSound::file` says which sound file to use. `rumbles` lists the gamepad vibrations.

**When you draw**, read the state:

| To show | Read |
|---|---|
| Fighters and the helpers they create | `players.players_in_use()`, and a `PlayerLook` for each |
| Projectiles, hit sparks and other effects | each player's `projectiles`, then `explods`, `game_animations` and `after_images` |
| Stage | `background` and `background_camera`, with [mugen-backgrounds](../mugen-backgrounds/) |
| Your own bars and timer | `life`, `life_maximum` and `power` of each player, and `data.fight_screen.time.count(fight.round.time_left)` |
| The bars and messages of `fight.def` | `fight_screen` and `announcements` |
| The fade between rounds | `round.darkness()`, from 0 to 1 for black |

`PlayerLook` turns a player into a sprite number and its place in a picture of the game's size, `GAME_SIZE` in the example. Scale that picture to your window. This function goes through the fighters. Draw those with a higher `sprite_priority` over the others.

```rust
use mugen_fight::{FightData, FightState, Player, PlayerLook};

fn draw_fighters(fight: &FightState, data: &FightData, mut draw: impl FnMut(&Player, PlayerLook)) {
    let view = fight.camera_view(data);
    for player in fight.players.players_in_use().filter(|player| player.is_visible()) {
        let character = &data.characters[player.character];
        let animation_owner = &data.characters[player.animation_owner];
        let look = PlayerLook::new(player, character, animation_owner, data.stage, &view, &data.player_space);
        // Find look.sprite in the sprite file of player.character.
        // look.body has its position, scale, flip, angle and blending.
        draw(player, look);
    }
}
```

**For rollback**, which goes back and replays ticks when a late input arrives online, save the match with `clone_from` over an older copy. The same data, seed and buttons give the same match. `digest` returns a hash that two machines can compare. A replayed tick asks for its sounds again, so remember which ones you already played.

## Limits

- The crate has no built-in states. A character's walking, jumping and reactions to hits come from its state files, usually from the common states file that `stcommon` names in its `.def`. A player sent to a state that is missing stays there and runs nothing.
- `tick` holds no buttons for computer players. Pass a `ButtonSource` to `tick_with`, such as the one in [mugen-ai](../mugen-ai/).
- `FightScreenDefinition::from_text` doesn't read the hit sparks. Read the `fightfx.air` file and put its `AnimationFile` in `effects`. Also set `local_width` to the width in the `localcoord` of the game's `system.def`, if it isn't 320.

## Further reading

- Open the Rust API from the checkout with `cargo doc -p mugen-fight --open`. [Public exports](src/lib.rs)
- Learn what goes in the files. [Characters](https://jefersondaniel.com/retro-mugen/reference/characters/) · [Stages](https://jefersondaniel.com/retro-mugen/reference/stages/) · [Fight screen](https://jefersondaniel.com/retro-mugen/reference/fight-screen/)
- See a host draw everything in a fight. [Fight sprites in retro-mugen-engine-host](../retro-mugen-engine-host/src/views/fight_sprites_view.rs)
- Run the whole game, menus included, or find another part of the engine. [retro-mugen-game](../retro-mugen-game/) · [Workspace crate map](../../CONTRIBUTING.md#explore-the-code)
- Check the terms for reuse. [MIT licence](../../LICENSE) · [Third-party notices](../../THIRD-PARTY-NOTICES.md)
