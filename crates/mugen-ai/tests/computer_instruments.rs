//! The instruments a computer player is measured with, on stock KFM: what it counts of its
//! own decisions, made free or helpless, and what is seen of it from outside when it is
//! knocked off its feet, agree with each other against a scripted opponent that harasses it;
//! that opponent plays the same from the same seed; and two against two, every seat is
//! counted.
//!
//! The parts of the instruments that need no fight are tested where they are written, and
//! run from here: the files are the strength harness's own.
//!
//! The fights run only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/play_profile.rs"]
#[allow(dead_code)]
mod play_profile;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../examples/support/team_strength.rs"]
#[allow(dead_code)]
mod team_strength;
#[path = "../examples/support/test_tactics.rs"]
#[allow(dead_code)]
mod test_tactics;

use mugen_ai::{CharacterBriefs, ComputerSeats, PlayerCounters, Policy, RestRule};
use mugen_fight::{
    FightData, FightRules, FightScreenDefinition, FightState, RoundPhase, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL,
};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use play_profile::{PlayProfile, ProfileWatch};
use rehearsed_files::read_character;
use team_strength::{play_teams, TeamSetting};
use test_tactics::{Tactic, TacticScript};

const GAME_WIDTH: u32 = 640;
const ROUND_TIME: i32 = 99;
const SEEDS: [i32; 2] = [1_234_567, 20_260_062];
/// The levels played: the easiest, the one a game starts at, and the hardest.
const LEVELS: [i32; 3] = [1, 4, HIGHEST_AI_LEVEL];
/// Longer than a match of three rounds that all run out the clock.
const LONGEST_MATCH: usize = 3 * 110 * 60;
/// How long each harassing script is played for when only whether it plays the same twice
/// is asked: half a minute.
const REPEATED_TICKS: usize = 30 * 60;
/// What the computer plays at against a script played twice.
const MIDDLE: i32 = 4;
/// The fewest attacks the harassing script made in the matches of a level, or it showed
/// nothing.
const LEAST_ATTACKS: u32 = 20;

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

/// What the matches of the computer against a script came to.
#[derive(Default)]
struct Measured {
    counters: PlayerCounters,
    computer: PlayProfile,
    script: PlayProfile,
    /// Decisions whose note said helpless, and those whose note disagreed with the counter
    /// that went up for them.
    noted_helpless: u32,
    notes_disagreeing: u32,
}

/// Plays `tactic` against the computer at `level`, from every seed and with the computer on
/// either side.
fn measure(files: &FightFiles, level: i32, tactic: Tactic) -> Measured {
    let mut measured = Measured::default();
    for seed in SEEDS {
        for computer_side in 0..2 {
            let script_side = 1 - computer_side;
            let mut levels = [PERSON_AI_LEVEL; 2];
            levels[computer_side] = level;
            let data: FightData = files.data().with_ai_levels(levels);
            let mut state =
                FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
            let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
            let briefs = CharacterBriefs::of_fight(&data);
            let mut script = TacticScript::new(tactic, seed);
            let mut watches = [ProfileWatch::default(), ProfileWatch::default()];
            let mut last = PlayerCounters::default();
            for _ in 0..LONGEST_MATCH {
                let mut held = [ButtonSet::EMPTY; 2];
                held[script_side] = script.next_buttons(&state, &data, script_side);
                state.tick_with(&data, held, &mut computers.lent(&briefs));
                let roots = state.players.roots();
                for (side, watch) in watches.iter_mut().enumerate() {
                    let catalog = &data.characters.get(roots[side].character).moves;
                    watch.watch(&roots[side], catalog, state.round.phase() == RoundPhase::Fight);
                }
                let player = computers.player(computer_side).expect("the computer plays this side");
                let counters = player.counters;
                if counters.decisions != last.decisions {
                    let helpless = counters.decisions_helpless != last.decisions_helpless;
                    let noted = player.notes().decision.helpless;
                    measured.noted_helpless += noted as u32;
                    // A cancel is decided on the tick of another decision at most, so one
                    // decision a tick is the rule, and its note is of it.
                    let one_decision = counters.decisions == last.decisions + 1;
                    measured.notes_disagreeing += (one_decision && noted != helpless) as u32;
                }
                last = counters;
                if state.score.is_over() {
                    break;
                }
            }
            let total = &mut measured.counters;
            total.decisions += last.decisions;
            total.decisions_free += last.decisions_free;
            total.decisions_helpless += last.decisions_helpless;
            total.opponent_changes += last.opponent_changes;
            total.ticks_seeing_nobody += last.ticks_seeing_nobody;
            total.outcomes_given_up += last.outcomes_given_up;
            total.wake_up_choices += last.wake_up_choices;
            total.falls_with_a_way_out += last.falls_with_a_way_out;
            total.recoveries_tried += last.recoveries_tried;
            total.ground_recoveries += last.ground_recoveries;
            total.air_recoveries += last.air_recoveries;
            measured.computer.add(&watches[computer_side].profile());
            measured.script.add(&watches[script_side].profile());
        }
    }
    measured
}

#[test]
fn against_someone_who_fires_and_backs_off_the_counts_of_a_computer_player_agree() {
    let Some(files) = files() else { return };
    let mut chosen_for_getting_up = 0;
    let mut falls_at_any_level = 0;
    for level in LEVELS {
        let measured = measure(&files, level, Tactic::FiresAndBacksOff);
        let counters = measured.counters;
        let (computer, script) = (measured.computer, measured.script);
        eprintln!(
            "level {level}: decisions {} free {} helpless {} | {} | they: {}",
            counters.decisions,
            counters.decisions_free,
            counters.decisions_helpless,
            computer.falls_line(),
            script.line()
        );
        assert!(
            script.attacks >= LEAST_ATTACKS,
            "the script attacked {} times",
            script.attacks
        );
        // Every decision is one or the other, and the note of each says which.
        assert!(counters.decisions > 0);
        assert_eq!(
            counters.decisions_free + counters.decisions_helpless,
            counters.decisions
        );
        assert!(
            counters.decisions_free > 0,
            "it was free at its first decision at least"
        );
        assert_eq!(measured.notes_disagreeing, 0);
        assert!(measured.noted_helpless <= counters.decisions_helpless);
        // One opponent, of its own character: who it is shown never changes, and what it
        // remembers of it is never forgotten.
        assert_eq!(counters.opponent_changes, 0);
        assert_eq!(counters.ticks_seeing_nobody, 0);
        // And every action is summed up against the one enemy it was chosen against.
        assert_eq!(counters.outcomes_given_up, 0);
        // What is seen from outside: a fall reaches the floor or is recovered from at most
        // once, and nobody lies down or is hit for longer than the fight.
        let recoveries = computer.air_recoveries + computer.ground_recoveries;
        assert!(
            recoveries <= computer.falls,
            "{recoveries} recoveries of {} falls",
            computer.falls
        );
        assert!(computer.falls_to_the_floor <= computer.falls);
        assert!(computer.falls_to_the_floor + recoveries <= computer.falls);
        assert!(computer.hit_ticks <= computer.get_hit_ticks);
        assert!(
            computer.get_hit_ticks <= computer.no_control_ticks,
            "nobody being hit has control"
        );
        assert!(computer.lying_ticks <= computer.fought_ticks);
        assert!(computer.no_control_ticks <= computer.fought_ticks);
        // Someone who was never hit decided nothing helpless, and someone who never lay
        // down never fell to the floor.
        assert!(computer.get_hit_ticks + computer.lying_ticks > 0 || counters.decisions_helpless == 0);
        assert!(computer.lying_ticks > 0 || computer.falls_to_the_floor == 0);
        // While it can do nothing it decides only what to do once it can, and that is counted
        // as made helpless only when it was hit again before it was seen up.
        assert!(counters.decisions_helpless <= counters.wake_up_choices);
        chosen_for_getting_up += counters.wake_up_choices;
        falls_at_any_level += computer.falls;
    }
    // Or the fights showed nothing of what is counted.
    assert!(chosen_for_getting_up > 0, "no level was ever hit");
    assert!(falls_at_any_level > 0, "no level ever fell");
}

#[test]
fn knocked_off_its_feet_the_computer_recovers_as_often_as_its_level_says_and_never_decides_on_the_floor() {
    let Some(files) = files() else { return };
    let mut tried_in_a_hundred = Vec::new();
    for level in [1, HIGHEST_AI_LEVEL] {
        let measured = measure(&files, level, Tactic::FiresAndBacksOff);
        let counters = measured.counters;
        let computer = measured.computer;
        eprintln!(
            "level {level}: falls with a way out {} tried {} recovered at the ground {} in the air {} | \
             decisions {} helpless {} for getting up {} | {}",
            counters.falls_with_a_way_out,
            counters.recoveries_tried,
            counters.ground_recoveries,
            counters.air_recoveries,
            counters.decisions,
            counters.decisions_helpless,
            counters.wake_up_choices,
            computer.falls_line(),
        );
        // Stock KFM's files spell out both ways out of a fall.
        assert!(counters.falls_with_a_way_out > 0, "it never fell");
        assert!(counters.recoveries_tried <= counters.falls_with_a_way_out);
        // What it counts of itself is what is seen of it from outside. A fall seen from
        // outside may begin and end where the common falling state is never entered, so
        // there are at least as many of those.
        assert!(counters.falls_with_a_way_out <= computer.falls);
        assert_eq!(counters.ground_recoveries, computer.ground_recoveries);
        assert_eq!(counters.air_recoveries, computer.air_recoveries);
        // Its command is two buttons at once, which nothing else it holds while it falls
        // presses: it recovers only where it tried to.
        let recoveries = counters.ground_recoveries + counters.air_recoveries;
        assert!(recoveries <= counters.recoveries_tried);
        // The only decisions it makes while it can do nothing are what to do once it can,
        // and each time it is put on the floor it makes one at most.
        assert!(counters.decisions_helpless <= counters.wake_up_choices);
        assert!(counters.wake_up_choices > 0, "it never chose anything for getting up");
        tried_in_a_hundred.push(counters.recoveries_tried * 100 / counters.falls_with_a_way_out);
        if level == HIGHEST_AI_LEVEL {
            assert!(recoveries > 0, "the hardest level never got back on its feet");
        }
    }
    assert!(
        tried_in_a_hundred[0] < tried_in_a_hundred[1],
        "falls tried in a hundred, easiest then hardest: {tried_in_a_hundred:?}"
    );
}

/// Where both players are and what is left of their lives after `REPEATED_TICKS` of
/// `tactic` against the computer, from `seed`.
fn after_a_while(files: &FightFiles, tactic: Tactic, seed: i32) -> Vec<i64> {
    let data: FightData = files.data().with_ai_levels([PERSON_AI_LEVEL, MIDDLE]);
    let mut state = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut script = TacticScript::new(tactic, seed);
    let mut seen = Vec::new();
    for _ in 0..REPEATED_TICKS {
        let held = [script.next_buttons(&state, &data, 0), ButtonSet::EMPTY];
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        seen.push(held[0].bits() as i64);
    }
    for root in state.players.roots() {
        seen.extend([
            root.position.x.to_bits() as i64,
            root.life() as i64,
            root.state_number() as i64,
        ]);
    }
    seen
}

#[test]
fn each_script_that_harasses_plays_the_same_from_the_same_seed_and_presses_something() {
    let Some(files) = files() else { return };
    for tactic in Tactic::HARASSING {
        let first = after_a_while(&files, tactic, SEEDS[0]);
        assert_eq!(first, after_a_while(&files, tactic, SEEDS[0]), "{}", tactic.name());
        let presses = first[..REPEATED_TICKS].iter().filter(|held| **held != 0).count();
        assert!(presses > 0, "{} held nothing", tactic.name());
    }
    // The one that baits draws: another seed is another fight.
    let bait = |seed: i32| after_a_while(&files, Tactic::Bait, seed);
    assert_ne!(bait(SEEDS[0]), bait(SEEDS[1]));
}

#[test]
fn the_harassing_scripts_are_found_by_name_and_are_part_of_those_that_repeat() {
    for tactic in Tactic::HARASSING {
        assert_eq!(
            Tactic::named().find(|named| named.name() == tactic.name()),
            Some(tactic)
        );
        assert!(tactic.is_from_catalog());
        assert!(Tactic::REPEATING.contains(&tactic));
        assert!(
            !Tactic::all().any(|measured| measured == tactic),
            "the eighteen stay eighteen"
        );
    }
    let names: Vec<&str> = Tactic::REPEATING.iter().map(|tactic| tactic.name()).collect();
    assert_eq!(
        names,
        [
            "fires-and-backs-off",
            "lands-on-you",
            "every-so-often",
            "bait",
            "changes-when-answered",
            "jump-ins",
            "repeat",
            "zoner"
        ]
    );
}

#[test]
fn two_against_two_every_seat_is_counted_and_the_stronger_pair_wins() {
    let Some(files) = files() else { return };
    let setting = TeamSetting {
        policy: Policy::Adaptive,
        ignores_modes: false,
        rests: RestRule::FAIR,
        round_time: ROUND_TIME,
        longest_match: LONGEST_MATCH,
    };
    let mut wins_of_the_stronger = 0;
    let mut changes = 0;
    let mut given_up = 0;
    for (stronger_side, levels) in [[HIGHEST_AI_LEVEL, MIDDLE], [MIDDLE, HIGHEST_AI_LEVEL]]
        .into_iter()
        .enumerate()
    {
        let outcome = play_teams(&files, levels, &setting, SEEDS[0]);
        wins_of_the_stronger += (outcome.winner == Some(stronger_side)) as u32;
        assert!(outcome.rounds >= 2, "{} rounds", outcome.rounds);
        for (slot, seat) in outcome.seats.iter().enumerate() {
            assert!(seat.fought_ticks > 0 && seat.decisions > 0, "seat {slot} took no part");
            assert_eq!(
                seat.decisions_free + seat.decisions_helpless,
                seat.decisions,
                "seat {slot}"
            );
            assert!(seat.ticks_seeing_nobody_after_a_change <= seat.ticks_seeing_nobody);
            assert!(seat.changes_followed_by_seeing_nobody <= seat.opponent_changes);
            // All four are one character: a change of opponent makes nobody forget.
            assert_eq!(seat.ticks_seeing_nobody, 0, "seat {slot}");
            let profile = &seat.profile;
            assert!(profile.air_recoveries + profile.ground_recoveries <= profile.falls);
            changes += seat.opponent_changes;
            // An action is its enemy's whichever enemy its player is turned to, and both
            // enemies stay in the fight: no change gives one up.
            given_up += seat.outcomes_given_up;
        }
    }
    assert_eq!(
        wins_of_the_stronger, 2,
        "a pair at the hardest level beats a pair at the middle one"
    );
    // With two enemies about, the nearest is now one and now the other.
    assert!(changes > 0, "no seat's opponent ever changed");
    // And none of those changes, in the middle of an action or not, left an action counted
    // against no one.
    assert_eq!(given_up, 0, "an action was given up for a change of the one faced");
}
