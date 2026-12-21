//! Kung Fu Man, Kung Fu Man 720 and Kung Fu Man again, in turns, against Kung Fu Man 720 alone:
//! the computer plays them through a whole match, members coming in as they lose. Runs only when
//! `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::Path;

use mugen_ai::{enemy_identity, CharacterBriefs, ComputerSeats, Policy};
use mugen_expressions::cell;
use mugen_fight::{Controller, FightData, FightScreenDefinition, FightState, TeamMember, Teams};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_text::TextFile;

use fight_files::{read_stage, stock_definition, FightFiles};
use rehearsed_files::read_character;
use scripted_fight::{new_fight, turns_data, TICKS, TURNS_MEMBERS};

/// The slots of the two root players.
const P1: usize = 0;
const P2: usize = 1;
/// The levels the computer plays each side at: the lone player is the stronger, so that members
/// come in.
const MEMBER_LEVEL: i32 = 2;
const SINGLE_LEVEL: i32 = 8;
/// The life both Kung Fu Men's constants give.
const CHARACTER_LIFE: i32 = 1000;
/// Long enough for the computer to finish a match of short rounds.
const MATCH_TICKS: usize = 4 * TICKS;

fn files(content: &Path) -> FightFiles {
    let read = |name: &str| read_character(content, &stock_definition(content, name), 640).unwrap();
    FightFiles {
        stage: read_stage(content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read("kfm"),
        second: read("kfm720"),
        game_size: Size::new(640, 480),
    }
}

/// Three in turns against one, the computer on every one.
fn all_computer(data: FightData) -> FightData {
    let data = turns_data(data);
    let members = TURNS_MEMBERS.map(|character| TeamMember {
        character,
        palette_number: 1,
        controller: Controller::Computer { level: MEMBER_LEVEL },
    });
    let mut teams = Teams::versus().with_turns(0, &members);
    teams.roots_mut()[P2].controller = Controller::Computer { level: SINGLE_LEVEL };
    FightData { teams, ..data }
}

/// Whoever is P1 now: its character and `ID`.
fn p1(state: &FightState) -> (usize, i32) {
    (state.players[P1].character, state.players[P1].cells[cell::ID])
}

#[test]
fn the_computer_plays_three_in_turns_through_a_match() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = all_computer(files.data());
    let mut state = new_fight(data);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    assert_eq!(state.score.wins_needed, [2, 3]);
    // A member in turns starts with its character's life; the lone player it faces has
    // `Team.1VS2Life` percent of its own, 150 by default.
    let life = |state: &FightState, slot: usize| state.players[slot].life_maximum();
    assert_eq!(life(&state, P1), CHARACTER_LIFE);
    assert_eq!(state.players[P1].life(), CHARACTER_LIFE);
    assert_eq!(life(&state, P2), CHARACTER_LIFE * 3 / 2);
    assert_eq!(state.players[P2].life(), CHARACTER_LIFE * 3 / 2);
    let mut seen = vec![p1(&state)];
    // What the lone player's computer is told its enemy is, and what the members' is told
    // theirs is.
    let mut named = vec![enemy_identity(&state, &data, P1)];
    let lone = enemy_identity(&state, &data, P2);
    assert_ne!(named[0], lone);
    for _ in 0..MATCH_TICKS {
        let power = state.players[P1].power();
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        let name = enemy_identity(&state, &data, P1);
        if p1(&state) != *seen.last().unwrap() {
            seen.push(p1(&state));
            assert!(!named.contains(&name), "a member that comes in is another enemy");
            named.push(name);
            assert_eq!(state.players[P1].power(), power, "the power of the one before");
            assert_eq!(state.players[P1].life(), life(&state, P1), "full life");
            assert_eq!(state.players[P1].cells[cell::ROUNDS_EXISTED], 0);
        }
        assert_eq!(Some(&name), named.last(), "and the same enemy for as long as it fights");
        assert_eq!(enemy_identity(&state, &data, P2), lone, "whoever it faces");
        if state.score.is_over() {
            break;
        }
    }
    assert!(state.score.is_over(), "the match ended");
    assert!(seen.len() > 1, "a member came in: {seen:?}");
    let characters: Vec<usize> = seen.iter().map(|(character, _)| *character).collect();
    assert_eq!(characters, TURNS_MEMBERS[..seen.len()], "in the order they were picked");
    let ids: Vec<i32> = seen.iter().map(|(_, id)| *id).collect();
    assert!(
        ids.windows(2).all(|pair| pair[1] > pair[0]),
        "each a new player: {ids:?}"
    );
    let progress = state.score.teams[0];
    assert_eq!(progress.knocked_out().len(), seen.len() - 1);
    let wins = state.score.wins;
    match state.score.winner {
        Some(0) => assert!(wins[0] >= 2),
        _ => assert_eq!(wins[1], 3, "one win a member"),
    }
}
