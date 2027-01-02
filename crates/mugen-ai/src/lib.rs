//! Computer players for M.U.G.E.N fights.
//!
//! A computer player here is the engine's own: it doesn't run what a character's files wrote to
//! play the character by themselves, and nothing here reads `AILevel`. It plays any character
//! through the same buttons a person has, with what the character's files say of its moves, a
//! [`MoveCatalog`](mugen_characters::MoveCatalog), as its knowledge of it.
//!
//! - [`Sight`] is everything it is told about a fight on a tick. Nothing else reaches it: it has
//!   no way to read buttons, commands, variables or random numbers, its opponent's or the fight's.
//! - [`DelayedSights`] makes it read its enemies as late as a person reacts, and keeps the
//!   tick each sight is of. [`EnemyIdentity`] names each enemy it is shown, and an
//!   [`EnemyRecord`] is what it keeps of one under that name, on every tick and whichever
//!   enemy its player faces: turning to another forgets nothing. What else can hit, the
//!   [`Hazard`]s, is kept once for all its enemies, each with a name of its own
//!   ([`HazardIdentity`]) for as long as it is on the screen.
//! - [`Situation`] is what it makes of a sight: how far the opponent is taken to be by now, and
//!   whether what it was seen starting is about to land or has left it open.
//! - [`Commitment`] is what an opponent is seen to commit to, and a [`TacticalContext`] says
//!   how likely each is taken to be where the two players stand, before anything is seen.
//! - [`OpponentHabits`] counts what this opponent was seen to begin, and moves those shares
//!   toward it ([`Shares`]); [`PastSituations`] says which situation a sight read late is of.
//! - [`Planner`](planner::Planner) weighs each [`Action`] against each commitment and picks,
//!   from the two sides' measured timelines and the distance ([`exchange`]) wherever both
//!   are known, and [`ActionValues`] corrects what it expected by what came of it. The
//!   opponent's habits and those corrections are what a player learns during a fight.
//! - [`Execution`] carries a [`Plan`] out with buttons and checks that the move came out, and
//!   [`MoveExperiences`] keeps what moves turned out to do.
//! - [`FallRecovery`] is the reflex that presses its character's way out of a fall, where its
//!   files spell one out, and [`FallCosts`] what trying to get out of its falls has cost a
//!   player that learns against choosing to stay down, which says how often it goes on
//!   pressing. While its
//!   player can do nothing no decision is made, and what to do when control comes back is
//!   chosen beforehand, as often as its level has something in mind by then.
//! - [`WatchedMoves`] is what each enemy's moves were seen to do, move by move, followed by
//!   [`MoveWatching`] late as the enemy is read and held against its own player on the tick
//!   seen ([`OwnTicks`]); [`CommitmentsSeen`] the last things each enemy committed to. What
//!   was watched tells how long what an enemy fires stays; how often it fires starts an
//!   [`ApproachPlan`], coming in on an enemy that keeps firing from out of reach, held across
//!   decisions.
//! - [`RecentStarts`] keeps the attacks it started lately, and [`RestRule`] makes one started
//!   too often rest: no computer player carries a match with one move.
//! - [`OtherOutcomes`] keeps what a move's buttons were seen to come out as instead of the
//!   move, so that the move rests with that attack.
//! - Its hands never start, by the buttons of something else, a move its character's rehearsal
//!   saw never give its player back ([`MoveMeasurements::lost_moves`]): where what they are
//!   about to hold would make that move's commands true, they hold off.
//! - [`Difficulty`] is what each of the eight levels changes, and [`Willingness`] what a level
//!   below the hardest is given of a person's hesitation: spells in which it doesn't set
//!   about an attack, and spells in which defending doesn't occur to it.
//! - [`CautionAllowance`] bounds the caution a player chooses with nothing needed now: past
//!   it, waiting and guarding aren't weighed while something engaging is left to do. Defence
//!   against what is seen coming is never bounded.
//! - [`ComputerPlayer`] holds all of it for one player, as plain values a fight can copy.
//! - [`WeighedDecision`] and [`OutcomeParts`] are for whoever measures how well the planner
//!   judges: what a decision weighed, and what some ticks came to in the planner's score. No
//!   game reads a decision this way.
//!
//! What sits between a fight and its computer players is here too:
//!
//! - [`ComputerSeats`] are the computer players of a fight, one [`ComputerSeat`] for each root
//!   player the computer can come to play. Lent the [`CharacterBriefs`] of the fight's
//!   characters, prepared once each catalog is final, they are the fight's [`ButtonSource`] for
//!   those players ([`LentSeats`]): each tick the fight asks them for buttons, they fill each
//!   player's [`Sight`] from the fight as it stands, and hand back what
//!   [`ComputerPlayer::step`] holds. The
//!   sight is the whole of what a player is told, and it is made of what the screen shows:
//!   no buttons, commands, variables or random numbers reach it, so the fight's state is read
//!   here and its player still can't read what a person couldn't. [`HabitsOfPeople`] is what
//!   they learned of the characters people play, kept from one fight to the next.
//! - A [`Rehearsal`] is a fight of its own that nobody watches, run before a real one: a
//!   character against a copy of itself, to measure what its moves do ([`MoveEntry`] presses
//!   them).
//!
//! The fight knows nothing of them: it takes buttons for its root players, from people or from
//! whatever [`ButtonSource`] it is handed, and runs.
//!
//! [`ButtonSource`]: mugen_fight::ButtonSource
//! [`MoveMeasurements::lost_moves`]: mugen_characters::MoveMeasurements::lost_moves

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod action;
mod approach_plan;
mod caution;
mod character_brief;
mod character_briefs;
mod commitment;
mod commitments_seen;
mod computer_player;
mod computer_seat;
mod contact;
mod delayed_sights;
mod difficulty;
mod divisor;
mod enemy_identity;
mod enemy_record;
pub mod exchange;
mod execution;
mod expected_moves;
mod experience;
mod fall_costs;
mod fall_recovery;
mod fight_readings;
mod finishing_episodes;
mod habits_of_people;
mod held_changes;
mod held_directions;
mod held_times;
mod landing_rates;
mod life_scale;
mod lost_moves;
mod markers_out;
mod move_entry;
mod move_reading;
#[cfg(test)]
mod move_reading_tests;
mod move_watch;
#[cfg(test)]
mod move_watch_tests;
mod opponent_habits;
mod other_outcomes;
mod outcome_parts;
mod own_attempts;
mod own_events;
#[cfg(test)]
mod own_events_tests;
mod own_ticks;
mod past_situations;
pub mod planner;
#[cfg(test)]
mod planner_tests;
mod player_notes;
mod quotient;
mod recent_starts;
mod rehearsal;
mod seen_window;
mod shares;
mod sight;
mod situation;
mod tactical_context;
#[cfg(test)]
mod test_character;
mod unseen;
mod watched_moves;
mod way_verdicts;
mod weighed_decision;
mod willingness;

pub use action::{Action, FollowUp, FollowUps, Plan, Preparation, MOST_FOLLOW_UPS};
pub use approach_plan::{
    approach_destination, ApproachChange, ApproachPlan, ApproachSight, ApproachStep, ApproachTick, MOST_HELD_TICKS,
    PRESSURE_COUNT, PRESSURE_SPAN_TICKS,
};
pub use caution::{is_idle_option, CautionAllowance, CautionCharge, CAUTION_ALLOWANCE_TICKS, CAUTION_WINDOW_TICKS};
pub use character_brief::{CharacterBrief, JumpBrief, ThreatMove, ThreatMoves, THREAT_MOVES};
pub use character_briefs::{BriefedCatalog, CharacterBriefs};
pub use commitment::{commitment_begun, is_guarding, Commitment, Distribution, CERTAIN};
pub use commitments_seen::{CommitmentsSeen, CommittedMove, Opportunity, Usage, COMMITMENTS_KEPT};
pub use computer_player::{ComputerPlayer, PlayerCounters, Policy, STATE_BUDGET_BYTES};
pub use computer_seat::{enemy_identity, ComputerSeat, ComputerSeats, LentSeats};
pub use contact::{
    ContactCell, ContactGuess, ContactRecord, GivenContact, RetrySpan, TouchedBy, WeighedContact, CALIBRATION_ONE,
    LEAST_CALIBRATION, MOST_CALIBRATION, RETRY_AFTER_TICKS, RETRY_CALIBRATION, START_CALIBRATION,
};
pub use delayed_sights::{
    DelayedBodies, DelayedHazards, DelayedSights, HazardsKept, HeldPlaces, Observation, LATEST_READ, SIGHTS_KEPT,
};
pub use difficulty::{Difficulty, HIGHEST_LEVEL, LOWEST_LEVEL};
pub use divisor::Divisor;
pub use enemy_identity::EnemyIdentity;
pub use enemy_record::EnemyRecord;
pub use execution::{Execution, Progress};
pub use expected_moves::{
    ExpectedInputs, ExpectedMoves, KindStandIns, StandIn, BEYOND_THE_BAR_PARTS, MOVES_A_KIND, POWER_LEVEL,
    PRIOR_COMMITMENTS, WATCHED_PRICED, WHOLE_KIND,
};
pub use experience::{ActionValues, MoveExperience, MoveExperiences};
pub use fall_costs::{FallChoice, FallCosts, FallCostsNote, Ways};
pub use fall_recovery::{FallRecovery, FallStep, Recovered};
pub use fight_readings::{ExplodReadings, PlayerReadings, ProjectileReadings};
pub use finishing_episodes::FinishingEpisode;
pub use habits_of_people::HabitsOfPeople;
pub use held_changes::{HeldChanges, CHANGES_KEPT};
pub use held_directions::{HeldDirections, DIRECTIONS_KEPT};
pub use held_times::{HeldTimes, HitLanded, OwnHit, HELD_STATES_KEPT, STEPS_FOLLOWED};
pub use landing_rates::LandingRates;
pub use life_scale::{thousandths_of, LifeScale};
pub use markers_out::{MarkerOut, MarkersOut, MOST_MARKERS_TOLD, OUT_UNTIL_REMOVED};
pub use move_entry::{EnteredMove, MoveEntry};
pub use move_reading::{MoveReading, ProfileSource, WatchedOf};
pub use move_watch::{BodySighting, FlyingFollowed, MoveWatching, StrikeBy, StrikeNote, StrikesRead, Surroundings};
pub use opponent_habits::OpponentHabits;
pub use other_outcomes::{MarkedMoves, OtherOutcomes, RestedMoves, OUTCOMES_KEPT};
pub use outcome_parts::OutcomeParts;
pub use own_attempts::{AttemptEnd, AttemptOutcome, AttemptedAttack, OwnAttempts, ATTEMPTS_FOLLOWED};
pub use own_events::{OwnEvents, Soonest};
pub use own_ticks::{OwnTick, OwnTicks, OWN_TICKS_KEPT};
pub use past_situations::PastSituations;
pub use player_notes::{DecisionNote, OutcomeNote, PlayerNotes, ReadLate};
pub use recent_starts::{
    AttackStart, Finished, LaidButtons, RecentStarts, RestRule, Rested, RestedNote, MOST_LAID, MOST_READ_AHEAD,
    STARTS_REMEMBERED,
};
pub use rehearsal::{
    changes_the_course, placements_for, put_in_own_state, rehearse_moves, FinisherKind, FinisherRun, HeldRun,
    JumpInRehearsal, PlacedRun, Placement, ProbedVariant, Rehearsal, SeenAt, WindowMeasurement, WindowReport, Witness,
    FOLLOW_TICKS, MODE_PLAYER_TICKS, MOST_FINISHER_TRIALS, MOST_PRESS_TICKS, MOST_STATES_KEPT,
    MOST_WINDOW_PLAYER_TICKS, MOST_WINDOW_TICKS, PRESS_AFTER_TICKS, PROBE_PLAYER_TICKS, REHEARSAL_PLAYER_TICKS,
};
pub use seen_window::{SeenWindow, WINDOW_SEEN_TICKS};
pub use shares::Shares;
pub use sight::{
    Area, BodySight, BodySize, EnemyBody, EnemySight, Freeze, Hazard, HazardIdentity, HazardSource, Motion,
    OpponentSight, OwnAttack, OwnSight, OwnSpeeds, OwnThing, Sight, Spot, ENEMIES_SEEN, HAZARDS_SEEN, MOST_POWER_SEEN,
    MOTION_FRACTION, NO_ACTION_SHOWN, OWN_THINGS_SEEN, WHOLE_LIFE,
};
pub use situation::{SeenAttack, SeenJump, SideLife, Situation, Threat, Watched};
pub use tactical_context::TacticalContext;
pub use watched_moves::{
    Evidence, Met, MoveKey, MoveSource, Reach, ReachSeen, Sighting, Speed, SpeedSeen, WatchedMove, WatchedMoves,
    DAMAGE_AGREES, MOST_VARIANTS, MOVES_WATCHED, REACH_AGREES, SPEED_AGREES, TICKS_AGREE,
};
pub use way_verdicts::{WayVerdicts, MOST_KEPT_CONDITIONS};
pub use weighed_decision::{ReadingAhead, WeighedCandidate, WeighedDecision, MOST_WEIGHED_SHOWN};
pub use willingness::{Willingness, SPELL_TICKS};

/// The version of everything that decides what a computer player does: the levels' numbers,
/// what is known beforehand, how outcomes are weighed and how learning rounds. A fight played
/// back under another version isn't the same fight. 65: jump-ins are reckoned from what their
/// rehearsal measured, what the opponent may have begun unseen since the newest sight is weighed,
/// a take-off's landing is priced and what this opponent does to landings is learned, and a way
/// whose presses leave a marker a resting move reads is refused. 66: a fumbled motion's last
/// frame is taken for what the command file's order makes of it going in by itself, is led in
/// to as such a press is, and holds down all through the motion where it ends holding down, its
/// buttons waiting for the crouch. 67: such a press is left out where the crouch doesn't come in
/// time, and where down held through the motion, the press and letting go would finish the
/// command of a resting move. 68: hands that would hold down through such a motion, where that
/// hold could put the player in an attack that rests, hold nothing and wait through it. 69: that
/// check, and the one of what a slip's buttons make after its press, read the state times the
/// hold and the press reach, not only the first. 70: they judge everything a resting entry asks
/// as the hold can make it from where its player is now, and what can't be told as met. 71:
/// levels 4 and 5 get a motion right 50 and 55 times in a hundred, for slips that cost something.
/// 72: a choice waits for the oldest hit it hasn't answered, not the last; every
/// press asks one verdict of what its way asks of the fight, a press that may fail is checked
/// against what its buttons fall through to, and a deferred press asks again; a finisher is
/// performed in a window it sees; a player resting in a mode its rehearsal saw moves come out of
/// is free to act; and the opponent's move is read by the catalog's length, an air move ends on
/// landing, its own hit and down times count, and the choice for getting up is priced once. 73: an
/// opponent in a state of its own numbered between the common guard states isn't read as guarding.
/// 74: commands are read with one time limit for each attempt, so its own motions are known to wait
/// less long for their button, and inputs over a command's time no longer make its move.
pub const POLICY_VERSION: u32 = 74;
