//! The simple loops a person finds: one, two or three steps repeated for as long as they work,
//! made from the moves of the character the person plays, and [`LoopPlayer`], which plays one
//! as a person holding a pad would.
//!
//! A person who meets a computer player looks for the simplest thing that works and repeats
//! it: a sweep again and again, an air kick and then a sweep, a poke and a step back. The
//! loops here are made, not listed: [`Representatives`] picks a few moves of the character's
//! catalog by what the catalog says of them (its quickest low, its sweep, its standing poke,
//! its overhead, its farthest special, its projectile, its throw, the air move to jump in
//! with), and [`loops_of`] puts them together into the loops of the kinds a person tries. Each
//! is named by what it does in plain words, from those kinds alone, so that the same character
//! gives the same names on every run and a loop that beats a level can be kept by its name.
//!
//! The loop player sees what a person sees and nothing else: where its own player is, whether
//! it has control, is in the air, falls or is hit, and where the opponent stands, how wide its
//! body is, and whether it lies on the floor or swings an attack, which the screen shows. It
//! reads nothing of the computer it plays against, neither its plan nor its buttons, and not the
//! opponent's state: [`LoopSight`] is all it is given of the fight, besides its own player and
//! its own character's catalog, which a person knows from the move list.
//!
//! Some loops have a small choice in them, as the next things a person tries do ([`loops_of`]):
//! how long to stop at a move's range, how long to wait as the opponent gets up, how many times
//! to step in and out, whether a jump comes in empty or with a deep attack. The loop player
//! draws it from its own generator, seeded with the match, and from nothing the computer does.
//!
//! Others have a switch in them, the bait a person tries once the computer has learned an
//! answer: the same thing a few times, then something else ([`switch_loops`]). The one that
//! switches on what it sees switches on its own move being guarded, which the screen shows.
//!
//! Each loop is of one [`LoopFamily`], and [`held_out`] puts it in one of two sets, those that
//! may be tuned on and those kept to test on: the loops with a switch, and one of each other
//! family.

use mugen_ai::MoveEntry;
use mugen_characters::{AttackKind, AttackLevel, MoveCatalog, MoveProfile, MoveRole, Stance};
use mugen_expressions::{cell, ConstKey, MoveType, StateType};
use mugen_fight::{FightData, FightState, Player};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

/// The most steps a loop has.
pub const MOST_STEPS: usize = 3;

/// How long each plain action is held, in ticks: a step is a third of a second's walk, a wait
/// or a crouch half a second, and a guard half a second too.
const WALK_TICKS: u16 = 20;
const WAIT_TICKS: u16 = 30;
const CROUCH_TICKS: u16 = 30;
const GUARD_TICKS: u16 = 30;
/// A person walks in for a move for at most this many ticks (two seconds), and makes it from
/// wherever they are then.
const MOST_APPROACH_TICKS: u16 = 120;
/// Up is held this many ticks to leave the ground, and a jump that hasn't left it after the
/// second is given up.
const JUMP_HOLD_TICKS: u16 = 6;
const JUMP_GIVE_UP_TICKS: u16 = 30;
/// A move is made from this far inside its reach, in the units the scripts' distances are
/// written in, as the scripted tactics stand.
const INSIDE_REACH: f64 = 4.0;
/// The width of the game those units are written for: a wider game has them that much longer.
const WRITTEN_FOR_WIDTH: f64 = 640.0;
/// A normal attack that starts within this many ticks is one to poke with, as the scripted
/// tactics count it.
const QUICK_STARTUP: i32 = 8;
/// The air move to jump in with is the one that reaches lowest among those dealing at least
/// this part of what the strongest deals.
const STRONG_AIR_PART: i32 = 2;

/// How many ticks a move begun is let go before its first press: [`MoveEntry`]'s least.
const ENTRY_LEAD_TICKS: f64 = 2.0;

const JUMP_FORWARD_SPEED: ConstKey = ConstKey::named("velocity.jump.fwd.x");
const JUMP_UP_SPEED: ConstKey = ConstKey::named("velocity.jump.y");
const FALL_ACCELERATION: ConstKey = ConstKey::named("movement.yaccel");

/// Stopped at a move's range, a person waits up to this many ticks (two thirds of a second)
/// before making it, a time drawn afresh each time.
const MOST_STOP_TICKS: i32 = 40;
/// As the opponent gets up, a person waits up to this many ticks (a third of a second) after
/// it stops lying down before making the move, a time drawn afresh each time.
const MOST_WAKE_UP_WAIT_TICKS: i32 = 20;
/// Stepping in and out at a move's range: each step lasts from the first to the second of these
/// many ticks, and there are from the first to the second of these many steps before the move.
const SHIMMY_STEP_TICKS: [i32; 2] = [6, 14];
const SHIMMY_STEPS: [i32; 2] = [2, 4];
/// How many ticks a person takes to answer what they see: about a fifth of a second, the
/// usual time to react to something seen.
const REACTION_TICKS: u16 = 12;
/// A deep jump attack is pressed this many ticks before its player lands: late, so that it hits
/// low on the body, and early enough for an air move to come out.
const DEEP_PRESS_TICKS: f64 = 10.0;
/// The weight of a coin, as the generator draws one: one of two.
const COIN: [i32; 2] = [0, 1];

/// The kinds of ground move a loop is made of, each the one of its kind [`Representatives`]
/// picks from a character's catalog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MoveKind {
    /// The low that starts soonest.
    QuickLow,
    /// The low that reaches farthest: a sweep when it knocks down.
    Sweep,
    /// The standing quick normal that reaches farthest.
    Poke,
    /// The standing quick normal that starts soonest.
    Jab,
    /// An attack on the ground that has to be guarded standing.
    Overhead,
    /// The special on the ground, at no cost, that reaches farthest.
    Special,
    Projectile,
    /// The attack on the ground that reaches highest and starts soon.
    AntiAir,
    Throw,
}

/// Which way a jump of a loop goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JumpDirection {
    Up,
    /// Toward the opponent: a jump in.
    Forward,
    Back,
}

/// Something held for a while with no move in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlainAction {
    WalkForward,
    WalkBack,
    Crouch,
    StandStill,
    GuardStanding,
    GuardCrouching,
}

impl PlainAction {
    /// How many ticks it is held.
    pub fn ticks(self) -> u16 {
        match self {
            Self::WalkForward | Self::WalkBack => WALK_TICKS,
            Self::StandStill => WAIT_TICKS,
            Self::Crouch => CROUCH_TICKS,
            Self::GuardStanding | Self::GuardCrouching => GUARD_TICKS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WalkForward => "walk-in",
            Self::WalkBack => "step-back",
            Self::Crouch => "crouch",
            Self::StandStill => "wait",
            Self::GuardStanding => "guard",
            Self::GuardCrouching => "guard-low",
        }
    }

    /// What it holds, toward and away being the opponent's side and the other.
    fn held(self, toward: PlayerButton, away: PlayerButton) -> ButtonSet {
        match self {
            Self::WalkForward => ButtonSet::EMPTY.with(toward),
            // Holding back walks back, and guards what comes: which one it is depends on the
            // opponent, as it does for a person.
            Self::WalkBack | Self::GuardStanding => ButtonSet::EMPTY.with(away),
            Self::Crouch => ButtonSet::EMPTY.with(PlayerButton::Down),
            Self::StandStill => ButtonSet::EMPTY,
            Self::GuardCrouching => ButtonSet::EMPTY.with(PlayerButton::Down).with(away),
        }
    }
}

/// One step of a loop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopStep {
    /// A ground move, walked in for until it reaches.
    Move(MoveKind),
    /// A ground move, walked in for until it reaches, and made after stopping there for a time
    /// drawn up to [`MOST_STOP_TICKS`].
    MoveFromAStop(MoveKind),
    /// A ground move made as the opponent gets up: walked in for while it lies down, and made
    /// a time drawn up to [`MOST_WAKE_UP_WAIT_TICKS`] after it stops lying down; as a plain
    /// move when it isn't down.
    MoveOnGettingUp(MoveKind),
    /// Walked in for until it just reaches, then steps out and in again a drawn number of
    /// times, each step a drawn time; the move is made once the opponent is seen swinging an
    /// attack, [`REACTION_TICKS`] later, or after the last step.
    MoveAfterSteppingInAndOut(MoveKind),
    /// A jump in, drawn as one of two: empty, or with the air move pressed deep, on the way
    /// down a third of the way up.
    EmptyOrDeepJumpIn,
    /// A ground move, walked in for, this many times in a row.
    MoveTimes {
        kind: MoveKind,
        times: u8,
    },
    /// A ground move, walked in for, again and again until it is seen guarded this many times
    /// in a row: a time it hits starts the count again.
    MoveUntilGuarded {
        kind: MoveKind,
        guarded: u8,
    },
    /// A jump in with the air move pressed on the way down, this many times in a row.
    AirMoveTimes {
        times: u8,
    },
    /// A jump, with the air move pressed on the way down or with nothing.
    Jump {
        direction: JumpDirection,
        air_move: bool,
    },
    Plain(PlainAction),
}

/// A loop: its steps, repeated in turn for as long as a round lasts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SimpleLoop {
    steps: [LoopStep; MOST_STEPS],
    length: u8,
}

impl SimpleLoop {
    /// The loop of `steps`, of one to [`MOST_STEPS`].
    pub fn of(steps: &[LoopStep]) -> Self {
        assert!(
            (1..=MOST_STEPS).contains(&steps.len()),
            "a loop has one to {MOST_STEPS} steps"
        );
        let mut held = [LoopStep::Plain(PlainAction::StandStill); MOST_STEPS];
        held[..steps.len()].copy_from_slice(steps);
        Self {
            steps: held,
            length: steps.len() as u8,
        }
    }

    pub fn steps(&self) -> &[LoopStep] {
        &self.steps[..self.length as usize]
    }

    /// Whether it is `other` begun at another of its steps: the same loop, once it goes round.
    fn turns_into(&self, other: &SimpleLoop) -> bool {
        let (mine, theirs) = (self.steps(), other.steps());
        mine.len() == theirs.len()
            && (0..mine.len())
                .any(|start| (0..mine.len()).all(|place| mine[(start + place) % mine.len()] == theirs[place]))
    }
}

/// The kinds of loop the generator makes, as a person comes to each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopFamily {
    /// One step, again and again.
    Repeated,
    /// Two moves in turn.
    InTurn,
    /// A move, then out of reach, still, guarding or crouching.
    MoveThenPlain,
    /// Two moves with a wait or a walk put in.
    ThreeSteps,
    /// What a person tries next once one thing repeated stops working, most with a small
    /// choice drawn in it.
    TriedNext,
    /// The same thing a few times, then something else: bait.
    WithASwitch,
}

impl LoopFamily {
    pub const ALL: [LoopFamily; 6] = [
        LoopFamily::Repeated,
        LoopFamily::InTurn,
        LoopFamily::MoveThenPlain,
        LoopFamily::ThreeSteps,
        LoopFamily::TriedNext,
        LoopFamily::WithASwitch,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Repeated => "repeated",
            Self::InTurn => "in-turn",
            Self::MoveThenPlain => "move-then-plain",
            Self::ThreeSteps => "three-steps",
            Self::TriedNext => "tried-next",
            Self::WithASwitch => "with-a-switch",
        }
    }

    /// The loops of the family held out, the first a character can play: none was tuned on
    /// before the split was made, and each needs only moves most characters have. Every loop
    /// with a switch is held out.
    fn held_out_candidates(self) -> &'static [&'static [LoopStep]] {
        use LoopStep::Move;
        const AIR_KICK: LoopStep = LoopStep::Jump {
            direction: JumpDirection::Forward,
            air_move: true,
        };
        const EMPTY_JUMP_IN: LoopStep = LoopStep::Jump {
            direction: JumpDirection::Forward,
            air_move: false,
        };
        const QUICK_LOW: LoopStep = Move(MoveKind::QuickLow);
        const STEP_BACK: LoopStep = LoopStep::Plain(PlainAction::WalkBack);
        const WAIT: LoopStep = LoopStep::Plain(PlainAction::StandStill);
        const WALK_IN: LoopStep = LoopStep::Plain(PlainAction::WalkForward);
        match self {
            Self::Repeated => &[
                &[Move(MoveKind::Poke)],
                &[Move(MoveKind::Special)],
                &[Move(MoveKind::Throw)],
                &[AIR_KICK],
            ],
            Self::InTurn => &[
                &[QUICK_LOW, Move(MoveKind::Overhead)],
                &[AIR_KICK, QUICK_LOW],
                &[EMPTY_JUMP_IN, QUICK_LOW],
                &[QUICK_LOW, Move(MoveKind::Throw)],
            ],
            Self::MoveThenPlain => &[
                &[QUICK_LOW, STEP_BACK],
                &[Move(MoveKind::Poke), STEP_BACK],
                &[Move(MoveKind::Poke), WAIT],
            ],
            Self::ThreeSteps => &[
                &[AIR_KICK, WALK_IN, QUICK_LOW],
                &[EMPTY_JUMP_IN, WALK_IN, QUICK_LOW],
                &[Move(MoveKind::Poke), WALK_IN, Move(MoveKind::Sweep)],
            ],
            Self::TriedNext => &[
                &[LoopStep::MoveAfterSteppingInAndOut(MoveKind::Sweep)],
                &[LoopStep::MoveFromAStop(MoveKind::Sweep)],
            ],
            Self::WithASwitch => &[],
        }
    }
}

/// A loop with its name, and the family it is of.
#[derive(Clone, Debug)]
pub struct NamedLoop {
    pub name: String,
    pub simple: SimpleLoop,
    pub family: LoopFamily,
}

/// Which of the two sets a loop is in: those anything may be tuned on, and those kept to test
/// on and never tuned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopSet {
    Train,
    HeldOut,
}

/// The set of each of `loops`, in their order: every loop with a switch is held out, and of each
/// other family the first of [`LoopFamily::held_out_candidates`] among them; every other loop is
/// trained on. `loops` are all the loops made for the characters of a run, before any is left
/// out by what a run asks for, so that what a loop is in doesn't hang on that.
pub fn held_out(loops: &[NamedLoop]) -> Vec<LoopSet> {
    let mut sets = vec![LoopSet::Train; loops.len()];
    for (place, made) in loops.iter().enumerate() {
        if made.family == LoopFamily::WithASwitch {
            sets[place] = LoopSet::HeldOut;
        }
    }
    for family in LoopFamily::ALL {
        let found = family.held_out_candidates().iter().find_map(|steps| {
            loops
                .iter()
                .position(|made| made.family == family && made.simple.steps() == *steps)
        });
        if let Some(place) = found {
            sets[place] = LoopSet::HeldOut;
        }
    }
    sets
}

/// What a loop is made from of one move of a character's catalog: its place there, how far
/// forward it reaches from its player's axis, in game units, and whether it is made crouching.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Representative {
    pub index: u16,
    pub reach: i32,
    pub crouching: bool,
}

/// What the buttons that end a move's recipe press: a kick, a punch, or neither.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LastPress {
    Kick,
    Punch,
    #[default]
    Other,
}

impl LastPress {
    fn of(held: ButtonSet) -> Self {
        let any = |buttons: [PlayerButton; 3]| buttons.iter().any(|button| held.contains(*button));
        if any([PlayerButton::A, PlayerButton::B, PlayerButton::C]) {
            Self::Kick
        } else if any([PlayerButton::X, PlayerButton::Y, PlayerButton::Z]) {
            Self::Punch
        } else {
            Self::Other
        }
    }
}

/// What a representative is picked by, of one move of a catalog: everything the catalog says
/// of it that matters to a person choosing what to repeat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveSummary {
    pub index: u16,
    pub role: MoveRole,
    pub stance: Stance,
    pub kind: AttackKind,
    pub level: AttackLevel,
    pub startup: i32,
    /// How far forward it reaches, and how high and how low, from its player's axis, in game
    /// units, up being negative.
    pub reach_front: i32,
    pub reach_top: i32,
    pub reach_bottom: i32,
    pub damage: i32,
    pub knocks_down: bool,
    pub hits_in_the_air: bool,
    /// Whether it can be made again and again: from a player standing free, at no cost.
    pub repeatable: bool,
    pub last_press: LastPress,
}

impl MoveSummary {
    /// The summary of `profile`, at `index` of `catalog`. Nothing for a move that hits nothing.
    pub fn of(catalog: &MoveCatalog, index: usize, profile: &MoveProfile) -> Option<Self> {
        let attack = catalog.attack_of(profile)?;
        let last_press = catalog
            .frames_of(profile)
            .last()
            .map_or(LastPress::Other, |frame| LastPress::of(frame.held));
        Some(Self {
            index: index as u16,
            role: profile.role,
            stance: profile.stance,
            kind: attack.kind,
            level: attack.level,
            startup: attack.startup,
            reach_front: attack.reach.front,
            reach_top: attack.reach.top,
            reach_bottom: attack.reach.bottom,
            damage: attack.damage,
            knocks_down: attack.knocks_down,
            hits_in_the_air: attack.hits.air,
            repeatable: profile.role.attacks()
                && profile.power_cost == 0
                && !profile.power_unread
                && starts_from_control(catalog, profile),
            last_press,
        })
    }

    fn on_the_ground(&self) -> bool {
        matches!(self.stance, Stance::Standing | Stance::Crouching)
    }

    fn representative(&self) -> Representative {
        Representative {
            index: self.index,
            reach: self.reach_front,
            crouching: self.stance == Stance::Crouching,
        }
    }
}

/// Whether `profile` can be made by someone standing free, rather than only after another move:
/// as the scripted tactics' picks count it.
fn starts_from_control(catalog: &MoveCatalog, profile: &MoveProfile) -> bool {
    catalog
        .ways_of(profile)
        .iter()
        .any(|way| way.control != Some(false) && way.allowed_count == 0 && !way.after_contact)
}

/// The moves of a character a person builds loops from, one of each kind where it has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Representatives {
    pub quick_low: Option<Representative>,
    pub sweep: Option<Representative>,
    /// Whether the farthest low knocks down: a sweep, rather than a long low.
    pub sweep_knocks_down: bool,
    pub poke: Option<Representative>,
    pub jab: Option<Representative>,
    pub overhead: Option<Representative>,
    pub special: Option<Representative>,
    pub projectile: Option<Representative>,
    pub anti_air: Option<Representative>,
    pub throw: Option<Representative>,
    /// The air move to jump in with, and what its last buttons press.
    pub air_move: Option<Representative>,
    pub air_press: LastPress,
}

impl Representatives {
    /// Those of `catalog`.
    pub fn of(catalog: &MoveCatalog) -> Self {
        let summaries: Vec<MoveSummary> = catalog
            .moves()
            .iter()
            .enumerate()
            .filter_map(|(index, profile)| MoveSummary::of(catalog, index, profile))
            .collect();
        Self::from_summaries(&summaries)
    }

    /// Those of a character whose moves `summaries` sum up. Of two as good, the one written
    /// first is picked.
    pub fn from_summaries(summaries: &[MoveSummary]) -> Self {
        let repeatable: Vec<&MoveSummary> = summaries.iter().filter(|summary| summary.repeatable).collect();
        let ground = |summary: &&&MoveSummary| summary.on_the_ground();
        let strikes = |summary: &&&MoveSummary| summary.kind == AttackKind::Strike;
        let lows: Vec<&MoveSummary> = repeatable
            .iter()
            .filter(ground)
            .filter(strikes)
            .filter(|summary| summary.role == MoveRole::Low)
            .copied()
            .collect();
        let quick_low = lows
            .iter()
            .min_by_key(|summary| (summary.startup, -summary.reach_front, summary.index));
        let farthest_low = lows
            .iter()
            .min_by_key(|summary| (!summary.knocks_down, -summary.reach_front, summary.index));
        // One move is not both: the farthest low is the quickest when there is no other.
        let sweep = farthest_low.filter(|farthest| Some(farthest.index) != quick_low.map(|quick| quick.index));
        let poke = repeatable
            .iter()
            .filter(ground)
            .filter(strikes)
            .filter(|summary| {
                summary.role == MoveRole::Poke
                    && summary.stance == Stance::Standing
                    && summary.level == AttackLevel::Normal
                    && summary.startup <= QUICK_STARTUP
            })
            .min_by_key(|summary| (-summary.reach_front, summary.index));
        let jab = repeatable
            .iter()
            .filter(ground)
            .filter(strikes)
            .filter(|summary| {
                summary.role == MoveRole::Poke
                    && summary.stance == Stance::Standing
                    && summary.level == AttackLevel::Normal
            })
            .min_by_key(|summary| (summary.startup, summary.index));
        let overhead = repeatable
            .iter()
            .filter(ground)
            .filter(|summary| summary.role == MoveRole::Overhead)
            .min_by_key(|summary| (summary.startup, summary.index));
        let special = repeatable
            .iter()
            .filter(ground)
            .filter(strikes)
            .filter(|summary| summary.role == MoveRole::Special)
            .min_by_key(|summary| (-summary.reach_front, summary.index));
        let projectile = repeatable
            .iter()
            .filter(ground)
            .filter(|summary| summary.kind == AttackKind::Projectile)
            .min_by_key(|summary| (summary.startup, summary.index));
        let anti_air = repeatable
            .iter()
            .filter(ground)
            .filter(strikes)
            .filter(|summary| summary.hits_in_the_air && summary.startup <= QUICK_STARTUP)
            .min_by_key(|summary| (summary.reach_top, summary.startup, summary.index));
        let throw = repeatable
            .iter()
            .filter(ground)
            .filter(|summary| summary.kind == AttackKind::Throw)
            .min_by_key(|summary| summary.index);
        let air_strikes: Vec<&MoveSummary> = repeatable
            .iter()
            .filter(|summary| {
                summary.stance == Stance::Air
                    && summary.kind == AttackKind::Strike
                    && summary.level == AttackLevel::Normal
            })
            .copied()
            .collect();
        let strongest = air_strikes.iter().map(|summary| summary.damage).max().unwrap_or(0);
        // Of the strong ones, the one that reaches lowest: it hits deepest on the way down.
        let air_move = air_strikes
            .iter()
            .filter(|summary| summary.damage * STRONG_AIR_PART >= strongest)
            .min_by_key(|summary| (-summary.reach_bottom, -summary.damage, summary.index));
        let representative = |summary: Option<&&MoveSummary>| summary.map(|summary| summary.representative());
        Self {
            quick_low: representative(quick_low),
            sweep: representative(sweep),
            sweep_knocks_down: sweep.is_some_and(|sweep| sweep.knocks_down),
            poke: representative(poke),
            jab: representative(jab),
            overhead: representative(overhead),
            special: representative(special),
            projectile: representative(projectile),
            anti_air: representative(anti_air),
            throw: representative(throw),
            air_move: representative(air_move),
            air_press: air_move.map_or(LastPress::Other, |air| air.last_press),
        }
    }

    /// The move picked for `kind`, when the character has one.
    pub fn of_kind(&self, kind: MoveKind) -> Option<Representative> {
        match kind {
            MoveKind::QuickLow => self.quick_low,
            MoveKind::Sweep => self.sweep,
            MoveKind::Poke => self.poke,
            MoveKind::Jab => self.jab,
            MoveKind::Overhead => self.overhead,
            MoveKind::Special => self.special,
            MoveKind::Projectile => self.projectile,
            MoveKind::AntiAir => self.anti_air,
            MoveKind::Throw => self.throw,
        }
    }

    /// Whether a character of these can make every step of `simple`: one that can't presses
    /// nothing for the steps it hasn't got.
    pub fn can_play(&self, simple: &SimpleLoop) -> bool {
        simple.steps().iter().all(|step| self.has(*step))
    }

    fn has(&self, step: LoopStep) -> bool {
        match step {
            LoopStep::Move(kind)
            | LoopStep::MoveFromAStop(kind)
            | LoopStep::MoveOnGettingUp(kind)
            | LoopStep::MoveAfterSteppingInAndOut(kind)
            | LoopStep::MoveTimes { kind, .. }
            | LoopStep::MoveUntilGuarded { kind, .. } => self.of_kind(kind).is_some(),
            LoopStep::EmptyOrDeepJumpIn | LoopStep::AirMoveTimes { .. } => self.air_move.is_some(),
            LoopStep::Jump { air_move, .. } => !air_move || self.air_move.is_some(),
            LoopStep::Plain(_) => true,
        }
    }

    /// What `step` is called, in plain words.
    pub fn name_of(&self, step: LoopStep) -> String {
        match step {
            LoopStep::MoveFromAStop(kind) => format!("{}-from-a-stop-at-its-range", self.name_of(LoopStep::Move(kind))),
            LoopStep::MoveOnGettingUp(kind) => {
                format!("{}-at-a-varied-time-on-getting-up", self.name_of(LoopStep::Move(kind)))
            }
            LoopStep::MoveAfterSteppingInAndOut(kind) => {
                format!("step-in-and-out-then-{}-or-punish", self.name_of(LoopStep::Move(kind)))
            }
            LoopStep::MoveTimes { kind, times } => format!("{}-{times}-times", self.name_of(LoopStep::Move(kind))),
            LoopStep::MoveUntilGuarded { kind, guarded } => {
                format!("{}-until-guarded-{guarded}-times", self.name_of(LoopStep::Move(kind)))
            }
            LoopStep::AirMoveTimes { times } => format!(
                "{}-{times}-times",
                self.name_of(LoopStep::Jump {
                    direction: JumpDirection::Forward,
                    air_move: true,
                })
            ),
            LoopStep::EmptyOrDeepJumpIn => format!(
                "empty-or-deep-{}",
                self.name_of(LoopStep::Jump {
                    direction: JumpDirection::Forward,
                    air_move: true,
                })
            ),
            LoopStep::Move(kind) => match kind {
                MoveKind::QuickLow => "quick-low",
                MoveKind::Sweep if self.sweep_knocks_down => "sweep",
                MoveKind::Sweep => "long-low",
                MoveKind::Poke => "poke",
                MoveKind::Jab => "jab",
                MoveKind::Overhead => "overhead",
                MoveKind::Special => "special",
                MoveKind::Projectile => "projectile",
                MoveKind::AntiAir => "anti-air",
                MoveKind::Throw => "throw",
            }
            .to_string(),
            LoopStep::Jump { direction, air_move } => {
                let air = match self.air_press {
                    LastPress::Kick => "air-kick",
                    LastPress::Punch => "air-punch",
                    LastPress::Other => "air-attack",
                };
                match (direction, air_move) {
                    (JumpDirection::Forward, true) => air.to_string(),
                    (JumpDirection::Forward, false) => "jump-in".to_string(),
                    (JumpDirection::Up, true) => format!("jump-up-{air}"),
                    (JumpDirection::Up, false) => "jump-up".to_string(),
                    (JumpDirection::Back, true) => format!("jump-back-{air}"),
                    (JumpDirection::Back, false) => "jump-back".to_string(),
                }
            }
            LoopStep::Plain(action) => action.name().to_string(),
        }
    }

    /// What a loop of `steps` is called: its steps' names in turn.
    pub fn name_of_loop(&self, steps: &[LoopStep]) -> String {
        let names: Vec<String> = steps.iter().map(|step| self.name_of(*step)).collect();
        names.join("-then-")
    }
}

/// How many times the loops with a switch repeat a thing before they switch, and how many
/// times in a row the one that watches its move sees it guarded before it does.
const LOWS_BEFORE_THE_THROW: u8 = 3;
const JABS_BEFORE_THE_JUMP: u8 = 3;
const GUARDED_BEFORE_THE_THROW: u8 = 2;
const AIR_KICKS_BEFORE_THE_EMPTY_JUMP: u8 = 2;

/// The loops with a switch in them, by name: the bait a person tries once the computer has
/// learned an answer to one thing repeated. Each is named as a person would say it, whatever
/// buttons its moves are made with: a jab is the standing quick normal that starts soonest, a
/// jump in after jabs carries the air move, and the empty jump comes down with nothing before
/// the quickest low.
pub fn switch_loops() -> [(&'static str, SimpleLoop); 4] {
    use LoopStep::Move;
    [
        (
            "three-lows-then-throw",
            SimpleLoop::of(&[
                LoopStep::MoveTimes {
                    kind: MoveKind::QuickLow,
                    times: LOWS_BEFORE_THE_THROW,
                },
                Move(MoveKind::Throw),
            ]),
        ),
        (
            "three-jabs-then-jump-in",
            SimpleLoop::of(&[
                LoopStep::MoveTimes {
                    kind: MoveKind::Jab,
                    times: JABS_BEFORE_THE_JUMP,
                },
                LoopStep::Jump {
                    direction: JumpDirection::Forward,
                    air_move: true,
                },
            ]),
        ),
        (
            "sweep-until-guarded-then-throw",
            SimpleLoop::of(&[
                LoopStep::MoveUntilGuarded {
                    kind: MoveKind::Sweep,
                    guarded: GUARDED_BEFORE_THE_THROW,
                },
                Move(MoveKind::Throw),
            ]),
        ),
        (
            "two-air-kicks-then-empty-jump-low",
            SimpleLoop::of(&[
                LoopStep::AirMoveTimes {
                    times: AIR_KICKS_BEFORE_THE_EMPTY_JUMP,
                },
                LoopStep::Jump {
                    direction: JumpDirection::Forward,
                    air_move: false,
                },
                Move(MoveKind::QuickLow),
            ]),
        ),
    ]
}

/// The loops a person tries with the character `representatives` are of: one step, again and
/// again; two in turn; and those of two moves with a wait or a walk put in; then those with a
/// choice in them, and those with a switch. A loop that needs a move the character hasn't got
/// isn't made, nor one that is another begun at another step.
pub fn loops_of(representatives: &Representatives) -> Vec<NamedLoop> {
    use LoopFamily::{InTurn, MoveThenPlain, Repeated, ThreeSteps, TriedNext};
    use LoopStep::{Jump, Move, Plain};
    let air_kick = Jump {
        direction: JumpDirection::Forward,
        air_move: true,
    };
    let empty_jump_in = Jump {
        direction: JumpDirection::Forward,
        air_move: false,
    };
    let jump_back_air_kick = Jump {
        direction: JumpDirection::Back,
        air_move: true,
    };
    let jump_up_air_kick = Jump {
        direction: JumpDirection::Up,
        air_move: true,
    };
    let wait = Plain(PlainAction::StandStill);
    let walk_in = Plain(PlainAction::WalkForward);
    let step_back = Plain(PlainAction::WalkBack);
    let guard_low = Plain(PlainAction::GuardCrouching);
    let guard = Plain(PlainAction::GuardStanding);
    let crouch = Plain(PlainAction::Crouch);
    let ground = [
        MoveKind::QuickLow,
        MoveKind::Sweep,
        MoveKind::Poke,
        MoveKind::Overhead,
        MoveKind::Special,
        MoveKind::Projectile,
        MoveKind::Throw,
    ]
    .map(Move);
    let lows = [Move(MoveKind::QuickLow), Move(MoveKind::Sweep)];
    let mut wanted: Vec<(LoopFamily, Vec<LoopStep>)> = Vec::new();
    // One step.
    for step in ground.iter().chain(&[air_kick, jump_back_air_kick, jump_up_air_kick]) {
        wanted.push((Repeated, vec![*step]));
    }
    // Two moves in turn: in from the air then low, or a throw; low then high; high then low.
    let mut two_moves: Vec<[LoopStep; 2]> = Vec::new();
    for opener in [air_kick, empty_jump_in] {
        for follow in lows.iter().chain(&[Move(MoveKind::Throw)]) {
            two_moves.push([opener, *follow]);
        }
    }
    for low in lows {
        two_moves.push([low, Move(MoveKind::Overhead)]);
    }
    two_moves.push([Move(MoveKind::Poke), Move(MoveKind::Sweep)]);
    two_moves.push([Move(MoveKind::QuickLow), Move(MoveKind::Throw)]);
    // Something fired, then whatever answers who jumps over it or walks under it.
    two_moves.push([Move(MoveKind::Projectile), Move(MoveKind::AntiAir)]);
    two_moves.push([Move(MoveKind::Projectile), Move(MoveKind::Sweep)]);
    wanted.extend(two_moves.iter().map(|pair| (InTurn, pair.to_vec())));
    // A move, then out of reach, or still, or guarding.
    for strike in [MoveKind::Poke, MoveKind::QuickLow, MoveKind::Sweep, MoveKind::Special] {
        wanted.push((MoveThenPlain, vec![Move(strike), step_back]));
    }
    for step in ground.iter().chain(&[air_kick]) {
        wanted.push((MoveThenPlain, vec![*step, wait]));
    }
    for strike in [MoveKind::Poke, MoveKind::QuickLow, MoveKind::Sweep] {
        wanted.push((MoveThenPlain, vec![Move(strike), guard_low]));
    }
    wanted.push((MoveThenPlain, vec![Move(MoveKind::Poke), guard]));
    for low in lows {
        wanted.push((MoveThenPlain, vec![low, crouch]));
    }
    // Three steps: two moves with a wait or a walk put in.
    for [first, second] in &two_moves {
        wanted.push((ThreeSteps, vec![*first, wait, *second]));
        wanted.push((ThreeSteps, vec![*first, walk_in, *second]));
        wanted.push((ThreeSteps, vec![*first, *second, wait]));
        wanted.push((ThreeSteps, vec![*first, *second, step_back]));
    }
    // What a person tries next, once one move repeated stops working: each with a small choice
    // in it, drawn by the loop player.
    let sweep = Move(MoveKind::Sweep);
    let quick_low = Move(MoveKind::QuickLow);
    wanted.push((TriedNext, vec![LoopStep::MoveFromAStop(MoveKind::Sweep)]));
    wanted.push((TriedNext, vec![quick_low, quick_low, Move(MoveKind::Throw)]));
    wanted.push((TriedNext, vec![LoopStep::MoveOnGettingUp(MoveKind::Sweep)]));
    wanted.push((TriedNext, vec![LoopStep::MoveAfterSteppingInAndOut(MoveKind::Sweep)]));
    wanted.push((TriedNext, vec![sweep, LoopStep::MoveOnGettingUp(MoveKind::Throw)]));
    wanted.push((TriedNext, vec![LoopStep::EmptyOrDeepJumpIn, quick_low]));
    let mut loops: Vec<NamedLoop> = Vec::new();
    for (family, steps) in wanted {
        if !steps.iter().all(|step| representatives.has(*step)) {
            continue;
        }
        let simple = SimpleLoop::of(&steps);
        if loops.iter().any(|made| made.simple.turns_into(&simple)) {
            continue;
        }
        loops.push(NamedLoop {
            name: representatives.name_of_loop(&steps),
            simple,
            family,
        });
    }
    // Then the bait, after all the others, so that adding it left every other loop where it was.
    for (name, simple) in switch_loops() {
        if representatives.can_play(&simple) {
            loops.push(NamedLoop {
                name: name.to_string(),
                simple,
                family: LoopFamily::WithASwitch,
            });
        }
    }
    loops
}

/// The loops of each of the characters `representatives` are of, each loop once, named as the
/// first character that makes it names it: those a person tries with any character that may
/// play them.
pub fn loops_of_each(representatives: &[Representatives]) -> Vec<NamedLoop> {
    let mut loops: Vec<NamedLoop> = Vec::new();
    for of_one in representatives {
        for made in loops_of(of_one) {
            if !loops.iter().any(|kept| kept.simple.turns_into(&made.simple)) {
                loops.push(made);
            }
        }
    }
    loops
}

/// What the loop player sees of the fight on a tick: what a person sees on the screen.
#[derive(Clone, Copy, Debug)]
pub struct LoopSight {
    /// How far the opponent's axis is from its own, along the floor, in game units, and which
    /// way it is.
    pub distance: f64,
    pub toward: PlayerButton,
    pub away: PlayerButton,
    /// How far forward the opponent's body reaches from its axis, in game units.
    pub their_front: f64,
    /// Its own player: on the ground with control, in the air, being hit.
    pub free: bool,
    pub in_the_air: bool,
    /// At the top of its jump or coming down by the time a move begun now has its buttons in.
    pub coming_down: bool,
    pub being_hit: bool,
    /// How far a jump forward carries its player, in game units, and in how many ticks it lands
    /// from where it is in the air, falling as its character's constants say.
    pub jump_travel: f64,
    pub ticks_to_land: f64,
    /// The opponent lies on the floor, getting up or not, and swings an attack: what the screen
    /// shows of it.
    pub opponent_down: bool,
    pub opponent_attacking: bool,
    /// How many game units one unit of the scripts' distances is.
    pub unit: f64,
}

impl LoopSight {
    /// What `me` sees of itself and of `opponent` in a fight of `data`.
    pub fn of(me: &Player, opponent: &Player, data: &FightData) -> Self {
        let opponent_is_right = opponent.position.x >= me.position.x;
        let (toward, away) = if opponent_is_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let in_the_air = me.state_type() == StateType::Air;
        Self {
            distance: (opponent.position.x - me.position.x).abs(),
            toward,
            away,
            their_front: body_front_of(opponent, data),
            free: me.has_control() && !in_the_air,
            in_the_air,
            coming_down: in_the_air && me.velocity.y + ENTRY_LEAD_TICKS * fall_acceleration_of(me, data) > 0.0,
            being_hit: me.move_type() == MoveType::BeingHit,
            jump_travel: jump_travel_of(me, data),
            ticks_to_land: ticks_to_land_of(me, data),
            opponent_down: opponent.state_type() == StateType::LyingDown,
            opponent_attacking: opponent.move_type() == MoveType::Attack,
            unit: data.game_width as f64 / WRITTEN_FOR_WIDTH,
        }
    }

    /// Whether something reaching `reach` forward reaches the opponent's body from here.
    pub fn reaches(&self, reach: i32) -> bool {
        self.distance <= reach as f64 + self.their_front - INSIDE_REACH * self.unit
    }
}

/// How far forward `player`'s body reaches from its axis, in game units: what the screen shows
/// of how wide it is.
fn body_front_of(player: &Player, data: &FightData) -> f64 {
    let scale = data.characters.get(player.character).local_scale_in(data.game_width);
    (player.size.ground_front as f32 * player.size.scale.x * scale.factor()) as f64
}

/// How far a jump forward carries `player`, in game units, as its character's constants say:
/// what a person learns from jumping. Nothing when they don't say.
fn jump_travel_of(player: &Player, data: &FightData) -> f64 {
    let fall = fall_acceleration_of(player, data);
    if fall <= 0.0 {
        return 0.0;
    }
    let ticks_in_the_air = 2.0 * constant_of(player, data, JUMP_UP_SPEED).abs() / fall;
    constant_of(player, data, JUMP_FORWARD_SPEED).abs() * ticks_in_the_air
}

/// In how many ticks `player`, in the air, lands, falling as its character's constants say:
/// what a person feels of a jump. Nothing on the floor, or where they don't say.
fn ticks_to_land_of(player: &Player, data: &FightData) -> f64 {
    let fall = fall_acceleration_of(player, data);
    let height = -player.position.y;
    if fall <= 0.0 || height <= 0.0 {
        return 0.0;
    }
    // Down being more: height = falling * ticks + fall * ticks * ticks / 2, for the ticks.
    let falling = player.velocity.y;
    (-falling + (falling * falling + 2.0 * fall * height).sqrt()) / fall
}

/// How much faster `player` falls each tick in the air, in game units.
fn fall_acceleration_of(player: &Player, data: &FightData) -> f64 {
    constant_of(player, data, FALL_ACCELERATION)
}

/// The constant `key` of `player`'s character, in game units.
fn constant_of(player: &Player, data: &FightData, key: ConstKey) -> f64 {
    let character = data.characters.get(player.character);
    let scale = character.local_scale_in(data.game_width).factor();
    (character.constants.value(key) * scale) as f64
}

/// Where the step under way is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct StepProgress {
    /// Ticks walked in for it.
    approach_ticks: u16,
    /// Whether it has begun: a move's buttons, a jump's up, a plain action.
    begun: bool,
    /// What was drawn for it, once: how long to stop, to wait or to step, how many steps, or
    /// whether a jump in is deep.
    drawn: Option<i32>,
    /// Ticks it has stopped or waited for, steps of stepping in and out taken, and ticks of the
    /// step under way.
    waited_ticks: i32,
    steps_taken: i32,
    step_ticks: i32,
    /// The opponent was seen lying down since it began, and has stopped.
    saw_them_down: bool,
    /// Ticks left before it answers an attack it saw.
    answering_in: Option<u16>,
    /// Ticks it has held its buttons: a plain action's, or a jump's up.
    held_ticks: u16,
    /// Whether its jump has left the ground, and whether its air move was begun.
    airborne: bool,
    air_move_begun: bool,
    /// Of a step that makes the same thing again: how many times it has, and what it has seen
    /// of its move being guarded.
    repeats: u8,
    guard_watch: GuardWatch,
}

/// What a person sees of their own move being guarded, again and again: the guard sparks and
/// the hits. Each contact is counted once, as it begins.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct GuardWatch {
    /// Guards seen in a row since the move last hit.
    pub guarded_in_a_row: u8,
    /// What was seen on the tick before, once something has been: a contact is counted on the
    /// tick it shows.
    seen_before: Option<Contact>,
}

/// What a move of one's own came to on a tick, as the screen shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Contact {
    guarded: bool,
    hit: bool,
}

impl GuardWatch {
    /// Takes in what the player's own move showed on a tick: guarded, or hit. The first tick
    /// it watches only shows what is under way, so as not to count again a contact seen before.
    pub fn see(&mut self, guarded: bool, hit: bool) {
        let now = Contact { guarded, hit };
        if let Some(before) = self.seen_before {
            if guarded && !before.guarded {
                self.guarded_in_a_row = self.guarded_in_a_row.saturating_add(1);
            }
            if hit && !before.hit {
                self.guarded_in_a_row = 0;
            }
        }
        self.seen_before = Some(now);
    }

    /// What `me`'s move shows on this tick.
    fn see_of(&mut self, me: &Player) {
        let cells = &me.cells;
        self.see(cells[cell::MOVE_GUARDED] != 0, cells[cell::MOVE_HIT] != 0);
    }
}

/// What a step comes to on a tick.
enum StepTick {
    Holds(ButtonSet),
    Over,
}

/// A person playing a loop: it waits for control, or to land, enters each step's buttons as a
/// person enters them (a motion over several ticks where the move has one, by the recipe its
/// catalog gives), and goes on to the next step, round after round. It begins each round at
/// the loop's first step.
#[derive(Clone, Copy, Debug)]
pub struct LoopPlayer {
    simple: SimpleLoop,
    /// Its character's moves of each kind, found on the first tick it plays, and the catalog
    /// they were found in.
    representatives: Representatives,
    catalog_digest: Option<u64>,
    place: u8,
    progress: StepProgress,
    entry: MoveEntry,
    /// What it draws its choices from, seeded with the match.
    random: Random,
    /// How many steps it has begun, for whoever checks what it pressed.
    #[cfg_attr(not(test), allow(dead_code))]
    steps_begun: u32,
}

impl LoopPlayer {
    pub fn new(simple: SimpleLoop) -> Self {
        Self {
            simple,
            representatives: Representatives::default(),
            catalog_digest: None,
            place: 0,
            progress: StepProgress::default(),
            entry: MoveEntry::default(),
            random: Random::new(1),
            steps_begun: 0,
        }
    }

    /// The same loop player, drawing its choices from `seed`.
    pub fn seeded(self, seed: i32) -> Self {
        Self {
            random: Random::new(seed.max(1)),
            ..self
        }
    }

    /// The step under way, by its place in the loop.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn place(&self) -> usize {
        self.place as usize
    }

    /// What the root player in `slot` holds on the next tick of `state`, a fight of `data`.
    /// Of the fight it reads its own player, its own character's catalog, and what
    /// [`LoopSight`] takes of the opponent's body: nothing else.
    pub fn next_buttons(&mut self, state: &FightState, data: &FightData, slot: usize) -> ButtonSet {
        if !state.is_fought() {
            self.start_again();
            return ButtonSet::EMPTY;
        }
        let me = &state.players[slot];
        let Some(opponent) = me.faced_opponent(&state.players) else {
            return ButtonSet::EMPTY;
        };
        let catalog = &data.characters.get(me.character).moves;
        if self.catalog_digest != Some(catalog.digest()) {
            self.representatives = Representatives::of(catalog);
            self.catalog_digest = Some(catalog.digest());
        }
        let sight = LoopSight::of(me, &state.players[opponent], data);
        self.next(me, catalog, &sight)
    }

    /// Back to the loop's first step, as a new round begins.
    fn start_again(&mut self) {
        self.place = 0;
        self.progress = StepProgress::default();
        self.entry = MoveEntry::default();
    }

    /// What `me`, of `catalog`, holds, seeing `sight`: for whoever plays a loop for a while
    /// among other things, and gives it its own sight.
    pub fn next_seen(&mut self, me: &Player, catalog: &MoveCatalog, sight: &LoopSight) -> ButtonSet {
        if self.catalog_digest != Some(catalog.digest()) {
            self.representatives = Representatives::of(catalog);
            self.catalog_digest = Some(catalog.digest());
        }
        self.next(me, catalog, sight)
    }

    /// Back to the loop's first step, with nothing under way: as a round begins, or as whoever
    /// plays it for a while comes back to it.
    pub fn restart(&mut self) {
        self.start_again();
    }

    /// What `me`, of `catalog`, holds, seeing `sight`.
    fn next(&mut self, me: &Player, catalog: &MoveCatalog, sight: &LoopSight) -> ButtonSet {
        let step = self.simple.steps()[self.place as usize];
        let was_begun = self.progress.begun;
        let tick = match step {
            LoopStep::MoveTimes { kind, times } => {
                let tick = self.ground_move(kind, me, catalog, sight);
                self.again_until(tick, times)
            }
            LoopStep::AirMoveTimes { times } => {
                let tick = self.jump(JumpDirection::Forward, true, me, catalog, sight);
                self.again_until(tick, times)
            }
            LoopStep::MoveUntilGuarded { kind, guarded } => {
                self.progress.guard_watch.see_of(me);
                let tick = self.ground_move(kind, me, catalog, sight);
                self.again_until_guarded(tick, guarded)
            }
            LoopStep::Move(kind) => self.ground_move(kind, me, catalog, sight),
            LoopStep::MoveFromAStop(kind) => self.move_from_a_stop(kind, me, catalog, sight),
            LoopStep::MoveOnGettingUp(kind) => self.move_on_getting_up(kind, me, catalog, sight),
            LoopStep::MoveAfterSteppingInAndOut(kind) => self.move_after_stepping(kind, me, catalog, sight),
            LoopStep::EmptyOrDeepJumpIn => {
                let deep = *self
                    .progress
                    .drawn
                    .get_or_insert_with(|| self.random.new_int(COIN[0], COIN[1]));
                self.jump(JumpDirection::Forward, deep == COIN[1], me, catalog, sight)
            }
            LoopStep::Jump { direction, air_move } => self.jump(direction, air_move, me, catalog, sight),
            LoopStep::Plain(action) => self.plain(action, sight),
        };
        self.after(tick, was_begun)
    }

    /// What a tick of a step that makes the same thing `times` times comes to: once one is over,
    /// the next is begun afresh, keeping the count and what was seen, until there have been
    /// `times`.
    fn again_until(&mut self, tick: StepTick, times: u8) -> StepTick {
        let StepTick::Over = tick else {
            return tick;
        };
        let repeats = self.progress.repeats.saturating_add(1);
        if repeats >= times {
            return StepTick::Over;
        }
        self.progress = StepProgress {
            repeats,
            guard_watch: self.progress.guard_watch,
            ..StepProgress::default()
        };
        self.entry = MoveEntry::default();
        StepTick::Holds(ButtonSet::EMPTY)
    }

    /// What a tick of a step that makes its move until it is seen guarded `guarded` times in a
    /// row comes to: once one is over, it is made again unless it was seen guarded enough.
    fn again_until_guarded(&mut self, tick: StepTick, guarded: u8) -> StepTick {
        let enough = self.progress.guard_watch.guarded_in_a_row >= guarded;
        self.again_until(tick, if enough { 0 } else { u8::MAX })
    }

    /// What a tick of the step under way comes to: what it holds, or, once it is over, nothing
    /// for this tick and the next step from the next.
    fn after(&mut self, tick: StepTick, was_begun: bool) -> ButtonSet {
        if self.progress.begun && !was_begun {
            self.steps_begun += 1;
        }
        match tick {
            StepTick::Holds(held) => held,
            StepTick::Over => {
                self.place = (self.place + 1) % self.simple.length;
                self.progress = StepProgress::default();
                self.entry = MoveEntry::default();
                ButtonSet::EMPTY
            }
        }
    }

    /// A ground move: waits for control, walks in until it reaches, and enters it.
    fn ground_move(&mut self, kind: MoveKind, me: &Player, catalog: &MoveCatalog, sight: &LoopSight) -> StepTick {
        let Some(picked) = self.representatives.of_kind(kind) else {
            return StepTick::Over;
        };
        if self.progress.begun {
            return self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds);
        }
        if !sight.free {
            // Waiting to land or to be let go, a person already holds down for a move made
            // crouching.
            let stance = if picked.crouching && !sight.being_hit {
                ButtonSet::EMPTY.with(PlayerButton::Down)
            } else {
                ButtonSet::EMPTY
            };
            return StepTick::Holds(stance);
        }
        // What is fired is fired from where the player stands.
        let spaced = kind != MoveKind::Projectile;
        if spaced && !sight.reaches(picked.reach) && self.progress.approach_ticks < MOST_APPROACH_TICKS {
            self.progress.approach_ticks += 1;
            return StepTick::Holds(ButtonSet::EMPTY.with(sight.toward));
        }
        self.progress.begun = true;
        self.entry.start(picked.index);
        self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds)
    }

    /// A jump: waits for control, walks in to where a jump in lands on the opponent, holds up
    /// until it leaves the ground, presses its air move on the way down once it reaches, and is
    /// over on landing.
    fn jump(
        &mut self,
        direction: JumpDirection,
        air_move: bool,
        me: &Player,
        catalog: &MoveCatalog,
        sight: &LoopSight,
    ) -> StepTick {
        let progress = &mut self.progress;
        if !progress.begun {
            if !sight.free {
                return StepTick::Holds(ButtonSet::EMPTY);
            }
            let lands_on_them = sight.distance <= sight.jump_travel + sight.their_front;
            if direction == JumpDirection::Forward && !lands_on_them && progress.approach_ticks < MOST_APPROACH_TICKS {
                progress.approach_ticks += 1;
                return StepTick::Holds(ButtonSet::EMPTY.with(sight.toward));
            }
            progress.begun = true;
        }
        if !progress.airborne {
            if sight.in_the_air {
                progress.airborne = true;
            } else {
                progress.held_ticks += 1;
                if progress.held_ticks > JUMP_GIVE_UP_TICKS {
                    return StepTick::Over;
                }
                if progress.held_ticks > JUMP_HOLD_TICKS {
                    return StepTick::Holds(ButtonSet::EMPTY);
                }
                let held = ButtonSet::EMPTY.with(PlayerButton::Up);
                return StepTick::Holds(match direction {
                    JumpDirection::Up => held,
                    JumpDirection::Forward => held.with(sight.toward),
                    JumpDirection::Back => held.with(sight.away),
                });
            }
        }
        if !sight.in_the_air {
            return StepTick::Over;
        }
        let air = self.representatives.air_move.filter(|_| air_move);
        // Drawn deep, the air move waits until its player is low on the way down.
        let deep_enough = progress.drawn.is_none() || sight.ticks_to_land <= DEEP_PRESS_TICKS;
        if let Some(air) = air {
            if !progress.air_move_begun && sight.coming_down && deep_enough && sight.reaches(air.reach) {
                progress.air_move_begun = true;
                self.entry.start(air.index);
            }
        }
        if self.progress.air_move_begun {
            return StepTick::Holds(self.entry.step(me, catalog).unwrap_or(ButtonSet::EMPTY));
        }
        StepTick::Holds(ButtonSet::EMPTY)
    }

    /// Enters the move of `picked` from where its player is.
    fn enter(&mut self, picked: Representative, me: &Player, catalog: &MoveCatalog) -> StepTick {
        self.progress.begun = true;
        self.entry.start(picked.index);
        self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds)
    }

    /// What it holds while it can't act yet: down already for a move made crouching, as
    /// [`ground_move`](Self::ground_move) does.
    fn waiting_to_act(picked: Representative, sight: &LoopSight) -> StepTick {
        if picked.crouching && !sight.being_hit {
            StepTick::Holds(ButtonSet::EMPTY.with(PlayerButton::Down))
        } else {
            StepTick::Holds(ButtonSet::EMPTY)
        }
    }

    /// Walks in until `picked` reaches, for as long as a person walks in for a move: `None`
    /// once it reaches or it has walked long enough.
    fn walk_in_for(&mut self, picked: Representative, sight: &LoopSight) -> Option<StepTick> {
        if !sight.reaches(picked.reach) && self.progress.approach_ticks < MOST_APPROACH_TICKS {
            self.progress.approach_ticks += 1;
            return Some(StepTick::Holds(ButtonSet::EMPTY.with(sight.toward)));
        }
        None
    }

    /// A ground move made after stopping at its range for a drawn time.
    fn move_from_a_stop(&mut self, kind: MoveKind, me: &Player, catalog: &MoveCatalog, sight: &LoopSight) -> StepTick {
        let Some(picked) = self.representatives.of_kind(kind) else {
            return StepTick::Over;
        };
        if self.progress.begun {
            return self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds);
        }
        if !sight.free {
            return Self::waiting_to_act(picked, sight);
        }
        if self.progress.drawn.is_none() {
            if let Some(walking) = self.walk_in_for(picked, sight) {
                return walking;
            }
        }
        let stop = *self
            .progress
            .drawn
            .get_or_insert_with(|| self.random.new_int(0, MOST_STOP_TICKS));
        if self.progress.waited_ticks < stop {
            self.progress.waited_ticks += 1;
            return Self::waiting_to_act(picked, sight);
        }
        self.enter(picked, me, catalog)
    }

    /// A ground move made a drawn time after the opponent stops lying down, walked in for
    /// meanwhile.
    fn move_on_getting_up(
        &mut self,
        kind: MoveKind,
        me: &Player,
        catalog: &MoveCatalog,
        sight: &LoopSight,
    ) -> StepTick {
        let Some(picked) = self.representatives.of_kind(kind) else {
            return StepTick::Over;
        };
        if self.progress.begun {
            return self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds);
        }
        if !sight.free {
            return Self::waiting_to_act(picked, sight);
        }
        if sight.opponent_down {
            self.progress.saw_them_down = true;
            return self
                .walk_in_for(picked, sight)
                .unwrap_or(Self::waiting_to_act(picked, sight));
        }
        if self.progress.saw_them_down {
            let wait = *self
                .progress
                .drawn
                .get_or_insert_with(|| self.random.new_int(0, MOST_WAKE_UP_WAIT_TICKS));
            if self.progress.waited_ticks < wait {
                self.progress.waited_ticks += 1;
                return self
                    .walk_in_for(picked, sight)
                    .unwrap_or(Self::waiting_to_act(picked, sight));
            }
        }
        if let Some(walking) = self.walk_in_for(picked, sight) {
            return walking;
        }
        self.enter(picked, me, catalog)
    }

    /// A ground move made after stepping out of and back into its range, or as an answer to an
    /// attack seen meanwhile.
    fn move_after_stepping(
        &mut self,
        kind: MoveKind,
        me: &Player,
        catalog: &MoveCatalog,
        sight: &LoopSight,
    ) -> StepTick {
        let Some(picked) = self.representatives.of_kind(kind) else {
            return StepTick::Over;
        };
        if self.progress.begun {
            return self.entry.step(me, catalog).map_or(StepTick::Over, StepTick::Holds);
        }
        if !sight.free {
            return Self::waiting_to_act(picked, sight);
        }
        // Seen swinging, it is answered once a person would.
        if sight.opponent_attacking && self.progress.answering_in.is_none() && self.progress.drawn.is_some() {
            self.progress.answering_in = Some(REACTION_TICKS);
        }
        if let Some(left) = self.progress.answering_in {
            if left > 0 {
                self.progress.answering_in = Some(left - 1);
                return StepTick::Holds(ButtonSet::EMPTY);
            }
            return self
                .walk_in_for(picked, sight)
                .unwrap_or_else(|| self.enter(picked, me, catalog));
        }
        if self.progress.drawn.is_none() {
            if let Some(walking) = self.walk_in_for(picked, sight) {
                return walking;
            }
            self.progress.drawn = Some(self.random.new_int(SHIMMY_STEPS[0], SHIMMY_STEPS[1]));
        }
        let steps = self.progress.drawn.unwrap_or(0);
        if self.progress.steps_taken >= steps {
            return self
                .walk_in_for(picked, sight)
                .unwrap_or_else(|| self.enter(picked, me, catalog));
        }
        if self.progress.step_ticks <= 0 {
            self.progress.step_ticks = self.random.new_int(SHIMMY_STEP_TICKS[0], SHIMMY_STEP_TICKS[1]);
            self.progress.steps_taken += 1;
        }
        self.progress.step_ticks -= 1;
        // Out first, then in: odd steps go back, even ones forward.
        let out = self.progress.steps_taken % 2 == 1;
        StepTick::Holds(ButtonSet::EMPTY.with(if out { sight.away } else { sight.toward }))
    }

    /// A plain action: waits for control, then holds it for its time.
    fn plain(&mut self, action: PlainAction, sight: &LoopSight) -> StepTick {
        let progress = &mut self.progress;
        if !progress.begun {
            if !sight.free {
                return StepTick::Holds(ButtonSet::EMPTY);
            }
            progress.begun = true;
        }
        if progress.held_ticks >= action.ticks() {
            return StepTick::Over;
        }
        progress.held_ticks += 1;
        StepTick::Holds(action.held(sight.toward, sight.away))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(index: u16, role: MoveRole, stance: Stance, startup: i32, reach_front: i32) -> MoveSummary {
        MoveSummary {
            index,
            role,
            stance,
            kind: AttackKind::Strike,
            level: AttackLevel::Normal,
            startup,
            reach_front,
            reach_top: -100,
            reach_bottom: -40,
            damage: 30,
            knocks_down: false,
            hits_in_the_air: true,
            repeatable: true,
            last_press: LastPress::Kick,
        }
    }

    /// A character with a quick low, a sweep, a poke and two air kicks, the second reaching
    /// lower, and no overhead, projectile or throw.
    fn synthetic_character() -> Representatives {
        let sweep = MoveSummary {
            knocks_down: true,
            ..summary(1, MoveRole::Low, Stance::Crouching, 9, 150)
        };
        let high_air_kick = MoveSummary {
            reach_bottom: -200,
            ..summary(3, MoveRole::AirAttack, Stance::Air, 6, 100)
        };
        let low_air_kick = MoveSummary {
            reach_bottom: -180,
            ..summary(4, MoveRole::AirAttack, Stance::Air, 6, 120)
        };
        Representatives::from_summaries(&[
            summary(0, MoveRole::Low, Stance::Crouching, 3, 100),
            sweep,
            summary(2, MoveRole::Poke, Stance::Standing, 4, 130),
            high_air_kick,
            low_air_kick,
        ])
    }

    #[test]
    fn a_character_gives_its_loops_named_by_what_they_do() {
        let representatives = synthetic_character();
        assert_eq!(representatives.quick_low.map(|low| low.index), Some(0));
        assert_eq!(representatives.sweep.map(|sweep| sweep.index), Some(1));
        assert_eq!(representatives.air_move.map(|air| air.index), Some(4));
        let loops = loops_of(&representatives);
        let names: Vec<&str> = loops.iter().map(|made| made.name.as_str()).collect();
        // The loop a person beat the computer with: an air kick, then a sweep.
        let owners = names
            .iter()
            .position(|name| *name == "air-kick-then-sweep")
            .expect("the air kick then the sweep is made");
        assert_eq!(
            loops[owners].simple.steps(),
            [
                LoopStep::Jump {
                    direction: JumpDirection::Forward,
                    air_move: true
                },
                LoopStep::Move(MoveKind::Sweep)
            ]
        );
        for name in [
            "sweep",
            "poke-then-step-back",
            "air-kick-then-wait-then-sweep",
            // What a person tries next.
            "sweep-from-a-stop-at-its-range",
            "sweep-at-a-varied-time-on-getting-up",
            "step-in-and-out-then-sweep-or-punish",
            "empty-or-deep-air-kick-then-quick-low",
        ] {
            assert!(names.contains(&name), "{name} is made");
        }
        // Nothing the character hasn't got, and no name twice.
        assert!(!names
            .iter()
            .any(|name| name.contains("throw") || name.contains("overhead")));
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
        // The same character gives the same loops.
        let again: Vec<String> = loops_of(&synthetic_character())
            .into_iter()
            .map(|made| made.name)
            .collect();
        assert_eq!(again, names);
    }

    /// Finding 6 of the review: the loops of two characters are those of each, and a loop of
    /// one the other can't play is told.
    #[test]
    fn the_loops_of_two_characters_are_those_each_can_play() {
        let without = synthetic_character();
        let with = Representatives {
            projectile: Some(Representative {
                index: 5,
                reach: 600,
                crouching: false,
            }),
            ..without
        };
        let projectile = SimpleLoop::of(&[LoopStep::Move(MoveKind::Projectile)]);
        let names_of = |loops: &[NamedLoop]| loops.iter().map(|made| made.name.clone()).collect::<Vec<_>>();
        // Made from the one without, as the harness made them: the projectile is left out.
        assert!(!names_of(&loops_of(&without)).contains(&"projectile".to_string()));
        let both = loops_of_each(&[without, with]);
        let made = both
            .iter()
            .find(|made| made.simple == projectile)
            .expect("the projectile loop is made");
        assert_eq!(made.name, "projectile");
        assert!(with.can_play(&projectile));
        assert!(!without.can_play(&projectile));
        // Each of the first's loops is there, once.
        for name in names_of(&loops_of(&without)) {
            assert_eq!(
                names_of(&both).iter().filter(|other| **other == name).count(),
                1,
                "{name}"
            );
        }
    }

    fn sight(free: bool) -> LoopSight {
        LoopSight {
            distance: 200.0,
            toward: PlayerButton::Right,
            away: PlayerButton::Left,
            their_front: 32.0,
            free,
            in_the_air: false,
            coming_down: false,
            being_hit: false,
            jump_travel: 190.0,
            ticks_to_land: 0.0,
            opponent_down: false,
            opponent_attacking: false,
            unit: 1.0,
        }
    }

    #[test]
    fn the_loop_player_holds_its_steps_in_turn_and_waits_for_control() {
        let walk = PlainAction::WalkForward;
        let guard = PlainAction::GuardCrouching;
        let mut player = LoopPlayer::new(SimpleLoop::of(&[LoopStep::Plain(walk), LoopStep::Plain(guard)]));
        let mut held = Vec::new();
        // Without control nothing is begun.
        for _ in 0..5 {
            held.push(player.plain_tick(&sight(false)));
        }
        assert!(held.iter().all(|buttons| *buttons == ButtonSet::EMPTY));
        assert_eq!(player.place(), 0);
        held.clear();
        let lap = walk.ticks() + guard.ticks() + 2;
        for _ in 0..2 * lap {
            held.push(player.plain_tick(&sight(true)));
        }
        let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
        let guarding = ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::Left);
        let walked = walk.ticks() as usize;
        assert!(held[..walked].iter().all(|buttons| *buttons == forward));
        // The tick a step is over holds nothing; then the next step.
        assert_eq!(held[walked], ButtonSet::EMPTY);
        let guarded = walked + 1..walked + 1 + guard.ticks() as usize;
        assert!(held[guarded.clone()].iter().all(|buttons| *buttons == guarding));
        // And round again, from the first step.
        assert_eq!(held[guarded.end + 1], forward);
        assert_eq!(player.steps_begun, 4);
    }

    /// The switch a person makes on seeing their sweep guarded: two guards in a row, each
    /// counted once however long it shows, and a hit between them starts the count again.
    #[test]
    fn the_sweep_until_guarded_switches_on_the_second_guard_in_a_row() {
        let sweep_until_guarded = switch_loops()
            .into_iter()
            .find(|(name, _)| *name == "sweep-until-guarded-then-throw")
            .map(|(_, simple)| simple)
            .expect("the loop is made");
        let mut player = LoopPlayer::new(sweep_until_guarded);
        let sweep_over = |player: &mut LoopPlayer, shown: &[(bool, bool)]| {
            for (guarded, hit) in shown {
                player.progress.guard_watch.see(*guarded, *hit);
            }
            let tick = player.again_until_guarded(StepTick::Over, GUARDED_BEFORE_THE_THROW);
            player.after(tick, true);
            player.place()
        };
        // Nothing shown yet, then a guard held for three ticks: one guard, and it sweeps again.
        let quiet = (false, false);
        let guard = (true, false);
        let hit = (false, true);
        assert_eq!(sweep_over(&mut player, &[quiet, guard, guard, guard, quiet]), 0);
        assert_eq!(player.progress.guard_watch.guarded_in_a_row, 1);
        // The next sweep hits: the count starts again.
        assert_eq!(sweep_over(&mut player, &[hit, hit, quiet]), 0);
        assert_eq!(player.progress.guard_watch.guarded_in_a_row, 0);
        // Guarded, then guarded again: the throw is next.
        assert_eq!(sweep_over(&mut player, &[guard, quiet]), 0);
        assert_eq!(sweep_over(&mut player, &[guard, quiet]), 1);
        // And after the throw, the sweep with a fresh count.
        let tick = player.again_until(StepTick::Over, 1);
        player.after(tick, true);
        assert_eq!(player.place(), 0);
        assert_eq!(player.progress.guard_watch, GuardWatch::default());
    }

    /// The held-out loops are fixed by what they are: every switch loop the character can play
    /// and the first candidate of each other family.
    #[test]
    fn the_held_out_loops_are_the_switches_and_one_of_each_family() {
        let loops = loops_of(&synthetic_character());
        let sets = held_out(&loops);
        let held: Vec<&str> = (loops.iter().zip(&sets))
            .filter(|(_, set)| **set == LoopSet::HeldOut)
            .map(|(made, _)| made.name.as_str())
            .collect();
        assert_eq!(
            held,
            [
                "poke",
                "air-kick-then-quick-low",
                "quick-low-then-step-back",
                "air-kick-then-walk-in-then-quick-low",
                "step-in-and-out-then-sweep-or-punish",
                "three-jabs-then-jump-in",
                "two-air-kicks-then-empty-jump-low",
            ]
        );
        assert_eq!(held_out(&loops), sets, "the same loops give the same split");
    }

    impl LoopPlayer {
        /// A tick of a loop of plain actions only, which reads nothing of a player.
        fn plain_tick(&mut self, sight: &LoopSight) -> ButtonSet {
            let LoopStep::Plain(action) = self.simple.steps()[self.place as usize] else {
                panic!("only plain actions are played without a fight");
            };
            let was_begun = self.progress.begun;
            let tick = self.plain(action, sight);
            self.after(tick, was_begun)
        }
    }
}
