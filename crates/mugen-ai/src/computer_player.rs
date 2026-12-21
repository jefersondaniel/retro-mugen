//! [`ComputerPlayer`]: everything the computer keeps to play one player of a fight.
//!
//! Each tick it is shown a [`Sight`] and answers with the buttons it holds. In between it
//! remembers what each enemy looked like on the last ticks, so as to read it late; decides
//! what to do against the one its player faces; carries the decision out with buttons
//! against the enemy it was made against, checking that the move came out; and learns how
//! its actions fare against each enemy when its [`Policy`] says so. What it keeps of an
//! enemy it keeps under that enemy's name, whichever one it faces
//! ([`EnemyRecord`](crate::EnemyRecord)).
//!
//! It decides while its player can do something. While it is being hit, lying down or held,
//! and until control is back, nothing it could decide would change anything: it only chooses
//! what to do when control comes back, and holds that, as often as its level has something
//! in mind by then; when it has nothing, it decides once it is back as it does at any time. A reflex presses its character's way out of a fall when it is in one
//! ([`FallRecovery`](crate::FallRecovery)), as often as its level does, and less often for
//! a player that learns while getting out of its falls costs it more than staying down
//! ([`FallCosts`](crate::FallCosts)).
//!
//! It knows its own body on the tick it changes, and chooses nothing because of what
//! happened there without its buttons asking, its move touching, being hit, a hit knocking
//! it off its feet, until its level could have taken that in
//! ([`OwnEvents`](crate::OwnEvents)): a move that follows one that touched is weighed that
//! much after the contact, what to get up with that much after the hit, a recovery pressed
//! that much after the first hit of the spell it fell in, and what to do once free no
//! sooner. A move its contact cut short is, as far as it can know, still under way until
//! then, or until it would have been over had it touched nothing, whichever comes first.
//! Meanwhile it goes on holding what it held, and nothing is ever held back that it had
//! chosen before.
//!
//! All of it is plain values with no pointer anywhere: a copy of a computer player is the same
//! player, which is what lets a fight be saved, restored and played again to the same end. Its
//! random numbers are its own, so what it draws never moves the fight's.

use mugen_characters::{AttackKind, EnemyFacts, FightFacts, MoveCatalog, MoveProfile, RecoveryWay, MOST_ENEMIES};
use mugen_expressions::{MoveType, StateType};
use mugen_input::ButtonSet;
use mugen_random::Random;

use crate::caution::is_idle_option;
use crate::character_brief::NO_BRIEF;
use crate::commitment::{begun_staying_up, commitment_begun};
use crate::contact::{GivenContact, RetrySpan, TouchedBy};
use crate::delayed_sights::DelayedHazards;
use crate::enemy_record::EnemyRecord;
use crate::execution::{Footing, Progress};
use crate::experience::level_shown;
use crate::fall_costs::{FallCosts, FallCostsNote, Ways};
use crate::fall_recovery::{FallRecovery, FallStep, Recovered};
use crate::held_changes::HeldChanges;
use crate::held_directions::HeldDirections;
use crate::landing_rates::{
    take_off_bound, LandingOutcome, LandingRates, LandingToFollow, OwnLandingTick, PendingLanding,
};
use crate::life_scale::thousandths_of;
use crate::lost_moves::hold_off_lost_moves;
use crate::move_reading::read_body_move;
use crate::move_watch::{MoveWatching, StrikesRead};
use crate::other_outcomes::{OtherOutcomes, RestedMoves};
use crate::own_attempts::{AttemptEnd, AttemptOutcome, AttemptedAttack, OwnAttempts, ATTEMPTS_FOLLOWED};
use crate::own_events::{OwnEvents, Soonest};
use crate::own_ticks::OwnTick;
use crate::planner::measured_jump_ins::{standing_body, StandingBody};
use crate::planner::{CautionNote, Decision, NothingEngaging, PickedInstead, Planner, Slip, MOST_CANDIDATES, SURE};
use crate::recent_starts::{AttackStart, RecentStarts, RestRule, Rested};
use crate::situation::{is_on_the_back_foot, soonest_hazard, BodySeen, HazardSeen, Threat, TickReading};
use crate::unseen::unseen_of;
use crate::willingness::Willingness;
use crate::{
    approach_destination, is_guarding, Action, ActionValues, ApproachPlan, ApproachSight, ApproachTick, BodySight,
    BriefedCatalog, CautionAllowance, CautionCharge, CharacterBrief, CharacterBriefs, Commitment, CommitmentsSeen,
    DecisionNote, Difficulty, Distribution, EnemyIdentity, EnemySight, Execution, ExpectedInputs, ExpectedMoves,
    FinishingEpisode, FollowUps, HazardIdentity, HitLanded, JumpBrief, LifeScale, Motion, MoveExperience,
    MoveExperiences, OpponentHabits, OpponentSight, OutcomeNote, OutcomeParts, OwnSight, Plan, PlayerNotes,
    Preparation, ReadLate, ReadingAhead, SeenWindow, SideLife, Sight, Situation, Spot, Surroundings, TacticalContext,
    Watched, WatchedMoves, WatchedOf, WayVerdicts, WeighedCandidate, WeighedDecision, ENEMIES_SEEN, HAZARDS_SEEN,
    MOST_POWER_SEEN, MOST_WEIGHED_SHOWN,
};

/// The most bytes that may be kept to play one root player: the computer player and the seat
/// a fight gives it, all told. A fight that can be rolled back copies every computer player
/// with each save, several times a second on the slowest targets, so what one keeps is held
/// to 24 KiB whatever it comes to learn: the sights, the habits, the outcomes and everything
/// kept of each enemy share this one budget. The number isn't held by itself: what holds it
/// is what copying four players of this size costs a save on the slowest device, as the
/// fight benchmark measures it, and it moves only with that measurement.
pub const STATE_BUDGET_BYTES: usize = 24 * 1024;

/// The opponent counts as near within this much more than the reach of the player's quick
/// attacks, in game units.
const NEAR_MARGIN: i32 = 24;
/// For this many ticks after the opponent was seen committing to something, it "just made a
/// move".
const AFTER_THEIR_MOVE_TICKS: u32 = 45;
/// How many cancels count as too many for any more: what is weighed for getting up follows no
/// move, whatever state its player is in meanwhile.
const NO_MORE_CANCELS: u8 = u8::MAX;
/// What is added to a seed so that 0, which the generator can't start from, never is one.
const SEED_OFFSET: i32 = 0x02f6_e2b1;
/// The longest a choice kept for getting up goes unweighed while nothing that could change it
/// happens: what it is weighed on besides (where the enemy is, what it does without starting
/// anything) is never older than this. As long as the easiest level holds a plain action (28
/// ticks), a little more than that.
pub(crate) const WAKE_UP_KEPT_TICKS: u32 = 30;

/// Whether a computer player learns during a fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Policy {
    /// It plans with its moves and what it sees, and goes by what fights are generally like.
    /// It learns nothing about who it fights.
    StateAware,
    /// The same, and it learns what this opponent does and how its own actions fare against
    /// it.
    #[default]
    Adaptive,
}

impl Policy {
    pub const fn learns(self) -> bool {
        matches!(self, Self::Adaptive)
    }
}

/// What a computer player has done, for whoever checks what it does and that learning acts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayerCounters {
    /// The decisions it acted on. A cancel weighed and not taken isn't one.
    pub decisions: u32,
    /// Decisions whose best candidate isn't the one a player that doesn't learn ranks first.
    pub decisions_changed_by_learning: u32,
    /// Decisions where the level picked a runner-up.
    pub runners_up_picked: u32,
    /// Motions the level's hands got wrong on purpose, pressing only their last frame's
    /// buttons or holding its directions, or, for a move that was to follow another in a
    /// string, ended the string at.
    pub slips: u32,
    pub moves_tried: u32,
    pub moves_entered: u32,
    pub cancels_tried: u32,
    pub cancels_entered: u32,
    /// Outcomes summed up and learned from.
    pub outcomes: u32,
    /// Cells its decisions worked out, a candidate against something the opponent may do,
    /// and those of them that stood on a stand-in for a move, of either side, that wasn't
    /// measured.
    pub cells_weighed: u32,
    pub cells_unmeasured: u32,
    /// Attacks whose state was entered: what [`RecentStarts`] counted.
    pub attacks_started: u32,
    /// Decisions at which an attack rested for its own starts, at which everything fired
    /// rested, and at which every attack did because as many starts counted as are remembered.
    pub decisions_with_a_rest: u32,
    pub decisions_ranged_rested: u32,
    pub decisions_all_rested: u32,
    /// Of its decisions, those made while its player could do something, and those made
    /// while it could do nothing ([`OwnSight::is_helpless`](crate::OwnSight::is_helpless)):
    /// being hit, lying down or thrown. The two add up to `decisions`.
    pub decisions_free: u32,
    pub decisions_helpless: u32,
    /// The times the body the fight has its player facing became another one while it was
    /// acting. Whoever shows it its enemies counts them here: the player itself is told of
    /// no slots.
    pub opponent_changes: u32,
    /// The ticks it was acting on which there was an enemy to face and, read as late as its
    /// level reads, it saw nobody: what it keeps of that enemy had not been filled yet, as
    /// when someone new walks in. Turning to an enemy it was already shown leaves none.
    pub ticks_seeing_nobody: u32,
    /// The actions whose outcome was given up, because the enemy they were chosen against
    /// left the fight before they were over: none of them is among `outcomes`.
    pub outcomes_given_up: u32,
    /// The falls its player was seen in that its character has a way out of, those of them
    /// it pressed its recovery in, and those its player was then seen out of in the state of
    /// recovering near the ground and in the air. A fall it didn't press in, or pressed in
    /// too late, or that couldn't be recovered from, is in none of the last three. A fall
    /// is counted each time its player goes into the falling state: hit again on the way
    /// down and falling anew, it is in another fall, which whoever counts knock-downs from
    /// outside counts as the same one; and a player put on the floor by other states than
    /// the falling one was in no fall counted here.
    pub falls_with_a_way_out: u32,
    pub recoveries_tried: u32,
    pub ground_recoveries: u32,
    pub air_recoveries: u32,
    /// Of its decisions, those that were a choice for getting up: made on the tick its player
    /// was seen free, out of a spell it had chosen something for (or counted as it stood
    /// when its player was hit again before that).
    pub wake_up_choices: u32,
    /// What the moves it pressed as cancels took off the enemy they were chosen against, in thousandths
    /// of a life bar: counted while a move that follows another runs.
    pub cancels_dealt: u32,
    /// Of the moves it set about as cancels (`cancels_tried`), those chosen once the contact of
    /// the move before was known, and those said with the plan before that move touched,
    /// whose buttons went in on schedule. What became of the latter: those whose state was
    /// entered, apart those that then touched and took no more than a guard lets through,
    /// and those whose buttons led nowhere. One whose window was given up is in none.
    pub cancels_confirmed: u32,
    pub cancels_precommitted: u32,
    pub follow_ups_came_out: u32,
    pub follow_ups_guarded: u32,
    pub follow_ups_never_came_out: u32,
    /// How soon a choice followed something that happened to its own body without its
    /// buttons asking for it, in ticks, at the soonest ([`OwnEvents`]): a cancel weighed after
    /// its move touched, and anything chosen after a contact that left its move over sooner
    /// than it would have been had it touched nothing; anything weighed, for now or for
    /// getting up, after the oldest interruption it answers; and the first press of a recovery
    /// after the spell that led to the fall began.
    pub soonest_cancel_after_contact: Soonest,
    pub soonest_choice_after_interruption: Soonest,
    pub soonest_recovery_after_spell: Soonest,
    /// The attacks it began with a guess of their touching that were seen through: to a
    /// touch, hit or guarded, or to a miss; and those cut short, which teach nothing of
    /// touching. Of the first two, those that hit by what they fired.
    pub attempts_touched: u32,
    pub attempts_missed: u32,
    pub attempts_cut_short: u32,
    pub fired_seen_through: u32,
    /// Of its free decisions, those at which a response was needed now: something seen
    /// coming, or the guard of coming in on an enemy that fires. Nothing limited them.
    pub responses_needed_now: u32,
    /// Ticks charged to its allowance for caution ([`CautionAllowance`]): free, holding an
    /// idle option chosen with no response needed now in a spell it thought of attacking.
    /// And ticks held so in a spell it didn't think of attacking: the level's hesitation,
    /// never charged.
    pub caution_ticks: u32,
    pub hesitation_ticks: u32,
    /// Ticks held so from a decision made with the allowance spent that weighed idle options
    /// because nothing engaging was left: forced, never charged.
    pub relief_ticks: u32,
    /// Free decisions made with the allowance spent, no response needed now and thinking
    /// of attacking; of those, the ones at which an idle option left out would have been
    /// picked, by what was picked instead: an attack, walking in, something else. The three
    /// add up to the picks it changed.
    pub decisions_caution_spent: u32,
    pub picked_instead_attack: u32,
    pub picked_instead_walking_in: u32,
    pub picked_instead_other: u32,
    /// Of the decisions made with the allowance spent, those at which idle options were
    /// weighed after all, as nothing engaging was left to do ([`NothingEngaging`]): within
    /// reach with every attack resting or unaffordable; out of reach with no way nearer; in
    /// a mode that offers an attack with nothing else left; in one that offers none with no
    /// way toward the opponent and no way out.
    ///
    /// [`NothingEngaging`]: crate::planner::NothingEngaging
    pub nothing_engaging_within_reach: u32,
    pub nothing_engaging_no_way_nearer: u32,
    pub nothing_engaging_mode_leaves_nothing: u32,
    pub nothing_engaging_mode_without_way_out: u32,
    /// The finishing windows it saw the enemy it faced held in ([`SeenWindow`]); the decisions
    /// that chose a finisher measured for the window seen; of those, the ones whose state was
    /// entered, and the ones that weren't, its hands slipping or its buttons leading elsewhere;
    /// and the windows it stopped seeing with no finisher entered in them or awaited.
    pub windows_seen: u32,
    pub finishers_attempted: u32,
    pub finishers_entered: u32,
    pub finishers_fumbled: u32,
    pub windows_ran_out: u32,
}

/// What an action is coming to, from when it was chosen until it is over.
///
/// It belongs to the enemy the action was chosen against, and stays that enemy's whichever
/// one its player is turned to meanwhile: every enemy is shown on every tick, so what the
/// action takes off its own enemy is counted while another is faced, and what it takes off
/// anyone else never is. It is given up only when its enemy leaves the fight, as a member of
/// a team in turns does: nothing is summed up then and nothing is learned from it, since
/// what comes next would be another enemy's, and summing it up as it stands would hold an
/// action that was cut short against what it was expected to come to whole. A window is
/// never handed to the enemy that comes next.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct OutcomeWindow {
    open: bool,
    /// The enemy that was shown when the action was chosen.
    against: EnemyIdentity,
    kind: u8,
    context: TacticalContext,
    expected: i32,
    /// The move, when the action is one and its state was entered.
    entered_move: Option<u16>,
    /// The move, when the action is one whose buttons didn't fail to lead to its state, and
    /// what setting about it was expected to come to before what it came to earlier in this
    /// fight was counted in.
    judged_move: Option<u16>,
    expected_as_measured: i32,
    /// In thousandths of a life bar.
    dealt: i32,
    taken: i32,
    /// Ticks spent in a move that had touched nothing.
    open_ticks: i32,
    touched: bool,
    /// What had been dealt when the move that runs now was entered, and whether that move
    /// has touched: the moves of a string are told apart within the one window of their plan.
    dealt_before: i32,
    move_touched: bool,
    /// The move that runs now is one said with the plan to follow another: what a guard lets
    /// through of it, in thousandths of a life bar, which tells a guarded one from one that
    /// hit.
    follow_up_chip: Option<i32>,
    power_at_start: i32,
    space_at_start: i32,
    /// The action is over and what it led to isn't: its player is still being hit, or held
    /// in a guard. What that takes is the action's, and nothing decided meanwhile has a
    /// window of its own.
    outlived: bool,
    /// What it would have been expected to come to had its move been sure to touch, and sure
    /// to miss, and what was seen of that: what it came to is held against what was expected
    /// of it as it went.
    given_contact: GivenContact,
    contact: ContactSeen,
    /// The action is a finisher set about in a finishing window it saw. What it came to is
    /// learned of nothing: it was priced as the round's end, which no ordinary action or move
    /// is, and what it takes, the opponent's last points or nothing before the round ends, says
    /// nothing of how that kind of action or that move fares elsewhere.
    finishing: bool,
}

/// What was seen of whether the move an action set about touched.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum ContactSeen {
    /// Nothing was guessed of it: a plain action, a move that hits nothing, or one whose
    /// buttons led nowhere.
    #[default]
    NotGuessed,
    /// It is still being followed: what it fired is still out.
    Awaited,
    Touched,
    Missed,
    /// It was hit before its chance was over, or fired nothing: what it came to is held
    /// against what was expected of it whole.
    CutShort,
}

/// What a tick comes to with one enemy: what is made of it, the situation that is, and which
/// enemy it is with. Nobody, for the tick of a player with no one to face.
#[derive(Clone, Copy)]
struct Read<'a> {
    situation: Situation,
    context: TacticalContext,
    against: EnemyIdentity,
    /// The body that enemy stands ready in, as its own rehearsal kept it: what a jump-in is
    /// reckoned against once someone lying down is up.
    their_stand: Option<StandingBody>,
    /// What is known beforehand of its own character and of that enemy's, as the briefs lent
    /// for the tick say: the enemy's is that of the record weighed against, none for a record
    /// of no one met.
    my_brief: &'a CharacterBrief,
    their_brief: &'a CharacterBrief,
}

/// What a tick comes to with every enemy, each where its record is kept, and with the one
/// its player faces.
#[derive(Clone, Copy)]
struct Reads<'a> {
    by_place: [Option<Read<'a>>; ENEMIES_SEEN],
    faced: Faced<'a>,
}

/// Which read is of the enemy its player faces: one of those kept by place, where it has a
/// record, so that nothing is copied, or one of no one.
// Kept by value, as the tick's reads are: boxing the read of no one would allocate on a tick.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy)]
enum Faced<'a> {
    Recorded(usize),
    Nobody(Read<'a>),
}

impl<'a> Reads<'a> {
    /// What the tick comes to with the enemy its player faces.
    fn faced(&self) -> &Read<'a> {
        match &self.faced {
            Faced::Recorded(place) => self.by_place[*place]
                .as_ref()
                .expect("a read of the enemy faced, where it has a record"),
            Faced::Nobody(read) => read,
        }
    }

    /// What the tick comes to with the enemy whose record is at `place`, and with the one
    /// faced when there is no such record.
    fn at(&self, place: Option<usize>) -> &Read<'a> {
        place
            .and_then(|place| self.by_place[place].as_ref())
            .unwrap_or_else(|| self.faced())
    }
}

/// What a tick reads of one enemy before anything is weighed: the part of its situation a
/// tick that carries out what is under way goes by ([`TickReading`]), with the tactical
/// context and which enemy it is with. Most ticks weigh nothing; one that does reads the
/// whole situation from the same sights ([`ComputerPlayer::read_whole`]).
#[derive(Clone, Copy)]
struct Glance<'a> {
    reading: TickReading,
    context: TacticalContext,
    against: EnemyIdentity,
    my_brief: &'a CharacterBrief,
    their_brief: &'a CharacterBrief,
    /// The body it was seen in, as late as it is read: how long it stays held is learned
    /// from it once the tick has weighed what it weighs ([`ComputerPlayer::learn_holds`]).
    seen_body: Option<BodySight>,
    /// The whole situation read as the glance was, which reading it whole later comes to.
    #[cfg(debug_assertions)]
    whole: Situation,
}

/// What a tick reads of every enemy before anything is weighed, each where its record is
/// kept, and of the one its player faces, with what the whole situations read from them
/// would hold of the rest.
#[derive(Clone, Copy)]
struct Glances<'a> {
    by_place: [Option<Glance<'a>>; ENEMIES_SEEN],
    /// Where the glance at the enemy its player faces is kept: none when it faces no one it
    /// keeps a record of, and `nobody` is that glance.
    faced: Option<usize>,
    nobody: Option<Glance<'a>>,
    /// What the other side's bars come to, each as late as it was read.
    their_side: SideLife,
    /// Whether its own move's contact is there to choose by, and the mode its player is taken
    /// to be in: as each situation of the tick holds them of its own player.
    contact_known: bool,
    mode: Option<u8>,
    /// Whether a finishing window was looked for, and the brief each record is weighed with,
    /// by its place.
    window_looked_for: bool,
    briefs: [&'a CharacterBrief; ENEMIES_SEEN],
    /// How late it sees, and whether the round is being fought: how long an enemy stays held
    /// is learned from the sights of the round fought.
    delay: usize,
    acting: bool,
}

/// The whole reads of a tick, read from what it glanced at once something first asks for
/// them ([`ComputerPlayer::read_whole`]), and only then.
struct WholeReads<'l, 's, 'a> {
    glances: &'l Glances<'a>,
    lent: &'l Lent<'s, 'a>,
    reads: Option<Reads<'a>>,
}

impl<'l, 's, 'a> WholeReads<'l, 's, 'a> {
    fn of(glances: &'l Glances<'a>, lent: &'l Lent<'s, 'a>) -> Self {
        Self {
            glances,
            lent,
            reads: None,
        }
    }

    /// The whole reads, which `player` reads now unless it read them already.
    fn get(&mut self, player: &ComputerPlayer) -> &Reads<'a> {
        let Self { glances, lent, reads } = self;
        reads.get_or_insert_with(|| player.read_whole(glances, lent.sight, lent.mine, lent.theirs))
    }
}

/// What a tick is shown and lent: what the whole situations are read from where something
/// is weighed.
#[derive(Clone, Copy)]
struct Lent<'s, 'a> {
    sight: &'s Sight,
    mine: BriefedCatalog<'a>,
    theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
}

impl<'a> Glances<'a> {
    /// The glance at the enemy its player faces.
    fn faced(&self) -> &Glance<'a> {
        let faced = self.faced.and_then(|place| self.by_place[place].as_ref());
        faced
            .or(self.nobody.as_ref())
            .expect("a glance at the enemy faced, or at no one")
    }

    /// The glance at the enemy whose record is at `place`, and at the one faced when there is
    /// no such record.
    fn at(&self, place: Option<usize>) -> &Glance<'a> {
        place
            .and_then(|place| self.by_place[place].as_ref())
            .unwrap_or_else(|| self.faced())
    }

    /// What the hands go by on this tick with the enemy of `glance`, its own player being as
    /// `me` shows it.
    fn footing<'s>(&self, glance: &Glance, me: &'s OwnSight) -> Footing<'s> {
        Footing {
            me,
            mode: self.mode,
            facing_opponent: glance.reading.facing_opponent,
            gap: glance.reading.gap,
            their_bottom_up: glance.reading.their_bottom_up,
        }
    }
}

/// What a decision set about, once the hands had slipped when they did: what its outcome is
/// held against. A slip is set about as what its last frame is taken for
/// ([`Slip`](crate::planner::Slip)).
#[derive(Clone, Copy)]
struct SetAbout {
    plan: Plan,
    kind: u8,
    given_contact: GivenContact,
}

impl SetAbout {
    /// What `decision` sets about when hands don't slip.
    fn of(decision: &Decision) -> Self {
        Self {
            plan: decision.plan,
            kind: decision.kind,
            given_contact: decision.given_contact,
        }
    }
}

/// What was chosen for when control comes back, and where its player was taken to be by
/// then: in the air, for one that was being hit there, and on its feet otherwise. A player
/// that comes back somewhere else, landed out of the air or knocked up off the ground, isn't
/// where the choice was weighed for: buttons meant for a move on the ground are another move
/// in the air.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct WakeUpChoice {
    decision: Decision,
    in_the_air: bool,
    /// The enemy it was weighed against.
    against: EnemyIdentity,
    /// The tick it was weighed on: a hit that reached its player since isn't in it, nor a start
    /// of its enemy's read since.
    weighed_at: u32,
    /// Whether its enemy was read in the air, and something flying read coming at its player,
    /// when it was weighed: its landing, and a shot arriving, aren't in it.
    they_were_in_the_air: bool,
    shot_was_coming: bool,
    /// The name of what was read coming soonest when it was weighed: another arriving after
    /// that one is gone isn't in it.
    shot_weighed: HazardIdentity,
    /// Whether its player was getting up when it was weighed: from then on, how long until
    /// control is back is the getting up's own, and a choice weighed before isn't for it.
    weighed_rising: bool,
}

impl WakeUpChoice {
    /// Whether `me` is where it was weighed for and `faced` is still the enemy it was weighed
    /// against: only then is the decision made when control is back one for getting up.
    fn fits(self, me: &OwnSight, faced: EnemyIdentity) -> bool {
        let in_the_air = me.body.state_type == StateType::Air;
        in_the_air == self.in_the_air && self.against == faced
    }
}

/// How long the move under way would last had it touched nothing, as its catalog told before
/// anything touched, and from when. A contact can end a move, or give its player control,
/// sooner than that: until the contact is there to choose by, its player can't tell that
/// from the move going on, and no choice is made before the tick it would have been over.
///
/// Only a length told beforehand says that: where the catalog doesn't tell, nothing is
/// held for the contact. And a move made in the air is over once its player lands, which is
/// its own doing whatever touched, and sooner the lower it was made: once landed, nothing is
/// held for the contact either.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct MoveSpan {
    /// The ticks its catalog says the move's state lasts, told when it was set about: what
    /// its state was seen to last in a rehearsal, or what its files say. `None` where the
    /// catalog doesn't tell, and for anything that isn't a move.
    told: Option<u16>,
    /// The tick before the first one its state was seen on. 0 until it is seen entered.
    began_at: u32,
    /// The tick its player would be seen free on had it touched nothing. 0 where the catalog
    /// doesn't tell, and until the move is seen entered.
    untouched_end: u32,
    /// Its player was in the air when the move was seen entered.
    in_the_air: bool,
}

impl MoveSpan {
    /// The span of `action`, as `mine` tells it before it is set about.
    fn told_of(action: Action, mine: &MoveCatalog) -> Self {
        let Action::Move(index) = action else {
            return Self::default();
        };
        let told = mine
            .moves()
            .get(index as usize)
            .and_then(|profile| mine.attack_of(profile))
            .filter(|attack| attack.known.duration)
            .map(|attack| attack.duration.clamp(0, u16::MAX as i32) as u16);
        Self {
            told,
            ..Self::default()
        }
    }

    /// The move's state was seen entered on `tick`, in `body`. A state whose time is its
    /// length on the tick after it is seen is seen free on that tick.
    fn entered(&mut self, tick: u32, body: &BodySight) {
        self.began_at = tick.saturating_sub(body.state_time as u32);
        self.untouched_end = self
            .told
            .map_or(0, |told| self.began_at.saturating_add(told as u32 + 1));
        self.in_the_air = body.state_type == StateType::Air;
    }

    /// Whether, on `tick` and with its player's body `body`, the move would still be under way
    /// had it touched nothing: its told length isn't over, and it wasn't made in the air and
    /// landed since.
    fn would_go_on(&self, tick: u32, body: &BodySight) -> bool {
        let landed = self.in_the_air && body.state_type != StateType::Air;
        tick < self.untouched_end && !landed
    }

    fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.told.map_or(0, |told| told as u32 + 1));
        fold(self.began_at);
        fold(self.untouched_end << 1 | self.in_the_air as u32);
    }
}

/// Everything the computer keeps to play one player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ComputerPlayer {
    policy: Policy,
    level: u8,
    /// How many ticks it has been shown.
    tick: u32,
    random: Random,
    /// What it keeps of each enemy, under the enemy's name: every enemy shown has one, on
    /// every tick, whichever its player faces.
    enemies: [EnemyRecord; ENEMIES_SEEN],
    /// The take-off whose landing is being followed, and the record of the enemy it was chosen
    /// against, where what it comes to is counted.
    landing_pending: PendingLanding,
    /// What else could hit on the last ticks: one history for all its enemies, since a shot
    /// in flight is its side's whoever its player faces. It takes something in on every
    /// tick the bodies do, and is read by the tick a body was seen on.
    hazards: DelayedHazards,
    /// What follows each enemy's moves as they are seen, into each one's record: its own
    /// player's last ticks to hold them against, and what flies that it follows. Nothing
    /// decides by it yet.
    moves_watched: MoveWatching,
    /// Which enemy its player faced on the last tick.
    faced: EnemyIdentity,
    /// Which moves the enemy faced is expected to begin each kind of attack with: worked out
    /// on the ticks something it goes by changes, and read by decisions against that enemy.
    expected: ExpectedMoves,
    /// The moves the other enemy was expected to begin each kind with, when it was last faced:
    /// put back, not worked out again, when it is faced once more and nothing they go by
    /// changed meanwhile, the kind of an attack of that enemy seen to fire among it
    /// ([`ExpectedMoves::are_still_of`]), which is what working them out again comes to. Kept
    /// for the turns between two enemies, and for no decision: never folded, since what is
    /// folded is what is expected of the enemy faced, and what is put back is what would be
    /// worked out. Let go of whenever a record is dropped or made.
    expected_aside: ExpectedMoves,
    /// What its own moves turned out to do, which is its character's to know whoever it
    /// fights: kept once, for all its enemies.
    experiences: MoveExperiences,
    /// The attacks it began that are followed until they touch, miss or are cut short.
    attempts: OwnAttempts,
    /// When its next decision weighs the moves found to touch least higher, once.
    retry: RetrySpan,
    /// The digest of its own character's catalog, whose brief is lent with it on each tick:
    /// how another character taking its player's place is noticed.
    my_digest: u64,
    execution: Execution,
    /// The enemy what is under way was chosen against. It is carried out against that
    /// enemy's body wherever its player is turned meanwhile, and given up when that enemy
    /// leaves the fight: a plan is never turned on another body than the one it was made
    /// for.
    plan_against: EnemyIdentity,
    window: OutcomeWindow,
    /// The reflex that presses its character's way out of a fall, and what getting out of
    /// its falls has cost it against staying down, which a player that learns goes by.
    fall: FallRecovery,
    fall_costs: FallCosts,
    /// The ways out of a fall its character's catalog had on the last tick that its fight lets
    /// it press for: said again by the catalog on every tick, and in no checksum.
    ways: Ways,
    /// What each of its character's ways comes to in this fight, as its player sees it: the one
    /// verdict every route to a press asks, worked out when what it goes by changes.
    verdicts: WayVerdicts,
    /// What it has chosen to do when control comes back, weighed while its player could do
    /// nothing: a guard, a jump or a walk is held from then on, so that it is under way on the
    /// tick control returns, which is fought before it is seen; a move is not. What is set
    /// about is weighed again once its player is seen free. And for how many ticks it has been
    /// kept since it was last weighed.
    wake_up: Option<WakeUpChoice>,
    /// Its player could do nothing on the last tick.
    down: bool,
    /// Nothing is being chosen for this spell of being able to do nothing: it was drawn so
    /// when the spell began, as often as its level comes back with nothing in mind.
    unprepared: bool,
    /// The plain action it was holding when it was last interrupted: with nothing chosen it
    /// goes on holding that, a guard through the guard's recovery, until its next decision.
    /// Waiting, which holds nothing, when it was in a move or a jump: neither is begun again.
    held_before: Action,
    /// Its player can do nothing and is no longer being hit: it is getting up, or held and
    /// not hit yet. The window open is then the one of what it has chosen for getting up.
    rising: bool,
    cancels_made: u8,
    /// Whether a cancel was already weighed for the contact the player's move made.
    cancel_weighed: bool,
    /// How long the move under way would last had it touched nothing.
    move_span: MoveSpan,
    rotation: u16,
    /// The attacks it started lately, which is what makes one rest, and what the plan under
    /// way counts as once its state is entered: said by the decision, which knew the mode
    /// its player was in.
    recent_starts: RecentStarts,
    starting: Option<AttackStart>,
    /// The move whose buttons are being pressed and of which nothing was seen to come yet,
    /// by its place in the catalog: an attack, a dash, a change of mode alike.
    awaited: Option<u16>,
    /// What its moves' buttons were seen to come out as instead, in this fight.
    other_outcomes: OtherOutcomes,
    /// The directions its hands held lately, which a press is read after.
    held_directions: HeldDirections,
    /// Every change of what its hands held lately, buttons and directions, press and release:
    /// what a press is read after by the commands of the moves that rest.
    held_changes: HeldChanges,
    /// When its move last touched and when it was last interrupted: what happened to its
    /// own body is there to choose by only some ticks after.
    own_events: OwnEvents,
    /// The state its own player was last seen in and for how long, which is how going into
    /// another, or into the same again, is told.
    own_state: i32,
    own_state_time: u16,
    /// How many starts an attack is allowed. Every game plays by [`RestRule::FAIR`].
    rest_rule: RestRule,
    /// Whether it thinks of attacking and of defending during the spell under way.
    willingness: Willingness,
    /// Coming in on an enemy that keeps firing from out of reach, when it holds to that.
    approach: ApproachPlan,
    /// The caution chosen with nothing needed now over the last fought ticks, and what the
    /// ticks of the plan under way are charged to.
    caution: CautionAllowance,
    caution_charge: CautionCharge,
    /// For whoever measures the planner: the place, best first, of the candidate its next
    /// decision starts instead of its own pick. No game sets it, and it is in no checksum.
    start_instead: Option<u8>,
    /// For whoever measures what modes are worth: it plays as if its character had none. No
    /// game sets it.
    ignores_modes: bool,
    pub counters: PlayerCounters,
    /// What became of the finishing window it sees, for its counters. Nothing it decides
    /// reads it, and it is in no checksum.
    finishing: FinishingEpisode,
    /// Its last decision and its last outcome, for whoever keeps a record. Nothing it
    /// decides reads them.
    notes: PlayerNotes,
}

impl ComputerPlayer {
    /// A computer player at `level`, whose random numbers start from `seed`.
    pub fn new(level: i32, policy: Policy, seed: i32) -> Self {
        Self {
            policy,
            level: Difficulty::of_level(level).level,
            tick: 0,
            random: Random::new(seed.wrapping_add(SEED_OFFSET).max(1)),
            landing_pending: PendingLanding::default(),
            enemies: [EnemyRecord::default(); ENEMIES_SEEN],
            hazards: DelayedHazards::default(),
            moves_watched: MoveWatching::default(),
            faced: EnemyIdentity::NOBODY,
            expected: ExpectedMoves::default(),
            expected_aside: ExpectedMoves::default(),
            experiences: MoveExperiences::default(),
            attempts: OwnAttempts::default(),
            retry: RetrySpan::default(),
            my_digest: 0,
            execution: Execution::default(),
            plan_against: EnemyIdentity::NOBODY,
            window: OutcomeWindow::default(),
            fall: FallRecovery::default(),
            fall_costs: FallCosts::default(),
            ways: Ways::default(),
            verdicts: WayVerdicts::NONE,
            wake_up: None,
            down: false,
            unprepared: false,
            held_before: Action::Wait,
            rising: false,
            cancels_made: 0,
            cancel_weighed: false,
            move_span: MoveSpan::default(),
            rotation: 0,
            recent_starts: RecentStarts::default(),
            starting: None,
            awaited: None,
            other_outcomes: OtherOutcomes::default(),
            held_directions: HeldDirections::NONE,
            held_changes: HeldChanges::NONE,
            own_events: OwnEvents::default(),
            own_state: 0,
            own_state_time: 0,
            rest_rule: RestRule::FAIR,
            willingness: Willingness::WHOLE,
            approach: ApproachPlan::default(),
            caution: CautionAllowance::default(),
            caution_charge: CautionCharge::Nothing,
            start_instead: None,
            ignores_modes: false,
            counters: PlayerCounters::default(),
            finishing: FinishingEpisode::default(),
            notes: PlayerNotes::default(),
        }
    }

    /// Its last decision and what its last finished action came to: new whenever
    /// [`PlayerCounters::decisions`] or [`PlayerCounters::outcomes`] goes up.
    pub fn notes(&self) -> PlayerNotes {
        self.notes
    }

    /// Whether it holds to coming in on an enemy that keeps firing, and what last changed of
    /// that: for whoever keeps a record.
    pub fn approach_plan(&self) -> &ApproachPlan {
        &self.approach
    }

    pub fn level(&self) -> i32 {
        self.level as i32
    }

    /// Changes the level it plays at, from the next decision on. `briefs` are those of the
    /// fight's characters, which its enemies' are among.
    pub fn set_level(&mut self, level: i32, briefs: &CharacterBriefs) {
        let level = Difficulty::of_level(level).level;
        if level == self.level {
            return;
        }
        self.level = level;
        // What was learned weighs as the level says. An enemy that wasn't shown yet has no
        // shares to get ready.
        for record in self.enemies.iter_mut().filter(|record| record.met) {
            let theirs = briefs
                .with_digest(record.digest)
                .expect("a brief prepared for each of the fight's characters");
            record.ready_all_shares(theirs, level);
        }
    }

    /// How likely it takes each commitment to be of the enemy it faces in `context`, in
    /// 4096ths.
    pub fn their_shares(&self, context: TacticalContext) -> Distribution {
        self.record_faced().shares[context.index()].each
    }

    /// How likely it takes each commitment to be of `enemy` in `context`, when it keeps a
    /// record of that enemy.
    pub fn shares_of(&self, enemy: EnemyIdentity, context: TacticalContext) -> Option<Distribution> {
        Some(self.record_of(enemy)?.shares[context.index()].each)
    }

    /// What it learned its kinds of action come to against `enemy`, when it keeps a record of
    /// that enemy: for whoever checks what it learns.
    pub fn values_of(&self, enemy: EnemyIdentity) -> Option<&ActionValues> {
        Some(&self.record_of(enemy)?.values)
    }

    /// What it saw the moves of `enemy` do, when it keeps a record of that enemy: for whoever
    /// reads what it watched. Nothing it decides reads it yet.
    pub fn watched_moves_of(&self, enemy: EnemyIdentity) -> Option<&WatchedMoves> {
        Some(&self.record_of(enemy)?.watched)
    }

    /// The last things `enemy` was seen to commit to, when it keeps a record of that enemy.
    /// Nothing it decides reads them yet.
    pub fn commitments_of(&self, enemy: EnemyIdentity) -> Option<&CommitmentsSeen> {
        Some(&self.record_of(enemy)?.committed)
    }

    /// What the strikes on its player it has read so far came to: for whoever measures.
    pub fn strikes_read(&self) -> StrikesRead {
        self.moves_watched.strikes
    }

    /// The names of the enemies it keeps a record of.
    pub fn enemies_watched(&self) -> impl Iterator<Item = EnemyIdentity> + '_ {
        self.enemies
            .iter()
            .filter(|record| record.is_kept())
            .map(|record| record.identity)
    }

    /// The enemy its player faced on the last tick it was shown.
    pub fn enemy_faced(&self) -> EnemyIdentity {
        self.faced
    }

    /// The body of `enemy` it read on the last tick it was shown, as late as its level reads,
    /// with the tick that body was seen on and how many ticks before the last one that was:
    /// what a decision on that tick was made from. For whoever traces what it decided; nothing
    /// it decides reads this. `None` when it keeps no record of `enemy`, or saw nothing of it
    /// that late.
    pub fn read_late_of(&self, enemy: EnemyIdentity) -> Option<ReadLate> {
        let delay = Difficulty::of_level(self.level as i32).observation_delay as usize;
        let observed = self.record_of(enemy)?.bodies.observed(delay)?;
        Some(ReadLate {
            ticks_ago: self.tick.wrapping_sub(observed.tick),
            body: *observed.sight,
        })
    }

    /// Where the record of `enemy` is, when one is kept.
    fn place_of(&self, enemy: EnemyIdentity) -> Option<usize> {
        self.enemies
            .iter()
            .position(|record| record.is_kept() && record.identity == enemy)
    }

    /// The record of `enemy`, when one is kept.
    fn record_of(&self, enemy: EnemyIdentity) -> Option<&EnemyRecord> {
        self.place_of(enemy).map(|place| &self.enemies[place])
    }

    /// One tick of its own body for the landing being followed; what it comes to is counted in
    /// the record of the enemy the take-off was chosen against, whatever was chosen against whom
    /// since: a decision made in the air, or one weighed against another enemy, doesn't make it
    /// another's landing.
    fn follow_landing(&mut self, sight: &Sight, acting: bool) {
        let me = &sight.me;
        let guarding = is_guarding(&me.body);
        let tick = OwnLandingTick {
            in_the_air: me.body.state_type == StateType::Air,
            hit: sight.struck && !guarding,
            control: me.control,
            acting,
            attacking_or_guarding: me.body.move_type == MoveType::Attack || guarding,
            being_hit: me.body.move_type == MoveType::BeingHit,
            held: self.held_on(self.tick),
        };
        let (cell, place) = (self.landing_pending.cell(), self.landing_pending.record());
        let Some(outcome) = self.landing_pending.step(tick) else {
            return;
        };
        if !self.enemies[place].is_kept() {
            return;
        }
        if outcome.is_opportunity() {
            self.enemies[place]
                .landing
                .opportunity(cell, outcome == LandingOutcome::Hit);
        }
    }

    /// Takes in what `sight` shows, as every tick does before anything is decided on it: which
    /// way its player faces, what it reads of each enemy, and the landing being followed. A
    /// forecast takes it in the same way, so that it weighs what the live decision would.
    fn see<'a>(
        &mut self,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
        difficulty: &Difficulty,
        acting: bool,
    ) -> Glances<'a> {
        // Its hands press forward and back as its player faces now, which its own body shows.
        self.held_changes.faces_now(sight.me.body.facing_left);
        let glances = self.glance_in(sight, mine, theirs, difficulty, acting);
        if self.learns_landings(difficulty) && self.landing_pending.is_pending() {
            self.follow_landing(sight, acting);
        }
        glances
    }

    /// What a decision set about does to the landing being followed. It ends a take-off whose
    /// jump start was never seen; a decision made while that runs follows it. A take-off picked
    /// (`picked`) opens one against the enemy whose record is at `place`; one with no record has
    /// nowhere to be counted. It is given its character's jump start to leave the ground within,
    /// as `arc`, the jump its brief tells, has it, and while one is in its jump start nothing new
    /// is opened: what is picked then is the same take-off.
    fn landing_at_a_decision(
        &mut self,
        picked: Option<LandingToFollow>,
        place: Option<usize>,
        mine: &MoveCatalog,
        arc: &JumpBrief,
    ) {
        self.landing_pending.superseded();
        let (Some(picked), Some(place)) = (picked, place) else {
            return;
        };
        if self.landing_pending.is_starting() {
            return;
        }
        let bound = take_off_bound(&mine.landing().jumps, arc.measured.then_some(arc.take_off_ticks));
        self.landing_pending =
            PendingLanding::chosen_leaving_within(picked.cell as usize, picked.open_for as i32, place, bound);
    }

    /// Whether it learns how often its landings are met: at a level that weighs landings, as a
    /// player that learns. One that learns nothing of who it fights follows no landing, and
    /// prices a take-off by what was known beforehand alone.
    fn learns_landings(&self, difficulty: &Difficulty) -> bool {
        difficulty.weighs_landings && self.policy.learns()
    }

    /// What a take-off weighed against `enemy` is priced by of what was learned of that enemy's
    /// landings: nothing where it learns none, which prices it by the prior alone.
    fn landing_rates_against(&self, enemy: EnemyIdentity, difficulty: &Difficulty) -> Option<LandingRates> {
        if !self.learns_landings(difficulty) {
            return None;
        }
        self.record_of(enemy).map(|record| record.landing)
    }

    /// The record of the enemy its player faces. With no one to face, the first record,
    /// which is nobody's then and holds nothing: what is weighed is weighed against no one.
    fn record_faced(&self) -> &EnemyRecord {
        &self.enemies[self.place_of(self.faced).unwrap_or(0)]
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    /// The same player, learning or not as `policy` says.
    pub fn with_policy(mut self, policy: Policy) -> Self {
        self.policy = policy;
        self
    }

    /// The same player, planning with its character's modes or as if it had none.
    pub fn ignoring_modes(mut self, ignores: bool) -> Self {
        self.ignores_modes = ignores;
        self
    }

    /// For whoever measures what resting attacks costs and mends: the same player, playing by
    /// `rule`, which may be [`RestRule::NONE`]. No game calls this.
    pub fn resting_by(mut self, rule: RestRule) -> Self {
        self.rest_rule = rule;
        self
    }

    /// What it has learned of the habits of the enemy it faces, with the character they
    /// were learned about: all of it one plain value, for whoever carries it to another
    /// fight. Nothing of nobody, with no one to face.
    pub fn opponent_habits(&self) -> OpponentHabits {
        self.record_faced().habits
    }

    /// What it has learned of the habits of `enemy`, when it keeps a record of that enemy:
    /// whichever enemy its player faces, each one's habits are its own.
    pub fn habits_of(&self, enemy: EnemyIdentity) -> Option<OpponentHabits> {
        self.record_of(enemy).map(|record| record.habits)
    }

    /// The same player, knowing `habits` of `enemy`, which it is about to be shown for the
    /// first time: what a computer player learned before of someone who plays that enemy's
    /// character. On the tick it is shown the enemy it keeps them when they were learned
    /// about the character it meets and it is a player that learns, and gets its shares
    /// ready from them; otherwise they are dropped, as they are when nothing is handed over.
    /// From there they go on fading as its own counts do. They go into the record of the
    /// enemy whose place `enemy` took, when there is one, and into a free one otherwise;
    /// with no record to spare they are dropped.
    pub fn knowing_habits_of(mut self, enemy: EnemyIdentity, habits: OpponentHabits) -> Self {
        let place = self
            .place_of(enemy)
            .or_else(|| {
                self.enemies
                    .iter()
                    .position(|record| enemy.took_the_place_of(record.identity))
            })
            .or_else(|| self.enemies.iter().position(|record| !record.is_kept()));
        if let (Some(place), true) = (place, enemy.is_someone()) {
            self.enemies[place] = EnemyRecord::of(enemy, habits);
            self.landing_pending.record_dropped(place);
            self.expected_aside = ExpectedMoves::default();
        }
        self
    }

    /// What it is doing.
    pub fn plan(&self) -> Plan {
        self.execution.plan()
    }

    /// Which moves it last worked out the enemy it faced to begin each kind of commitment with,
    /// and how likely each: for whoever reads what it expects. Nothing changes.
    pub fn expected_moves(&self) -> &ExpectedMoves {
        &self.expected
    }

    /// What the move at `index` of its character's catalog turned out to do so far.
    pub fn experience_of(&self, index: u16) -> MoveExperience {
        self.experiences.of(index)
    }

    /// What it now adds to what setting about the move at `index` is expected to come to, for
    /// what that came to earlier in this fight.
    pub fn correction_of(&self, index: u16) -> i32 {
        self.experiences.of(index).correction()
    }

    /// One tick: takes `sight` in, and says what it holds, with forward and back as its player
    /// faces. `mine` is the catalog of its character, and `theirs` those of its enemies'
    /// characters, each in the place its enemy has in the sight, each lent with its brief; a
    /// place that shows no enemy is never read. While `acting` is false it only watches, and
    /// holds nothing: outside the fighting of a round.
    pub fn step(
        &mut self,
        sight: &Sight,
        mine: BriefedCatalog,
        theirs: [BriefedCatalog; ENEMIES_SEEN],
        acting: bool,
    ) -> ButtonSet {
        let difficulty = Difficulty::of_level(self.level as i32);
        let facing_left = sight.me.body.facing_left;
        let glances = self.see(sight, mine, theirs, difficulty, acting);
        // Outside the fighting no window is seen: one seen as a round ends ran out.
        let window_seen = glances.faced().reading.window.filter(|_| acting);
        self.finishing.watch(window_seen, &mut self.counters);
        if !acting {
            if self.rising {
                // What was chosen for getting up was never set about: it came to nothing.
                self.window = OutcomeWindow::default();
            }
            // What was under way when the fighting stopped came to what it has by now: the
            // hit that ended a round is the one most worth learning from.
            if self.window.open {
                let reads = self.read_whole(&glances, sight, mine, theirs);
                self.close_window(&reads);
            }
            self.rest();
            self.execution.held(ButtonSet::EMPTY);
            self.held_changes.held_facing(ButtonSet::EMPTY, facing_left, self.tick);
            return ButtonSet::EMPTY;
        }
        let lent = Lent { sight, mine, theirs };
        let mine = mine.moves;
        if self.meet_a_freeze(difficulty.observation_delay as usize) {
            self.learn_holds(&glances);
            // Its player is seen held: nothing new is begun, and what was held stays held.
            let held = self.execution.held_last();
            self.execution.held(held);
            self.held_directions.held(held, self.tick);
            self.held_changes.held_facing(held, facing_left, self.tick);
            return held;
        }
        let decided = self.act(&glances, &lent, difficulty);
        self.learn_holds(&glances);
        // What these read of its own player is its sight's: neither reads whether its move's
        // contact is known yet, nor the mode it is in.
        self.count_caution(&sight.me, mine);
        // The reflex has its say whatever was decided: a fall is no time for anything else.
        let wanted = decided.union(self.recover(&sight.me, mine, difficulty));
        // And nothing is held that would start a move its player never comes back from.
        let in_the_air = sight.me.body.state_type == StateType::Air;
        let held = hold_off_lost_moves(wanted, &self.held_changes, self.tick, mine, in_the_air);
        self.execution.held(held);
        self.held_directions.held(held, self.tick);
        self.held_changes.held_facing(held, facing_left, self.tick);
        held
    }

    /// Whether a freeze held its player on the tick `tick` showed, as it kept that tick.
    fn held_on(&self, tick: u32) -> bool {
        self.moves_watched
            .own
            .on_tick(tick)
            .is_some_and(|own| own.freeze().holds_its_player())
    }

    /// What a pause comes to on this tick, which says whether its player is seen held by one.
    /// Whether a freeze holds its player it sees `delay` ticks late, as it sees its enemies,
    /// and only what the screen showed: that the fight was frozen and its own player held,
    /// never for how long. A freeze its player moves in changes nothing. Once one that held it
    /// is seen over, what was still to come out is given up and decided again
    /// ([`Execution::give_up_what_is_pending`]): nothing came of its buttons, and as with
    /// buttons that led nowhere, they say nothing of the move, and no start is counted.
    fn meet_a_freeze(&mut self, delay: usize) -> bool {
        let seen = self.tick.wrapping_sub(delay as u32);
        if self.held_on(seen) {
            return true;
        }
        if self.held_on(seen.wrapping_sub(1)) && self.execution.give_up_what_is_pending() {
            self.awaited = None;
            self.starting = None;
            let whole = !self.execution.is_running();
            if whole && !self.window.outlived {
                self.window.judged_move = None;
            }
        }
        false
    }

    /// Ages the allowance for caution by the tick just fought, and charges the tick to it
    /// when its player, as `me` shows it, is free and holds an idle option chosen with no
    /// response needed now, thinking of attacking. Held so in a spell of hesitation, it is
    /// counted apart and not charged.
    fn count_caution(&mut self, me: &OwnSight, mine: &MoveCatalog) {
        self.caution.fought_a_tick();
        let holds_an_idle_option = !self.execution.is_idle() && is_idle_option(self.execution.plan().action, mine);
        if me.is_helpless() || !holds_an_idle_option {
            return;
        }
        match self.caution_charge {
            CautionCharge::Caution => {
                self.caution.charge();
                self.counters.caution_ticks += 1;
            }
            CautionCharge::Hesitation => self.counters.hesitation_ticks += 1,
            CautionCharge::Relief => self.counters.relief_ticks += 1,
            CautionCharge::Nothing => {}
        }
    }

    /// Whether `body`, its own player's on this tick, is in another state than on the last
    /// tick, or in the same one again.
    fn is_in_a_new_state(&self, body: &BodySight) -> bool {
        body.state != self.own_state || body.state_time < self.own_state_time
    }

    /// One tick of the reflex that gets its player out of a fall: what it holds, with what
    /// it did counted for whoever keeps a record. It may press once the first hit of the
    /// spell its player fell in is there to choose by.
    fn recover(&mut self, me: &OwnSight, mine: &MoveCatalog, difficulty: &Difficulty) -> ButtonSet {
        let mut random = self.random;
        let route = mine.recovery();
        // A way out its fight's verdict doesn't let it press for is no way out.
        let usable = |way: &Option<RecoveryWay>| {
            way.as_ref()
                .is_some_and(|way| self.verdicts.condition_may_press(mine, way.condition))
        };
        let usable = Ways {
            ground: usable(&route.ground),
            air: usable(&route.air),
        };
        self.ways = usable;
        let tries_percent = self.recovery_percent(difficulty);
        let ground_percent = self.ground_percent();
        let may_press = self.own_events.spell_is_known(self.tick, difficulty.own_event_delay);
        let FallStep {
            held,
            began,
            tried,
            recovered,
            falling,
            choice,
        } = self.fall.step(
            me,
            route,
            usable,
            difficulty,
            tries_percent,
            ground_percent,
            may_press,
            &mut random,
        );
        self.random = random;
        if self.policy.learns() {
            if began {
                self.fall_costs.fall_began();
            }
            if falling || recovered.is_some() {
                self.fall_costs
                    .in_a_fall(falling && me.can_recover, choice, recovered.is_some());
            }
        }
        self.counters.falls_with_a_way_out += began as u32;
        self.counters.recoveries_tried += tried as u32;
        if let (true, Some(ticks)) = (tried, self.own_events.ticks_since_spell_began(self.tick)) {
            self.counters.soonest_recovery_after_spell.note(ticks);
        }
        self.counters.ground_recoveries += (recovered == Some(Recovered::Ground)) as u32;
        self.counters.air_recoveries += (recovered == Some(Recovered::InTheAir)) as u32;
        held
    }

    /// In how many falls of a hundred it presses to recover: its level's share, which a
    /// player that learns lowers while recovering costs it more than staying down.
    fn recovery_percent(&self, difficulty: &Difficulty) -> u8 {
        if self.policy.learns() {
            self.fall_costs.tries_percent(difficulty.recovery_percent, self.ways)
        } else {
            difficulty.recovery_percent
        }
    }

    /// Of a hundred falls it presses in with both ways to choose from, in how many it waits
    /// for the ground: half, which a player that learns moves away from the way that costs
    /// it more.
    fn ground_percent(&self) -> u8 {
        if self.policy.learns() {
            self.fall_costs.ground_percent()
        } else {
            FallCosts::default().ground_percent()
        }
    }

    /// What getting out of its falls and staying down have cost it so far, with the share of
    /// its falls it presses in by now: for whoever keeps a record. Nothing is counted by a
    /// player that doesn't learn.
    pub fn fall_costs(&self) -> FallCostsNote {
        let difficulty = Difficulty::of_level(self.level as i32);
        FallCostsNote {
            tries_percent: self.recovery_percent(difficulty),
            ground_percent: self.ground_percent(),
            ..self.fall_costs.note(difficulty.recovery_percent, self.ways)
        }
    }

    /// Takes a tick's `sight` in: watches every enemy as it was seen some ticks ago, and adds
    /// up what the tick took and lost. Says what it makes of the tick with each enemy, and
    /// with the one its player faces. `acting` is whether the round is being fought: an
    /// enemy's habits are told by what it does then.
    ///
    /// What it says is glanced at: the whole situation is read only where something is
    /// weighed ([`read_whole`](Self::read_whole)), and how long each enemy stays held is
    /// learned once that is done ([`learn_holds`](Self::learn_holds)), as the situations read
    /// it before.
    #[inline]
    fn glance_in<'a>(
        &mut self,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
        difficulty: &Difficulty,
        acting: bool,
    ) -> Glances<'a> {
        self.tick += 1;
        self.know_my_character(mine.moves);
        self.meet(sight);
        let in_a_new_state = self.is_in_a_new_state(&sight.me.body);
        let interrupted = self
            .own_events
            .take_in(self.tick, &sight.me, in_a_new_state, sight.struck);
        if interrupted {
            self.keep_what_it_held();
        }
        // Whether its move touched is there to choose by once its level could have taken
        // the contact in: what is weighed reads it of the situation, and reads it so.
        let contact_known = self.own_events.contact_is_known(self.tick, difficulty.own_event_delay);
        let delay = difficulty.observation_delay as usize;
        // Every history takes this tick in before any is read, so that what is read of one
        // enemy can be put together with what the others looked like on that same tick.
        self.hazards.push(self.tick, &sight.hazards);
        let mut catalogs = [None; ENEMIES_SEEN];
        // The brief each record is weighed with: its character's, which every record met is,
        // since one no longer shown is dropped, and none for a record of no one met yet.
        let mut briefs = [&NO_BRIEF; ENEMIES_SEEN];
        for (shown, theirs) in sight.enemies.iter().zip(theirs) {
            let Some((shown, place)) = shown
                .as_ref()
                .and_then(|shown| Some((shown, self.place_of(shown.identity)?)))
            else {
                continue;
            };
            let record = &mut self.enemies[place];
            record.know_character(theirs.brief, self.policy.learns(), self.level);
            record.bodies.push(self.tick, Some(shown.shown));
            if shown.damage_dealt > 0 {
                // Its body's own hit landed on this enemy on this tick: for how long that holds
                // it, its own files say, where they say it of every hit of the state. Anything
                // else that took life off it, a shot, a helper, a hit through a guard, holds it
                // for what is watched, and the hit before no longer does.
                let landed_now = sight.me.its_hit_landed_now();
                let hold = landed_now
                    .then(|| mine.moves.hit_hold_of(sight.me.body.state))
                    .flatten();
                record.my_last_hit = hold.map(|hold| HitLanded {
                    landed_at: self.tick,
                    holds_for: hold.holds_for(),
                });
            }
            catalogs[place] = Some(theirs.moves);
            briefs[place] = theirs.brief;
        }
        // What its ways come to goes by who plays, its own role tests and the state each enemy
        // is seen in, as late as the rest. A catalog whose ways ask nothing of the fight has
        // every way holding, whatever is kept: the verdicts kept stay those of the catalog and
        // facts they were worked out with, and are worked out again when either changes.
        if !mine.moves.way_conditions().is_empty() {
            let facts = self.fight_facts(sight, delay, mine.moves.asks_an_opponents_state());
            self.verdicts.update(mine.moves, facts);
        }
        // What each enemy's moves are seen to do is followed on every tick, read as late as
        // the rest and decided by nothing.
        self.moves_watched.watch(
            self.tick,
            OwnTick::of(sight),
            Surroundings::of(sight),
            &mut self.enemies,
            &self.hazards,
            catalogs,
            delay,
            acting,
        );
        // Whether buttons of the motion under way went in on the tick just shown, a freeze
        // holding its player, is its own body's to know, as the fight had it: whatever they
        // lead to then teaches nothing of whether they lead to the move.
        if self.held_on(self.tick) {
            self.execution.held_by_a_freeze();
        }
        // Coming in on an enemy that keeps firing goes by what was read of it, and by its own
        // player being hit or knocked down, on every tick.
        let body = &sight.me.body;
        // Taken in where it is kept: what it is shown of the enemy borrows that enemy's record
        // alone.
        let faced_place = self.place_of(self.faced);
        let approach_tick = ApproachTick {
            tick: self.tick,
            enemy: self.faced,
            committed: faced_place.map(|place| &self.enemies[place].committed),
            read_to: self.moves_watched.read_to(),
            strike: self.moves_watched.last_strike,
            struck: sight.struck && !is_guarding(body),
            lying: body.state_type == StateType::LyingDown,
            can_act: can_walk(&sight.me),
        };
        self.approach.take_in(&approach_tick);
        // A finishing window is one with nobody else to fear: with another enemy alive, none
        // is seen, nor looked for. Where no enemy's catalog has a window, nothing is asked.
        let windows_to_see = (sight.enemies.iter().zip(theirs))
            .any(|(shown, theirs)| shown.is_some() && !theirs.moves.finishing_windows().is_empty());
        let window_looked_for = windows_to_see && self.at_most_one_enemy_alive(sight, delay);
        let mut glances = Glances {
            by_place: [None; ENEMIES_SEEN],
            faced: None,
            nobody: None,
            their_side: SideLife::default(),
            contact_known,
            mode: if self.ignores_modes { None } else { sight.me.mode },
            window_looked_for,
            briefs,
            delay,
            acting,
        };
        for (shown, theirs) in sight.enemies.iter().zip(theirs) {
            let Some((shown, place)) = shown
                .as_ref()
                .and_then(|shown| Some((shown, self.place_of(shown.identity)?)))
            else {
                continue;
            };
            glances.by_place[place] = Some(self.glance_at_enemy(
                place,
                sight,
                shown,
                theirs,
                mine.brief,
                delay,
                acting,
                window_looked_for,
            ));
        }
        // What the other side's bars come to together is told from all of them, each as
        // late as it was read.
        glances.their_side = SideLife::of(
            (glances.by_place)
                .each_ref()
                .map(|glance| glance.as_ref().map(|glance| glance.reading.their_life)),
        );
        // Only a glance at no one is made apart.
        glances.faced = self
            .place_of(sight.faced)
            .filter(|place| glances.by_place[*place].is_some());
        if glances.faced.is_none() {
            glances.nobody = Some(self.glance_at_nobody(sight, mine, briefs, delay));
        }
        #[cfg(debug_assertions)]
        self.see_whole_as_glanced(&mut glances);
        self.expect_moves(sight, catalogs, briefs, glances.faced(), delay);
        self.account(sight);
        self.follow_attempts(sight);
        if acting && self.policy.learns() {
            // Most ticks nothing is lost, and nothing is divided.
            let lost = match sight.damage_taken {
                0 => 0,
                taken => thousandths_of(taken, sight.me.life_maximum),
            };
            self.fall_costs.tick(lost);
        }
        self.see_its_own_start(&sight.me.body, mine.moves, acting);
        glances
    }

    /// The same as [`glance_in`](Self::glance_in), with the whole situation read with every
    /// enemy, and how long each stays held learned: as a tick that weighs something takes it
    /// in.
    #[cfg(test)]
    fn take_in<'a>(
        &mut self,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
        difficulty: &Difficulty,
        acting: bool,
    ) -> Reads<'a> {
        let glances = self.glance_in(sight, mine, theirs, difficulty, acting);
        let reads = self.read_whole(&glances, sight, mine, theirs);
        self.learn_holds(&glances);
        reads
    }

    /// What `glances` come to read whole, with every enemy and with the one its player faces,
    /// shown `sight` and lent `mine` and `theirs` as they were taken in with: each read from
    /// the same sights its glance was. Nothing a glance changes is read: how long an enemy
    /// stays held is learned after ([`learn_holds`](Self::learn_holds)).
    fn read_whole<'a>(
        &self,
        glances: &Glances<'a>,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
    ) -> Reads<'a> {
        let delay = glances.delay;
        let mut reads = Reads {
            by_place: [None; ENEMIES_SEEN],
            faced: Faced::Recorded(0),
        };
        for (shown, theirs) in sight.enemies.iter().zip(theirs) {
            let Some((shown, place)) = shown
                .as_ref()
                .and_then(|shown| Some((shown, self.place_of(shown.identity)?)))
            else {
                continue;
            };
            let Some(glance) = glances.by_place[place].as_ref() else {
                continue;
            };
            let seen = self.seen_late(place, delay);
            let watched = self.watched_of(place, sight, delay, glances.window_looked_for);
            let mut situation =
                Situation::read(sight, Some(shown), seen.as_ref(), delay as i32, theirs.moves, &watched);
            situation.see_their_side(glances.their_side);
            situation.me.move_contact &= glances.contact_known;
            situation.me.mode = glances.mode;
            #[cfg(debug_assertions)]
            debug_assert_eq!(situation, glance.whole, "read whole as it was glanced at");
            reads.by_place[place] = Some(Read {
                situation,
                context: glance.context,
                against: glance.against,
                their_stand: standing_body(theirs.moves),
                my_brief: glance.my_brief,
                their_brief: glance.their_brief,
            });
        }
        reads.faced = match glances.faced {
            Some(place) => Faced::Recorded(place),
            None => {
                let mut nobody = self.read_nobody(sight, mine, theirs[0].moves, glances.briefs, delay);
                nobody.situation.me.move_contact &= glances.contact_known;
                #[cfg(debug_assertions)]
                if let Some(glance) = glances.nobody.as_ref() {
                    debug_assert_eq!(nobody.situation, glance.whole, "read whole as it was glanced at");
                }
                Faced::Nobody(nobody)
            }
        };
        reads
    }

    /// Learns how long each enemy glanced at stays held, from the body it was seen in, as a
    /// round fought shows it: once whatever the tick weighs is weighed, the situations read
    /// on it having gone by what was learned before.
    fn learn_holds(&mut self, glances: &Glances) {
        let watched_at = self.tick.saturating_sub(glances.delay as u32);
        for (record, glance) in self.enemies.iter_mut().zip(&glances.by_place) {
            if let Some(glance) = glance.as_ref().filter(|_| glances.acting) {
                record.held.take_in(glance.seen_body.as_ref(), watched_at);
            }
        }
    }

    /// Reads the whole situation with every enemy glanced at, as each glance was, and holds
    /// that each glance's reading is what that situation holds of the same: the reading a
    /// tick that weighs nothing goes by is the situation's.
    #[cfg(debug_assertions)]
    fn see_whole_as_glanced(&self, glances: &mut Glances) {
        for glance in glances.by_place.iter_mut().flatten() {
            glance.whole.see_their_side(glances.their_side);
            glance.whole.me.move_contact &= glances.contact_known;
            glance.whole.me.mode = glances.mode;
        }
        if let Some(nobody) = glances.nobody.as_mut() {
            nobody.whole.me.move_contact &= glances.contact_known;
        }
    }

    /// What its fight answers to the conditions of its character's ways on this tick: who plays
    /// it and each enemy, the role tests its variables hold, and the state each enemy
    /// is seen in `delay` ticks late, in the fight's order of the enemies. The states are looked
    /// up only when `states_asked`: no condition reads them otherwise, and none is said.
    fn fight_facts(&self, sight: &Sight, delay: usize, states_asked: bool) -> FightFacts {
        let mut enemies = [None; MOST_ENEMIES];
        for (fact, shown) in enemies.iter_mut().zip(sight.enemies.iter()) {
            let Some(shown) = shown else {
                continue;
            };
            let seen = states_asked
                .then(|| self.place_of(shown.identity))
                .flatten()
                .and_then(|place| self.enemies[place].bodies.observed(delay));
            *fact = Some(EnemyFacts {
                level: shown.computer_level,
                // As the fight asks `enemy`: of the enemy's own body.
                seen_state: seen.map(|seen| seen.sight.enemys_state()),
                // As it asks `p2stateno`: of the body faced, a helper standing in or its own.
                seen_in_its_place: seen.map(|seen| seen.sight.body.state),
            });
        }
        FightFacts {
            own_level: sight.me.computer_level,
            enemies,
            tests_held: sight.me.role_tests_held,
            counts_held: sight.me.counts_held,
        }
    }

    /// Works out again which moves the enemy faced is expected to begin each kind of attack
    /// with, when anything that goes by changed since it last was: `faced` is what this tick
    /// comes to with that enemy, and its catalog is among `catalogs`. A player that learns
    /// nothing of who it fights goes by its enemy's catalog alone.
    fn expect_moves(
        &mut self,
        sight: &Sight,
        catalogs: [Option<&MoveCatalog>; ENEMIES_SEEN],
        briefs: [&CharacterBrief; ENEMIES_SEEN],
        faced: &Glance,
        delay: usize,
    ) {
        let Some(place) = self.place_of(faced.against) else {
            return;
        };
        let shown = sight
            .enemies
            .iter()
            .flatten()
            .find(|shown| shown.identity == faced.against);
        let (Some(catalog), Some(shown)) = (catalogs[place], shown) else {
            return;
        };
        let record = &self.enemies[place];
        let learns = self.policy.learns();
        // Made only for a player that goes by nothing seen: it is half a kilobyte.
        let nothing_seen;
        let committed = if learns {
            &record.committed
        } else {
            nothing_seen = CommitmentsSeen::default();
            &nothing_seen
        };
        let inputs = ExpectedInputs {
            enemy: faced.against,
            catalog,
            committed,
            watched: WatchedOf {
                moves: learns.then_some(&record.watched),
                under_way: None,
                sightings_needed: Difficulty::of_level(self.level as i32).watched_sightings_needed,
                my_life_maximum: sight.me.life_maximum,
            },
            aloft: faced.reading.they_are_aloft,
            power: record.bodies.observed(delay).map_or(0, |observed| observed.sight.power),
            most_power: shown.power_maximum.clamp(0, MOST_POWER_SEEN) as u16,
        };
        if self.expected.is_of(&inputs) {
            return;
        }
        if self.expected_aside.are_still_of(&inputs) {
            std::mem::swap(&mut self.expected, &mut self.expected_aside);
            return;
        }
        // Its catalog's tables come with its brief, which is the catalog's whenever there is one.
        let brief = briefs[place];
        debug_assert_eq!(brief.digest, catalog.digest(), "the brief of the catalog read");
        let worked_out = ExpectedMoves::work_out_with(&inputs, &brief.tables);
        if self.expected.enemy().is_some_and(|enemy| enemy != faced.against) {
            self.expected_aside = self.expected;
        }
        self.expected = worked_out;
    }

    /// What it reads on this tick of the enemy whose record is at `place`, as late as
    /// `delay` says: the body it kept of that tick, with what else could hit on the same
    /// tick, the other enemy among it while that one attacked. The histories are put together
    /// by the tick the body was seen on. `None` while that tick isn't kept.
    fn seen_late(&self, place: usize, delay: usize) -> Option<OpponentSight> {
        let observed = self.enemies[place].bodies.observed(delay)?;
        let hazards = self.hazards.on_tick(observed.tick);
        let other_enemy = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(other, record)| *other != place && record.is_kept())
            .find_map(|(_, record)| {
                let body = record.bodies.on_tick(observed.tick)?;
                body.as_a_hazard(record.identity)
            });
        Some(OpponentSight {
            other_enemy,
            ..OpponentSight::of(
                observed.sight,
                hazards.map_or([None; HAZARDS_SEEN], |hazards| hazards.to_list()),
            )
        })
    }

    /// Whether at most one of the enemies shown on this tick is alive as it is read, `delay`
    /// ticks late, one not seen yet being alive: as their situations will say. With one shown,
    /// nothing is looked up.
    fn at_most_one_enemy_alive(&self, sight: &Sight, delay: usize) -> bool {
        let shown = sight.enemies.iter().flatten();
        if shown.clone().count() <= 1 {
            return true;
        }
        let alive = |place: &usize| {
            let observed = self.enemies[*place].bodies.observed(delay);
            observed.is_none_or(|observed| observed.sight.body.life > 0)
        };
        let places = shown.filter_map(|shown| self.place_of(shown.identity));
        places.filter(alive).count() <= 1
    }

    /// One tick of watching the enemy whose record is at `place`, shown as `shown` on this
    /// tick: reads it late, counts what it began, and says what the tick comes to with it
    /// at a glance. It is done for every enemy on every tick, faced or not, so that what is
    /// kept of each goes on. A finishing window is looked for only where `window_looked_for`.
    #[allow(clippy::too_many_arguments)]
    fn glance_at_enemy<'a>(
        &mut self,
        place: usize,
        sight: &Sight,
        shown: &EnemySight,
        theirs: BriefedCatalog<'a>,
        my_brief: &'a CharacterBrief,
        delay: usize,
        acting: bool,
        window_looked_for: bool,
    ) -> Glance<'a> {
        let observed = self.enemies[place].bodies.observed(delay);
        let seen_body = observed.map(|observed| observed.sight.body);
        if shown.identity == sight.faced {
            // For whoever measures, and read by no decision.
            let sees_nobody = acting && observed.is_none();
            self.counters.ticks_seeing_nobody += sees_nobody as u32;
        }
        let stays_up =
            seen_body.is_some_and(|body| body.state_type == StateType::Air && body.move_type != MoveType::BeingHit);
        let record = &mut self.enemies[place];
        record.air_ticks = if stays_up {
            record.air_ticks.saturating_add(1)
        } else {
            0
        };
        let observed = self.enemies[place].bodies.observed(delay);
        let body_seen = observed.map(|observed| BodySeen {
            body: &observed.sight.body,
            area: observed.sight.area,
        });
        let airborne_for = self.enemies[place].air_ticks as i32;
        let mut reading = TickReading::read(sight, Some(shown), body_seen, delay as i32, theirs.moves, airborne_for);
        // A window is looked for in what else could hit as well.
        if window_looked_for {
            let seen = self.seen_late(place, delay);
            reading.window = seen.and_then(|seen| SeenWindow::of(&seen, theirs.moves, delay as i32));
        }
        #[cfg(debug_assertions)]
        let whole = {
            let seen = self.seen_late(place, delay);
            let watched = self.watched_of(place, sight, delay, window_looked_for);
            let whole = Situation::read(sight, Some(shown), seen.as_ref(), delay as i32, theirs.moves, &watched);
            debug_assert_eq!(reading, whole.reading(), "a glance reads what the situation holds");
            whole
        };
        let context = self.watch(place, &reading, &sight.me, seen_body, delay as u32, theirs, my_brief);
        self.enemies[place].past_situations.note(context, acting);
        Glance {
            reading,
            context,
            against: shown.identity,
            my_brief,
            their_brief: theirs.brief,
            seen_body,
            #[cfg(debug_assertions)]
            whole,
        }
    }

    /// What whoever watches the enemy whose record is at `place` knows of it beyond what one
    /// sight shows, on this tick, seeing `delay` ticks late: what the situation read with it
    /// goes by.
    fn watched_of(&self, place: usize, sight: &Sight, delay: usize, window_looked_for: bool) -> Watched<'_> {
        let record = &self.enemies[place];
        let difficulty = Difficulty::of_level(self.level as i32);
        Watched {
            airborne_for: record.air_ticks as i32,
            moves: WatchedOf {
                moves: Some(&record.watched),
                under_way: record.sighting.move_under_way(),
                sightings_needed: difficulty.watched_sightings_needed,
                my_life_maximum: sight.me.life_maximum,
            },
            flying: Some(&self.moves_watched),
            held: Some(&record.held),
            my_hit: record.my_last_hit.map(|hit| hit.as_of(self.tick)),
            seen_at: self.tick.saturating_sub(delay as u32),
            horizon: difficulty.horizon as i32,
            window_looked_for,
        }
    }

    /// The glance of a tick with no one to face: what [`read_nobody`](Self::read_nobody)
    /// reads at a glance.
    fn glance_at_nobody<'a>(
        &self,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        briefs: [&'a CharacterBrief; ENEMIES_SEEN],
        delay: usize,
    ) -> Glance<'a> {
        let reading = TickReading::read(sight, None, None, delay as i32, mine.moves, 0);
        let near = reading.gap <= mine.brief.useful_reach + reading.their_front + NEAR_MARGIN;
        #[cfg(debug_assertions)]
        let whole = {
            let whole = self.read_nobody(sight, mine, mine.moves, briefs, delay).situation;
            debug_assert_eq!(
                reading,
                whole.reading(),
                "a glance at no one reads what the situation holds"
            );
            whole
        };
        Glance {
            reading,
            context: TacticalContext::new(near, false, is_on_the_back_foot(&sight.me)),
            against: EnemyIdentity::NOBODY,
            my_brief: mine.brief,
            their_brief: briefs[self.place_of(self.faced).unwrap_or(0)],
            seen_body: None,
            #[cfg(debug_assertions)]
            whole,
        }
    }

    /// What a tick comes to with no one to face: nobody is seen, and nothing is counted. What is
    /// weighed then is weighed with the standing body of the catalog in the sight's first place,
    /// `first`, as against one opponent, and with the brief of the record its player faces, or
    /// of the first, as `briefs` has them by the place of each record.
    fn read_nobody<'a>(
        &self,
        sight: &Sight,
        mine: BriefedCatalog<'a>,
        first: &MoveCatalog,
        briefs: [&'a CharacterBrief; ENEMIES_SEEN],
        delay: usize,
    ) -> Read<'a> {
        let mut situation = Situation::read(sight, None, None, delay as i32, mine.moves, &Watched::default());
        if self.ignores_modes {
            situation.me.mode = None;
        }
        let near = situation.gap <= mine.brief.useful_reach + situation.their_front + NEAR_MARGIN;
        Read {
            situation,
            context: TacticalContext::new(near, false, situation.on_the_back_foot()),
            against: EnemyIdentity::NOBODY,
            their_stand: standing_body(first),
            my_brief: mine.brief,
            their_brief: briefs[self.place_of(self.faced).unwrap_or(0)],
        }
    }

    /// Takes in which enemies are shown on this tick and which its player faces. A record is
    /// kept of each enemy shown and of no one else: one that is no longer shown has left the
    /// fight, as a member of a team in turns does for the next, and its record is dropped;
    /// one shown for the first time gets a record that holds nothing, or what was handed
    /// over of its habits. Whom its player faces changes no record.
    ///
    /// What is under way goes on against the enemy it was chosen against while that enemy is
    /// in the fight. When it has left, the plan is given up, and so is its window (see
    /// [`OutcomeWindow`]): neither is turned on whoever came in its place.
    fn meet(&mut self, sight: &Sight) {
        for (place, record) in self.enemies.iter_mut().enumerate() {
            if record.is_kept() && record.met && sight.enemy(record.identity).is_none() {
                *record = EnemyRecord::default();
                // A landing chosen against it is no one else's.
                self.landing_pending.record_dropped(place);
                self.expected_aside = ExpectedMoves::default();
            }
        }
        for shown in sight.enemies.iter().flatten() {
            if !shown.identity.is_someone() || self.place_of(shown.identity).is_some() {
                continue;
            }
            // What is still here and isn't shown was handed over for someone who never came.
            let free = self.enemies.iter().position(|record| !record.is_kept()).or_else(|| {
                self.enemies
                    .iter()
                    .position(|record| sight.enemy(record.identity).is_none())
            });
            if let Some(free) = free {
                self.enemies[free] = EnemyRecord::of(shown.identity, OpponentHabits::default());
                self.landing_pending.record_dropped(free);
                self.expected_aside = ExpectedMoves::default();
            }
        }
        self.faced = sight.faced;
        let has_left = |enemy: EnemyIdentity, kept: &[EnemyRecord]| {
            enemy.is_someone() && kept.iter().all(|record| record.identity != enemy)
        };
        if self.window.open && has_left(self.window.against, &self.enemies) {
            // Which of its own moves its buttons led to is its own character's to know,
            // whoever it faces: that much is kept for when the move is over.
            self.window = OutcomeWindow {
                entered_move: self.window.entered_move,
                ..OutcomeWindow::default()
            };
            self.counters.outcomes_given_up += 1;
        }
        if has_left(self.plan_against, &self.enemies) {
            self.execution.stop();
            self.plan_against = EnemyIdentity::NOBODY;
            // What was chosen for getting up against it is no choice against anyone else.
            self.wake_up = None;
        }
    }

    /// Its player was interrupted on this tick: what it goes on holding until its next choice
    /// is the plain action it was holding, a guard, a walk or nothing. A move or a jump under
    /// way is broken and isn't begun again: nothing is held for it. With nothing under way
    /// it was already going on with what it held before an earlier interruption, or holding
    /// what it chose for getting up, and that stays.
    fn keep_what_it_held(&mut self) {
        let action = self.execution.plan().action;
        let held = matches!(action, Action::GuardBack | Action::GuardLow | Action::WalkForward);
        if self.execution.is_holding() && held {
            self.held_before = action;
        } else if !self.execution.is_idle() {
            self.held_before = Action::Wait;
        }
    }

    /// Counts an attack its player is seen to go into. The one a decision set about is counted
    /// with what the decision knew of it, as soon as its state is seen entered: whatever comes
    /// of its buttons after that, a freeze that gives them up among it, it was started. Any
    /// other is one no decision is waiting to hear of: buttons meant for one move that led to
    /// another, or a move that leads into another by itself. One whose state was gone through
    /// too quickly to be seen entered here is counted when its buttons are judged to have led
    /// there ([`start_judged`](Self::start_judged)).
    fn see_its_own_start(&mut self, body: &BodySight, mine: &MoveCatalog, acting: bool) {
        let entered = self.is_in_a_new_state(body);
        if entered {
            self.execution.seen_in_a_new_state();
        }
        let left = self.own_state;
        self.own_state = body.state;
        self.own_state_time = body.state_time;
        if !(entered && acting && body.in_own_states) {
            return;
        }
        if let Some(starting) = self.starting.filter(|starting| starting.state == body.state) {
            self.starting = None;
            self.recent_starts.note(starting, self.tick);
            self.counters.attacks_started += 1;
            return;
        }
        if let Some(start) = AttackStart::of_state(body.state, mine) {
            // Buttons pressed for another move led here: that move, whatever it is for, is
            // known to come out as this attack, and rests when this attack does.
            let meant = self
                .awaited
                .and_then(|index| Some((index, mine.moves().get(index as usize)?)));
            if let Some((index, profile)) = meant.filter(|(_, profile)| profile.state != body.state) {
                self.other_outcomes.note(index, start);
                // The move of the same buttons that leads here is one whose buttons were
                // seen to lead to its state, however little that was expected: unless they
                // were pressed into a freeze, which teaches nothing of where they lead.
                let same = same_buttons_to(profile, body.state, mine);
                if let Some(same) = same.filter(|_| !self.execution.pressed_into_a_freeze()) {
                    self.experiences.tried(same, true);
                }
            } else if let Some(index) = self.awaited.is_none().then(|| self.move_left(left, mine)).flatten() {
                // No buttons were pressed for it: the move whose state it left went on into
                // this attack by itself, as a dash that ends in a strike once it arrives. Setting
                // about that move again is a way to this attack once more, and it rests with it.
                self.other_outcomes.note(index, start);
            }
            self.recent_starts.note(start, self.tick);
            self.counters.attacks_started += 1;
        }
    }

    /// The move last set about, by its place in `mine`, when `left` is the state its buttons
    /// led to: the state its player was in on the tick before.
    fn move_left(&self, left: i32, mine: &MoveCatalog) -> Option<u16> {
        let Action::Move(index) = self.execution.plan().action else {
            return None;
        };
        let profile = mine.moves().get(index as usize)?;
        (profile.state == left && left != self.own_state).then_some(index)
    }

    /// One tick of carrying out what was decided, and of deciding what is next when that is
    /// over. Says what to hold.
    ///
    /// Nothing is decided while the oldest interruption no choice has answered isn't there to
    /// choose by yet: it goes on holding what it held meanwhile
    /// ([`hold_meanwhile`](Self::hold_meanwhile)), and decides on the first tick that one is
    /// known, which answers every one up to then. It never stands with empty
    /// hands for the wait's sake. With something chosen for getting up, the decision made
    /// then is weighed on that tick, as any other is, and is the choice for getting up: what
    /// was weighed while its player could do nothing said only what to hold until then.
    ///
    /// Nor is anything decided when a move its contact cut short is over, before the contact
    /// is there to choose by or the tick the move would have been over had it touched
    /// nothing, whichever comes first ([`MoveSpan`]): as far as its player can know, it is
    /// still in its move. It goes on as it would in the move, the rest of its string pressed
    /// on schedule, and presses nothing else.
    ///
    /// Until something is weighed it goes by `glances`, what it read at a glance: the whole
    /// situation is read from what `lent` lends once it is, and goes by the same.
    fn act(&mut self, glances: &Glances, lent: &Lent, difficulty: &Difficulty) -> ButtonSet {
        let mine = lent.mine.moves;
        let me = &lent.sight.me;
        // What is under way is carried out against the enemy it was chosen against, wherever
        // the fight has turned its player since: toward that body, at that distance.
        let under_way_place = self.place_of(self.plan_against);
        let under_way = glances.at(under_way_place);
        if !self.outlasted_until_now(&me.body, difficulty) {
            let footing = glances.footing(under_way, me);
            let (mut held, progress) = self.execution.step_on(&footing, mine, Some(&self.verdicts));
            match progress {
                Progress::Busy => {
                    let move_contact = me.move_contact && glances.contact_known;
                    if self.may_weigh_a_cancel(move_contact, &me.body, difficulty) {
                        let reads = self.read_whole(glances, lent.sight, lent.mine, lent.theirs);
                        let under_way = reads.at(under_way_place);
                        if self.weigh_a_cancel(under_way, &reads, mine, difficulty) {
                            // The cancel's first buttons go in on this tick.
                            (held, _) = self.execution.step(&under_way.situation, mine, Some(&self.verdicts));
                        }
                    }
                    return held;
                }
                Progress::Entered => {
                    self.entered(true, me, under_way.reading.their_life_maximum, mine);
                    self.move_span.entered(self.tick, &me.body);
                    return held;
                }
                Progress::Following => {
                    self.follow(mine);
                    return held;
                }
                Progress::NotFollowed => {
                    // The move before it goes on, and nothing is decided.
                    self.entered(false, me, under_way.reading.their_life_maximum, mine);
                    return held;
                }
                Progress::NotEntered => self.entered(false, me, under_way.reading.their_life_maximum, mine),
                Progress::Done | Progress::GivenUp => self.look_for_the_mode(glances.mode, mine),
            }
        }
        // It is over. What comes next is decided against the enemy its player faces now.
        let mut whole = WholeReads::of(glances, lent);
        if self.still_cannot_act(me, glances.mode, mine) {
            return self.wait_to_get_up(&mut whole, difficulty);
        }
        if !self.interruption_is_known(difficulty) {
            return self.hold_meanwhile(glances, me, mine);
        }
        // From here on the whole situation is read.
        let reads = whole.get(self);
        let under_way = reads.at(under_way_place);
        let faced = reads.faced();
        let situation = &faced.situation;
        if self.cut_short_unknowingly(&situation.me.body, difficulty) {
            // The tick it is over on is one more tick of the move: the rest of its string
            // goes on being timed from here.
            self.execution.outlast();
            let (held, progress) = self.execution.step(&under_way.situation, mine, Some(&self.verdicts));
            if progress == Progress::Following {
                self.follow(mine);
            }
            return held;
        }
        // Something was chosen for getting up, and its player has come back where that was
        // weighed for and faces whom it was weighed against: what is decided now is the
        // choice for getting up. Otherwise it is dropped, and a decision is made as ever.
        // Either way it is weighed again on this tick: what was weighed while its player
        // could do nothing was weighed as if set about then, and the opening it saw is
        // shorter by now, the hazard it saw may be gone.
        let was_down = std::mem::take(&mut self.down);
        let for_getting_up = self
            .wake_up
            .take()
            .is_some_and(|chosen| chosen.fits(&situation.me, faced.against));
        if std::mem::take(&mut self.rising) {
            if for_getting_up {
                // Up, and seen to be: the choice is made and set about. The window open since
                // its player began to get up is its own.
                let decision = self.decide_now(faced, mine, difficulty);
                let set_about = self.set_about(decision, faced, mine, difficulty, true);
                self.keep_the_window_for(set_about, faced);
                let (held, _) = self.execution.step(situation, mine, Some(&self.verdicts));
                return held;
            }
            // The window was the dropped choice's, which was never set about.
            self.window = OutcomeWindow::default();
        }
        if was_down {
            // Back, with something chosen or with nothing in mind: either way what comes
            // next is decided as anything is, at its level's pace and as willing as it is.
            self.unprepared = false;
        }
        // Whatever was being done is over. While its player is still being hit, or held in a
        // guard, what it led to isn't: that is summed up with it once the player is free,
        // and what is decided until then has no window of its own.
        let still_paying = self.window.open && situation.me.body.move_type == MoveType::BeingHit;
        if !still_paying {
            self.close_window(reads);
        }
        // Free straight out of a hit, with something chosen for it: what it decides now is
        // the choice for getting up.
        let cut_short = self.ticks_since_a_contact_that_cut_it_short(&situation.me.body);
        if let (false, Some(ticks)) = (for_getting_up, cut_short) {
            // A choice after a contact that left the move over sooner than it would have
            // been is one that follows the contact: how soon is counted.
            self.counters.soonest_cancel_after_contact.note(ticks);
        }
        let decision = self.decide_now(faced, mine, difficulty);
        let kept = still_paying.then_some(self.window);
        self.start(decision, faced, mine, difficulty, for_getting_up);
        if let Some(kept) = kept {
            self.window = OutcomeWindow { outlived: true, ..kept };
        }
        let (held, _) = self.execution.step(situation, mine, Some(&self.verdicts));
        held
    }

    /// Whether the move under way touched, too lately for its contact to be there to choose
    /// by, and is over sooner than it would have been had it touched nothing, `body` being its
    /// player's: as far as its player can know on this tick, it is still in it. Never past
    /// the tick its catalog told it would be over on, never for a move whose length the
    /// catalog didn't tell, and never once a move made in the air has landed ([`MoveSpan`]).
    fn cut_short_unknowingly(&self, body: &BodySight, difficulty: &Difficulty) -> bool {
        let span = &self.move_span;
        span.would_go_on(self.tick, body)
            && self
                .own_events
                .a_contact_since_is_unknown(span.began_at, self.tick, difficulty.own_event_delay)
    }

    /// Whether a move that was outlasted is over at last on this tick, its contact now known,
    /// its untouched length past or its player landed, which it then is: what was under way
    /// needs no more carrying out, and nothing more is learned of it, since that was done as
    /// it ended.
    fn outlasted_until_now(&mut self, body: &BodySight, difficulty: &Difficulty) -> bool {
        let over = self.execution.is_outlasting() && !self.cut_short_unknowingly(body, difficulty);
        if over {
            self.execution.stop_outlasting();
        }
        over
    }

    /// How many ticks ago the move under way touched, when it did and is over sooner than
    /// it would have been had it touched nothing, `body` being its player's. `None` otherwise.
    fn ticks_since_a_contact_that_cut_it_short(&self, body: &BodySight) -> Option<u32> {
        let span = &self.move_span;
        if !span.would_go_on(self.tick, body) {
            return None;
        }
        self.own_events.ticks_since_a_contact_since(span.began_at, self.tick)
    }

    /// Whether its player can do nothing yet: it is helpless, or it was on the last tick and
    /// isn't free to act again ([`free_to_act`]). Between the two it lands out of a recovery,
    /// or finishes getting up, in a state that is no longer one of being hit and that nothing
    /// can be done in either: what it holds there changes nothing until it is free, and a
    /// decision made there would be made a few ticks before it could be acted on, on a sight
    /// that much older.
    fn still_cannot_act(&self, me: &OwnSight, mode: Option<u8>, mine: &MoveCatalog) -> bool {
        let in_a_move = me.body.move_type == MoveType::Attack;
        me.is_helpless() || (self.down && !free_to_act(me, mode, mine) && !in_a_move)
    }

    /// Whether the oldest interruption no choice has answered is there to choose by on this
    /// tick.
    fn interruption_is_known(&self, difficulty: &Difficulty) -> bool {
        self.own_events
            .interruption_is_known(self.tick, difficulty.own_event_delay)
    }

    /// One tick on which nothing is under way and its player can do nothing: it is being
    /// hit, lying down or held. No decision is made of what to do now, since nothing can be
    /// done. What is chosen is what to do when control comes back: it is weighed as any
    /// decision is, for its player as it will stand then, and kept. It is weighed once, and
    /// again only when something that could change it happens ([`outdates`](Self::outdates)):
    /// a start of its enemy's read, a hit, its enemy landing, something flying coming, its
    /// player getting up, or the choice kept for [`WAKE_UP_KEPT_TICKS`]. What it is kept on is kept with it, and saved with
    /// the player, so a rollback restores it. What is kept says what is held meanwhile
    /// ([`hold_meanwhile`](Self::hold_meanwhile)), because the tick control returns on is
    /// fought with whatever was held before that was seen. What is set about once control is
    /// back is weighed again on the tick it is seen back, since a choice weighed some ticks
    /// before is weighed for a moment that is gone. None of this is a decision yet: nothing
    /// is counted, noted or learned from until the choice for getting up is made.
    ///
    /// Nothing is weighed before the oldest interruption no choice has answered is there to
    /// choose by ([`OwnEvents`]). The first choice of a spell is made once the hit that began
    /// it is known, and answers every hit up to then. A hit that reaches its player later in
    /// the spell changes nothing that is kept until it is known in its turn: what was chosen
    /// before it stays and says what is held, also once control is back, until the hit is known
    /// and it is weighed again. Going into another state within the spell is no reason to weigh
    /// again: its player does that by itself, hit by hit and on its way to the floor. Nor is
    /// being turned to another enemy while the hit isn't known: what is kept stays a choice
    /// against the enemy it was weighed against, held with that enemy's side for its forward
    /// and back, and is weighed again, against the one faced, on the tick the hit is known. It
    /// is dropped when its enemy leaves the fight.
    ///
    /// Whether anything is chosen at all is drawn as the spell begins, as often as its level
    /// comes back with something in mind ([`Difficulty::wake_up_percent`]). When nothing
    /// is, nothing is weighed, and once control is back it decides as it does at any other
    /// time. With nothing chosen, drawn so or not chosen yet, it holds what it was holding
    /// when it was interrupted, and so with a move chosen, or a jump or a walk when what it
    /// was holding was a guard: a guard stays held through the guard's recovery, as a thumb
    /// stays where it was, which defends on and starts nothing.
    ///
    /// While its player is being hit, the action that led there isn't over: its window goes
    /// on being charged with what the hit takes. Once its player is no longer being hit,
    /// getting up or held and not hit yet, that action is summed up, and the window from
    /// there on is the one of what is chosen for getting up, whatever that comes to be by the
    /// time control is back: what the first tick of control comes to is its to answer for.
    /// The choice is made, set about and counted as a decision when its player is seen free.
    /// Hit again before that, control may have come and gone unseen: what was chosen by then
    /// is counted as it stands, and what the hit takes is charged to it.
    ///
    /// It goes by what it glanced at, `whole` reading the whole situation only where something
    /// is weighed or answered for.
    fn wait_to_get_up(&mut self, whole: &mut WholeReads, difficulty: &Difficulty) -> ButtonSet {
        let glances = whole.glances;
        let me = &whole.lent.sight.me;
        let mine = whole.lent.mine.moves;
        let faced = glances.faced();
        let footing = glances.footing(faced, me);
        let began = !std::mem::replace(&mut self.down, true);
        if began {
            // Whether it will have something in mind when this is over is its level's draw.
            self.unprepared = self.random.new_int(1, 100) > difficulty.wake_up_percent as i32;
        }
        let being_hit = me.body.move_type == MoveType::BeingHit;
        if being_hit && self.rising {
            self.rising = false;
            if let Some(WakeUpChoice {
                decision: chosen,
                against,
                ..
            }) = self.wake_up
            {
                // It answers for the hit as a choice against the enemy it was weighed against.
                let reads = whole.get(self);
                let read = reads.faced();
                let weighed_for = Read {
                    against,
                    ..*self.read_kept_against(against, read, reads).unwrap_or(read)
                };
                self.note_decision(&chosen, chosen.plan, chosen.kind, false, &weighed_for, true);
            }
        }
        let rises_now = !being_hit && !self.rising;
        if rises_now {
            self.rising = true;
            self.close_window_kept(whole);
        }
        if self.unprepared {
            self.wake_up = None;
            return Execution::held_for_on(self.held_before, &footing, mine);
        }
        // Weighed once, for the tick control comes back, it is weighed again only when something
        // that could change it happened since.
        let outdated = self.wake_up.is_some_and(|chosen| {
            let hazard = self.hazard_seen_by(whole, glances.faced);
            self.outdates(chosen, faced.reading.they_are_in_the_air, hazard, difficulty, rises_now)
        });
        // Turned to another enemy, what was chosen against the last is no choice any more:
        // nothing of it was set about, and it is weighed again against the one faced.
        let turned = self.wake_up.is_some_and(|chosen| chosen.against != faced.against);
        let hit_since = self
            .wake_up
            .is_some_and(|chosen| self.own_events.interrupted_after(chosen.weighed_at));
        let due = self.wake_up.is_none() || outdated || turned || hit_since;
        let weighs = due && self.interruption_is_known(difficulty);
        if weighs {
            let reads = whole.get(self);
            self.wake_up = Some(self.choose_for_getting_up(reads.faced(), mine, difficulty));
        }
        let Some(WakeUpChoice {
            decision: chosen,
            against,
            ..
        }) = self.wake_up
        else {
            return Execution::held_for_on(self.held_before, &footing, mine);
        };
        // What is kept stays with the enemy it was chosen against until it is weighed again:
        // turned to another enemy before that can be, its buttons are still held toward and
        // away from its own enemy, and the window open for it is that enemy's.
        if self.glance_kept_against(against, glances).is_none() {
            // Its enemy has left the fight: it is a choice against no one.
            self.wake_up = None;
            return Execution::held_for_on(self.held_before, &footing, mine);
        }
        if self.rising && (weighs || rises_now) {
            let reads = whole.get(self);
            let own = *self
                .read_kept_against(against, reads.faced(), reads)
                .expect("a whole read of every enemy glanced at");
            self.keep_the_window_for(SetAbout::of(&chosen), &own);
        }
        self.hold_meanwhile(glances, me, mine)
    }

    /// Sums up what the action that is over came to ([`close_window`](Self::close_window)),
    /// reading the whole situation only when a window is open.
    fn close_window_kept(&mut self, whole: &mut WholeReads) {
        if !self.window.open {
            // What summing up leaves of a window that isn't open.
            self.window = OutcomeWindow::default();
            return;
        }
        let reads = whole.get(self);
        self.close_window(reads);
    }

    /// What its player is seen to be coming of the hazards, with the enemy whose glance is at
    /// `place`, or with no one: the soonest to meet it, as the situation read whole says
    /// ([`soonest_hazard`]).
    fn hazard_seen_by(&self, whole: &WholeReads, place: Option<usize>) -> HazardSeen {
        let lent = whole.lent;
        let delay = whole.glances.delay;
        let seen = place.and_then(|place| Some((place, self.seen_late(place, delay)?)));
        let Some((place, seen)) = seen else {
            return HazardSeen::NONE;
        };
        let identity = self.enemies[place].identity;
        let shown = lent
            .sight
            .enemies
            .iter()
            .flatten()
            .find(|shown| shown.identity == identity);
        let watched = self.watched_of(place, lent.sight, delay, whole.glances.window_looked_for);
        let soonest = soonest_hazard(&seen, shown, lent.sight.me.area, delay as i32, &watched);
        let hazard = HazardSeen {
            hazard_in: soonest.map(|(ticks, _)| ticks),
            hazard_named: soonest.map_or(HazardIdentity::NONE, |(_, hazard)| hazard.identity),
        };
        #[cfg(debug_assertions)]
        if let Some(glance) = whole.glances.by_place[place].as_ref() {
            debug_assert_eq!(
                hazard.hazard_in, glance.whole.hazard_in,
                "the hazard the situation reads"
            );
            debug_assert_eq!(
                hazard.hazard_named, glance.whole.hazard_named,
                "the hazard the situation names"
            );
        }
        hazard
    }

    /// What it holds until it can choose what to do now: while its player can do nothing, and
    /// once free until the oldest interruption not answered is there to choose by. The tick
    /// control returns on is fought with whatever was held before that was seen, so what is
    /// kept for getting up says what that is
    /// ([`holds_what_was_kept`](Self::holds_what_was_kept)):
    ///
    /// - a guard kept is held;
    /// - a jump or a walk kept is held, unless a guard was held when its player was
    ///   interrupted: that guard stays held, and isn't let go in the middle of the attack it
    ///   guards;
    /// - a move kept holds nothing of its own: it goes on holding what it held when it was
    ///   interrupted, a guard, a walk or nothing.
    ///
    /// What is kept is held toward and away from the enemy it was chosen against. Whatever it
    /// was, what is set about is weighed again on the tick its player is seen free. That has
    /// a cost for a jump or a walk: it is under way on the tick control returns, before that
    /// weighing, on a choice up to a few ticks old. A move kept is always weighed afresh.
    ///
    /// It goes by what it glanced at with each enemy, its player being as `me` shows it.
    fn hold_meanwhile(&self, glances: &Glances, me: &OwnSight, mine: &MoveCatalog) -> ButtonSet {
        let held_kept = self
            .wake_up
            .filter(|chosen| self.holds_what_was_kept(chosen.decision.plan.action));
        if let Some(chosen) = held_kept {
            if let Some(own) = self.glance_kept_against(chosen.against, glances) {
                return Execution::held_for_on(chosen.decision.plan.action, &glances.footing(own, me), mine);
            }
        }
        Execution::held_for_on(self.held_before, &glances.footing(glances.faced(), me), mine)
    }

    /// The glance at `against`, as [`read_kept_against`](Self::read_kept_against) reads it.
    fn glance_kept_against<'g, 'lent>(
        &self,
        against: EnemyIdentity,
        glances: &'g Glances<'lent>,
    ) -> Option<&'g Glance<'lent>> {
        let faced = glances.faced();
        if against == faced.against {
            return Some(faced);
        }
        self.place_of(against)
            .and_then(|place| glances.by_place[place].as_ref())
    }

    /// Whether `kept`, chosen for getting up, is what is held until then rather than what was
    /// held when its player was interrupted ([`hold_meanwhile`](Self::hold_meanwhile)).
    fn holds_what_was_kept(&self, kept: Action) -> bool {
        let a_plain_action = !kept.is_move();
        let guarding_since_interrupted = self.held_before.is_guard();
        kept.is_guard() || (a_plain_action && !guarding_since_interrupted)
    }

    /// What the tick comes to with `against`, the enemy a choice kept for getting up was
    /// weighed against: `faced` when that is the enemy its player faces, and otherwise what
    /// is read of that enemy while it is in the fight. `None` when it has left.
    fn read_kept_against<'a, 'lent>(
        &self,
        against: EnemyIdentity,
        faced: &'a Read<'lent>,
        reads: &'a Reads<'lent>,
    ) -> Option<&'a Read<'lent>> {
        if against == faced.against {
            return Some(faced);
        }
        self.place_of(against).and_then(|place| reads.by_place[place].as_ref())
    }

    /// Weighs what to do when control comes back, as [`decide`](Self::decide) weighs any
    /// decision, for its player as it is taken to be then: free, with nothing under way to
    /// follow with a cancel; in the air where it is, when it is being hit in the air, and on
    /// its feet otherwise. Where the opponent is and what it was seen doing are as they are
    /// now.
    fn choose_for_getting_up(&mut self, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> WakeUpChoice {
        let situation = &read.situation;
        let me = &situation.me;
        // Out of a fall by the way that lands it on its feet, it is in the air for a few
        // ticks more and will have control on the ground.
        let lands_on_its_feet = mine
            .recovery()
            .ground
            .as_ref()
            .is_some_and(|way| me.body.state == way.to_state || me.previous_state == way.to_state);
        let in_the_air = me.body.state_type == StateType::Air && !lands_on_its_feet;
        let on_its_feet = BodySight {
            spot: Spot { y: 0, ..me.body.spot },
            motion: Motion::default(),
            state_type: StateType::Standing,
            ..me.body
        };
        let free = Situation {
            me: OwnSight {
                body: BodySight {
                    move_type: MoveType::Idle,
                    state_time: 0,
                    in_own_states: true,
                    ..if in_the_air { me.body } else { on_its_feet }
                },
                control: true,
                move_contact: false,
                move_hit: 0,
                ..*me
            },
            ..*situation
        };
        let cancels_made = std::mem::replace(&mut self.cancels_made, NO_MORE_CANCELS);
        let decision = self.decide(
            &Read {
                situation: free,
                ..*read
            },
            mine,
            difficulty,
        );
        self.cancels_made = cancels_made;
        WakeUpChoice {
            decision,
            in_the_air,
            against: read.against,
            weighed_at: self.tick,
            they_were_in_the_air: situation.they_are_in_the_air,
            shot_was_coming: situation.hazard_in.is_some(),
            shot_weighed: situation.hazard_named,
            weighed_rising: self.rising,
        }
    }

    /// Whether something that could change `chosen`, kept for getting up, happened since it was
    /// weighed, `they_are_in_the_air` and `hazard` being what is read of its enemy now: a start of the enemy's read
    /// since (a hit is told apart, and so is being turned to another enemy), the enemy landing,
    /// something flying read coming that wasn't, or another than the one that was, its player
    /// getting up, or
    /// [`WAKE_UP_KEPT_TICKS`] gone by.
    ///
    /// Getting up outdates it from the tick after the one its player began to: on that one,
    /// what led to the fall is summed up and learned from ([`close_window`](Self::close_window)),
    /// and both on one tick made it the dearest tick a computer player had. Getting up lasts
    /// longer than a tick, and the choice is for the tick it is over.
    fn outdates(
        &self,
        chosen: WakeUpChoice,
        they_are_in_the_air: bool,
        hazard: HazardSeen,
        difficulty: &Difficulty,
        rises_now: bool,
    ) -> bool {
        // A start is read as late as the level sees: on the tick of its sight and the delay.
        let delay = difficulty.observation_delay as u32;
        let started = self
            .record_of(chosen.against)
            .and_then(|record| record.last_commitment_at)
            .is_some_and(|seen_at| seen_at + delay > chosen.weighed_at);
        let landed = chosen.they_were_in_the_air && !they_are_in_the_air;
        // Something coming that wasn't, or something else than what was, as far as names tell.
        let another_shot = hazard.hazard_named.is_known() && !hazard.hazard_named.is_the_same_as(chosen.shot_weighed);
        let shot = hazard.hazard_in.is_some() && (!chosen.shot_was_coming || another_shot);
        let rising = self.rising && !chosen.weighed_rising && !rises_now;
        let kept_long = self.tick.saturating_sub(chosen.weighed_at) >= WAKE_UP_KEPT_TICKS;
        started || landed || shot || rising || kept_long
    }

    /// Stops acting, as between rounds: what it was doing is dropped, what it learned is kept.
    fn rest(&mut self) {
        self.execution.stop();
        self.fall.stop();
        self.own_events.stop();
        self.fall_costs.round_ended();
        self.wake_up = None;
        self.rising = false;
        self.down = false;
        for record in &mut self.enemies {
            record.held.stop();
            record.my_last_hit = None;
        }
        self.unprepared = false;
        self.held_before = Action::Wait;
        self.window = OutcomeWindow::default();
        self.cancels_made = 0;
        self.cancel_weighed = false;
        self.move_span = MoveSpan::default();
        self.starting = None;
        self.awaited = None;
    }

    /// Starts its own character afresh when `mine` isn't the catalog it knew: what it knew of
    /// its own moves was another character's. What it keeps of its enemies is worked out with
    /// each one's record, and nothing of its own is forgotten for whom it faces: the attacks it
    /// started lately are its own, and rest as they did.
    fn know_my_character(&mut self, mine: &MoveCatalog) {
        let first = self.tick == 1;
        if first || self.my_digest != mine.digest() {
            self.my_digest = mine.digest();
            // What its falls cost was this character's to pay: another's falls are its own.
            self.fall_costs = FallCosts::default();
            self.experiences = MoveExperiences::default();
            self.attempts = OwnAttempts::default();
            // The states counted are this character's, and mean nothing of another.
            self.recent_starts = RecentStarts::default();
            self.other_outcomes = OtherOutcomes::default();
            self.starting = None;
            self.awaited = None;
        }
    }

    /// Takes in the enemy whose record is at `place` as it was seen `delay` ticks ago: what
    /// it began to commit to. Says what situation this is with it, as `reading` has it and
    /// `me` shows its own player.
    #[allow(clippy::too_many_arguments)]
    fn watch(
        &mut self,
        place: usize,
        reading: &TickReading,
        me: &OwnSight,
        seen: Option<BodySight>,
        delay: u32,
        theirs: BriefedCatalog,
        my_brief: &CharacterBrief,
    ) -> TacticalContext {
        let seen_at = self.tick.saturating_sub(delay);
        let learns = self.policy.learns();
        let level = self.level;
        let record = &mut self.enemies[place];
        // What stays up in the air begins its attacks up there, as others do on their feet.
        let stays_up = reading.they_are_aloft;
        let begun = match (&record.last_seen, &seen) {
            (Some(before), Some(now)) if stays_up => begun_staying_up(before, now, theirs.moves),
            (Some(before), Some(now)) => commitment_begun(before, now, theirs.moves),
            _ => None,
        };
        if let (Some(seen), true) = (&seen, learns) {
            // What it began, it began in the situation of the tick the sight is of.
            if let Some(then) = record.past_situations.ago(delay) {
                if record.habits.watch(then, seen, begun, stays_up) {
                    // Every situation borrows from how the opponent plays over all of them.
                    record.ready_all_shares(theirs.brief, level);
                }
            }
        }
        record.last_seen = seen;
        if begun.is_some_and(|begun| begun != Commitment::Guard) {
            record.last_commitment_at = Some(seen_at);
        }
        let near = reading.gap <= my_brief.useful_reach + reading.their_front + NEAR_MARGIN;
        let after_their_move = record
            .last_commitment_at
            .is_some_and(|at| seen_at.saturating_sub(at) <= AFTER_THEIR_MOVE_TICKS);
        TacticalContext::new(near, after_their_move, is_on_the_back_foot(me))
    }

    /// Adds what the last tick took and lost to what the action under way is coming to, and
    /// takes note of a hit of the player's own move.
    fn account(&mut self, sight: &Sight) {
        let window = &mut self.window;
        if !window.open {
            return;
        }
        // Most ticks nothing is taken or lost, and nothing is divided.
        // What the enemy the action was chosen against lost to it, and no one else's loss.
        if let Some(against) = sight.enemy(window.against).filter(|against| against.damage_dealt != 0) {
            let dealt = thousandths_of(against.damage_dealt, against.life_maximum);
            window.dealt += dealt;
            let as_a_cancel = self.execution.is_running() && self.execution.plan().preparation == Preparation::Cancel;
            self.counters.cancels_dealt += if as_a_cancel { dealt.max(0) as u32 } else { 0 };
        }
        if sight.damage_taken != 0 {
            window.taken += thousandths_of(sight.damage_taken, sight.me.life_maximum);
        }
        window.touched |= sight.me.move_contact;
        window.move_touched |= sight.me.move_contact;
        let in_a_move = self.execution.is_running() && !window.outlived;
        window.open_ticks += (in_a_move && !window.move_touched) as i32;
    }

    /// Follows the attacks it began through one tick of its own player, and learns from those
    /// that came to an end.
    fn follow_attempts(&mut self, sight: &Sight) {
        let mut ended = [None; ATTEMPTS_FOLLOWED];
        let mut count = 0;
        self.attempts.follow(sight, |outcome| {
            ended[count] = Some(outcome);
            count += 1;
        });
        for outcome in ended.into_iter().flatten() {
            self.attempt_ended(outcome);
        }
    }

    /// An attack it began touched, missed or was cut short: how often it touches is learned
    /// of the enemy it was begun against where it was begun, from the first two.
    fn attempt_ended(&mut self, outcome: AttemptOutcome) {
        let AttemptOutcome {
            index,
            cell,
            promised,
            end,
            judged,
            against,
            fired,
        } = outcome;
        let touched = end == AttemptEnd::Touched;
        let counters = &mut self.counters;
        counters.attempts_touched += touched as u32;
        counters.attempts_missed += (end == AttemptEnd::Missed) as u32;
        counters.attempts_cut_short += (end == AttemptEnd::CutShort) as u32;
        counters.fired_seen_through += (fired && end != AttemptEnd::CutShort) as u32;
        if let (Some(place), false) = (self.place_of(against), end == AttemptEnd::CutShort) {
            self.enemies[place]
                .contact
                .touched_or_missed(index, cell, TouchedBy::of(fired), promised, touched);
        }
        if judged && self.window.open {
            self.window.contact = match end {
                AttemptEnd::Touched => ContactSeen::Touched,
                AttemptEnd::Missed => ContactSeen::Missed,
                AttemptEnd::CutShort => ContactSeen::CutShort,
            };
        }
    }

    /// The move at `index`, an attack chosen with a guess of its touching, was entered:
    /// following it begins.
    fn begin_attempt(&mut self, index: u16, mine: &MoveCatalog) {
        let plan = self.execution.plan();
        if plan.action != Action::Move(index) || !plan.contact.is_made() {
            return;
        }
        let Some(profile) = mine.moves().get(index as usize) else {
            return;
        };
        let Some(attack) = mine.attack_of(profile) else {
            return;
        };
        let attempted = AttemptedAttack {
            index,
            entered_state: profile.state,
            attack_state: attack.state,
            active_until: attack.active_until().clamp(0, u16::MAX as i32) as u16,
            fired: attack.kind == AttackKind::Projectile,
        };
        let window = &mut self.window;
        let judged = window.open && !window.outlived && window.judged_move == Some(index);
        if judged {
            window.contact = ContactSeen::Awaited;
        }
        let mut attempts = self.attempts;
        let let_go = attempts.begin(attempted, &plan.contact, self.plan_against, judged);
        self.attempts = attempts;
        if let Some(let_go) = let_go {
            self.attempt_ended(let_go);
        }
    }

    /// Sums up what the action that is over came to, and learns from it: how its player
    /// stands by now is how it stands with the enemy the action was chosen against.
    fn close_window(&mut self, reads: &Reads) {
        let window = std::mem::take(&mut self.window);
        if !window.open {
            return;
        }
        let read = reads.at(self.place_of(window.against));
        let situation = &read.situation;
        let actual = OutcomeParts {
            dealt: window.dealt,
            taken: window.taken,
            open_ticks: window.open_ticks,
            power_spent: (window.power_at_start - situation.me.power).max(0),
            standing_gained: Self::space(read) - window.space_at_start,
        }
        .worth();
        if window.finishing {
            self.counters.outcomes += 1;
            return;
        }
        // What a move came to is learned of that move only: when the place it held among its
        // experiences was given up to another move meanwhile, it is dropped.
        if let Some(index) = window.entered_move {
            self.experiences
                .finished(index, window.dealt - window.dealt_before, window.move_touched);
        }
        self.count_the_follow_up(&window);
        // What setting about the move came to beyond what was expected of it once what came
        // of its reach is seen: a miss isn't learned once as a miss and once more as a loss.
        // While what it fired is still out, that isn't seen, and nothing is learned.
        let given_contact = match window.contact {
            ContactSeen::NotGuessed | ContactSeen::CutShort => Some(0),
            ContactSeen::Touched => Some(window.given_contact.if_touching as i32),
            ContactSeen::Missed => Some(window.given_contact.if_missing as i32),
            ContactSeen::Awaited => None,
        };
        if let (Some(index), Some(given_contact)) = (window.judged_move, given_contact) {
            self.experiences
                .came_to(index, actual - window.expected_as_measured - given_contact);
        }
        self.attempts.forget_judged();
        // How the action fared is learned of the enemy it was chosen against, while a record
        // of that enemy is kept.
        if let (Some(place), true) = (self.place_of(window.against), self.policy.learns()) {
            self.enemies[place]
                .values
                .learn(window.context, window.kind as usize, window.expected, actual);
        }
        self.counters.outcomes += 1;
        self.notes.outcome = OutcomeNote {
            against: window.against,
            context: window.context,
            kind: window.kind,
            expected: window.expected,
            came_to: actual,
            dealt: window.dealt,
            taken: window.taken,
        };
    }

    /// How well the player stands, as `read` has it: the nearer the range its quick attacks
    /// reach from, the better.
    fn space(read: &Read) -> i32 {
        let situation = &read.situation;
        let wanted = read.my_brief.useful_reach + situation.their_front;
        OutcomeParts::standing_worth(situation.gap, wanted)
    }

    fn planner<'a>(
        &'a self,
        read: &'a Read<'a>,
        mine: &'a MoveCatalog,
        difficulty: &'a Difficulty,
        rested: &'a Rested,
        rested_moves: &'a RestedMoves,
    ) -> Planner<'a> {
        // What is weighed against an enemy is weighed with what is kept of that enemy.
        let them = self.record_of(read.against).unwrap_or(self.record_faced());
        let Read { situation, context, .. } = read;
        let context = *context;
        Planner {
            situation,
            context,
            mine,
            my_brief: read.my_brief,
            their_brief: read.their_brief,
            their_moves: (self.expected.enemy() == Some(them.identity)).then_some(&self.expected),
            difficulty,
            experiences: &self.experiences,
            contact: &them.contact,
            retrying: self.retry.is_due(self.tick),
            values: self.policy.learns().then_some(&them.values),
            their_shares: them.shares[context.index()],
            my_life: LifeScale::of(situation.me.life_maximum),
            their_life: LifeScale::of(situation.their_life_maximum),
            // What follows a contact is weighed once the contact is known: until then
            // nothing is weighed that follows the state its player is in, whichever state
            // the contact left it in.
            cancels_made: if self
                .own_events
                .a_contact_is_unknown(self.tick, difficulty.own_event_delay)
            {
                NO_MORE_CANCELS
            } else {
                self.cancels_made
            },
            rotation: self.rotation,
            uses_modes: !self.ignores_modes,
            rested,
            rested_moves,
            willing: self.willingness,
            caution_spent: self.caution.is_spent(),
            tick: self.tick,
            // Take-offs are priced by what was learned of the enemy weighed against.
            landing_rates: self.landing_rates_against(read.against, difficulty),
            their_stand: read.their_stand,
            verdicts: &self.verdicts,
        }
    }

    /// The attacks that rest on this tick.
    fn rested(&self, mine: &MoveCatalog) -> Rested {
        let mut rested = Rested::nothing();
        self.rest_into(mine, &mut rested);
        rested
    }

    /// [`rested`](Self::rested), worked out into `rested`, which holds nothing yet: built where
    /// it is kept, as each step or a return by value would copy its thousands of bytes.
    fn rest_into(&self, mine: &MoveCatalog, rested: &mut Rested) {
        self.recent_starts.count_into(self.tick, &self.rest_rule, rested);
        rested.know_catalog(mine);
        rested.know_held(&self.held_directions, self.tick);
        rested.know_changes(&self.held_changes);
        rested.read_commands_ahead(mine);
    }

    fn decide(&mut self, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> Decision {
        // Every choice is weighed here, for now or for getting up: it answers every
        // interruption up to now, and how soon after the oldest of those it came is counted.
        if let Some(ticks) = self.own_events.ticks_since_unanswered(self.tick) {
            self.counters.soonest_choice_after_interruption.note(ticks);
        }
        self.own_events.answer();
        let mut random = self.random;
        let mut rested = Rested::nothing();
        self.rest_into(mine, &mut rested);
        let rested_moves = self.other_outcomes.resting_with(&rested);
        self.willingness = self.willingness.renewed(self.tick, difficulty, &mut random);
        let mut approach = self.approach;
        let step = approach.step(&self.approach_sight(read, mine, difficulty));
        self.approach = approach;
        let planner = self.planner(read, mine, difficulty, &rested, &rested_moves);
        let decision = match planner.approach(step) {
            Some(decision) => decision,
            None => planner.decide(&mut random),
        };
        self.random = random;
        let cells = decision.cells;
        self.counters.cells_weighed = self.counters.cells_weighed.wrapping_add(cells.weighed as u32);
        self.counters.cells_unmeasured = self.counters.cells_unmeasured.wrapping_add(cells.unmeasured as u32);
        let moves = mine.moves().len().max(1) as u16;
        self.rotation = (self.rotation + 1) % moves;
        decision
    }

    /// What coming in on the enemy `read` is of goes by at this decision.
    fn approach_sight(&self, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> ApproachSight {
        let situation = &read.situation;
        let me = &situation.me;
        let seen_soon = match situation.threat {
            Threat::Incoming { ticks, .. } | Threat::UnderWay { ticks, .. } => {
                ticks <= difficulty.decision_interval as i32 && situation.threat_weight >= SURE
            }
            _ => false,
        };
        ApproachSight {
            tick: self.tick,
            enemy: read.against,
            gap: situation.body_gap(),
            destination: approach_destination(
                mine,
                &self.verdicts,
                &self.experiences,
                me.power,
                me.size.front as i32,
                difficulty,
            ),
            free_on_the_ground: can_walk(me),
            they_come_in: situation.closing > 0,
            lands_before_next: seen_soon,
            defends: self.willingness.defends,
        }
    }

    /// Decides what to do now its player is free: as [`decide`](Self::decide) does, or with
    /// the candidate whoever measures the planner asked for in the place of its own pick.
    fn decide_now(&mut self, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> Decision {
        match self.start_instead.take() {
            None => self.decide(read, mine, difficulty),
            Some(place) => self.decide_instead(place, read, mine, difficulty),
        }
    }

    /// Sets about what was decided, and opens the window what it comes to is summed up in.
    /// `for_getting_up` says the decision is one chosen for when control comes back.
    fn start(
        &mut self,
        decision: Decision,
        read: &Read,
        mine: &MoveCatalog,
        difficulty: &Difficulty,
        for_getting_up: bool,
    ) {
        let set_about = self.set_about(decision, read, mine, difficulty, for_getting_up);
        self.window = self.window_for(set_about, read);
    }

    /// Sets about what was decided, and says what that is. A motion is drawn for once: as
    /// often as the level says, the hands slip, and only its last frame goes in: its buttons,
    /// on the tick the motion would have ended, when the decision took them for a move, and
    /// otherwise its directions, held through the motion. What is set about is then what the
    /// decision took that for: it is tried, rested and summed up as if it had been picked,
    /// and nothing of the move that was meant is learned, since its buttons never went in.
    fn set_about(
        &mut self,
        decision: Decision,
        read: &Read,
        mine: &MoveCatalog,
        difficulty: &Difficulty,
        for_getting_up: bool,
    ) -> SetAbout {
        // What is set about now ends a take-off not yet made, and a take-off picked opens one,
        // against the enemy it was weighed against: one with no record has nowhere to be counted.
        if self.learns_landings(difficulty) {
            let place = self.place_of(read.against);
            self.landing_at_a_decision(decision.landing, place, mine, &read.my_brief.jump);
        }
        let mut set_about = SetAbout::of(&decision);
        let slipped = decision.complex && self.random.new_int(1, 100) > difficulty.recipe_success_percent as i32;
        self.starting = decision.start;
        if slipped {
            let slip = decision.slip;
            set_about = SetAbout {
                plan: slip.plan,
                kind: slip.plan.action.kind(mine) as u8,
                given_contact: self.given_contact_of(&slip.plan, read, mine, difficulty),
            };
            self.starting = slip.start;
        }
        set_about.plan.string = self.as_its_hands_get(set_about.plan.string, difficulty);
        // What is set about is what spends the retries: not a move the hands slipped on, and
        // what its buttons are taken for as what it was weighed as.
        self.retry.set_about(self.tick, &set_about.plan.contact);
        let (meant, done) = (decision.plan, set_about.plan.action);
        self.finishing.decided(meant, done, &mut self.counters);
        let SetAbout { plan, kind, .. } = set_about;
        self.note_decision(&decision, plan, kind, slipped, read, for_getting_up);
        // What it holds from here is charged as what it was chosen as: nothing for a
        // response needed now, or for what was chosen while its player could do nothing; and
        // nothing either for idle weighed only because nothing engaging was left, which is
        // forced and counted apart.
        let free = !read.situation.me.is_helpless();
        let forced = decision.caution.nothing_engaging.is_some();
        self.caution_charge = match (free && !decision.caution.needed_now, self.willingness.attacks) {
            (false, _) => CautionCharge::Nothing,
            (true, true) if forced => CautionCharge::Relief,
            (true, true) => CautionCharge::Caution,
            (true, false) => CautionCharge::Hesitation,
        };
        self.plan_against = read.against;
        let as_a_cancel = plan.preparation == Preparation::Cancel;
        if as_a_cancel {
            // Chosen with the move before it under way: its contact was known by then.
            self.cancels_made += 1;
            self.counters.cancels_tried += 1;
            self.counters.cancels_confirmed += 1;
        } else {
            self.cancels_made = 0;
        }
        self.cancel_weighed = false;
        self.counters.moves_tried += plan.action.is_move() as u32;
        self.awaited = match plan.action {
            Action::Move(index) => Some(index),
            _ => None,
        };
        match (slipped, decision.plan.action) {
            // Hands that would hold down through it, where that could start what rests, hold
            // nothing, waiting through the motion as the slip was weighed.
            (true, Action::Move(meant)) if decision.slip.holds_nothing => {
                let ticks = mine.moves().get(meant as usize).map_or(0, |profile| {
                    let frames = mine.frames_of(profile).iter();
                    frames.map(|frame| frame.ticks.max(1) as u32).sum()
                });
                let held = ticks.max(difficulty.decision_interval as u32).min(u8::MAX as u32) as u8;
                self.execution.start(plan, held)
            }
            // The hands go about the motion that was meant, and get it wrong.
            (true, Action::Move(meant)) => {
                self.execution
                    .start_fumbling(meant, decision.plan.preparation, plan, difficulty.decision_interval)
            }
            _ => self.execution.start(plan, difficulty.decision_interval),
        }
        self.move_span = MoveSpan::told_of(plan.action, mine);
        set_about
    }

    /// What `plan`, weighed against the enemy of `read` on this tick, would have been expected
    /// to come to had its move been sure to touch, and sure to miss.
    fn given_contact_of(&self, plan: &Plan, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> GivenContact {
        let rested = self.rested(mine);
        let rested_moves = self.other_outcomes.resting_with(&rested);
        self.planner(read, mine, difficulty, &rested, &rested_moves)
            .given_contact(plan)
    }

    /// `string` as far as its hands get it: each move of it whose buttons are a motion is
    /// drawn for as a plan's own move is, and the first one they get wrong ends the string
    /// there, since nothing would come of its buttons and what was to follow it follows
    /// nothing.
    fn as_its_hands_get(&mut self, mut string: FollowUps, difficulty: &Difficulty) -> FollowUps {
        for place in 0..string.len() {
            let is_a_motion = string.get(place).is_some_and(|follow_up| follow_up.is_a_motion);
            if is_a_motion && self.random.new_int(1, 100) > difficulty.recipe_success_percent as i32 {
                string.cut_to(place);
                self.counters.slips += 1;
                break;
            }
        }
        string
    }

    /// Counts `decision` as acted on, with `plan` as what was set about, and leaves the note
    /// of it. A decision is counted when it is acted on: a cancel weighed and not taken is no
    /// decision, and whoever reads the note at each count reads this one.
    fn note_decision(
        &mut self,
        decision: &Decision,
        plan: Plan,
        kind: u8,
        slipped: bool,
        read: &Read,
        for_getting_up: bool,
    ) {
        self.counters.decisions += 1;
        self.counters.wake_up_choices += for_getting_up as u32;
        let helpless = read.situation.me.is_helpless();
        self.counters.decisions_helpless += helpless as u32;
        self.counters.decisions_free += !helpless as u32;
        self.counters.decisions_with_a_rest += (decision.rested.attacks > 0) as u32;
        self.counters.decisions_ranged_rested += decision.rested.ranged as u32;
        self.counters.decisions_all_rested += decision.rested.everything as u32;
        self.counters.decisions_changed_by_learning += decision.differs_from_unlearned as u32;
        self.counters.runners_up_picked += decision.runner_up as u32;
        self.counters.slips += slipped as u32;
        if !helpless {
            self.count_what_caution_did(&decision.caution);
        }
        self.notes.decision = DecisionNote {
            against: read.against,
            context: read.context,
            plan,
            kind,
            runner_up: decision.runner_up,
            differs_from_unlearned: decision.differs_from_unlearned,
            slipped,
            candidates_weighed: decision.candidates_weighed,
            rested: decision.rested,
            hesitated: !self.willingness.attacks,
            off_guard: !self.willingness.defends,
            helpless,
            for_getting_up,
        };
    }

    /// Counts what the allowance for caution did at a free decision.
    fn count_what_caution_did(&mut self, caution: &CautionNote) {
        let counters = &mut self.counters;
        counters.responses_needed_now += caution.needed_now as u32;
        counters.decisions_caution_spent += caution.spent as u32;
        match caution.picked_instead {
            Some(PickedInstead::Attack) => counters.picked_instead_attack += 1,
            Some(PickedInstead::WalkingIn) => counters.picked_instead_walking_in += 1,
            Some(PickedInstead::Other) => counters.picked_instead_other += 1,
            None => {}
        }
        match caution.nothing_engaging {
            Some(NothingEngaging::WithinReach) => counters.nothing_engaging_within_reach += 1,
            Some(NothingEngaging::NoWayNearer) => counters.nothing_engaging_no_way_nearer += 1,
            Some(NothingEngaging::ModeLeavesNothing) => counters.nothing_engaging_mode_leaves_nothing += 1,
            Some(NothingEngaging::ModeWithoutWayOut) => counters.nothing_engaging_mode_without_way_out += 1,
            None => {}
        }
    }

    /// A window just opened for `set_about`, chosen in the situation and against the enemy
    /// of `read`.
    fn window_for(&self, set_about: SetAbout, read: &Read) -> OutcomeWindow {
        let SetAbout { plan, kind, .. } = set_about;
        let situation = &read.situation;
        OutcomeWindow {
            open: true,
            against: read.against,
            kind: kind.min(Action::KINDS as u8 - 1),
            context: read.context,
            expected: plan.expected,
            entered_move: None,
            judged_move: match plan.action {
                Action::Move(index) => Some(index),
                _ => None,
            },
            expected_as_measured: plan.expected - plan.from_experience,
            dealt: 0,
            taken: 0,
            open_ticks: 0,
            touched: false,
            dealt_before: 0,
            move_touched: false,
            follow_up_chip: None,
            power_at_start: situation.me.power,
            space_at_start: Self::space(read),
            outlived: false,
            given_contact: set_about.given_contact,
            contact: ContactSeen::NotGuessed,
            finishing: plan.finishing,
        }
    }

    /// Makes the window open while its player gets up the one of `set_about`, which is what
    /// is chosen for getting up by now: with what happened in it so far, which is as much
    /// the new choice's as it was the last one's, since neither was set about yet. A window
    /// is opened when none is, and when the one open is of a choice against another enemy,
    /// whose account is no part of this one's.
    fn keep_the_window_for(&mut self, set_about: SetAbout, read: &Read) {
        let fresh = self.window_for(set_about, read);
        let open = self.window;
        self.window = if open.open && open.against == read.against {
            OutcomeWindow {
                against: open.against,
                dealt: open.dealt,
                taken: open.taken,
                open_ticks: open.open_ticks,
                touched: open.touched,
                power_at_start: open.power_at_start,
                space_at_start: open.space_at_start,
                ..fresh
            }
        } else {
            fresh
        };
    }

    /// The mode the move at `index` enters, when it is the move one of its character's modes
    /// is entered by: the mode's place among them.
    fn mode_entered_by(&self, index: u16, mine: &MoveCatalog) -> Option<u8> {
        if self.ignores_modes {
            return None;
        }
        let place = mine.modes().iter().position(|mode| mode.entered_by == index)?;
        Some(place as u8)
    }

    /// A move is over: when it was one that enters a mode, whether its player is in that
    /// mode now, `mode` as its situation says, is what its buttons came to, unless they were
    /// pressed into a freeze.
    fn look_for_the_mode(&mut self, mode: Option<u8>, mine: &MoveCatalog) {
        let Some(index) = self.window.entered_move else {
            return;
        };
        if self.execution.pressed_into_a_freeze() {
            return;
        }
        if let Some(place) = self.mode_entered_by(index, mine) {
            self.experiences.tried(index, mode == Some(place));
        }
    }

    /// The buttons of the move at `index` were pressed, and led to its state or didn't: for a
    /// move whose power need or cost couldn't be read, with the level of the bar its player
    /// had when it was chosen, which says at what levels it is tried again.
    fn tried(&mut self, index: u16, entered: bool, me: &OwnSight, mine: &MoveCatalog) {
        let unread = mine
            .moves()
            .get(index as usize)
            .is_some_and(|profile| mine.power_is_unread(profile));
        if !unread {
            return self.experiences.tried(index, entered);
        }
        let window = &self.window;
        let power = if window.open && !window.outlived {
            window.power_at_start
        } else {
            me.power
        };
        self.experiences.tried_with_power(index, entered, level_shown(power));
    }

    /// The buttons of the move under way led to its state, or didn't. `me` is its own player
    /// as it sees it, and `their_life_maximum` the life of the enemy it was chosen against.
    fn entered(&mut self, entered: bool, me: &OwnSight, their_life_maximum: i32, mine: &MoveCatalog) {
        let Action::Move(index) = self.execution.plan().action else {
            return;
        };
        self.finishing.came_to(index, entered, &mut self.counters);
        if self.execution.follows_its_string() {
            return self.followed(entered, index, me, their_life_maximum, mine);
        }
        // A move that enters a mode came to something when its player is in the mode, which
        // is looked for once it is over. Buttons pressed into a freeze teach nothing, of their
        // coming out or of the move's touching.
        let pressed_into_a_freeze = self.execution.pressed_into_a_freeze();
        let waits_for_the_mode = entered && self.mode_entered_by(index, mine).is_some();
        if !(pressed_into_a_freeze || waits_for_the_mode) {
            self.tried(index, entered, me, mine);
        }
        if entered && !pressed_into_a_freeze {
            self.begin_attempt(index, mine);
        }
        // Buttons that led nowhere started nothing. What is counted is what came out.
        self.awaited = None;
        let started = self.start_judged(entered, &me.body);
        if let Some(started) = started {
            self.recent_starts.note(started, self.tick);
            self.counters.attacks_started += 1;
        }
        if entered {
            self.counters.moves_entered += 1;
            let as_a_cancel = self.execution.plan().preparation == Preparation::Cancel;
            self.counters.cancels_entered += as_a_cancel as u32;
        }
        if self.window.outlived {
            // The window is an earlier action's.
            return;
        }
        if entered {
            self.window.entered_move = Some(index);
        } else {
            // Buttons that led nowhere are counted as that, and say nothing of the move.
            self.window.judged_move = None;
        }
    }

    /// What is left to count of the start the move under way was set about as, now that its
    /// buttons are judged to have led to its state, `entered`, or not: the start is taken, and
    /// given back only when its entry happened and wasn't seen. An entry that is seen is
    /// counted then ([`see_its_own_start`](Self::see_its_own_start)), so one still waiting
    /// here wasn't seen since its buttons went in. Its player gone through the state and out
    /// of it again, `body` showing it in another, entered it unseen: that is a start. Its
    /// player still in that state, as when a move is pressed as a cancel in the very state it
    /// leads to, is in the state it was in before the buttons: that proves no new start, and
    /// the entry that follows, when one does, is counted as it is seen, once.
    fn start_judged(&mut self, entered: bool, body: &BodySight) -> Option<AttackStart> {
        let start = self.starting.take()?;
        (entered && body.state != start.state).then_some(start)
    }

    /// The buttons of the next move of its string began on this tick, as its plan set them:
    /// the move at hand is that one from here on.
    fn follow(&mut self, mine: &MoveCatalog) {
        let action = self.execution.plan().action;
        let Action::Move(index) = action else {
            return;
        };
        self.cancels_made += 1;
        self.cancel_weighed = false;
        // What its catalog says of how long it lasts was there when the plan was made.
        self.move_span.told = MoveSpan::told_of(action, mine).told;
        self.counters.cancels_tried += 1;
        self.counters.cancels_precommitted += 1;
        self.counters.moves_tried += 1;
        self.awaited = Some(index);
        self.starting = AttackStart::of_catalog(action, mine);
    }

    /// The buttons of the move at `index`, which its plan said follows the move before it,
    /// led to its state, or didn't. The window stays the one of the plan: a string is one
    /// action, and what it comes to is summed up once.
    ///
    /// Whether these buttons lead to that state is learned where they could: when the
    /// state was entered, or when it wasn't although the move before had touched. Buttons
    /// that went in after a miss say nothing of the move, nor do buttons pressed into a freeze.
    fn followed(&mut self, entered: bool, index: u16, me: &OwnSight, their_life_maximum: i32, mine: &MoveCatalog) {
        if (entered || self.window.move_touched) && !self.execution.pressed_into_a_freeze() {
            self.tried(index, entered, me, mine);
        }
        self.awaited = None;
        let started = self.start_judged(entered, &me.body);
        if let Some(started) = started {
            self.recent_starts.note(started, self.tick);
            self.counters.attacks_started += 1;
        }
        if !entered {
            self.counters.follow_ups_never_came_out += 1;
            return;
        }
        self.counters.moves_entered += 1;
        self.counters.cancels_entered += 1;
        if self.window.outlived {
            return;
        }
        // The move before it is over: what was dealt until now was that one's.
        let window = self.window;
        if let Some(before) = window.entered_move {
            self.experiences
                .finished(before, window.dealt - window.dealt_before, window.move_touched);
        }
        self.count_the_follow_up(&window);
        let chip = mine
            .moves()
            .get(index as usize)
            .and_then(|profile| mine.attack_of(profile))
            .map_or(0, |attack| attack.guard_damage);
        let their_life = LifeScale::of(their_life_maximum);
        self.window = OutcomeWindow {
            entered_move: Some(index),
            dealt_before: window.dealt,
            move_touched: false,
            follow_up_chip: Some(their_life.thousandths(chip)),
            ..window
        };
    }

    /// Counts what became of the move that ran in `window`, when it was one its plan said
    /// follows another: guarded, when it touched and took no more than a guard lets
    /// through, and come out otherwise.
    fn count_the_follow_up(&mut self, window: &OutcomeWindow) {
        let Some(chip) = window.follow_up_chip else {
            return;
        };
        let guarded = window.move_touched && window.dealt - window.dealt_before <= chip;
        self.counters.follow_ups_guarded += guarded as u32;
        self.counters.follow_ups_came_out += !guarded as u32;
    }

    /// Whether a cancel may be weighed on this tick ([`weigh_a_cancel`](Self::weigh_a_cancel)),
    /// `move_contact` being whether the situation says its move touched, which it does once
    /// that is there to choose by, and `body` its own player's.
    fn may_weigh_a_cancel(&self, move_contact: bool, body: &BodySight, difficulty: &Difficulty) -> bool {
        self.execution.is_running()
            && move_contact
            && self.interruption_is_known(difficulty)
            && !self.cancel_weighed
            && self.cancels_made < difficulty.cancels
            && body.state_type != StateType::LyingDown
    }

    /// When the move under way touched the opponent long enough ago for its level to have
    /// taken that in, weighs following it with another, once, with what is known on that
    /// tick, and starts on that when one is chosen, which it says. The move under way goes
    /// on otherwise: a move that is over by then, or can no longer be followed, isn't.
    fn weigh_a_cancel(&mut self, read: &Read, reads: &Reads, mine: &MoveCatalog, difficulty: &Difficulty) -> bool {
        let situation = &read.situation;
        if !self.may_weigh_a_cancel(situation.me.move_contact, &situation.me.body, difficulty) {
            return false;
        }
        self.cancel_weighed = true;
        if let Some(ticks) = self.own_events.ticks_since_contact(self.tick) {
            self.counters.soonest_cancel_after_contact.note(ticks);
        }
        // A cancel follows the move under way, against the enemy that move was chosen against.
        let decision = self.decide(read, mine, difficulty);
        if decision.plan.preparation != Preparation::Cancel {
            return false;
        }
        self.close_window(reads);
        self.start(decision, read, mine, difficulty, false);
        self.cancel_weighed = true;
        true
    }

    /// Folds everything it holds into numbers, for telling two computer players apart: two
    /// that fold the same play the same from here.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.tick);
        fold(self.level as u32 | (self.policy.learns() as u32) << 8 | (self.ignores_modes as u32) << 9);
        // Which catalog its own brief was worked out from: the brief itself says nothing
        // more than that catalog does.
        fold(self.my_digest as u32);
        fold((self.my_digest >> 32) as u32);
        let mut next = self.random;
        fold(next.random() as u32);
        // What each record and the hazards hold, read by a decision or not yet: two players
        // that kept different sights are different players all the same.
        for record in &self.enemies {
            record.fold(&mut fold);
        }
        // The landing being followed is counted in a record once it is settled.
        self.landing_pending.fold(&mut fold);
        for ticks_ago in 0..crate::SIGHTS_KEPT {
            for hazard in self.hazards.seen(ticks_ago).iter().flat_map(|kept| kept.iter()) {
                hazard.fold(&mut fold);
            }
        }
        self.moves_watched.fold(&mut fold);
        self.expected.fold(&mut fold);
        self.experiences.fold(&mut fold);
        self.attempts.fold(&mut fold);
        self.retry.fold(&mut fold);
        self.execution.fold(&mut fold);
        // Whose the action under way is decides whether it is summed up or given up.
        self.faced.fold(&mut fold);
        self.plan_against.fold(&mut fold);
        self.window.against.fold(&mut fold);
        fold(self.window.dealt as u32);
        fold(self.window.taken as u32);
        // Folded only when it is one, as two players that never finish fold as before.
        if self.window.finishing {
            fold(1);
        }
        fold(self.window.expected as u32);
        fold(self.window.expected_as_measured as u32);
        fold(self.window.dealt_before as u32);
        // Wrapping, so that a chip of -1 folds as 0 and doesn't overflow: every other is as before.
        let chip = self
            .window
            .follow_up_chip
            .map_or(0, |chip| (chip as u32).wrapping_add(1));
        fold(chip << 1 | self.window.move_touched as u32);
        // And the rest of what an outcome is summed up from and learned as.
        fold(
            self.window.open as u32
                | (self.window.outlived as u32) << 1
                | (self.window.touched as u32) << 2
                | (self.window.kind as u32) << 8
                | (self.window.context.index() as u32) << 16,
        );
        fold(self.window.entered_move.map_or(0, |index| index as u32 + 1));
        fold(self.window.judged_move.map_or(0, |index| index as u32 + 1));
        fold(self.window.open_ticks as u32);
        fold(self.window.contact as u32);
        let given = self.window.given_contact;
        fold(given.if_touching as u16 as u32 | (given.if_missing as u16 as u32) << 16);
        fold(self.window.power_at_start as u32);
        fold(self.window.space_at_start as u32);
        fold((self.cancel_weighed as u32) << 24 | (self.cancels_made as u32) << 16 | self.rotation as u32);
        self.move_span.fold(&mut fold);
        self.recent_starts.fold(&mut fold);
        self.other_outcomes.fold(&mut fold);
        self.held_directions.fold(&mut fold);
        self.held_changes.fold(&mut fold);
        fold(self.awaited.map_or(0, |index| index as u32 + 1));
        self.rest_rule.fold(&mut fold);
        fold(self.own_state as u32);
        fold(self.own_state_time as u32);
        self.willingness.fold(&mut fold);
        self.approach.fold(&mut fold);
        // What caution was spent lately decides what is weighed.
        self.caution.fold(&mut fold);
        fold(self.caution_charge.order());
        if let Some(starting) = self.starting {
            fold(starting.state as u32);
            fold(starting.ranged as u32);
        }
        self.fall.fold(&mut fold);
        self.fall_costs.fold(&mut fold);
        self.own_events.fold(&mut fold);
        fold((self.unprepared as u32) << 2 | (self.down as u32) << 1 | self.rising as u32);
        fold(self.held_before.order());
        if let Some(WakeUpChoice {
            decision,
            in_the_air,
            against,
            weighed_at,
            they_were_in_the_air,
            shot_was_coming,
            shot_weighed,
            weighed_rising,
        }) = self.wake_up
        {
            against.fold(&mut fold);
            shot_weighed.fold(&mut fold);
            fold(weighed_at);
            fold((weighed_rising as u32) << 2 | (they_were_in_the_air as u32) << 1 | shot_was_coming as u32);
            fold(decision.plan.action.order() << 1 | in_the_air as u32);
            decision.plan.string.fold(&mut fold);
            fold(decision.plan.expected as u32);
            fold(decision.slip.plan.action.order());
            // What setting about it would do besides: how it is prepared, what it counts
            // as, and what its buttons are taken for when hands slip.
            decision.plan.preparation.fold(&mut fold);
            decision.slip.plan.preparation.fold(&mut fold);
            fold(decision.kind as u32 | (decision.complex as u32) << 16);
            AttackStart::fold(decision.start, &mut fold);
            AttackStart::fold(decision.slip.start, &mut fold);
            fold(decision.slip.plan.expected as u32);
            fold(decision.slip.holds_nothing as u32);
            // And the take-off whose landing setting it about opens.
            fold(decision.landing.map_or(0, |landing| {
                1 | (landing.cell as u32) << 8 | (landing.open_for as u32) << 16
            }));
        }
        // Of the counters only this one is folded, as it was before the others were added.
        // The counts of free and helpless decisions, of changes of opponent and of ticks
        // seeing nobody say again what the fight already decided: folding them would change
        // every checksum pinned so far without telling two fights apart any better.
        fold(self.counters.decisions);
    }
}

/// For the tests of this crate: what a player keeps that nothing outside it is shown.
/// The move of `mine` on the same buttons as `pressed` whose state is `state`: the one those
/// buttons came out as, where a variable of the character's tells two such moves apart.
fn same_buttons_to(pressed: &MoveProfile, state: i32, mine: &MoveCatalog) -> Option<u16> {
    let buttons = mine.frames_of(pressed);
    let place = mine
        .moves()
        .iter()
        .position(|other| other.state == state && mine.frames_of(other) == buttons)?;
    Some(place as u16)
}

#[cfg(test)]
impl ComputerPlayer {
    /// Counts `start` as an attack its player went into on the last tick it was shown.
    pub(crate) fn count_a_start(&mut self, start: AttackStart) {
        self.recent_starts.note(start, self.tick);
    }

    /// The attacks it started lately.
    pub(crate) fn starts_counted(&self) -> RecentStarts {
        self.recent_starts
    }

    /// What it reads of `enemy` on this tick, `delay` ticks late.
    pub(crate) fn read_late(&self, enemy: EnemyIdentity, delay: usize) -> Option<OpponentSight> {
        self.seen_late(self.place_of(enemy)?, delay)
    }
}

/// Whether `me`, a player of the character whose catalog is `mine`, is free to set about
/// something with its buttons: it has control, or it rests in one of its character's modes
/// told by its states that its rehearsal saw moves come out from. A mode whose states never
/// give control is fought from and left by moves its files make without control: there, being
/// in the mode is being free, whatever the fight's control flag says. Being hit, lying down
/// or held in someone else's states is never free ([`OwnSight::is_helpless`]), and a state of
/// its own that holds it without control, as a stun does, is in no mode: no move was seen to
/// come out of it.
fn free_to_act(me: &OwnSight, mode: Option<u8>, mine: &MoveCatalog) -> bool {
    me.control
        || mode
            .and_then(|place| mine.modes().get(place as usize))
            .is_some_and(|mode| mode.sign.replaces_moves() && !mode.moves.is_empty())
}

/// The way in for whoever measures the planner (see [`WeighedDecision`]). No game calls these.
impl ComputerPlayer {
    /// Makes the next decision it takes while free to act start the candidate at `place`, best
    /// first, instead of its own pick, once. It decides as it always does first, so that it
    /// draws the same random numbers, and carries the candidate out without its hands slipping.
    /// A place past the last candidate changes nothing.
    pub fn start_instead(&mut self, place: u8) {
        self.start_instead = Some(place);
    }

    /// What [`step`](Self::step), shown the same things, would weigh and start on this tick.
    /// `None` when it would decide nothing: while it carries something out, or isn't acting.
    /// The player itself is left as it is.
    pub fn decision_ahead(
        &self,
        sight: &Sight,
        mine: BriefedCatalog,
        theirs: [BriefedCatalog; ENEMIES_SEEN],
        acting: bool,
    ) -> Option<WeighedDecision> {
        let mut ahead = *self;
        ahead.start_instead = None;
        let difficulty = Difficulty::of_level(ahead.level as i32);
        let glances = ahead.see(sight, mine, theirs, difficulty, acting);
        let reads = ahead.read_whole(&glances, sight, mine, theirs);
        let mine = mine.moves;
        if !acting || ahead.meet_a_freeze(difficulty.observation_delay as usize) {
            return None;
        }
        // As `act` goes, up to where it decides.
        let under_way = reads.at(ahead.place_of(ahead.plan_against)).situation;
        if !ahead.outlasted_until_now(&under_way.me.body, difficulty) {
            match ahead.execution.step(&under_way, mine, Some(&ahead.verdicts)).1 {
                Progress::Busy | Progress::Entered | Progress::Following | Progress::NotFollowed => return None,
                Progress::NotEntered => ahead.entered(false, &under_way.me, under_way.their_life_maximum, mine),
                Progress::Done | Progress::GivenUp => ahead.look_for_the_mode(under_way.me.mode, mine),
            }
        }
        let faced = *reads.faced();
        let situation = faced.situation;
        // A tick its player can do nothing on decides nothing, nor one on which what
        // interrupted it isn't known yet, nor one on which its player is still in a move its
        // contact cut short, as far as it can know.
        if ahead.still_cannot_act(&situation.me, situation.me.mode, mine)
            || !ahead.interruption_is_known(difficulty)
            || ahead.cut_short_unknowingly(&situation.me.body, difficulty)
        {
            return None;
        }
        let for_getting_up = ahead
            .wake_up
            .take()
            .is_some_and(|chosen| chosen.fits(&situation.me, faced.against));
        ahead.down = false;
        ahead.unprepared = false;
        let rising = std::mem::take(&mut ahead.rising);
        // Up with a choice for getting up, the window open since its player began to get up
        // is that choice's own, and nothing is summed up before it is made.
        if !(rising && for_getting_up) {
            if rising {
                ahead.window = OutcomeWindow::default();
            }
            ahead.close_window(&reads);
        }
        let mut weighed = [WeighedCandidate::default(); MOST_CANDIDATES];
        let rested = ahead.rested(mine);
        let rested_moves = ahead.other_outcomes.resting_with(&rested);
        let planner = ahead.planner(&faced, mine, difficulty, &rested, &rested_moves);
        let their_shares = planner.their_shares.each;
        let count = planner.weigh_into(&mut weighed);
        let decision = ahead.decide(&faced, mine, difficulty);
        ahead.start(decision, &faced, mine, difficulty, false);
        let started = ahead.execution.plan();
        let place = weighed[..count]
            .iter()
            .position(|candidate| candidate.plan.action == started.action)?;
        let shown = count.min(MOST_WEIGHED_SHOWN);
        let mut candidates = [WeighedCandidate::default(); MOST_WEIGHED_SHOWN];
        candidates[..shown].copy_from_slice(&weighed[..shown]);
        Some(WeighedDecision {
            candidates,
            count: shown as u8,
            weighed: count as u8,
            picked: weighed[place],
            picked_place: place as u8,
            context: faced.context,
            threat: situation.threat,
            their_shares,
            their_free_in: situation.their_free_in,
            helpless: situation.me.is_helpless(),
        })
    }

    /// The action it has chosen for when control comes back, while it keeps one.
    pub fn kept_for_getting_up(&self) -> Option<Action> {
        self.wake_up.map(|chosen| chosen.decision.plan.action)
    }

    /// What [`step`](Self::step), shown the same things, would make on this tick of the enemy
    /// it faces, before deciding anything ([`ReadingAhead`]). `None` when it keeps no record of
    /// that enemy, or saw nothing of it that late. The player itself is left as it is.
    pub fn reading_ahead(
        &self,
        sight: &Sight,
        mine: BriefedCatalog,
        theirs: [BriefedCatalog; ENEMIES_SEEN],
        acting: bool,
    ) -> Option<ReadingAhead> {
        let mut ahead = *self;
        let difficulty = Difficulty::of_level(ahead.level as i32);
        let glances = ahead.see(sight, mine, theirs, difficulty, acting);
        let reads = ahead.read_whole(&glances, sight, mine, theirs);
        let situation = reads.faced().situation;
        let place = ahead.place_of(reads.faced().against)?;
        let seen = ahead.seen_late(place, difficulty.observation_delay as usize)?;
        let catalog = sight
            .enemies
            .iter()
            .zip(theirs)
            .find(|(shown, _)| shown.is_some_and(|shown| shown.identity == reads.faced().against))
            .map(|(_, theirs)| theirs.moves)?;
        // As the situation read it: what was watched of the move its body is in.
        let record = &ahead.enemies[place];
        let watched = WatchedOf {
            moves: Some(&record.watched),
            under_way: record.sighting.move_under_way(),
            sightings_needed: difficulty.watched_sightings_needed,
            my_life_maximum: sight.me.life_maximum,
        };
        let body = &seen.body;
        let their_move = if body.move_type == MoveType::Attack && body.in_own_states {
            read_body_move(body, catalog, &watched)
        } else {
            None
        };
        let unseen = unseen_of(&situation);
        Some(ReadingAhead {
            situation,
            their_body: *body,
            their_move,
            unseen_ticks: unseen.ticks,
            unseen_ruled_out_by_motion: unseen.moving,
        })
    }

    /// Decides as [`decide`](Self::decide) does, then puts the candidate at `place` in the
    /// place of what was picked.
    #[cold]
    fn decide_instead(&mut self, place: u8, read: &Read, mine: &MoveCatalog, difficulty: &Difficulty) -> Decision {
        let mut weighed = [WeighedCandidate::default(); MOST_CANDIDATES];
        let rested = self.rested(mine);
        let rested_moves = self.other_outcomes.resting_with(&rested);
        let planner = self.planner(read, mine, difficulty, &rested, &rested_moves);
        let count = planner.weigh_into(&mut weighed);
        let Some(instead) = weighed[..count].get(place as usize).copied() else {
            return self.decide(read, mine, difficulty);
        };
        let given_contact = planner.given_contact(&instead.plan);
        let decision = self.decide(read, mine, difficulty);
        // The landing the decision opens is its own take-off's, and goes only with that plan.
        let landing = decision.landing.filter(|_| decision.plan == instead.plan);
        Decision {
            given_contact,
            landing,
            plan: instead.plan,
            kind: instead.kind,
            complex: false,
            slip: Slip::default(),
            start: AttackStart::of_catalog(instead.plan.action, mine),
            ..decision
        }
    }
}

/// Whether `me` can walk: it has control, standing or crouching.
fn can_walk(me: &OwnSight) -> bool {
    me.control && matches!(me.body.state_type, StateType::Standing | StateType::Crouching)
}

#[cfg(test)]
mod caution_tests;
#[cfg(test)]
mod expected_aside_tests;
#[cfg(test)]
mod freeze_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod hit_record_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod selector_tests;
#[cfg(test)]
mod slip_tests;

#[cfg(test)]
mod landing_owner_tests {
    //! With two enemies, a landing is counted for the one it was chosen against, and a decision is
    //! weighed with the standing body of the one it weighs against.
    use mugen_characters::jump_in_facts::{CrouchProfile, JumpInFacts, KeptBox};
    use mugen_characters::MoveCatalog;

    use super::*;
    use crate::landing_rates::{cell_of, LandingToFollow, PendingLanding, TakeOff};
    use crate::planner_tests::sight;
    use crate::test_character::{catalog, Prepared};
    use crate::HIGHEST_LEVEL;

    /// The second enemy of these tests: its partner, in the other place.
    const PARTNER: EnemyIdentity = EnemyIdentity::new(3, 0);

    /// The tests' sight with a second enemy beside the first, the same body under another name.
    fn two_enemies() -> Sight {
        let mut shown = sight();
        let mut partner = shown.enemies[0].expect("the tests' sight shows an enemy");
        partner.identity = PARTNER;
        shown.enemies[1] = Some(partner);
        shown
    }

    /// A player that has met both enemies, and what this tick comes to with each.
    fn meeting_both<'a>(
        mine: BriefedCatalog<'a>,
        theirs: [BriefedCatalog<'a>; ENEMIES_SEEN],
    ) -> (ComputerPlayer, Reads<'a>) {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        for _ in 0..=difficulty.observation_delay {
            player.step(&two_enemies(), mine, theirs, false);
        }
        let reads = player.take_in(&two_enemies(), mine, theirs, difficulty, true);
        (player, reads)
    }

    #[test]
    fn a_landing_is_counted_for_the_enemy_it_was_chosen_against_whoever_is_weighed_since() {
        let mine = Prepared::of(catalog());
        let (mut player, _) = meeting_both(mine.lent(), [mine.lent(); ENEMIES_SEEN]);
        let first = sight().faced;
        let (first_place, partner_place) = (player.place_of(first).unwrap(), player.place_of(PARTNER).unwrap());
        assert_ne!(first_place, partner_place);
        let cell = cell_of(TakeOff::Plain, false);
        player.landing_pending = PendingLanding::chosen(cell, 4, partner_place);
        // A decision in the air turned to the first enemy meanwhile.
        player.plan_against = first;
        let mut aloft = two_enemies();
        aloft.me.body.state_type = StateType::Air;
        player.follow_landing(&aloft, true);
        let swept = Sight {
            struck: true,
            ..two_enemies()
        };
        player.follow_landing(&swept, true);
        assert!(!player.landing_pending.is_pending(), "settled");
        let one = crate::landing_rates::ONE_COUNTED;
        assert_eq!(player.enemies[partner_place].landing.counts(cell), (one, one));
        assert_eq!(player.enemies[first_place].landing.counts(cell), (0, 0));
    }

    #[test]
    fn a_landing_followed_through_its_jump_start_is_still_counted_for_the_enemy_it_was_chosen_against() {
        let mine = Prepared::of(catalog());
        let (mut player, _) = meeting_both(mine.lent(), [mine.lent(); ENEMIES_SEEN]);
        let first = sight().faced;
        let (first_place, partner_place) = (player.place_of(first).unwrap(), player.place_of(PARTNER).unwrap());
        let cell = cell_of(TakeOff::Plain, false);
        let picked = |cell: usize| {
            Some(LandingToFollow {
                cell: cell as u8,
                open_for: 4,
            })
        };
        player.landing_at_a_decision(picked(cell), Some(partner_place), &mine, &mine.brief().jump);
        let mut jump_start = two_enemies();
        jump_start.me.control = false;
        for _ in 0..6 {
            player.follow_landing(&jump_start, true);
        }
        assert!(player.landing_pending.is_starting());
        // The decision at the end of the hold of up, weighed against the first enemy: one picking nothing, and
        // one picking a jump-in, which is the same take-off.
        player.plan_against = first;
        let jump = &mine.brief().jump;
        player.landing_at_a_decision(None, Some(first_place), &mine, jump);
        player.landing_at_a_decision(picked(cell_of(TakeOff::JumpIn, false)), Some(first_place), &mine, jump);
        assert!(player.landing_pending.is_starting());
        assert_eq!(
            (player.landing_pending.cell(), player.landing_pending.record()),
            (cell, partner_place)
        );
        let mut aloft = two_enemies();
        aloft.me.body.state_type = StateType::Air;
        player.follow_landing(&aloft, true);
        let swept = Sight {
            struck: true,
            ..two_enemies()
        };
        player.follow_landing(&swept, true);
        assert!(!player.landing_pending.is_pending(), "settled");
        let one = crate::landing_rates::ONE_COUNTED;
        assert_eq!(player.enemies[partner_place].landing.counts(cell), (one, one));
        assert_eq!(player.enemies[first_place].landing.counts(cell), (0, 0));
    }

    /// The tests' sight with the enemy standing near, facing the player.
    fn facing_near() -> Sight {
        let mut shown = sight();
        for enemy in shown.enemies.iter_mut().flatten() {
            enemy.shown.body = BodySight {
                spot: crate::Spot { x: 100, y: 0 },
                facing_left: true,
                in_own_states: true,
                ..BodySight::default()
            };
        }
        shown
    }

    /// The forecasts of a player that has met an enemy with a sweep, its landings seen as `landings`:
    /// each, with the plan the live decision then set about, and the candidates it weighed.
    fn forecasts_with(landings: LandingRates) -> Vec<(WeighedDecision, Plan)> {
        let mine = Prepared::of(MoveCatalog::empty());
        let sweeper = Prepared::of(crate::test_character::catalog_with_a_sweep());
        let theirs = [sweeper.lent(); ENEMIES_SEEN];
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        for _ in 0..=difficulty.observation_delay {
            player.step(&facing_near(), mine.lent(), theirs, false);
        }
        let place = player.place_of(facing_near().faced).expect("met");
        player.enemies[place].landing = landings;
        let mut forecasts = Vec::new();
        for _ in 0..crate::SIGHTS_KEPT * 8 {
            // What is learned of the landings stays as set, so that every forecast weighs with it.
            player.enemies[place].landing = landings;
            let ahead = player.decision_ahead(&facing_near(), mine.lent(), theirs, true);
            player.step(&facing_near(), mine.lent(), theirs, true);
            if let Some(ahead) = ahead {
                forecasts.push((ahead, player.plan()));
            }
        }
        forecasts
    }

    #[test]
    fn a_forecast_names_the_plan_the_live_decision_picks_with_the_landings_learned() {
        // Every landing swept: take-offs priced far above their prior, which turns the pick from a
        // jump to a guard.
        let mut swept = LandingRates::default();
        for _ in 0..20 {
            swept.opportunity(cell_of(TakeOff::Plain, false), true);
            swept.opportunity(cell_of(TakeOff::JumpIn, false), true);
        }
        let learned = forecasts_with(swept);
        let unlearned = forecasts_with(LandingRates::default());
        assert!(learned.len() > 10, "{} decisions", learned.len());
        let picks = |forecasts: &[(WeighedDecision, Plan)]| -> Vec<Action> {
            forecasts.iter().map(|(_, live)| live.action).collect()
        };
        assert_ne!(
            picks(&learned),
            picks(&unlearned),
            "the landings learned change the pick"
        );
        // The forecast names the live pick, and ranks as the live decision does: its best is what
        // the hardest level picks nearly always.
        let mut at_best = 0;
        for (ahead, live) in &learned {
            assert_eq!(ahead.picked.plan, *live, "the forecast's pick is the live one");
            at_best += (ahead.picked_place == 0) as usize;
        }
        assert!(
            at_best * 10 >= learned.len() * 9,
            "{at_best} of {} picks were the forecast's best",
            learned.len()
        );
    }

    #[test]
    fn a_player_that_does_not_learn_prices_landings_by_the_prior_alone_and_follows_none() {
        let mine = Prepared::of(catalog());
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let cell = cell_of(TakeOff::Plain, false);
        let take_off = Decision {
            plan: Plan {
                action: Action::JumpUp,
                ..Plan::default()
            },
            landing: Some(LandingToFollow {
                cell: cell as u8,
                open_for: 4,
            }),
            ..Decision::default()
        };
        for policy in [Policy::StateAware, Policy::Adaptive] {
            let (player, reads) = meeting_both(mine.lent(), [mine.lent(); ENEMIES_SEEN]);
            let mut player = player.with_policy(policy);
            let read = reads.at(player.place_of(PARTNER));
            let place = player.place_of(PARTNER).unwrap();
            for landings in 1..=20 {
                player.enemies[place].landing.opportunity(cell, true);
                let rates = player.landing_rates_against(PARTNER, difficulty);
                match policy {
                    // No rates: the price is the prior's (see the landing exposure's tests).
                    Policy::StateAware => assert_eq!(rates, None, "after {landings} landings swept"),
                    Policy::Adaptive => assert_eq!(rates, Some(player.enemies[place].landing)),
                }
            }
            player.set_about(take_off, read, &mine, difficulty, false);
            assert_eq!(
                player.landing_pending.is_pending(),
                policy.learns(),
                "a landing followed only by a player that learns: {policy:?}"
            );
        }
    }

    #[test]
    fn players_that_differ_only_in_a_landing_count_or_a_landing_being_followed_fold_differently() {
        let mine = Prepared::of(catalog());
        let (player, _) = meeting_both(mine.lent(), [mine.lent(); ENEMIES_SEEN]);
        let folded = |player: &ComputerPlayer| {
            let mut numbers = Vec::new();
            player.fold(|number| numbers.push(number));
            numbers
        };
        let place = player.place_of(PARTNER).unwrap();
        let cell = cell_of(TakeOff::Plain, false);
        let mut counted = player;
        counted.enemies[place].landing.opportunity(cell, true);
        assert_ne!(folded(&counted), folded(&player), "a landing counted");
        let mut followed = player;
        followed.landing_pending = PendingLanding::chosen(cell, 4, place);
        assert_ne!(folded(&followed), folded(&player), "a landing being followed");
        // A choice kept for getting up, with and without the take-off it would open.
        let mut kept = player;
        kept.wake_up = Some(WakeUpChoice {
            decision: Decision::default(),
            in_the_air: false,
            against: PARTNER,
            weighed_at: 0,
            they_were_in_the_air: false,
            shot_was_coming: false,
            shot_weighed: HazardIdentity::NONE,
            weighed_rising: false,
        });
        let mut kept_with_a_landing = kept;
        if let Some(choice) = kept_with_a_landing.wake_up.as_mut() {
            choice.decision.landing = Some(LandingToFollow {
                cell: cell as u8,
                open_for: 4,
            });
        }
        assert_ne!(
            folded(&kept_with_a_landing),
            folded(&kept),
            "the landing a kept choice opens"
        );
    }

    #[test]
    fn a_landing_chosen_against_an_enemy_that_left_is_counted_for_no_one() {
        let mine = Prepared::of(catalog());
        let (mut player, _) = meeting_both(mine.lent(), [mine.lent(); ENEMIES_SEEN]);
        let partner_place = player.place_of(PARTNER).unwrap();
        let cell = cell_of(TakeOff::JumpIn, false);
        player.landing_pending = PendingLanding::chosen(cell, 4, partner_place);
        // The partner leaves; another comes in its place.
        let mut replaced = two_enemies();
        if let Some(enemy) = replaced.enemies[1].as_mut() {
            enemy.identity = EnemyIdentity::new(3, 1);
        }
        player.meet(&replaced);
        assert!(!player.landing_pending.is_pending());
        for record in &player.enemies {
            assert_eq!(record.landing.counts(cell), (0, 0));
        }
    }

    /// A catalog whose standing body is one box `wide` across.
    fn standing(wide: i16) -> MoveCatalog {
        let mut theirs = catalog();
        let body = KeptBox {
            back: -wide,
            front: wide,
            top: -60,
            bottom: 0,
        };
        theirs.set_jump_ins(JumpInFacts {
            stand: Some(CrouchProfile {
                state: 0,
                boxes: vec![body],
            }),
            ..JumpInFacts::default()
        });
        theirs
    }

    #[test]
    fn a_decision_is_weighed_with_the_standing_body_of_the_enemy_it_weighs_against() {
        let mine = Prepared::of(catalog());
        let (narrow, wide) = (Prepared::of(standing(10)), Prepared::of(standing(30)));
        let theirs = [narrow.lent(), wide.lent()];
        let (player, reads) = meeting_both(mine.lent(), theirs);
        let weighed_with = |against: EnemyIdentity| {
            let read = reads.at(player.place_of(against));
            assert_eq!(read.against, against);
            let rested = player.rested(&mine);
            let rested_moves = player.other_outcomes.resting_with(&rested);
            let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
            let planner = player.planner(read, &mine, difficulty, &rested, &rested_moves);
            planner.their_stand.map(|stand| stand.boxes()[0].front)
        };
        assert_eq!(weighed_with(PARTNER), Some(30), "the partner's, not the first place's");
        assert_eq!(weighed_with(sight().faced), Some(10));
    }
}

#[cfg(test)]
mod retry_tests {
    use super::*;
    use crate::contact::ContactGuess;
    use crate::{HIGHEST_LEVEL, RETRY_AFTER_TICKS};

    /// A decision for a move at the least calibration weighed as a retry, by buttons that are a
    /// motion when `complex`, which comes to nothing when hands slip.
    fn retrying_decision(complex: bool) -> Decision {
        let nothing = Plan {
            action: Action::Wait,
            ..Plan::default()
        };
        Decision {
            plan: Plan {
                action: Action::Move(0),
                contact: ContactGuess {
                    promised: SURE as u16,
                    retried: true,
                    ..ContactGuess::default()
                },
                ..Plan::default()
            },
            complex,
            slip: Slip {
                plan: nothing,
                ..Slip::default()
            },
            ..Decision::default()
        }
    }

    fn read() -> Read<'static> {
        Read {
            situation: Situation::default(),
            context: TacticalContext::default(),
            against: EnemyIdentity::NOBODY,
            their_stand: None,
            my_brief: &NO_BRIEF,
            their_brief: &NO_BRIEF,
        }
    }

    #[test]
    fn the_span_between_retries_is_spent_by_a_retried_move_set_about_and_by_nothing_else() {
        let mine = MoveCatalog::empty();
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 3);
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        assert!(player.retry.is_due(player.tick));
        // A retrying decision that picks something else: the next still retries.
        let elsewhere = Decision {
            plan: Plan {
                action: Action::GuardBack,
                ..Plan::default()
            },
            ..Decision::default()
        };
        player.set_about(elsewhere, &read(), &mine, difficulty, false);
        assert!(player.retry.is_due(player.tick));
        // The hands slip on the retried move: it wasn't set about, and the next still retries.
        let all_slip = Difficulty {
            recipe_success_percent: 0,
            ..*difficulty
        };
        player.set_about(retrying_decision(true), &read(), &mine, &all_slip, false);
        assert_eq!(player.plan().action, Action::Wait, "what its buttons were taken for");
        assert!(player.retry.is_due(player.tick));
        // Set about: from here the span runs.
        player.set_about(retrying_decision(false), &read(), &mine, difficulty, false);
        assert!(!player.retry.is_due(player.tick));
        assert!(player.retry.is_due(player.tick + RETRY_AFTER_TICKS));
    }
}
