//! Measures how the computer plays: matches against scripted tactics, between its levels, and
//! between one that learns and one that doesn't, each on both sides and from several seeds.
//! It prints one line a pairing, with wins, draws and losses, the life left at the end of
//! rounds, and what the computer players did. It also audits the planner: what its candidates
//! were expected to be worth against what each came to in a copy of the fight.
//!
//! ```text
//! cargo run --release -p mugen-ai --example computer_strength -- <game folder> [options]
//!   --character <name>   a character, by its folder; give it twice for a pairing. `@3` is the
//!                        third character on the game's roster (the lines of `[Characters]` in
//!                        the select file its motif names), and is printed as `@3`: a game's own
//!                        characters are named by their place
//!   --one-way            of a pairing, only the matches in which the side measured plays the
//!                        first character against the second: how the computer plays one
//!                        character against someone who plays another
//!   --stage kfm.def      the stage fought on, by its file in the game's `stages`; a path from
//!                        the root reads it from anywhere, as another game's stage
//!   --size 640x480       the game's size, as its configuration gives it
//!   --fight-screen data/fight.def   the fight screen's file, from the game folder
//!   --levels 1,4,8       the levels measured
//!   --seeds 8            how many seeds each pairing is played from
//!   --mode tactics       against scripted tactics (the default)
//!   --mode ladder        each level against the next
//!   --mode approach      against scripted tactics, with what the computer got out of coming
//!                        in: attacks begun within reach, holding back far away, what it lost
//!                        coming in and right after its opponent relocated
//!   --mode teams         two against two, all four at once: a pair of computer players at
//!                        each level against a pair at the level before it in `--levels`
//!                        (`--levels 4,8` is a pair at 8 against a pair at 4, and `4,4` a
//!                        pair against its like, played once from each seed, with the wins
//!                        of the first side), with for every seat how often the opponent it
//!                        is shown changed and on how many ticks right after a change it saw
//!                        nobody
//!   --partner <name>     in teams mode, the character each side's partner plays, by its
//!                        folder: the leaders' own when it isn't given
//!   --mode learning      a player that learns against one that doesn't, at each level
//!   --mode trace         one match against --tactic, or against --loop when one is named,
//!                        printing what the computer decides; one from each seed with --seeds
//!   --mode learning-trace  one match of a player that learns against one that doesn't, at the
//!                        first level given, printing what both decide
//!   --mode audit         the planner's expectations against what copies of the fight came to,
//!                        at each level of --levels
//!   --mode watched       what the computer, on the first side, watched of the moves of each
//!                        tactic's player, held against what those moves really did, and the
//!                        attacks it counted against those really begun, at each level
//!   --mode watched-teams the same in two against two, the first pair at the first level and
//!                        the second at the second, for the leader of each side
//!   --mode scripts       each tactic against someone who holds nothing, printing what the
//!                        tactic's player did: how to see that a script does what it is named for
//!   --mode modes         the modes each character's rehearsal found: how each is told, the
//!                        move that enters it and what that costs, how it moves there, the
//!                        moves seen to come out in it, and how it ends
//!   --mode modes-worth   a player that plans with its character's modes against one that
//!                        plays as if it had none, at each level
//!   --mode modes-trace   one match of those two, printing what both decide
//!   --mode levels-trace  one match of the first level given against the second, printing
//!                        what both decide
//!   --mode habits        one match against --tactic, printing how likely the computer takes
//!                        each thing its opponent may begin to be, in each situation, every
//!                        time that changes: what it learns of an opponent's habits, and how
//!                        soon it follows one that changes them
//!   --tactics stock      which tactics: the nine plain ones (the default), `new` for the nine
//!                        made from the character's move catalog, `all` for both, `modes`
//!                        for those that play a mode of the character's, `coming-in` for
//!                        the one that walks in guarding, against which the lines say how
//!                        much it was let play, or `personas` for the two with a person's
//!                        hands and eyes, which say what a level is to someone who plays
//!                        like that, or `repeating` for the five that harass with one thing
//!                        over and over and the three of the eighteen that repeat themselves
//!   --every 90           how many ticks apart the tactic `every-so-often` makes its move
//!   --ignore-modes       every computer player plays as if its character had no modes
//!   --rests fair         how many starts of an attack a computer player is allowed: `fair`,
//!                        the rule every game plays by (the default), `none`, or three
//!                        numbers, the most starts of one attack, the most of things fired,
//!                        and the ticks a start counts for, as in `2,3,300`
//!   --mode rests-worth   a player that plays by the rule against one that plays by none, at
//!                        each level: what repeating itself is worth to a character
//!   --tactic <name>      only this tactic, or this one after the set `--tactics` names; give
//!                        it again for more. An audit also takes `computer`, the computer
//!                        itself at the level audited, which is what it is against when no
//!                        tactic is named
//!   --policy both        in tactics mode: a player that doesn't learn and one that does (the
//!                        default), or only `adaptive` or `state-aware`
//!   --format text        lines to read (the default), or `tsv`: tab-separated lines under a
//!                        `#columns` line that names each column
//!   --sample-one-in 10   how many decisions an audit takes one of
//!   --unlearning         trace a player that doesn't learn
//!   --pairs pairs.tsv    in the modes that tally matches (tactics, ladder, learning, rests-worth,
//!                        modes-worth), also writes to that file one line for each pair, a seed
//!                        played from both sides: its score (a win 1, a draw a half, a loss 0,
//!                        the mean of its two matches) and its life lead a round; and prints
//!                        after the results, with their one-sided 95% bounds, the mean paired
//!                        difference between the two policies of tactics mode, or, between two
//!                        computer players, of the side measured from an even match
//!   --mode loops         against the simple loops a person finds, made from the moves of the
//!                        character in the loop's seat: one step again and again, two in turn,
//!                        two moves with a wait or a walk put in, those a person tries next, with
//!                        a small choice drawn in them, and those with a switch in them, the bait
//!                        a person tries once one is answered. With `--one-way` and two
//!                        characters, the computer plays the first and the loops are the last's,
//!                        which plays them; otherwise they are those of every character in the
//!                        pairings. For each level and policy, the
//!                        loops by how badly the computer does against them, the worst first,
//!                        each with its match score and life lead a round and their one-sided
//!                        95% bounds over pairs; then the worst loop of each level in a line
//!   --loop <name>        in loops mode, only the loop of that name; give it again for more
//!   --loops-of 3         in loops mode, only the loops of at most that many steps
//!   --mode loop-study    the computer at each level against each loop named by --loop: what
//!                        became of the loop's attacks, what the computer was doing when one
//!                        landed, where guarding stood among what it weighed, what it expected
//!                        of the loop after so many repetitions, how far its reading of the
//!                        opponent for now was from the truth over all its decisions and of
//!                        which kind each wrong reading was, and what it was hit with as it got
//!                        up; every decision to the file `--detail` names, as
//!                        `<detail>-<loop>-level-<level>.tsv`. With `--one-way`, the computer
//!                        plays the first character and the loop the last
//!   --set train          in loops, loop-study and people modes: the seeds and loops played,
//!                        of the split fixed in the harness. `train` is what anything may be
//!                        tuned on; `held-out` is kept to test on, and NOTHING MAY EVER BE TUNED
//!                        ON IT; `all` is both. The held-out loops are every loop with a switch
//!                        and one of each other family; the seeds are twelve of the first 24
//!                        places each. With `--seeds n`, the first n of the set's seeds. The
//!                        split is printed at the top. Without it, the seeds are the first
//!                        `--seeds` places and every loop is played, as before the split
//!   --mode people        each level against each stand-in for a person, a newcomer and a medium
//!                        player, on both sides of each seed: the computer's match score and life
//!                        lead with their one-sided 95% bounds, and whether each level beats the
//!                        one below against each (a ladder step: the paired difference's lower
//!                        bound above zero)
//!   --mode roster --places 1-20   what the catalog of each character at those places on the
//!                        game's roster gives a loop player: how long it took to read and
//!                        rehearse, its moves by kind, what its commands left unread, the moves
//!                        a loop is made of, and the loops made of each family. Nothing is played
//!   --threads <n>        in loops and people modes, how many matches are played at once: as many as the
//!                        computer has threads, unless this is given. The results are the same
//!                        whatever it is; only the lines of matches that panicked come in another
//!                        order
//!   --mode compare --before first.tsv --after second.tsv
//!                        how each pair of the second file of pairs differs from the same pair
//!                        of the first, by policy and level, with one-sided 95% bounds: the
//!                        game folder is still given, and nothing is played
//! ```
//!
//! A trace line that says a plan changed ends with what the last decision was made from: the
//! tick it was made on, the enemy it was made against, the tick of the late sight of that enemy
//! it read and the state that sight showed, beside the state that enemy is in on the tick
//! printed; then the buttons its player held on that tick. An `entered` line says each state
//! its own player entered, and what it was doing then.
//!
//! A trace prints more with `TRACE_MOVE=<place of a move in the catalog>` set, every tick of
//! that move with the buttons held and the commands true, and with `TRACE_CANCELS=1`, the same for
//! every move pressed as a cancel of another.
//!
//! With `MATCH_SUMMARIES` set, each match's summary line counts the motions the hands got wrong,
//! those taken for a move, those whose buttons went in and those that came out as that move; with
//! `TRACE_SLIPS=1` as well, every slip taken for a move prints a `SLIP` line of its own.
//!
//! A match that panics is a fault: it is counted and printed, and the rest go on.
//!
//! The same options print the same lines on every host.

#[path = "support/approach_readings.rs"]
mod approach_readings;
#[path = "support/audit_tables.rs"]
mod audit_tables;
#[path = "support/decision_audit.rs"]
mod decision_audit;
#[path = "support/fair_play_report.rs"]
mod fair_play_report;
#[path = "support/fight_difference.rs"]
mod fight_difference;
#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/held_out.rs"]
mod held_out;
#[path = "support/loop_census.rs"]
mod loop_census;
#[path = "support/loop_study.rs"]
mod loop_study;
#[path = "support/match_summary.rs"]
mod match_summary;
#[path = "support/mode_report.rs"]
mod mode_report;
#[path = "support/paired_scores.rs"]
mod paired_scores;
#[path = "support/play_profile.rs"]
mod play_profile;
#[path = "support/present_reading.rs"]
mod present_reading;
#[path = "support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "support/roster.rs"]
mod roster;
#[path = "support/roster_report.rs"]
mod roster_report;
#[path = "support/simple_loops.rs"]
mod simple_loops;
#[path = "support/stand_ins.rs"]
mod stand_ins;
#[path = "support/team_strength.rs"]
mod team_strength;
#[path = "support/test_tactics.rs"]
#[allow(dead_code)]
mod test_tactics;
#[path = "support/watched_audit.rs"]
mod watched_audit;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use mugen_ai::{
    enemy_identity, CharacterBriefs, ComputerPlayer, ComputerSeats, FallCostsNote, PlayerCounters, Policy, RestRule,
    TacticalContext,
};
use mugen_expressions::{MoveType, StateType};
use mugen_fight::{FightData, FightRules, FightScreenDefinition, FightState, RoundPhase};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use approach_readings::{ApproachReadings, ApproachWatch};
use decision_audit::Audit;
use fair_play_report::{FairPlay, FairPlayWatch};
use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use held_out::Set;
use match_summary::SummaryWatch;
use paired_scores::{
    merge_pair, print_against_even, print_policies_compared, print_runs_compared, read_pairs, Bounded, PairKey,
    PairOutcome, PairRow, PairsFile,
};
use play_profile::{PlayProfile, ProfileWatch};
use rehearsed_files::read_character;
use simple_loops::{
    held_out as loop_sets, loops_of_each, LoopFamily, LoopPlayer, NamedLoop, Representatives, SimpleLoop,
};
use stand_ins::{StandIn, StandInPlayer};
use team_strength::{play_teams, team_data, TeamSetting, TeamTally};
use test_tactics::{Tactic, TacticScript, EVERY_TICKS};
use watched_audit::{WatchedAudit, WatchedTally};

const GAME_WIDTH: u32 = 640;
const GAME_HEIGHT: u32 = 480;
const ROUND_TIME: i32 = 99;
const FIRST_SEED: i32 = 20_260_062;
/// Seeds are this far apart, so that two near seeds don't start alike.
const SEED_STEP: i32 = 7919;
/// Longer than any match lasts: three rounds the timer ends, with their intros and poses.
const LONGEST_MATCH: usize = 3 * (ROUND_TIME as usize * 60 + 60 * 25);
const PERSON: i32 = 0;
/// The level an audit is of unless another is asked for: the hardest.
const AUDITED_LEVEL: i32 = 8;
const SAMPLED_ONE_IN: u64 = 10;
/// How many of the states a watched script's player spent most ticks in are printed.
const STATES_PRINTED: usize = 10;
const WHOLE: u32 = 100;

/// Where and why the last match that panicked did, for the line that reports the fault.
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// Who plays a side of a measured match.
#[derive(Clone, Copy)]
enum Seat {
    Computer {
        level: i32,
        policy: Policy,
        /// Whether it plays as if its character had no modes.
        ignores_modes: bool,
        /// How many starts of an attack it is allowed.
        rests: RestRule,
    },
    Script(Scripted),
    /// A person repeating a simple loop.
    Loop(SimpleLoop),
    /// A stand-in for a person.
    StandIn(StandIn),
}

/// A scripted opponent: its tactic, and what the one that makes a move every so often is
/// told of how often.
#[derive(Clone, Copy)]
struct Scripted {
    tactic: Tactic,
    every_ticks: u32,
}

/// What matches of one pairing came to, for the side measured.
#[derive(Default)]
struct Tally {
    matches: u32,
    wins: u32,
    draws: u32,
    losses: u32,
    rounds: u32,
    /// Rounds nobody won. A match of them goes to the first side, as a match does when both
    /// sides win at once, so wins that come with many of these are nobody's.
    drawn_rounds: u32,
    /// Rounds the timer ended, and those of them the side had less life left in: what waiting
    /// a round out came to.
    timed_out_rounds: u32,
    timed_out_behind: u32,
    /// The life the side had left over the other, summed over rounds, in percent of a bar.
    life_lead: i64,
    counters: PlayerCounters,
    /// How much the side repeated itself, and how much the other side got to play.
    fair_play: FairPlay,
    /// How the side played, and how the other side did, as someone watching would put it.
    profile: PlayProfile,
    their_profile: PlayProfile,
    /// What the side got out of coming at the other.
    approach: ApproachReadings,
    /// What its falls had cost the side by the end of each match, summed over the matches:
    /// for the falls it declined to recover from, and those it tried to near the ground and
    /// in the air, how many each running cost had counted and the cost, in thousandths of a
    /// life bar; the tries that came to a recovery; the stretches a round's end closed; and
    /// the share of its falls it pressed in by then. Divided by the matches, the costs and
    /// the share are means of where each match ended.
    fall_costs: [u32; 9],
    /// Matches that panicked, which count as nothing else.
    faults: u32,
    /// Matches not played: the character in the loop's seat can't make one of its steps, and
    /// would press nothing for it.
    not_played: u32,
    /// What each pair of matches came to: the matches of a pairing played from one seed.
    pairs: Vec<PairOutcome>,
}

/// What a line of results is of, for the columns of the `tsv` format.
struct Measured<'a> {
    mode: &'a str,
    level: i32,
    policy: String,
    opponent: String,
    characters: [&'a str; 2],
}

/// How results are printed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Columns,
}

/// What a column that says how soon something happened holds when it never did.
const NEVER_HAPPENED: i32 = -1;

const RESULT_COLUMNS: &str = "#columns\tresult\tmode\tlevel\tpolicy\topponent\tfirst_character\tsecond_character\t\
matches\twins\tdraws\tlosses\tfaults\tlife_lead_percent\tdecisions_per_match\tmoves_entered_per_match\t\
moves_tried_per_match\trounds\tdrawn_rounds\tcells_weighed\tcells_unmeasured\ttimed_out_rounds\ttimed_out_behind\t\
attacks_started\tstarts_of_the_most_started\tlongest_run\tmost_at_once\tmost_ranged_at_once\tstarts_over_the_rule\t\
decisions\tdecisions_with_a_rest\tdecisions_ranged_rested\tdecisions_all_rested\t\
their_fought_ticks\ttheir_opportunities\ttheir_longest_lock_out\ttheir_longest_lock_outs_summed\t\
their_locked_out_ticks\ttheir_sustained_free_ticks\t\
resting_decisions\tresting_attacked\tresting_moved\tresting_guarded\tresting_waited\t\
other_decisions\tother_attacked\tother_moved\tother_guarded\tother_waited\t\
my_fought_ticks\tmy_attacks\tmy_special_attacks\tmy_air_attacks\tmy_jumps\tmy_times_hit\tmy_times_guarded\tmy_life_lost\tmy_attacking_ticks\tmy_hit_ticks\tmy_standing_ticks\tmy_walking_ticks\tmy_jumping_ticks\t\
my_falls\tmy_falls_to_the_floor\tmy_air_recoveries\tmy_ground_recoveries\tmy_lying_ticks\tmy_get_hit_ticks\tmy_no_control_ticks\t\
their_profile_ticks\ttheir_attacks\ttheir_special_attacks\ttheir_air_attacks\ttheir_jumps\ttheir_times_hit\t\
their_times_guarded\ttheir_life_lost\ttheir_attacking_ticks\ttheir_hit_ticks\ttheir_standing_ticks\ttheir_walking_ticks\t\
their_jumping_ticks\ttheir_falls\ttheir_falls_to_the_floor\ttheir_air_recoveries\ttheir_ground_recoveries\t\
their_lying_ticks\ttheir_get_hit_ticks\ttheir_no_control_ticks\t\
decisions_free\tdecisions_helpless\topponent_changes\tticks_seeing_nobody\toutcomes_given_up\t\
wake_up_choices\tfalls_with_a_way_out\trecoveries_tried\tcounted_ground_recoveries\tcounted_air_recoveries\t\
declined_falls_costed\tdeclined_cost_summed\tground_tries_costed\tground_cost_summed\tair_tries_costed\t\
air_cost_summed\ttries_recovered\tstretches_ended_by_a_round\trecovery_percent_summed\t\
cancels_tried\tcancels_entered\tcancels_dealt\tsoonest_cancel_after_contact\tsoonest_choice_after_interruption\t\
soonest_recovery_after_spell\tcancels_confirmed\tcancels_precommitted\tfollow_ups_came_out\tfollow_ups_guarded\t\
follow_ups_never_came_out\tstarts_over_the_rule_by_entries";

impl Tally {
    fn add(&mut self, outcome: &MatchOutcome, side: usize) {
        self.matches += 1;
        match outcome.winner {
            Some(winner) if winner == side => self.wins += 1,
            Some(_) => self.losses += 1,
            None => self.draws += 1,
        }
        self.rounds += outcome.rounds;
        self.drawn_rounds += outcome.drawn_rounds;
        self.timed_out_rounds += outcome.timed_out_rounds;
        self.timed_out_behind += outcome.timed_out_behind[side];
        let lead = outcome.life_lead_of_first;
        self.life_lead += if side == 0 { lead } else { -lead };
        if let Some(counters) = outcome.counters[side] {
            let total = &mut self.counters;
            total.decisions += counters.decisions;
            total.decisions_changed_by_learning += counters.decisions_changed_by_learning;
            total.runners_up_picked += counters.runners_up_picked;
            total.slips += counters.slips;
            total.moves_tried += counters.moves_tried;
            total.moves_entered += counters.moves_entered;
            total.cancels_tried += counters.cancels_tried;
            total.cancels_entered += counters.cancels_entered;
            total.outcomes += counters.outcomes;
            total.cells_weighed += counters.cells_weighed;
            total.cells_unmeasured += counters.cells_unmeasured;
            total.attacks_started += counters.attacks_started;
            total.decisions_with_a_rest += counters.decisions_with_a_rest;
            total.decisions_ranged_rested += counters.decisions_ranged_rested;
            total.decisions_all_rested += counters.decisions_all_rested;
            total.decisions_free += counters.decisions_free;
            total.decisions_helpless += counters.decisions_helpless;
            total.opponent_changes += counters.opponent_changes;
            total.ticks_seeing_nobody += counters.ticks_seeing_nobody;
            total.outcomes_given_up += counters.outcomes_given_up;
            total.wake_up_choices += counters.wake_up_choices;
            total.falls_with_a_way_out += counters.falls_with_a_way_out;
            total.recoveries_tried += counters.recoveries_tried;
            total.ground_recoveries += counters.ground_recoveries;
            total.air_recoveries += counters.air_recoveries;
            total.cancels_dealt += counters.cancels_dealt;
            total.cancels_confirmed += counters.cancels_confirmed;
            total.cancels_precommitted += counters.cancels_precommitted;
            total.follow_ups_came_out += counters.follow_ups_came_out;
            total.follow_ups_guarded += counters.follow_ups_guarded;
            total.follow_ups_never_came_out += counters.follow_ups_never_came_out;
            total.soonest_cancel_after_contact = total
                .soonest_cancel_after_contact
                .or(counters.soonest_cancel_after_contact);
            total.soonest_choice_after_interruption = total
                .soonest_choice_after_interruption
                .or(counters.soonest_choice_after_interruption);
            total.soonest_recovery_after_spell = total
                .soonest_recovery_after_spell
                .or(counters.soonest_recovery_after_spell);
        }
        if let Some(costs) = outcome.fall_costs[side] {
            let ended_at = [
                costs.declined_falls as u32,
                costs.declined_cost as u32,
                costs.ground_tries as u32,
                costs.ground_cost as u32,
                costs.air_tries as u32,
                costs.air_cost as u32,
                costs.ground_recoveries as u32 + costs.air_recoveries as u32,
                costs.ended_by_a_round as u32,
                costs.tries_percent as u32,
            ];
            for (total, ended_at) in self.fall_costs.iter_mut().zip(ended_at) {
                *total += ended_at;
            }
        }
        self.fair_play.add(&outcome.fair_play[side]);
        self.profile.add(&outcome.profiles[side]);
        self.approach.add(&outcome.approach[side]);
        self.their_profile.add(&outcome.profiles[1 - side]);
    }

    fn print(&self, label: &str) {
        let counters = &self.counters;
        let per_match = |count: u32| count / self.matches.max(1);
        println!(
            "{label:<44} W/D/L {:>3}/{:>2}/{:>3}  life lead {:>+4}%  decisions {:>4}  moves {:>3}/{:<3} cancels {:>2}/{:<2} \
             changed {:>3} slips {:>2} unmeasured {:>2}% timed out {:>2} behind {:>2}",
            self.wins,
            self.draws,
            self.losses,
            self.life_lead / self.rounds.max(1) as i64,
            per_match(counters.decisions),
            per_match(counters.moves_entered),
            per_match(counters.moves_tried),
            per_match(counters.cancels_entered),
            per_match(counters.cancels_tried),
            per_match(counters.decisions_changed_by_learning),
            per_match(counters.slips),
            counters.cells_unmeasured as u64 * WHOLE as u64 / counters.cells_weighed.max(1) as u64,
            self.timed_out_rounds,
            self.timed_out_behind,
        );
        let fair = &self.fair_play;
        let of = |part: u32, whole: u32| part as u64 * WHOLE as u64 / whole.max(1) as u64;
        println!(
            "{:<44} starts {:>4}, the most started {:>2}%, run {:>2}, at once {}/{} fired, over the rule {:>3} ({} by entries), rested {:>2}% \
             (then: {}; otherwise: {}) \
             | they: chances {:>3} a match, lock-out {:>4} longest {:>4} mean, locked out {:>2}%, free {:>2}%",
            "",
            fair.starts / self.matches.max(1),
            of(fair.starts_of_the_most_started, fair.starts),
            fair.longest_run,
            fair.most_at_once,
            fair.most_ranged_at_once,
            fair.starts_over_the_rule,
            fair.starts_over_the_rule_by_entries,
            of(fair.resting.decisions, counters.decisions),
            fair.resting.line(),
            fair.otherwise.line(),
            fair.opportunities / self.matches.max(1),
            fair.longest_lock_out,
            fair.longest_lock_outs_summed / self.matches.max(1),
            of(fair.locked_out_ticks, fair.fought_ticks),
            of(fair.sustained_free_ticks, fair.fought_ticks),
        );
        println!("{:<44} it:   {}", "", self.profile.line());
        println!(
            "{:<44}       {}; decisions made free {:>5}, helpless {:>5} ({:>2}%)",
            "",
            self.profile.falls_line(),
            counters.decisions_free,
            counters.decisions_helpless,
            of(counters.decisions_helpless, counters.decisions),
        );
        let [tried, entered, dealt, after_contact, after_interruption, after_spell, confirmed, precommitted, came_out, guarded, never] =
            self.own_event_columns();
        println!(
            "{:<44}       cancels {entered} of {tried} tried, which took {dealt} thousandths: {confirmed} chosen once a contact \
             was known, {precommitted} said with the plan ({came_out} came out, {guarded} were guarded, {never} never \
             came out); soonest, in ticks (-1: never): a cancel after its contact {after_contact}, a choice after an \
             interruption {after_interruption}, a recovery after its spell began {after_spell}",
            ""
        );
        println!("{:<44} they: {}", "", self.their_profile.line());
        println!("{:<44}       {}", "", self.their_profile.falls_line());
    }

    /// The columns of the cancels it made and of how soon a choice followed something that
    /// happened to its own player, in the order [`RESULT_COLUMNS`] names them: -1 for what
    /// never happened.
    fn own_event_columns(&self) -> [String; 11] {
        let counters = &self.counters;
        let soonest = |ticks: Option<u32>| ticks.map_or(NEVER_HAPPENED.to_string(), |ticks| ticks.to_string());
        [
            counters.cancels_tried.to_string(),
            counters.cancels_entered.to_string(),
            counters.cancels_dealt.to_string(),
            soonest(counters.soonest_cancel_after_contact.ticks()),
            soonest(counters.soonest_choice_after_interruption.ticks()),
            soonest(counters.soonest_recovery_after_spell.ticks()),
            counters.cancels_confirmed.to_string(),
            counters.cancels_precommitted.to_string(),
            counters.follow_ups_came_out.to_string(),
            counters.follow_ups_guarded.to_string(),
            counters.follow_ups_never_came_out.to_string(),
        ]
    }

    /// The same as one line of columns, under [`RESULT_COLUMNS`].
    fn print_columns(&self, measured: &Measured) {
        let counters = &self.counters;
        let per_match = |count: u32| count / self.matches.max(1);
        println!(
            "result\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            measured.mode,
            measured.level,
            measured.policy,
            measured.opponent,
            measured.characters[0],
            measured.characters[1],
            self.matches,
            self.wins,
            self.draws,
            self.losses,
            self.faults,
            self.life_lead / self.rounds.max(1) as i64,
            per_match(counters.decisions),
            per_match(counters.moves_entered),
            per_match(counters.moves_tried),
            self.rounds,
            self.drawn_rounds,
            counters.cells_weighed,
            counters.cells_unmeasured,
            self.timed_out_rounds,
            self.timed_out_behind,
            self.fair_play_columns(),
        );
    }

    /// The columns of fair play, in the order [`RESULT_COLUMNS`] names them.
    fn fair_play_columns(&self) -> String {
        let (fair, counters) = (&self.fair_play, &self.counters);
        let columns = [
            fair.starts,
            fair.starts_of_the_most_started,
            fair.longest_run,
            fair.most_at_once,
            fair.most_ranged_at_once,
            fair.starts_over_the_rule,
            counters.decisions,
            counters.decisions_with_a_rest,
            counters.decisions_ranged_rested,
            counters.decisions_all_rested,
            fair.fought_ticks,
            fair.opportunities,
            fair.longest_lock_out,
            fair.longest_lock_outs_summed,
            fair.locked_out_ticks,
            fair.sustained_free_ticks,
        ];
        let choices = fair.resting.columns().into_iter().chain(fair.otherwise.columns());
        let profiles = self.profile.columns().into_iter().chain(self.their_profile.columns());
        let split = [
            counters.decisions_free,
            counters.decisions_helpless,
            counters.opponent_changes,
            counters.ticks_seeing_nobody,
            counters.outcomes_given_up,
            counters.wake_up_choices,
            counters.falls_with_a_way_out,
            counters.recoveries_tried,
            counters.ground_recoveries,
            counters.air_recoveries,
        ];
        let split = split.into_iter().chain(self.fall_costs);
        let columns = columns.into_iter().chain(choices).chain(profiles).chain(split);
        let columns = columns.map(|column| column.to_string()).chain(self.own_event_columns());
        let columns = columns.chain([fair.starts_over_the_rule_by_entries.to_string()]);
        columns.collect::<Vec<_>>().join("\t")
    }
}

struct MatchOutcome {
    winner: Option<usize>,
    rounds: u32,
    drawn_rounds: u32,
    /// Rounds the timer ended, and for each side those it had less life left in.
    timed_out_rounds: u32,
    timed_out_behind: [u32; 2],
    life_lead_of_first: i64,
    counters: [Option<PlayerCounters>; 2],
    /// What its falls had cost each side's computer player by the end.
    fall_costs: [Option<FallCostsNote>; 2],
    /// For each side: how much its computer player repeated itself, and how much the other
    /// side's player got to play against it.
    fair_play: [FairPlay; 2],
    /// How each side played.
    profiles: [PlayProfile; 2],
    /// What each side got out of coming at the other.
    approach: [ApproachReadings; 2],
}

fn level_of(seat: Seat) -> i32 {
    match seat {
        Seat::Computer { level, .. } => level,
        Seat::Script(_) | Seat::Loop(_) | Seat::StandIn(_) => PERSON,
    }
}

/// Who holds a person's buttons on a side: a scripted tactic, or a person repeating a loop.
/// Both are plain values, copied as a copy of the fight is: a tactic isn't boxed for being the
/// larger.
#[derive(Clone, Copy)]
#[allow(clippy::large_enum_variant)]
enum Script {
    Tactic(TacticScript),
    Loop(LoopPlayer),
    StandIn(StandInPlayer),
}

impl Script {
    /// What it holds on the next tick of `state` for the root player in `slot`.
    fn next_buttons(&mut self, state: &FightState, data: &FightData, slot: usize) -> ButtonSet {
        match self {
            Script::Tactic(script) => script.next_buttons(state, data, slot),
            Script::Loop(player) => player.next_buttons(state, data, slot),
            Script::StandIn(player) => player.next_buttons(state, data, slot),
        }
    }

    /// What the tactic that answers the other side counted: nothing for any other.
    fn react_line(&self) -> Option<String> {
        match self {
            Script::Tactic(script) => script.react_line(),
            Script::Loop(_) | Script::StandIn(_) => None,
        }
    }

    /// The sweeper's tally, as text: `-` for a loop.
    fn sweep_tally(&self) -> String {
        match self {
            Script::Tactic(script) => script.sweep_tally(),
            Script::Loop(_) | Script::StandIn(_) => "-".to_string(),
        }
    }
}

/// The scripts of a match: one for each side a script plays. They are plain values, so that a
/// copy plays on as the scripts do.
type Scripts = [Option<Script>; 2];

/// What the scripts hold on the next tick of `state`: a person's buttons, the first side's
/// being the first person's.
fn scripts_hold(scripts: &mut Scripts, state: &FightState, data: &FightData) -> [ButtonSet; 2] {
    let mut held = [ButtonSet::EMPTY; 2];
    for (side, script) in scripts.iter_mut().enumerate() {
        if let Some(script) = script {
            held[side] = script.next_buttons(state, data, side);
        }
    }
    held
}

/// A match about to start.
struct Match<'a> {
    data: FightData<'a>,
    /// The briefs of its characters, prepared before it starts and lent to its computer players
    /// on each tick.
    briefs: CharacterBriefs,
    state: FightState,
    /// The computer players of the fight, which hold the buttons of the sides no script plays.
    computers: ComputerSeats,
    scripts: Scripts,
}

impl<'a> Match<'a> {
    /// A match of `files` between `seats` from `seed`.
    fn new(files: &'a FightFiles, seats: [Seat; 2], seed: i32) -> Self {
        let data: FightData = files.data().with_ai_levels(seats.map(level_of));
        let state = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
        let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
        let briefs = CharacterBriefs::of_fight(&data);
        let mut scripts: Scripts = [None, None];
        for (side, seat) in seats.into_iter().enumerate() {
            match seat {
                Seat::Computer {
                    policy,
                    ignores_modes,
                    rests,
                    ..
                } => {
                    computers.set_policy(side, policy);
                    computers.set_ignores_modes(side, ignores_modes);
                    computers.set_rest_rule(side, rests);
                }
                Seat::Script(scripted) => {
                    let script = TacticScript::new(scripted.tactic, seed + side as i32).every(scripted.every_ticks);
                    scripts[side] = Some(Script::Tactic(script));
                }
                Seat::Loop(simple) => {
                    scripts[side] = Some(Script::Loop(LoopPlayer::new(simple).seeded(seed + side as i32)))
                }
                Seat::StandIn(kind) => {
                    scripts[side] = Some(Script::StandIn(StandInPlayer::new(kind, seed + side as i32)))
                }
            }
        }
        Self {
            data,
            briefs,
            state,
            computers,
            scripts,
        }
    }
}

/// Plays one match of `files` between `seats` from `seed`. With `trace`, prints what the
/// computer players decide.
fn play(files: &FightFiles, seats: [Seat; 2], seed: i32, trace: bool) -> MatchOutcome {
    let Match {
        data,
        briefs,
        mut state,
        mut computers,
        mut scripts,
    } = Match::new(files, seats, seed);
    let mut life_lead_of_first = 0;
    let mut rounds = 0;
    let mut timed_out_rounds = 0;
    let mut timed_out_behind = [0; 2];
    let mut round_counted = false;
    let mut last_plans = [None; 2];
    let mut fair_play = FairPlayWatch::default();
    let mut profiles = [ProfileWatch::default(), ProfileWatch::default()];
    let mut approaches = [ApproachWatch::default(), ApproachWatch::default()];
    let summaries = summaries_on();
    let mut summary_watches = [SummaryWatch::default(), SummaryWatch::default()];
    let mut decision_nanoseconds: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
    let mut decision_sights: [Option<DecisionSight>; 2] = [None; 2];
    let mut own_states: [Option<OwnState>; 2] = [None; 2];
    for _ in 0..LONGEST_MATCH {
        let held = scripts_hold(&mut scripts, &state, &data);
        let decided_before = [0, 1].map(|side| computers.player(side).map_or(0, |player| player.counters.decisions));
        let started = std::time::Instant::now();
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        let took = started.elapsed().as_nanos() as u64;
        let roots = state.players.roots();
        if summaries {
            let fought = state.round.phase() == RoundPhase::Fight;
            for (side, watch) in summary_watches.iter_mut().enumerate() {
                if let Some(computer) = computers.player(side) {
                    if computer.counters.decisions != decided_before[side] {
                        decision_nanoseconds[side].push(took);
                    }
                    let mine = &data.characters.get(roots[side].character).moves;
                    let held = state.input.players[side].held;
                    watch.watch(&roots[side], mine, &roots[1 - side], computer, held, state.tick, fought);
                }
            }
        }
        fair_play.watch(
            [&roots[0], &roots[1]],
            [0, 1].map(|side| computers.player(side)),
            [0, 1].map(|side| &data.characters.get(roots[side].character).moves),
            [0, 1].map(|side| state.input.players[side].held),
            state.tick,
            state.round.phase() == RoundPhase::Fight,
        );
        for (side, profile) in profiles.iter_mut().enumerate() {
            let catalog = &data.characters.get(roots[side].character).moves;
            profile.watch(&roots[side], catalog, state.round.phase() == RoundPhase::Fight);
        }
        for (side, approach) in approaches.iter_mut().enumerate() {
            let held = state.input.players[side].held;
            let fought = state.round.phase() == RoundPhase::Fight;
            approach.watch(&data, &roots[side], &roots[1 - side], held, state.tick, fought);
        }
        let decided = state.round.result().is_some();
        if decided && !round_counted {
            let roots = state.players.roots();
            let percent =
                |side: usize| roots[side].life().max(0) as i64 * 100 / roots[side].life_maximum().max(1) as i64;
            life_lead_of_first += percent(0) - percent(1);
            rounds += 1;
            if summaries {
                let thousandths =
                    |side: usize| roots[side].life().max(0) as i64 * 1000 / roots[side].life_maximum().max(1) as i64;
                for side in 0..2 {
                    if computers.player(side).is_some() {
                        eprintln!(
                            "PBROUND seed {seed} side {side} round {rounds} lead {}",
                            thousandths(side) - thousandths(1 - side)
                        );
                    }
                }
            }
            if state.round.time_left == 0 {
                timed_out_rounds += 1;
                timed_out_behind[0] += (percent(0) < percent(1)) as u32;
                timed_out_behind[1] += (percent(1) < percent(0)) as u32;
            }
        }
        round_counted = decided;
        if trace {
            for (side, sight) in decision_sights.iter_mut().enumerate() {
                if let Some(player) = computers.player(side) {
                    if player.counters.decisions != decided_before[side] {
                        *sight = Some(DecisionSight::of(player, &state, &data));
                    }
                }
            }
        }
        if trace && state.round.phase() == RoundPhase::Fight {
            for side in 0..2 {
                let Some(player) = computers.player(side) else {
                    continue;
                };
                let plan = player.plan();
                let me = &state.players.roots()[side];
                let now = OwnState {
                    number: me.state_number(),
                    time: me.time(),
                };
                if own_states[side].is_none_or(|before| now.is_entered_after(before)) {
                    println!(
                        "{:>5} p{} entered {:>4} doing {:?}",
                        state.tick,
                        side + 1,
                        now.number,
                        plan.action
                    );
                }
                own_states[side] = Some(now);
                let watched_cancel =
                    std::env::var("TRACE_CANCELS").is_ok() && plan.preparation == mugen_ai::Preparation::Cancel;
                if watched_cancel
                    || watched_move().is_some_and(|watched| plan.action == mugen_ai::Action::Move(watched))
                {
                    let roots = state.players.roots();
                    let (me, other) = (&roots[side], &roots[1 - side]);
                    println!(
                        "      {:>5} {:?} held {:011b} state {:>4} time {:>3} ctrl {} x {:>6.1} | them x {:>6.1} state {:>4}",
                        state.tick,
                        plan.action,
                        state.input.players[side].held.bits(),
                        me.state_number(),
                        me.time(),
                        me.has_control() as u8,
                        me.position.x,
                        other.position.x,
                        other.state_number(),
                    );
                    let commands = &data.characters.get(me.character).commands;
                    let first = mugen_expressions::cell::FIRST_COMMAND;
                    let active: Vec<String> = commands
                        .names()
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| me.cells[first + index] != 0)
                        .map(|(index, name)| format!("{name:?}={}", me.cells[first + index]))
                        .collect();
                    println!(
                        "            pause {} contact {} commands {}",
                        me.cells[mugen_expressions::cell::HIT_PAUSE_TIME],
                        me.cells[mugen_expressions::cell::MOVE_CONTACT],
                        active.join(" ")
                    );
                }
                if last_plans[side] != Some(plan) {
                    let roots = state.players.roots();
                    let (me, other) = (&roots[side], &roots[1 - side]);
                    println!(
                        "{:>5} p{} {:?} {:?} expects {:>5} | me x {:>4.0} state {:>4} life {:>4} | them x {:>4.0} state {:>4} life {:>4} | {} | held {:011b}",
                        state.tick,
                        side + 1,
                        plan.action,
                        plan.preparation,
                        plan.expected,
                        me.position.x,
                        me.state_number(),
                        me.life(),
                        other.position.x,
                        other.state_number(),
                        other.life(),
                        decision_sights[side].map_or("decided nothing yet".to_string(), |sight| sight.line(&state)),
                        state.input.players[side].held.bits(),
                    );
                    last_plans[side] = Some(plan);
                }
            }
        }
        if state.score.is_over() {
            break;
        }
    }
    if trace {
        for side in 0..2 {
            let Some(player) = computers.player(side) else {
                continue;
            };
            let catalog = &data.characters.get(state.players.roots()[side].character).moves;
            for (index, profile) in catalog.moves().iter().enumerate() {
                let experience = player.experience_of(index as u16);
                if experience.attempted > 0 {
                    println!(
                        "p{} move {index} state {} {:?}: entered {} of {}, hit {}, guarded {}, took {}, corrected by {}",
                        side + 1,
                        profile.state,
                        profile.role,
                        experience.accepted,
                        experience.attempted,
                        experience.hit,
                        experience.guarded,
                        experience.damage,
                        player.correction_of(index as u16)
                    );
                }
            }
        }
    }
    let fair_play = [fair_play.of(0), fair_play.of(1)];
    if summaries {
        print_summaries(
            &state,
            &computers,
            &scripts,
            &mut summary_watches,
            &decision_nanoseconds,
            &fair_play,
            seed,
            life_lead_of_first,
            rounds,
        );
    }
    // What the tactic that answers the other side counted in the match, with the life it had
    // left over the other side summed over rounds, in percent, from its side.
    for (side, script) in scripts.iter().enumerate() {
        if let Some(line) = script.as_ref().and_then(|script| script.react_line()) {
            let lead = if side == 0 {
                life_lead_of_first
            } else {
                -life_lead_of_first
            };
            let won = state.score.winner.map_or(-1, |winner| (winner == side) as i32);
            eprintln!("REACT seed {seed} side {side} rounds {rounds} lead {lead} won {won} {line}");
        }
    }
    let counters = [0, 1].map(|side| computers.player(side).map(|player| player.counters));
    MatchOutcome {
        winner: state.score.winner,
        rounds,
        drawn_rounds: state.score.draws.max(0) as u32,
        timed_out_rounds,
        timed_out_behind,
        life_lead_of_first,
        counters,
        fall_costs: [0, 1].map(|side| computers.player(side).map(|player| player.fall_costs())),
        fair_play,
        profiles: [profiles[0].profile(), profiles[1].profile()],
        approach: [approaches[0].readings(), approaches[1].readings()],
    }
}

/// Prints each computer side's summary lines of a match that is over: its decisions' slowest
/// ticks (`PBTIME`) and what [`SummaryWatch`] saw, with the rest rule's count of the match
/// (`PBMATCH`, one line a match).
#[allow(clippy::too_many_arguments)]
fn print_summaries(
    state: &FightState,
    computers: &ComputerSeats,
    scripts: &Scripts,
    watches: &mut [SummaryWatch; 2],
    decision_nanoseconds: &[Vec<u64>; 2],
    fair_play: &[FairPlay; 2],
    seed: i32,
    life_lead_of_first: i64,
    rounds: u32,
) {
    /// The share of decision ticks the slowest of which is printed: the 99th hundredth.
    const PERCENTILE: usize = 99;
    const NANOSECONDS_A_MICROSECOND: f64 = 1000.0;
    for side in 0..2 {
        // Only a computer side has a summary.
        if computers.player(side).is_none() {
            continue;
        }
        let roots = state.players.roots();
        let thousandths =
            |slot: usize| roots[slot].life().max(0) as i64 * 1000 / roots[slot].life_maximum().max(1) as i64;
        let summary = watches[side].summary(state.tick);
        let tally = scripts[1 - side]
            .as_ref()
            .map_or("-".to_string(), |script| script.sweep_tally());
        eprintln!(
            "PBMATCH seed {seed} side {side} lead_first {life_lead_of_first} rounds {rounds} fought {} idle {} longest_idle {} \
             attacks_begun {} decisions {} guards {} waits {} end_lead {} takeoffs {} cycles {} longest_cycle_run {} \
             cycle_guard_ticks {} touch_free_longest {} own_contacts {} still_stretches {} still_ticks {} over {} \
             over_repeats {} slips {} slips_as_moves {} slips_pressed {} slips_came_out {} slips_as_waits {} tally {tally}",
            summary.fought_ticks,
            summary.idle_ticks,
            summary.longest_idle,
            summary.attacks_begun,
            summary.decisions,
            summary.guards,
            summary.waits,
            thousandths(side) - thousandths(1 - side),
            summary.takeoffs,
            summary.cycles,
            summary.longest_cycle_run,
            summary.guard_ticks_in_cycles,
            summary.touch_free_longest,
            summary.own_contacts,
            summary.still_stretches,
            summary.still_ticks,
            fair_play[side].starts_over_the_rule,
            fair_play[side].repeats_over_the_rule,
            summary.slips,
            summary.slips_as_moves,
            summary.slips_pressed,
            summary.slips_came_out,
            summary.slips_as_waits,
        );
        let mut times = decision_nanoseconds[side].clone();
        times.sort_unstable();
        if let Some(worst) = times.last() {
            let slow = times[(times.len() * PERCENTILE / 100).min(times.len() - 1)];
            eprintln!(
                "PBTIME seed {seed} side {side} decision_ticks {} p99_us {:.1} worst_us {:.1}",
                times.len(),
                slow as f64 / NANOSECONDS_A_MICROSECOND,
                *worst as f64 / NANOSECONDS_A_MICROSECOND
            );
        }
    }
}

/// Plays one match of `files` between `seats` from `seed`, the first a computer player at
/// `level`, and says what it watched of the other's moves against what they really did.
fn audit_watching(files: &FightFiles, seats: [Seat; 2], level: i32, seed: i32) -> WatchedTally {
    let Match {
        data,
        briefs,
        mut state,
        mut computers,
        mut scripts,
    } = Match::new(files, seats, seed);
    let mut audit = WatchedAudit::new(&state, 0, level);
    for _ in 0..LONGEST_MATCH {
        let held = scripts_hold(&mut scripts, &state, &data);
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        audit.watch(&state, &computers, &data);
        if state.score.is_over() {
            break;
        }
    }
    audit.finish(&computers)
}

/// Plays one match of `files` two against two from `seed`, the sides at `levels`, and says
/// what each side's leader watched of the other side's moves.
fn audit_teams_watching(files: &FightFiles, levels: [i32; 2], seed: i32) -> [WatchedTally; 2] {
    let data = team_data(files, levels);
    let mut state = FightState::new(data, Random::new(seed), ROUND_TIME).with_rules(data, FightRules::default());
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let leaders = [0, 1].map(|side| {
        let roots = state.players.roots();
        (0..roots.len())
            .find(|slot| roots[*slot].side == side)
            .expect("a leader on each side")
    });
    let mut audits = [0, 1].map(|side| WatchedAudit::new(&state, leaders[side], levels[side]));
    for _ in 0..LONGEST_MATCH {
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        for audit in &mut audits {
            audit.watch(&state, &computers, &data);
        }
        if state.score.is_over() {
            break;
        }
    }
    audits.map(|audit| audit.finish(&computers))
}

/// What a computer player's last decision was made from, for a trace: the enemy it was made
/// against, by its slot among the root players, the tick of the fight it was made on, and the
/// tick and state of that enemy's body as its late sight showed it.
#[derive(Clone, Copy)]
struct DecisionSight {
    decided_on: u32,
    against: Option<usize>,
    seen_on: Option<u32>,
    seen_state: Option<i32>,
}

impl DecisionSight {
    /// The decision `player` made on the tick `state` just played.
    fn of(player: &ComputerPlayer, state: &FightState, data: &FightData) -> Self {
        let against = player.notes().decision.against;
        let slot = (0..state.players.roots().len()).find(|slot| enemy_identity(state, data, *slot) == against);
        let read = player.read_late_of(against);
        Self {
            decided_on: state.tick,
            against: slot,
            seen_on: read.map(|read| state.tick.wrapping_sub(read.ticks_ago)),
            seen_state: read.map(|read| read.body.body.state),
        }
    }

    /// What a trace says of it beside the plan: the enemy's state as the late sight showed it and
    /// as it is on the tick `state` just played.
    fn line(&self, state: &FightState) -> String {
        let said = |number: Option<i32>| number.map_or("-".to_string(), |number| number.to_string());
        let live = self.against.map(|slot| state.players.roots()[slot].state_number());
        format!(
            "decided {} against {} from sight of {} state {} live {}",
            self.decided_on,
            self.against
                .map_or("nobody".to_string(), |slot| format!("p{}", slot + 1)),
            said(self.seen_on.map(|tick| tick as i32)),
            said(self.seen_state),
            said(live),
        )
    }
}

/// The state a player is in and how long it has been, for telling when it enters one.
#[derive(Clone, Copy)]
struct OwnState {
    number: i32,
    time: i32,
}

impl OwnState {
    /// Whether this is a state entered since `before`: another, or the same again.
    fn is_entered_after(self, before: Self) -> bool {
        self.number != before.number || self.time < before.time
    }
}

/// The move whose every tick a trace prints, when `TRACE_MOVE` names one by its place in the
/// catalog.
fn watched_move() -> Option<u16> {
    std::env::var("TRACE_MOVE").ok()?.parse().ok()
}

/// Runs `matched`, a match from `seed` with the side measured on `side`. A panic in it is a
/// fault: `None`, with a line that says where, and whoever asked goes on with the next match.
fn without_fault<Outcome>(seed: i32, side: usize, matched: impl FnOnce() -> Outcome) -> Option<Outcome> {
    let outcome = catch_unwind(AssertUnwindSafe(matched)).ok();
    if outcome.is_none() {
        let panic = std::mem::take(&mut *LAST_PANIC.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        println!("fault\tseed {seed}\tmeasured on side {side}\t{panic}");
    }
    outcome
}

/// Keeps where and why a panic happened for [`without_fault`], besides printing it.
fn keep_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map_or(String::new(), |location| {
            format!("{}:{}", location.file(), location.line())
        });
        let payload = panic.payload();
        let said = payload
            .downcast_ref::<&str>()
            .map(|said| said.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        // On the error stream as always, for whoever reads that.
        eprintln!("panicked at {place}: {said}");
        let line = format!("{place}\t{}", said.replace(['\n', '\t'], " "));
        *LAST_PANIC.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = line;
    }));
}

/// The seed of the match at `place` among those a pairing is played from: counted on from
/// `SEED_PLACE_FROM` when it is set, so that runs on new seeds can be asked for.
fn seed_at(place: i32) -> i32 {
    let from: i32 = std::env::var("SEED_PLACE_FROM")
        .ok()
        .and_then(|from| from.parse().ok())
        .unwrap_or(0);
    FIRST_SEED + (place + from) * SEED_STEP
}

/// Whether each match prints its summary lines (`MATCH_SUMMARIES`): every round's life lead and the
/// match's [`match_summary::MatchSummary`], for the result runs that are read by seed.
fn summaries_on() -> bool {
    std::env::var_os("MATCH_SUMMARIES").is_some()
}

/// Whether the character in the seat of a loop among `seats`, if there is one, can make each of
/// its steps: the first seat plays the pairing's first character, the second its second.
fn plays_its_loop(files: &FightFiles, seats: [Seat; 2]) -> bool {
    let characters = [&files.first, &files.second];
    seats.iter().zip(characters).all(|(seat, character)| match seat {
        Seat::Loop(simple) => Representatives::of(&character.moves).can_play(simple),
        _ => true,
    })
}

/// Plays `first` against `second` on both sides from `seeds` seeds, and tallies for `first`.
fn measure(pairings: &Pairings, first: Seat, second: Seat, seeds: i32) -> Tally {
    let seeds: Vec<i32> = (0..seeds).map(seed_at).collect();
    measure_on(pairings, first, second, &seeds)
}

/// Plays `first` against `second` on both sides from each of `seeds`, and tallies for `first`.
fn measure_on(pairings: &Pairings, first: Seat, second: Seat, seeds: &[i32]) -> Tally {
    let mut tally = Tally::default();
    for (place, files) in pairings.iter().enumerate() {
        for seed in seeds.iter().copied() {
            // One way, the two sides of a seed are played in two pairings, and are one pair.
            let pairing = if pairings.one_way { 0 } else { place };
            let mut pair = PairOutcome::new(pairing, seed);
            for (side, seats) in [[first, second], [second, first]].into_iter().enumerate() {
                // One way, the first character is on the first side of the first pairing and
                // on the second side of the second: the side measured plays it in both.
                if pairings.one_way && side != place {
                    continue;
                }
                if !plays_its_loop(files, seats) {
                    tally.not_played += 1;
                    continue;
                }
                // Which match the lines on the error stream belong to, when a cell is named.
                if let (Ok(cell), Seat::Computer { level, policy, .. }) = (std::env::var("MATCH_CELL"), first) {
                    eprintln!(
                        "MATCH cell {cell} column {} level {level} policy {policy:?} seed {seed} side {side}",
                        std::env::var("MATCH_COLUMN").unwrap_or_default()
                    );
                }
                match without_fault(seed, side, || play(files, seats, seed, false)) {
                    Some(outcome) => {
                        tally.add(&outcome, side);
                        let lead = outcome.life_lead_of_first;
                        let lead = if side == 0 { lead } else { -lead };
                        pair.add(outcome.winner.map(|winner| winner == side), lead, outcome.rounds);
                    }
                    None => {
                        tally.faults += 1;
                        pair.add_fault();
                    }
                }
            }
            if pair.matches + pair.faults > 0 {
                merge_pair(&mut tally.pairs, pair);
            }
        }
    }
    tally
}

struct Options {
    game: PathBuf,
    characters: Vec<String>,
    levels: Vec<i32>,
    seeds: i32,
    stage: String,
    fight_screen: String,
    game_size: Size,
    mode: String,
    /// The tactics named one by one, and the set asked for when none is.
    tactics: Vec<Tactic>,
    tactic_set: Option<String>,
    /// Whether an audit is against the computer itself.
    against_computer: bool,
    policy: Policy,
    /// The policies a line of tactics mode is printed for.
    policies: Vec<Policy>,
    format: Format,
    levels_asked: bool,
    /// Whether `--seeds` was given: a trace plays one match unless it was.
    seeds_asked: bool,
    sampled_one_in: u64,
    /// Whether every computer player plays as if its character had no modes.
    ignore_modes: bool,
    /// How many starts of an attack every computer player is allowed.
    rests: RestRule,
    /// Whether only the matches of a pairing in which the side measured plays the first
    /// character are played.
    one_way: bool,
    /// How many ticks apart the tactic that makes one move every so often makes it.
    every_ticks: u32,
    /// The character the partners of a team match play, when it isn't the leaders' own.
    partner: Option<String>,
    /// The file each pair's line is written to, when one is asked for.
    pairs: Option<PathBuf>,
    /// The two files of pairs a comparison reads.
    pairs_before: Option<PathBuf>,
    pairs_after: Option<PathBuf>,
    /// The loops named one by one, the most steps a loop played has, and how many matches
    /// loops mode plays at once.
    loops: Vec<String>,
    loops_of: usize,
    threads: Option<usize>,
    /// Where loop-study writes every decision.
    detail: Option<String>,
    /// The set of the split a run is played on, when one is asked for.
    set: Option<Set>,
    /// The places of the roster roster mode reads, the first and the last.
    places: [usize; 2],
}

fn options() -> Options {
    let mut arguments = std::env::args().skip(1);
    let Some(game) = arguments.next() else {
        eprintln!("usage: computer_strength <game folder> [--character name|@place] [--levels 1,4,8] [--seeds 8] [--mode tactics|ladder|learning|trace|audit|scripts|loops|loop-study|people|roster] [--set train|held-out|all] [--tactics stock|new|all] [--tactic name] [--policy both|adaptive|state-aware] [--format text|tsv]");
        std::process::exit(2);
    };
    let mut options = Options {
        game: PathBuf::from(game),
        characters: Vec::new(),
        levels: vec![1, 4, 8],
        seeds: 8,
        stage: "kfm.def".to_string(),
        fight_screen: "data/fight.def".to_string(),
        game_size: Size::new(GAME_WIDTH, GAME_HEIGHT),
        mode: "tactics".to_string(),
        tactics: Vec::new(),
        tactic_set: None,
        against_computer: false,
        policy: Policy::Adaptive,
        policies: vec![Policy::StateAware, Policy::Adaptive],
        format: Format::Text,
        levels_asked: false,
        seeds_asked: false,
        sampled_one_in: SAMPLED_ONE_IN,
        ignore_modes: false,
        rests: RestRule::FAIR,
        one_way: false,
        every_ticks: EVERY_TICKS,
        partner: None,
        pairs: None,
        pairs_before: None,
        pairs_after: None,
        loops: Vec::new(),
        loops_of: simple_loops::MOST_STEPS,
        threads: None,
        detail: None,
        set: None,
        places: [1, 1],
    };
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().expect("an option has a value");
        match argument.as_str() {
            "--character" => options.characters.push(value()),
            "--levels" => {
                options.levels = value()
                    .split(',')
                    .map(|level| level.parse().expect("a level is a number"))
                    .collect();
                options.levels_asked = true;
            }
            "--seeds" => {
                options.seeds = value().parse().expect("seeds is a number");
                options.seeds_asked = true;
            }
            "--stage" => options.stage = value(),
            "--fight-screen" => options.fight_screen = value(),
            "--size" => {
                let size = value();
                let (width, height) = size.split_once('x').expect("a size is written 640x480");
                let number = |text: &str| text.parse().expect("a size is two numbers");
                options.game_size = Size::new(number(width), number(height));
            }
            "--mode" => options.mode = value(),
            "--unlearning" => options.policy = Policy::StateAware,
            "--tactic" => {
                let name = value();
                if name == "computer" {
                    options.against_computer = true;
                    continue;
                }
                let tactic = Tactic::named().find(|tactic| tactic.name() == name);
                options
                    .tactics
                    .push(tactic.unwrap_or_else(|| panic!("no tactic is named {name}")));
            }
            "--tactics" => options.tactic_set = Some(value()),
            "--policy" => {
                options.policies = match value().as_str() {
                    "both" => vec![Policy::StateAware, Policy::Adaptive],
                    "adaptive" => vec![Policy::Adaptive],
                    "state-aware" => vec![Policy::StateAware],
                    other => panic!("{other} isn't a policy"),
                };
            }
            "--format" => {
                options.format = match value().as_str() {
                    "text" => Format::Text,
                    "tsv" => Format::Columns,
                    other => panic!("{other} isn't a format"),
                };
            }
            "--sample-one-in" => options.sampled_one_in = value().parse().expect("a number of decisions"),
            "--ignore-modes" => options.ignore_modes = true,
            "--one-way" => options.one_way = true,
            "--every" => options.every_ticks = value().parse().expect("a number of ticks"),
            "--partner" => options.partner = Some(value()),
            "--pairs" => options.pairs = Some(PathBuf::from(value())),
            "--before" => options.pairs_before = Some(PathBuf::from(value())),
            "--after" => options.pairs_after = Some(PathBuf::from(value())),
            "--rests" => options.rests = rest_rule_named(&value()),
            "--loop" => options.loops.push(value()),
            "--loops-of" => options.loops_of = value().parse().expect("a number of steps"),
            "--threads" => options.threads = Some(value().parse().expect("a number of threads")),
            "--detail" => options.detail = Some(value()),
            "--set" => {
                let name = value();
                options.set = Some(Set::named(&name).unwrap_or_else(|| panic!("{name} isn't a set")));
            }
            "--places" => {
                let places = value();
                let number = |text: &str| text.parse().expect("places are written 1-20");
                options.places = match places.split_once('-') {
                    Some((first, last)) => [number(first), number(last)],
                    None => [number(&places), number(&places)],
                };
            }
            other => panic!("{other} isn't an option"),
        }
    }
    if options.characters.is_empty() {
        options.characters.push("kfm".to_string());
    }
    options
}

/// The rule `name` asks for: `fair`, `none`, or the most starts of one attack, the most of
/// things fired and the ticks a start counts for, with commas between.
fn rest_rule_named(name: &str) -> RestRule {
    match name {
        "fair" => RestRule::FAIR,
        "none" => RestRule::NONE,
        numbers => {
            let numbers: Vec<u16> = numbers
                .split(',')
                .map(|number| number.parse().expect("a rule is fair, none or three numbers"))
                .collect();
            let [most_starts, most_ranged_starts, rested_for] = numbers[..] else {
                panic!("a rule is fair, none or three numbers");
            };
            RestRule {
                most_starts: most_starts as u8,
                most_ranged_starts: most_ranged_starts as u8,
                rested_for,
            }
        }
    }
}

/// The pairings measured, and whether only one way: with the side measured always playing the
/// first character asked for against the last.
struct Pairings {
    files: Vec<FightFiles>,
    one_way: bool,
    /// What each character is called in what is printed, by its catalog's digest: its place on
    /// the roster when it was asked for by that, so that no name of a game's own is printed, or
    /// else the name its files give, as before places.
    labels: Vec<(u64, String)>,
}

impl Pairings {
    /// What the character of `catalog` is called in what is printed.
    fn label_of(&self, catalog: &mugen_characters::MoveCatalog) -> &str {
        self.labels
            .iter()
            .find(|(digest, _)| *digest == catalog.digest())
            .map_or("?", |(_, label)| label.as_str())
    }
}

/// The `.def` of the character asked for as `asked` in `game`: a folder of `chars`, or a place
/// on the roster.
fn definition_asked(game: &std::path::Path, asked: &str) -> PathBuf {
    match roster::place_asked(asked) {
        Some(place) => roster::definition_at(game, place).unwrap_or_else(|error| panic!("{asked}: {error}")),
        None => stock_definition(game, asked),
    }
}

impl std::ops::Deref for Pairings {
    type Target = [FightFiles];

    fn deref(&self) -> &[FightFiles] {
        &self.files
    }
}

/// Each pairing of the characters asked for: the first against itself, and against each
/// other. One way, the first against the last and the last against the first, and no more.
fn pairings(options: &Options) -> Pairings {
    let game = options.game.as_path();
    let characters = &options.characters;
    let read = |name: &str| {
        read_character(game, &definition_asked(game, name), options.game_size.width)
            .unwrap_or_else(|error| panic!("{name} doesn't load: {error}"))
    };
    let fight_screen = || {
        FightScreenDefinition::from_text(
            "fight.def",
            &read_text(&game.join(&options.fight_screen)).expect("the fight screen's file is there"),
        )
    };
    let pairing = |first: &str, second: &str| FightFiles {
        stage: read_stage(game, &options.stage).expect("the stage loads"),
        fight_screen: fight_screen(),
        first: read(first),
        second: read(second),
        game_size: options.game_size,
    };
    let (first, last) = (&characters[0], &characters[characters.len() - 1]);
    let labelled = |files: Vec<FightFiles>, one_way: bool, names: &[&String]| {
        let mut labels: Vec<(u64, String)> = Vec::new();
        for (pairing, (first, second)) in files.iter().zip(names.chunks(2).map(|pair| (pair[0], pair[1]))) {
            for (character, name) in [(&pairing.first, first), (&pairing.second, second)] {
                if !labels.iter().any(|(digest, _)| *digest == character.moves.digest()) {
                    // A character by its folder keeps the name its files give, as before places.
                    let label = match roster::place_asked(name) {
                        Some(_) => name.to_string(),
                        None => character.name.clone(),
                    };
                    labels.push((character.moves.digest(), label));
                }
            }
        }
        Pairings { files, one_way, labels }
    };
    if options.mode == "teams" {
        // One fight: the leaders' character, and the partners'.
        let partner = options.partner.as_ref().unwrap_or(first);
        return labelled(vec![pairing(first, partner)], false, &[first, partner]);
    }
    if options.one_way {
        return labelled(
            vec![pairing(first, last), pairing(last, first)],
            true,
            &[first, last, last, first],
        );
    }
    let mut files = vec![pairing(first, first)];
    let mut names = vec![first, first];
    for other in &characters[1..] {
        files.push(pairing(first, other));
        files.push(pairing(other, first));
        names.extend([first, other, other, first]);
    }
    labelled(files, false, &names)
}

/// Plays `tactic` on the first side against someone who holds nothing, and prints what its
/// player did while the rounds were fought: how long it was in the air and attacking, the life
/// it took, and the states it spent most ticks in.
fn watch_script(files: &FightFiles, scripted: Scripted) {
    let tactic = scripted.tactic;
    let idle = Scripted {
        tactic: Tactic::Idle,
        ..scripted
    };
    let seats = [Seat::Script(scripted), Seat::Script(idle)];
    let Match {
        data,
        briefs,
        mut state,
        mut computers,
        mut scripts,
    } = Match::new(files, seats, FIRST_SEED);
    let mut ticks_in: BTreeMap<i32, u32> = BTreeMap::new();
    let (mut fought, mut in_the_air, mut attacking, mut taken) = (0, 0, 0, 0);
    let mut their_life = state.players.roots()[1].life();
    for _ in 0..LONGEST_MATCH {
        let held = scripts_hold(&mut scripts, &state, &data);
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        let roots = state.players.roots();
        taken += (their_life - roots[1].life()).max(0);
        their_life = roots[1].life();
        if state.is_fought() {
            fought += 1;
            in_the_air += (roots[0].state_type() == StateType::Air) as u32;
            attacking += (roots[0].move_type() == MoveType::Attack) as u32;
            *ticks_in.entry(roots[0].state_number()).or_default() += 1;
        }
        if state.score.is_over() {
            break;
        }
    }
    let mut most: Vec<(i32, u32)> = ticks_in.into_iter().collect();
    most.sort_by_key(|(state, ticks)| (std::cmp::Reverse(*ticks), *state));
    let states: Vec<String> = most
        .iter()
        .take(STATES_PRINTED)
        .map(|(state, ticks)| format!("{state} x{ticks}"))
        .collect();
    let percent = |ticks: u32| ticks * WHOLE / fought.max(1);
    println!(
        "{:<21} {fought:>5} ticks fought, {:>3}% in the air, {:>3}% attacking, took {:>5} life; states {}",
        tactic.name(),
        percent(in_the_air),
        percent(attacking),
        taken,
        states.join(", ")
    );
}

/// Plays one match of `files` between `seats` from `seed`, the first of them a computer player,
/// and prints the shares it takes its opponent to have in a situation every time they change:
/// the tick of the match and of the round, the situation by its index, and the share of each
/// thing the opponent may begin, in 4096ths, in the order nothing, guard, strike, low, jump,
/// ranged, throw.
fn watch_habits(files: &FightFiles, seats: [Seat; 2], seed: i32) {
    let Match {
        data,
        briefs,
        mut state,
        mut computers,
        mut scripts,
    } = Match::new(files, seats, seed);
    let mut last = [None; TacticalContext::COUNT];
    println!("#columns\thabits\ttick\tround_tick\tsituation\tnothing\tguard\tstrike\tlow\tjump\tranged\tthrow");
    for _ in 0..LONGEST_MATCH {
        let held = scripts_hold(&mut scripts, &state, &data);
        state.tick_with(&data, held, &mut computers.lent(&briefs));
        let Some(player) = computers.player(0) else {
            break;
        };
        for (index, last) in last.iter_mut().enumerate() {
            let shares = player.their_shares(TacticalContext::from_index(index));
            if *last != Some(shares) {
                let shares_said: Vec<String> = shares.iter().map(u16::to_string).collect();
                println!(
                    "habits\t{}\t{}\t{index}\t{}",
                    state.tick,
                    state.round.fought_ticks,
                    shares_said.join("\t")
                );
                *last = Some(shares);
            }
        }
        if state.score.is_over() {
            break;
        }
    }
    println!("winner {:?}", state.score.winner);
}

/// The tactics the options ask for: those named, after the set when one is asked for too, or
/// the stock set when nothing is.
fn tactics_asked(options: &Options) -> Vec<Tactic> {
    let named = options.tactics.iter().copied();
    let set = match options.tactic_set.as_deref() {
        None if !options.tactics.is_empty() => Vec::new(),
        None | Some("stock") => Tactic::PLAIN.to_vec(),
        Some("new") => Tactic::FROM_CATALOG.to_vec(),
        Some("all") => Tactic::all().collect(),
        Some("modes") => Tactic::FROM_MODES.to_vec(),
        Some("coming-in") => Tactic::COMING_IN.to_vec(),
        Some("personas") => Tactic::PERSONAS.to_vec(),
        Some("repeating") => Tactic::REPEATING.to_vec(),
        Some(other) => panic!("{other} isn't a set of tactics"),
    };
    let mut asked = set;
    for tactic in named {
        if !asked.contains(&tactic) {
            asked.push(tactic);
        }
    }
    asked
}

/// The loops loops mode plays: those made from the moves of each character that plays in a
/// loop's seat, which is any character of the pairings, or one way the last alone, of at most
/// `--loops-of` steps, only those named by `--loop` when any is, and only those of the set
/// `--set` names when it is given. It prints them, by how many steps they have. A pairing
/// whose character in the loop's seat can't play a loop leaves it out ([`plays_its_loop`]).
/// With them, the names of the held-out loops among all those made.
fn loops_asked(files: &Pairings, options: &Options) -> (Vec<NamedLoop>, Vec<String>) {
    // Each character once, by its catalog, with its name.
    let mut digests: Vec<u64> = Vec::new();
    let mut seated: Vec<(&str, Representatives)> = Vec::new();
    let in_the_seat: Vec<&mugen_characters::CharacterData> = if files.one_way {
        // One way, the loop's seat is always the last character's.
        vec![&files[0].second]
    } else {
        files
            .iter()
            .flat_map(|pairing| [&pairing.first, &pairing.second])
            .collect()
    };
    for character in in_the_seat {
        if !digests.contains(&character.moves.digest()) {
            digests.push(character.moves.digest());
            seated.push((files.label_of(&character.moves), Representatives::of(&character.moves)));
        }
    }
    let representatives: Vec<Representatives> = seated.iter().map(|(_, representatives)| *representatives).collect();
    let made = loops_of_each(&representatives);
    let sets = loop_sets(&made);
    let held_out_names: Vec<String> = made
        .iter()
        .zip(&sets)
        .filter(|(_, set)| **set == simple_loops::LoopSet::HeldOut)
        .map(|(made, _)| made.name.clone())
        .collect();
    for name in &options.loops {
        if !made.iter().any(|made| &made.name == name) {
            let names: Vec<&str> = made.iter().map(|made| made.name.as_str()).collect();
            panic!("no loop is named {name}: the loops are {}", names.join(", "));
        }
    }
    let asked: Vec<NamedLoop> = made
        .into_iter()
        .zip(sets)
        .filter(|(_, set)| options.set.is_none_or(|asked| asked.plays(*set)))
        .map(|(made, _)| made)
        .filter(|made| made.simple.steps().len() <= options.loops_of)
        .filter(|made| options.loops.is_empty() || options.loops.contains(&made.name))
        .collect();
    let of_steps = |steps: usize| asked.iter().filter(|made| made.simple.steps().len() == steps).count();
    let counts: Vec<String> = (1..=simple_loops::MOST_STEPS)
        .map(|steps| format!("{} of {steps} steps", of_steps(steps)))
        .collect();
    println!(
        "loops of {}: {}, {}",
        seated.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(" and "),
        asked.len(),
        counts.join(", ")
    );
    if options.set.is_some() {
        let of_family = |family: LoopFamily| asked.iter().filter(|made| made.family == family).count();
        let families: Vec<String> = LoopFamily::ALL
            .iter()
            .map(|family| format!("{} {}", of_family(*family), family.name()))
            .collect();
        println!("loops by family: {}", families.join(", "));
    }
    for made in &asked {
        // Which characters can't play it.
        let unable: Vec<&str> = (seated.iter())
            .filter(|(_, representatives)| !representatives.can_play(&made.simple))
            .map(|(name, _)| *name)
            .collect();
        if unable.is_empty() {
            println!("loop\t{}\t{} steps", made.name, made.simple.steps().len());
        } else {
            println!(
                "loop\t{}\t{} steps\tnot played where {} is in its seat",
                made.name,
                made.simple.steps().len(),
                unable.join(" or ")
            );
        }
    }
    (asked, held_out_names)
}

/// The seeds a run of loops, loop-study or people mode is played from: those of the set asked
/// for, the first `--seeds` of them when that is given; or, with no set, the first `--seeds`
/// places, from `SEED_PLACE_FROM` when it is set.
fn seeds_played(options: &Options) -> Vec<i32> {
    let Some(set) = options.set else {
        return (0..options.seeds).map(seed_at).collect();
    };
    assert!(
        std::env::var_os("SEED_PLACE_FROM").is_none(),
        "a set's seeds are fixed: SEED_PLACE_FROM can't move them"
    );
    let places = set.seed_places();
    let count = if options.seeds_asked {
        (options.seeds.max(0) as usize).min(places.len())
    } else {
        places.len()
    };
    places[..count]
        .iter()
        .map(|place| FIRST_SEED + place * SEED_STEP)
        .collect()
}

/// Prints the split a run is played on, when a set was asked for.
fn print_split(options: &Options, seeds: &[i32], held_out_loops: &[String]) {
    if let Some(set) = options.set {
        let names: Vec<&str> = held_out_loops.iter().map(String::as_str).collect();
        for line in held_out::split_lines(set, seeds, &names) {
            println!("{line}");
        }
    }
}

/// One row of loops mode: a computer player at a level, with a policy, against a loop, by its
/// place among the loops.
struct LoopRow {
    level: i32,
    policy: Policy,
    loop_place: usize,
    computer: Seat,
}

/// Plays each of `rows` from `seeds` seeds on both sides, `threads` rows at once, and says what
/// each came to, in the order of `rows`.
fn measure_loops(files: &Pairings, loops: &[NamedLoop], rows: &[LoopRow], seeds: &[i32], threads: usize) -> Vec<Tally> {
    let next_row = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let tallies: Mutex<Vec<Option<Tally>>> = Mutex::new((0..rows.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let place = next_row.fetch_add(1, Ordering::Relaxed);
                let Some(row) = rows.get(place) else {
                    break;
                };
                let opponent = Seat::Loop(loops[row.loop_place].simple);
                let tally = measure_on(files, row.computer, opponent, seeds);
                tallies.lock().unwrap_or_else(|poisoned| poisoned.into_inner())[place] = Some(tally);
                let done = finished.fetch_add(1, Ordering::Relaxed) + 1;
                // How far a long run has come, on the error stream.
                if done.is_multiple_of(loops.len().max(1)) || done == rows.len() {
                    eprintln!("loops: {done} of {} rows played", rows.len());
                }
            });
        }
    });
    tallies
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .into_iter()
        .map(|tally| tally.expect("every row was played"))
        .collect()
}

/// Plays each of `rows`, its two seats, from each of `seeds` on both sides, `threads` rows at
/// once, and says what each came to for the first seat, in the order of `rows`.
fn measure_in_parallel(files: &Pairings, rows: &[[Seat; 2]], seeds: &[i32], threads: usize) -> Vec<Tally> {
    let next_row = AtomicUsize::new(0);
    let tallies: Mutex<Vec<Option<Tally>>> = Mutex::new((0..rows.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let place = next_row.fetch_add(1, Ordering::Relaxed);
                let Some([first, second]) = rows.get(place) else {
                    break;
                };
                let tally = measure_on(files, *first, *second, seeds);
                tallies.lock().unwrap_or_else(|poisoned| poisoned.into_inner())[place] = Some(tally);
            });
        }
    });
    tallies
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .into_iter()
        .map(|tally| tally.expect("every row was played"))
        .collect()
}

/// The pairs of `tally` that are whole, with no fault, by their pairing and seed.
fn whole_pairs(tally: &Tally) -> BTreeMap<(usize, i32), &PairOutcome> {
    (tally.pairs.iter())
        .filter(|pair| pair.faults == 0 && pair.matches > 0)
        .map(|pair| ((pair.pairing, pair.seed), pair))
        .collect()
}

/// A row the computer wins or loses this many times in ten is read by its life lead instead of
/// its match score, as the margin says.
const NINE_IN_TEN: f64 = 90.0;

/// Prints people mode's table from `tallies`, a row a level of `levels` and stand-in, the
/// stand-ins of a level in turn: the computer's match score and life lead with their bounds, and
/// for each level after the first, the paired difference with the level before it against the
/// same stand-in. That is a step of the ladder when its lower bound is above nothing; it is read
/// by match score, or by life lead where both levels win or both lose nine matches in ten, as
/// the margin reads such a row. Then what each stand-in did, as someone watching would put it.
fn print_people(levels: &[i32], tallies: &[Tally]) {
    let kinds = StandIn::ALL.len();
    println!(
        "the computer against stand-ins for people: its match score and life lead a round, in points, with one-sided 95% \
         bounds over pairs; a step is read by life lead where both levels score {NINE_IN_TEN} or more, or {} or less",
        WHOLE as f64 - NINE_IN_TEN
    );
    let score_of = |pair: &PairOutcome| pair.score() * WHOLE as f64;
    let lead_of = |pair: &PairOutcome| pair.life_lead_a_round();
    let one_sided = |rows: &BTreeMap<(usize, i32), &PairOutcome>, of: &dyn Fn(&PairOutcome) -> f64| {
        Bounded::of(&rows.values().map(|pair| of(pair)).collect::<Vec<_>>())
    };
    let saturated = |score: f64| score >= NINE_IN_TEN || score <= WHOLE as f64 - NINE_IN_TEN;
    for (place, level) in levels.iter().enumerate() {
        for (kind_place, kind) in StandIn::ALL.iter().enumerate() {
            let tally = &tallies[place * kinds + kind_place];
            let pairs = whole_pairs(tally);
            let score = one_sided(&pairs, &score_of);
            let lead = one_sided(&pairs, &lead_of);
            let step = place.checked_sub(1).map(|below| {
                let under = whole_pairs(&tallies[below * kinds + kind_place]);
                let difference = |of: &dyn Fn(&PairOutcome) -> f64| {
                    let differences: Vec<f64> = (pairs.iter())
                        .filter_map(|(key, pair)| under.get(key).map(|other| of(pair) - of(other)))
                        .collect();
                    Bounded::of(&differences)
                };
                let by_lead = saturated(score.mean) && saturated(one_sided(&under, &score_of).mean);
                let (read_by, step) = if by_lead {
                    ("life lead", difference(&lead_of))
                } else {
                    ("score", difference(&score_of))
                };
                (levels[below], read_by, step)
            });
            let step_text = match step {
                None => String::new(),
                Some((below, read_by, step)) => format!(
                    "  over level {below} by {read_by}: {:+6.1} ({:+6.1} to {:+6.1}) {}",
                    step.mean,
                    step.lower,
                    step.upper,
                    if step.lower > 0.0 {
                        "beats it"
                    } else if step.upper < 0.0 {
                        "loses to it"
                    } else {
                        "not told apart"
                    }
                ),
            };
            println!(
                "level {level} against {:<8}  score {:5.1} ({:5.1} to {:5.1})  life lead {:+6.1} ({:+6.1} to {:+6.1})  W/D/L {:>3}/{:>3}/{:>3}  pairs {}{}{}",
                kind.name(),
                score.mean,
                score.lower,
                score.upper,
                lead.mean,
                lead.lower,
                lead.upper,
                tally.wins,
                tally.draws,
                tally.losses,
                pairs.len(),
                if tally.faults > 0 {
                    format!("  faults {}", tally.faults)
                } else {
                    String::new()
                },
                step_text
            );
        }
    }
    println!("what each stand-in did against each level");
    for (place, level) in levels.iter().enumerate() {
        for (kind_place, kind) in StandIn::ALL.iter().enumerate() {
            let tally = &tallies[place * kinds + kind_place];
            println!("level {level} {:<8} it:   {}", kind.name(), tally.their_profile.line());
        }
    }
}

/// What the computer came to against one loop: the match score of its pairs and their life lead
/// a round, each with its bounds, in percentage points.
struct AgainstLoop<'a> {
    name: &'a str,
    tally: &'a Tally,
    score: Bounded,
    life_lead: Bounded,
}

impl AgainstLoop<'_> {
    /// Whether the computer won less than half its matches against it.
    fn beats_the_computer(&self) -> bool {
        self.tally.wins * 2 < self.tally.matches
    }

    fn numbers(&self) -> String {
        format!(
            "score {:5.1} ({:5.1} to {:5.1})  life lead {:+6.1} ({:+6.1} to {:+6.1})  W/D/L {:>3}/{:>3}/{:>3}{}{}",
            self.score.mean,
            self.score.lower,
            self.score.upper,
            self.life_lead.mean,
            self.life_lead.lower,
            self.life_lead.upper,
            self.tally.wins,
            self.tally.draws,
            self.tally.losses,
            if self.tally.faults > 0 {
                format!("  faults {}", self.tally.faults)
            } else {
                String::new()
            },
            if self.tally.not_played > 0 {
                format!("  not played {}: its character can't", self.tally.not_played)
            } else {
                String::new()
            }
        )
    }
}

/// Prints the loops by how badly the computer at `level` with `policy` did against them, the
/// worst first, and says the line that sums the level up: its worst loop, and how many loops
/// it won less than half its matches against.
fn print_loops_of_level(level: i32, policy: &str, loops: &[NamedLoop], tallies: &[Tally]) -> String {
    let points = |values: Vec<f64>| Bounded::of(&values);
    for (made, tally) in loops.iter().zip(tallies).filter(|(_, tally)| tally.matches == 0) {
        println!(
            "level {level} {policy}: {} not played in {} matches: no character in its seat can play it",
            made.name, tally.not_played
        );
    }
    let mut against: Vec<AgainstLoop> = loops
        .iter()
        .zip(tallies)
        .filter(|(_, tally)| tally.matches > 0)
        .map(|(made, tally)| {
            let whole = tally.pairs.iter().filter(|pair| pair.faults == 0 && pair.matches > 0);
            AgainstLoop {
                name: &made.name,
                tally,
                score: points(whole.clone().map(|pair| pair.score() * WHOLE as f64).collect()),
                life_lead: points(whole.map(|pair| pair.life_lead_a_round()).collect()),
            }
        })
        .collect();
    against.sort_by(|first, second| {
        first
            .score
            .mean
            .total_cmp(&second.score.mean)
            .then(first.life_lead.mean.total_cmp(&second.life_lead.mean))
    });
    let beaten_by = against.iter().filter(|row| row.beats_the_computer()).count();
    println!(
        "level {level} {policy}: the computer wins less than half its matches against {beaten_by} of {} loops",
        against.len()
    );
    for row in &against {
        println!("    {}  {}", row.numbers(), row.name);
    }
    match against.first() {
        Some(worst) => format!(
            "level {level} {policy:<10}  {:<40}  {}  loses to {beaten_by} of {}",
            worst.name,
            worst.numbers(),
            against.len()
        ),
        None => format!("level {level} {policy}: no loop was played"),
    }
}

/// Audits the computer player at `level` against `opponent`, on both sides from `seeds`
/// seeds, and prints what was found under `title`.
fn audit(files: &[FightFiles], level: i32, opponent: Seat, title: &str, options: &Options) {
    let audited = Seat::Computer {
        level,
        policy: options.policy,
        ignores_modes: options.ignore_modes,
        rests: options.rests,
    };
    let mut audit = Audit::new(options.sampled_one_in, title);
    let mut faults = 0;
    for files in files {
        for seed in (0..options.seeds).map(seed_at) {
            for (side, seats) in [[audited, opponent], [opponent, audited]].into_iter().enumerate() {
                let finished = without_fault(seed, side, || {
                    audit.audit_match(Match::new(files, seats, seed), side);
                });
                faults += finished.is_none() as u32;
            }
        }
    }
    audit.print(title, options.format == Format::Columns);
    if faults > 0 {
        println!("audit {title}: {faults} matches panicked, and what they had found by then is counted");
    }
}

fn main() {
    let options = options();
    if options.mode == "compare" {
        let (Some(before), Some(after)) = (&options.pairs_before, &options.pairs_after) else {
            panic!("a comparison takes --before and --after, two files of pairs");
        };
        print_runs_compared(&read_pairs(before), &read_pairs(after));
        return;
    }
    if options.mode == "roster" {
        // Nothing is played, and no character is asked for.
        let threads = (options.threads)
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |threads| threads.get()));
        roster_report::print_roster(&options.game, options.places, options.game_size.width, threads);
        return;
    }
    let files = pairings(&options);
    let computer = |level: i32, policy: Policy| Seat::Computer {
        level,
        policy,
        ignores_modes: options.ignore_modes,
        rests: options.rests,
    };
    let script = |tactic: Tactic| {
        Seat::Script(Scripted {
            tactic,
            every_ticks: options.every_ticks,
        })
    };
    let tactics = tactics_asked(&options);
    keep_panics();
    println!(
        "policy version {}, characters {:?}, {} seeds, both sides",
        mugen_ai::POLICY_VERSION,
        options.characters,
        // A set's seeds are as many as it has, or the first `--seeds` of them.
        if options.set.is_some() {
            seeds_played(&options).len() as i32
        } else {
            options.seeds
        }
    );
    let columns = options.format == Format::Columns;
    if columns && !["audit", "trace", "teams", "loops"].contains(&options.mode.as_str()) {
        println!("{RESULT_COLUMNS}");
    }
    let characters = [
        options.characters[0].as_str(),
        options.characters.last().map_or("", String::as_str),
    ];
    let asked: Vec<String> = std::env::args().skip(1).collect();
    let pairs_file = RefCell::new(
        options
            .pairs
            .as_deref()
            .map(|path| PairsFile::create(path, &format!("computer_strength {}", asked.join(" ")))),
    );
    let pair_rows: RefCell<Vec<PairRow>> = RefCell::new(Vec::new());
    let print = |tally: &Tally, label: String, level: i32, policy: String, opponent: String| {
        if let Some(file) = pairs_file.borrow_mut().as_mut() {
            for pair in &tally.pairs {
                let key = PairKey {
                    mode: options.mode.clone(),
                    level,
                    policy: policy.clone(),
                    opponent: opponent.clone(),
                    characters: characters.map(str::to_string),
                    pairing: pair.pairing,
                    seed: pair.seed,
                };
                let row = PairRow::of(key, pair);
                file.write(&row);
                pair_rows.borrow_mut().push(row);
            }
        }
        if columns {
            tally.print_columns(&Measured {
                mode: &options.mode,
                level,
                policy,
                opponent,
                characters,
            });
        } else {
            tally.print(&label);
        }
    };
    match options.mode.as_str() {
        "tactics" => {
            for level in &options.levels {
                for tactic in &tactics {
                    for policy in &options.policies {
                        let tally = measure(&files, computer(*level, *policy), script(*tactic), options.seeds);
                        let label = format!("level {level} {policy:?} against {}", tactic.name());
                        print(&tally, label, *level, format!("{policy:?}"), tactic.name().to_string());
                    }
                }
            }
        }
        // Against a tactic that keeps away: the results with what the computer got out of
        // coming in.
        "approach" => {
            for level in &options.levels {
                for tactic in &tactics {
                    let policy = Policy::Adaptive;
                    let tally = measure(&files, computer(*level, policy), script(*tactic), options.seeds);
                    tally.print(&format!("level {level} against {}", tactic.name()));
                    println!("    {}", tally.approach.line(tally.matches));
                }
            }
        }
        "ladder" => {
            for pair in options.levels.windows(2) {
                let (lower, higher) = (pair[0], pair[1]);
                let policy = Policy::Adaptive;
                let tally = measure(&files, computer(higher, policy), computer(lower, policy), options.seeds);
                let label = format!("level {higher} against level {lower}");
                print(&tally, label, higher, format!("{policy:?}"), format!("level-{lower}"));
            }
        }
        "teams" => {
            let setting = TeamSetting {
                policy: Policy::Adaptive,
                ignores_modes: options.ignore_modes,
                rests: options.rests,
                round_time: ROUND_TIME,
                longest_match: LONGEST_MATCH,
            };
            for pair in options.levels.windows(2) {
                let (lower, higher) = (pair[0], pair[1]);
                let mut tally = TeamTally::default();
                // A pair against its like is the same match whichever side is measured: it
                // is played once from each seed, and the wins are the first side's.
                let sides_measured = if higher == lower { 1 } else { 2 };
                for seed in (0..options.seeds).map(seed_at) {
                    let orders = [[higher, lower], [lower, higher]];
                    for (side, levels) in orders.into_iter().enumerate().take(sides_measured) {
                        match without_fault(seed, side, || play_teams(&files[0], levels, &setting, seed)) {
                            Some(outcome) => tally.add(&outcome, side),
                            None => tally.add_fault(),
                        }
                    }
                }
                if columns {
                    let partner = options.partner.as_deref().unwrap_or(characters[0]);
                    tally.print_columns([higher, lower], [characters[0], partner]);
                } else if higher == lower {
                    tally.print(&format!("the first of two pairs at level {higher}"));
                } else {
                    tally.print(&format!("a pair at level {higher} against a pair at level {lower}"));
                }
            }
        }
        "rests-worth" => {
            let policy = Policy::Adaptive;
            for level in &options.levels {
                let seat = |rests: RestRule| Seat::Computer {
                    level: *level,
                    policy,
                    ignores_modes: options.ignore_modes,
                    rests,
                };
                let tally = measure(&files, seat(options.rests), seat(RestRule::NONE), options.seeds);
                let label = format!("level {level} resting against not resting");
                print(&tally, label, *level, format!("{policy:?}"), "no-rests".to_string());
            }
        }
        "learning" => {
            let policy = Policy::Adaptive;
            for level in &options.levels {
                let learns = computer(*level, policy);
                let knows = computer(*level, Policy::StateAware);
                let tally = measure(&files, learns, knows, options.seeds);
                let label = format!("level {level} {policy:?} against StateAware");
                print(&tally, label, *level, format!("{policy:?}"), "StateAware".to_string());
            }
        }
        "trace" => {
            let level = options.levels[0];
            // Against a loop when one is named, else the first tactic.
            let opponent = match loops_asked(&files, &options).0.first() {
                Some(made) if !options.loops.is_empty() => Seat::Loop(made.simple),
                _ => script(tactics[0]),
            };
            let seats = [computer(level, options.policy), opponent];
            // One match unless more seeds are asked for, from the seeds every mode plays.
            let seeds = if options.seeds_asked { options.seeds } else { 1 };
            for seed in (0..seeds).map(seed_at) {
                println!("seed {seed}");
                let outcome = play(&files[0], seats, seed, true);
                println!("winner {:?}, {:?}", outcome.winner, outcome.counters[0]);
            }
        }
        "learning-trace" => {
            let level = options.levels[0];
            let seats = [computer(level, Policy::Adaptive), computer(level, Policy::StateAware)];
            let outcome = play(&files[0], seats, FIRST_SEED, true);
            println!("winner {:?}, {:?}", outcome.winner, outcome.counters);
        }
        "habits" => {
            let seats = [computer(options.levels[0], options.policy), script(tactics[0])];
            watch_habits(&files[0], seats, FIRST_SEED);
        }
        "modes-trace" => {
            let seat = |ignores_modes: bool| Seat::Computer {
                level: options.levels[0],
                policy: options.policy,
                ignores_modes,
                rests: options.rests,
            };
            let outcome = play(&files[0], [seat(false), seat(true)], FIRST_SEED, true);
            println!("winner {:?}, {:?}", outcome.winner, outcome.counters[0]);
        }
        "levels-trace" => {
            let [first, second] = options.levels[..] else {
                panic!("a trace of two levels takes --levels FIRST,SECOND");
            };
            let seats = [computer(first, options.policy), computer(second, options.policy)];
            let outcome = play(&files[0], seats, seed_at(options.seeds - 1), true);
            println!("winner {:?}, {:?}", outcome.winner, outcome.counters);
        }
        "scripts" => {
            for tactic in &tactics {
                let scripted = Scripted {
                    tactic: *tactic,
                    every_ticks: options.every_ticks,
                };
                watch_script(&files[0], scripted);
            }
        }
        "modes" => {
            for (place, character) in [&files[0].first, &files[files.len() - 1].second]
                .into_iter()
                .enumerate()
            {
                if place == 0 || options.characters.len() > 1 {
                    println!("# character {}", place + 1);
                    mode_report::print_modes(&character.moves);
                }
            }
        }
        "modes-worth" => {
            let policy = Policy::Adaptive;
            for level in &options.levels {
                let uses = Seat::Computer {
                    level: *level,
                    policy,
                    ignores_modes: false,
                    rests: options.rests,
                };
                let ignores = Seat::Computer {
                    level: *level,
                    policy,
                    ignores_modes: true,
                    rests: options.rests,
                };
                let tally = measure(&files, uses, ignores, options.seeds);
                let label = format!("level {level} with modes against without");
                print(
                    &tally,
                    label,
                    *level,
                    format!("{policy:?}"),
                    "without-modes".to_string(),
                );
            }
        }
        "audit" => {
            let levels = if options.levels_asked {
                options.levels.clone()
            } else {
                vec![AUDITED_LEVEL]
            };
            let against_tactics = if options.tactics.is_empty() && options.tactic_set.is_none() {
                Vec::new()
            } else {
                tactics
            };
            for level in levels {
                for tactic in &against_tactics {
                    let title = format!("level {level} against {}", tactic.name());
                    audit(&files, level, script(*tactic), &title, &options);
                }
                if options.against_computer || against_tactics.is_empty() {
                    let title = format!("level {level} against computer");
                    audit(&files, level, computer(level, options.policy), &title, &options);
                }
            }
        }
        "watched" => {
            for level in &options.levels {
                let mut of_level = WatchedTally::default();
                for tactic in &tactics {
                    let mut tally = WatchedTally::default();
                    for seed in (0..options.seeds).map(seed_at) {
                        let seats = [computer(*level, options.policy), script(*tactic)];
                        if let Some(watched) = without_fault(seed, 0, || audit_watching(&files[0], seats, *level, seed))
                        {
                            tally.add(watched);
                        }
                    }
                    tally.print(&format!("level {level} against {}", tactic.name()));
                    of_level.add(tally);
                }
                of_level.print(&format!("level {level}, all"));
            }
        }
        "loops" => {
            let (loops, held_out_loops) = loops_asked(&files, &options);
            let seeds = seeds_played(&options);
            print_split(&options, &seeds, &held_out_loops);
            let mut jobs: Vec<LoopRow> = Vec::new();
            for level in &options.levels {
                for policy in &options.policies {
                    for place in 0..loops.len() {
                        jobs.push(LoopRow {
                            level: *level,
                            policy: *policy,
                            loop_place: place,
                            computer: computer(*level, *policy),
                        });
                    }
                }
            }
            let threads = options
                .threads
                .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |threads| threads.get()));
            let tallies = measure_loops(&files, &loops, &jobs, &seeds, threads);
            let mut file = pairs_file.borrow_mut();
            let mut worst_lines = Vec::new();
            for (rows, tallies) in jobs.chunks(loops.len()).zip(tallies.chunks(loops.len())) {
                let (level, policy) = (rows[0].level, format!("{:?}", rows[0].policy));
                if let Some(file) = file.as_mut() {
                    for (made, tally) in loops.iter().zip(tallies) {
                        for pair in &tally.pairs {
                            let key = PairKey {
                                mode: options.mode.clone(),
                                level,
                                policy: policy.clone(),
                                opponent: made.name.clone(),
                                characters: characters.map(str::to_string),
                                pairing: pair.pairing,
                                seed: pair.seed,
                            };
                            file.write(&PairRow::of(key, pair));
                        }
                    }
                }
                worst_lines.push(print_loops_of_level(level, &policy, &loops, tallies));
            }
            println!("the worst loop at each level");
            for line in worst_lines {
                println!("{line}");
            }
        }
        "watched-teams" => {
            let [first, second] = options.levels[..] else {
                panic!("the watching of two against two takes --levels FIRST,SECOND");
            };
            let mut tallies = [WatchedTally::default(), WatchedTally::default()];
            for seed in (0..options.seeds).map(seed_at) {
                if let Some(watched) = without_fault(seed, 0, || audit_teams_watching(&files[0], [first, second], seed))
                {
                    for (tally, watched) in tallies.iter_mut().zip(watched) {
                        tally.add(watched);
                    }
                }
            }
            tallies[0].print(&format!("two against two, the leader at level {first}"));
            tallies[1].print(&format!("two against two, the other leader at level {second}"));
        }
        "loop-study" => {
            let seeds = seeds_played(&options);
            let (loops, held_out_loops) = loops_asked(&files, &options);
            print_split(&options, &seeds, &held_out_loops);
            // One way, the computer plays the first character from either side.
            let by_slot = if files.one_way {
                [&files[0], &files[1]]
            } else {
                [&files[0], &files[0]]
            };
            for named in loops {
                for level in &options.levels {
                    let mut out = String::new();
                    let detail_path = format!(
                        "{}-{}-level-{level}.tsv",
                        options.detail.as_deref().unwrap_or("loop-study"),
                        named.name
                    );
                    let mut detail =
                        std::io::BufWriter::new(std::fs::File::create(&detail_path).expect("a file for the decisions"));
                    loop_study::study_computer(
                        by_slot,
                        computer(*level, options.policy),
                        &named,
                        &seeds,
                        &mut out,
                        &mut detail,
                    );
                    println!(
                        "level {level} {:?} against {} ({} seeds, both sides; decisions in {detail_path})",
                        options.policy,
                        named.name,
                        seeds.len()
                    );
                    print!("{out}");
                }
            }
        }
        "people" => {
            let seeds = seeds_played(&options);
            print_split(&options, &seeds, &[]);
            let threads = options
                .threads
                .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |threads| threads.get()));
            let rows: Vec<[Seat; 2]> = (options.levels.iter())
                .flat_map(|level| StandIn::ALL.map(|kind| [computer(*level, options.policy), Seat::StandIn(kind)]))
                .collect();
            let tallies = measure_in_parallel(&files, &rows, &seeds, threads);
            if let Some(file) = pairs_file.borrow_mut().as_mut() {
                for (seats, tally) in rows.iter().zip(&tallies) {
                    let Seat::StandIn(kind) = seats[1] else { continue };
                    for pair in &tally.pairs {
                        let key = PairKey {
                            mode: options.mode.clone(),
                            level: level_of(seats[0]),
                            policy: format!("{:?}", options.policy),
                            opponent: kind.name().to_string(),
                            characters: characters.map(str::to_string),
                            pairing: pair.pairing,
                            seed: pair.seed,
                        };
                        file.write(&PairRow::of(key, pair));
                    }
                }
            }
            print_people(&options.levels, &tallies);
        }
        other => panic!("{other} isn't a mode"),
    }
    // What the pairs come to, when they were asked for: between the two policies of tactics
    // mode, and from an even match between two computer players.
    if pairs_file.borrow().is_some() {
        let rows = pair_rows.borrow();
        match options.mode.as_str() {
            "tactics" => print_policies_compared(
                &rows,
                &format!("{:?}", Policy::Adaptive),
                &format!("{:?}", Policy::StateAware),
            ),
            "ladder" | "learning" | "rests-worth" | "modes-worth" => print_against_even(&rows),
            _ => {}
        }
    }
}
