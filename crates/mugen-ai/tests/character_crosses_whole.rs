//! A character crosses to a background worker whole. Where a worker has a memory of its own, as
//! in a browser, a character reaches it as bytes: so one encoded and decoded the way the engine
//! does it has to be the same character, with nothing a tick reads left behind. Its fights go
//! the same tick for tick, and its rehearsal measures the same.
//!
//! The tests on the stock character run only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../examples/support/computer_fights.rs"]
#[allow(dead_code)]
mod computer_fights;
#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;
#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use std::path::Path;

use mugen_ai::{CharacterBriefs, Rehearsal};
use mugen_characters::{CharacterData, MoveMeasurements};
use mugen_fight::{FightData, FightScreenDefinition};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_text::TextFile;

use computer_fights::{computer_data, fold_state_and_seats, simul_fight_checksum, SeatedFight};
use fight_files::{read_stage, stock_definition, CharacterText, DiskFiles, FightFiles};
use scripted_fight::{turns_fight_checksum, FightScript, TICKS};
use synthetic_fight::{character_with, GAME_WIDTH};

const STOCK_GAME_SIZE: Size = Size::new(640, 480);
const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// A walk, a punch that hits, a variable its commands read and a helper: a little of each
/// table a character's states keep.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"fwd\"
command = /F
time = 1
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, call]
type = ChangeState
value = 300
triggerall = command = \"fwd\" && var(3) = 0
trigger1 = statetype = S
trigger1 = ctrl
";

const STATES: &str = "\
[Statedef 200]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 30
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1

[Statedef 300]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 300, once]
type = VarSet
trigger1 = Time = 0
var(3) = 1
[State 300, helper]
type = Helper
trigger1 = Time = 1
name = \"beside\"
id = 1400
stateno = 310
pos = 20, 0
[State 300, effect]
type = Explod
trigger1 = Time = 2
anim = 200
pos = 0, -30 + floor(sin(Time) * 4.0)
[State 300, end]
type = ChangeState
trigger1 = Time = 20
value = 0
ctrl = 1

[Statedef 310]
type = S
physics = N
anim = 0
[State 310, gone]
type = DestroySelf
trigger1 = Time = 30
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 50, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3, H, A
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// `character` as a worker with a memory of its own is given it: encoded and decoded as the
/// engine does a worker's messages.
fn crossed(character: &CharacterData) -> CharacterData {
    let bytes = postcard::to_allocvec(character).expect("a character encodes");
    postcard::from_bytes(&bytes).expect("and decodes")
}

fn rehearsed(character: &CharacterData, width: u32) -> MoveMeasurements {
    let mut rehearsal = Rehearsal::new(character, width);
    while !rehearsal.advance(character, u32::MAX) {}
    rehearsal.into_measurements()
}

/// Plays the same fight on `original` and on `decoded`, with what `buttons` gives each tick, and
/// compares the two after every tick. What the whole fight folds to.
fn fought_the_same(
    original: FightData,
    decoded: FightData,
    mut buttons: impl FnMut() -> [ButtonSet; 2],
    what: &str,
) -> u32 {
    let mut states: [SeatedFight; 2] = [SeatedFight::new(original), SeatedFight::new(decoded)];
    let briefs = [
        CharacterBriefs::of_fight(&original),
        CharacterBriefs::of_fight(&decoded),
    ];
    let mut checksums = [0, 0];
    for tick in 0..TICKS {
        let held = buttons();
        states[0].tick(&original, &briefs[0], held);
        states[1].tick(&decoded, &briefs[1], held);
        for (checksum, state) in checksums.iter_mut().zip(&states) {
            *checksum = fold_state_and_seats(*checksum, &state.fight, &state.computers);
        }
        assert_eq!(checksums[0], checksums[1], "{what}: tick {tick}");
    }
    checksums[0]
}

fn stock_files(content: &Path, character: impl Fn() -> CharacterData) -> FightFiles {
    FightFiles {
        stage: read_stage(content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: character(),
        second: character(),
        game_size: STOCK_GAME_SIZE,
    }
}

#[test]
fn a_character_that_crossed_measures_the_same_in_its_rehearsal() {
    let mut character = character_with(COMMANDS, STATES, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let decoded = crossed(&character);
    assert_eq!(decoded.moves, character.moves);
    assert_eq!(decoded.animations, character.animations);
    assert_eq!(decoded.collision, character.collision);
    assert_eq!(decoded.commands, character.commands);
    assert_eq!(decoded.constants, character.constants);
    assert_eq!(
        postcard::to_allocvec(&decoded).unwrap(),
        postcard::to_allocvec(&character).unwrap(),
        "what it encodes to again is what it was decoded from"
    );
    let measured = rehearsed(&character, GAME_WIDTH);
    assert!(measured.counters.ticks > 0, "something was rehearsed");
    assert_eq!(rehearsed(&decoded, GAME_WIDTH), measured);
}

#[test]
fn the_stock_character_that_crossed_fights_the_same_tick_for_tick() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let read = || {
        let text = CharacterText::read(&DiskFiles, &content, &stock_definition(&content, "kfm")).unwrap();
        rehearsed_files::rehearsed(text, STOCK_GAME_SIZE.width).unwrap()
    };
    let original = stock_files(&content, read);
    let decoded = stock_files(&content, || crossed(&original.first));
    let mut script = FightScript::new();
    fought_the_same(original.data(), decoded.data(), || script.next(), "people");
    fought_the_same(
        computer_data(original.data()),
        computer_data(decoded.data()),
        || NOTHING_HELD,
        "the computer on both sides",
    );
    assert_eq!(
        simul_fight_checksum(decoded.data()),
        simul_fight_checksum(original.data()),
        "two against two"
    );
    assert_eq!(
        turns_fight_checksum(decoded.data()),
        turns_fight_checksum(original.data()),
        "in turns"
    );
}

#[test]
fn the_stock_character_that_crossed_measures_the_same_in_its_rehearsal() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let text = CharacterText::read(&DiskFiles, &content, &stock_definition(&content, "kfm")).unwrap();
    let character = rehearsed_files::cataloged(text, STOCK_GAME_SIZE.width).unwrap();
    let decoded = crossed(&character);
    assert_eq!(decoded.moves.digest(), character.moves.digest());
    let measured = rehearsed(&character, STOCK_GAME_SIZE.width);
    assert!(measured.counters.finished);
    let measured_decoded = rehearsed(&decoded, STOCK_GAME_SIZE.width);
    assert_eq!(measured_decoded.digest(), measured.digest());
    assert_eq!(measured_decoded, measured);
}
