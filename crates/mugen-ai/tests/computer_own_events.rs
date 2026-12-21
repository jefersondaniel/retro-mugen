//! What a computer player does about what happens to its own player, in fights: on characters
//! written here, whose moves and falls last exactly as long as a test needs, and on stock
//! KFM. It chooses a move to follow one that touched only once its level could know of the
//! contact, presses its way out of a fall only once it could know of the hit that began it,
//! and weighs nothing sooner after the oldest interruption nothing weighed since has answered.
//! What follows a move sooner than that
//! was said with the plan, before the move touched anything, and its buttons go in on the
//! tick set then, whether the move hits or misses.
//!
//! The fights on KFM run only when `RETRO_MUGEN_CONTENT` names the stock content.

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
#[path = "../examples/support/test_tactics.rs"]
#[allow(dead_code)]
mod test_tactics;

use mugen_ai::{Action, CharacterBriefs, ComputerSeat, ComputerSeats, Difficulty, PlayerCounters, Policy, Sight};
use mugen_characters::CharacterData;
use mugen_expressions::cell;
use mugen_fight::{
    FightData, FightRules, FightScreenDefinition, FightState, HIGHEST_AI_LEVEL, LOWEST_AI_LEVEL, PERSON_AI_LEVEL,
};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;
use synthetic_fight::{character_with, Fight};
use test_tactics::{Tactic, TacticScript};

const SEED: i32 = 5;
/// The slot of the player the computer plays in the fights written here.
const MINE: usize = 0;
/// The lowest level that cancels moves.
const LOWEST_CANCELLING_LEVEL: i32 = 5;

/// The states of the character the computer plays here: an attack on `a` that reaches
/// across the stage and lasts `first_ticks`, and one on `b` that follows it once it touched.
const FIRST_MOVE: i32 = 200;
const FOLLOW_UP: i32 = 210;
/// The tick of its state on which the first move hits.
const FIRST_HITS_AT: i32 = 3;
/// The tick of its state on which the follow-up hits, and for how many ticks that state
/// lasts.
const FOLLOW_UP_HITS_AT: i32 = 2;
const FOLLOW_UP_TICKS: i32 = 20;
/// For how many ticks a hit of these moves holds both players, during which a button that
/// went in waits.
const HIT_HOLDS_FOR: usize = 8;

/// What the follow-up's command asks of the first move: that it touched, as most do.
const ONCE_IT_TOUCHED: &str = "movecontact";
/// Or only that the tick on which it hits is past, whatever it touched.
const ONCE_IT_STRUCK: &str = "Time > 3";

/// A character with those two moves, catalogued as a game catalogues a character.
fn canceller(first_ticks: i32) -> CharacterData {
    canceller_following(first_ticks, ONCE_IT_TOUCHED)
}

/// The same, whose follow-up comes out of the first move when `follows_when` is so.
fn canceller_following(first_ticks: i32, follows_when: &str) -> CharacterData {
    let follows_when = format!("stateno = {FIRST_MOVE} && {follows_when}");
    character_of_two_moves(first_ticks, &follows_when, ANYWHERE, "", "")
}

/// The state a contact of the first move of [`catcher`] puts its player in, and for how
/// many ticks: longer than any level takes to know of the contact.
const CAUGHT: i32 = 220;
const CAUGHT_FOR: i32 = 60;

/// A character whose first move, when it touches, takes its player to a state of its own,
/// as a throw does and a move that catches an attack: one it is free in, and that its
/// follow-up comes out of, with nothing asked of what touched. Its first move isn't made
/// from there.
fn catcher() -> CharacterData {
    let caught = format!(
        "[Statedef {CAUGHT}]\ntype = A\nmovetype = I\nphysics = N\nanim = 0\nctrl = 1\nvelset = 0, 0\n\
         [State {CAUGHT}, done]\ntype = ChangeState\ntrigger1 = Time >= {CAUGHT_FOR}\nvalue = 0\nctrl = 1\n"
    );
    let follows_when = format!("stateno = {CAUGHT}");
    let first_when = format!("stateno != {CAUGHT}");
    let on_contact = format!("p1stateno = {CAUGHT}\n");
    character_of_two_moves(60, &follows_when, &first_when, &on_contact, &caught)
}

/// What the first move's command asks for besides standing free: nothing.
const ANYWHERE: &str = "1";

/// A character with the two moves: the first lasts `first_ticks`, is made standing free
/// when `first_when` is so, and its hit has the lines of `first_hit_also` too; the
/// follow-up's command works when `follows_when` is so; and `more_states` are its states
/// besides.
fn character_of_two_moves(
    first_ticks: i32,
    follows_when: &str,
    first_when: &str,
    first_hit_also: &str,
    more_states: &str,
) -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"a\"\ncommand = a\ntime = 1\n[Command]\nname = \"b\"\ncommand = b\ntime = 1\n\
         [Statedef -1]\n\
         [State -1, follow]\ntype = ChangeState\nvalue = {FOLLOW_UP}\ntriggerall = command = \"b\"\n\
         trigger1 = {follows_when}\n\
         [State -1, strike]\ntype = ChangeState\nvalue = {FIRST_MOVE}\ntriggerall = command = \"a\"\n\
         trigger1 = statetype = S && ctrl && {first_when}\n"
    );
    let states = format!(
        "{}{}{more_states}",
        attack_state(FIRST_MOVE, FIRST_HITS_AT, first_ticks, 20, first_hit_also),
        attack_state(FOLLOW_UP, FOLLOW_UP_HITS_AT, FOLLOW_UP_TICKS, 50, "")
    );
    let mut character = character_with(&commands, &states, ACTIONS_OF_THE_CANCELLER);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// The state of an attack that hits on tick `hits_at` of it, lasts `ticks` and takes
/// `damage`, with the lines of `hit_also` in its hit. Its hit holds both players for
/// [`HIT_HOLDS_FOR`] ticks.
fn attack_state(state: i32, hits_at: i32, ticks: i32, damage: i32, hit_also: &str) -> String {
    format!(
        "[Statedef {state}]\ntype = S\nmovetype = A\nphysics = S\nanim = {state}\nctrl = 0\nvelset = 0, 0\n\
         [State {state}, hit]\ntype = HitDef\ntrigger1 = Time = {hits_at}\nattr = S, NA\ndamage = {damage}, 0\n\
         hitflag = MAF\nguardflag = MA\npausetime = {HIT_HOLDS_FOR}, {HIT_HOLDS_FOR}\nground.velocity = 0\n\
         ground.hittime = 12\nguard.velocity = 0\nsparkno = -1\nguard.sparkno = -1\n{hit_also}\
         [State {state}, done]\ntype = ChangeState\ntrigger1 = Time >= {ticks}\nvalue = 0\nctrl = 1\n"
    )
}

/// The state of a third move, on `c`, that follows the follow-up once that one touched.
const THIRD_MOVE: i32 = 230;

/// A character with three moves, each of which follows the one before it once it touched.
/// All three together take little enough for whoever stands there to last a fight of
/// [`TICKS`] ticks, in which two strings start every five seconds at most.
fn chains_three() -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"a\"\ncommand = a\ntime = 1\n[Command]\nname = \"b\"\ncommand = b\ntime = 1\n\
         [Command]\nname = \"c\"\ncommand = c\ntime = 1\n\
         [Statedef -1]\n\
         [State -1, third]\ntype = ChangeState\nvalue = {THIRD_MOVE}\ntriggerall = command = \"c\"\n\
         trigger1 = stateno = {FOLLOW_UP} && movecontact\n\
         [State -1, follow]\ntype = ChangeState\nvalue = {FOLLOW_UP}\ntriggerall = command = \"b\"\n\
         trigger1 = stateno = {FIRST_MOVE} && movecontact\n\
         [State -1, strike]\ntype = ChangeState\nvalue = {FIRST_MOVE}\ntriggerall = command = \"a\"\n\
         trigger1 = statetype = S && ctrl\n"
    );
    let states = format!(
        "{}{}{}",
        attack_state(FIRST_MOVE, FIRST_HITS_AT, 8, 10, ""),
        attack_state(FOLLOW_UP, FOLLOW_UP_HITS_AT, FOLLOW_UP_TICKS, 20, ""),
        attack_state(THIRD_MOVE, 2, 20, 30, "")
    );
    let mut character = character_with(&commands, &states, ACTIONS_OF_THE_CANCELLER);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// Its pictures: a body, and attacks that reach the other end of the stage.
const ACTIONS_OF_THE_CANCELLER: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 170, -30
0,0, 0,0, -1
[Begin Action 210]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 170, -30
0,0, 0,0, -1
[Begin Action 230]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -50, 170, -30
0,0, 0,0, -1
";

/// Someone who stands, and gets back on their feet a while after a hit.
const STANDS_AND_GETS_UP: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
[Statedef 5000]
type = S
movetype = H
[State 5000, up]
type = ChangeState
trigger1 = Time >= 14
value = 0
ctrl = 1
";

/// What one tick of a fight showed of the computer's own player, after the tick.
#[derive(Clone, Copy, Debug)]
struct Tick {
    held: ButtonSet,
    state: i32,
    /// Its move had touched by the end of the tick.
    touched: bool,
    counters: PlayerCounters,
}

/// Plays `ticks` of `fight` with a computer player of `level` at the first player's buttons
/// and nobody at the second's, and says what each tick showed.
fn play(fight: &Fight, level: i32, ticks: usize) -> Vec<Tick> {
    let data: FightData = fight.data();
    let mut state: FightState = fight.start();
    let mut seat = ComputerSeat::new(MINE, level, Policy::Adaptive, SEED);
    let briefs = CharacterBriefs::of_fight(&data);
    (0..ticks)
        .map(|_| {
            let held = seat.hold(&state, &data, &briefs, state.is_fought());
            state.tick(&data, [held, ButtonSet::EMPTY]);
            let me = &state.players[MINE];
            Tick {
                held,
                state: me.state_number(),
                touched: me.cells[cell::MOVE_CONTACT] != 0,
                counters: seat.player.counters,
            }
        })
        .collect()
}

/// How many ticks of each fight written here are played: long enough for many moves.
const TICKS: usize = 1800;

fn canceller_against_someone_standing(first_ticks: i32) -> Fight {
    Fight {
        first: canceller(first_ticks),
        second: character_with("", STANDS_AND_GETS_UP, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    }
}

/// Someone who stands and whom nothing touches.
const NEVER_TOUCHED: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
[Statedef -2]
[State -2, untouchable]
type = NotHitBy
trigger1 = 1
value = SCA
time = 1
";

fn canceller_against_someone_nothing_touches(follows_when: &str) -> Fight {
    Fight {
        first: canceller_following(60, follows_when),
        second: character_with("", NEVER_TOUCHED, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    }
}

/// How many ticks after its first move's state is entered the button of a follow-up said
/// with the plan goes in: on the tick after the one that move can first touch on.
const SAID_BEFOREHAND_PRESSED_AT: usize = FIRST_HITS_AT as usize + 1;
/// Every time the follow-up's button went down in a fight, by how its move was come by.
#[derive(Default)]
struct Presses {
    /// Chosen once the first move had touched: how many ticks after that contact.
    chosen_after_contact: Vec<usize>,
    /// Said with the plan: how many ticks after the first move's state was entered.
    said_beforehand: Vec<usize>,
}

/// Sorts every press of the follow-up's button in `ticks` by the count that rose with it.
/// One that neither count explains fails the test: nothing else presses that button.
fn sort_presses(ticks: &[Tick], level: i32) -> Presses {
    let mut presses = Presses::default();
    let (mut entered_at, mut touched_at) = (None, None);
    for at in 1..ticks.len() {
        let (before, now) = (&ticks[at - 1], &ticks[at]);
        if now.state == FIRST_MOVE && before.state != FIRST_MOVE {
            (entered_at, touched_at) = (Some(at), None);
        }
        if now.state == FIRST_MOVE && now.touched && !before.touched {
            touched_at = Some(at);
        }
        if !now.held.contains(PlayerButton::B) || before.held.contains(PlayerButton::B) {
            continue;
        }
        let chosen = now.counters.cancels_confirmed - before.counters.cancels_confirmed;
        let said = now.counters.cancels_precommitted - before.counters.cancels_precommitted;
        match (chosen, said) {
            (1, 0) => {
                let touched_at = touched_at.unwrap_or_else(|| panic!("level {level}, tick {at}: nothing touched"));
                presses.chosen_after_contact.push(at - touched_at);
            }
            (0, 1) => presses
                .said_beforehand
                .push(at - entered_at.expect("in its first move")),
            _ => panic!("level {level}, tick {at}: a press of the follow-up that no count explains"),
        }
    }
    presses
}

/// The ticks at the end of which its first move had just touched.
fn contacts(ticks: &[Tick]) -> Vec<usize> {
    (1..ticks.len())
        .filter(|at| ticks[*at].state == FIRST_MOVE && ticks[*at].touched && !ticks[*at - 1].touched)
        .collect()
}

/// Holds the counts of what was said beforehand against one another.
fn check_the_counts(counters: &PlayerCounters, presses: &Presses, level: i32) {
    assert_eq!(
        counters.cancels_tried,
        counters.cancels_confirmed + counters.cancels_precommitted,
        "level {level}"
    );
    assert_eq!(counters.cancels_confirmed as usize, presses.chosen_after_contact.len());
    assert_eq!(counters.cancels_precommitted as usize, presses.said_beforehand.len());
    let became = counters.follow_ups_came_out + counters.follow_ups_guarded + counters.follow_ups_never_came_out;
    // The last one may still be under way when the fight is left.
    assert!(
        became <= counters.cancels_precommitted && became + 1 >= counters.cancels_precommitted,
        "level {level}: {became} of {} accounted for",
        counters.cancels_precommitted
    );
}

#[test]
fn a_move_that_touched_is_followed_by_choice_only_once_its_level_could_know_it_touched() {
    // The first move goes on long after it touched: there is time to follow it at any level.
    let fight = canceller_against_someone_standing(60);
    for level in LOWEST_CANCELLING_LEVEL..=HIGHEST_AI_LEVEL {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let ticks = play(&fight, level, TICKS);
        assert!(
            !contacts(&ticks).is_empty(),
            "level {level} never landed its first move"
        );
        let presses = sort_presses(&ticks, level);
        // It is shown the contact on the tick after, and may go by it `delay` ticks on:
        // no sooner, and, here where nothing else is going on, no later.
        assert!(
            !presses.chosen_after_contact.is_empty(),
            "level {level} never chose to follow its first move"
        );
        for after in &presses.chosen_after_contact {
            assert_eq!(
                *after,
                1 + delay,
                "level {level} chose a follow-up {after} ticks after the contact"
            );
        }
        // What it said beforehand goes in on its tick, which is sooner than that.
        assert!(
            !presses.said_beforehand.is_empty(),
            "level {level} never said beforehand what follows its first move"
        );
        for after in &presses.said_beforehand {
            assert_eq!(*after, SAID_BEFOREHAND_PRESSED_AT, "level {level}");
        }
        // Either way the follow-up comes out: at once when chosen, and when the hit lets
        // go of both players when it was pressed just after the hit.
        let came_out = entries_into(&ticks, FOLLOW_UP);
        let counters = ticks.last().unwrap().counters;
        assert_eq!(counters.cancels_entered as usize, came_out.len(), "level {level}");
        assert_eq!(
            came_out.len(),
            presses.chosen_after_contact.len() + presses.said_beforehand.len(),
            "level {level}: every follow-up pressed here comes out"
        );
        assert_eq!(counters.follow_ups_came_out, counters.cancels_precommitted);
        assert_eq!(counters.follow_ups_guarded + counters.follow_ups_never_came_out, 0);
        check_the_counts(&counters, &presses, level);
        assert_eq!(counters.soonest_cancel_after_contact.ticks(), Some(delay as u32));
        assert!(counters.cancels_dealt > 0, "what the follow-ups took is counted");
    }
}

#[test]
fn a_move_that_is_over_before_its_contact_is_known_is_followed_only_by_what_was_said_beforehand() {
    // Eight ticks of its state and the eight the hit holds it for: over within sixteen
    // ticks of entering it, thirteen after it touched, sooner than any level knows.
    let fight = canceller_against_someone_standing(8);
    for level in LOWEST_CANCELLING_LEVEL..=HIGHEST_AI_LEVEL {
        let ticks = play(&fight, level, TICKS);
        assert!(
            !contacts(&ticks).is_empty(),
            "level {level} never landed its first move"
        );
        let presses = sort_presses(&ticks, level);
        assert!(
            presses.chosen_after_contact.is_empty(),
            "level {level} chose a follow-up for a move that was over"
        );
        let counters = ticks.last().unwrap().counters;
        assert_eq!(counters.cancels_confirmed, 0);
        // What it may still weigh, once its level knows of it, is following the follow-up.
        let delay = Difficulty::of_level(level).own_event_delay as u32;
        let soonest = counters.soonest_cancel_after_contact.ticks();
        assert!(soonest.is_none_or(|ticks| ticks >= delay), "level {level}: {soonest:?}");
        // A string is how such a move is followed at all: on its tick, and it comes out.
        assert!(!presses.said_beforehand.is_empty(), "level {level} said no string");
        for after in &presses.said_beforehand {
            assert_eq!(*after, SAID_BEFOREHAND_PRESSED_AT, "level {level}");
        }
        assert_eq!(entries_into(&ticks, FOLLOW_UP).len(), presses.said_beforehand.len());
        check_the_counts(&counters, &presses, level);
    }
}

#[test]
fn each_move_of_a_string_is_pressed_just_after_the_one_before_it_can_touch() {
    let fight = Fight {
        first: chains_three(),
        second: character_with("", STANDS_AND_GETS_UP, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    /// On which tick after the follow-up's state is entered the third move's button goes in.
    const THIRD_PRESSED_AT: usize = FOLLOW_UP_HITS_AT as usize + 1;
    for level in LOWEST_CANCELLING_LEVEL..=HIGHEST_AI_LEVEL {
        let follows_with = Difficulty::of_level(level).cancels;
        let ticks = play(&fight, level, TICKS);
        let pressed = |button: PlayerButton| -> Vec<usize> {
            (1..ticks.len())
                .filter(|at| ticks[*at].held.contains(button) && !ticks[*at - 1].held.contains(button))
                .collect()
        };
        let entered_before = |state: i32, at: usize| {
            let entries = entries_into(&ticks, state);
            *entries
                .iter()
                .rev()
                .find(|entry| **entry < at)
                .expect("the move before it")
        };
        let (seconds, thirds) = (pressed(PlayerButton::B), pressed(PlayerButton::C));
        assert!(!seconds.is_empty(), "level {level} said no string");
        for at in &seconds {
            assert_eq!(
                at - entered_before(FIRST_MOVE, *at),
                SAID_BEFOREHAND_PRESSED_AT,
                "level {level}"
            );
        }
        // The third is timed from when the second was seen to begin, which is when the
        // first one's hit let go of its player.
        for at in &thirds {
            assert_eq!(at - entered_before(FOLLOW_UP, *at), THIRD_PRESSED_AT, "level {level}");
        }
        assert_eq!(
            thirds.is_empty(),
            follows_with < 2,
            "level {level} follows with {follows_with}"
        );
        let counters = ticks.last().unwrap().counters;
        // The first move is over before any level knows it touched, and the second lasts:
        // a third that wasn't said beforehand may be chosen once the second's contact is
        // known, by a level that cancels as many.
        assert_eq!(
            (counters.cancels_precommitted + counters.cancels_confirmed) as usize,
            seconds.len() + thirds.len(),
            "level {level}"
        );
        assert_eq!(
            counters.cancels_entered as usize,
            seconds.len() + thirds.len(),
            "level {level}"
        );
        assert_eq!(entries_into(&ticks, THIRD_MOVE).len(), thirds.len(), "level {level}");
        assert_eq!(counters.follow_ups_guarded + counters.follow_ups_never_came_out, 0);
    }
}

#[test]
fn what_follows_the_state_a_contact_put_it_in_is_chosen_only_once_the_contact_could_be_known() {
    let fight = Fight {
        first: catcher(),
        second: character_with("", STANDS_AND_GETS_UP, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    for level in LOWEST_CANCELLING_LEVEL..=HIGHEST_AI_LEVEL {
        let difficulty = Difficulty::of_level(level);
        let delay = difficulty.own_event_delay as usize;
        let ticks = play(&fight, level, TICKS);
        let caught = entries_into(&ticks, CAUGHT);
        assert!(!caught.is_empty(), "level {level} never landed its first move");
        let mut followed = 0;
        for contact in caught {
            // The move is over on the tick it touches, and its player is free to follow
            // it from the first tick: which it chooses to once it could know of the
            // contact, at its next decision.
            let left = (contact..ticks.len()).find(|at| ticks[*at].state != CAUGHT);
            let until = left.map_or(ticks.len(), |left| left + 1);
            let Some(pressed) = (contact..until).find(|at| ticks[*at].held.contains(PlayerButton::B)) else {
                continue;
            };
            assert!(
                pressed > contact + delay,
                "level {level} followed {} ticks after the contact",
                pressed - contact
            );
            assert!(
                pressed <= contact + 1 + delay + difficulty.decision_interval as usize,
                "level {level}"
            );
            assert_eq!(ticks[pressed].state, FOLLOW_UP, "level {level}");
            followed += 1;
        }
        assert!(followed > 0, "level {level} never followed what it caught");
        let counters = ticks.last().unwrap().counters;
        assert_eq!(
            counters.cancels_precommitted, 0,
            "nothing follows the first move itself"
        );
        assert_eq!(counters.cancels_confirmed, followed);
    }
}

/// For how many ticks the state of [`one_move`]'s attack lasts when it touches nothing: what
/// its catalog tells beforehand. Between the levels' own delays, so that a contact made as it
/// first hits is known sooner than that at the hardest level and later at the easiest.
const ONE_MOVE_TICKS: i32 = 30;

/// A character with one attack on `a`, which hits on [`FIRST_HITS_AT`] and holds nobody for
/// its hit. When `frees_on_contact` is so, touching ends it there and then and gives its
/// player control back, as a move does that a contact cancels.
fn one_move(frees_on_contact: bool) -> CharacterData {
    one_move_ending(frees_on_contact, &format!("Time >= {ONE_MOVE_TICKS}"), "")
}

/// The same, whose end its catalog can't tell beforehand: it lasts as long, counted in a
/// variable, which no file reading takes for time.
fn one_move_of_untold_length(frees_on_contact: bool) -> CharacterData {
    let counting = format!(
        "[State {FIRST_MOVE}, begin]\ntype = VarSet\ntrigger1 = Time = 0\nv = 1\nvalue = 0\n\
         [State {FIRST_MOVE}, count]\ntype = VarAdd\ntrigger1 = 1\nv = 1\nvalue = 1\n"
    );
    let character = one_move_ending(frees_on_contact, &format!("var(1) > {ONE_MOVE_TICKS}"), &counting);
    let attack = character
        .moves
        .moves()
        .iter()
        .find_map(|profile| character.moves.attack_of(profile))
        .expect("its attack is catalogued");
    assert!(!attack.known.duration, "its catalog tells no length");
    character
}

/// The character of [`one_move`], whose move ends when `ends_when` is so, with the lines of
/// `counting` before that.
fn one_move_ending(frees_on_contact: bool, ends_when: &str, counting: &str) -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"a\"\ncommand = a\ntime = 1\n\
         [Statedef -1]\n\
         [State -1, strike]\ntype = ChangeState\nvalue = {FIRST_MOVE}\ntriggerall = command = \"a\"\n\
         trigger1 = statetype = S && ctrl\n"
    );
    let freed = if frees_on_contact {
        format!("[State {FIRST_MOVE}, freed]\ntype = ChangeState\ntrigger1 = movecontact\nvalue = 0\nctrl = 1\n")
    } else {
        String::new()
    };
    let states = format!(
        "[Statedef {FIRST_MOVE}]\ntype = S\nmovetype = A\nphysics = S\nanim = {FIRST_MOVE}\nctrl = 0\n\
         velset = 0, 0\n\
         [State {FIRST_MOVE}, hit]\ntype = HitDef\ntrigger1 = Time = {FIRST_HITS_AT}\nattr = S, NA\n\
         damage = 10, 0\nhitflag = MAF\nguardflag = MA\npausetime = 0, 0\nground.velocity = 0\n\
         ground.hittime = 12\nguard.velocity = 0\nsparkno = -1\nguard.sparkno = -1\n\
         {freed}{counting}\
         [State {FIRST_MOVE}, done]\ntype = ChangeState\ntrigger1 = {ends_when}\nvalue = 0\nctrl = 1\n"
    );
    let mut character = character_with(&commands, &states, ACTIONS_OF_THE_CANCELLER);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// A character with one attack on `a` made from standing that takes its player up and down
/// again, as a jumping attack does, hits across the stage on [`FIRST_HITS_AT`], and holds
/// nobody for its hit. Touching sends its player straight down, so it lands soon after. Its
/// length is what a rehearsal measured of it, against a copy of itself, which nothing can
/// hit: the whole way up and down.
fn air_move() -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"a\"\ncommand = a\ntime = 1\n\
         [Statedef -1]\n\
         [State -1, strike]\ntype = ChangeState\nvalue = {FIRST_MOVE}\ntriggerall = command = \"a\"\n\
         trigger1 = statetype = S && ctrl\n\
         [Statedef -2]\n[State -2, untouchable]\ntype = NotHitBy\ntrigger1 = 1\nvalue = SCA\ntime = 1\n"
    );
    let states = format!(
        "[Statedef {FIRST_MOVE}]\ntype = A\nmovetype = A\nphysics = N\nanim = {FIRST_MOVE}\nctrl = 0\n\
         velset = 0, -8\n\
         [State {FIRST_MOVE}, fall]\ntype = VelAdd\ntrigger1 = 1\ny = 0.5\n\
         [State {FIRST_MOVE}, hit]\ntype = HitDef\ntrigger1 = Time = {FIRST_HITS_AT}\nattr = A, NA\n\
         damage = 10, 0\nhitflag = MAF\nguardflag = MA\npausetime = 0, 0\nground.velocity = 0\n\
         ground.hittime = 12\nguard.velocity = 0\nsparkno = -1\nguard.sparkno = -1\n\
         [State {FIRST_MOVE}, dropped]\ntype = VelSet\ntrigger1 = movecontact\ny = 16\n\
         [State {FIRST_MOVE}, floor]\ntype = PosSet\ntrigger1 = Vel Y > 0 && Pos Y >= 0\ny = 0\n\
         [State {FIRST_MOVE}, still]\ntype = VelSet\ntrigger1 = Vel Y > 0 && Pos Y >= 0\ny = 0\n\
         [State {FIRST_MOVE}, landed]\ntype = ChangeState\ntrigger1 = Vel Y = 0 && Pos Y >= 0 && Time > 0\n\
         value = 0\nctrl = 1\n"
    );
    let mut character = character_with(&commands, &states, ACTIONS_OF_THE_AIR_MOVE);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    mugen_ai::rehearse_moves(&mut character, synthetic_fight::GAME_WIDTH);
    character
}

/// Its pictures: a body, and an attack that reaches the other end of the stage, down to the
/// floor from where it is made.
const ACTIONS_OF_THE_AIR_MOVE: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
Clsn1: 1
 Clsn1[0] = 12, -30, 170, 40
0,0, 0,0, -1
";

/// The levels the move a contact frees is played at: the easiest, whose delay outlasts the
/// move, and the hardest, whose delay doesn't.
const FREED_LEVELS: [i32; 2] = [LOWEST_AI_LEVEL, HIGHEST_AI_LEVEL];
/// Long enough for the easiest level to set about the move a good many times.
const FREED_TICKS: usize = 3 * TICKS;

/// One time the move of [`one_move`] was made, in the ticks of a fight: when its state was
/// entered, when it touched, when it was left, and the first tick after that on which a
/// decision was made.
#[derive(Clone, Copy, Debug)]
struct OneMove {
    entered: usize,
    touched: Option<usize>,
    left: usize,
    decided: usize,
}

/// Every time the move was made in `ticks`, and over before the fight was left.
fn times_of_the_move(ticks: &[Tick]) -> Vec<OneMove> {
    let mut times = Vec::new();
    for entered in entries_into(ticks, FIRST_MOVE) {
        let Some(left) = (entered..ticks.len()).find(|at| ticks[*at].state != FIRST_MOVE) else {
            continue;
        };
        let touched = (entered..left).find(|at| ticks[*at].touched);
        // The decision that set about it may count on the tick it is entered.
        let decided =
            (entered + 1..ticks.len()).find(|at| ticks[*at].counters.decisions != ticks[at - 1].counters.decisions);
        if let Some(decided) = decided {
            times.push(OneMove {
                entered,
                touched,
                left,
                decided,
            });
        }
    }
    times
}

/// How many ticks after its state was entered the move of [`one_move`] is decided after,
/// when it touches nothing: at its ordinary end, once its player is seen free.
fn decided_after_a_miss(level: i32) -> usize {
    let fight = Fight {
        first: one_move(true),
        second: character_with("", NEVER_TOUCHED, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    let times = times_of_the_move(&play(&fight, level, FREED_TICKS));
    assert!(!times.is_empty(), "level {level} never made its move");
    let mut after = None;
    for time in &times {
        assert_eq!(time.touched, None, "nothing touches this one");
        assert_eq!(time.left - time.entered, ONE_MOVE_TICKS as usize, "level {level}");
        // Its player is seen free on the tick after it left the move.
        assert_eq!(time.decided, time.left + 1, "level {level}: {time:?}");
        assert!(after.is_none_or(|after| after == time.decided - time.entered));
        after = Some(time.decided - time.entered);
    }
    after.unwrap_or_else(|| unreachable!("there was one"))
}

#[test]
fn a_move_its_contact_frees_brings_no_choice_before_the_contact_is_known_or_the_move_would_have_ended() {
    let fight = Fight {
        first: one_move(true),
        second: character_with("", STANDS_AND_GETS_UP, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    let mut known_first = [0; 2];
    for (place, level) in FREED_LEVELS.into_iter().enumerate() {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let untouched = decided_after_a_miss(level);
        let ticks = play(&fight, level, FREED_TICKS);
        let times = times_of_the_move(&ticks);
        let freed: Vec<_> = times.iter().filter(|time| time.touched.is_some()).collect();
        assert!(!freed.is_empty(), "level {level} never landed its move");
        for time in freed {
            let touched = time.touched.unwrap_or_else(|| unreachable!("filtered"));
            // What a contact sets off runs on the tick after it: the move is left then.
            assert_eq!(time.left, touched + 1, "the contact ends the move at once");
            // It is shown the contact on the tick after, and may go by it `delay` ticks on;
            // or it decides when the move would have been over had it touched nothing, as
            // after a miss: whichever comes first, and no sooner.
            let known = touched + 1 + delay;
            let would_have_ended = time.entered + untouched;
            assert_eq!(
                time.decided,
                known.min(would_have_ended),
                "level {level}: {time:?}, the contact known on {known}, the move over on {would_have_ended}"
            );
            known_first[place] += (known < would_have_ended) as u32;
            // Until then it holds nothing: nothing was said beforehand to follow this move.
            for (at, tick) in ticks.iter().enumerate().take(time.decided).skip(time.left) {
                assert!(tick.held.is_empty(), "level {level}, tick {at}: {:?}", tick.held);
            }
        }
        // The counter of how soon a choice follows a contact counts those made while the
        // move would still have gone on, which is once the contact is known; one made when
        // the move would have been over anyway follows the move, not its contact.
        let counters = ticks.last().unwrap().counters;
        let soonest = counters.soonest_cancel_after_contact.ticks();
        let expected = (known_first[place] > 0).then_some(delay as u32);
        assert_eq!(soonest, expected, "level {level}");
    }
    // The hardest level knows of the contact before the move would have been over, and the
    // easiest doesn't.
    assert_eq!(known_first[0], 0, "the easiest level knew first");
    assert!(known_first[1] > 0, "the hardest level never knew first");
}

#[test]
fn an_ordinary_move_that_touches_is_decided_after_at_its_end_as_one_that_misses() {
    // The same move, which a contact doesn't end: touching, it lasts as long as missing,
    // since its hit holds nobody, and what comes next is decided as soon as after a miss.
    let fight = Fight {
        first: one_move(false),
        second: character_with("", STANDS_AND_GETS_UP, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    for level in FREED_LEVELS {
        let untouched = decided_after_a_miss(level);
        let ticks = play(&fight, level, FREED_TICKS);
        let touched: Vec<_> = times_of_the_move(&ticks)
            .into_iter()
            .filter(|time| time.touched.is_some())
            .collect();
        assert!(!touched.is_empty(), "level {level} never landed its move");
        for time in touched {
            assert_eq!(time.left - time.entered, ONE_MOVE_TICKS as usize, "level {level}");
            assert_eq!(time.decided - time.entered, untouched, "level {level}: {time:?}");
        }
    }
}

#[test]
fn an_air_attack_that_touches_and_lands_early_is_decided_after_on_landing_as_one_that_misses() {
    let character = air_move();
    let told = character
        .moves
        .moves()
        .iter()
        .find_map(|profile| character.moves.attack_of(profile))
        .filter(|attack| attack.known.duration)
        .expect("the rehearsal measured its length")
        .duration as usize;
    // A rehearsal each time: what it measures comes out the same every time.
    let against = |opponent: &str| Fight {
        first: air_move(),
        second: character_with("", opponent, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    for level in FREED_LEVELS {
        // Missing, it comes down at the end of its whole length, and what comes next is
        // decided as its player is seen free.
        let missed = times_of_the_move(&play(&against(NEVER_TOUCHED), level, FREED_TICKS));
        assert!(!missed.is_empty(), "level {level} never made its move");
        for time in &missed {
            assert_eq!(time.touched, None);
            assert_eq!(time.decided, time.left + 1, "level {level}: {time:?}");
        }
        // Touching, it lands long before that, sooner than its level knows of the contact,
        // and is decided after on landing all the same: landing ended it, not the contact.
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let touched: Vec<_> = times_of_the_move(&play(&against(STANDS_AND_GETS_UP), level, FREED_TICKS))
            .into_iter()
            .filter(|time| time.touched.is_some())
            .collect();
        assert!(!touched.is_empty(), "level {level} never landed its move");
        for time in touched {
            let contact = time.touched.unwrap_or_else(|| unreachable!("filtered"));
            assert!(
                time.left - time.entered < told,
                "level {level}: {time:?}, {told} ticks told"
            );
            assert!(time.left + 1 < contact + 1 + delay, "level {level}: {time:?}");
            assert_eq!(time.decided, time.left + 1, "level {level}: {time:?}");
        }
    }
}

#[test]
fn a_move_whose_length_its_catalog_does_not_tell_is_decided_after_with_nothing_held_for_its_contact() {
    let against = |frees_on_contact: bool, opponent: &str| Fight {
        first: one_move_of_untold_length(frees_on_contact),
        second: character_with("", opponent, synthetic_fight::ACTIONS),
        ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
    };
    for level in FREED_LEVELS {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        for frees_on_contact in [false, true] {
            // Missing or touching, it is decided after on the tick its player is seen free:
            // at its end, or on the tick its contact frees it, which its level doesn't know
            // of yet, the contact masked from that decision.
            let missed = times_of_the_move(&play(&against(frees_on_contact, NEVER_TOUCHED), level, FREED_TICKS));
            assert!(!missed.is_empty(), "level {level} never made its move");
            let ticks = play(&against(frees_on_contact, STANDS_AND_GETS_UP), level, FREED_TICKS);
            let touched: Vec<_> = times_of_the_move(&ticks)
                .into_iter()
                .filter(|time| time.touched.is_some())
                .collect();
            assert!(!touched.is_empty(), "level {level} never landed its move");
            for time in missed.iter().chain(&touched) {
                assert_eq!(
                    time.decided,
                    time.left + 1,
                    "level {level}, freed {frees_on_contact}: {time:?}"
                );
            }
            for time in &touched {
                let contact = time.touched.unwrap_or_else(|| unreachable!("filtered"));
                let lasted = time.left - time.entered;
                if frees_on_contact {
                    assert!(time.decided < contact + 1 + delay, "level {level}: {time:?}");
                } else {
                    assert_eq!(lasted, ONE_MOVE_TICKS as usize, "level {level}: {time:?}");
                }
            }
            // What is counted as following a contact still follows it no sooner than its
            // level knows of it: a cancel weighed while the move goes on.
            let counters = ticks.last().unwrap().counters;
            let soonest = counters.soonest_cancel_after_contact.ticks();
            assert!(
                soonest.is_none_or(|ticks| ticks as usize >= delay),
                "level {level}: {soonest:?}"
            );
        }
    }
}

#[test]
fn what_was_said_beforehand_is_pressed_on_its_tick_when_the_move_misses_too() {
    for level in LOWEST_CANCELLING_LEVEL..=HIGHEST_AI_LEVEL {
        // A follow-up whose command asks that the move before it touched: its button goes
        // in on the same tick as after a hit, and nothing comes of it.
        let ticks = play(
            &canceller_against_someone_nothing_touches(ONCE_IT_TOUCHED),
            level,
            TICKS,
        );
        assert!(contacts(&ticks).is_empty(), "nothing touches this one");
        let presses = sort_presses(&ticks, level);
        assert!(!presses.said_beforehand.is_empty(), "level {level} said no string");
        for after in &presses.said_beforehand {
            assert_eq!(*after, SAID_BEFOREHAND_PRESSED_AT, "level {level}");
        }
        assert!(entries_into(&ticks, FOLLOW_UP).is_empty(), "level {level}");
        let counters = ticks.last().unwrap().counters;
        assert_eq!(
            counters.cancels_confirmed, 0,
            "nothing touched, so nothing was chosen for it"
        );
        assert_eq!(counters.cancels_entered + counters.cancels_dealt, 0);
        assert_eq!(counters.follow_ups_never_came_out, counters.cancels_precommitted);
        assert_eq!(counters.follow_ups_came_out + counters.follow_ups_guarded, 0);
        check_the_counts(&counters, &presses, level);

        // One whose command asks for no contact comes out into the air, on that tick: with
        // no hit to hold its player, the button works as it goes in.
        let ticks = play(&canceller_against_someone_nothing_touches(ONCE_IT_STRUCK), level, TICKS);
        let presses = sort_presses(&ticks, level);
        assert!(!presses.said_beforehand.is_empty(), "level {level} said no string");
        let came_out = entries_into(&ticks, FOLLOW_UP);
        let entries = entries_into(&ticks, FIRST_MOVE);
        for at in &came_out {
            let entered = entries
                .iter()
                .rev()
                .find(|entry| *entry < at)
                .expect("a first move before it");
            assert_eq!(at - entered, SAID_BEFOREHAND_PRESSED_AT, "level {level}");
        }
        let counters = ticks.last().unwrap().counters;
        assert_eq!(counters.cancels_confirmed, 0);
        assert_eq!(came_out.len(), presses.said_beforehand.len(), "level {level}");
        assert_eq!(counters.cancels_entered as usize, came_out.len());
        assert_eq!(counters.follow_ups_never_came_out + counters.follow_ups_guarded, 0);
        check_the_counts(&counters, &presses, level);
    }
}

#[test]
fn a_follow_up_pressed_just_after_a_hit_comes_out_when_the_hit_lets_go() {
    let fight = canceller_against_someone_standing(60);
    let ticks = play(&fight, HIGHEST_AI_LEVEL, TICKS);
    let entries = entries_into(&ticks, FIRST_MOVE);
    let mut seen = 0;
    for at in 1..ticks.len() {
        let said = ticks[at].counters.cancels_precommitted != ticks[at - 1].counters.cancels_precommitted;
        if !said {
            continue;
        }
        let entered = *entries.iter().rev().find(|entry| **entry < at).expect("a first move");
        let came_out = (at..ticks.len())
            .find(|later| ticks[*later].state == FOLLOW_UP)
            .expect("it comes out");
        assert_eq!(came_out - entered, SAID_BEFOREHAND_PRESSED_AT + HIT_HOLDS_FOR);
        // The button stays down until its state is there, and no longer.
        assert!(ticks[at..came_out]
            .iter()
            .all(|tick| tick.held.contains(PlayerButton::B)));
        seen += 1;
    }
    assert!(seen > 0);
}

/// The states of someone knocked into a fall by every hit: the common state of falling,
/// which here lasts `fall_ticks` and is left by a command for the common state of
/// recovering in the air, as a character's files spell a recovery out.
const FALLING: i32 = 5050;
const RECOVERING: i32 = 5210;

fn faller(fall_ticks: i32) -> CharacterData {
    let commands = format!(
        "[Command]\nname = \"recovery\"\ncommand = x+y\ntime = 1\n\
         [Statedef -1]\n[State -1, 1]\ntype = Null\ntrigger1 = 0\n\
         [Statedef {FALLING}]\ntype = A\nmovetype = H\nphysics = N\n\
         [State {FALLING}, recover]\ntype = ChangeState\ntrigger1 = command = \"recovery\"\nvalue = {RECOVERING}\n\
         [State {FALLING}, floor]\ntype = ChangeState\ntrigger1 = Time >= {fall_ticks}\nvalue = 0\nctrl = 1\n\
         [Statedef {RECOVERING}]\ntype = A\nmovetype = I\nphysics = N\n\
         [State {RECOVERING}, done]\ntype = ChangeState\ntrigger1 = Time >= 4\nvalue = 0\nctrl = 1\n"
    );
    let mut character = character_with(&commands, "[Statedef 9000]\ntype = S\n", synthetic_fight::ACTIONS);
    character.catalog_moves(synthetic_fight::GAME_WIDTH);
    character
}

/// Someone who strikes across the stage every two seconds, with a hit that can't be guarded
/// and puts whoever it hits into their own state of falling.
fn knocks_down() -> CharacterData {
    let states = format!(
        "[Statedef -1]\n[State -1, attack]\ntype = ChangeState\n\
         trigger1 = RoundState = 2 && StateNo = 0 && Time >= 120\nvalue = 200\n\
         [Statedef 200]\ntype = S\nmovetype = A\nphysics = S\nanim = 200\nctrl = 0\n\
         [State 200, hit]\ntype = HitDef\ntrigger1 = Time = 1\nattr = S, NA\ndamage = 5, 0\nhitflag = MAF\n\
         pausetime = 0, 0\nground.velocity = 0\nair.velocity = 0, 0\nground.hittime = 10\nsparkno = -1\n\
         p2stateno = {FALLING}\np2getp1state = 0\n\
         [State 200, done]\ntype = ChangeState\ntrigger1 = Time >= 6\nvalue = 0\nctrl = 1\n"
    );
    character_with("", &states, ACTIONS_OF_THE_CANCELLER)
}

/// The ticks at the end of which its player had just gone into `state`.
fn entries_into(ticks: &[Tick], state: i32) -> Vec<usize> {
    (1..ticks.len())
        .filter(|at| ticks[*at].state == state && ticks[*at - 1].state != state)
        .collect()
}

#[test]
fn a_fall_over_before_the_hit_is_known_is_not_recovered_from_and_a_longer_one_is() {
    // The hardest level presses in nearly every fall, three to six ticks into it.
    let level = HIGHEST_AI_LEVEL;
    let delay = Difficulty::of_level(level).own_event_delay as usize;
    let falling_for = |fall_ticks: i32| {
        let fight = Fight {
            first: faller(fall_ticks),
            second: knocks_down(),
            ..Fight::new(STANDS_AND_GETS_UP, STANDS_AND_GETS_UP)
        };
        assert!(
            fight.first.moves.recovery().air.is_some(),
            "its files spell a recovery out"
        );
        play(&fight, level, TICKS)
    };
    // A fall shorter than the level takes to know of the hit: over and never pressed in.
    let short = falling_for(delay as i32 - 3);
    let falls = entries_into(&short, FALLING);
    assert!(falls.len() > 5, "{} falls", falls.len());
    assert!(
        entries_into(&short, RECOVERING).is_empty(),
        "it recovered from a short fall"
    );
    let counters = short.last().unwrap().counters;
    assert_eq!(counters.falls_with_a_way_out, falls.len() as u32);
    assert_eq!(counters.recoveries_tried, 0);
    assert!(
        short.iter().all(|tick| !tick.held.contains(PlayerButton::X)),
        "and it pressed nothing for it"
    );
    // A long one: recovered from, on the first tick the hit is known, which is past the
    // tick of the fall this level starts pressing at.
    let long = falling_for(4 * delay as i32);
    let falls = entries_into(&long, FALLING);
    let recoveries = entries_into(&long, RECOVERING);
    assert!(falls.len() > 5, "{} falls", falls.len());
    assert!(
        recoveries.len() * 10 >= falls.len() * 8,
        "{} recoveries of {} falls",
        recoveries.len(),
        falls.len()
    );
    for recovery in recoveries {
        let fall = *falls
            .iter()
            .rev()
            .find(|fall| **fall < recovery)
            .expect("a fall before it");
        // It is shown the fall on the tick after the hit, and may press `delay` ticks on.
        assert_eq!(
            recovery - fall,
            1 + delay,
            "a recovery {} ticks into its fall",
            recovery - fall
        );
    }
    let counters = long.last().unwrap().counters;
    assert_eq!(counters.soonest_recovery_after_spell.ticks(), Some(delay as u32));
}

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEEDS: [i32; 2] = [1_234_567, 20_260_062];
/// Longer than a match of three rounds that all run out the clock.
const LONGEST_MATCH: usize = 3 * 110 * 60;
/// The states a guarded hit puts a player in, standing, crouching and in the air.
const GUARDED_HIT_STATES: [i32; 3] = [150, 152, 154];

fn files() -> Option<FightFiles> {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap();
    Some(FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text(
            "fight.def",
            &read_text(&content.join("data").join("fight.def")).unwrap(),
        ),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(GAME_WIDTH, 480),
    })
}

/// Who plays the side of a stock fight that isn't the computer watched: a script, or the
/// computer at the same level.
#[derive(Clone, Copy, Debug)]
enum Against {
    Script(Tactic),
    Itself,
}

/// What one tick of a stock fight showed a computer player and what it did on it.
#[derive(Clone, Copy)]
struct Shown {
    /// What it was shown before the tick, and what it was doing then.
    sight: Sight,
    doing: Action,
    /// What it held on the tick, as the fight took it: left and right as they are.
    held: ButtonSet,
    /// Its counters before the tick and after.
    before: PlayerCounters,
    after: PlayerCounters,
    /// Whether the round was being fought, and on which side of it the other player stood.
    fought: bool,
    enemy_to_the_right: bool,
    /// How many attacks had reached its player by the end of the tick, taken or guarded.
    reached: u32,
}

/// Plays a match of stock KFM against itself with the computer at `level` on `side`, and
/// gives what every tick showed that computer player.
fn watch(files: &FightFiles, level: i32, side: usize, against: Against, seed: i32) -> Vec<Shown> {
    let other = 1 - side;
    let mut levels = [PERSON_AI_LEVEL; 2];
    levels[side] = level;
    if matches!(against, Against::Itself) {
        levels[other] = level;
    }
    let data: FightData = files.data().with_ai_levels(levels);
    let mut state = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut script = match against {
        Against::Script(tactic) => Some(TacticScript::new(tactic, seed)),
        Against::Itself => None,
    };
    let mut shown = Vec::new();
    for _ in 0..LONGEST_MATCH {
        let seat = *computers
            .seats()
            .iter()
            .find(|seat| seat.slot as usize == side)
            .expect("the computer plays this side");
        let sight = seat.sees(&state, &data);
        let fought = state.is_fought();
        let mut held = [ButtonSet::EMPTY; 2];
        if let Some(script) = &mut script {
            held[other] = script.next_buttons(&state, &data, other);
        }
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        let (me, them) = (&state.players[side], &state.players[other]);
        shown.push(Shown {
            sight,
            doing: seat.player.plan().action,
            held: state.input.players[side].held,
            before: seat.player.counters,
            after: computers.player(side).expect("it still plays").counters,
            fought,
            enemy_to_the_right: them.position.x > me.position.x,
            reached: me.get_hit.times_reached,
        });
        if state.score.is_over() {
            break;
        }
    }
    shown
}

/// What a level's matches came to, for the checks that something happened at all.
#[derive(Default)]
struct Happened {
    interruptions: u32,
    weighed_after_one: u32,
    cancels: u32,
    said_beforehand: u32,
    came_out: u32,
    guarded: u32,
    never_came_out: u32,
    /// Of those that never came out, the ones whose move before had touched.
    never_though_touched: u32,
    recoveries: u32,
    hits_told: u32,
}

/// Goes through what a match showed a computer player of `level` and holds what it did
/// against what it was shown: every interruption and every contact is dated here, from
/// the sights alone, and nothing may follow one sooner than the level's delay: a contact, the
/// beginning of a fall, and the oldest interruption since something was last weighed, which
/// whatever is weighed answers with every one after it.
fn check(shown: &[Shown], level: i32, happened: &mut Happened) {
    let delay = Difficulty::of_level(level).own_event_delay as u32;
    // How many ticks ago, on the tick at hand, it was last interrupted, the spell it is in
    // began, and the move it is in touched. `None` for what hasn't happened.
    let (mut interrupted, mut spell, mut contact): (Option<u32>, Option<u32>, Option<u32>) = (None, None, None);
    // And the oldest interruption since something was last weighed.
    let mut unanswered: Option<u32> = None;
    // And how many ticks ago a move of its own last touched, in that move still or not.
    let mut last_contact: Option<u32> = None;
    // Whether its move was seen to have touched since the last follow-up said beforehand
    // went in.
    let mut touched_since_said = false;
    let (mut was_helpless, mut was_touching, mut state_before) = (false, false, (0, 0));
    for (at, tick) in shown.iter().enumerate() {
        let me = &tick.sight.me;
        if !tick.fought {
            (interrupted, spell, contact, last_contact, unanswered) = (None, None, None, None, None);
            (was_helpless, was_touching) = (false, false);
            continue;
        }
        let helpless = me.is_helpless();
        let began = helpless && !was_helpless;
        if began {
            spell = Some(0);
        } else if !helpless {
            spell = None;
        }
        if began || tick.sight.struck {
            interrupted = Some(0);
            unanswered = unanswered.or(Some(0));
            happened.interruptions += 1;
        }
        let new_state = (me.body.state, me.body.state_time);
        let in_a_new_state = new_state.0 != state_before.0 || new_state.1 < state_before.1;
        if me.move_contact && (!was_touching || in_a_new_state) {
            contact = Some(0);
            last_contact = Some(0);
        } else if !me.move_contact {
            contact = None;
        }
        (was_helpless, was_touching, state_before) = (helpless, me.move_contact, new_state);

        let (before, after) = (&tick.before, &tick.after);
        if after.cells_weighed != before.cells_weighed {
            assert!(
                unanswered.is_none_or(|ticks| ticks >= delay),
                "level {level}, tick {at}: weighed something {unanswered:?} ticks after the oldest interruption it answers"
            );
            happened.weighed_after_one += interrupted.is_some() as u32;
            unanswered = None;
        }
        // A move chosen to follow the state its player is in: no sooner after a contact
        // than that could be known, whether the move that touched goes on or the contact
        // took its player out of it. One said with the plan is no choice made on this
        // tick, and may go in before anything touched.
        if after.cancels_confirmed != before.cancels_confirmed {
            assert!(
                last_contact.is_none_or(|ticks| ticks >= delay),
                "level {level}, tick {at}: pressed a cancel {last_contact:?} ticks after a move of its own touched"
            );
            assert!(
                !me.move_contact || contact.is_some_and(|ticks| ticks >= delay),
                "level {level}, tick {at}: pressed a cancel {contact:?} ticks after its move touched"
            );
            happened.cancels += 1;
        }
        if after.cancels_precommitted != before.cancels_precommitted {
            assert_eq!(after.cells_weighed, before.cells_weighed, "nothing is weighed for it");
            assert_eq!(after.decisions, before.decisions, "level {level}, tick {at}");
            happened.said_beforehand += 1;
            touched_since_said = false;
        }
        touched_since_said |= me.move_contact;
        if after.follow_ups_never_came_out != before.follow_ups_never_came_out {
            happened.never_though_touched += touched_since_said as u32;
        }
        if after.recoveries_tried != before.recoveries_tried {
            assert!(
                spell.is_some_and(|ticks| ticks >= delay),
                "level {level}, tick {at}: pressed a recovery {spell:?} ticks into the spell"
            );
            happened.recoveries += 1;
        }
        // A hit is told on the tick after it reached its player, and only then.
        if at > 0 && shown[at - 1].fought {
            let reached = shown[at - 1].reached != shown.get(at.wrapping_sub(2)).map_or(0, |earlier| earlier.reached);
            if at > 1 {
                assert_eq!(
                    tick.sight.struck, reached,
                    "level {level}, tick {at}: a hit that reached it is told on the next tick"
                );
            }
            happened.hits_told += tick.sight.struck as u32;
        }
        for since in [
            &mut interrupted,
            &mut spell,
            &mut contact,
            &mut last_contact,
            &mut unanswered,
        ] {
            *since = since.map(|ticks| ticks + 1);
        }
    }
    // The player's own counts say the same.
    let Some(last) = shown.last() else { return };
    let counters = &last.after;
    assert_eq!(
        counters.cancels_tried,
        counters.cancels_confirmed + counters.cancels_precommitted
    );
    let became = counters.follow_ups_came_out + counters.follow_ups_guarded + counters.follow_ups_never_came_out;
    assert!(became <= counters.cancels_precommitted, "level {level}");
    happened.came_out += counters.follow_ups_came_out;
    happened.guarded += counters.follow_ups_guarded;
    happened.never_came_out += counters.follow_ups_never_came_out;
    for soonest in [
        last.after.soonest_choice_after_interruption,
        last.after.soonest_cancel_after_contact,
        last.after.soonest_recovery_after_spell,
    ] {
        assert!(
            soonest.ticks().is_none_or(|ticks| ticks >= delay),
            "level {level}: {soonest:?}"
        );
    }
}

#[test]
fn at_every_level_nothing_follows_what_happened_to_its_own_player_sooner_than_it_could_know() {
    let Some(files) = files() else { return };
    let opponents = [
        Against::Script(Tactic::Pressure),
        Against::Script(Tactic::FiresAndBacksOff),
        Against::Itself,
    ];
    let mut cancels_at_some_level = 0;
    let mut said_at_some_level = 0;
    let mut recovered_at_some_level = 0;
    for level in LOWEST_AI_LEVEL..=HIGHEST_AI_LEVEL {
        let mut happened = Happened::default();
        for against in opponents {
            for (side, seed) in SEEDS.into_iter().enumerate() {
                let shown = watch(&files, level, side, against, seed);
                check(&shown, level, &mut happened);
            }
        }
        eprintln!(
            "level {level}: {} interruptions, weighed after one {} times, {} cancels chosen after a contact, {} said \
             beforehand ({} came out, {} guarded, {} never came out, {} of them though the move before touched), \
             {} recoveries pressed, {} hits told",
            happened.interruptions,
            happened.weighed_after_one,
            happened.cancels,
            happened.said_beforehand,
            happened.came_out,
            happened.guarded,
            happened.never_came_out,
            happened.never_though_touched,
            happened.recoveries,
            happened.hits_told
        );
        assert!(
            happened.interruptions > 0 && happened.weighed_after_one > 0,
            "level {level}"
        );
        assert!(happened.hits_told > 0, "level {level} was never hit");
        cancels_at_some_level += happened.cancels;
        said_at_some_level += happened.said_beforehand;
        recovered_at_some_level += happened.recoveries;
        if level < LOWEST_CANCELLING_LEVEL {
            assert_eq!(
                happened.cancels + happened.said_beforehand,
                0,
                "level {level} cancels nothing"
            );
        }
    }
    assert!(cancels_at_some_level > 0, "no level pressed a cancel");
    assert!(said_at_some_level > 0, "no level said a string beforehand");
    assert!(recovered_at_some_level > 0, "no level pressed a recovery");
}

/// What a guard's buttons are, whichever side it is held toward: whether a direction along
/// the floor is held, whether down is, and whatever else.
fn guard_shape(held: ButtonSet) -> (bool, ButtonSet) {
    let sideways = [PlayerButton::Left, PlayerButton::Right];
    (
        held.contains_any(held.only(&sideways)),
        held.difference(held.only(&sideways)),
    )
}

#[test]
fn a_guard_held_when_a_hit_is_guarded_stays_held_until_the_hit_is_known() {
    let Some(files) = files() else { return };
    // As far back as the easiest level sees, the other player has to have stayed on its
    // side: a guard is held away from where the opponent is seen.
    let look_back = Difficulty::of_level(LOWEST_AI_LEVEL).observation_delay as usize + 2;
    // Against an opponent that makes its farthest attack again the moment it can: each level
    // guards some of those with its guard up. Against one that walks in pressing, the hardest
    // strikes first instead, and there is no such hit to keep a guard through.
    for level in [4, HIGHEST_AI_LEVEL] {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let (mut guards_kept, mut same_buttons) = (0, 0);
        for (side, seed) in SEEDS.into_iter().enumerate() {
            let shown = watch(&files, level, side, Against::Script(Tactic::Repeat), seed);
            for at in look_back..shown.len().saturating_sub(delay) {
                let (before, now) = (&shown[at - 1], &shown[at]);
                // A hit guarded out of being free, with a guard up on the tick before.
                let guarded = now.sight.struck
                    && GUARDED_HIT_STATES.contains(&now.sight.me.body.state)
                    && now.sight.me.is_helpless()
                    && !before.sight.me.is_helpless();
                let guarding = matches!(before.doing, Action::GuardBack | Action::GuardLow);
                let window = &shown[at - look_back..at + delay];
                let stayed = window
                    .iter()
                    .all(|tick| tick.fought && tick.enemy_to_the_right == now.enemy_to_the_right);
                if !(guarded && guarding && stayed) || before.held.is_empty() {
                    continue;
                }
                // Until the hit is known it goes on guarding as it was, whether it can do
                // anything meanwhile or not: away from where it sees the other player, which
                // is the same buttons while that one is seen on the same side.
                for (ticks, later) in shown[at..at + delay].iter().enumerate() {
                    assert_eq!(
                        guard_shape(later.held),
                        guard_shape(before.held),
                        "level {level}, tick {at}: {ticks} ticks after a guarded hit"
                    );
                    same_buttons += (later.held == before.held) as u32;
                }
                guards_kept += 1;
            }
        }
        eprintln!(
            "level {level}: {guards_kept} guards kept through a guarded hit, the very same buttons on {same_buttons} \
             ticks of {}",
            guards_kept * delay as u32
        );
        assert!(guards_kept > 0, "level {level} never guarded a hit with its guard up");
        assert!(same_buttons * 10 >= guards_kept * delay as u32 * 9, "level {level}");
    }
}
