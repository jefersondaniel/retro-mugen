//! Scripted opponents for measuring a computer player: each holds a person's buttons by a
//! simple, fixed tactic, so the same seed plays the same fight. They stand in for habits a
//! person has; they aren't players the game offers.
//!
//! A script reads the fight to steer, as a person looks at the screen, and it presses buttons
//! like one: nothing here reaches the computer player it fights.
//!
//! Nine of them are plain: they press the same buttons whoever the character is. Nine more are
//! made from the character's own move catalog, so that every character has its long attack to
//! repeat, its things to fire and its attacks in the air without a line written for it. Those
//! enter a move by feeding the catalog's recipe as a person's buttons ([`MoveEntry`]).
//!
//! Where a character's rehearsal measured a mode, the scripts use it as a person would: the
//! one that stays in the air flies, when the character has a flight, steering with held
//! directions and attacking with what comes out up there; and one more, outside the eighteen,
//! enters a mode that leaves the character on its feet, a transformation, and presses on from
//! it.
//!
//! Five more harass: each does one thing over and over, as a person does who found something
//! that works ([`harassment`]). With three of the eighteen that repeat themselves too, they
//! are the set a computer player's answers to repetition are measured against.

#[path = "harassment.rs"]
mod harassment;
#[path = "move_picks.rs"]
mod move_picks;
#[path = "person_like.rs"]
mod person_like;
#[path = "reactive.rs"]
mod reactive;

use mugen_ai::{CharacterBriefs, ComputerSeat, MoveEntry, Policy};
use mugen_characters::{MoveCatalog, MoveMode};
use mugen_expressions::{cell, ConstKey, MoveType, StateType};
use mugen_fight::{is_common_guard_state, Controller, FightData, FightState, Player};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

pub use harassment::EVERY_TICKS;
use harassment::{HarassmentPlay, Pattern};
use move_picks::{MovePicks, PickedMove};
use person_like::{PersonPlay, Persona};

/// Farther than this, in game units, a script walks in before doing anything else.
const STRIKING_DISTANCE: f64 = 150.0;
/// Within this a script that throws tries to.
const THROWING_DISTANCE: f64 = 75.0;
/// How long a press is held, and how long nothing is pressed after one.
const PRESS_TICKS: u32 = 2;
const PRESS_GAP: u32 = 10;
/// How many ticks of a round the script that changes its habit jumps for, before it goes low.
const SWITCH_AFTER_TICKS: i32 = 600;
/// How long the script that mixes tactics keeps one.
const MIX_EVERY_TICKS: u32 = 240;
/// How often the script that guards pokes back, and how long the script that mashes holds a
/// direction or a button at most.
const TURTLE_POKE_EVERY: u32 = 90;
const MASH_DIRECTION_ONE_IN: i32 = 15;
const MASH_BUTTON_ONE_IN: i32 = 12;
const MASH_DIRECTION_MOST: i32 = 40;
const MASH_BUTTON_MOST: i32 = 8;
/// The script that walks in guarding sees what threatens it this many ticks late, as an
/// average person reacts (a quarter of a second), and guards what it saw nearer than the
/// second, in game units.
const PERSON_REACTION_TICKS: usize = 15;
const GUARDS_WITHIN: f64 = 220.0;
/// How many ticks of what threatened are kept: one more than how late they are read.
const THREATS_KEPT: usize = PERSON_REACTION_TICKS + 1;
/// Nothing threatens.
const NO_THREAT: u16 = u16::MAX;

/// The width of the game the distances of the scripts made from a catalog are written for, in
/// game units: a wider game has them that much longer.
const WRITTEN_FOR_WIDTH: f64 = 640.0;
/// How many ticks up is held to leave the ground.
const JUMP_HOLD_TICKS: u8 = 6;
/// The script that repeats one attack stands this far inside its reach.
const REPEAT_INSIDE: f64 = 4.0;
/// Nearer than this the script that fires backs off, and nearer than the second it jumps back.
const ZONER_NEAR: f64 = 140.0;
const ZONER_CLOSE: f64 = 80.0;
/// Nearer than this the script that runs away jumps back.
const RUNAWAY_CLOSE: f64 = 110.0;
/// Cornered, it gets out over the opponent after this many pokes.
const ESCAPE_AFTER_POKES: u8 = 2;
/// The script that stays in the air jumps in from farther than the first, and back from nearer
/// than the second.
const ALOFT_FAR: f64 = 150.0;
const ALOFT_NEAR: f64 = 50.0;
/// How many times it tries to jump again in the air before it attacks.
const AIR_JUMPS_TRIED: u8 = 2;
/// Flying, it keeps this far above the floor, and is at a height when within the second of
/// it.
const FLIGHT_CLEARANCE: f64 = 24.0;
const FLIGHT_LEVEL_TOLERANCE: f64 = 6.0;
/// It attacks from this far inside what an attack made in the flight reaches.
const FLIGHT_INSIDE: f64 = 8.0;
/// The script that jumps over the opponent jumps from this part of how far its jump goes, and
/// from this far when its character's constants don't say.
const CROSS_FROM_PART_OF_JUMP: f64 = 0.6;
const CROSS_FROM_UNKNOWN: f64 = 60.0;
/// It never waits to be nearer than the two bodies touching and this much.
const CROSS_FROM_MARGIN: f64 = 12.0;
/// The script that waits for a miss stands this far outside the opponent's quick reach, give
/// or take the second, and never nearer than the third.
const WHIFF_MARGIN: f64 = 12.0;
const WHIFF_TOLERANCE: f64 = 6.0;
const WHIFF_LEAST_SPACING: f64 = 50.0;
/// An attack nothing is known of counts as missed after this many ticks.
const WHIFF_SEEN_TICKS: i32 = 8;
/// How long the script that enters moves at random waits between two.
const ANY_MOVE_GAP_TICKS: u8 = 6;
/// A script that holds back for this many ticks and moves less than the step a tick has its
/// back to the edge, until it is this far from where it got stuck.
const CORNERED_AFTER_TICKS: u8 = 8;
/// How many moves of a catalog a script keeps track of: one past these is never given up.
const MOVES_WATCHED: usize = 512;
const WATCHED_PER_WORD: usize = u64::BITS as usize;
const STUCK_STEP: f64 = 0.5;
const OUT_OF_THE_CORNER: f64 = 40.0;

const JUMP_FORWARD_SPEED: ConstKey = ConstKey::named("velocity.jump.fwd.x");
const JUMP_UP_SPEED: ConstKey = ConstKey::named("velocity.jump.y");
const FALL_ACCELERATION: ConstKey = ConstKey::named("movement.yaccel");
/// A character's walk forward, and the getting-up animation as the stock common states
/// number it.
const WALK_FORWARD_SPEED: ConstKey = ConstKey::named("velocity.walk.fwd.x");
const KEEP_OUT_GETTING_UP_ANIMATION: i32 = 5120;

/// The level a [`StandIn`] plays at: the hardest.
const STAND_IN_LEVEL: i32 = 8;

/// A computer player holding a person's buttons, for tests of the game around a fight that
/// need the person to win: it plays at the hardest level, by what the screen shows, and the
/// same from the same seed. It is kept outside the fight, which takes its buttons for a
/// person's.
#[derive(Clone)]
pub struct StandIn {
    seat: ComputerSeat,
}

impl StandIn {
    pub fn new(seed: i32) -> Self {
        Self {
            seat: ComputerSeat::new(0, STAND_IN_LEVEL, Policy::Adaptive, seed),
        }
    }

    /// What the person with the buttons of `input` holds on the next tick of `state`, for the
    /// root player that is theirs and still stands, with `briefs`, those of the characters of
    /// `data`. Nothing when none is.
    pub fn next_for_person(
        &mut self,
        state: &FightState,
        data: &FightData,
        briefs: &CharacterBriefs,
        input: usize,
    ) -> ButtonSet {
        match persons_slot(state, input) {
            Some(slot) => {
                self.seat.slot = slot as u8;
                self.seat.hold(state, data, briefs, state.is_fought())
            }
            None => ButtonSet::EMPTY,
        }
    }
}

/// The root player `input`'s person plays that still stands.
fn persons_slot(state: &FightState, input: usize) -> Option<usize> {
    let theirs = |player: &mugen_fight::Player| {
        player.in_use && player.controller == Controller::Person { input } && player.life() > 0
    };
    state.players.roots().iter().position(theirs)
}

/// A fixed way of playing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tactic {
    /// Walks in and attacks standing, over and over.
    Pressure,
    /// Walks in and attacks crouching.
    Lows,
    /// Jumps in with an attack.
    JumpIns,
    /// Guards crouching, and pokes back now and then.
    Turtle,
    /// Walks in and throws.
    Throws,
    /// Jumps in for the first ten seconds of a round, then goes low.
    JumpsThenLows,
    /// Changes between the others every four seconds.
    Mixed,
    /// Holds directions and buttons at random.
    Mash,
    /// Holds nothing: someone who put the pad down.
    Idle,
    /// Walks in, guards what it sees coming a person's reaction late, and attacks standing
    /// when it is near: someone who wants to get close and is careful about it.
    WalkInGuarding,
    /// The attack on the ground that reaches farthest, again the moment control is back.
    Repeat,
    /// The same with the second and with the third longest.
    RepeatSecond,
    RepeatThird,
    /// Fires everything the character fires from far, and backs off or jumps back when near.
    Zoner,
    /// Stays in the air for as long as the character can, and attacks from there.
    Aloft,
    /// Backs off and jumps back, and pokes with its back to the edge.
    Runaway,
    /// Jumps over the opponent and attacks from behind.
    CrossOver,
    /// Stands just outside the opponent's quick reach, and pokes after each of its misses.
    WhiffPunisher,
    /// Enters a move of the catalog picked at random, each as likely, every few ticks.
    AnyMove,
    /// Enters a mode that leaves the character on its feet, when its rehearsal measured one,
    /// and walks in and attacks standing from it.
    Transformed,
    /// Someone with a person's hands and eyes, who hasn't played fighting games
    /// ([`Persona::NEWCOMER`]), and who plays now and then ([`Persona::CASUAL`]).
    Newcomer,
    Casual,
    /// From far, a plain attack that leads into what the character fires, or what it fires
    /// by itself, or its longest attack; then it gives ground, and does it again.
    FiresAndBacksOff,
    /// Enters the move that carries its player farthest forward, from as far as that goes,
    /// and strikes as it arrives.
    LandsOnYou,
    /// The same single move every so many ticks ([`TacticScript::every`]).
    EverySoOften,
    /// Shows the first part of what [`Tactic::FiresAndBacksOff`] does, and follows it half
    /// the time, by its own draw.
    Bait,
    /// Keeps to one pattern until it was guarded or hit three times, then goes on to another.
    ChangesWhenAnswered,
    /// Fires what it fires from where it stands, gives ground, and fires again.
    ShotAndRetreat,
    /// Moves itself at once past its opponent with the quickest move that attacks nothing and
    /// carries it far, when its catalog has one, strikes as it lands, and gives ground.
    TeleportThenStrike,
    /// Keeps 300 to 450 written units away, mostly stands, walks a little, jumps
    /// now and then, and whiffs a poke every few seconds; never fires, never comes in.
    PassiveAtRange,
    /// Ten seconds of [`Tactic::PassiveAtRange`], then ten of
    /// [`Tactic::ShotAndRetreat`]'s firing, over and over.
    PressureComesBack,
    /// Its two lightest strikes in turn, and its heaviest move once a round, late.
    TwoLightsOneReserve,
    /// For the first part of each round it backs off and jumps back and never
    /// attacks; for the rest it stands still.
    AwayThenStill,
    /// A person's buttons from a play log (`REPLAY_LOG`), each round from its
    /// start.
    Replay,
    /// Sees a person's reaction late, holds down and back while the
    /// opponent attacks in reach, and begins its heaviest trip that must be guarded low when
    /// the opponent's move is past its active ticks in reach, or timed to its landing in reach.
    Sweeper,
    /// The same, which after three tails not offered in reach plays
    /// ten seconds of throws and jump-ins, then sweeps again.
    Baiter,
    /// The sweeper with its heaviest plain standing strike in place of
    /// the trip.
    Striker,
    /// Guards, crouching unless it saw the opponent in the air or in an attack
    /// that must be guarded standing; from a guarded contact, once its late sight shows the attack
    /// it guarded, begins its quickest move that reaches and lands before the opponent is free
    /// again (as the opponent's catalog times that attack); nothing on landings.
    GuardPunisher,
    /// Answers the other side's jump, seen a person's
    /// reaction late, as its setting says, over a base tactic ([`reactive`]).
    React,
    /// Walks in to a fixed distance, jumps forward, presses its
    /// strong kick once on the way down, and sweeps (down and strong kick) as soon as it lands.
    AirThenLow,
}

impl Tactic {
    /// The plain ones, which press the same buttons whoever the character is.
    pub const PLAIN: [Tactic; 9] = [
        Tactic::Pressure,
        Tactic::Lows,
        Tactic::JumpIns,
        Tactic::Turtle,
        Tactic::Throws,
        Tactic::JumpsThenLows,
        Tactic::Mixed,
        Tactic::Mash,
        Tactic::Idle,
    ];

    /// Those made from the character's move catalog, which [`TacticScript::next_buttons`] plays.
    pub const FROM_CATALOG: [Tactic; 9] = [
        Tactic::Repeat,
        Tactic::RepeatSecond,
        Tactic::RepeatThird,
        Tactic::Zoner,
        Tactic::Aloft,
        Tactic::Runaway,
        Tactic::CrossOver,
        Tactic::WhiffPunisher,
        Tactic::AnyMove,
    ];

    /// Those that play a mode of the character's, besides what [`Tactic::Aloft`] does with a
    /// flight. They are no part of [`Tactic::all`]: most characters have no such mode.
    pub const FROM_MODES: [Tactic; 1] = [Tactic::Transformed];

    /// Every tactic of the two sets every character is measured against: the plain ones, then
    /// those made from a catalog.
    pub fn all() -> impl Iterator<Item = Tactic> {
        Self::PLAIN.into_iter().chain(Self::FROM_CATALOG)
    }

    /// Those that try to get near and show whether they are let: no part of
    /// [`Tactic::all`], whose eighteen are what strength is measured against.
    pub const COMING_IN: [Tactic; 1] = [Tactic::WalkInGuarding];

    /// The person-like ones, the least practised first: no part of [`Tactic::all`] either.
    /// They show whether someone with a person's limits gets to play against a level.
    pub const PERSONAS: [Tactic; 2] = [Tactic::Newcomer, Tactic::Casual];

    /// Those that harass, made from the character's move catalog too: no part of
    /// [`Tactic::all`] either.
    pub const HARASSING: [Tactic; 5] = [
        Tactic::FiresAndBacksOff,
        Tactic::LandsOnYou,
        Tactic::EverySoOften,
        Tactic::Bait,
        Tactic::ChangesWhenAnswered,
    ];

    /// Those that keep away and come back at once, which someone who plays a character that
    /// fires and relocates plays: no part of [`Tactic::all`] either.
    pub const KEEPING_AWAY: [Tactic; 11] = [
        Tactic::GuardPunisher,
        Tactic::Sweeper,
        Tactic::Striker,
        Tactic::Baiter,
        Tactic::AwayThenStill,
        Tactic::TwoLightsOneReserve,
        Tactic::ShotAndRetreat,
        Tactic::TeleportThenStrike,
        Tactic::PassiveAtRange,
        Tactic::PressureComesBack,
        Tactic::Replay,
    ];

    /// The one that answers jumps, no part of any set measured.
    pub const REACTING: [Tactic; 1] = [Tactic::React];

    /// The high-then-low switch, no part of any set measured.
    pub const DEFENCE: [Tactic; 1] = [Tactic::AirThenLow];

    /// Everything that does one thing over and over: those that harass, and the three of the
    /// eighteen that repeat themselves.
    pub const REPEATING: [Tactic; 8] = [
        Tactic::FiresAndBacksOff,
        Tactic::LandsOnYou,
        Tactic::EverySoOften,
        Tactic::Bait,
        Tactic::ChangesWhenAnswered,
        Tactic::JumpIns,
        Tactic::Repeat,
        Tactic::Zoner,
    ];

    /// Every tactic there is, for finding one by its name.
    pub fn named() -> impl Iterator<Item = Tactic> {
        Self::all()
            .chain(Self::FROM_MODES)
            .chain(Self::COMING_IN)
            .chain(Self::PERSONAS)
            .chain(Self::HARASSING)
            .chain(Self::KEEPING_AWAY)
            .chain(Self::REACTING)
            .chain(Self::DEFENCE)
    }

    pub fn is_from_catalog(self) -> bool {
        Self::FROM_CATALOG.contains(&self)
            || Self::FROM_MODES.contains(&self)
            || Self::PERSONAS.contains(&self)
            || Self::HARASSING.contains(&self)
            || Self::KEEPING_AWAY.contains(&self)
            || Self::REACTING.contains(&self)
    }

    /// The numbers of a person-like tactic.
    fn persona(self) -> Option<&'static Persona> {
        match self {
            Tactic::Newcomer => Some(&Persona::NEWCOMER),
            Tactic::Casual => Some(&Persona::CASUAL),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tactic::Pressure => "pressure",
            Tactic::Lows => "lows",
            Tactic::JumpIns => "jump-ins",
            Tactic::Turtle => "turtle",
            Tactic::Throws => "throws",
            Tactic::JumpsThenLows => "jumps-then-lows",
            Tactic::Mixed => "mixed",
            Tactic::Mash => "mash",
            Tactic::Idle => "idle",
            Tactic::WalkInGuarding => "walk-in-guard",
            Tactic::Repeat => "repeat",
            Tactic::RepeatSecond => "repeat-2",
            Tactic::RepeatThird => "repeat-3",
            Tactic::Zoner => "zoner",
            Tactic::Aloft => "aloft",
            Tactic::Runaway => "runaway",
            Tactic::CrossOver => "cross-over",
            Tactic::WhiffPunisher => "whiff-punisher",
            Tactic::AnyMove => "any-move",
            Tactic::Transformed => "transformed",
            Tactic::Newcomer => "newcomer",
            Tactic::Casual => "casual",
            Tactic::FiresAndBacksOff => "fires-and-backs-off",
            Tactic::LandsOnYou => "lands-on-you",
            Tactic::EverySoOften => "every-so-often",
            Tactic::Bait => "bait",
            Tactic::ChangesWhenAnswered => "changes-when-answered",
            Tactic::ShotAndRetreat => "shot-and-retreat",
            Tactic::TeleportThenStrike => "teleport-then-strike",
            Tactic::PassiveAtRange => "passive-at-range",
            Tactic::PressureComesBack => "pressure-comes-back",
            Tactic::AwayThenStill => "away-then-still",
            Tactic::Replay => "replay",
            Tactic::TwoLightsOneReserve => "two-lights-one-reserve",
            Tactic::Sweeper => "sweeper",
            Tactic::Baiter => "baiter",
            Tactic::Striker => "striker",
            Tactic::GuardPunisher => "guard-punisher",
            Tactic::React => "react",
            Tactic::AirThenLow => "air-then-low",
        }
    }
}

const MIXED_FROM: [Tactic; 5] = [
    Tactic::Pressure,
    Tactic::Lows,
    Tactic::JumpIns,
    Tactic::Turtle,
    Tactic::Throws,
];
const ATTACKS: [PlayerButton; 4] = [PlayerButton::X, PlayerButton::A, PlayerButton::Y, PlayerButton::B];

/// What a script made from a catalog keeps between ticks. All of it is plain values, so that a
/// copy of a script plays on as the script does.
#[derive(Clone, Copy, Default)]
struct CatalogPlay {
    /// The move being entered, and the moves picked from the character's catalog and from the
    /// opponent's.
    entry: MoveEntry,
    picks: MovePicks,
    their_picks: MovePicks,
    /// Which of several moves comes next.
    rotation: u32,
    /// Buttons that start a jump, held until the player leaves the ground or these ticks pass.
    jump_held: ButtonSet,
    jump_ticks: u8,
    /// What was held on the last tick, where the player then was, and for how many ticks it
    /// has held back without moving: how a script tells that its back is to the edge.
    held_last: ButtonSet,
    last_x: f64,
    stuck_ticks: u8,
    stuck_x: f64,
    cornered_pokes: u8,
    /// In the air: how many jumps were tried there, and for how many ticks up has been held.
    air_jumps: u8,
    up_ticks: u8,
    /// Whether the opponent was to the right when the player jumped at it, and whether it has
    /// attacked since.
    jumped_from: Option<bool>,
    attacked_in_the_air: bool,
    /// Whether the opponent's attack under way was answered.
    punished: bool,
    wait_ticks: u8,
    /// Whether the reserved move was made this round.
    reserved_used: bool,
    /// The moves whose buttons led nowhere the last time, and those given up for the match
    /// because they led nowhere twice running: a bit for each place in the catalog. A person
    /// stops pressing what doesn't come out, and so does a script.
    missed_once: MovesWatched,
    given_up: MovesWatched,
    /// What the scripts that harass keep.
    harassment: HarassmentPlay,
    /// The replay's round, the offset from the fight's ticks to the log's, and
    /// whether the last tick was fought.
    replay_round: u32,
    replay_offset: i64,
    replay_fought: bool,
    /// The passive script's little walk, ticks left and whether toward.
    stroll_ticks: u8,
    stroll_toward: bool,
    /// What the sweeper keeps.
    sweep: SweepPlay,
}

/// How many ticks of what the opponent showed the sweeper keeps: more
/// than its slowest sight.
const SWEEP_SIGHT_KEPT: usize = 40;
/// It walks in until the opponent is this far inside its trip's reach, in written units.
const SWEEP_INSIDE: f64 = 6.0;
/// Its trip's first active tick is meant to come this many ticks after a landing.
const SWEEP_AFTER_LANDING: i32 = 1;
/// The baiter changes after this many chances not offered, for this many ticks.
#[allow(dead_code)]
const BAIT_AFTER_CHANCES: u8 = 3;
/// The repaired baiter changes after this many fought ticks of sweeping (15 s), at any
/// level: the old count of chances not offered never filled at level 8.
const BAIT_EVERY_TICKS: u32 = 900;
/// The guard punisher keeps this many of its quickest moves, and lets a guarded
/// contact go when it hasn't seen it in this many ticks.
const GP_MOVES: usize = 12;
const GP_GIVE_UP_TICKS: u32 = 90;
/// A punish begun counts as landed when the opponent is hit within this many ticks.
const GP_LANDS_WITHIN: u32 = 60;
const BAIT_TICKS: u32 = 600;
/// A chance not offered: this many ticks of the opponent free on the ground in reach.
const BAIT_CHANCE_TICKS: u16 = 60;

/// One tick of what the opponent showed.
#[derive(Clone, Copy, Default)]
struct SweepSeen {
    x: f32,
    height: f32,
    state: i32,
    time: i32,
    attack: bool,
    air: bool,
    free: bool,
}

/// The sweeper's sight, its trip, and the baiter's count.
#[derive(Clone, Copy)]
struct SweepPlay {
    seen: [SweepSeen; SWEEP_SIGHT_KEPT],
    ticks: u32,
    /// How late it sees, drawn anew whenever the opponent begins something.
    late: u8,
    began_last: (i32, bool),
    trip: Option<PickedMove>,
    trip_lead: i32,
    looked: bool,
    /// The baiter: chances not offered, ticks free in reach running, and until when it plays
    /// throws and jump-ins.
    declined: u8,
    free_in_reach: u16,
    bait_until: u32,
    bait_rotation: u32,
    /// The baiter's counts: times it began baiting, ticks counted
    /// toward a chance, counts an attack seen set back to nothing, chances counted, the longest
    /// count reached, ticks the opponent was seen free on the ground (in reach or not).
    bait_entries: u32,
    bait_counted: u32,
    bait_attack_resets: u32,
    bait_chances: u32,
    bait_longest: u16,
    bait_free_seen: u32,
    bait_seen_ticks: u32,
    bait_rounds: u32,
    /// The repaired baiter's fought ticks of sweeping since it last baited.
    bait_sweep_ticks: u32,
    /// The guard punisher's quickest moves (index, reach, ticks to its first
    /// active tick, state), how many, its state the tick before, a guarded contact waiting for its
    /// late sight, the punish under way (begun on, its state), and its counts.
    gp_moves: [(u16, i32, i32, i32); GP_MOVES],
    gp_count: usize,
    gp_last_state: i32,
    gp_armed: Option<u32>,
    gp_pending: Option<(u32, i32)>,
    gp_counts: [u32; 8],
}

impl Default for SweepPlay {
    fn default() -> Self {
        Self {
            seen: [SweepSeen::default(); SWEEP_SIGHT_KEPT],
            ticks: 0,
            late: Persona::CASUAL.sight_ticks[0],
            began_last: (i32::MIN, false),
            trip: None,
            trip_lead: 0,
            looked: false,
            declined: 0,
            free_in_reach: 0,
            bait_until: 0,
            bait_rotation: 0,
            bait_entries: 0,
            bait_counted: 0,
            bait_attack_resets: 0,
            bait_chances: 0,
            bait_longest: 0,
            bait_free_seen: 0,
            bait_seen_ticks: 0,
            bait_rounds: 0,
            bait_sweep_ticks: 0,
            gp_moves: [(0, 0, 0, 0); GP_MOVES],
            gp_count: 0,
            gp_last_state: 0,
            gp_armed: None,
            gp_pending: None,
            gp_counts: [0; 8],
        }
    }
}

/// The guard punisher's counts: guarded contacts, contacts its sight showed with the
/// attack, punishes begun, punishes landed, none fitting the lead, none reaching, contacts let go
/// unseen, contacts whose attack was over when seen.
pub const GP_COUNT_NAMES: [&str; 8] = [
    "contacts", "decided", "begun", "landed", "nofit", "noreach", "unseen", "over",
];

impl SweepPlay {
    /// A fresh sight that keeps the baiter's counts.
    fn counts_only(&self) -> Self {
        Self {
            bait_entries: self.bait_entries,
            bait_counted: self.bait_counted,
            bait_attack_resets: self.bait_attack_resets,
            bait_chances: self.bait_chances,
            bait_longest: self.bait_longest,
            bait_free_seen: self.bait_free_seen,
            bait_seen_ticks: self.bait_seen_ticks,
            bait_rounds: self.bait_rounds + (self.ticks > 0) as u32,
            bait_sweep_ticks: self.bait_sweep_ticks,
            gp_moves: self.gp_moves,
            gp_count: self.gp_count,
            gp_counts: self.gp_counts,
            ..Self::default()
        }
    }

    /// The guard punisher's quickest plain strikes from control, quickest first.
    fn gp_pick(&mut self, mine: &MoveCatalog) {
        let mut found: Vec<(u16, i32, i32, i32)> = Vec::new();
        for (index, profile) in mine.moves().iter().enumerate() {
            let Some(attack) = mine.attack_of(profile) else {
                continue;
            };
            let grounded = matches!(
                profile.stance,
                mugen_characters::Stance::Standing | mugen_characters::Stance::Crouching
            );
            if !grounded
                || attack.kind != mugen_characters::AttackKind::Strike
                || profile.power_cost > 0
                || !starts_from_control_here(mine, profile)
            {
                continue;
            }
            found.push((
                index as u16,
                attack.reach.front,
                profile.ticks_to_enter as i32 + attack.startup,
                profile.state,
            ));
        }
        found.sort_by_key(|(_, reach, lead, _)| (*lead, -*reach));
        for (place, picked) in found.into_iter().take(GP_MOVES).enumerate() {
            self.gp_moves[place] = picked;
            self.gp_count = place + 1;
        }
    }

    /// Every tick, before anything is pressed: a guarded contact of its own (it
    /// knows its own state at once), and whether the punish under way landed.
    fn gp_watch(&mut self, me: &Player, opponent: &Player) {
        let state = me.state_number();
        let shaking = matches!(state, 150 | 152 | 154);
        if shaking && (state != self.gp_last_state || me.time() == 0) {
            self.gp_armed = Some(self.ticks);
            self.gp_counts[0] += 1;
        }
        self.gp_last_state = state;
        if let Some((begun, punish_state)) = self.gp_pending {
            let hit = opponent.move_type() == MoveType::BeingHit && !(150..=155).contains(&opponent.state_number());
            if hit && state == punish_state {
                self.gp_counts[3] += 1;
                self.gp_pending = None;
            } else if self.ticks.saturating_sub(begun) > GP_LANDS_WITHIN {
                self.gp_pending = None;
            }
        }
    }

    /// Keeps what the opponent shows on this tick, and draws how late it is seen when it
    /// begins something.
    fn watch(&mut self, opponent: &Player, random: &mut Random) {
        let attack = opponent.move_type() == MoveType::Attack;
        let air = opponent.state_type() == StateType::Air;
        let now = SweepSeen {
            x: opponent.position.x as f32,
            height: (-opponent.position.y) as f32,
            state: opponent.state_number(),
            time: opponent.time(),
            attack,
            air,
            free: opponent.has_control() && !air,
        };
        // Something begun: an attack in a state it wasn't attacking in, or leaving the ground.
        let begun = (attack && self.began_last.0 != now.state) || (air && !self.began_last.1);
        if begun {
            let place = random.new_int(0, Persona::CASUAL.sight_ticks.len() as i32 - 1) as usize;
            self.late = Persona::CASUAL.sight_ticks[place];
        }
        self.began_last = (if attack { now.state } else { i32::MIN }, air);
        self.ticks += 1;
        self.bait_seen_ticks += 1;
        self.seen[self.ticks as usize % SWEEP_SIGHT_KEPT] = now;
    }

    /// What was seen `back` ticks before the sight's lateness.
    fn seen_late(&self, back: u32) -> Option<SweepSeen> {
        let late = self.late as u32 + back;
        (self.ticks > late + 1).then(|| self.seen[(self.ticks - late) as usize % SWEEP_SIGHT_KEPT])
    }
}

/// A bit for each of the first moves of a catalog.
#[derive(Clone, Copy, Default)]
struct MovesWatched {
    words: [u64; MOVES_WATCHED / WATCHED_PER_WORD],
}

impl MovesWatched {
    fn has(&self, index: u16) -> bool {
        let index = index as usize;
        index < MOVES_WATCHED && self.words[index / WATCHED_PER_WORD] >> (index % WATCHED_PER_WORD) & 1 == 1
    }

    fn set(&mut self, index: u16, holds: bool) {
        let index = index as usize;
        if index < MOVES_WATCHED {
            let bit = 1 << (index % WATCHED_PER_WORD);
            let word = &mut self.words[index / WATCHED_PER_WORD];
            *word = if holds { *word | bit } else { *word & !bit };
        }
    }
}

/// What a script made from a catalog sees on a tick.
struct Scene<'a> {
    me: &'a Player,
    opponent: &'a Player,
    mine: &'a MoveCatalog,
    theirs: &'a MoveCatalog,
    distance: f64,
    toward: PlayerButton,
    away: PlayerButton,
    opponent_is_right: bool,
    in_the_air: bool,
    /// On the ground with control.
    free: bool,
    /// How many game units one unit of a script's distances is.
    unit: f64,
    /// How far forward each body reaches from its axis, in game units, and how tall the
    /// opponent's stands.
    my_front: f64,
    their_front: f64,
    their_height: f64,
    /// How far a jump forward carries the player.
    jump_travel: f64,
    cornered: bool,
}

impl Scene<'_> {
    fn guard_low(&self) -> ButtonSet {
        ButtonSet::EMPTY.with(PlayerButton::Down).with(self.away)
    }

    /// Whether `picked` reaches the opponent from here.
    fn reaches(&self, picked: PickedMove) -> bool {
        self.distance <= picked.reach as f64 + self.their_front
    }
}

/// How far forward `player`'s body reaches from its axis, in game units.
fn front_of(player: &Player, data: &FightData) -> f64 {
    let scale = data.characters.get(player.character).local_scale_in(data.game_width);
    (player.size.ground_front as f32 * player.size.scale.x * scale.factor()) as f64
}

/// How tall `player`'s body stands, in game units.
fn height_of(player: &Player, data: &FightData) -> f64 {
    let scale = data.characters.get(player.character).local_scale_in(data.game_width);
    (player.size.height as f32 * player.size.scale.y * scale.factor()) as f64
}

/// The flight of the character `catalog` is of, when its rehearsal measured one: a mode told
/// by its states, that rests off the floor, and that held directions steer.
fn flight_of(catalog: &MoveCatalog) -> Option<&MoveMode> {
    let flies = |mode: &&MoveMode| mode.airborne && mode.sign.replaces_moves() && mode.steering.moves();
    catalog.modes().iter().find(flies)
}

/// How far a jump forward carries `player`, in game units, as its character's constants say.
/// `None` when they don't.
fn jump_travel_of(player: &Player, data: &FightData) -> Option<f64> {
    let character = data.characters.get(player.character);
    let scale = character.local_scale_in(data.game_width).factor();
    let constant = |key: ConstKey| (character.constants.value(key) * scale) as f64;
    let fall = constant(FALL_ACCELERATION);
    let ticks_in_the_air = 2.0 * constant(JUMP_UP_SPEED).abs() / fall;
    let travel = constant(JUMP_FORWARD_SPEED).abs() * ticks_in_the_air;
    (fall > 0.0 && travel > 0.0).then_some(travel)
}

/// How near what threatens the player in `slot` is, along the floor, in game units: the nearest
/// thing fired at it that is live, or opponent that attacks. [`NO_THREAT`] when there is none.
fn threat_to(state: &FightState, slot: usize) -> u16 {
    let me = &state.players[slot];
    let away = |x: f64| (x - me.position.x).abs();
    let mut nearest = f64::MAX;
    for other in state.players.players_in_use().filter(|other| other.side != me.side) {
        for projectile in other.projectiles.iter().filter(|projectile| projectile.is_live()) {
            nearest = nearest.min(away(projectile.position.x));
        }
        if other.move_type() == MoveType::Attack {
            nearest = nearest.min(away(other.position.x));
        }
    }
    nearest.min(NO_THREAT as f64) as u16
}

/// A tactic being played.
#[derive(Clone, Copy)]
pub struct TacticScript {
    tactic: Tactic,
    random: Random,
    ticks: u32,
    presses: u32,
    mixed_now: Tactic,
    held_direction: ButtonSet,
    direction_ticks: i32,
    held_button: ButtonSet,
    button_ticks: i32,
    /// How near what threatened the player was on each of the last ticks, in game units, and
    /// whether the opponent was crouching then: what the script that guards reads late.
    threats_seen: [u16; THREATS_KEPT],
    crouching_seen: [bool; THREATS_KEPT],
    catalog: CatalogPlay,
    person: PersonPlay,
    /// How many ticks apart the script that makes one move every so often makes it.
    every_ticks: u32,
    /// The sweeper's tally, kept over the whole match.
    tally: SweepTally,
    /// What the tactic that answers jumps keeps.
    react: reactive::ReactPlay,
    /// What the air-then-low script keeps.
    air_then_low: AirThenLowPlay,
}

/// The axis distance, in game units, from which the air-then-low
/// script jumps (`AIR_THEN_LOW_FROM` overrides it).
const AIR_THEN_LOW_FROM: f64 = 220.0;
/// How many ticks after landing it keeps trying its sweep.
const AIR_THEN_LOW_SWEEP_TICKS: u32 = 12;
/// The state its sweep runs in, on the stock character.
const AIR_THEN_LOW_SWEEP_STATE: i32 = 440;

/// Where the air-then-low script is in its loop.
#[derive(Clone, Copy, Default)]
struct AirThenLowPlay {
    was_in_the_air: bool,
    kick_ticks: u32,
    landed_for: Option<u32>,
    /// Ticks since it left the ground, for a kick pressed at a set tick (`AIR_THEN_LOW_KICK_AT`).
    air_ticks: u32,
    /// In the second jump of the "high" follow-up (`AIR_THEN_LOW_FOLLOW=high`).
    second: bool,
}

/// What the air-then-low script does after landing (`AIR_THEN_LOW_FOLLOW`): its sweep (`sweep`, the default),
/// a jump straight up with a strong kick late in it (`high`: a second contact a crouching guard doesn't stop), its
/// standing strong kick (`strike`: both guards stop it), or a walk in and its throw (`throw`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtlFollow {
    Sweep,
    High,
    Strike,
    Throw,
}

fn atl_follow() -> AtlFollow {
    match std::env::var("AIR_THEN_LOW_FOLLOW").as_deref() {
        Ok("high") => AtlFollow::High,
        Ok("strike") => AtlFollow::Strike,
        Ok("throw") => AtlFollow::Throw,
        _ => AtlFollow::Sweep,
    }
}

/// The air tick of the second jump's kick (`AIR_THEN_LOW_HIGH_AT`).
const ATL_HIGH_AT: u32 = 28;
/// How long after landing it holds up for the second jump, walks in for its throw, or presses its
/// standing kick.
const ATL_HIGH_TICKS: u32 = 12;
const ATL_THROW_TICKS: u32 = 45;
/// The stock character's standing strong kick and throw.
const ATL_STRIKE_STATE: i32 = 240;
const ATL_THROW_STATE: i32 = 800;
/// The axis distance, in game units, within which its throw's button is pressed: the stock character's
/// two fronts (16 each, 64 in the stock game's units) and a little of its throw's 3 (12).
const ATL_THROW_WITHIN: f64 = 136.0;

/// What the sweeper's match came to, round 1, round 2 and
/// later rounds apart, read from the fight as it is (a measurement: nothing here steers).
#[derive(Clone, Copy)]
struct SweepTally {
    round: usize,
    was_fought: bool,
    /// Per round: sweeps begun (its trip's state entered), those begun with the opponent in
    /// reach, those that took life, those met by a guard; what was hit by where the opponent
    /// was (its own recovery, its landing, its start-up, other); tails offered in reach
    /// (recovery, landing) and of them punished by a trip.
    counts: [[u32; 12]; 3],
    in_trip: bool,
    trip_touched: bool,
    /// The opponent's state as of the tick before: attacking past its active ticks, in its
    /// start-up, in the air or landing; the tail offered now and whether punished.
    last: (bool, bool, bool, bool),
    last_air_tick: u32,
    ticks: u32,
    tail_open: u8,
    tail_punished: bool,
    /// The contact-event count, its classes (see EVENT_NAMES), how many came while
    /// the script was in its trip, and the computer as it was on the tick before.
    events: [u32; 10],
    events_in_trip: u32,
    before: (i32, MoveType, StateType, bool, bool, bool, i32),
    control_since_touchdown: bool,
    touchdown_tick: u32,
    /// The contact-event class counted on this tick (10: none), and each tally hit
    /// (recovery, landing, start-up, other) by that class.
    event_now: usize,
    join: [[u32; 11]; 4],
}

/// The classes of the contact-event count.
pub const EVENT_NAMES: [&str; 10] = [
    "descent",
    "grounded_landing",
    "after_landing_with_control",
    "attack_recovery",
    "attack_startup_or_active",
    "chain_after_a_hit",
    "guarding",
    "other_free",
    "other_no_control",
    "total",
];

const TALLY_BEGUN: usize = 0;
const TALLY_IN_REACH: usize = 1;
const TALLY_TOOK_LIFE: usize = 2;
const TALLY_GUARDED: usize = 3;
const TALLY_ON_RECOVERY: usize = 4;
const TALLY_ON_LANDING: usize = 5;
const TALLY_ON_STARTUP: usize = 6;
const TALLY_ON_OTHER: usize = 7;
const TALLY_OFFERED_RECOVERY: usize = 8;
const TALLY_OFFERED_LANDING: usize = 9;
const TALLY_PUNISHED_RECOVERY: usize = 10;
const TALLY_PUNISHED_LANDING: usize = 11;
/// A landing is this many ticks after the last tick in the air.
const LANDING_TICKS: u32 = 12;

impl Default for SweepTally {
    fn default() -> Self {
        Self {
            round: 0,
            was_fought: false,
            counts: [[0; 12]; 3],
            in_trip: false,
            trip_touched: false,
            last: (false, false, false, false),
            last_air_tick: 0,
            ticks: 0,
            tail_open: 0,
            tail_punished: false,
            events: [0; 10],
            events_in_trip: 0,
            before: (0, MoveType::Idle, StateType::Standing, false, false, false, i32::MAX),
            control_since_touchdown: false,
            touchdown_tick: 0,
            event_now: 10,
            join: [[0; 11]; 4],
        }
    }
}

impl SweepTally {
    /// The contact-event count as text.
    fn events_text(&self) -> String {
        let parts: Vec<String> = EVENT_NAMES
            .iter()
            .zip(self.events)
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        let join: Vec<String> = self
            .join
            .iter()
            .map(|row| row.iter().map(|count| count.to_string()).collect::<Vec<_>>().join(","))
            .collect();
        format!(
            "{} in_trip {} join {}",
            parts.join(" "),
            self.events_in_trip,
            join.join("/")
        )
    }

    /// One tick of the contact-event count.
    fn count_events(
        &mut self,
        me: &Player,
        opponent: &Player,
        theirs: &MoveCatalog,
        trip_state: Option<i32>,
        fought: bool,
    ) {
        let air = opponent.state_type() == StateType::Air;
        let attack = opponent.move_type() == MoveType::Attack;
        let profile = theirs.attack_in_state(opponent.state_number());
        let past_active = attack && !air && profile.is_some_and(|attack| opponent.time() >= attack.active_until());
        let life = opponent.life();
        let (state_before, move_before, type_before, control_before, past_before, guard_before, life_before) =
            self.before;
        let being_hit = opponent.move_type() == MoveType::BeingHit && !(150..=155).contains(&opponent.state_number());
        let new_hit = being_hit
            && (move_before != MoveType::BeingHit || (opponent.state_number() != state_before && life < life_before));
        let by_script = opponent.get_hit.attacker_id == me.cells[cell::ID];
        if fought && new_hit && by_script {
            let class = if move_before == MoveType::BeingHit && !guard_before {
                5
            } else if guard_before {
                6
            } else if type_before == StateType::Air {
                0
            } else if past_before {
                3
            } else if move_before == MoveType::Attack {
                4
            } else if self.ticks.saturating_sub(self.touchdown_tick) <= 40
                && self.touchdown_tick > 0
                && !control_before
                && !self.control_since_touchdown
            {
                1
            } else if self.ticks.saturating_sub(self.touchdown_tick) <= 40 && self.touchdown_tick > 0 {
                2
            } else if control_before {
                7
            } else {
                8
            };
            self.events[class] += 1;
            self.event_now = class;
            self.events[9] += 1;
            self.events_in_trip += trip_state.is_some_and(|state| me.state_number() == state) as u32;
        }
        if type_before == StateType::Air && !air {
            self.touchdown_tick = self.ticks;
            self.control_since_touchdown = false;
        }
        if !air && opponent.has_control() {
            self.control_since_touchdown = true;
        }
        let guarding = is_common_guard_state(opponent.state_number());
        self.before = (
            opponent.state_number(),
            opponent.move_type(),
            opponent.state_type(),
            opponent.has_control(),
            past_active,
            guarding,
            life,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn watch(
        &mut self,
        me: &Player,
        opponent: &Player,
        mine: &MoveCatalog,
        theirs: &MoveCatalog,
        trip: Option<PickedMove>,
        fought: bool,
        front: f64,
    ) {
        self.event_now = 10;
        self.count_events(
            me,
            opponent,
            theirs,
            trip.map(|trip| mine.moves()[trip.index as usize].state),
            fought,
        );
        if fought && !self.was_fought {
            self.round += 1;
        }
        self.was_fought = fought;
        self.ticks += 1;
        if !fought || self.round == 0 {
            return;
        }
        let round = (self.round - 1).min(2);
        let Some(trip) = trip else {
            return;
        };
        let trip_state = mine.moves()[trip.index as usize].state;
        let in_reach = (opponent.position.x - me.position.x).abs() <= trip.reach as f64 + front;
        let counts = &mut self.counts[round];
        let in_trip_now = me.state_number() == trip_state;
        if in_trip_now && !self.in_trip {
            counts[TALLY_BEGUN] += 1;
            counts[TALLY_IN_REACH] += in_reach as u32;
            self.trip_touched = false;
        }
        let air = opponent.state_type() == StateType::Air;
        if air {
            self.last_air_tick = self.ticks;
        }
        let attack = opponent.move_type() == MoveType::Attack;
        let attack_profile = theirs.attack_in_state(opponent.state_number());
        let past_active =
            attack && !air && attack_profile.is_some_and(|attack| opponent.time() >= attack.active_until());
        let startup = attack && attack_profile.is_some_and(|attack| opponent.time() < attack.startup);
        let landing = air
            || (!opponent.has_control()
                && !attack
                && self.ticks - self.last_air_tick <= LANDING_TICKS
                && opponent.move_type() != MoveType::BeingHit);
        // Tails offered in reach: each stretch of recovery or landing counted once.
        let offered = if past_active && in_reach {
            1
        } else if landing && !air && in_reach {
            2
        } else {
            0
        };
        if offered != 0 && self.tail_open != offered && opponent.move_type() != MoveType::BeingHit {
            counts[if offered == 1 {
                TALLY_OFFERED_RECOVERY
            } else {
                TALLY_OFFERED_LANDING
            }] += 1;
            self.tail_open = offered;
            self.tail_punished = false;
        } else if offered == 0 && opponent.move_type() != MoveType::BeingHit {
            self.tail_open = 0;
        }
        let struck = opponent.move_type() == MoveType::BeingHit && !self.trip_touched && in_trip_now;
        if struck {
            self.trip_touched = true;
            if (150..=155).contains(&opponent.state_number()) {
                counts[TALLY_GUARDED] += 1;
            } else {
                counts[TALLY_TOOK_LIFE] += 1;
                let (was_past, was_startup, was_air, was_landing) = self.last;
                let place = if was_past {
                    TALLY_ON_RECOVERY
                } else if was_air || was_landing {
                    TALLY_ON_LANDING
                } else if was_startup {
                    TALLY_ON_STARTUP
                } else {
                    TALLY_ON_OTHER
                };
                counts[place] += 1;
                self.join[place - TALLY_ON_RECOVERY][self.event_now] += 1;
                if self.tail_open != 0 && !self.tail_punished {
                    self.tail_punished = true;
                    counts[if self.tail_open == 1 {
                        TALLY_PUNISHED_RECOVERY
                    } else {
                        TALLY_PUNISHED_LANDING
                    }] += 1;
                }
            }
        }
        self.in_trip = in_trip_now;
        self.last = (past_active, startup, air, landing && !air);
    }
}

impl TacticScript {
    /// The name of the tactic it plays.
    pub fn tactic_name(&self) -> &'static str {
        self.tactic.name()
    }

    /// The sweeper's tally as text, rounds by '/'.
    /// The baiter's counts.
    pub fn bait_tally(&self) -> String {
        let sweep = &self.catalog.sweep;
        format!(
            "entries {} counted {} attack_resets {} chances {} longest {} free_seen {} ticks {} rounds {} gp {}",
            sweep.bait_entries,
            sweep.bait_counted,
            sweep.bait_attack_resets,
            sweep.bait_chances,
            sweep.bait_longest,
            sweep.bait_free_seen,
            sweep.bait_seen_ticks,
            sweep.bait_rounds,
            sweep
                .gp_counts
                .iter()
                .map(|count| count.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    /// The contact-event count.
    pub fn hit_events(&self) -> String {
        self.tally.events_text()
    }

    pub fn sweep_tally(&self) -> String {
        self.tally
            .counts
            .iter()
            .map(|round| {
                round
                    .iter()
                    .map(|count| count.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    pub fn new(tactic: Tactic, seed: i32) -> Self {
        Self {
            tactic,
            every_ticks: EVERY_TICKS,
            random: Random::new(seed.max(1)),
            ticks: 0,
            presses: 0,
            mixed_now: Tactic::Pressure,
            held_direction: ButtonSet::EMPTY,
            direction_ticks: 0,
            held_button: ButtonSet::EMPTY,
            button_ticks: 0,
            threats_seen: [NO_THREAT; THREATS_KEPT],
            crouching_seen: [false; THREATS_KEPT],
            catalog: CatalogPlay::default(),
            person: PersonPlay::default(),
            tally: SweepTally::default(),
            react: if tactic == Tactic::React {
                reactive::ReactPlay::from_environment()
            } else {
                reactive::ReactPlay::default()
            },
            air_then_low: AirThenLowPlay::default(),
        }
    }

    /// What the tactic that answers jumps counted in the match,
    /// as one line; nothing for another tactic.
    pub fn react_line(&self) -> Option<String> {
        (self.tactic == Tactic::React).then(|| self.react.line())
    }

    /// The keep-out fixture's residual counts.
    pub fn residual_line(&self) -> Option<String> {
        (self.tactic == Tactic::React)
            .then(|| self.react.residual_line())
            .flatten()
    }

    /// The keep-out sweeper's further counts, as one line; nothing for another tactic.
    pub fn react_line2(&self) -> Option<String> {
        (self.tactic == Tactic::React).then(|| self.react.line2()).flatten()
    }

    /// Whether the harness is to fill its player's power now (a rising answer that asks for it, while
    /// its player is down).
    pub fn wants_full_power(&self) -> bool {
        self.tactic == Tactic::React && self.react.wants_full_power()
    }

    /// The same script, making its one move every `ticks` when it is
    /// [`Tactic::EverySoOften`]. The others take no notice.
    pub fn every(mut self, ticks: u32) -> Self {
        self.every_ticks = ticks;
        self
    }

    /// Keeps how near what threatens the player in `slot` is on this tick, and says how near
    /// it was a person's reaction ago, with whether the opponent was crouching then.
    fn threat_seen_late(&mut self, state: &FightState, slot: usize, opponent: &Player) -> (f64, bool) {
        let now = self.ticks as usize % THREATS_KEPT;
        // The place written next is the oldest: a person's reaction ago.
        let late = (now + 1) % THREATS_KEPT;
        self.threats_seen[now] = threat_to(state, slot);
        self.crouching_seen[now] = opponent.state_type() == StateType::Crouching;
        let seen = self.threats_seen[late];
        let distance = if seen == NO_THREAT { f64::MAX } else { seen as f64 };
        (distance, self.crouching_seen[late])
    }

    /// What the person with the buttons of `input` holds on the next tick of `state`, for the
    /// root player that is theirs and still stands. Nothing when none is.
    pub fn next_for_person(&mut self, state: &FightState, input: usize) -> ButtonSet {
        match persons_slot(state, input) {
            Some(slot) => self.next(state, slot),
            None => ButtonSet::EMPTY,
        }
    }

    /// What the root player in `slot` holds on the next tick of `state`, playing against
    /// whoever it fights. Nothing when there is no one. A tactic made from a catalog holds
    /// nothing here: it is played by [`next_buttons`](Self::next_buttons), which is given the catalog.
    pub fn next(&mut self, state: &FightState, slot: usize) -> ButtonSet {
        self.ticks += 1;
        self.plain(self.tactic, state, slot)
    }

    /// The same for any tactic, those made from a catalog among them: `data` is the fight's.
    pub fn next_buttons(&mut self, state: &FightState, data: &FightData, slot: usize) -> ButtonSet {
        self.ticks += 1;
        if self.tactic == Tactic::Replay {
            return self.replay(state);
        }
        if !self.tactic.is_from_catalog() {
            return self.plain(self.tactic, state, slot);
        }
        let held = self.catalog_made(state, data, slot);
        self.catalog.held_last = held;
        // What the tactic that answers jumps held, whoever chose it, for its held entry.
        if self.tactic == Tactic::React {
            self.react.note_held(held, state.players[slot].facing.is_left());
        }
        held
    }

    /// What the plain `tactic` holds on this tick.
    fn plain(&mut self, tactic: Tactic, state: &FightState, slot: usize) -> ButtonSet {
        let me = &state.players[slot];
        let Some(opponent) = me.faced_opponent(&state.players) else {
            return ButtonSet::EMPTY;
        };
        let opponent = &state.players[opponent];
        let distance = (opponent.position.x - me.position.x).abs();
        let (toward, away) = if opponent.position.x >= me.position.x {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let tactic = match tactic {
            Tactic::JumpsThenLows if state.round.fought_ticks < SWITCH_AFTER_TICKS => Tactic::JumpIns,
            Tactic::JumpsThenLows => Tactic::Lows,
            Tactic::Mixed => {
                if self.ticks % MIX_EVERY_TICKS == 1 {
                    let pick = self.random.new_int(0, MIXED_FROM.len() as i32 - 1);
                    self.mixed_now = MIXED_FROM[pick as usize];
                }
                self.mixed_now
            }
            tactic => tactic,
        };
        // A press is held a moment and then let go, so that the next one is a press.
        let phase = self.ticks % (PRESS_TICKS + PRESS_GAP);
        let pressing = phase < PRESS_TICKS;
        if phase == 0 {
            self.presses += 1;
        }
        let attack = ATTACKS[self.presses as usize % ATTACKS.len()];
        let kick = [PlayerButton::A, PlayerButton::B][self.presses as usize % 2];
        let far = distance > STRIKING_DISTANCE;
        let in_the_air = me.state_type() == StateType::Air;
        let mut held = ButtonSet::EMPTY;
        match tactic {
            Tactic::Pressure => {
                if far || !pressing {
                    held.insert(toward);
                }
                if !far && pressing {
                    held.insert(attack);
                }
            }
            Tactic::Lows => {
                if far {
                    held.insert(toward);
                } else {
                    held.insert(PlayerButton::Down);
                    if pressing {
                        held.insert(kick);
                    }
                }
            }
            Tactic::JumpIns => {
                if in_the_air {
                    if me.velocity.y > 0.0 && pressing {
                        held.insert(PlayerButton::B);
                    }
                } else {
                    held.insert(PlayerButton::Up);
                    held.insert(toward);
                }
            }
            Tactic::Turtle => {
                held.insert(away);
                held.insert(PlayerButton::Down);
                if !far && self.ticks % TURTLE_POKE_EVERY < PRESS_TICKS {
                    held = ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::A);
                }
            }
            Tactic::Throws => {
                held.insert(toward);
                if distance < THROWING_DISTANCE && pressing {
                    held.insert(PlayerButton::Y);
                }
            }
            Tactic::Mash => held = self.mash(),
            Tactic::WalkInGuarding => {
                let (threat, crouching) = self.threat_seen_late(state, slot, opponent);
                if threat <= GUARDS_WITHIN {
                    held.insert(away);
                    if crouching {
                        held.insert(PlayerButton::Down);
                    }
                } else if far || !pressing {
                    held.insert(toward);
                } else {
                    held.insert(attack);
                }
            }
            Tactic::AirThenLow => {
                held = self.air_then_low(me, distance, toward, opponent.move_type() == MoveType::BeingHit)
            }
            Tactic::JumpsThenLows | Tactic::Mixed | Tactic::Idle => {}
            Tactic::Repeat
            | Tactic::RepeatSecond
            | Tactic::RepeatThird
            | Tactic::Zoner
            | Tactic::Aloft
            | Tactic::Runaway
            | Tactic::CrossOver
            | Tactic::WhiffPunisher
            | Tactic::AnyMove
            | Tactic::Transformed
            | Tactic::Newcomer
            | Tactic::Casual
            | Tactic::FiresAndBacksOff
            | Tactic::LandsOnYou
            | Tactic::EverySoOften
            | Tactic::Bait
            | Tactic::ChangesWhenAnswered
            | Tactic::ShotAndRetreat
            | Tactic::TeleportThenStrike
            | Tactic::PassiveAtRange
            | Tactic::PressureComesBack
            | Tactic::AwayThenStill
            | Tactic::Replay
            | Tactic::Sweeper
            | Tactic::Baiter
            | Tactic::Striker
            | Tactic::GuardPunisher
            | Tactic::React
            | Tactic::TwoLightsOneReserve => {}
        }
        held
    }

    /// The air-then-low loop. In the air it presses its strong kick
    /// on its first two falling ticks; on the ground after a jump it holds down and presses the
    /// strong kick every other tick until its sweep is entered or the try is over; free, it walks
    /// in to its distance and jumps forward.
    fn air_then_low(&mut self, me: &Player, distance: f64, toward: PlayerButton, opponent_held: bool) -> ButtonSet {
        let play = &mut self.air_then_low;
        let in_the_air = me.state_type() == StateType::Air;
        if me.move_type() == MoveType::BeingHit {
            *play = AirThenLowPlay {
                was_in_the_air: in_the_air,
                ..AirThenLowPlay::default()
            };
            return ButtonSet::EMPTY;
        }
        let follow = atl_follow();
        let env_u32 = |name: &str| std::env::var(name).ok().and_then(|value| value.parse::<u32>().ok());
        if in_the_air {
            if !play.was_in_the_air {
                play.air_ticks = 0;
                // The second jump of the high follow-up.
                if play.landed_for.is_some() && follow == AtlFollow::High {
                    play.second = true;
                    play.landed_for = None;
                    play.kick_ticks = 0;
                }
            }
            play.was_in_the_air = true;
            play.air_ticks += 1;
            let kick_at: Option<u32> = if play.second {
                Some(env_u32("AIR_THEN_LOW_HIGH_AT").unwrap_or(ATL_HIGH_AT))
            } else {
                env_u32("AIR_THEN_LOW_KICK_AT")
            };
            let due = match kick_at {
                Some(at) => play.air_ticks >= at,
                None => me.velocity.y > 0.0,
            };
            // An empty first jump (`AIR_THEN_LOW_EMPTY`), and the light kick in its place (`AIR_THEN_LOW_KICK=a`).
            let empty = !play.second && std::env::var_os("AIR_THEN_LOW_EMPTY").is_some();
            let kick = if !play.second && std::env::var("AIR_THEN_LOW_KICK").as_deref() == Ok("a") {
                PlayerButton::A
            } else {
                PlayerButton::B
            };
            if due && play.kick_ticks < 2 && !empty {
                play.kick_ticks += 1;
                return ButtonSet::EMPTY.with(kick);
            }
            return ButtonSet::EMPTY;
        }
        if play.was_in_the_air {
            play.was_in_the_air = false;
            if std::mem::take(&mut play.second) {
                play.landed_for = None;
                play.kick_ticks = 0;
            } else {
                play.landed_for = Some(0);
            }
        }
        if let Some(ticks) = play.landed_for.filter(|_| follow != AtlFollow::Sweep) {
            let (over, held) = match follow {
                AtlFollow::High => (ticks >= ATL_HIGH_TICKS, ButtonSet::EMPTY.with(PlayerButton::Up)),
                AtlFollow::Strike => (
                    me.state_number() == ATL_STRIKE_STATE || ticks >= AIR_THEN_LOW_SWEEP_TICKS,
                    if ticks % 2 == 0 {
                        ButtonSet::EMPTY.with(PlayerButton::B)
                    } else {
                        ButtonSet::EMPTY
                    },
                ),
                _ => {
                    let mut held = ButtonSet::EMPTY.with(toward);
                    // The stock throw takes no body being hit: pressed then, its button makes a strong punch.
                    if distance < ATL_THROW_WITHIN && ticks % 2 == 0 && !opponent_held {
                        held.insert(PlayerButton::Y);
                    }
                    (me.state_number() == ATL_THROW_STATE || ticks >= ATL_THROW_TICKS, held)
                }
            };
            if over {
                play.landed_for = None;
                play.kick_ticks = 0;
                return ButtonSet::EMPTY;
            }
            play.landed_for = Some(ticks + 1);
            return held;
        }
        if let Some(ticks) = play.landed_for {
            if me.state_number() == AIR_THEN_LOW_SWEEP_STATE || ticks >= AIR_THEN_LOW_SWEEP_TICKS {
                play.landed_for = None;
                play.kick_ticks = 0;
                return ButtonSet::EMPTY;
            }
            play.landed_for = Some(ticks + 1);
            let held = ButtonSet::EMPTY.with(PlayerButton::Down);
            return if ticks % 2 == 0 {
                held.with(PlayerButton::B)
            } else {
                held
            };
        }
        if !me.has_control() {
            return ButtonSet::EMPTY;
        }
        play.kick_ticks = 0;
        let from = std::env::var("AIR_THEN_LOW_FROM")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(AIR_THEN_LOW_FROM);
        if distance > from {
            ButtonSet::EMPTY.with(toward)
        } else {
            ButtonSet::EMPTY.with(PlayerButton::Up).with(toward)
        }
    }

    /// What a tactic made from a catalog holds on this tick.
    fn catalog_made(&mut self, state: &FightState, data: &FightData, slot: usize) -> ButtonSet {
        let me = &state.players[slot];
        let Some(opponent) = me.faced_opponent(&state.players) else {
            return ButtonSet::EMPTY;
        };
        let opponent = &state.players[opponent];
        // The tactic that answers jumps plays its base tactic
        // when it isn't answering, and counts what its answers came to on every fought tick.
        let tactic = if self.tactic == Tactic::React {
            if state.is_fought() {
                self.react.count(me, opponent);
                // And the other side's attacks on the ground.
                let theirs = &data.characters.get(opponent.character).moves;
                let unit = data.game_width as f64 / WRITTEN_FOR_WIDTH;
                self.react
                    .count_ground(me, opponent, theirs, front_of(me, data), front_of(opponent, data), unit);
            } else {
                self.react.between_rounds();
            }
            self.react.setting.base
        } else {
            self.tactic
        };
        // The sweeper's tally, every tick, rounds included.
        if matches!(
            tactic,
            Tactic::Sweeper | Tactic::Baiter | Tactic::Striker | Tactic::GuardPunisher
        ) {
            let front = front_of(opponent, data);
            let mine = &data.characters.get(me.character).moves;
            let theirs = &data.characters.get(opponent.character).moves;
            self.tally.watch(
                me,
                opponent,
                mine,
                theirs,
                self.catalog.sweep.trip,
                state.is_fought(),
                front,
            );
        }
        if !state.is_fought() {
            // Between rounds nothing is held, and nothing is carried into the next but what
            // was found out about the character's moves.
            self.catalog = CatalogPlay {
                picks: self.catalog.picks,
                their_picks: self.catalog.their_picks,
                rotation: self.catalog.rotation,
                missed_once: self.catalog.missed_once,
                given_up: self.catalog.given_up,
                harassment: self.catalog.harassment.between_rounds(),
                // The baiter's counts are the match's.
                sweep: self.catalog.sweep.counts_only(),
                ..CatalogPlay::default()
            };
            self.person.end_round();
            return ButtonSet::EMPTY;
        }
        let mine = &data.characters.get(me.character).moves;
        let theirs = &data.characters.get(opponent.character).moves;
        let play = &mut self.catalog;
        if !play.picks.picked || play.picks.digest != mine.digest() {
            play.picks = MovePicks::of(mine);
            if tactic == Tactic::TwoLightsOneReserve {
                let lights = play
                    .picks
                    .lightest
                    .map(|light| light.map(|light| (mine.moves()[light.index as usize].state, light.reach)));
                eprintln!(
                    "TWO-LIGHTS lights {:?} reserved state {} {:?}",
                    lights, play.picks.reserved_state, play.picks.reserved
                );
            }
            play.harassment.pick_from(mine);
        }
        if !play.their_picks.picked || play.their_picks.digest != theirs.digest() {
            play.their_picks = MovePicks::of(theirs);
        }
        let opponent_is_right = opponent.position.x >= me.position.x;
        let (toward, away) = if opponent_is_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let unit = data.game_width as f64 / WRITTEN_FOR_WIDTH;
        let in_the_air = me.state_type() == StateType::Air;
        let free = me.has_control() && !in_the_air;
        play.watch_the_corner(me, away, free, unit);
        let scene = Scene {
            me,
            opponent,
            mine,
            theirs,
            distance: (opponent.position.x - me.position.x).abs(),
            toward,
            away,
            opponent_is_right,
            in_the_air,
            free,
            unit,
            my_front: front_of(me, data),
            their_front: front_of(opponent, data),
            their_height: height_of(opponent, data),
            jump_travel: jump_travel_of(me, data).unwrap_or(CROSS_FROM_UNKNOWN * unit / CROSS_FROM_PART_OF_JUMP),
            cornered: play.stuck_ticks >= CORNERED_AFTER_TICKS,
        };
        if tactic == Tactic::ChangesWhenAnswered {
            play.harassment.watch_answers(me);
        }
        if matches!(
            tactic,
            Tactic::Sweeper | Tactic::Baiter | Tactic::Striker | Tactic::GuardPunisher
        ) {
            play.sweep.watch(opponent, &mut self.random);
            if tactic == Tactic::GuardPunisher {
                if play.sweep.gp_count == 0 && !play.sweep.looked {
                    play.sweep.gp_pick(mine);
                }
                play.sweep.gp_watch(me, opponent);
            }
            if !play.sweep.looked {
                play.sweep.looked = true;
                play.sweep.trip = heaviest_trip(mine, tactic != Tactic::Striker);
                play.sweep.trip_lead = play.sweep.trip.map_or(0, |trip| {
                    let profile = &mine.moves()[trip.index as usize];
                    mine.attack_of(profile).map_or(0, |attack| attack.startup) + profile.ticks_to_enter as i32
                });
            }
        }
        let fall = {
            let character = data.characters.get(opponent.character);
            (character.constants.value(FALL_ACCELERATION) * character.local_scale_in(data.game_width).factor()) as f64
        };
        if self.tactic == Tactic::React {
            // Whether the other side's attack boxes touched its player's body on the last hit check.
            let other_slot = me.faced_opponent(&state.players).unwrap_or(slot);
            self.react.note_touch(state.hit_check.boxes_touched(other_slot, slot));
            let view = reactive::ReactView {
                me,
                other: opponent,
                mine,
                unit,
                their_fall: fall,
                theirs,
                my_front: scene.my_front,
                their_front: scene.their_front,
                // How tall each body stands, for the anti-air.
                my_height: height_of(me, data),
                their_height: scene.their_height,
                // The other side's walk and getting up.
                their_walk: {
                    let character = data.characters.get(opponent.character);
                    (character.constants.value(WALK_FORWARD_SPEED) * character.local_scale_in(data.game_width).factor())
                        .abs() as f64
                },
                // Its own walk, for following a knocked-down computer.
                my_walk: {
                    let character = data.characters.get(me.character);
                    (character.constants.value(WALK_FORWARD_SPEED) * character.local_scale_in(data.game_width).factor())
                        .abs() as f64
                },
                their_getup: data
                    .characters
                    .get(opponent.character)
                    .animations
                    .get(KEEP_OUT_GETTING_UP_ANIMATION)
                    .and_then(|animation| animation.total_time())
                    .map_or(-1, |ticks| ticks as i32),
            };
            let (held, began) = self.react.respond(&view);
            if began {
                // An answer begins: what the base tactic was entering or jumping is let go.
                play.entry = MoveEntry::default();
                play.jump_ticks = 0;
            }
            if let Some(held) = held {
                return held;
            }
        }
        play.follow_the_lead_in(me, mine);
        if let Some(held) = play.entry.step(me, mine) {
            return held;
        }
        play.learn_from_the_entry();
        if play.jump_ticks > 0 && !in_the_air {
            play.jump_ticks -= 1;
            return play.jump_held;
        }
        play.jump_ticks = 0;
        match tactic {
            Tactic::Repeat | Tactic::RepeatSecond | Tactic::RepeatThird => {
                let place = match tactic {
                    Tactic::Repeat => 0,
                    Tactic::RepeatSecond => 1,
                    _ => 2,
                };
                // A character with fewer attacks repeats its longest; one with none presses on.
                let longest = play.picks.longest;
                let picked = play.working(&longest).nth(place).or(play.working(&longest).next());
                match picked {
                    Some(picked) => play.repeat(&scene, picked),
                    None => self.plain(Tactic::Pressure, state, slot),
                }
            }
            Tactic::Zoner => play.zoner(&scene, self.ticks),
            Tactic::Aloft => play.aloft(&scene, self.ticks),
            Tactic::Runaway => play.runaway(&scene, self.ticks),
            Tactic::CrossOver => play.cross_over(&scene),
            Tactic::WhiffPunisher => play.whiff_punisher(&scene),
            Tactic::AnyMove if play.picks.move_count == 0 => self.mash(),
            Tactic::AnyMove => {
                if play.wait_ticks > 0 {
                    play.wait_ticks -= 1;
                    return ButtonSet::EMPTY;
                }
                // Each move of the catalog as likely as any other, whether or not it can be
                // made from here.
                let index = self.random.new_int(0, play.picks.move_count as i32 - 1) as u16;
                play.wait_ticks = ANY_MOVE_GAP_TICKS;
                play.entry.start(index);
                play.entry.step(me, mine).unwrap_or(ButtonSet::EMPTY)
            }
            Tactic::Transformed => match play.transform(&scene) {
                Some(held) => held,
                None => self.plain(Tactic::Pressure, state, slot),
            },
            Tactic::Newcomer | Tactic::Casual => {
                let persona = tactic.persona().expect("a person-like tactic has its numbers");
                let threat = threat_to(state, slot);
                self.person
                    .next(persona, &scene, play, threat, self.ticks, &mut self.random)
            }
            Tactic::FiresAndBacksOff => play.harass_from_far(&scene, None),
            Tactic::Bait => play.harass_from_far(&scene, Some(&mut self.random)),
            Tactic::EverySoOften => play.every_so_often(&scene, self.ticks, self.every_ticks),
            Tactic::ShotAndRetreat => play.shot_and_retreat(&scene),
            Tactic::PassiveAtRange => play.passive_at_range(&scene, self.ticks, &mut self.random),
            Tactic::Replay => ButtonSet::EMPTY,
            Tactic::Sweeper | Tactic::Striker => play.sweeper(&scene, fall, false),
            Tactic::GuardPunisher => play.guard_punisher(&scene),
            Tactic::Baiter => {
                let ticks = self.ticks;
                if ticks < play.sweep.bait_until {
                    play.sweep.bait_rotation = play.sweep.bait_rotation.wrapping_add(1);
                    if (play.sweep.bait_rotation / 120).is_multiple_of(2) {
                        self.plain(Tactic::Throws, state, slot)
                    } else {
                        self.plain(Tactic::JumpIns, state, slot)
                    }
                } else {
                    let held = play.sweeper(&scene, fall, true);
                    play.sweep.bait_sweep_ticks += 1;
                    if play.sweep.bait_sweep_ticks >= BAIT_EVERY_TICKS {
                        play.sweep.bait_sweep_ticks = 0;
                        play.sweep.declined = 0;
                        play.sweep.bait_until = ticks + BAIT_TICKS;
                        play.sweep.bait_entries += 1;
                    }
                    held
                }
            }
            Tactic::TwoLightsOneReserve => play.two_lights_one_reserve(&scene, state.round.fought_ticks.max(0) as u32),
            Tactic::AwayThenStill => {
                if state.round.fought_ticks < AWAY_TICKS {
                    play.runaway(&scene, self.ticks)
                } else {
                    ButtonSet::EMPTY
                }
            }
            Tactic::PressureComesBack => {
                if firing_phase(state.round.fought_ticks) {
                    play.shot_and_retreat(&scene)
                } else {
                    play.passive_at_range(&scene, self.ticks, &mut self.random)
                }
            }
            Tactic::TeleportThenStrike => match play.teleport_then_strike(&scene) {
                Some(held) => held,
                None => self.plain(Tactic::Pressure, state, slot),
            },
            Tactic::LandsOnYou => match play.lands_on_you(&scene) {
                Some(held) => held,
                None => self.plain(Tactic::JumpIns, state, slot),
            },
            Tactic::ChangesWhenAnswered => match (play.harassment.pattern(), play.far_attack()) {
                (Pattern::Repeat, Some(picked)) => play.repeat(&scene, picked),
                (Pattern::Repeat, None) => self.plain(Tactic::Pressure, state, slot),
                (Pattern::JumpIns, _) => self.plain(Tactic::JumpIns, state, slot),
                (Pattern::FromFar, _) => play.harass_from_far(&scene, None),
            },
            plain => self.plain(plain, state, slot),
        }
    }

    fn mash(&mut self) -> ButtonSet {
        const DIRECTIONS: [PlayerButton; 4] = [
            PlayerButton::Up,
            PlayerButton::Down,
            PlayerButton::Left,
            PlayerButton::Right,
        ];
        self.direction_ticks -= 1;
        if self.direction_ticks <= 0 {
            self.held_direction = ButtonSet::EMPTY;
            if self.random.new_int(1, MASH_DIRECTION_ONE_IN) == 1 {
                let direction = DIRECTIONS[self.random.new_int(0, 3) as usize];
                self.held_direction = ButtonSet::EMPTY.with(direction);
                self.direction_ticks = self.random.new_int(1, MASH_DIRECTION_MOST);
            }
        }
        self.button_ticks -= 1;
        if self.button_ticks <= 0 {
            self.held_button = ButtonSet::EMPTY;
            if self.random.new_int(1, MASH_BUTTON_ONE_IN) == 1 {
                let button = ATTACKS[self.random.new_int(0, 3) as usize];
                self.held_button = ButtonSet::EMPTY.with(button);
                self.button_ticks = self.random.new_int(1, MASH_BUTTON_MOST);
            }
        }
        self.held_direction.union(self.held_button)
    }
}

/// Whether a press of the scripts' rhythm is down on tick `ticks`.
fn pressing_on(ticks: u32) -> bool {
    ticks % (PRESS_TICKS + PRESS_GAP) < PRESS_TICKS
}

impl CatalogPlay {
    /// Takes in where the player is: holding back on the ground without moving is having its
    /// back to the edge, until it is somewhere else.
    fn watch_the_corner(&mut self, me: &Player, away: PlayerButton, free: bool, unit: f64) {
        let x = me.position.x;
        let directions = self.held_last.only(&[
            PlayerButton::Up,
            PlayerButton::Down,
            PlayerButton::Left,
            PlayerButton::Right,
        ]);
        let backing = free && directions == ButtonSet::EMPTY.with(away);
        if backing && (x - self.last_x).abs() < STUCK_STEP * unit {
            self.stuck_ticks = self.stuck_ticks.saturating_add(1);
            if self.stuck_ticks == CORNERED_AFTER_TICKS {
                self.stuck_x = x;
            }
        } else if backing || (x - self.stuck_x).abs() > OUT_OF_THE_CORNER * unit {
            self.stuck_ticks = 0;
        }
        self.last_x = x;
    }

    /// Starts entering `picked`, and says what its first tick holds.
    fn start_move(&mut self, scene: &Scene, picked: PickedMove) -> ButtonSet {
        self.entry.start(picked.index);
        self.entry.step(scene.me, scene.mine).unwrap_or(ButtonSet::EMPTY)
    }

    /// Starts a jump, with `direction` held when there is one.
    fn jump(&mut self, direction: Option<PlayerButton>) -> ButtonSet {
        let mut held = ButtonSet::EMPTY.with(PlayerButton::Up);
        if let Some(direction) = direction {
            held.insert(direction);
        }
        self.jump_held = held;
        self.jump_ticks = JUMP_HOLD_TICKS;
        held
    }

    /// Takes in how the move just entered ended: one whose buttons led nowhere twice running
    /// is given up for the match.
    fn learn_from_the_entry(&mut self) {
        let Some(entered) = self.entry.take_finished() else {
            return;
        };
        if !entered.came_out && self.missed_once.has(entered.index) {
            self.given_up.set(entered.index, true);
        }
        self.missed_once.set(entered.index, !entered.came_out);
    }

    /// Those of `picks` that haven't been given up, in their order.
    fn working<'a>(&'a self, picks: &'a [Option<PickedMove>]) -> impl Iterator<Item = PickedMove> + 'a {
        picks
            .iter()
            .flatten()
            .copied()
            .filter(|picked| !self.given_up.has(picked.index))
    }

    /// The next of `picks` that works and the player has the power for, in turn.
    fn next_of(&mut self, picks: &[Option<PickedMove>], power: i32) -> Option<PickedMove> {
        let count = self.working(picks).filter(|picked| power >= picked.power_cost).count();
        if count == 0 {
            return None;
        }
        self.rotation = self.rotation.wrapping_add(1);
        let place = self.rotation as usize % count;
        self.working(picks)
            .filter(|picked| power >= picked.power_cost)
            .nth(place)
    }

    /// The next of the character's attacks in the air, in turn.
    fn next_air_move(&mut self, scene: &Scene) -> Option<PickedMove> {
        let air = self.picks.air;
        self.next_of(&air, scene.me.power())
    }

    /// The strike to poke with: the quick one that reaches farthest, or the longest of all
    /// when none is quick.
    fn poke(&self) -> Option<PickedMove> {
        self.working(&self.picks.quick)
            .next()
            .or(self.working(&self.picks.longest).next())
    }

    fn two_lights_one_reserve(&mut self, scene: &Scene, fought_ticks: u32) -> ButtonSet {
        /// Late in a round: after twenty seconds fought, or once either side is down to half.
        const RESERVE_AFTER_TICKS: u32 = 1200;
        if !scene.free {
            return ButtonSet::EMPTY;
        }
        let half = |player: &Player| player.life() * 2 <= player.life_maximum();
        let late = fought_ticks >= RESERVE_AFTER_TICKS || half(scene.me) || half(scene.opponent);
        let reserved = self.picks.reserved.filter(|picked| !self.given_up.has(picked.index));
        if let (false, true, Some(reserved)) = (self.reserved_used, late, reserved) {
            if scene.me.power() >= reserved.power_cost {
                if scene.distance > reserved.reach as f64 + scene.their_front {
                    return ButtonSet::EMPTY.with(scene.toward);
                }
                self.reserved_used = true;
                return self.start_move(scene, reserved);
            }
        }
        let lights = self.picks.lightest;
        match self.next_of(&lights, scene.me.power()) {
            Some(picked) => self.repeat(scene, picked),
            None => ButtonSet::EMPTY.with(scene.toward),
        }
    }

    fn repeat(&mut self, scene: &Scene, picked: PickedMove) -> ButtonSet {
        if !scene.free {
            return ButtonSet::EMPTY;
        }
        let reach = picked.reach as f64 + scene.their_front - REPEAT_INSIDE * scene.unit;
        if scene.distance > reach {
            return ButtonSet::EMPTY.with(scene.toward);
        }
        self.start_move(scene, picked)
    }

    fn zoner(&mut self, scene: &Scene, ticks: u32) -> ButtonSet {
        let ranged = self.picks.ranged;
        if self.working(&ranged).next().is_none() {
            // Nothing to fire: all that is left of it is keeping away.
            return self.runaway(scene, ticks);
        }
        if scene.in_the_air {
            return ButtonSet::EMPTY;
        }
        if !scene.free {
            return scene.guard_low();
        }
        if scene.distance < ZONER_NEAR * scene.unit {
            return if scene.cornered {
                self.jump(Some(scene.toward))
            } else if scene.distance < ZONER_CLOSE * scene.unit {
                self.jump(Some(scene.away))
            } else {
                ButtonSet::EMPTY.with(scene.away)
            };
        }
        // Everything it fires, in turn, that it has the power for.
        if let Some(picked) = self.next_of(&ranged, scene.me.power()) {
            return self.start_move(scene, picked);
        }
        // Without the power for any of it, it earns some with its longest attack, as someone
        // who wants to fire does; with no attack either, it keeps away.
        let longest = self.working(&self.picks.longest).next();
        match longest {
            Some(picked) => self.repeat(scene, picked),
            None => self.runaway(scene, ticks),
        }
    }

    /// Stays up in `flight`, which the character's rehearsal measured: enters it whenever it
    /// isn't in it, flies to where the next of the attacks seen to come out up there reaches
    /// the opponent, along the floor and in height, and makes it.
    fn fly(&mut self, scene: &Scene, flight: &MoveMode) -> ButtonSet {
        let me = scene.me;
        if !flight.sign.shows_in_state(me.state_number()) {
            if !me.has_control() {
                return ButtonSet::EMPTY;
            }
            self.entry.start(flight.entered_by);
            return self.entry.step(me, scene.mine).unwrap_or(ButtonSet::EMPTY);
        }
        let stays_up = |kept: &&mugen_characters::ModeMove| {
            kept.seen.is_some() && !kept.leaves && !self.given_up.has(kept.move_index)
        };
        let attacks = flight.moves.iter().filter(stays_up).count();
        let next = flight
            .moves
            .iter()
            .filter(stays_up)
            .nth(self.rotation as usize % attacks.max(1));
        let attack = next.and_then(|kept| {
            let profile = scene.mine.moves().get(kept.move_index as usize)?;
            Some((kept.move_index, scene.mine.attack_in_mode(profile, kept)?))
        });
        let mut held = ButtonSet::EMPTY;
        // With nothing to attack with up there, it flies at the opponent's head.
        let (reach, middle) = attack.map_or((0.0, 0.0), |(_, attack)| {
            let reach = attack.farthest_front.max(attack.reach.front) as f64;
            (reach, (attack.reach.top + attack.reach.bottom) as f64 / 2.0)
        });
        let their_middle = -scene.opponent.position.y + scene.their_height / 2.0;
        let level = (their_middle + middle).max(FLIGHT_CLEARANCE * scene.unit);
        let height = -me.position.y;
        let tolerance = FLIGHT_LEVEL_TOLERANCE * scene.unit;
        if height < level - tolerance {
            held.insert(PlayerButton::Up);
        } else if height > level + tolerance {
            held.insert(PlayerButton::Down);
        }
        if scene.distance > reach + scene.their_front - FLIGHT_INSIDE * scene.unit {
            held.insert(scene.toward);
        }
        match attack {
            Some((index, _)) if held.is_empty() => {
                self.rotation = self.rotation.wrapping_add(1);
                self.entry.start_in_mode(index, flight.sign);
                self.entry.step(me, scene.mine).unwrap_or(ButtonSet::EMPTY)
            }
            _ => held,
        }
    }

    /// Enters the first mode of the character's that leaves it on its feet, when it has one
    /// it isn't in, is free, and has the power. Nothing otherwise: whoever asks plays on.
    fn transform(&mut self, scene: &Scene) -> Option<ButtonSet> {
        let me = scene.me;
        let mode = scene.mine.modes().iter().find(|mode| !mode.sign.replaces_moves())?;
        let variables = &me.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
        let in_it = mode.sign.shows(me.state_number(), variables, &me.float_variables);
        let cost = scene.mine.moves().get(mode.entered_by as usize)?.power_cost;
        let can = scene.free && !self.given_up.has(mode.entered_by) && me.power() >= cost.max(mode.power_spent);
        (!in_it && can).then(|| {
            self.entry.start(mode.entered_by);
            self.entry.step(me, scene.mine).unwrap_or(ButtonSet::EMPTY)
        })
    }

    fn aloft(&mut self, scene: &Scene, ticks: u32) -> ButtonSet {
        // A character that flies stays up by flying, for as long as its flight comes out.
        if let Some(flight) = flight_of(scene.mine).filter(|flight| !self.given_up.has(flight.entered_by)) {
            return self.fly(scene, flight);
        }
        if !scene.in_the_air {
            self.air_jumps = 0;
            self.up_ticks = 0;
            if !scene.free {
                return ButtonSet::EMPTY;
            }
            let direction = if scene.distance > ALOFT_FAR * scene.unit {
                Some(scene.toward)
            } else if scene.distance < ALOFT_NEAR * scene.unit {
                Some(scene.away)
            } else {
                None
            };
            return self.jump(direction);
        }
        if scene.me.velocity.y < 0.0 {
            // On the way up nothing is held, so that up is a press on the way down.
            self.up_ticks = 0;
            return ButtonSet::EMPTY;
        }
        if self.air_jumps < AIR_JUMPS_TRIED {
            if (self.up_ticks as u32) < PRESS_TICKS {
                self.up_ticks += 1;
                return ButtonSet::EMPTY.with(PlayerButton::Up);
            }
            self.air_jumps += 1;
            self.up_ticks = 0;
            return ButtonSet::EMPTY;
        }
        if !scene.me.has_control() {
            return ButtonSet::EMPTY;
        }
        match self.next_air_move(scene) {
            Some(picked) => self.start_move(scene, picked),
            None if pressing_on(ticks) => ButtonSet::EMPTY.with(PlayerButton::B),
            None => ButtonSet::EMPTY,
        }
    }

    fn runaway(&mut self, scene: &Scene, ticks: u32) -> ButtonSet {
        if scene.in_the_air {
            return ButtonSet::EMPTY;
        }
        if !scene.free {
            return scene.guard_low();
        }
        if !scene.cornered {
            return if scene.distance < RUNAWAY_CLOSE * scene.unit {
                self.jump(Some(scene.away))
            } else {
                ButtonSet::EMPTY.with(scene.away)
            };
        }
        match self.poke() {
            Some(poke) if scene.reaches(poke) => {
                if self.cornered_pokes >= ESCAPE_AFTER_POKES {
                    self.cornered_pokes = 0;
                    return self.jump(Some(scene.toward));
                }
                self.cornered_pokes += 1;
                self.start_move(scene, poke)
            }
            // A character with nothing to poke with kicks low, as the script that guards does.
            None if scene.distance < THROWING_DISTANCE * scene.unit && pressing_on(ticks) => {
                ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::A)
            }
            _ => scene.guard_low(),
        }
    }

    fn cross_over(&mut self, scene: &Scene) -> ButtonSet {
        if scene.in_the_air {
            let crossed = self
                .jumped_from
                .is_some_and(|was_right| was_right != scene.opponent_is_right);
            let coming_down = scene.me.velocity.y > 0.0;
            if crossed && coming_down && scene.me.has_control() && !self.attacked_in_the_air {
                self.attacked_in_the_air = true;
                return match self.next_air_move(scene) {
                    Some(picked) => self.start_move(scene, picked),
                    None => ButtonSet::EMPTY.with(PlayerButton::B),
                };
            }
            return ButtonSet::EMPTY;
        }
        if !scene.free {
            return ButtonSet::EMPTY;
        }
        if let Some(was_right) = self.jumped_from.take() {
            // Landed behind it: the poke goes in before it turns.
            let behind = was_right != scene.opponent_is_right;
            if let Some(poke) = self.poke().filter(|poke| behind && scene.reaches(*poke)) {
                return self.start_move(scene, poke);
            }
        }
        let touching = scene.my_front + scene.their_front + CROSS_FROM_MARGIN * scene.unit;
        if scene.distance > (scene.jump_travel * CROSS_FROM_PART_OF_JUMP).max(touching) {
            return ButtonSet::EMPTY.with(scene.toward);
        }
        self.jumped_from = Some(scene.opponent_is_right);
        self.attacked_in_the_air = false;
        self.jump(Some(scene.toward))
    }

    fn whiff_punisher(&mut self, scene: &Scene) -> ButtonSet {
        if scene.in_the_air {
            return ButtonSet::EMPTY;
        }
        if !scene.free {
            return ButtonSet::EMPTY.with(scene.away);
        }
        let attacking = scene.opponent.move_type() == MoveType::Attack;
        if !attacking {
            self.punished = false;
        }
        if attacking && !self.punished {
            let missed_after = scene
                .theirs
                .attack_in_state(scene.opponent.state_number())
                .map_or(WHIFF_SEEN_TICKS, |attack| attack.active_until());
            if scene.opponent.time() >= missed_after {
                // It missed: whichever of the poke and the longest attack reaches goes in, and
                // a step in when neither does.
                let reaching = [self.poke(), self.working(&self.picks.longest).next()]
                    .into_iter()
                    .flatten()
                    .find(|picked| scene.reaches(*picked));
                return match reaching {
                    Some(picked) => {
                        self.punished = true;
                        self.start_move(scene, picked)
                    }
                    None => ButtonSet::EMPTY.with(scene.toward),
                };
            }
        }
        let outside = self.their_picks.quick_reach() as f64 + scene.my_front + WHIFF_MARGIN * scene.unit;
        let spacing = outside.max(WHIFF_LEAST_SPACING * scene.unit);
        let tolerance = WHIFF_TOLERANCE * scene.unit;
        if scene.distance < spacing - tolerance {
            ButtonSet::EMPTY.with(scene.away)
        } else if scene.distance > spacing + tolerance {
            ButtonSet::EMPTY.with(scene.toward)
        } else {
            ButtonSet::EMPTY
        }
    }
}

/// The catalog's heaviest attack made crouching that must be guarded
/// low, one that knocks down first; or, not `low`, its heaviest strike made standing that a
/// standing guard stops.
fn heaviest_trip(catalog: &MoveCatalog, low: bool) -> Option<PickedMove> {
    let mut best: Option<(bool, i32, PickedMove)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        let wanted = if low {
            profile.stance == mugen_characters::Stance::Crouching && attack.must_be_guarded_low()
        } else {
            profile.stance == mugen_characters::Stance::Standing && attack.guarded_by.standing
        };
        if !wanted
            || attack.kind != mugen_characters::AttackKind::Strike
            || profile.power_cost > 0
            || !starts_from_control_here(catalog, profile)
        {
            continue;
        }
        let picked = PickedMove {
            index: index as u16,
            reach: attack.reach.front,
            power_cost: profile.power_cost,
        };
        let rank = (low && attack.knocks_down, attack.damage);
        if best.is_none_or(|(knocks, damage, _)| rank > (knocks, damage)) {
            best = Some((rank.0, rank.1, picked));
        }
    }
    best.map(|(_, _, picked)| picked)
}

fn starts_from_control_here(catalog: &MoveCatalog, profile: &mugen_characters::MoveProfile) -> bool {
    catalog
        .ways_of(profile)
        .iter()
        .any(|way| way.control != Some(false) && way.allowed_count == 0 && !way.after_contact)
}

impl CatalogPlay {
    /// The guard punisher (see [`Tactic::GuardPunisher`]).
    fn guard_punisher(&mut self, scene: &Scene) -> ButtonSet {
        let seen = self.sweep.seen_late(0);
        // What it guards with: standing against what it saw come from the air or must be guarded
        // standing, crouching otherwise.
        let stands = seen.is_some_and(|seen| {
            seen.air
                || scene
                    .theirs
                    .attack_in_state(seen.state)
                    .is_some_and(|attack| attack.must_be_guarded_high())
        });
        let guard = if stands {
            ButtonSet::EMPTY.with(scene.away)
        } else {
            scene.guard_low()
        };
        if scene.in_the_air || !scene.free {
            return guard;
        }
        if let Some(contact) = self.sweep.gp_armed {
            let ticks = self.sweep.ticks;
            let late = self.sweep.late as u32;
            let observed = ticks.saturating_sub(late);
            if ticks.saturating_sub(contact) > GP_GIVE_UP_TICKS {
                self.sweep.gp_armed = None;
                self.sweep.gp_counts[6] += 1;
                return guard;
            }
            // Its sight hasn't reached the contact yet: it keeps guarding.
            let Some(seen) = seen.filter(|_| observed >= contact) else {
                return guard;
            };
            self.sweep.gp_armed = None;
            let attack = scene.theirs.attack_in_state(seen.state).filter(|_| seen.attack);
            let Some(attack) = attack else {
                self.sweep.gp_counts[7] += 1;
                return guard;
            };
            self.sweep.gp_counts[1] += 1;
            // When the attacker is free again, as its catalog times the attack it was seen in:
            // the rest of the move, and what is left of its pause from the contact.
            let pause = scene
                .theirs
                .guard_hold_of(seen.state)
                .map_or(0, |hold| hold.attacker_pause) as u32;
            let pause_left = (contact + pause).saturating_sub(observed) as i32;
            let free_at = observed as i32 + (attack.duration - seen.time).max(0) + pause_left;
            let lead = free_at - ticks as i32;
            let mut fits = false;
            for &(index, reach, ticks_to_hit, state) in &self.sweep.gp_moves[..self.sweep.gp_count] {
                if ticks_to_hit >= lead {
                    continue;
                }
                fits = true;
                if scene.distance <= reach as f64 + scene.their_front {
                    self.sweep.gp_counts[2] += 1;
                    self.sweep.gp_pending = Some((ticks, state));
                    let picked = PickedMove {
                        index,
                        reach,
                        power_cost: 0,
                    };
                    return self.start_move(scene, picked);
                }
            }
            self.sweep.gp_counts[if fits { 5 } else { 4 }] += 1;
            return guard;
        }
        let threatening = seen.is_some_and(|seen| seen.attack || seen.air);
        let reach = self.sweep.gp_moves[..self.sweep.gp_count]
            .iter()
            .map(|(_, reach, _, _)| *reach)
            .max()
            .unwrap_or(0) as f64
            + scene.their_front;
        if !threatening && scene.distance > reach - SWEEP_INSIDE * scene.unit {
            ButtonSet::EMPTY.with(scene.toward)
        } else {
            guard
        }
    }

    /// The sweeper. `counts_chances` for the baiter: a stretch of the
    /// opponent free in reach without a tail is a chance not offered.
    fn sweeper(&mut self, scene: &Scene, fall: f64, counts_chances: bool) -> ButtonSet {
        let low_back = scene.guard_low();
        let Some(trip) = self.sweep.trip else {
            return low_back;
        };
        if scene.in_the_air || !scene.free {
            return low_back;
        }
        let (Some(seen), Some(before)) = (self.sweep.seen_late(0), self.sweep.seen_late(1)) else {
            return low_back;
        };
        let reach = trip.reach as f64 + scene.their_front;
        let me_x = scene.me.position.x;
        let near = |x: f32| (x as f64 - me_x).abs() <= reach;
        if seen.air {
            // Where and when it comes down, from how it was seen moving.
            let rise = (seen.height - before.height) as f64;
            let height = seen.height.max(0.0) as f64;
            let fall = fall.max(0.01);
            let down_in = (rise + (rise * rise + 2.0 * fall * height).sqrt()) / fall;
            let remaining = down_in - self.sweep.late as f64;
            let lands_at = seen.x as f64 + (seen.x - before.x) as f64 * down_in;
            if (lands_at - me_x).abs() <= reach && remaining <= (self.sweep.trip_lead - SWEEP_AFTER_LANDING) as f64 {
                self.sweep.free_in_reach = 0;
                return self.start_move(scene, trip);
            }
            return low_back;
        }
        if seen.attack {
            if counts_chances && self.sweep.free_in_reach > 0 {
                self.sweep.bait_attack_resets += 1;
            }
            self.sweep.free_in_reach = 0;
            let past = scene
                .theirs
                .attack_in_state(seen.state)
                .is_some_and(|attack| seen.time >= attack.active_until());
            if past && near(seen.x) {
                return self.start_move(scene, trip);
            }
            return low_back;
        }
        if counts_chances && seen.free {
            self.sweep.bait_free_seen += 1;
        }
        if counts_chances && seen.free && near(seen.x) {
            self.sweep.free_in_reach += 1;
            self.sweep.bait_counted += 1;
            self.sweep.bait_longest = self.sweep.bait_longest.max(self.sweep.free_in_reach);
            if self.sweep.free_in_reach >= BAIT_CHANCE_TICKS {
                self.sweep.free_in_reach = 0;
                self.sweep.declined += 1;
                self.sweep.bait_chances += 1;
            }
        }
        if scene.distance > reach - SWEEP_INSIDE * scene.unit {
            ButtonSet::EMPTY.with(scene.toward)
        } else {
            low_back
        }
    }
}

/// How long [`Tactic::AwayThenStill`] keeps away, in fought ticks: 15 seconds.
pub const AWAY_TICKS: i32 = 900;

/// How long each part of [`Tactic::PressureComesBack`] lasts, in fought ticks.
pub const PHASE_TICKS: i32 = 600;

/// Whether the fought tick `fought_ticks` of a round is in a firing part of
/// [`Tactic::PressureComesBack`].
pub fn firing_phase(fought_ticks: i32) -> bool {
    (fought_ticks / PHASE_TICKS) % 2 == 1
}

/// The passive script's distances, in written units, how often it pokes and how
/// likely it starts a walk or a jump on a tick.
const PASSIVE_NEAREST: f64 = 300.0;
const PASSIVE_FARTHEST: f64 = 450.0;
const PASSIVE_POKE_EVERY: u32 = 180;
const PASSIVE_STROLL_ONE_IN: i32 = 150;
const PASSIVE_STROLL_TICKS: u8 = 20;
const PASSIVE_JUMP_ONE_IN: i32 = 300;

impl CatalogPlay {
    /// Keeps its distance, mostly stands, walks a little, jumps now and then, and
    /// whiffs a poke every few seconds.
    fn passive_at_range(&mut self, scene: &Scene, ticks: u32, random: &mut Random) -> ButtonSet {
        if scene.in_the_air || !scene.free {
            return ButtonSet::EMPTY;
        }
        if scene.distance < PASSIVE_NEAREST * scene.unit && !scene.cornered {
            return ButtonSet::EMPTY.with(scene.away);
        }
        if scene.distance > PASSIVE_FARTHEST * scene.unit {
            return ButtonSet::EMPTY.with(scene.toward);
        }
        if ticks.is_multiple_of(PASSIVE_POKE_EVERY) {
            if let Some(poke) = self.poke() {
                return self.start_move(scene, poke);
            }
        }
        if self.stroll_ticks > 0 {
            self.stroll_ticks -= 1;
            return ButtonSet::EMPTY.with(if self.stroll_toward { scene.toward } else { scene.away });
        }
        if random.new_int(1, PASSIVE_STROLL_ONE_IN) == 1 {
            self.stroll_ticks = PASSIVE_STROLL_TICKS;
            self.stroll_toward = random.new_int(0, 1) == 1;
        }
        if random.new_int(1, PASSIVE_JUMP_ONE_IN) == 1 {
            let direction = match random.new_int(0, 2) {
                0 => None,
                1 => Some(scene.toward),
                _ => Some(scene.away),
            };
            return self.jump(direction);
        }
        ButtonSet::EMPTY
    }
}

/// A play log's person 0 buttons by tick, and the ticks its rounds began on.
struct ReplayLog {
    held: Vec<(u32, ButtonSet)>,
    rounds: Vec<u32>,
}

fn replay_log() -> &'static ReplayLog {
    static LOG: std::sync::OnceLock<ReplayLog> = std::sync::OnceLock::new();
    LOG.get_or_init(|| {
        let path = std::env::var("REPLAY_LOG").expect("REPLAY_LOG");
        let text = std::fs::read_to_string(path).expect("the play log");
        let number = |line: &str, key: &str| -> Option<u32> {
            let at = line.find(&format!("\"{key}\":"))? + key.len() + 3;
            let digits: String = line[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        };
        let mut held = Vec::new();
        let mut rounds = Vec::new();
        for line in text.lines() {
            if line.starts_with("{\"t\":\"round\"") {
                rounds.push(number(line, "tick").unwrap_or(0));
            } else if line.starts_with("{\"t\":\"in\"") && number(line, "p") == Some(0) {
                let tick = number(line, "tick").unwrap_or(0);
                let at = line.find("\"held\":\"").expect("held") + 8;
                let letters: String = line[at..].chars().take_while(|c| *c != '"').collect();
                let mut buttons = ButtonSet::EMPTY;
                for letter in letters.chars() {
                    let button = match letter {
                        'U' => PlayerButton::Up,
                        'D' => PlayerButton::Down,
                        'L' => PlayerButton::Left,
                        'R' => PlayerButton::Right,
                        'a' => PlayerButton::A,
                        'b' => PlayerButton::B,
                        'c' => PlayerButton::C,
                        'x' => PlayerButton::X,
                        'y' => PlayerButton::Y,
                        'z' => PlayerButton::Z,
                        _ => PlayerButton::Start,
                    };
                    buttons.insert(button);
                }
                held.push((tick, buttons));
            }
        }
        eprintln!(
            "replay: {} changes of buttons, rounds began on {:?}",
            held.len(),
            rounds
        );
        ReplayLog { held, rounds }
    })
}

impl TacticScript {
    /// What the person held on the log's tick that matches the next one, each round
    /// aligned on its start.
    fn replay(&mut self, state: &FightState) -> ButtonSet {
        let log = replay_log();
        let play = &mut self.catalog;
        let fought = state.round.phase() == mugen_fight::RoundPhase::Fight;
        if fought && !play.replay_fought {
            let round = play.replay_round as usize;
            if let Some(began) = log.rounds.get(round) {
                play.replay_offset = *began as i64 - state.tick as i64;
                if std::env::var_os("TRACE_REPLAY").is_some() {
                    eprintln!(
                        "replay: round {} began on fight tick {} = log tick {}",
                        round + 1,
                        state.tick,
                        began
                    );
                }
            }
            play.replay_round += 1;
        }
        play.replay_fought = fought;
        let tick = state.tick as i64 + 1 + play.replay_offset;
        if tick < 0 {
            return ButtonSet::EMPTY;
        }
        let at = log.held.partition_point(|(changed, _)| *changed as i64 <= tick);
        if at == 0 {
            return ButtonSet::EMPTY;
        }
        log.held[at - 1].1
    }
}
