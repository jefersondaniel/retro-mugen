//! [`Planner`]: weighs what a computer player could do against what its opponent might, and
//! picks.
//!
//! Each candidate, a plain action or one of the character's moves, is worth so much against
//! each [`Commitment`] the opponent may begin: what it is expected to take, what it risks
//! losing, the power it costs, how long it leaves its player open and where it leaves it
//! standing. Those are weighed by how likely each commitment is taken to be where the two
//! players stand. What the opponent was seen doing settles the matter
//! instead when there is something to see: an attack on its way, or an opening.
//!
//! What a candidate comes to against a commitment is worked out from two timelines and the
//! distance wherever both were measured: the candidate's, and each of the moves that tell
//! that kind of the opponent's attacks ([`exchange`](crate::exchange)). The odds set by hand
//! below stand in for what no rehearsal measures: what an opponent that does nothing makes
//! of an attack, how a guard is held, what happens between a body on the ground and one in
//! the air. A cell worked out from a move that wasn't measured is counted
//! ([`Decision::cells`]).
//!
//! A character's modes ([`MoveMode`]) are planned with as they were measured. In one told by
//! its states, the candidates are the moves seen to come out there, got near to by steering
//! where directions move the player; in one told by a variable, every move stays, with what a
//! hit takes scaled as measured. Entering a mode and leaving one are candidates too
//! ([`mode_plans`]).
//!
//! A move that others follow is weighed with what it would be followed by, as a string said
//! beforehand, for the levels that cancel moves ([`strings`]).
//!
//! Nothing here acts. A decision is buttons to try; whether the move comes out is the fight's
//! to say.

#[cfg(test)]
mod air_guard_tests;
mod caution;
#[cfg(test)]
mod caution_tests;
#[cfg(test)]
mod exposure_tests;
#[cfg(test)]
mod fall_through_tests;
#[cfg(test)]
mod far_guard_tests;
mod finishers;
#[cfg(test)]
mod finishers_tests;
mod laid_presses;
#[cfg(test)]
mod laid_presses_tests;
pub(crate) mod landing_exposure;
#[cfg(test)]
mod landing_exposure_tests;
#[cfg(test)]
mod lingering_shot_tests;
pub(crate) mod measured_jump_ins;
#[cfg(test)]
mod measured_jump_ins_tests;
mod mode_plans;
mod plain_ticks;
pub(crate) mod press_markers;
#[cfg(test)]
mod press_markers_tests;
#[cfg(test)]
mod press_order_tests;
mod shot_paths;
#[cfg(test)]
mod shot_paths_tests;
mod slips;
#[cfg(test)]
mod slips_tests;
mod standpoint;
mod strings;
#[cfg(test)]
mod strings_tests;
#[cfg(test)]
mod unmeasured_reach_tests;
#[cfg(test)]
mod unseen_tests;
#[cfg(test)]
mod way_columns_tests;

use mugen_characters::{
    AttackKind, AttackProfile, MoveCatalog, MoveMode, MoveProfile, MoveRole, MoveWay, PressOutcome, PressedFrom,
    RehearsedMove, Stance, StanceAtTheButton, Steering, WayQuestion, COLUMN_RUN, MODE_SCALE_WHOLE, MOST_MODES,
};
use mugen_expressions::StateType;
use mugen_random::Random;

use crate::action::STEER_CLEARANCE;
use crate::caution::is_idle_option;
use crate::character_brief::{from_a_jump, ticks_to_travel, ThreatMove};
use crate::contact::{ContactCell, ContactGuess, ContactRecord, GivenContact, TouchedBy, WeighedContact};
use crate::exchange::{exchange, exchange_leaving_out, Mine, Theirs, NEVER, WINDOW};
use crate::experience::{level_shown, levels_before_first_try};
use crate::landing_rates::{LandingRates, LandingToFollow};
use crate::other_outcomes::RestedMoves;
use crate::quotient::quotient;
use crate::recent_starts::{AttackStart, Rested, RestedNote};
use crate::situation::Threat;
use crate::unseen::{unseen_of, Unseen};
use crate::willingness::Willingness;
use crate::{
    Action, ActionValues, ApproachStep, CharacterBrief, Commitment, Difficulty, ExpectedMoves, LifeScale,
    MoveExperience, MoveExperiences, Plan, Preparation, Shares, Situation, TacticalContext, WayVerdicts,
    WeighedCandidate, MOTION_FRACTION, MOVES_A_KIND, WHOLE_KIND, WHOLE_LIFE,
};
pub use caution::{CautionNote, NothingEngaging, PickedInstead};
use landing_exposure::LandingSpan;
use measured_jump_ins::{Meeting, StandingBody};
use plain_ticks::{PlainTiming, TickCounts};
use shot_paths::PathVerdict;
pub use slips::Slip;
use slips::Weighed;
pub use standpoint::way_standing_free;
use standpoint::{moves_in, power_left, pressed_from, way_from, way_question, LookedFor, Standpoint};

/// What each part of an outcome weighs, in thousandths of a life bar: a thousandth taken from
/// the opponent, a thousandth lost, and a tick left open.
const DEALT_WEIGHT: i32 = 8;
const TAKEN_WEIGHT: i32 = 10;
const OPEN_TICK_WEIGHT: i32 = 2;
/// How much power is worth one point of score.
const POWER_PER_POINT: i32 = 50;
/// What a move costs for what isn't known of it: something, and everything.
const PARTLY_UNKNOWN: i32 = 16;
const WHOLLY_UNKNOWN: i32 = 32;
/// How far where it leaves its player standing can weigh, either way.
const MOST_SPACE_VALUE: i32 = 32;
/// How many game units nearer the range it wants is worth one point.
const SPACE_UNITS_PER_POINT: i32 = 2;
/// What holding still or giving ground costs when nothing calls for it.
const PASSIVE_COST: i32 = 6;
/// What guarding right is worth beyond what it saves: the opening that follows.
const GUARDED_RIGHT: i32 = 12;

/// Chances, in 256ths.
pub(crate) const SURE: i32 = 256;
/// An opponent doing nothing is hit this often by something quick, and by something it has
/// time to see coming. No rehearsal measures what an opponent makes of an attack.
const IDLE_IS_HIT: i32 = 205;
const IDLE_SEES_IT_COMING: i32 = 128;
/// What takes longer than this to land can be seen coming.
const SEEN_COMING_AFTER: i32 = 16;
/// Of those who guard, this many guard standing.
const GUARDS_STANDING: i32 = 102;
/// How often an attack from the air lands on someone who walks or waits under it, on someone
/// who jumps into it, and on someone who meets it with an attack that doesn't reach up. What
/// goes on between a body on the ground and one on a jump's arc isn't in two timelines and a
/// distance along the floor.
const AIR_HITS_WALKING: i32 = 128;
const AIR_HITS_JUMPING: i32 = 77;
const AIR_HITS_ATTACKING: i32 = 154;
/// How often an attack that reaches up stops a jump, and how often one made in the air does.
const ANTI_AIR_LANDS: i32 = 205;
const AIR_TO_AIR_LANDS: i32 = 102;
/// How often an attack on the ground catches someone who is already up, jumping in or out.
const GROUND_CATCHES_JUMP: i32 = 77;
const GROUND_CATCHES_RETREAT: i32 = 38;
/// What its own player fires whose reach nobody measured lands this often beyond where what its
/// character fires was measured to reach: one time in eight, as rarely as a guess should be
/// trusted, and never surely.
const UNMEASURED_REACH_LANDS: i32 = SURE / 8;
/// An attack from the air out of reach of the player reaches anyway this often: a jump is
/// steered.
const REACHES_AFTER_STEP: i32 = 128;
/// Ticks it takes to put in what answers something seen, a guard or a step back: one, the
/// tick its buttons are held on.
const ANSWER_INPUT_TICKS: i32 = 1;
/// How many ticks a guarded attack holds whoever guarded it: the planner's own estimate, one for
/// every attack. What a catalog keeps of each attack's own guard isn't read here.
const GUARD_HOLDS: i32 = 12;

/// Around the edge of a reach, in game units, an attack lands less and less often.
const REACH_MARGIN: i32 = 10;
/// How often an attack finds an opponent that could have walked out of it still there, and how
/// often an opponent seen walking in has walked into an attack by the time it lands.
const STILL_THERE_AFTER_WALK: i32 = 200;
const WALKS_INTO_IT: i32 = 180;
/// How many ticks crouching takes, for a character whose rehearsal didn't measure it.
pub(crate) const CROUCH_TICKS: i32 = 4;
/// A throw's reach when its triggers don't say, beyond the two bodies, in game units.
const THROW_REACH_UNKNOWN: i32 = 10;
/// How many times as fast as walking a dash that wasn't measured is taken to go.
const DASH_TIMES_WALKING: i32 = 2;

/// How many of a character's moves a decision can weigh at most, whatever its level.
const MOST_MOVES_WEIGHED: usize = 32;
const PLAIN_ACTIONS: [Action; 7] = [
    Action::Wait,
    Action::GuardBack,
    Action::GuardLow,
    Action::WalkForward,
    Action::JumpForward,
    Action::JumpBack,
    Action::JumpUp,
];
/// The plain actions as a decision weighed them, in the order of [`PLAIN_ACTIONS`]: each one's
/// candidate, `None` where it can't be done from here. What a motion's slip into one of them
/// comes to is then taken from here rather than weighed again.
type PlainCandidates = [Option<Candidate>; PLAIN_ACTIONS.len()];

/// How many candidates a decision adds at most for its character's modes: entering each, or
/// leaving the one its player is in.
const MOST_MODE_PLANS: usize = MOST_MODES;
/// How many candidates a decision can weigh at most.
pub const MOST_CANDIDATES: usize = MOST_MOVES_WEIGHED + PLAIN_ACTIONS.len() + MOST_MODE_PLANS;

/// Second to fifth best are picked, when the best isn't, in these proportions.
const RUNNER_UP_WEIGHTS: [i32; 4] = [8, 4, 2, 1];
/// When the best isn't picked, one time in this many goes to a move that was never tried.
const UNTRIED_ONE_IN: i32 = 4;

/// The commitments that hit: those a move of the opponent's answers for.
const HITTING: [Commitment; 5] = [
    Commitment::Strike,
    Commitment::Low,
    Commitment::Jump,
    Commitment::Ranged,
    Commitment::Throw,
];

/// What one candidate is expected to come to against one commitment.
#[derive(Clone, Copy, Default)]
struct Outcome {
    /// In thousandths of the opponent's life, and of the player's.
    dealt: i32,
    taken: i32,
    /// Ticks left open.
    open: i32,
    extra: i32,
    /// How often, in 256ths, a move of the player's that is the candidate hits, and how
    /// often it is guarded: what a move that follows it by plan comes out after, and into.
    /// The rest of the time it touches nothing.
    hit: i32,
    guarded: i32,
}

impl Outcome {
    fn worth(&self) -> i32 {
        DEALT_WEIGHT * self.dealt - TAKEN_WEIGHT * self.taken - OPEN_TICK_WEIGHT * self.open + self.extra
    }

    /// This outcome `weight` times in 256, and `other` the rest of the time.
    fn blended_with(&self, other: &Outcome, weight: i32) -> Outcome {
        let blend = |one: i32, two: i32| (one * weight + two * (SURE - weight)) / SURE;
        Outcome {
            dealt: blend(self.dealt, other.dealt),
            taken: blend(self.taken, other.taken),
            open: blend(self.open, other.open),
            extra: blend(self.extra, other.extra),
            hit: blend(self.hit, other.hit),
            guarded: blend(self.guarded, other.guarded),
        }
    }
}

/// A move the opponent may begin, as it stands toward the player at this decision: its
/// timeline, and what it takes.
#[derive(Clone, Copy, Default)]
struct Against {
    theirs: Theirs,
    /// Ticks from beginning it until it can first hit, without what an opponent that can do
    /// nothing yet waits first.
    startup: i32,
    /// What it takes off the player when it hits and when it is guarded, in thousandths of
    /// the player's life.
    damage: i32,
    chip: i32,
    stopped_standing: bool,
    stopped_crouching: bool,
    stopped_in_the_air: bool,
    /// What it sends stays where it was put for its active ticks, rather than flying on: a
    /// jump that comes down within it lands in it.
    stays_put: bool,
    /// How far toward the opponent the player has to get to be past the near side of what
    /// stays put, in game units.
    past_it_after: i32,
}

/// The moves that stand for one kind of the opponent's attacks, at this decision, each with
/// how much of the kind it stands for.
#[derive(Clone, Copy, Default)]
struct AgainstKind {
    moves: [Against; MOVES_A_KIND],
    /// Of [`WHOLE_KIND`], together.
    weights: [i32; MOVES_A_KIND],
    count: usize,
}

impl AgainstKind {
    fn known(&self) -> &[Against] {
        &self.moves[..self.count]
    }

    /// Each move, with how much of the kind it stands for.
    fn weighed(&self) -> impl Iterator<Item = (&Against, i32)> {
        self.known().iter().zip(self.weights)
    }

    fn push(&mut self, against: Against, weight: i32) {
        self.moves[self.count] = against;
        self.weights[self.count] = weight;
        self.count += 1;
    }
}

/// Everything of the opponent a decision weighs its candidates against, worked out once.
struct Opposition {
    kinds: [AgainstKind; Commitment::COUNT],
    /// How much of what is expected is what an opponent on the ground hits back with, in
    /// 256ths.
    hits_back: i32,
    /// The quickest of what it hits back with, in ticks.
    quickest_startup: i32,
    /// How many of the commitments it can begin are told by moves that weren't measured.
    unmeasured_kinds: u16,
    /// What is seen coming, when something is: what it takes, how it is guarded, and whether
    /// its numbers were measured.
    seen: Against,
    seen_measured: bool,
    /// What this decision makes of the ticks since the newest sight of him: on how many of
    /// them his one start may already lie ([`crate::unseen`]).
    unseen: Unseen,
}

/// Where a press's buttons go in from, and the stance its player is in as the last of them do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PressedAt {
    pub from: PressedFrom,
    pub stance: StanceAtTheButton,
}

/// A move as a candidate: how it would be set about from here, and what it would do.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Prospect {
    index: u16,
    preparation: Preparation,
    /// Its timeline from now: `mine.lands_in` is the ticks until it lands.
    mine: Mine,
    /// How likely the opponent is within its reach then, in 256ths: what its reach promises
    /// as this fight bore it out, and as often as its buttons lead to it.
    reaches: i32,
    /// What its reach promised before that, and where: what the decision guesses of it.
    guess: ContactGuess,
    /// In thousandths of the opponent's life.
    damage: i32,
    guard_damage: i32,
    /// Ticks from entering its state until it can hit, and from then until its player is
    /// free.
    startup: i32,
    after_startup: i32,
    /// Ticks it leaves its player open after its last active tick.
    recovery: i32,
    low: bool,
    from_the_air: bool,
    throw: bool,
    fired: bool,
    reaches_up: bool,
    power_cost: i32,
    uncertainty: i32,
    /// Its buttons are a motion, which hands can get wrong.
    complex: bool,
    untried: bool,
    /// Its timing and reach were measured or read.
    measured: bool,
    /// How far forward it carries its player, for a move that only moves. Back is negative.
    travel: i32,
    /// For a move that only moves: how fast it takes its player toward the opponent while
    /// it lasts, in sixteenths of a game unit a tick, and whether it leaves the ground.
    moving: Option<Moving>,
    /// What starting it counts as, for an attack: with the attack it makes in the mode its
    /// player is in.
    start: Option<AttackStart>,
    /// While it is weighed as a take-off whose landing is priced on its own
    /// ([`landing_exposure`]): that landing, whose starts of lows and throws the valuation leaves
    /// out, so that one event is charged once.
    landing_priced_apart: Option<LandingSpan>,
    /// While what it would come to had its move been sure to touch, or sure to miss, is worked
    /// out: that chance of touching, in 256ths, which its landing is priced by too.
    touch_given: Option<i32>,
    /// It is priced as a finisher of the window seen ([`finishers`]).
    finishing: bool,
}

/// The moves a decision weighs in full.
struct Shortlist {
    /// The prospects, in the order they were taken in: the first `count` places hold one.
    prospects: [Option<Prospect>; MOST_MOVES_WEIGHED],
    /// Their places in `prospects`, the most promising first.
    order: [u8; MOST_MOVES_WEIGHED],
    count: usize,
}

impl Shortlist {
    fn empty() -> Self {
        Self {
            prospects: [None; MOST_MOVES_WEIGHED],
            order: [0; MOST_MOVES_WEIGHED],
            count: 0,
        }
    }

    fn most_promising_first(&self) -> impl Iterator<Item = &Prospect> {
        let places = self.order[..self.count].iter();
        places.filter_map(|place| self.prospects[*place as usize].as_ref())
    }
}

/// How a move that only moves carries its player.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Moving {
    /// How far forward, in game units, and in how many ticks. Back is less than 0.
    travel: i32,
    ticks: i32,
    /// The same as a speed, in sixteenths of a game unit a tick.
    pace: i32,
    leaves_the_ground: bool,
}

/// Where a move reaches from, and how surely.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Reach {
    /// How likely the opponent is within it when it lands, in 256ths.
    chance: i32,
    /// Ticks getting there takes, and how much nearer the opponent that brings its player.
    prepare_ticks: i32,
    advance: i32,
    /// Ticks after its startup it lands, for one that only reaches later in its sweep, or
    /// has to fly there.
    late_by: i32,
}

/// A candidate with its score.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Candidate {
    plan: Plan,
    kind: u8,
    /// With what was learned.
    score: i32,
    /// With what was known beforehand only, as a player that doesn't learn scores it.
    known_score: i32,
    complex: bool,
    untried: bool,
    /// What starting it counts as, when it is an attack.
    start: Option<AttackStart>,
    /// For a candidate whose buttons are a motion, what its slip scores, with what was learned
    /// and as a player that doesn't learn scores it: already counted in its scores.
    slip_score: i32,
    slip_known_score: i32,
    /// For a change of mode, what follows it from where it leaves its player includes an
    /// attack that player can make and afford: entering it leads to an attack.
    leads_to_an_attack: bool,
    /// For a take-off whose landing is priced: what can meet that landing, and what it was
    /// priced at.
    exposure: Option<landing_exposure::Exposure>,
}

/// How many cells a decision worked out, a candidate against something the opponent may do,
/// and how many of them from a move, of either side, that wasn't measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CellCount {
    pub weighed: u16,
    pub unmeasured: u16,
}

/// What a decision came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Decision {
    pub plan: Plan,
    /// The kind of action chosen, and what it was expected to be worth before any correction
    /// learned for it: what its outcome is later held against.
    pub kind: u8,
    /// Its buttons are a motion.
    pub complex: bool,
    /// What the motion comes to when hands slip on it. Nothing, for a plan that is no motion.
    pub slip: Slip,
    /// A player that doesn't learn would have ranked another candidate first.
    pub differs_from_unlearned: bool,
    /// The best wasn't picked: the level's choice of a runner-up.
    pub runner_up: bool,
    pub candidates_weighed: u8,
    /// The cells it worked out, and those that stood on stand-ins for what wasn't measured.
    pub cells: CellCount,
    /// What starting the plan counts as when it is an attack: what is counted once its state
    /// is entered.
    pub start: Option<AttackStart>,
    /// The attacks that were no candidates for having been started too often lately.
    pub rested: RestedNote,
    /// What the plan would have been expected to come to had its move been sure to touch,
    /// and sure to miss.
    pub given_contact: GivenContact,
    /// What the allowance for caution did.
    pub caution: CautionNote,
    /// A take-off picked whose landing some start of the opponent's meets: once set about, how
    /// that landing goes is followed and counted against the enemy it was chosen against
    /// ([`crate::landing_rates`]). `None` for anything else, and at a level that doesn't weigh
    /// landings.
    pub landing: Option<LandingToFollow>,
}

/// Everything a decision is made from.
#[derive(Clone, Copy)]
pub struct Planner<'a> {
    pub situation: &'a Situation,
    pub context: TacticalContext,
    pub mine: &'a MoveCatalog,
    pub my_brief: &'a CharacterBrief,
    pub their_brief: &'a CharacterBrief,
    /// Which moves the opponent is expected to begin each kind with, and how likely each.
    /// `None` where they weren't worked out for it: each kind is then told by its catalog's
    /// quickest, longest and heaviest, each as likely as another.
    pub their_moves: Option<&'a ExpectedMoves>,
    pub difficulty: &'a Difficulty,
    pub experiences: &'a MoveExperiences,
    /// How often its moves touched the opponent weighed against, as against what their reach
    /// promised.
    pub contact: &'a ContactRecord,
    /// This decision weighs each move found to touch least at a higher chance
    /// ([`ContactRecord::weighed`]): none so weighed was set about in the last
    /// [`RETRY_AFTER_TICKS`].
    ///
    /// [`RETRY_AFTER_TICKS`]: crate::RETRY_AFTER_TICKS
    pub retrying: bool,
    /// What was learned of how actions fare against this opponent. `None` for a player that
    /// doesn't learn.
    pub values: Option<&'a ActionValues>,
    /// How likely each commitment is taken to be in this situation, of this opponent.
    pub their_shares: Shares,
    /// What turns points of the player's life bar, and of the opponent's, into thousandths.
    pub my_life: LifeScale,
    pub their_life: LifeScale,
    /// How many moves were pressed as cancels since the last one made from standing free.
    pub cancels_made: u8,
    /// Which move the next decision weighs whatever its rank, so that none is never looked at.
    pub rotation: u16,
    /// Whether it plans with its character's modes. A player that doesn't is for whoever
    /// measures what they are worth.
    pub uses_modes: bool,
    /// The attacks its player started too often lately to start again: none of them is a
    /// candidate, by itself, as a cancel or as what follows a change of mode.
    pub rested: &'a Rested,
    /// The moves that rest with them for what their buttons were seen to come out as.
    pub rested_moves: &'a RestedMoves,
    /// Whether it thinks of attacking and of defending just now.
    pub willing: Willingness,
    /// Its player's allowance for caution chosen with nothing needed now is spent
    /// ([`CautionAllowance`](crate::CautionAllowance)): idle options aren't weighed while it
    /// thinks of attacking, unless a response is needed now or nothing else engages.
    pub caution_spent: bool,
    /// The tick of the decision, as its player counts them: what a move came to is counted
    /// less the longer ago it was.
    pub tick: u32,
    /// How often the enemy weighed against met this player's landings, by kind of take-off,
    /// while [`decide`](Self::decide) weighs: what a landing is priced by once seen. `None` at
    /// a level that doesn't learn landings, and outside that weighing.
    pub landing_rates: Option<LandingRates>,
    /// The body the enemy weighed against stands ready in, as its own rehearsal kept it: what a
    /// jump-in is reckoned against once someone lying down is up ([`measured_jump_ins`]).
    /// `None` where its rehearsal kept none.
    pub(crate) their_stand: Option<StandingBody>,
    /// What each of its character's ways comes to in this fight now: the one verdict every
    /// route to a press asks, the candidates of each decision, its strings, cancels and modes
    /// among them ([`WayVerdicts`]).
    pub verdicts: &'a WayVerdicts,
}

impl Planner<'_> {
    /// Weighs the candidates and picks one. It draws from `random` once, and once more when
    /// the first draw says the best isn't picked and there is a runner-up to pick.
    pub fn decide(&self, random: &mut Random) -> Decision {
        // What the opponent may do is the same for everything the decision weighs.
        let opposition = self.opposition();
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let mut plain = [None; PLAIN_ACTIONS.len()];
        let (count, cells) = self.weigh_all_against(&opposition, &mut plain, &mut candidates);
        let count = self.keep_what_is_thought_of(&mut candidates, count);
        // What would have been picked with every idle option in, for whoever counts: drawn
        // from a copy, so the draws of the decision are its own.
        let would_have = self
            .caution_is_spent()
            .then(|| candidates[self.pick(&candidates[..count], &mut random.clone())]);
        let (count, mut caution) = self.keep_from_idling(&mut candidates, count);
        let candidates = &candidates[..count];
        let unlearned_best = candidates
            .iter()
            .min_by_key(|candidate| (-candidate.known_score, candidate.plan.action.order()))
            .map(|candidate| candidate.plan.action);
        let picked = self.pick(candidates, random);
        let chosen = candidates[picked];
        // A take-off picked whose landing some start meets is followed once set about.
        let landing = if self.difficulty.weighs_landings {
            chosen
                .exposure
                .filter(|exposure| exposure.eligible)
                .map(|exposure| LandingToFollow {
                    cell: exposure.cell,
                    open_for: exposure.open_for,
                })
        } else {
            None
        };
        let idle_would_have = would_have.is_some_and(|would_have| is_idle_option(would_have.plan.action, self.mine));
        if caution.left_out && idle_would_have {
            caution.picked_instead = Some(PickedInstead::of(&chosen));
        }
        let slip = if chosen.complex {
            let weighed = Weighed {
                plain: Some(&plain),
                moves: None,
            };
            self.slip_decided_against(&opposition, &chosen.plan, &weighed)
        } else {
            Slip::default()
        };
        Decision {
            plan: chosen.plan,
            kind: chosen.kind,
            complex: chosen.complex,
            slip,
            differs_from_unlearned: unlearned_best != Some(candidates[0].plan.action),
            runner_up: picked != 0,
            candidates_weighed: count as u8,
            cells,
            start: chosen.start,
            rested: self.rested.note(),
            given_contact: self.given_contact_against(&opposition, &chosen.plan),
            caution,
            landing,
        }
    }

    /// What a decision comes to while its player holds to coming in ([`ApproachPlan`]): a walk
    /// in, or, against what is seen coming, the guard it needs, standing or crouching, as
    /// each is weighed against it. Nothing else is weighed, and nothing is drawn. `None`
    /// when what the step asks for can't be done from here.
    ///
    /// [`ApproachPlan`]: crate::ApproachPlan
    pub fn approach(&self, step: ApproachStep) -> Option<Decision> {
        if step == ApproachStep::Free {
            return None;
        }
        let opposition = self.opposition();
        let candidate = match step {
            ApproachStep::Free => return None,
            ApproachStep::Walk => self.plain_candidate(&opposition, Action::WalkForward)?,
            ApproachStep::Guard => [Action::GuardBack, Action::GuardLow]
                .into_iter()
                .filter_map(|guard| self.plain_candidate(&opposition, guard))
                .min_by_key(|candidate| (-candidate.score, candidate.plan.action.order()))?,
        };
        Some(Decision {
            plan: candidate.plan,
            kind: candidate.kind,
            complex: false,
            slip: Slip::default(),
            differs_from_unlearned: false,
            runner_up: false,
            candidates_weighed: 1,
            cells: CellCount::default(),
            start: None,
            rested: self.rested.note(),
            given_contact: GivenContact::default(),
            // Guarding what is seen coming on the way in is defence needed now.
            caution: CautionNote {
                needed_now: step == ApproachStep::Guard,
                ..CautionNote::default()
            },
            landing: None,
        })
    }

    /// Leaves in `candidates`, in their order, those its player thinks of just now, and says
    /// how many ([`Willingness`]): without the attacks and the jump at its opponent while it
    /// doesn't set about an attack, and without guarding and the jumps that get it out of the
    /// way while defending doesn't occur to it. What cancels into a move that touched is under way
    /// already, and stays. Waiting always does.
    fn keep_what_is_thought_of(&self, candidates: &mut [Candidate; MOST_CANDIDATES], count: usize) -> usize {
        let Willingness { attacks, defends, .. } = self.willing;
        if attacks && defends {
            return count;
        }
        let mut kept = 0;
        for place in 0..count {
            let candidate = candidates[place];
            let action = candidate.plan.action;
            let defence = matches!(
                action,
                Action::GuardBack | Action::GuardLow | Action::JumpBack | Action::JumpUp
            );
            let attack = candidate.start.is_some() && candidate.plan.preparation != Preparation::Cancel;
            let attack = attack || action == Action::JumpForward;
            if defence && !defends || attack && !attacks {
                continue;
            }
            candidates[kept] = candidate;
            kept += 1;
        }
        kept
    }

    /// Fills `candidates` with everything this decision weighs, best first, and says how many,
    /// and how many cells that took.
    fn weigh_all(&self, candidates: &mut [Candidate; MOST_CANDIDATES]) -> (usize, CellCount) {
        let mut plain = [None; PLAIN_ACTIONS.len()];
        self.weigh_all_against(&self.opposition(), &mut plain, candidates)
    }

    /// The same, against `opposition`, this decision's, keeping in `plain` the plain actions as
    /// they were weighed.
    fn weigh_all_against(
        &self,
        opposition: &Opposition,
        plain: &mut PlainCandidates,
        candidates: &mut [Candidate; MOST_CANDIDATES],
    ) -> (usize, CellCount) {
        let seen = matches!(self.situation.threat, Threat::Incoming { .. } | Threat::UnderWay { .. })
            && self.situation.threat_weight >= SURE;
        // Against what is seen coming there is one cell a candidate; else one a commitment.
        let (cells_each, their_unmeasured) = if seen {
            (1, !opposition.seen_measured as u16)
        } else {
            (Commitment::COUNT as u16, opposition.unmeasured_kinds)
        };
        let mut cells = CellCount::default();
        let mut count = 0;
        for (weighed, action) in plain.iter_mut().zip(PLAIN_ACTIONS) {
            *weighed = self.plain_candidate(opposition, action);
            if let Some(candidate) = *weighed {
                candidates[count] = candidate;
                count += 1;
                let jumps = matches!(action, Action::JumpForward | Action::JumpBack | Action::JumpUp);
                let unmeasured = jumps && !self.my_brief.jump.measured;
                cells.weighed += cells_each;
                cells.unmeasured += if unmeasured { cells_each } else { their_unmeasured };
            }
        }
        let mut shortlist = Shortlist::empty();
        self.shortlist(&mut shortlist);
        let first_move = count;
        for prospect in shortlist.most_promising_first() {
            candidates[count] = self.move_candidate(opposition, prospect);
            count += 1;
            cells.weighed += cells_each;
            cells.unmeasured += if prospect.measured {
                their_unmeasured
            } else {
                cells_each
            };
        }
        let moves = first_move..count;
        let with_modes = self.add_mode_plans(opposition, candidates, count);
        cells.weighed += (with_modes - count) as u16 * cells_each;
        cells.unmeasured += (with_modes - count) as u16 * their_unmeasured;
        let count = with_modes;
        // A motion is worth what it comes to as often as the level's hands get it right, and
        // what its slip comes to otherwise.
        // What the slips make that was weighed already is taken as it was weighed.
        for place in 0..count {
            let candidate = candidates[place];
            if !candidate.complex {
                continue;
            }
            let weighed = Weighed {
                plain: Some(plain),
                moves: Some((&shortlist, &candidates[moves.clone()])),
            };
            if let Some(slip) = self.slip_among(opposition, &candidate.plan, &weighed) {
                candidates[place] = self.counting_slips(candidate, &slip);
            }
        }
        // Best first; equal scores in the order actions always have.
        let best_first = |candidate: &Candidate| (-candidate.score, candidate.plan.action.order());
        candidates[..count].sort_unstable_by_key(best_first);
        // The best of its attacks are weighed again with what would follow each by plan,
        // and stand as strings where that is worth more.
        let strings = self.add_strings(opposition, &shortlist, &mut candidates[..count]);
        if strings > 0 {
            cells.weighed += strings as u16 * cells_each;
            cells.unmeasured += strings as u16 * their_unmeasured;
            candidates[..count].sort_unstable_by_key(best_first);
        }
        (count, cells)
    }

    /// For whoever measures the planner, which no game does: everything this decision weighs
    /// into `weighed`, best first, as [`decide`](Self::decide) ranks it. Says how many.
    pub fn weigh_into(&self, weighed: &mut [WeighedCandidate; MOST_CANDIDATES]) -> usize {
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let (count, _) = self.weigh_all(&mut candidates);
        for (shown, candidate) in weighed.iter_mut().zip(&candidates[..count]) {
            *shown = WeighedCandidate {
                plan: candidate.plan,
                kind: candidate.kind,
                score: candidate.score,
            };
        }
        count
    }

    /// Which of `candidates`, sorted best first, is done: the best as often as the level says,
    /// else one of the next four that isn't too much worse.
    fn pick(&self, candidates: &[Candidate], random: &mut Random) -> usize {
        if random.new_int(1, 100) <= self.difficulty.best_choice_percent as i32 {
            return 0;
        }
        let least = candidates[0].score - self.difficulty.most_score_loss as i32;
        let runners_up = candidates.iter().skip(1).take(RUNNER_UP_WEIGHTS.len());
        let allowed = runners_up.take_while(|candidate| candidate.score >= least).count();
        let nothing_coming = !matches!(self.situation.threat, Threat::Incoming { .. } | Threat::UnderWay { .. });
        let untried = candidates.iter().position(|candidate| candidate.untried);
        if allowed == 0 && untried.is_none() {
            return 0;
        }
        let total: i32 = RUNNER_UP_WEIGHTS[..allowed].iter().sum();
        let drawn = random.new_int(1, total.max(1) * UNTRIED_ONE_IN);
        if let (Some(untried), true) = (untried, nothing_coming && drawn % UNTRIED_ONE_IN == 0) {
            // Trying what isn't known is how it comes to be known.
            return untried;
        }
        let mut drawn = (drawn - 1) / UNTRIED_ONE_IN;
        for (place, weight) in RUNNER_UP_WEIGHTS[..allowed].iter().enumerate() {
            if drawn < *weight {
                return place + 1;
            }
            drawn -= weight;
        }
        0
    }

    /// Everything of the opponent this decision weighs against: each kind of its attacks as
    /// the moves that tell it, placed toward the player as the two stand now.
    fn opposition(&self) -> Opposition {
        let situation = self.situation;
        let brief = self.their_brief;
        // An opponent that can do nothing yet begins what it begins that much later.
        let held_for = self.held_for();
        let mut opposition = Opposition {
            kinds: [AgainstKind::default(); Commitment::COUNT],
            hits_back: 0,
            quickest_startup: NEVER,
            unmeasured_kinds: 0,
            seen: Against::default(),
            seen_measured: false,
            unseen: unseen_of(situation),
        };
        let unseen = opposition.unseen.ticks;
        for commitment in HITTING {
            // What stays in the air attacks from where it is, with what it has up there:
            // nothing it does on the ground begins.
            let aloft = situation.they_are_aloft;
            if aloft && matches!(commitment, Commitment::Strike | Commitment::Low | Commitment::Throw) {
                continue;
            }
            let mut kind = AgainstKind::default();
            let mut measured = true;
            match self.their_moves {
                Some(expected) => {
                    // A jump's attacks are kept as made up there: from the ground, they come
                    // down from a jump.
                    let jumps_in = commitment == Commitment::Jump && !aloft;
                    for stand_in in expected.of_kind(commitment) {
                        let threat = match jumps_in {
                            true => from_a_jump(stand_in.threat(), &brief.jump),
                            false => stand_in.threat(),
                        };
                        measured &= threat.measured;
                        kind.push(self.against(&threat, commitment, held_for), stand_in.weight as i32);
                    }
                }
                None => {
                    let threats = match commitment {
                        Commitment::Jump if aloft => &brief.aloft,
                        _ => brief.threats_of(commitment),
                    };
                    let count = threats.count.max(1) as i32;
                    for (place, threat) in threats.known().iter().enumerate() {
                        // Each as likely as another, what dividing leaves over to the first.
                        let left_over = if place == 0 { WHOLE_KIND % count } else { 0 };
                        measured &= threat.measured;
                        kind.push(
                            self.against(threat, commitment, held_for),
                            WHOLE_KIND / count + left_over,
                        );
                    }
                }
            }
            // Its one start may lie in the ticks since the newest sight too.
            for place in 0..kind.count {
                kind.moves[place].theirs.unseen = unseen;
            }
            opposition.kinds[commitment.index()] = kind;
            let can = brief.can[commitment.index()] || commitment == Commitment::Jump;
            opposition.unmeasured_kinds += (can && !(kind.count > 0 && measured)) as u16;
        }
        for commitment in Commitment::PUNISHING {
            let kind = &opposition.kinds[commitment.index()];
            let quickest = kind.known().iter().map(|against| against.startup).min();
            opposition.quickest_startup = opposition.quickest_startup.min(quickest.unwrap_or(NEVER));
        }
        opposition.hits_back = self.their_shares.hits_back();
        let seen_threat = match situation.threat {
            Threat::Incoming { commitment, .. } => Some((commitment, None)),
            Threat::UnderWay { commitment, ticks } => Some((commitment, Some(ticks))),
            _ => None,
        };
        if let Some((commitment, under_way)) = seen_threat {
            let (threat, measured) = match (situation.seen_attack, commitment) {
                // A move under way is itself, as it was read.
                (Some(seen), _) => (seen.threat, seen.threat.measured),
                // What flies is what it was watched to do, and what its maker's catalog fires
                // where nothing was.
                (None, Commitment::Ranged) => situation
                    .seen_flying
                    .map_or((brief.seen_flying(), false), |flying| (flying, flying.measured)),
                // Which attack a jump comes down with nobody is told: it hasn't begun. It is
                // the likeliest of those it is expected to come down with.
                (None, _) => match self.their_moves {
                    Some(expected) => {
                        let likeliest = expected
                            .of_kind(commitment)
                            .iter()
                            .max_by_key(|stand_in| stand_in.weight);
                        let threat = likeliest.map(|stand_in| stand_in.threat()).unwrap_or_default();
                        let jumps_in = commitment == Commitment::Jump && !situation.they_are_aloft;
                        (
                            if jumps_in {
                                from_a_jump(threat, &brief.jump)
                            } else {
                                threat
                            },
                            false,
                        )
                    }
                    None => {
                        let threats = brief.threats_of(commitment).known();
                        let heaviest = threats.iter().max_by_key(|threat| threat.damage);
                        (heaviest.copied().unwrap_or_default(), false)
                    }
                },
            };
            opposition.seen = self.against(&threat, commitment, 0);
            match under_way {
                // It has begun: it can first hit when the situation said, and its player is
                // held until it is free.
                Some(ticks) => {
                    let theirs = &mut opposition.seen.theirs;
                    theirs.lands_after = ticks;
                    theirs.free_after = situation.their_free_in.max(ticks);
                }
                // What is seen coming reaches: the situation said so.
                None => opposition.seen.theirs.short_by = opposition.seen.theirs.short_by.min(0),
            }
            opposition.seen_measured = measured;
        }
        opposition
    }

    /// For how many ticks from now the opponent can begin nothing: while it is open or down.
    /// One whose attack has landed or missed is taken to be able to: what it hits with may
    /// still be out, and what it does next isn't waited for. So is one whose opening isn't
    /// sure: it may be free already.
    fn held_for(&self) -> i32 {
        let sure = self.situation.threat_weight >= SURE;
        match self.situation.threat {
            Threat::Open { .. } | Threat::Down { .. } if sure => self.situation.their_free_in.max(0),
            _ => 0,
        }
    }

    /// `threat`, a move that tells `commitment`, as it stands toward the player now, begun
    /// no sooner than `held_for` ticks from now.
    fn against(&self, threat: &ThreatMove, commitment: Commitment, held_for: i32) -> Against {
        let situation = self.situation;
        let gap = situation.my_body_gap();
        // What flies gets there in the end, later by its flight; what stays where it starts
        // reaches as far as it was seen to, and no nearer.
        let (short_by, flight) = match ticks_to_travel(gap - threat.nearest, threat.speed as i32) {
            Some(ticks) => (0, ticks),
            None => ((gap - threat.reach).max(threat.nearest - gap), 0),
        };
        let reaches_from = if short_by <= 0 {
            0
        } else if situation.closing > 0 && gap > threat.reach {
            short_by * MOTION_FRACTION / situation.closing
        } else {
            NEVER
        };
        // What reaches the player only later in its sweep, out of reach of where it hits
        // first, lands that much later, as a move of the player's own does: on the last of
        // its active ticks.
        let sweep = threat.sweep as i32;
        let short_at_first = short_by + sweep;
        let late = if flight == 0 && sweep > 0 && short_at_first > REACH_MARGIN / 2 {
            (threat.active - 1).max(0)
        } else {
            0
        };
        let life = self.my_life;
        let lasts = threat.duration.max(threat.startup + threat.active);
        Against {
            theirs: Theirs {
                lands_after: held_for + threat.startup + flight + late,
                active: threat.active,
                free_after: held_for + lasts,
                short_by,
                reaches_from,
                needs_ground: matches!(commitment, Commitment::Low | Commitment::Throw),
                unseen: 0,
            },
            startup: threat.startup,
            // No hit takes more than there is, whatever a state came to write.
            damage: life.thousandths(threat.damage).min(WHOLE_LIFE),
            chip: life.thousandths(threat.guard_damage),
            stopped_standing: threat.stopped_standing,
            stopped_crouching: threat.stopped_crouching,
            stopped_in_the_air: threat.stopped_in_the_air,
            stays_put: commitment == Commitment::Ranged && threat.speed <= 0,
            past_it_after: gap - threat.nearest,
        }
    }

    /// Fills `kept` with the moves this decision weighs: as many as the level allows, those
    /// that promise most from here first, and always the one the rotation points at.
    fn shortlist(&self, kept: &mut Shortlist) {
        self.shortlist_asking(kept, self.way_question_here());
    }

    /// [`shortlist`](Self::shortlist), passing over at once the moves the columns of the
    /// catalog's ways say have none `question` asks for, as none of them can be made from
    /// here; with no question, every move is weighed as a prospect.
    fn shortlist_asking(&self, kept: &mut Shortlist, question: Option<WayQuestion>) {
        let room = (self.difficulty.shortlist as usize).min(MOST_MOVES_WEIGHED);
        let mut promises = [i32::MIN; MOST_MOVES_WEIGHED];
        let mut count = 0;
        let mut rotated: Option<Prospect> = None;
        let moves = self.mine.moves();
        let columns = self.mine.way_columns();
        for first in (0..moves.len()).step_by(COLUMN_RUN) {
            let may_have = question.map_or(u16::MAX, |question| columns.may_have(&question, first));
            for (index, profile) in moves.iter().enumerate().skip(first).take(COLUMN_RUN) {
                if may_have >> (index - first) & 1 == 0 {
                    continue;
                }
                let Some(prospect) = self.prospect(index as u16, profile) else {
                    continue;
                };
                // A cancel weighed now whose last press would go in after the move it follows is
                // over makes what that press makes alone; while that rests, it isn't set about.
                // Asked here, of this tick's decision, and not of every prospect: a string weighs
                // its follow-ups as of the tick their last button goes in.
                let as_a_cancel = prospect.preparation == Preparation::Cancel;
                if as_a_cancel && self.outlasting_cancel_rests(index as u16, profile) {
                    continue;
                }
                // Nor is one whose buttons, laid from this tick on after what its hands held
                // lately, would make the commands of a move whose attack rests true, or may; nor
                // one whose press leaves a marker of its own that a resting move's entry reads at a
                // tick that entry can pass.
                if self.rest_refuses(index as u16, profile, prospect.preparation) {
                    continue;
                }
                let after_rotation = index as u16 >= self.rotation;
                let before_rotation = rotated.is_none_or(|rotated| rotated.index < self.rotation);
                if rotated.is_none() || (after_rotation && before_rotation) {
                    rotated = Some(prospect);
                }
                let promise = self.promise(&prospect);
                // The order is kept sorted, most promising first: a place in it is found, and
                // the rest of it moves down. The prospect itself goes where there is room, or,
                // with the list full, where the least promising was, and stays there: a
                // prospect is a hundred bytes, and a place in the order one.
                let place = promises[..count]
                    .iter()
                    .position(|kept| promise > *kept)
                    .unwrap_or(count);
                if place >= room {
                    continue;
                }
                let slot = if count < room {
                    count as u8
                } else {
                    kept.order[count - 1]
                };
                count = (count + 1).min(room);
                for moved in (place + 1..count).rev() {
                    promises[moved] = promises[moved - 1];
                    kept.order[moved] = kept.order[moved - 1];
                }
                promises[place] = promise;
                kept.order[place] = slot;
                kept.prospects[slot as usize] = Some(prospect);
            }
        }
        if let Some(rotated) = rotated {
            let already = kept.prospects[..count]
                .iter()
                .flatten()
                .any(|kept| kept.index == rotated.index);
            if !already && count > 0 {
                // In the place of the least promising.
                kept.prospects[kept.order[count - 1] as usize] = Some(rotated);
            } else if !already {
                kept.prospects[0] = Some(rotated);
                kept.order[0] = 0;
                count = 1;
            }
        }
        kept.count = count;
    }

    /// Whether this fight has seen the move at `index` come out, of which `experience` is
    /// what is known, as far as anything says with the conditions it has now. What its power
    /// need asks, where that couldn't be read, is the one condition left to tell: it came out
    /// with no more of the bar shown than now. Where no level was told, it can't be told, and
    /// it wasn't seen. Its stance, mode and nearness, and a power need read, are what the way
    /// it is weighed by checks already.
    fn came_out_as_things_are(&self, index: u16, profile: &MoveProfile, experience: &MoveExperience) -> bool {
        if experience.accepted == 0 {
            return false;
        }
        if !self.mine.power_need_is_unread(profile) {
            return true;
        }
        let shown = level_shown(self.situation.me.power);
        self.experiences.came_out_at(index).is_some_and(|least| shown >= least)
    }

    /// A quick guess at what `prospect` is worth, to choose which moves are weighed in full.
    fn promise(&self, prospect: &Prospect) -> i32 {
        let against_jump = matches!(
            self.situation.threat,
            Threat::Incoming {
                commitment: Commitment::Jump,
                ..
            }
        );
        let mut promise = prospect.damage.max(1) * prospect.reaches / SURE;
        promise += (prospect.reaches_up && against_jump) as i32 * WHOLE_LIFE;
        promise += (prospect.preparation == Preparation::Cancel) as i32 * WHOLE_LIFE / 2;
        promise += (prospect.throw && self.situation.they_are_guarding) as i32 * WHOLE_LIFE / 4;
        promise - prospect.mine.lands_in
    }

    /// The move at `index` as a candidate. `None` when it can't be made from here, when it has
    /// no use, or when it lands later than this level looks ahead.
    fn prospect(&self, index: u16, profile: &MoveProfile) -> Option<Prospect> {
        let situation = self.situation;
        let me = &situation.me;
        // A mode told by its states takes the place of every move but those seen to come
        // out in it; and what was seen to come out only in a mode isn't made out of one,
        // unless it follows a move, as an attack made in a flight follows another.
        // Each test below only rules the move out: whether it can be made from here at all,
        // which most moves of a catalog can't, is asked first, as it rules out most for least.
        let mode = self.mode();
        let kept = mode.and_then(|mode| mode.moves.iter().find(|kept| kept.move_index == index));
        let replaced = mode.is_some_and(|mode| mode.sign.replaces_moves());
        if replaced && kept.is_none() {
            return None;
        }
        let (way, mut preparation) = if replaced {
            self.way_in_mode(profile)?
        } else {
            self.way_from_here(profile)?
        };
        // What it needs or costs that couldn't be read isn't nothing: it is tried again at a
        // level of the bar it came out at, or above one it led nowhere at.
        if self.mine.power_is_unread(profile) {
            let attack = self.mine.attack_of(profile);
            let need_unread = self.mine.power_need_is_unread(profile);
            let first_try = levels_before_first_try(attack, need_unread, me.power_maximum);
            if !self.experiences.power_allows(index, level_shown(me.power), first_try) {
                return None;
            }
        }
        // A move of any kind whose buttons were seen to come out as an attack that rests is
        // a way to that attack once more.
        if self.rested_moves.holds(index) {
            return None;
        }
        // The tests below of an attack that rests by the rule of starts say no at once while
        // none rests, as asked here once rather than in each of them.
        let resting = self.rested.note().is_anything();
        // So is a move made by the very buttons of an attack that rests, from the same stance:
        // which of the two comes out is the character's to say, not the buttons'.
        if resting && self.rested.holds_the_buttons_of(self.mine, index, profile) {
            return None;
        }
        // And one whose buttons, read after the directions its hands held lately, make a
        // motion whose attack rests.
        if resting
            && self
                .rested
                .holds_a_press_after_held_directions(self.mine, index, profile)
        {
            return None;
        }
        // And while what is fired rests, a move that ends in buttons which fire by themselves.
        if self.rested.holds_a_press_that_fires(self.mine.frames_of(profile)) {
            return None;
        }
        // Its buttons pressed from here may never make it: a command file's entry above its own
        // is known to pass, or its own are known false. What does come out is weighed as
        // itself, under its own number.
        // Where they go in from is read once, for what they make and what may catch them.
        let pressed_free = (!replaced).then(|| self.pressed_free(profile, preparation)).flatten();
        let outcome = pressed_free.map(|at| self.mine.press_makes_from(index, &at.from, at.stance));
        if matches!(outcome, Some(PressOutcome::AnotherMove { .. })) {
            return None;
        }
        let only_in_a_mode = self.uses_modes && self.mine.is_made_only_in_a_mode(index);
        if only_in_a_mode && kept.is_none() && preparation != Preparation::Cancel {
            return None;
        }
        let experience = self.experiences.of(index);
        // Nor one whose way may fail where what catches its press instead, by the character's
        // own order, is an attack that rests: a start of a resting attack is never allowed,
        // whatever it was pressed for. That it came out before says nothing of a
        // condition the fight may have turned since, but for a power need it couldn't read: it
        // came out with no more of the bar shown than now. What is cheap to ask is asked first.
        let pressed_from_here = matches!(
            preparation,
            Preparation::None | Preparation::Crouch | Preparation::Cancel
        );
        if !replaced
            && pressed_from_here
            && self.may_fall_through_to_a_resting_attack(index, way)
            && !(self.mine.power_need_is_unread(profile) && self.came_out_as_things_are(index, profile, &experience))
            && self.falls_through_to_a_resting_attack(index, profile, preparation, pressed_free)
        {
            return None;
        }
        // Buttons its rehearsal pressed standing free that led to another state lead there
        // here too, as far as anything says, until this fight has seen them lead to this
        // move's: what they make from here is that other move, which is weighed as itself.
        // Two moves on the same buttons that a variable of the character's tells apart are
        // two candidates for one press, and pricing the press as the one that doesn't come
        // out fires the one that does where it can't touch.
        let elsewhere = self.mine.measurements().outcome_of(index) == RehearsedMove::DidNotComeOut;
        // A finisher of the window the opponent is seen in was measured to come out in it,
        // which is where it is pressed: that is the witness for its buttons here.
        let finishing = (!replaced).then(|| self.finishing(index, profile)).flatten();
        if elsewhere
            && finishing.is_none()
            && experience.accepted == 0
            && kept.is_none()
            && preparation != Preparation::Cancel
        {
            return None;
        }
        // Buttons of a motion not yet seen to make their move as things are now may make the
        // plain attack of their last press instead: while what that press starts rests, the
        // motion isn't set about, since a start of a resting attack is never allowed. Once it
        // has come out here as things are, it is offered as ever.
        let motion = profile.frame_count > 1;
        if resting
            && motion
            && !self.came_out_as_things_are(index, profile, &experience)
            && self.last_press_rests(index)
        {
            return None;
        }
        // Nor, while it does, one that its player may be turned around in the middle of, which
        // makes that press alone however often the motion came out before.
        if resting && motion && self.turned_motion_rests(index, profile) {
            return None;
        }
        // Nor one that presses a button before its last press while what that button makes
        // alone, where it goes in, rests: that the motion came out before speaks only of its
        // last press.
        if resting && motion && self.earlier_press_rests(profile) {
            return None;
        }
        // Nor, as a cancel from the very state it leads to, one whose presses may finish its
        // command twice, while the rule hasn't room for both starts.
        if motion && self.self_cancel_may_start_twice(index, profile, preparation) {
            return None;
        }
        // Nor, until it has come out as things are, a press of more than one button, or of
        // a button with a direction, while the plain attack of any of its buttons rests where
        // it goes in, unless the press is read to make this move and nothing else.
        let read_as_itself = outcome == Some(PressOutcome::ThisMove);
        if resting
            && !motion
            && !read_as_itself
            && !self.came_out_as_things_are(index, profile, &experience)
            && self.press_together_rests(index, profile, preparation)
        {
            return None;
        }
        if let Some(finishing) = finishing {
            return finishing;
        }

        let attack_in_mode = kept.and_then(|kept| self.mine.attack_in_mode(profile, kept));
        let attack = attack_in_mode.as_ref().or(self.mine.attack_of(profile));
        let off_the_floor = self.off_the_floor();
        let enter = profile.ticks_to_enter as i32;
        let mut prospect = Prospect {
            index,
            preparation,
            mine: Mine {
                lands_in: enter,
                free_in: enter,
                grounded_for: NEVER,
                ..Mine::default()
            },
            reaches: SURE,
            guess: ContactGuess::default(),
            damage: 0,
            guard_damage: 0,
            startup: 0,
            after_startup: 0,
            recovery: 0,
            low: false,
            from_the_air: profile.stance == Stance::Air || replaced && off_the_floor,
            throw: false,
            fired: false,
            reaches_up: false,
            power_cost: profile.power_cost,
            uncertainty: 0,
            complex: profile.frame_count > 1,
            untried: false,
            measured: true,
            travel: 0,
            moving: None,
            start: None,
            landing_priced_apart: None,
            touch_given: None,
            finishing: false,
        };
        let Some(attack) = attack else {
            // It only moves its player, which in a mode told by its states was measured as
            // nothing to get about by.
            if replaced {
                return None;
            }
            let moving = self.moving(index, profile)?;
            prospect.travel = moving.travel;
            prospect.moving = Some(moving);
            prospect.mine.free_in = enter + moving.ticks;
            return (preparation == Preparation::None).then_some(prospect);
        };
        if profile.role == MoveRole::Utility {
            return None;
        }
        // An attack started as often as one may be lately rests, whatever it would come to.
        let start = AttackStart {
            state: profile.state,
            ranged: attack.kind == AttackKind::Projectile,
        };
        if self.rested.holds(start) {
            return None;
        }

        // And one that needs its opponent near, a throw, when the plain attack of its buttons
        // rests: pressed from a step too far, that attack is what comes out.
        let needs_nearness = way.body_within().is_some();
        if needs_nearness
            && self
                .rested
                .holds_the_press_of(self.mine.frames_of(profile), profile.stance)
        {
            return None;
        }
        prospect.start = Some(start);
        let life = self.their_life;
        // What a move of unknown damage takes is what it was seen to take, once it was;
        // until then, what the character's attacks usually take.
        let known_damage = if attack.known.damage {
            life.thousandths(attack.damage)
        } else if experience.hit > 0 {
            experience.damage as i32
        } else {
            life.thousandths(self.my_brief.usual_damage)
        };
        // A mode told by a variable scales what a hit takes, as measured.
        let scale = mode
            .filter(|_| !replaced)
            .map_or(MODE_SCALE_WHOLE, MoveMode::damage_in_it);
        prospect.damage = if scale == MODE_SCALE_WHOLE {
            known_damage
        } else {
            known_damage * scale / MODE_SCALE_WHOLE
        };
        prospect.guard_damage = life.thousandths(attack.guard_damage);
        prospect.startup = attack.startup;
        prospect.after_startup = (attack.duration - attack.startup).max(0);
        prospect.recovery = attack.recovery();

        prospect.low = attack.must_be_guarded_low();
        prospect.throw = attack.kind == AttackKind::Throw;
        prospect.fired = attack.kind == AttackKind::Projectile;
        prospect.reaches_up = !prospect.from_the_air && attack.reach.top <= -(me.size.height as i32 * 4 / 3);
        prospect.untried = experience.attempted == 0 && !attack.known.everything();
        prospect.measured = attack.known.startup && attack.known.reach && attack.known.duration && attack.known.damage;
        prospect.uncertainty = if experience.is_well_tried() {
            0
        } else if attack.known.nothing() {
            WHOLLY_UNKNOWN
        } else if !attack.known.everything() || way.unproven_with(me.control) {
            PARTLY_UNKNOWN
        } else {
            0
        };

        let lands_in = enter + attack.startup;
        let mut meeting = None;
        let reach = self.reach_from_here(index, attack, way, lands_in, &mut preparation, &mut meeting)?;
        prospect.preparation = preparation;
        let weighed = self.reaching(index, TouchedBy::of(prospect.fired), reach.chance);
        prospect.reaches = weighed.chance;
        prospect.guess = ContactGuess {
            promised: reach.chance.clamp(1, SURE) as u16,
            cell: self.contact_cell(reach.chance),
            retried: weighed.retried,
        };
        let begins_in = reach.prepare_ticks + enter;
        let jumps_in = preparation == Preparation::JumpIn;
        prospect.mine = Mine {
            lands_in: begins_in + attack.startup + reach.late_by,
            free_in: begins_in + attack.duration.max(attack.startup),
            prepared_in: reach.prepare_ticks,
            advance: reach.advance,
            ends_nearer: reach.advance + attack.ends_forward,
            grounded_for: if off_the_floor {
                0
            } else if jumps_in {
                self.my_brief.jump.take_off_ticks
            } else {
                NEVER
            },
            // A jump-in comes down where its jump does.
            touchdown: jumps_in.then_some(self.my_brief.jump.take_off_ticks + self.my_brief.jump.air_ticks),
        };
        prospect.measured &= !jumps_in || self.my_brief.jump.measured;
        // A jump-in whose measured option meets takes its timeline from that option: when it
        // can first hit, when its player is off the ground and free again, where it is then,
        // and how long it is open in the move.
        if let (Some(meeting), true) = (meeting, jumps_in) {
            let take_off = meeting.take_off as i32;
            let at = |tick: i16| take_off + tick as i32;
            prospect.mine.lands_in = at(meeting.meet);
            prospect.mine.free_in = at(meeting.control);
            prospect.mine.prepared_in = at(meeting.pressed);
            prospect.mine.grounded_for = take_off;
            prospect.mine.touchdown = Some(at(meeting.touchdown));
            prospect.mine.ends_nearer = meeting.landed_forward as i32;
            prospect.startup = (meeting.first_active - meeting.came_out).max(0) as i32;
            prospect.after_startup = (meeting.control - meeting.first_active).max(0) as i32;
            prospect.recovery = (meeting.control - meeting.last_active).max(0) as i32;
        }
        let as_a_cancel = preparation == Preparation::Cancel;
        (as_a_cancel || prospect.mine.lands_in <= self.difficulty.horizon as i32).then_some(prospect)
    }

    /// What `profile`, a move that hits nothing, does to where its player is: how far forward
    /// it carries it, how, and for how many ticks. As its rehearsal measured, for one that
    /// was seen to end and to carry its player farther than walking would in the ticks it
    /// took: a dash, a hop, a roll. `None` for what moves it no better than that, never
    /// gave its player back, or wasn't measured, unless it is a dash, which is then taken
    /// to go twice as fast as walking for as long as a decision lasts.
    fn moving(&self, index: u16, profile: &MoveProfile) -> Option<Moving> {
        let me = &self.situation.me;
        if let Some(measured) = self.mine.measurements().movement_of(index) {
            let ticks = measured.ticks?.max(1);
            let walk = if measured.travel >= 0 {
                me.speeds.walk_forward
            } else {
                me.speeds.walk_back
            };
            let walked = (walk as i32).abs() * ticks / MOTION_FRACTION;
            let moving = Moving {
                travel: measured.travel,
                ticks,
                pace: measured.travel * MOTION_FRACTION / ticks,
                leaves_the_ground: measured.air_ticks > 0,
            };
            return (measured.travel.abs() > walked).then_some(moving);
        }
        let ticks = self.difficulty.decision_interval as i32;
        let pace = me.speeds.walk_forward as i32 * DASH_TIMES_WALKING;
        let (pace, leaves_the_ground) = match profile.role {
            MoveRole::Dash => (pace, false),
            MoveRole::BackDash => (-pace, true),
            _ => return None,
        };
        Some(Moving {
            travel: pace * ticks / MOTION_FRACTION,
            ticks,
            pace,
            leaves_the_ground,
        })
    }

    /// The mode the player is in, as its character's rehearsal measured it.
    fn mode(&self) -> Option<&MoveMode> {
        let place = self.situation.me.mode?;
        self.mine.modes().get(place as usize)
    }

    /// How held directions move the player in the mode it is in, when that is one told by
    /// its states that directions steer.
    fn steering(&self) -> Option<&Steering> {
        let mode = self.mode()?;
        (mode.sign.replaces_moves() && mode.steering.moves()).then_some(&mode.steering)
    }

    /// Whether the player is off the floor: in the air as its state says, or resting in a
    /// mode that rests off it, whatever its state calls itself.
    fn off_the_floor(&self) -> bool {
        let in_the_air = self.situation.me.body.state_type == StateType::Air;
        in_the_air
            || self
                .mode()
                .is_some_and(|mode| mode.airborne && mode.sign.replaces_moves())
    }

    /// What staying for `ticks` in the mode the player is in costs, in points of score: the
    /// power the mode takes while it lasts.
    fn mode_upkeep(&self, ticks: i32) -> i32 {
        self.mode().map_or(0, |mode| mode.upkeep(ticks)) / POWER_PER_POINT
    }

    /// The way `profile` is made by from the mode the player is in, which is one told by its
    /// states: the first that names the state the player is in, or else the first that
    /// doesn't refuse it, of those its fight lets it press for.
    fn way_in_mode(&self, profile: &MoveProfile) -> Option<(&MoveWay, Preparation)> {
        let me = &self.situation.me;
        let ways = self.mine.ways_of(profile);
        let fits = |way: &&MoveWay| {
            me.power >= way.least_power
                && self.mine.way_allows_state(way, me.body.state)
                && self.verdicts.may_press(self.mine, way)
        };
        let names_it = ways.iter().filter(fits).find(|way| way.allowed_count > 0);
        let way = names_it.or_else(|| ways.iter().find(fits))?;
        Some((way, Preparation::FromMode))
    }

    /// Where `attack`, made in a mode that directions steer the player in, reaches from, and
    /// how long steering there takes: along the floor until its front gets to the opponent,
    /// and up or down until what it hits with is level with the opponent's body. `None`
    /// when no steering gets it there.
    fn reach_by_steering(
        &self,
        attack: &AttackProfile,
        steering: &Steering,
        preparation: &mut Preparation,
    ) -> Option<Reach> {
        let situation = self.situation;
        let me = &situation.me;
        let my_height = -me.body.spot.y;
        let (their_low, their_high) = (situation.their_bottom_up, situation.their_top_up);
        // The heights it hits between, up from its player's feet.
        let (lowest, highest) = if attack.known.reach {
            (-attack.reach.bottom, -attack.reach.top)
        } else {
            (0, me.size.height as i32)
        };
        // The height that puts the middle of what it hits with at the middle of their body,
        // and how far off that still overlaps it.
        let level = (their_low + their_high) / 2 - (lowest + highest) / 2;
        let slack = (((highest - lowest) + (their_high - their_low)) / 2 - REACH_MARGIN).max(0);
        let floor = if self.off_the_floor() { STEER_CLEARANCE } else { 0 };
        // The nearest height to its own that still overlaps, and no lower than a flight keeps
        // clear of the floor.
        let nearest_level = my_height.clamp(level - slack, level + slack).max(floor);
        if (nearest_level - level).abs() > slack {
            // Level with them is under the floor's clearance: it passes over.
            return None;
        }
        let climb = nearest_level - my_height;
        let vertical_speed = if climb > 0 { steering.up } else { steering.down };
        let vertical_ticks = match (climb, vertical_speed) {
            (0, _) => 0,
            (_, speed) if speed > 0 => climb.abs() * MOTION_FRACTION / speed,
            _ => return None,
        };
        let body_gap = situation.body_gap();
        let flight = match attack.kind {
            AttackKind::Projectile => ticks_to_travel(body_gap - attack.reach.front, attack.projectile_speed),
            _ => None,
        };
        // What a body hits with is flown to where it first reaches: what only gets there
        // later in its sweep isn't counted on. What is sent out reaches as far as it goes.
        let front = match attack.kind {
            AttackKind::Projectile => attack.farthest_front.max(attack.reach.front),
            _ => attack.reach.front,
        };
        let short_now = body_gap - front;
        let fly = if flight.is_some() || short_now <= REACH_MARGIN / 2 {
            0
        } else {
            short_now + REACH_MARGIN / 2
        };
        let forward_ticks = match (fly, steering.forward) {
            (0, _) => 0,
            (_, speed) if speed > 0 => fly * MOTION_FRACTION / speed,
            _ => return None,
        };
        let ticks = vertical_ticks.max(forward_ticks);
        if ticks > 0 {
            *preparation = Preparation::SteerTo {
                within: situation.gap - fly,
                height: nearest_level,
            };
        }
        // An opponent free to move is only surely there when nothing had to be flown.
        let chance = if ticks == 0 {
            Self::lands(short_now)
        } else {
            STILL_THERE_AFTER_WALK
        };
        (chance > 0).then_some(Reach {
            chance,
            prepare_ticks: ticks,
            advance: fly,
            late_by: flight.unwrap_or(0),
        })
    }

    /// Where the buttons of `profile`, set about now with `preparation` from the ground with
    /// control, go in from: what they are read to make from there, whatever the opponent does
    /// meanwhile that it can, standing or crouching as what is held on the way leaves its
    /// player ([`MoveCatalog::press_makes_from`]). `None` for anything else, a move that
    /// follows another or one made in the air or in a mode, which is weighed as it was.
    ///
    /// [`MoveCatalog::press_makes_from`]: mugen_characters::MoveCatalog::press_makes_from
    fn pressed_free(&self, profile: &MoveProfile, preparation: Preparation) -> Option<PressedAt> {
        let me = &self.situation.me;
        let on_the_ground = me.body.state_type != StateType::Air;
        let pressed_free = matches!(preparation, Preparation::None | Preparation::Crouch);
        (me.control && on_the_ground && pressed_free).then(|| self.pressed_at(profile, preparation))
    }

    /// Where the buttons of `profile`, set about now with `preparation`, go in from, and the
    /// stance its player is in as the last of them do.
    fn pressed_at(&self, profile: &MoveProfile, preparation: Preparation) -> PressedAt {
        let me = &self.situation.me;
        let from = pressed_from(self.situation, self.mine, profile, preparation, self.difficulty);
        // Carried out, a move made crouching is crouched into before its buttons, down held.
        let crouched_before = preparation == Preparation::Crouch || profile.stance == Stance::Crouching;
        let crouch_ticks = self.mine.mobility().crouch_ticks;
        let stance = self
            .mine
            .stance_at_the_button(profile, crouched_before, crouch_ticks, me.control);
        PressedAt { from, stance }
    }

    /// Where its player is, as a way is made from: as it stands now, the opponent as far as the
    /// situation has it.
    fn standpoint_here(&self) -> Standpoint {
        let situation = self.situation;
        let me = &situation.me;
        Standpoint {
            body_distance: Some(situation.gap - me.size.front as i32 - situation.their_front),
            ..Standpoint::of(me)
        }
    }

    /// Whether this level may cancel a move into another now.
    fn may_cancel_here(&self) -> bool {
        self.cancels_made < self.difficulty.cancels
    }

    /// What every way [`way_from_here`](Self::way_from_here) finds is, as the columns of the
    /// catalog's ways tell. `None` where a mode told by the states takes the place of the
    /// moves: their ways are found as the mode says.
    fn way_question_here(&self) -> Option<WayQuestion> {
        let replaced = self.mode().is_some_and(|mode| mode.sign.replaces_moves());
        (!replaced).then(|| way_question(&self.standpoint_here(), self.may_cancel_here()))
    }

    /// The first of `profile`'s ways that can be made from where the player is, or after a
    /// preparation this level plans, and that preparation.
    fn way_from_here(&self, profile: &MoveProfile) -> Option<(&MoveWay, Preparation)> {
        let may_cancel = self.may_cancel_here();
        let from_here = self.standpoint_here();
        let looked_for = LookedFor::Pressing;
        way_from(
            self.mine,
            profile,
            &from_here,
            self.verdicts,
            looked_for,
            moves_in(self.difficulty),
            may_cancel,
        )
    }

    /// How likely an attack that is `short_by` game units short of the opponent's body is
    /// to land, in 256ths: surely when well inside its reach, never when well outside.
    /// How often the move at `index` of its own catalog touches, of 256, `promised` being what
    /// its reach gives, measured or not: as far as trying it against this opponent where the
    /// two stand bore that out ([`ContactRecord`]), and only as often as its buttons are taken
    /// to lead to it. Says whether that is a retry of a move that was found to touch least.
    fn reaching(&self, index: u16, by: TouchedBy, promised: i32) -> WeighedContact {
        let experience = self.experiences.of(index);
        let cell = self.contact_cell(promised);
        let weighed = self.contact.weighed(index, cell, by, promised, self.retrying);
        WeighedContact {
            chance: weighed.chance * experience.acceptance() / SURE,
            ..weighed
        }
    }

    /// Where a move begun now whose reach promises `promised` is begun, as far as how often it
    /// touches goes.
    fn contact_cell(&self, promised: i32) -> ContactCell {
        ContactCell::against(self.situation, promised)
    }

    /// What a decision that chose `plan` would have expected of it, had its move been sure to
    /// touch, and sure to miss: what it comes to is held against what was expected once that
    /// is seen. Nothing, for a plan with no guess or a move that can't be weighed from here by
    /// itself.
    pub fn given_contact(&self, plan: &Plan) -> GivenContact {
        self.given_contact_against(&self.opposition(), plan)
    }

    /// The same, against `opposition`, this decision's.
    fn given_contact_against(&self, opposition: &Opposition, plan: &Plan) -> GivenContact {
        let none = GivenContact::default();
        let Action::Move(index) = plan.action else {
            return none;
        };
        if !plan.contact.is_made() {
            return none;
        }
        let profile = self.mine.moves().get(index as usize);
        let Some(prospect) = profile.and_then(|profile| self.prospect(index, profile)) else {
            return none;
        };
        let expected = |reaches: i32| {
            let prospect = Prospect { reaches, ..prospect };
            self.move_candidate(opposition, &prospect).plan.expected
        };
        let as_weighed = expected(prospect.reaches);
        // Sure to touch, a jump-in's landing is met by nothing; sure to miss, by all it is
        // exposed to.
        let given = |reaches: i32| {
            let prospect = Prospect {
                reaches,
                touch_given: Some(reaches),
                ..prospect
            };
            self.move_candidate(opposition, &prospect).plan.expected
        };
        let shift = |reaches: i32| (given(reaches) - as_weighed).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        GivenContact {
            if_touching: shift(SURE),
            if_missing: shift(0),
        }
    }

    /// How often something its own player fires whose reach nobody measured lands on someone
    /// `body_gap` away: as often as something reaching as far as the farthest of what its
    /// character fires that was measured, and beyond that, or where nothing it fires was
    /// measured, [`UNMEASURED_REACH_LANDS`]. Never by how far its strikes, lows or throws reach:
    /// what is fired owes nothing to a limb's length. The farthest measured shot is a guess
    /// for this one, not a measurement of it, though within it the guess is as sure as any.
    fn unmeasured_reach_lands(&self, body_gap: i32) -> i32 {
        let farthest_fired = self
            .my_brief
            .ranged
            .known()
            .iter()
            .filter(|threat| threat.measured)
            .map(|threat| threat.reach)
            .max();
        let within = farthest_fired.map_or(0, |reach| Self::lands(body_gap - reach));
        within.max(UNMEASURED_REACH_LANDS)
    }

    fn lands(short_by: i32) -> i32 {
        ((REACH_MARGIN - short_by) * SURE / (2 * REACH_MARGIN)).clamp(0, SURE)
    }

    /// How far forward a jump forward has carried the player `ticks` after leaving the
    /// ground: as measured, or, for a character whose jump wasn't, at the pace its
    /// constants give.
    fn jump_carries_by(&self, ticks: i32) -> i32 {
        let jump = &self.my_brief.jump;
        if jump.measured {
            jump.travel_by(ticks)
        } else {
            self.situation.me.speeds.jump_forward as i32 * ticks.clamp(0, jump.air_ticks) / MOTION_FRACTION
        }
    }

    /// How far the opponent could have walked back by the time something lands `ticks` from
    /// now, in game units: at its own measured pace, or, when that wasn't measured, at the
    /// player's.
    fn could_back_off(&self, ticks: i32) -> i32 {
        let own = (self.situation.me.speeds.walk_back as i32).abs();
        self.their_brief.walk_back.unwrap_or(own) * ticks / MOTION_FRACTION
    }

    /// Where `attack`, which can first hit `lands_in` ticks after it is set about, reaches
    /// from and how surely, which may change `preparation` to steering there in a mode.
    /// `None` when it can't reach.
    ///
    /// Out of reach on the ground, nothing is planned to get there: walking is a plain
    /// action, decided again every few ticks with what is seen by then, and an attack is
    /// weighed from where its player has got to. A walk and an attack planned as one were
    /// measured to lose to that.
    fn reach_from_here(
        &self,
        index: u16,
        attack: &AttackProfile,
        way: &MoveWay,
        lands_in: i32,
        preparation: &mut Preparation,
        meeting: &mut Option<Meeting>,
    ) -> Option<Reach> {
        let situation = self.situation;
        let me = &situation.me;
        let from_here = |chance: i32, late_by: i32| Reach {
            chance,
            prepare_ticks: 0,
            advance: 0,
            late_by,
        };
        // Someone lying on the floor is reached by what says it hits there, and by what
        // lands once it is taken to be up again.
        if let Threat::Down { ticks } = situation.threat {
            if lands_in < ticks && !attack.hits.lying_down {
                return None;
            }
        }
        if let Some(steering) = self.steering() {
            return self.reach_by_steering(attack, steering, preparation);
        }
        // What its own character fires was followed where it goes, outside any mode: where that
        // meets nobody, it doesn't reach, and where it may meet someone, it does then.
        if attack.kind == AttackKind::Projectile && self.mode().is_none() {
            match self.path_verdict(attack, lands_in, *preparation) {
                PathVerdict::Misses => return None,
                PathVerdict::Meets { tick } => return Some(from_here(SURE, (tick - attack.startup).max(0))),
                PathVerdict::Unknown => {}
            }
        }
        let body_gap = situation.body_gap();
        let from_the_ground = me.body.state_type != StateType::Air && *preparation != Preparation::JumpIn;
        // The heights it hits between, up from the floor: as measured, and where that
        // wasn't, no higher than its player stands. Up is less than 0 in a reach.
        let (lowest, highest) = if attack.known.reach {
            (-attack.reach.bottom, -attack.reach.top)
        } else {
            (0, me.size.height as i32)
        };
        let passes = |feet: i32, top: i32| lowest > top + REACH_MARGIN / 2 || highest < feet - REACH_MARGIN / 2;
        let flight = match attack.kind {
            AttackKind::Projectile => ticks_to_travel(body_gap - attack.reach.front, attack.projectile_speed),
            _ => None,
        };
        // Someone on a jump is where its fall has it by the tick the attack lands, or what
        // was fired arrives: above it, below it, or back on the floor.
        if let (Some(jump), true) = (situation.their_jump, from_the_ground) {
            let feet = jump.height_in(lands_in + flight.unwrap_or(0));
            if passes(feet, feet + situation.their_body_height) {
                return None;
            }
        }
        if attack.kind == AttackKind::Projectile {
            // What is fired flies level, as far as anyone knows: past someone who stays
            // higher or lower than where it starts.
            if situation.they_are_aloft && passes(situation.their_bottom_up, situation.their_top_up) {
                return None;
            }
            // What flies gets there, later by its flight. What stays where it starts
            // reaches as far as it was measured to and no nearer; where that wasn't
            // measured, as far as what its character fires is known to reach, and beyond
            // that only now and then.
            if let Some(flight) = flight {
                return Some(from_here(SURE, flight));
            }
            if !attack.known.reach {
                return Some(from_here(self.unmeasured_reach_lands(body_gap), 0));
            }
            let short_by = (body_gap - attack.farthest_front).max(attack.reach.back - body_gap);
            let chance = Self::lands(short_by);
            return (chance > 0).then_some(from_here(chance, 0));
        }
        if situation.they_are_in_the_air && !attack.hits.air {
            return None;
        }
        // Made on the ground at someone on the ground, it has to come at the height its
        // body is: over someone crouching, or under someone's raised body, it hits nobody.
        // So it has at someone who stays in the air.
        let they_stay_put = !situation.they_are_in_the_air || situation.they_are_aloft;
        if they_stay_put && from_the_ground && passes(situation.their_bottom_up, situation.their_top_up) {
            return None;
        }
        // Made from a jump at someone who stays up, it has to get as high: the top of the
        // jump, and what the attack reaches above its player.
        if situation.they_are_aloft && *preparation == Preparation::JumpIn && self.my_brief.jump.measured {
            let highest = self.my_brief.jump.peak_height - attack.reach.top;
            if highest < situation.their_bottom_up - REACH_MARGIN / 2 {
                return None;
            }
        }
        let mut reach = attack.reach.front;
        let mut sweep = attack.farthest_front.max(reach);
        // Its triggers' distance counts from one body's front to the other's.
        let asked = |within: i32| me.size.front as i32 + within + situation.their_front - situation.their_near_edge;
        if attack.kind == AttackKind::Throw {
            // A throw takes someone on the ground who isn't being hit, from as near as its
            // triggers ask.
            if situation.they_are_in_the_air || situation.they_are_being_hit {
                return None;
            }
            reach = reach.min(asked(way.body_within().unwrap_or(THROW_REACH_UNKNOWN)));
            sweep = reach;
        } else if let Some(within) = way.body_within() {
            // A strike made only near, from as near as they ask: farther, its buttons make
            // something else.
            reach = reach.min(asked(within));
            sweep = sweep.min(asked(within));
        }
        // Where the opponent will be when it lands, as far as it was seen moving.
        let drift = |ticks: i32| {
            let on_a_jump = situation.their_jump.map_or(0, |jump| jump.nearer_in(ticks));
            (situation.closing - situation.receding) * ticks / MOTION_FRACTION + on_a_jump
        };
        // An opponent free to walk is only surely there when it couldn't have walked out.
        let held_for = match situation.threat {
            Threat::Open { ticks } => ticks,
            _ => 0,
        };
        let stays = |short_by: i32, ticks: i32| {
            if held_for >= ticks || -short_by >= self.could_back_off(ticks) {
                SURE
            } else {
                STILL_THERE_AFTER_WALK
            }
        };
        // What only reaches later in its sweep lands that much later.
        let swept = |short_by: i32| {
            let late = short_by > REACH_MARGIN / 2 && short_by - (sweep - reach) <= REACH_MARGIN / 2;
            if late {
                (short_by - (sweep - reach), (attack.active - 1).max(0))
            } else {
                (short_by, 0)
            }
        };
        match *preparation {
            Preparation::JumpIn => {
                // What its rehearsal measured, where that applies.
                if let Some(measured) = self.measured_jump_in(index, attack, meeting) {
                    return measured;
                }
                // The attack goes in at the top of the jump, and lands that much later along
                // its arc.
                let jump = &self.my_brief.jump;
                let ticks = jump.take_off_ticks + jump.rise_ticks;
                let travel = self.jump_carries_by(jump.rise_ticks + lands_in);
                let chance = Self::lands((body_gap - travel).abs() - reach - situation.their_near_edge);
                (chance > 0).then_some(Reach {
                    chance,
                    prepare_ticks: ticks,
                    advance: travel.min(body_gap),
                    late_by: 0,
                })
            }
            Preparation::Cancel => Some(from_here(Self::lands(body_gap - sweep).max(SURE / 2), 0)),
            _ if me.body.state_type == StateType::Air => {
                // On its way down it reaches whoever is under it.
                let low_enough = me.body.spot.y + attack.reach.bottom >= -situation.their_body_height;
                let chance = Self::lands(body_gap - sweep) / if low_enough { 1 } else { 2 };
                (chance > 0).then_some(from_here(chance, 0))
            }
            _ => {
                let crouch = if *preparation == Preparation::Crouch {
                    self.mine.mobility().crouch_ticks.unwrap_or(CROUCH_TICKS)
                } else {
                    0
                };
                let ticks = lands_in + crouch;
                let short_now = body_gap - reach;
                let (short_by, late_by) = swept(short_now - drift(ticks));
                if short_by <= REACH_MARGIN / 2 {
                    // An opponent seen walking in is counted on walking into it for as far
                    // as this level looks ahead, and not for sure.
                    let walked_into = short_now > REACH_MARGIN / 2 && late_by == 0;
                    let chance = if walked_into && ticks <= self.difficulty.horizon as i32 {
                        Self::lands(short_by) * WALKS_INTO_IT / SURE
                    } else if walked_into {
                        0
                    } else {
                        Self::lands(short_by) * stays(short_by, ticks + late_by) / SURE
                    };
                    return (chance > 0).then_some(Reach {
                        chance,
                        prepare_ticks: crouch,
                        advance: 0,
                        late_by,
                    });
                }
                let chance = Self::lands(short_by);
                (chance > 0).then_some(Reach {
                    chance,
                    prepare_ticks: crouch,
                    advance: 0,
                    late_by,
                })
            }
        }
    }

    /// What setting about `prospect` comes to whatever the opponent does: its power, what
    /// isn't known of it, where it leaves its player, what the mode it is made in costs
    /// meanwhile, and what it came to before in this fight. And that last part by itself.
    fn fixed_of(&self, prospect: &Prospect) -> (i32, i32) {
        let from_experience = self.experiences.of(prospect.index).correction();
        let fixed = -prospect.power_cost / POWER_PER_POINT - prospect.uncertainty + self.space_after(prospect.travel)
            - self.mode_upkeep(prospect.mine.free_in)
            + from_experience;
        (fixed, from_experience)
    }

    fn move_candidate(&self, opposition: &Opposition, prospect: &Prospect) -> Candidate {
        let action = Action::Move(prospect.index);
        let kind = action.kind(self.mine);
        let (fixed, from_experience) = self.fixed_of(prospect);
        let punished = self.punished_when_guarded(opposition, prospect);
        // A jump-in's landing is priced on its own, and what the valuation counted of the same
        // starts is left out of it.
        let landing_span = if self.difficulty.weighs_landings {
            self.jump_in_span(prospect)
        } else {
            None
        };
        let weighed = Prospect {
            landing_priced_apart: landing_span,
            ..*prospect
        };
        let scores = self.weigh(kind, fixed, prospect.mine.lands_in, |response| {
            self.move_against(opposition, &weighed, punished, response)
        });
        let exposure = landing_span.map(|span| self.jump_in_landing(opposition, span, prospect));
        let landing_points = exposure.map_or(0, |exposure| exposure.points());
        // The outcome window of a jump-in's move holds its landing, so what was priced for it is
        // part of what the move is expected to come to.
        let scores = Scores {
            expected: scores.expected - landing_points,
            corrected: scores.corrected - landing_points,
        };
        let (score, known_score) = (scores.corrected, scores.expected);
        Candidate {
            plan: Plan {
                action,
                preparation: prospect.preparation,
                expected: scores.expected,
                from_experience,
                contact: prospect.guess,
                finishing: prospect.finishing,
                ..Plan::default()
            },
            kind: kind as u8,
            score,
            known_score,
            complex: prospect.complex,
            untried: prospect.untried && prospect.reaches >= SURE / 2,
            start: prospect.start,
            slip_score: 0,
            slip_known_score: 0,
            leads_to_an_attack: false,
            exposure,
        }
    }

    /// A plain action as a candidate. `None` for one that can't be done from here.
    fn plain_candidate(&self, opposition: &Opposition, action: Action) -> Option<Candidate> {
        let me = &self.situation.me;
        let free_on_the_ground = me.control && me.body.state_type != StateType::Air;
        // In a mode told by its states nothing is as it is otherwise: back and down steer
        // where they steer anything, and guard nothing. Its player waits, or goes at the
        // opponent as directions take it.
        let replaced = self.mode().is_some_and(|mode| mode.sign.replaces_moves());
        let steering = self.steering().copied();
        let allowed = match action {
            Action::Wait => true,
            Action::WalkForward if replaced => steering.is_some_and(|steering| steering.forward > 0),
            _ if replaced => false,
            Action::GuardBack => true,
            Action::GuardLow => me.body.state_type != StateType::Air,
            Action::WalkForward | Action::JumpForward | Action::JumpBack | Action::JumpUp => free_on_the_ground,
            Action::Move(_) => false,
        };
        if !allowed {
            return None;
        }
        let interval = self.difficulty.decision_interval as i32;
        let walked = me.speeds.walk_forward as i32 * interval / MOTION_FRACTION;
        let walked_back = -(me.speeds.walk_back as i32).abs() * interval / MOTION_FRACTION;
        // How far a jump carries the player: as measured, when the character's jumps were.
        let mobility = self.mine.mobility();
        let jumped = self.jump_carries_by(self.my_brief.jump.air_ticks);
        let jumped_back = mobility.jump_back.map_or(-jumped, |jump| jump.travel);
        let travel = match action {
            Action::WalkForward if replaced => {
                steering.map_or(0, |steering| steering.forward) * interval / MOTION_FRACTION
            }
            Action::WalkForward => walked,
            Action::GuardBack if me.control && !self.situation.cornered => walked_back,
            Action::JumpForward => jumped,
            Action::JumpBack if !self.situation.cornered => jumped_back,
            _ => 0,
        };
        // How fast it takes the player toward the opponent while it lasts, in sixteenths of
        // a game unit a tick: what a move of the opponent's finds nearer or farther by the
        // tick it lands on. A jump back is taken to go as fast as one forward. Holding back
        // takes the player nowhere once the opponent attacks: it is then a guard, standing
        // where it stood.
        let jump_pace = me.speeds.jump_forward as i32;
        let pace = match action {
            Action::WalkForward if replaced => steering.map_or(0, |steering| steering.forward),
            Action::WalkForward => me.speeds.walk_forward as i32,
            Action::JumpForward => jump_pace,
            Action::JumpBack if !self.situation.cornered => -jump_pace,
            _ => 0,
        };
        let kind = action.kind(self.mine);
        let fixed = self.space_after(travel) - self.mode_upkeep(interval);
        let motion = self.plain_motion(action, pace);
        // A plain jump's landing is priced on its own, and what the valuation counted of the
        // same starts is left out of it.
        let jumps = matches!(action, Action::JumpForward | Action::JumpBack | Action::JumpUp);
        let landing_span = if self.difficulty.weighs_landings && jumps {
            self.plain_jump_span(action)
        } else {
            None
        };
        let weighed = PlainMotion {
            landing_priced_apart: landing_span,
            ..motion
        };
        let scores = self.weigh(kind, fixed, 0, |response| {
            self.plain_against(opposition, action, weighed, response)
        });
        let exposure = landing_span.map(|span| self.plain_landing(opposition, span, motion));
        let landing_points = exposure.map_or(0, |exposure| exposure.points());
        // Holding still lets the clock run, and so does getting away. That is ranked by, and
        // is no part of what the action's own ticks are expected to come to: nothing they take
        // or give shows it, and a player that learns would learn it away as so much it was off
        // by.
        let gives_time = matches!(
            action,
            Action::Wait | Action::GuardBack | Action::GuardLow | Action::JumpBack
        );
        let clock = if gives_time && me.control {
            self.clock_cost(interval)
        } else {
            0
        };
        // What was priced for its landing ranks it, and is no part of what its own ticks are
        // expected to come to: its window is over while it is still in the air, as the clock's
        // cost is no part.
        let (score, known_score) = (
            scores.corrected - clock - landing_points,
            scores.expected - clock - landing_points,
        );
        Some(Candidate {
            plan: Plan {
                action,
                preparation: Preparation::None,
                expected: scores.expected,
                ..Plan::default()
            },
            kind: kind as u8,
            score,
            known_score,
            complex: false,
            untried: false,
            start: None,
            slip_score: 0,
            slip_known_score: 0,
            leads_to_an_attack: false,
            exposure,
        })
    }

    /// What a candidate of `kind` that lands in `lands_in` ticks scores: what it is worth
    /// against each commitment, weighed by how likely each is, plus `fixed`, which is the same
    /// whatever the opponent does.
    fn weigh(&self, kind: usize, fixed: i32, lands_in: i32, against: impl Fn(Response) -> Outcome) -> Scores {
        let begins = || {
            let mut worths = [0i32; Commitment::COUNT];
            for (worth, commitment) in worths.iter_mut().zip(Commitment::ALL) {
                *worth = against(Response::Begins(commitment)).worth();
            }
            mean(&worths, &self.their_shares, lands_in)
        };
        // What is seen coming, or under way, is what is answered: nothing else is weighed, as
        // often as it is surely what it was read as. The rest of the time the opponent may
        // begin anything.
        let seen = match self.situation.threat {
            Threat::Incoming { commitment, ticks } => Some(against(Response::Seen { commitment, ticks }).worth()),
            Threat::UnderWay { commitment, ticks } => Some(against(Response::UnderWay { commitment, ticks }).worth()),
            Threat::None | Threat::Open { .. } | Threat::Down { .. } => None,
        };
        let weight = self.situation.threat_weight;
        let expected = match seen {
            Some(seen) if weight >= SURE => seen,
            Some(seen) => (seen * weight + begins() * (SURE - weight)) / SURE,
            None => begins(),
        };
        let learned_part = self.difficulty.learned_influence_percent as i32;
        let correction = self.values.map_or(0, |values| values.correction(self.context, kind));
        Scores {
            expected: expected + fixed,
            corrected: expected + fixed + correction * learned_part / 100,
        }
    }

    /// What letting `ticks` of the round's clock run costs a player that isn't winning it.
    ///
    /// A round the clock ends goes to the side with more of its life left, all its players'
    /// bars together: a player ahead of the body it looks at loses it all the same when its
    /// partner is far behind. When neither side would be knocked out before then at the rate
    /// it has lost life since the round began, and the player's side hasn't the more, the
    /// round is being lost by waiting: it costs all the life the side has left, spread over
    /// the ticks the clock has left. Alone against one, the sides are the two players.
    fn clock_cost(&self, ticks: i32) -> i32 {
        let situation = self.situation;
        let (left, fought) = (situation.round_ticks_left, situation.round_ticks_fought);
        if left <= 0 || fought <= 0 || !situation.opponent_seen {
            return 0;
        }
        let (mine, theirs) = (situation.my_side_life, situation.their_side_life);
        // Losing life as fast as it has, it still has some when the clock runs out.
        let outlasts_the_clock = |life: i32| life * fought > (WHOLE_LIFE - life) * left;
        let ahead = situation.my_side_rating > situation.their_side_rating;
        if ahead || !outlasts_the_clock(mine) || !outlasts_the_clock(theirs) {
            return 0;
        }
        TAKEN_WEIGHT * mine * ticks.min(left) / left
    }

    /// What moving `travel` game units toward the opponent is worth: nearer the range the
    /// character's quick attacks reach from is better, and so is out of the corner; and
    /// giving ground into the corner is worse.
    fn space_after(&self, travel: i32) -> i32 {
        let situation = self.situation;
        if !situation.opponent_seen {
            return 0;
        }
        // With the opponent held in a window, where a finisher of it was measured from, when
        // none can be pressed from here.
        let wanted = self
            .finishing_gap()
            .unwrap_or(self.my_brief.useful_reach + situation.their_front - REACH_MARGIN);
        let off_now = (situation.gap - wanted).abs();
        let off_after = (situation.gap - travel - wanted).abs();
        let mut value = (off_now - off_after) / SPACE_UNITS_PER_POINT;
        if situation.cornered && travel > 0 {
            value += MOST_SPACE_VALUE / 2;
        }
        if !situation.cornered && travel < 0 && situation.is_cornered_after(travel) {
            value -= MOST_SPACE_VALUE / 2;
        }
        value.clamp(-MOST_SPACE_VALUE, MOST_SPACE_VALUE)
    }

    /// What a guarded `prospect` is expected to cost its player, in thousandths of its life:
    /// of each kind the opponent hits back with, what its moves take that start within the
    /// ticks the guard leaves the player open and reach where the move leaves it, each as
    /// likely among those as it is of its kind, for whoever hits back uses what catches; the
    /// kind that takes most, as often as the opponent is expected to hit back.
    fn punished_when_guarded(&self, opposition: &Opposition, prospect: &Prospect) -> i32 {
        let open_for = prospect.recovery - GUARD_HOLDS;
        if open_for < opposition.quickest_startup {
            return 0;
        }
        // The heaviest kind as what it takes over how much of the kind catches, compared
        // without dividing: one division at the end.
        let (mut heaviest, mut of) = (0, 1);
        for commitment in Commitment::PUNISHING {
            let (mut taken, mut catching) = (0, 0);
            for (against, weight) in opposition.kinds[commitment.index()].weighed() {
                let reaches = against.theirs.short_by <= prospect.mine.ends_nearer;
                if reaches && against.startup <= open_for {
                    taken += against.damage * weight;
                    catching += weight;
                }
            }
            if catching > 0 && taken as i64 * of as i64 > heaviest as i64 * catching as i64 {
                (heaviest, of) = (taken, catching);
            }
        }
        quotient(heaviest as i64 * opposition.hits_back as i64, of as i64 * SURE as i64) as i32
    }

    /// What an attack comes to against `response`. `punished` is what it costs when guarded.
    fn move_against(&self, opposition: &Opposition, prospect: &Prospect, punished: i32, response: Response) -> Outcome {
        // What only moves its player is met where it has carried it by then, as someone
        // walking is, or someone jumping when it leaves the ground.
        if let Some(moving) = prospect.moving {
            let like = match (moving.leaves_the_ground, moving.pace >= 0) {
                (false, _) => Action::WalkForward,
                (true, true) => Action::JumpForward,
                (true, false) => Action::JumpBack,
            };
            // It can't be broken off: it answers nothing until its player is free again, which
            // is once its buttons are in and it has run its whole length, and nothing before the
            // next decision. It carries its player only once it is entered.
            let free_in = prospect.mine.free_in;
            let motion = PlainMotion {
                pace: moving.pace,
                moves_from: free_in - moving.ticks,
                moves_until: free_in,
                answers_from: free_in,
                landing_priced_apart: prospect.landing_priced_apart,
            }
            .answering_no_sooner_than(self.next_decision_in());
            return self.plain_against(opposition, like, motion, response);
        }
        match response {
            Response::Seen { commitment, ticks } => self.move_against_seen(opposition, prospect, commitment, ticks),
            Response::UnderWay { commitment, ticks } => {
                self.move_against_under_way(opposition, prospect, punished, commitment, ticks)
            }
            Response::Begins(commitment) => self.move_against_begun(opposition, prospect, punished, commitment),
        }
    }

    /// Ticks a move that touched with `contact` chance, in 256ths, leaves its player in a
    /// move that has touched nothing: its startup always, and the rest when it doesn't.
    fn open_ticks(prospect: &Prospect, contact: i32) -> i32 {
        prospect.startup + prospect.after_startup * (SURE - contact) / SURE
    }

    /// What an attack comes to against something the opponent begins within the window.
    fn move_against_begun(
        &self,
        opposition: &Opposition,
        prospect: &Prospect,
        punished: i32,
        commitment: Commitment,
    ) -> Outcome {
        let situation = self.situation;
        if let Threat::Open { ticks } = situation.threat {
            if prospect.mine.lands_in <= ticks {
                let opened = self.move_against_opening(prospect);
                let weight = situation.threat_weight;
                if weight >= SURE {
                    return opened;
                }
                // An opening that may be over already is one as often as it is sure, and the
                // rest of the time an opponent free to begin anything.
                let free = self.move_against_free(opposition, prospect, punished, commitment);
                return opened.blended_with(&free, weight);
            }
        }
        self.move_against_free(opposition, prospect, punished, commitment)
    }

    /// What an attack that gets there while the opponent is open comes to.
    fn move_against_opening(&self, prospect: &Prospect) -> Outcome {
        let situation = self.situation;
        let reaches = prospect.reaches;
        // An attack that doesn't reach and still hits is there to walk into.
        let walked_into = situation.seen_attack.is_some_and(|seen| {
            let mine = &prospect.mine;
            seen.short_by <= mine.advance && mine.prepared_in * seen.short_by < seen.hits_for * mine.advance
        });
        if walked_into {
            let seen = situation.seen_attack.map_or(0, |seen| seen.threat.damage);
            return Outcome {
                taken: self.my_life.thousandths(seen),
                open: Self::open_ticks(prospect, 0),
                ..Outcome::default()
            };
        }
        // An opening: whatever gets there in time lands.
        Outcome {
            dealt: prospect.damage * reaches / SURE,
            open: Self::open_ticks(prospect, reaches),
            hit: reaches,
            ..Outcome::default()
        }
    }

    /// What an attack comes to against `commitment`, begun by an opponent free to begin it
    /// on any tick of the window.
    fn move_against_free(
        &self,
        opposition: &Opposition,
        prospect: &Prospect,
        punished: i32,
        commitment: Commitment,
    ) -> Outcome {
        let situation = self.situation;
        let reaches = prospect.reaches;
        let part = |value: i32, chance: i32| value * chance / SURE;
        match commitment {
            Commitment::Nothing => {
                let seen_coming = prospect.mine.lands_in > SEEN_COMING_AFTER;
                let hit = part(reaches, if seen_coming { IDLE_SEES_IT_COMING } else { IDLE_IS_HIT });
                // What isn't hit guards; a throw isn't guarded, it is got away from.
                let guarded = if prospect.throw { 0 } else { reaches - hit };
                Outcome {
                    dealt: part(prospect.damage, hit) + part(prospect.guard_damage, guarded),
                    taken: part(punished, guarded),
                    open: Self::open_ticks(prospect, reaches),
                    hit,
                    guarded,
                    ..Outcome::default()
                }
            }
            Commitment::Guard => {
                // A throw isn't guarded; a low gets under a standing guard, and what comes
                // from the air gets over a crouching one.
                let through = if prospect.throw {
                    SURE
                } else if prospect.low {
                    GUARDS_STANDING
                } else if prospect.from_the_air {
                    SURE - GUARDS_STANDING
                } else {
                    0
                };
                let hit = part(reaches, through);
                let guarded = reaches - hit;
                Outcome {
                    dealt: part(prospect.damage, hit) + part(prospect.guard_damage, guarded),
                    taken: part(punished, guarded),
                    open: Self::open_ticks(prospect, reaches),
                    hit,
                    guarded,
                    ..Outcome::default()
                }
            }
            // What someone who stays in the air begins up there is met as a strike is: who
            // lands first, from where each is.
            _ if commitment != Commitment::Jump || situation.they_are_aloft => {
                let kind = &opposition.kinds[commitment.index()];
                let idle_is_hit = IDLE_IS_HIT;
                // Each move that stands for the kind as likely as it is of its kind.
                let (mut landed, mut taken) = (0, 0);
                for (against, weight) in kind.weighed() {
                    // The starts its landing is priced for are left out of the exchange.
                    let found = match prospect.landing_priced_apart {
                        Some(span) => {
                            let left_out =
                                span.meeting_starts(commitment, against.theirs.lands_after, against.theirs.active);
                            exchange_leaving_out(&prospect.mine, &against.theirs, left_out)
                        }
                        None => exchange(&prospect.mine, &against.theirs),
                    };
                    // The places its one start may lie on.
                    let places = against.theirs.positions();
                    let caught = found.caught_committed * SURE + found.caught_idle * idle_is_hit;
                    landed += part(reaches, caught / places) * weight;
                    let hit = found.they_land_first * SURE + found.punished * (SURE - reaches);
                    taken += against.damage * hit / (places * SURE) * weight;
                }
                // An opponent that has no move of the kind begins none.
                let landed = if kind.count == 0 {
                    part(reaches, idle_is_hit)
                } else {
                    landed / WHOLE_KIND
                };
                Outcome {
                    dealt: part(prospect.damage, landed),
                    taken: taken / WHOLE_KIND,
                    open: Self::open_ticks(prospect, landed),
                    hit: landed,
                    ..Outcome::default()
                }
            }
            _ => {
                let kind = &opposition.kinds[commitment.index()];
                let mine = &prospect.mine;
                // Until it has left the ground it is hit as someone doing nothing is; once
                // up, by what reaches up or is made in the air.
                let up_by_then = mine.lands_in.clamp(0, WINDOW);
                let in_the_air = if prospect.reaches_up {
                    ANTI_AIR_LANDS
                } else if prospect.from_the_air {
                    AIR_TO_AIR_LANDS
                } else {
                    0
                };
                // A jump begun before now is up by then too.
                let unseen = opposition.unseen.ticks;
                let caught = (WINDOW - up_by_then) * IDLE_IS_HIT + (up_by_then + unseen) * in_the_air;
                let landed = part(reaches, caught / (WINDOW + unseen));
                let mut taken = 0;
                for (against, weight) in kind.weighed() {
                    let found = exchange(mine, &against.theirs);
                    let places = against.theirs.positions();
                    let odds = if prospect.from_the_air {
                        AIR_TO_AIR_LANDS
                    } else {
                        AIR_HITS_ATTACKING
                    };
                    let hit = (found.they_land_first + found.punished) * odds;
                    taken += against.damage * hit / (places * SURE) * weight;
                }
                Outcome {
                    dealt: part(prospect.damage, landed),
                    taken: part(taken / WHOLE_KIND, SURE - landed),
                    open: Self::open_ticks(prospect, landed),
                    hit: landed,
                    ..Outcome::default()
                }
            }
        }
    }

    /// What an attack comes to against what was seen coming, which lands in `ticks`.
    fn move_against_seen(
        &self,
        opposition: &Opposition,
        prospect: &Prospect,
        commitment: Commitment,
        ticks: i32,
    ) -> Outcome {
        let reaches = prospect.reaches;
        let part = |value: i32, chance: i32| value * chance / SURE;
        let seen = &opposition.seen;
        let mine = &prospect.mine;
        let (landed, they_land) = if commitment == Commitment::Jump {
            // It is in the air for `ticks` more: what reaches up stops it in time, and what
            // is made in the air meets it there.
            let in_time = mine.lands_in <= ticks;
            if prospect.reaches_up && in_time {
                (ANTI_AIR_LANDS, SURE - ANTI_AIR_LANDS)
            } else if prospect.from_the_air {
                (part(reaches, AIR_TO_AIR_LANDS), AIR_TO_AIR_LANDS)
            } else if prospect.fired {
                (0, AIR_HITS_ATTACKING)
            } else {
                (0, part(REACHES_AFTER_STEP, AIR_HITS_ATTACKING))
            }
        } else if mine.lands_in < ticks {
            // Whichever lands first lands, and its player is held by its own move.
            (reaches, SURE - reaches)
        } else {
            (0, SURE)
        };
        // What only hits along the ground goes under whoever has left it by then, and so
        // does what flies along it.
        let along_the_ground = seen.theirs.needs_ground || commitment == Commitment::Ranged;
        let over_it = along_the_ground && prospect.from_the_air && mine.grounded_for < ticks;
        Outcome {
            dealt: part(prospect.damage, landed),
            taken: if over_it { 0 } else { part(seen.damage, they_land) },
            open: Self::open_ticks(prospect, landed),
            hit: landed,
            ..Outcome::default()
        }
    }

    /// What an attack comes to against a move of the opponent's under way, which can first
    /// hit in `ticks` and holds its player until it is free. Where it reaches the player, it
    /// is what was seen coming; where it doesn't, its player is there to hit while it is held,
    /// and an opponent free again by the time the attack lands is one free to do anything.
    fn move_against_under_way(
        &self,
        opposition: &Opposition,
        prospect: &Prospect,
        punished: i32,
        commitment: Commitment,
        ticks: i32,
    ) -> Outcome {
        let theirs = &opposition.seen.theirs;
        let mine = &prospect.mine;
        if theirs.short_by <= mine.advance {
            return self.move_against_seen(opposition, prospect, commitment, ticks);
        }
        if mine.lands_in <= theirs.free_after {
            let reaches = prospect.reaches;
            return Outcome {
                dealt: prospect.damage * reaches / SURE,
                open: Self::open_ticks(prospect, reaches),
                hit: reaches,
                ..Outcome::default()
            };
        }
        self.move_against_free(opposition, prospect, punished, Commitment::Nothing)
    }

    /// Whether `action`, taken by a player `in_the_air` or not, guards against something: holding
    /// back guards as a player stands, or in the air when it is up there, and holding down and
    /// back guards crouching. Which of those stop it is the fight's to say, from how the move is
    /// guarded.
    fn guards_against(action: Action, in_the_air: bool, against: &Against) -> bool {
        match action {
            Action::GuardBack if in_the_air => against.stopped_in_the_air,
            Action::GuardBack => against.stopped_standing,
            Action::GuardLow => against.stopped_crouching,
            _ => false,
        }
    }

    /// How often, in 256ths, what `commitment` hits with catches someone already up on a
    /// jump made as `action`.
    fn catches_in_the_air(action: Action, commitment: Commitment) -> i32 {
        let retreats = action == Action::JumpBack;
        match commitment {
            Commitment::Strike if retreats => GROUND_CATCHES_RETREAT,
            Commitment::Strike => GROUND_CATCHES_JUMP,
            Commitment::Jump if retreats => AIR_HITS_JUMPING / 2,
            Commitment::Jump => AIR_HITS_JUMPING,
            // Jumping back from something that flies only puts it off.
            Commitment::Ranged if retreats => SURE / 2,
            Commitment::Ranged | Commitment::Low | Commitment::Throw => 0,
            Commitment::Nothing | Commitment::Guard => 0,
        }
    }

    /// How `action`, taking its player toward the opponent at `pace`, moves it and when it
    /// can next answer anything. A walk, a wait or a guard is held until the next decision,
    /// and can be left then; a jump, once off the ground, goes where it goes until it is down.
    fn plain_motion(&self, action: Action, pace: i32) -> PlainMotion {
        let held = self.next_decision_in();
        let jumps = matches!(action, Action::JumpForward | Action::JumpBack | Action::JumpUp);
        let already_up = self.situation.me.body.state_type == StateType::Air;
        if jumps && !already_up {
            let jump = &self.my_brief.jump;
            let down_at = jump.take_off_ticks + jump.air_ticks;
            return PlainMotion {
                pace,
                moves_from: jump.take_off_ticks,
                moves_until: down_at,
                answers_from: down_at,
                landing_priced_apart: None,
            }
            .answering_no_sooner_than(held);
        }
        PlainMotion {
            pace,
            moves_from: 0,
            moves_until: held,
            answers_from: held,
            landing_priced_apart: None,
        }
    }

    /// In how many ticks the next decision can be made: nothing is decided sooner than the
    /// level's interval, and nothing is answered before something is decided.
    fn next_decision_in(&self) -> i32 {
        self.difficulty.decision_interval as i32
    }

    /// What a plain action that moves its player as `motion` says comes to against
    /// `response`.
    ///
    /// What a move of the opponent's finds is the player where it has got to by the tick that
    /// move lands on, and standing where the action left it after that. The player is exposed
    /// to it only until it can answer: the move has to be seen, which takes the level's
    /// delay unless it already was, the player has to be able to answer, which a held action
    /// or a jump in the air puts off, and the answer has to be put in. Those are one
    /// timeline: the answer comes on the latest of them, not after them all added up. What
    /// is answered in time is guarded, and costs what a guard lets through.
    fn plain_against(
        &self,
        opposition: &Opposition,
        action: Action,
        motion: PlainMotion,
        response: Response,
    ) -> Outcome {
        let part = |value: i32, chance: i32| value * chance / SURE;
        let guards = matches!(action, Action::GuardBack | Action::GuardLow);
        let jumps = matches!(action, Action::JumpForward | Action::JumpBack | Action::JumpUp);
        let already_up = self.situation.me.body.state_type == StateType::Air;
        let jump = &self.my_brief.jump;
        let delay = self.difficulty.observation_delay as i32;
        let passive = Outcome {
            extra: if guards || action == Action::Wait {
                -PASSIVE_COST
            } else {
                0
            },
            ..Outcome::default()
        };
        // What one move of theirs comes to when it gets to the player `reached` times in
        // 256 before the player can answer it, `on_the_ground` of them before a jump has left
        // the ground, and `answered` times after.
        let met = |against: &Against, commitment: Commitment, reached: i32, on_the_ground: i32, answered: i32| {
            if Self::guards_against(action, already_up, against) {
                let guarded = reached + answered;
                return Outcome {
                    taken: part(against.chip, guarded),
                    extra: part(GUARDED_RIGHT, guarded),
                    ..Outcome::default()
                };
            }
            let hit = if jumps || already_up {
                let odds = match (commitment, action) {
                    // What comes from the air finds whoever walks or waits under it less.
                    _ if jumps => Self::catches_in_the_air(action, commitment),
                    (Commitment::Jump, _) => AIR_HITS_JUMPING,
                    (Commitment::Low | Commitment::Throw, _) => 0,
                    _ => SURE,
                };
                on_the_ground + part(reached - on_the_ground, odds)
            } else if commitment == Commitment::Jump && matches!(action, Action::WalkForward | Action::Wait) {
                part(reached, AIR_HITS_WALKING)
            } else {
                reached
            };
            Outcome {
                taken: part(against.damage, hit) + part(against.chip, answered),
                ..Outcome::default()
            }
        };
        // Against what has been seen begun, which lands in `ticks`: nothing more has to be
        // seen of it.
        let seen_landing = |commitment: Commitment, ticks: i32| {
            let seen = &opposition.seen;
            if jumps {
                // Up before it lands, a jump is over what goes along the ground, for as long
                // as it stays up. What stays where it was put is still there when the jump
                // comes down, as long as it lasts, unless the jump carried the player past it.
                let up_in = if already_up { 0 } else { jump.take_off_ticks };
                let on_the_ground = if ticks > up_in { 0 } else { SURE };
                let down_at = up_in + jump.air_ticks;
                let still_there = seen.stays_put
                    && ticks + seen.theirs.active > down_at
                    && motion.moved_by(down_at) <= seen.past_it_after;
                let landed_again = commitment == Commitment::Ranged && (ticks >= down_at || still_there);
                if landed_again {
                    return met(seen, commitment, SURE, SURE, 0);
                }
                return met(seen, commitment, SURE, on_the_ground, 0);
            }
            if ticks < motion.answers_from + ANSWER_INPUT_TICKS {
                met(seen, commitment, SURE, 0, 0)
            } else {
                met(seen, commitment, 0, 0, SURE)
            }
        };
        match response {
            Response::Begins(Commitment::Nothing | Commitment::Guard) => passive,
            Response::Begins(commitment) => {
                let kind = &opposition.kinds[commitment.index()];
                let timing = PlainTiming {
                    motion,
                    jumps,
                    already_up,
                    take_off_ticks: jump.take_off_ticks,
                    air_ticks: jump.air_ticks,
                    delay,
                };
                let mut sum = Outcome::default();
                for (against, weight) in kind.weighed() {
                    let theirs = &against.theirs;
                    // The starts its landing is priced for, the same for every tick begun on.
                    let priced_apart = motion
                        .landing_priced_apart
                        .map(|span| span.meeting_starts(commitment, theirs.lands_after, theirs.active));
                    // On each place its start may lie, whether it meets the player before he can
                    // answer it, and whether that finds a jump still on the ground
                    // ([`plain_ticks`]).
                    let TickCounts {
                        exposed,
                        on_the_ground,
                        answered,
                    } = timing.count(against, priced_apart);
                    let places = theirs.positions();
                    let share = |ticks: i32| ticks * SURE / places;
                    let one = met(
                        against,
                        commitment,
                        share(exposed),
                        share(on_the_ground),
                        share(answered),
                    );
                    sum.taken += one.taken * weight;
                    sum.extra += one.extra * weight;
                }
                Outcome {
                    taken: sum.taken / WHOLE_KIND,
                    extra: sum.extra / WHOLE_KIND,
                    ..Outcome::default()
                }
            }
            Response::Seen { commitment, ticks } => seen_landing(commitment, ticks),
            Response::UnderWay { commitment, ticks } => {
                // It has begun from where its player stands: it finds the player only where
                // the action has got it to by then.
                if opposition.seen.theirs.short_by > motion.moved_by(ticks) {
                    return passive;
                }
                seen_landing(commitment, ticks)
            }
        }
    }
}

/// How a plain action moves its player, and when it can next answer anything, in ticks from
/// now.
#[derive(Clone, Copy, Debug)]
struct PlainMotion {
    /// How fast it takes the player toward the opponent, in sixteenths of a game unit a tick.
    /// Away is less than 0.
    pace: i32,
    /// From when, and until when, it moves at that pace: where it is then, it stands.
    moves_from: i32,
    moves_until: i32,
    /// The first tick its player can answer anything on.
    answers_from: i32,
    /// While it is weighed as a plain jump whose landing is priced on its own
    /// ([`landing_exposure`]): that landing, whose starts of lows and throws the valuation leaves
    /// out.
    landing_priced_apart: Option<LandingSpan>,
}

impl PlainMotion {
    /// The same, with its player answering nothing before `ticks` from now: what holds it
    /// longer than its motion does, or the next decision.
    fn answering_no_sooner_than(self, ticks: i32) -> Self {
        Self {
            answers_from: self.answers_from.max(ticks),
            ..self
        }
    }

    /// How many game units nearer the opponent it has taken its player by `tick`.
    fn moved_by(&self, tick: i32) -> i32 {
        let moving = tick.clamp(self.moves_from, self.moves_until.max(self.moves_from)) - self.moves_from;
        self.pace * moving / MOTION_FRACTION
    }
}

/// What the opponent does, as a candidate is weighed against it.
#[derive(Clone, Copy)]
enum Response {
    /// It begins this on some tick of the window.
    Begins(Commitment),
    /// It was seen beginning this, which lands in `ticks`.
    Seen { commitment: Commitment, ticks: i32 },
    /// It is in a move of this commitment that can first hit in `ticks`, wherever it reaches.
    UnderWay { commitment: Commitment, ticks: i32 },
}

/// `worths` weighed by `shares`, for something that lands in `lands_in` ticks.
///
/// The shares speak for the window. What lands after it meets an opponent that has had more
/// ticks to begin something: for each tick past the window, as much of the share of
/// "nothing" goes over to the other commitments, in their proportions, as would in a window
/// that long with the same shares, up to one window more.
///
/// What the shares add up to, with and without "nothing", is the same for every candidate
/// of a decision and was got ready with the shares: nothing is divided here by a number
/// only known in the fight.
fn mean(worths: &[i32; Commitment::COUNT], shares: &Shares, lands_in: i32) -> i32 {
    let sum: i32 = worths
        .iter()
        .zip(shares.each)
        .map(|(worth, share)| worth * share as i32)
        .sum();
    let past_the_window = (lands_in - WINDOW).clamp(0, WINDOW);
    if past_the_window == 0 || !shares.has_others() {
        return shares.of_total(sum);
    }
    // Of the share of nothing, the part that begins something in a window as long again.
    let goes_over = shares.nothing_that_begins() * past_the_window / WINDOW;
    let nothing_worth = worths[Commitment::Nothing.index()];
    let others_sum = sum - nothing_worth * shares.nothing();
    shares.of_total(sum - nothing_worth * goes_over + shares.of_others(others_sum) * goes_over)
}

/// What a candidate scores.
struct Scores {
    /// Before any correction, as a player that doesn't learn scores it: what its outcome is
    /// later held against.
    expected: i32,
    /// With what was learned of how its kind of action fares added.
    corrected: i32,
}
