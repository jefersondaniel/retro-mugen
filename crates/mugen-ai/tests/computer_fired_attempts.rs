//! What a computer player learns of the shots it fires, in fights of a character written here
//! whose one attack fires a shot on the very tick its state is entered, and whose state is over
//! long before the shot arrives: each shot is followed to a touch or a miss however long after
//! its move it comes, and never taken for something cut short.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{CharacterBriefs, ComputerSeats, PlayerCounters, Policy};
use mugen_characters::CharacterData;
use mugen_fight::{FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_random::Random;

use synthetic_fight::{character, character_with, Fight, ACTIONS, GAME_WIDTH, NOTHING};

/// The state the shot is fired from, and the ticks it lasts: far fewer than the shot takes to
/// cross the stage between the two.
const SHOT_STATE: i32 = 1000;
const SHOT_STATE_TICKS: i32 = 10;
/// Slow enough to arrive tens of ticks after its state is over.
const SHOT_SPEED: i32 = 2;
const SEED: i32 = 7;
/// How many things stand behind the firing character, one more than it is shown of its own
/// (four), and how far apart.
const PLACED_BEHIND: usize = 5;
const PLACED_SPACING: i32 = 10;
/// How far forward of the firing character the one standing is, where the round starts them.
const ON_THE_ONE_STANDING: i32 = 140;
/// Twenty seconds of play.
const TICKS: usize = 20 * 60;

const COMMANDS: &str = "\
[Command]
name = \"shot\"
command = x
time = 1
[Statedef -1]
[State -1, shot]
type = ChangeState
value = 1000
triggerall = command = \"shot\"
trigger1 = statetype = S
trigger1 = ctrl
";

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// The firing character: the shot leaves `offset` forward of it, and ends as `ending` says.
fn shooter(offset: i32, ending: &str) -> CharacterData {
    shooter_also(offset, ending, "")
}

/// The firing character, with `also` among the states it runs on every tick.
fn shooter_also(offset: i32, ending: &str, also: &str) -> CharacterData {
    let states = format!(
        "[Statedef {SHOT_STATE}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 0\n\
         [State {SHOT_STATE}, shot]\ntype = Projectile\ntrigger1 = Time = 0\nprojanim = 500\n\
         velocity = {SHOT_SPEED}, 0\noffset = {offset}, -30\nattr = S, SP\ndamage = 10\nguardflag = MA\n{ending}\n\
         [State {SHOT_STATE}, end]\ntype = ChangeState\ntrigger1 = Time = {SHOT_STATE_TICKS}\nvalue = 0\nctrl = 1\n"
    );
    let mut character = character_with(&format!("{COMMANDS}{also}"), &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    character
}

/// The computer player's counters after it fired at someone standing still, on the first side.
fn fired_at_someone_standing(first: CharacterData) -> PlayerCounters {
    let fight = Fight {
        first,
        second: character(STANDS),
        ..Fight::new(STANDS, STANDS)
    };
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), 99);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..TICKS {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    let counters = computers.player(0).expect("a computer player").counters;
    eprintln!(
        "{} entered, {} touched, {} missed, {} cut short, {} fired seen through",
        counters.moves_entered,
        counters.attempts_touched,
        counters.attempts_missed,
        counters.attempts_cut_short,
        counters.fired_seen_through
    );
    counters
}

#[test]
fn a_shot_that_touches_long_after_its_move_is_over_is_a_touch() {
    let counters = fired_at_someone_standing(shooter(20, ""));
    assert!(counters.attempts_touched > 0, "{counters:?}");
    assert!(counters.fired_seen_through > 0, "{counters:?}");
}

#[test]
fn a_shot_that_ends_before_it_reaches_anyone_is_a_miss() {
    // Gone a third of the way across, with nothing shown for its end.
    let counters = fired_at_someone_standing(shooter(20, "projremovetime = 20"));
    assert!(counters.attempts_missed > 0, "{counters:?}");
    assert!(counters.fired_seen_through > 0, "{counters:?}");
    assert_eq!(counters.attempts_touched, 0, "{counters:?}");
}

#[test]
fn a_shot_that_touches_on_the_tick_it_comes_out_is_a_touch() {
    // Fired where the one standing is: it touches before it is ever shown flying, and is
    // shown so on that tick only, with no burst, or while its burst plays.
    for ending in ["", "projhitanim = 501"] {
        let counters = fired_at_someone_standing(shooter(ON_THE_ONE_STANDING, ending));
        assert!(counters.attempts_touched > 0, "{ending}: {counters:?}");
        assert_eq!(counters.attempts_cut_short, 0, "{ending}: {counters:?}");
    }
}

/// Things that stand still behind the firing character from the start of the round to its
/// end, more of them than a computer player is shown of its own.
fn placed_behind() -> String {
    let mut text = String::new();
    for place in 1..=PLACED_BEHIND {
        text.push_str(&format!(
            "[State -1, placed {place}]\ntype = Projectile\ntrigger1 = RoundState = 2 && Var(0) = 0\n\
             projid = {place}\nprojanim = 500\nvelocity = 0, 0\noffset = {}, -30\nattr = S, NP\n",
            -PLACED_SPACING * place as i32
        ));
    }
    text.push_str("[State -1, placed]\ntype = VarSet\ntrigger1 = RoundState = 2 && Var(0) = 0\nv = 0\nvalue = 1\n");
    text
}

#[test]
fn a_shot_gone_while_older_things_are_still_shown_is_a_miss_though_the_list_is_full() {
    // The shot is the newest of what is shown, the rest older: it can't have been left out
    // of the list for them when it goes.
    let counters = fired_at_someone_standing(shooter_also(20, "projremovetime = 20", &placed_behind()));
    assert!(counters.attempts_missed > 0, "{counters:?}");
    assert_eq!(counters.attempts_cut_short, 0, "{counters:?}");
}
