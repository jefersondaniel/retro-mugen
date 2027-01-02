//! A computer player hit on a steady rhythm: an opponent written here lands a hit
//! every 23, 24 or 25 ticks on stock KFM, whose control comes back between two hits. Nobody
//! reacts to a hit on the tick it lands, and a level may choose by what happened to its own body
//! only `own_event_delay` ticks later: 30 ticks at the easiest level, 24 at level 4, 22 at level
//! 5. A choice that waited for the last hit to be that old was never made against a rhythm
//! quicker than the delay: the player went on holding what it held and took hit after hit. A
//! choice waits for the oldest hit it hasn't answered, so every level gets the choice the first
//! hit earned, and the next hit after it begins another wait. Against one hit alone, every level
//! plays as it did before the rule.
//!
//! The fights run only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{CharacterBriefs, ComputerSeats, Difficulty, Policy};
use mugen_characters::CharacterData;
use mugen_fight::{FightData, FightState, HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::stock_definition;
use rehearsed_files::read_character;
use synthetic_fight::{character_with, Fight, GAME_HEIGHT, GAME_WIDTH};

const ROUND_TIME: i32 = 99;
const SEED: i32 = 159;
/// The slot of the player the computer plays, and of the one that strikes in rhythm.
const MINE: usize = 0;
const STRIKER: usize = 1;
/// Where the two stand on every tick: near enough for the strike, which nobody walks out of.
const STANDING_AT: [f64; 2] = [-25.0, 25.0];
/// The rhythms played: a hit every so many ticks, one each side of level 4's delay and on it.
const RHYTHMS: [i32; 3] = [23, 24, 25];
/// The levels whose delay is near those rhythms or longer.
const LEVELS: [i32; 5] = [1, 2, 3, 4, 5];
/// How long a fight is watched, and how many ticks of it go by before what is counted: long
/// enough for the first hit to have landed and been known at every level.
const FIGHT_TICKS: usize = 2400;
const SETTLING_TICKS: usize = 120;
/// For how many ticks a hit holds whoever it hits: short of every rhythm, so that control
/// comes back between two hits.
const HIT_STUN: i32 = 8;
/// The stock character's states of being hit on its feet, in a crouch and in the air, and of
/// guarding a hit.
const HIT_STATES: [i32; 3] = [5000, 5010, 5020];
const GUARD_HIT_STATES: [i32; 3] = [150, 152, 154];

/// The striker: nothing touches it, and it strikes again every `rhythm` ticks, from the tick
/// the fight begins, for as long as the fight lasts: the state it strikes in is entered again on
/// the tick it is `rhythm` ticks old, and its first tick runs on that one. Its strike can be
/// guarded.
fn striker(rhythm: i32) -> CharacterData {
    striker_from("stateno = 0", STRIKING, rhythm)
}

/// The striker, who strikes once, when the round has gone on for [`SETTLING_TICKS`], and then
/// stands for the rest of the fight: its strike ends after `STRIKE_TICKS`.
fn striker_once() -> CharacterData {
    const STRIKE_TICKS: i32 = 30;
    striker_from(&format!("GameTime = {SETTLING_TICKS}"), STANDING, STRIKE_TICKS)
}

/// The striker's states of striking and of standing.
const STRIKING: i32 = 200;
const STANDING: i32 = 0;

/// A striker that goes into its strike when `strikes_when` holds, and `rhythm` ticks into it
/// into `then`: the strike again, or standing.
fn striker_from(strikes_when: &str, then: i32, rhythm: i32) -> CharacterData {
    let states = format!(
        "\
[Statedef -2]
[State -2, untouched]
type = NotHitBy
trigger1 = 1
value = SCA
time = 1

[Statedef -1]
[State -1, strike]
type = ChangeState
trigger1 = {strikes_when}
value = {STRIKING}

[Statedef {STRIKING}]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
velset = 0, 0
[State {STRIKING}, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 4, 0
guardflag = MA
pausetime = 0, 0
ground.type = High
ground.hittime = {HIT_STUN}
ground.slidetime = {HIT_STUN}
ground.velocity = 0
guard.hittime = {HIT_STUN}
guard.slidetime = {HIT_STUN}
guard.velocity = 0
sparkno = -1
guard.sparkno = -1
[State {STRIKING}, again]
type = ChangeState
trigger1 = Time >= {rhythm}
value = {then}
ctrl = 1
"
    );
    character_with("", &states, STRIKER_ACTIONS)
}

/// A body, and a strike that reaches past whoever stands in front all the time it is made.
const STRIKER_ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 0, -80, 80, 0
0,0, 0,0, -1
";

/// Someone who does nothing of their own: the synthetic fight's characters, unplayed here.
const STANDS: &str = "\
[Statedef -1]
[State -1, nothing]
type = Null
trigger1 = 0
";

/// What a fight against the striker came to, over the ticks counted.
#[derive(Debug, Default, Clone, Copy)]
struct Rhythm {
    /// The hits its player took, and those it guarded.
    taken: u32,
    guarded: u32,
    /// The decisions it made and acted on, and the shortest and longest spells between two hits.
    decisions: u32,
    shortest_between: u32,
    longest_between: u32,
    /// The ticks between two hits its player had control on, at the fewest.
    fewest_free: u32,
}

/// The stock character, rehearsed for the synthetic stage, against the striker of `rhythm`,
/// the computer playing it at `level`, or a person who presses nothing at [`PERSON_AI_LEVEL`].
fn play(kfm: &CharacterData, rhythm: i32, level: i32) -> Rhythm {
    play_against(kfm, &striker(rhythm), level, |_| {})
}

/// The stock character against `striker`, the computer playing it at `level`, shown each tick's
/// fight once it has run.
fn play_against(
    kfm: &CharacterData,
    striker: &CharacterData,
    level: i32,
    mut each_tick: impl FnMut(&FightState),
) -> Rhythm {
    // The synthetic fight's stage and round, with the two characters of this one.
    let ground = Fight::new(STANDS, STANDS);
    let data = FightData::versus(
        &ground.stage,
        &ground.fight_screen,
        [kfm, striker],
        Size::new(GAME_WIDTH, GAME_HEIGHT),
    )
    .with_ai_levels([level, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut seen = Rhythm {
        shortest_between: u32::MAX,
        fewest_free: u32::MAX,
        ..Rhythm::default()
    };
    let mut state_before = state.players.roots()[MINE].state_number();
    let (mut last_hit, mut free_since_hit) = (None::<usize>, 0);
    let mut decisions_before = 0;
    for tick in 0..FIGHT_TICKS {
        for (root, x) in state.players.roots_mut().iter_mut().zip(STANDING_AT) {
            root.position.x = x;
        }
        if tick == SETTLING_TICKS {
            decisions_before = computers.player(MINE).map_or(0, |player| player.counters.decisions);
        }
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        each_tick(&state);
        let me = &state.players.roots()[MINE];
        let now = me.state_number();
        let entered = now != state_before;
        state_before = now;
        let hit = entered && HIT_STATES.contains(&now);
        let guarded = entered && GUARD_HIT_STATES.contains(&now);
        free_since_hit += me.has_control() as u32;
        if !(hit || guarded) {
            continue;
        }
        if tick >= SETTLING_TICKS {
            seen.taken += hit as u32;
            seen.guarded += guarded as u32;
            if let Some(last) = last_hit {
                let between = (tick - last) as u32;
                seen.shortest_between = seen.shortest_between.min(between);
                seen.longest_between = seen.longest_between.max(between);
                seen.fewest_free = seen.fewest_free.min(free_since_hit);
            }
        }
        last_hit = Some(tick);
        free_since_hit = 0;
    }
    seen.decisions = computers
        .player(MINE)
        .map_or(0, |player| player.counters.decisions - decisions_before);
    assert!(
        state.players.roots()[STRIKER].life() > 0,
        "the striker is never touched"
    );
    seen
}

fn kfm() -> Option<CharacterData> {
    let content = test_content::given()?;
    Some(read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap())
}

#[test]
fn the_striker_lands_a_hit_on_its_rhythm_on_someone_who_does_not_answer_and_control_comes_back_between() {
    let Some(kfm) = kfm() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    for rhythm in RHYTHMS {
        let seen = play(&kfm, rhythm, PERSON_AI_LEVEL);
        eprintln!("nobody answering, a hit every {rhythm} ticks: {seen:?}");
        assert!(seen.taken > 0 && seen.guarded == 0, "{rhythm}: {seen:?}");
        assert_eq!(seen.shortest_between, rhythm as u32, "{seen:?}");
        assert_eq!(seen.longest_between, rhythm as u32, "{seen:?}");
        assert!(seen.fewest_free > 0, "control comes back between two hits: {seen:?}");
    }
}

/// Every level from 1 to 5 makes choices and sets about them while the rhythm holds, though
/// each hit lands before the one before it is that level's delay old.
#[test]
fn a_rhythm_quicker_than_its_delay_leaves_every_level_a_choice() {
    let Some(kfm) = kfm() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let mut locked = Vec::new();
    for level in LEVELS {
        let delay = Difficulty::of_level(level).own_event_delay;
        for rhythm in RHYTHMS {
            let seen = play(&kfm, rhythm, level);
            eprintln!(
                "level {level}, delay {delay}, a hit every {rhythm} ticks: {} taken, {} guarded, {} decisions",
                seen.taken, seen.guarded, seen.decisions
            );
            if seen.decisions == 0 {
                locked.push((level, rhythm));
            }
        }
    }
    assert!(locked.is_empty(), "no choice at all, by level and rhythm: {locked:?}");
}

/// What the fights against [`striker_once`] come to at every level, from the digest of the
/// fight on every tick, which holds what each player holds and what the fight screen shows. With
/// one hit alone, the oldest hit not answered is the last, so a computer player that answers the
/// oldest plays the same fight as one that answers the last. The digest also holds how far each
/// command has got, so a change to how commands are read changes this even where the fight is
/// played the same.
const EXPECTED_AGAINST_ONE_HIT: u64 = 0x8178_1373_5922_8f78;
/// The 64-bit FNV prime, which spreads each tick's digest through the checksum.
const CHECKSUM_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Against one hit alone a level plays as before: the same fight, tick for tick, at every level.
#[test]
fn against_one_hit_alone_every_level_plays_as_before() {
    let Some(kfm) = kfm() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let striker = striker_once();
    let mut checksum = 0_u64;
    for level in LOWEST_AI_LEVEL..=HIGHEST_AI_LEVEL {
        let seen = play_against(&kfm, &striker, level, |state| {
            checksum = (checksum ^ state.digest()).wrapping_mul(CHECKSUM_PRIME);
        });
        assert_eq!(seen.taken + seen.guarded, 1, "level {level}: one hit, {seen:?}");
        assert!(seen.decisions > 0, "level {level}: {seen:?}");
    }
    assert_eq!(format!("{checksum:#018x}"), format!("{EXPECTED_AGAINST_ONE_HIT:#018x}"));
}
