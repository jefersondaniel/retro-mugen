//! What a computer player learned of the character a person plays goes on to the next fight:
//! the computer of that fight starts from it when the person plays the same character, and
//! afresh when they chose another. In a fight in turns it is kept member by member. Runs only
//! when `RETRO_MUGEN_CONTENT` names the stock content.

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

use mugen_ai::{CharacterBriefs, ComputerSeats, HabitsOfPeople, OpponentHabits, Policy};
use mugen_fight::{Controller, FightData, FightScreenDefinition, FightState, HIGHEST_AI_LEVEL};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_text::TextFile;

use fight_files::{read_stage, stock_definition, FightFiles};
use rehearsed_files::read_character;
use scripted_fight::{turns_data, TURNS_MEMBERS};

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
/// The slots of the person's player and of the computer's.
const PERSON: usize = 0;
const COMPUTER: usize = 1;
/// The side each plays: a person is 0 among the levels, as `AILevel` answers.
const PERSON_AGAINST_COMPUTER: [i32; 2] = [0, HIGHEST_AI_LEVEL];
/// Twenty seconds: an intro, and a good part of a round.
const WATCHED_TICKS: usize = 60 * 20;
/// Long enough for the hardest level to knock out three members that do nothing.
const TURNS_TICKS: usize = 60 * 120;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// The stock content with `person` against `computer`, by their folders' names.
fn files(person: &str, computer: &str) -> Option<FightFiles> {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let read = |name: &str| read_character(&content, &stock_definition(&content, name), GAME_WIDTH).unwrap();
    Some(FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read(person),
        second: read(computer),
        game_size: Size::new(GAME_WIDTH, 480),
    })
}

/// The digest of the move catalog of the character in `slot` now.
fn digest_of(data: &FightData, seated: &Seated, slot: usize) -> u64 {
    data.characters.get(seated.state.players[slot].character).moves.digest()
}

/// A fight with its computer players, which are saved and compared with it.
#[derive(PartialEq, Debug)]
struct Seated {
    state: FightState,
    computers: ComputerSeats,
}

impl Seated {
    /// A fight of `data` from `seed`, its computer players knowing `habits`.
    fn new(data: FightData, seed: i32, habits: HabitsOfPeople) -> Self {
        let state = FightState::new(data, Random::new(seed), ROUND_TIME);
        let computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive).knowing_people_of(data, habits);
        Self { state, computers }
    }

    fn tick(&mut self, data: &FightData, briefs: &CharacterBriefs) {
        self.state.tick_with(data, NOTHING, &mut self.computers.lent(briefs));
    }

    fn habits_of_people(&self) -> HabitsOfPeople {
        self.computers.habits_of_people()
    }
}

impl Clone for Seated {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            computers: self.computers.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.state.clone_from(&source.state);
        self.computers.clone_from(&source.computers);
    }
}

/// What the computer's player holds of its opponent's habits.
fn computers_habits(seated: &Seated) -> OpponentHabits {
    seated
        .computers
        .player(COMPUTER)
        .expect("the computer plays it")
        .opponent_habits()
}

/// A fight of `data` from `seed`, its computer players knowing `habits`, after someone who
/// presses nothing was watched for `ticks`.
fn watched(data: FightData, seed: i32, habits: HabitsOfPeople, ticks: usize) -> Seated {
    let mut seated = Seated::new(data, seed, habits);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..ticks {
        seated.tick(&data, &briefs);
    }
    seated
}

#[test]
fn the_computer_of_the_next_fight_starts_from_what_the_last_learned_of_the_person() {
    let Some(files) = files("kfm", "kfm720") else { return };
    let data = files.data().with_ai_levels(PERSON_AGAINST_COMPUTER);
    let first = watched(data, 11, HabitsOfPeople::default(), WATCHED_TICKS);
    let person = digest_of(&data, &first, PERSON);
    let learned = first.habits_of_people();
    let of_the_person = learned.of_character(person).expect("something learned of the person");
    assert_ne!(
        of_the_person,
        OpponentHabits::of_character(person),
        "something was counted"
    );
    assert_eq!(of_the_person, computers_habits(&first));

    // The next fight, from another seed: its computer knows them from its first tick, and
    // an intro adds nothing to them.
    let next = watched(data, 22, learned, 1);
    assert_eq!(computers_habits(&next), of_the_person);
    let afresh = watched(data, 22, HabitsOfPeople::default(), 1);
    assert_eq!(computers_habits(&afresh), OpponentHabits::of_character(person));
    assert_ne!(next, afresh);
    // And it goes on learning from there: what the fight ends with isn't what it started with.
    let next = watched(data, 22, learned, WATCHED_TICKS);
    let learned_since = next.habits_of_people().of_character(person).unwrap();
    assert_ne!(learned_since, of_the_person);

    // The same start gives the same fight, and going back in it too.
    let again = watched(data, 22, learned, WATCHED_TICKS);
    assert_eq!(again, next);
    let mut gone_back = watched(data, 22, learned, WATCHED_TICKS / 2);
    let briefs = CharacterBriefs::of_fight(&data);
    let saved = gone_back.clone();
    for _ in 0..WATCHED_TICKS / 4 {
        gone_back.tick(&data, &briefs);
    }
    gone_back.clone_from(&saved);
    for _ in 0..WATCHED_TICKS - WATCHED_TICKS / 2 {
        gone_back.tick(&data, &briefs);
    }
    assert_eq!(gone_back, next);
}

#[test]
fn someone_who_chose_another_character_starts_afresh() {
    let Some(files) = files("kfm", "kfm720") else { return };
    let data = files.data().with_ai_levels(PERSON_AGAINST_COMPUTER);
    let first = watched(data, 11, HabitsOfPeople::default(), WATCHED_TICKS);
    let learned = first.habits_of_people();
    assert!(!learned.is_empty());

    let Some(other_files) = self::files("kfm720", "kfm720") else {
        return;
    };
    let other = other_files.data().with_ai_levels(PERSON_AGAINST_COMPUTER);
    let next = watched(other, 22, learned, 1);
    let person = digest_of(&other, &next, PERSON);
    assert_ne!(person, digest_of(&data, &first, PERSON), "another character");
    assert!(next
        .habits_of_people()
        .of_character(digest_of(&data, &first, PERSON))
        .is_none());
    assert_eq!(computers_habits(&next), OpponentHabits::of_character(person));
}

#[test]
fn nothing_is_kept_of_a_character_the_computer_plays() {
    let Some(files) = files("kfm", "kfm720") else { return };
    let data = files.data().with_ai_levels([HIGHEST_AI_LEVEL; 2]);
    let state = watched(data, 11, HabitsOfPeople::default(), WATCHED_TICKS);
    assert_ne!(
        computers_habits(&state),
        OpponentHabits::of_character(digest_of(&data, &state, PERSON)),
        "it learned of its opponent"
    );
    assert!(state.habits_of_people().is_empty(), "which no person plays");
}

#[test]
fn in_a_fight_in_turns_what_was_learned_of_a_member_is_kept_for_when_its_character_is_met_again() {
    let Some(files) = files("kfm", "kfm720") else { return };
    // Three members a person plays, the first character, the second and the first again,
    // against the computer alone.
    let mut data = turns_data(files.data());
    data.teams.roots_mut()[COMPUTER].controller = Controller::Computer {
        level: HIGHEST_AI_LEVEL,
    };
    let mut state = Seated::new(data, 11, HabitsOfPeople::default());
    let briefs = CharacterBriefs::of_fight(&data);
    let first_character = digest_of(&data, &state, PERSON);
    let mut met = vec![state.state.players[PERSON].character];
    let mut kept_of_the_first = None;
    for _ in 0..TURNS_TICKS {
        let before = state.habits_of_people();
        state.tick(&data, &briefs);
        let character = state.state.players[PERSON].character;
        if character == *met.last().unwrap() {
            continue;
        }
        met.push(character);
        // The computer is shown the new member on the tick after it came in.
        state.tick(&data, &briefs);
        let now = digest_of(&data, &state, PERSON);
        match met.len() {
            2 => {
                assert_ne!(now, first_character, "the second member is another character");
                // What was learned of the first is kept, and nothing is known of this one.
                kept_of_the_first = state.habits_of_people().of_character(first_character);
                assert_eq!(kept_of_the_first, before.of_character(first_character));
                assert_ne!(kept_of_the_first, Some(OpponentHabits::of_character(first_character)));
                assert_eq!(computers_habits(&state), OpponentHabits::of_character(now));
            }
            _ => {
                assert_eq!(now, first_character, "the third is the first's character");
                // The computer goes on from what it knew of that character.
                assert_eq!(Some(computers_habits(&state)), kept_of_the_first);
                break;
            }
        }
    }
    assert_eq!(met, TURNS_MEMBERS, "every member was met");
}
