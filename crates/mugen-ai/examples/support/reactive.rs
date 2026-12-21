//! The `react` tactic, a two-stage answer to the other side's
//! jump, played over a base tactic.
//!
//! It sees the other side as a person does, late: every tick it keeps what the other body
//! showed (where it is, how it moves, whether it is in the air, attacking or being hit, its
//! state and control) and reads it a response delay later, never sooner than
//! [`LEAST_DELAY`] ticks. It reads nothing of the computer player's but that. When it sees
//! the other side leave the ground by a jump with the gap between the two axes inside a band,
//! it answers: a first action held for some ticks (stay, walk in, walk back, guard standing or
//! crouching, crouch, or jump toward, up or back), then, when asked for, one attack of its
//! character's catalog by its role, pressed after a delay, at a part of the other side's
//! flight, or at its landing. Then the base tactic plays on. It presses ordinary buttons only,
//! the moves through the catalog's own recipes, as the other scripts do.
//!
//! Its settings come from `REACT_SETTING`: a fixture's name, `key=value` pairs, or a fixture's name
//! followed by pairs that change it ([`ReactSetting::parse`]).
//!
//! It can answer the other side's attacks on the ground as well
//! (`on=ground`): when it sees, late, the other side begin an attack on the ground with the gap
//! inside the band, it retreats, guards or stays, and then presses a punish, at a moment it
//! works out from the tick it saw the attack begin and the attack's length in the other
//! side's catalog (what a person knows of a move), never from the fight's own recovery or
//! control. And it can dance as its base (`base=dance`): walk in to just inside the reach of
//! the other side's longest poke, stay a moment, walk back out, wait, and do it again.
//!
//! It also counts, from the fight as it is (a measurement: nothing here steers), what came of
//! its answers and of every jump of the other side: [`ReactTally`].

use mugen_ai::MoveEntry;
use mugen_characters::{AttackKind, Extent, MoveCatalog, MoveProfile, Stance};
use mugen_commands::InputRecipe;
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

use super::move_picks::{starts_from_control, PickedMove};
use super::{heaviest_trip, Tactic, THROWING_DISTANCE};

// The answers to its own rise.
#[path = "wake.rs"]
mod wake;
pub use wake::WakePlay;
// The keep-out sweeper.
#[path = "keepout.rs"]
mod keepout;
pub use keepout::{KeepOutPlay, KeepOutSetting, KEEP_OUT_LEAST_DELAY};
// The croucher.
#[path = "crouch.rs"]
mod crouch;
pub use crouch::{CrouchPlay, CrouchSetting};

/// A person sees nothing sooner than this many ticks after it happened (a fifth of a second).
pub const LEAST_DELAY: u8 = 12;
/// How many ticks of sight are kept: more than the latest sight allowed and one more.
const SIGHT_KEPT: usize = 64;
/// The latest sight a setting may ask for.
const MOST_DELAY: u8 = (SIGHT_KEPT - 2) as u8;
/// A walk in or back counts as made once it carried its player this far, in written units.
const MOVED_ENOUGH: f64 = 8.0;
/// A hit on the other side within this many ticks of its landing is a landing punished.
const LANDING_WINDOW: u32 = 20;
/// An answer is over after this many ticks whatever it waits for.
const LONGEST_ANSWER: u32 = 150;
/// An attack made in the air is waited on for this many ticks to be off the ground.
const AIR_WAIT_MOST: u32 = 20;
/// Nothing is held for at least this many ticks before a recipe, as the catalog's entry asks.
const LEAST_QUIET_TICKS: u8 = 2;
/// The other side's states of being shaken by a guarded hit.
const GUARD_SHAKEN: std::ops::RangeInclusive<i32> = 150..=155;
/// A fall as slow as this, in game units a tick each tick, stands for one that isn't known.
const SLOWEST_FALL: f64 = 0.01;
/// The held entry's waits, as the shared entry has them: how long getting into a move's
/// stance is waited on, how long its last buttons stay held, how long it is waited on to give control back.
const MOST_STANCE_TICKS: u8 = 30;
const HOLD_LAST_TICKS: u8 = 4;
const MOST_RUNNING_TICKS: u16 = 180;
/// How far ahead a jumper is carried to see whether it comes into an anti-air's reach.
const FORECAST_MOST: u32 = 120;
/// A hit taken this many ticks or fewer from an interception makes it a trade.
const TRADE_TICKS: u32 = 4;

/// The key of the tick the croucher and the keep-out sweeper each change their play at.
const SHARED_SWITCH_KEY: &str = "switch_at";

/// The fixtures: named settings measured from how a person answered the computer's jumps.
pub const FIXTURES: [(&str, &str); 81] = [
    (
        "backs-off",
        "lo=150,hi=650,delay=15,first=retreat,hold=60,second=none,base=striker",
    ),
    (
        "air-jab",
        "lo=150,hi=650,delay=15,first=jump-toward,hold=40,second=air,when=after,at=4,base=striker",
    ),
    (
        "low-waiter",
        "lo=150,hi=650,delay=15,first=crouch,hold=40,second=low,when=landing,at=-5,base=striker",
    ),
    (
        "walks-under",
        "lo=150,hi=650,delay=15,first=advance,hold=50,second=none,base=striker",
    ),
    // The ground counterplay, over the dance. The whiff punisher walks
    // back from an attack it sees begin and punishes its recovery with its longest strike; the
    // two controls guard it and punish after the block, or only dance.
    (
        "whiff-punisher",
        "lo=0,hi=400,delay=12,first=retreat,hold=20,second=far,when=recovery,at=0,base=dance,on=ground",
    ),
    (
        "dance-guard",
        "lo=0,hi=400,delay=12,first=guard,hold=30,second=standing,when=recovery,at=0,base=dance,on=ground",
    ),
    (
        "dance-only",
        "lo=0,hi=400,delay=12,first=remain,hold=0,second=none,base=dance,on=ground",
    ),
    // The air-to-air with an entry that waits only as its recipe needs after what was held;
    // a crouch (no guard) under the jump; the timed ground anti-air, its bands and timings, and its variant with an
    // attack that can't be guarded in the air.
    (
        "air-jab-held",
        "lo=150,hi=650,delay=12,first=jump-toward,hold=40,second=air,when=after,at=0,entry=held,base=striker",
    ),
    (
        "crouch-under",
        "lo=150,hi=650,delay=15,first=crouch,hold=60,second=none,base=striker",
    ),
    (
        "aa01",
        "lo=0,hi=300,delay=12,first=remain,hold=1,second=anti,when=reach,at=-3,entry=held,base=striker",
    ),
    (
        "aa02",
        "lo=0,hi=300,delay=12,first=remain,hold=1,second=anti,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa03",
        "lo=0,hi=300,delay=12,first=remain,hold=1,second=anti,when=reach,at=3,entry=held,base=striker",
    ),
    (
        "aa04",
        "lo=150,hi=450,delay=12,first=remain,hold=1,second=anti,when=reach,at=-3,entry=held,base=striker",
    ),
    (
        "aa05",
        "lo=150,hi=450,delay=12,first=remain,hold=1,second=anti,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa06",
        "lo=150,hi=450,delay=12,first=remain,hold=1,second=anti,when=reach,at=3,entry=held,base=striker",
    ),
    (
        "aa07",
        "lo=300,hi=650,delay=12,first=remain,hold=1,second=anti,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa08",
        "lo=0,hi=300,delay=15,first=remain,hold=1,second=anti,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa09",
        "lo=150,hi=450,delay=15,first=remain,hold=1,second=anti,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa10",
        "lo=0,hi=300,delay=12,first=remain,hold=1,second=anti,when=reach,at=-6,entry=held,base=striker",
    ),
    (
        "aa11",
        "lo=0,hi=300,delay=12,first=remain,hold=1,second=anti-unguardable,when=reach,at=0,entry=held,base=striker",
    ),
    (
        "aa12",
        "lo=150,hi=450,delay=12,first=remain,hold=1,second=anti-unguardable,when=reach,at=0,entry=held,base=striker",
    ),
    // Answers to its own rise, on its first free tick after getting up: guard what it sees coming; its
    // quickest standing strike at once; a named move protected at its start, its power filled while down; walk or jump
    // back; and pressing while down to rise sooner, then strike or walk back.
    (
        "wake-guard",
        "delay=12,first=guard-standing,hold=40,second=none,base=striker,on=rise",
    ),
    (
        "wake-attack",
        "delay=12,first=remain,hold=1,second=standing,when=after,at=0,entry=held,base=striker,on=rise",
    ),
    (
        "wake-reversal",
        "delay=12,first=remain,hold=1,second=reversal,when=after,at=0,entry=held,base=striker,on=rise,power=full",
    ),
    (
        "wake-backs-off",
        "delay=12,first=retreat,hold=40,second=none,base=striker,on=rise",
    ),
    (
        "wake-jumps-back",
        "delay=12,first=jump-back,hold=20,second=none,base=striker,on=rise",
    ),
    (
        "wake-mash",
        "delay=12,first=remain,hold=1,second=standing,when=after,at=0,entry=held,base=striker,on=rise,mash=1",
    ),
    (
        "wake-mash-back",
        "delay=12,first=retreat,hold=40,second=none,base=striker,on=rise,mash=1",
    ),
    // The keep-out sweeper and its declared grid (keepout.rs).
    ("keep-out", "delay=12,base=striker,on=keepout"),
    ("keep-out-d8", "base=striker,on=keepout,delay=8"),
    ("keep-out-d18", "base=striker,on=keepout,delay=18"),
    ("keep-out-near", "delay=12,base=striker,on=keepout,band=near"),
    ("keep-out-far", "delay=12,base=striker,on=keepout,band=far"),
    ("keep-out-a", "delay=12,base=striker,on=keepout,cues=a"),
    ("keep-out-b", "delay=12,base=striker,on=keepout,cues=b"),
    ("keep-out-abc", "delay=12,base=striker,on=keepout,cues=abc"),
    ("keep-out-throw", "delay=12,base=striker,on=keepout,throw=1"),
    ("keep-out-feint", "delay=12,base=striker,on=keepout,feint=180"),
    (
        "keep-out-feint-throw",
        "delay=12,base=striker,on=keepout,feint=180,feint_end=throw",
    ),
    (
        "keep-out-feint-high",
        "delay=12,base=striker,on=keepout,feint=180,feint_end=high",
    ),
    ("keep-out-late6", "delay=12,base=striker,on=keepout,sweep_delay=6"),
    ("keep-out-late12", "delay=12,base=striker,on=keepout,sweep_delay=12"),
    ("keep-out-late24", "delay=12,base=striker,on=keepout,sweep_delay=24"),
    ("keep-out-pressure", "delay=12,base=striker,on=keepout,pressure=1"),
    ("keep-out-switch", "delay=12,base=striker,on=keepout,switch_at=1600"),
    // The rise loop and what is built on it (keepout.rs).
    ("keep-out-loop", "delay=12,base=striker,on=keepout,follow=1"),
    ("keep-out-still", "delay=12,base=striker,on=keepout,follow=1,still=1"),
    ("rise-throw", "delay=12,base=striker,on=keepout,follow=1,rise_throw=1"),
    ("rise-late6", "delay=12,base=striker,on=keepout,follow=1,rise_delay=6"),
    ("rise-late12", "delay=12,base=striker,on=keepout,follow=1,rise_delay=12"),
    ("rise-late24", "delay=12,base=striker,on=keepout,follow=1,rise_delay=24"),
    (
        "punish-then-stop",
        "delay=12,base=striker,on=keepout,follow=1,cue_switch=stop",
    ),
    (
        "allow-then-punish",
        "delay=12,base=striker,on=keepout,follow=1,cue_switch=start",
    ),
    ("always-punish", "delay=12,base=striker,on=keepout,follow=1"),
    (
        "never-punish",
        "delay=12,base=striker,on=keepout,follow=1,cue_switch=never",
    ),
    // The croucher (crouch.rs).
    ("crouch-kick-2", "delay=12,base=striker,on=crouch,mode=kick,lead=2"),
    ("crouch-kick-8", "delay=12,base=striker,on=crouch,mode=kick,lead=8"),
    ("crouch-kick-20", "delay=12,base=striker,on=crouch,mode=kick,lead=20"),
    ("crouch-kick-35", "delay=12,base=striker,on=crouch,mode=kick,lead=35"),
    ("crouch-kick-stand", "delay=12,base=striker,on=crouch,mode=kick,stand=1"),
    ("crouch-nothing", "delay=12,base=striker,on=crouch,mode=nothing,lead=35"),
    ("crouch-mix", "delay=12,base=striker,on=crouch,mode=mix,lead=20"),
    ("crouch-guard", "delay=12,base=striker,on=crouch,mode=guard"),
    ("crouch-guardlow", "delay=12,base=striker,on=crouch,mode=guardlow"),
    ("crouch-switch", "delay=12,base=striker,on=crouch,mode=switch,lead=20"),
    // Guards that answer, or don't, in other ways (crouch.rs).
    ("turtle", "delay=12,base=striker,on=crouch,mode=turtle"),
    ("guard-throw", "delay=12,base=striker,on=crouch,mode=guardthrow"),
    ("guard-leave", "delay=12,base=striker,on=crouch,mode=guardleave"),
    ("blockstring-check", "delay=12,base=striker,on=crouch,mode=blockstring"),
    ("guard-drop", "delay=12,base=striker,on=crouch,mode=guarddrop"),
    // Repeated patterns and their opposites (crouch.rs).
    ("jump-then-sweep", "delay=12,base=striker,on=crouch,mode=jumpsweep"),
    ("special-at-range", "delay=12,base=striker,on=crouch,mode=special"),
    ("varied-biased", "delay=12,base=striker,on=crouch,mode=biased"),
    ("three-lows", "delay=12,base=striker,on=crouch,mode=lows3"),
    (
        "change-low-throw",
        "delay=12,base=striker,on=crouch,mode=change,before=low,after=throw",
    ),
    (
        "change-low-jump",
        "delay=12,base=striker,on=crouch,mode=change,before=low,after=jumpin",
    ),
    (
        "change-throw-low",
        "delay=12,base=striker,on=crouch,mode=change,before=throw,after=low",
    ),
    (
        "change-jump-low",
        "delay=12,base=striker,on=crouch,mode=change,before=jumpin,after=low",
    ),
    ("kick-varied", "delay=12,base=striker,on=crouch,mode=kick,vary=1"),
    ("masher", "delay=12,base=striker,on=crouch,mode=mash,mash_every=12"),
    // The patient croucher: `crouch-guardlow` that answers a guard only 360 ticks (15 windows
    // of the opponent's habits) or more after its last low.
    (
        "patient-croucher",
        "delay=12,base=striker,on=crouch,mode=guardlow,rest=360",
    ),
];

/// The dance's distances, in written units, and its waits, in ticks,
/// when a setting doesn't say: how far inside the other side's reach it steps, how far beyond
/// it it walks back to, how long it stays inside and how long it waits outside.
const DANCE_INSIDE: u16 = 15;
const DANCE_OUT: u16 = 40;
const DANCE_DWELL: u8 = 10;
const DANCE_PAUSE: u8 = 20;
/// The other side's reach where its catalog has no poke to measure, in written units.
const UNMEASURED_REACH: f64 = 150.0;
/// A walk back held this long without carrying its player is stopped by an edge.
const STOPPED_AFTER_TICKS: u32 = 20;
/// A walk back that carried its player less than this, in written units, was stopped.
const HARDLY_MOVED: f64 = 2.0;
/// How many ticks before an attack began a walk back is counted from, as begun in time for it.
const RETREAT_LOOKBACK: usize = 10;
/// How many of the other side's attacks on the ground are followed at once.
const EPISODES_KEPT: usize = 8;

/// What is held first, for the setting's hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FirstAction {
    Remain,
    Advance,
    Retreat,
    /// Holds back while it sees the other side attacking, and nothing otherwise: back alone
    /// walks away when nothing is coming.
    GuardStanding,
    /// Down and back throughout.
    GuardCrouching,
    Crouch,
    JumpToward,
    JumpUp,
    JumpBack,
    /// Back throughout, and down as well while it sees the other
    /// side crouching: a guard against an attack on the ground.
    Guard,
}

impl FirstAction {
    const NAMED: [(&'static str, FirstAction); 10] = [
        ("remain", FirstAction::Remain),
        ("advance", FirstAction::Advance),
        ("retreat", FirstAction::Retreat),
        ("guard-standing", FirstAction::GuardStanding),
        ("guard-crouching", FirstAction::GuardCrouching),
        ("crouch", FirstAction::Crouch),
        ("jump-toward", FirstAction::JumpToward),
        ("jump-up", FirstAction::JumpUp),
        ("jump-back", FirstAction::JumpBack),
        ("guard", FirstAction::Guard),
    ];

    fn jumps(self) -> bool {
        matches!(
            self,
            FirstAction::JumpToward | FirstAction::JumpUp | FirstAction::JumpBack
        )
    }

    pub fn name(self) -> &'static str {
        Self::NAMED
            .iter()
            .find(|(_, action)| *action == self)
            .map_or("?", |(name, _)| name)
    }
}

/// The attack of the second action, by its role in the character's catalog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// The quickest strike made in the air.
    Air,
    /// The quickest strike made standing.
    Standing,
    /// The heaviest strike made crouching that must be guarded low, one that knocks down first;
    /// for a character with none, its heaviest strike made crouching.
    Low,
    /// The quickest throw, pressed only when the other side was seen close.
    Throw,
    /// The strike made on the ground, standing or crouching, that
    /// reaches farthest, the quicker of two that reach as far: what punishes from a step away.
    Far,
    /// The anti-air: a strike made standing or crouching whose box reaches above its
    /// player's head ([`anti_air`]); and the same among those that can't be guarded in the air.
    Anti,
    AntiUnguardable,
    /// The move of the state the setting names (`reversal=<state>`).
    Reversal,
}

impl Role {
    const NAMED: [(&'static str, Role); 8] = [
        ("air", Role::Air),
        ("standing", Role::Standing),
        ("low", Role::Low),
        ("throw", Role::Throw),
        ("far", Role::Far),
        ("anti", Role::Anti),
        ("anti-unguardable", Role::AntiUnguardable),
        ("reversal", Role::Reversal),
    ];

    /// Whether it is an anti-air.
    fn anti_air(self) -> bool {
        matches!(self, Role::Anti | Role::AntiUnguardable)
    }

    pub fn name(self) -> &'static str {
        Self::NAMED
            .iter()
            .find(|(_, role)| *role == self)
            .map_or("?", |(name, _)| name)
    }
}

/// When the second action is pressed: `at` ticks after the answer began, after the other side
/// was seen rising, at its top, falling, or after its landing (negative: before).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timing {
    After,
    Rising,
    Top,
    Falling,
    Landing,
    /// For an answer to an attack on the ground, all reckoned from
    /// the tick the attack was seen to begin, put back by the delay, and its length in the other
    /// side's catalog: pressed so that the punish first hits as the attack's recovery begins
    /// (`early`), pressed as it begins (`recovery`), or halfway through it (`late`).
    Early,
    Recovery,
    Late,
    /// Pressed so that the attack is first active as the jumper, carried forward from how
    /// it was last seen, first comes into its box.
    Reach,
}

impl Timing {
    const NAMED: [(&'static str, Timing); 9] = [
        ("after", Timing::After),
        ("rising", Timing::Rising),
        ("top", Timing::Top),
        ("falling", Timing::Falling),
        ("landing", Timing::Landing),
        ("early", Timing::Early),
        ("recovery", Timing::Recovery),
        ("late", Timing::Late),
        ("reach", Timing::Reach),
    ];

    /// Whether it is reckoned from an attack on the ground (and not from a flight).
    fn of_a_ground_attack(self) -> bool {
        matches!(self, Timing::Early | Timing::Recovery | Timing::Late)
    }

    pub fn name(self) -> &'static str {
        Self::NAMED
            .iter()
            .find(|(_, timing)| *timing == self)
            .map_or("?", |(name, _)| name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SecondAction {
    pub role: Role,
    pub timing: Timing,
    /// Ticks from the moment `timing` names to the press of the recipe's first buttons.
    pub at: i16,
}

/// How the second action's move is entered: by the shared entry, which lets go for the
/// most careful lead-in of its recipe whatever was held (`careful`), or by the template's own, which lets go only as
/// long as the recipe needs after what its player held (`held`, [`HeldEntry`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EntryKind {
    #[default]
    Careful,
    Held,
}

/// What an answer is to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    /// The other side seen leaving the ground by a jump.
    TakeOff,
    /// The other side seen beginning an attack on the ground.
    GroundAttack,
    /// Its own first free tick after getting up ([`WakePlay`]).
    Rise,
    /// It plays the keep-out sweeper throughout ([`KeepOutPlay`]).
    KeepOut,
    /// It plays the croucher throughout ([`CrouchPlay`]).
    Crouch,
}

/// The dance's numbers. `reach` is the gap between the axes at
/// which the other side's longest poke reaches its player, in written units, or `None` to take
/// it from the other side's catalog; `inside` how far inside that it steps, `out` how far beyond
/// it it walks back to (written units), `dwell` and `pause` how long it stays inside and waits
/// outside (ticks).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DanceSetting {
    pub reach: Option<u16>,
    pub inside: u16,
    pub out: u16,
    pub dwell: u8,
    pub pause: u8,
}

impl Default for DanceSetting {
    fn default() -> Self {
        Self {
            reach: None,
            inside: DANCE_INSIDE,
            out: DANCE_OUT,
            dwell: DANCE_DWELL,
            pause: DANCE_PAUSE,
        }
    }
}

/// One setting of the template.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReactSetting {
    /// The band of the gap between the axes at the take-off seen, in written units.
    pub lo: u16,
    pub hi: u16,
    /// How late it sees, in ticks.
    pub delay: u8,
    pub first: FirstAction,
    /// How many ticks the first action is held.
    pub hold: u8,
    pub second: Option<SecondAction>,
    /// What plays when it isn't answering.
    pub base: Tactic,
    /// What it answers, and the dance it plays instead of the base
    /// tactic when it is set (the base tactic then plays nothing).
    pub on: Trigger,
    pub dance: Option<DanceSetting>,
    /// How the second action's move is entered.
    pub entry: EntryKind,
    /// Pressing while down, the state of a reversal, and its power filled while down.
    pub mash: bool,
    pub reversal: Option<i32>,
    pub power_full: bool,
    /// The keep-out sweeper's setting.
    pub keep: KeepOutSetting,
    /// The croucher's setting.
    pub crouch: CrouchSetting,
}

impl Default for ReactSetting {
    fn default() -> Self {
        Self {
            lo: 0,
            hi: 0,
            delay: LEAST_DELAY,
            first: FirstAction::Remain,
            hold: 0,
            second: None,
            base: Tactic::Striker,
            on: Trigger::TakeOff,
            dance: None,
            entry: EntryKind::Careful,
            mash: false,
            reversal: None,
            power_full: false,
            keep: KeepOutSetting::default(),
            crouch: CrouchSetting::default(),
        }
    }
}

impl ReactSetting {
    /// A setting from its text: a fixture's name, `key=value` pairs separated by commas, or a
    /// fixture's name and pairs that change it. Keys: `lo`, `hi` (written units), `delay`
    /// (ticks, at least [`LEAST_DELAY`]), `first`, `hold` (ticks), `second` (`none` or a
    /// role), `when` (a timing), `at` (ticks), `base` (a tactic's name).
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut setting = ReactSetting::default();
        let mut role: Option<Role> = None;
        let mut timing = Timing::After;
        let mut at: i16 = 0;
        let mut dance = DanceSetting::default();
        let mut dances = false;
        // The key both the croucher and the keep-out sweeper read, kept aside
        // until the whole text is read and then given to the one `on` names, wherever `on` stands.
        let mut switch_at: Option<&str> = None;
        let mut parts: Vec<&str> = Vec::new();
        for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
            match FIXTURES.iter().find(|(name, _)| *name == part) {
                Some((_, fixture)) => parts.extend(fixture.split(',')),
                None => parts.push(part),
            }
        }
        for part in parts {
            let (key, value) = part
                .split_once('=')
                .ok_or(format!("{part} isn't key=value or a fixture"))?;
            let number = |value: &str| {
                value
                    .parse::<i32>()
                    .map_err(|_| format!("{key}={value} isn't a number"))
            };
            match key {
                "lo" => setting.lo = number(value)? as u16,
                "hi" => setting.hi = number(value)? as u16,
                "delay" => setting.delay = number(value)?.clamp(0, u8::MAX as i32) as u8,
                "hold" => setting.hold = number(value)?.clamp(0, u8::MAX as i32) as u8,
                "at" => at = number(value)? as i16,
                "first" => {
                    setting.first = FirstAction::NAMED
                        .iter()
                        .find(|(name, _)| *name == value)
                        .ok_or(format!("{value} isn't a first action"))?
                        .1
                }
                "second" => {
                    role = match value {
                        "none" => None,
                        _ => Some(
                            Role::NAMED
                                .iter()
                                .find(|(name, _)| *name == value)
                                .ok_or(format!("{value} isn't a role"))?
                                .1,
                        ),
                    }
                }
                "when" => {
                    timing = Timing::NAMED
                        .iter()
                        .find(|(name, _)| *name == value)
                        .ok_or(format!("{value} isn't a timing"))?
                        .1
                }
                "base" if value == "dance" => {
                    // The dance plays instead; the base tactic underneath stays the striker, which
                    // then presses nothing.
                    dances = true;
                    setting.base = Tactic::Striker;
                }
                "base" => {
                    dances = false;
                    setting.base = Tactic::named()
                        .find(|tactic| tactic.name() == value && *tactic != Tactic::React)
                        .ok_or(format!("{value} isn't a base tactic"))?
                }
                "on" => {
                    setting.on = match value {
                        "jump" => Trigger::TakeOff,
                        "ground" => Trigger::GroundAttack,
                        "rise" => Trigger::Rise,
                        "keepout" => Trigger::KeepOut,
                        "crouch" => Trigger::Crouch,
                        _ => return Err(format!("on={value} is neither jump, ground, rise nor keepout")),
                    }
                }
                "reach" if value == "measured" => dance.reach = None,
                "reach" => dance.reach = Some(number(value)?.clamp(0, u16::MAX as i32) as u16),
                "inside" => dance.inside = number(value)?.clamp(0, u16::MAX as i32) as u16,
                "out" => dance.out = number(value)?.clamp(0, u16::MAX as i32) as u16,
                "dwell" => dance.dwell = number(value)?.clamp(0, u8::MAX as i32) as u8,
                "pause" => dance.pause = number(value)?.clamp(0, u8::MAX as i32) as u8,
                "entry" => {
                    setting.entry = match value {
                        "careful" => EntryKind::Careful,
                        "held" => EntryKind::Held,
                        _ => return Err(format!("entry={value} is neither careful nor held")),
                    }
                }
                "mash" => setting.mash = number(value)? != 0,
                "reversal" => setting.reversal = Some(number(value)?),
                "power" if value == "full" => setting.power_full = true,
                SHARED_SWITCH_KEY => switch_at = Some(value),
                other => {
                    // The keep-out sweeper's keys.
                    if !setting.crouch.read(other, value)? && !setting.keep.read(other, value)? {
                        return Err(format!("{other} isn't a key"));
                    }
                }
            }
        }
        if let Some(value) = switch_at {
            if setting.on == Trigger::KeepOut {
                setting.keep.read(SHARED_SWITCH_KEY, value)?;
            } else {
                setting.crouch.read(SHARED_SWITCH_KEY, value)?;
            }
        }
        // The keep-out sweeper may see as soon as KEEP_OUT_LEAST_DELAY.
        let least = if setting.on == Trigger::KeepOut {
            KEEP_OUT_LEAST_DELAY
        } else {
            LEAST_DELAY
        };
        if setting.delay < least || setting.delay > MOST_DELAY {
            return Err(format!(
                "a delay is {least} to {MOST_DELAY} ticks, not {}",
                setting.delay
            ));
        }
        if setting.lo > setting.hi {
            return Err("the band's low end is above its high end".to_string());
        }
        if role.is_some()
            && timing != Timing::After
            && timing.of_a_ground_attack() != (setting.on == Trigger::GroundAttack)
        {
            return Err(format!("when={} doesn't go with what it answers", timing.name()));
        }
        setting.dance = dances.then_some(dance);
        setting.second = role.map(|role| SecondAction { role, timing, at });
        Ok(setting)
    }

    /// Whether an answer holds nothing for no ticks and presses
    /// nothing: the dance alone, whose answers are only counted.
    pub fn answers_nothing(&self) -> bool {
        self.first == FirstAction::Remain && self.hold == 0 && self.second.is_none()
    }

    /// The setting as text that [`parse`](Self::parse) reads back.
    pub fn text(&self) -> String {
        let second = match self.second {
            None => "second=none".to_string(),
            Some(second) => format!(
                "second={},when={},at={}",
                second.role.name(),
                second.timing.name(),
                second.at
            ),
        };
        let base = match self.dance {
            None => self.base.name().to_string(),
            Some(dance) => format!(
                "dance,reach={},inside={},out={},dwell={},pause={}",
                dance.reach.map_or("measured".to_string(), |reach| reach.to_string()),
                dance.inside,
                dance.out,
                dance.dwell,
                dance.pause
            ),
        };
        // A setting that answers jumps reads as it did before the ground trigger was added.
        let on = match self.on {
            Trigger::TakeOff => "",
            Trigger::GroundAttack => ",on=ground",
            Trigger::Rise => ",on=rise",
            Trigger::KeepOut => ",on=keepout",
            Trigger::Crouch => ",on=crouch",
        };
        // Said only when set.
        let wake = format!(
            "{}{}{}",
            if self.mash { ",mash=1" } else { "" },
            self.reversal
                .map_or(String::new(), |state| format!(",reversal={state}")),
            if self.power_full { ",power=full" } else { "" }
        );
        // Said only when it plays it.
        let keep = if self.on == Trigger::KeepOut {
            self.keep.text()
        } else if self.on == Trigger::Crouch {
            self.crouch.text()
        } else {
            String::new()
        };
        // The entry, said only when it isn't the shared one.
        let entry = match self.entry {
            EntryKind::Careful => "",
            EntryKind::Held => ",entry=held",
        };
        format!(
            "lo={},hi={},delay={},first={},hold={},{second},base={base}{on}{entry}{wake}{keep}",
            self.lo,
            self.hi,
            self.delay,
            self.first.name(),
            self.hold,
        )
    }
}

/// What a body showed on one tick, as anyone watching could tell. Heights are upward.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct SeenBody {
    pub x: f64,
    pub height: f64,
    pub velocity_x: f64,
    /// Upward.
    pub rising: f64,
    pub air: bool,
    pub attack: bool,
    pub hit: bool,
    pub control: bool,
    pub state: i32,
    /// Crouching, as anyone sees a body crouch.
    pub crouch: bool,
}

impl SeenBody {
    pub fn of(player: &Player) -> Self {
        Self {
            x: player.position.x,
            height: -player.position.y,
            velocity_x: player.velocity.x,
            rising: -player.velocity.y,
            air: player.state_type() == StateType::Air,
            attack: player.move_type() == MoveType::Attack,
            hit: player.move_type() == MoveType::BeingHit,
            control: player.has_control(),
            state: player.state_number(),
            crouch: player.state_type() == StateType::Crouching,
        }
    }

    /// Off the ground by itself: in the air, neither attacking nor being hit.
    fn jumping(&self) -> bool {
        self.air && !self.attack && !self.hit
    }

    /// On the ground, free to go: neither attacking nor being hit.
    fn grounded_free(&self) -> bool {
        !self.air && !self.attack && !self.hit
    }
}

/// The other side as seen, late, and where its own player stood on each tick.
#[derive(Clone, Copy)]
pub struct ReactSight {
    seen: [SeenBody; SIGHT_KEPT],
    own_x: [f64; SIGHT_KEPT],
    /// Ticks kept since the round began.
    ticks: u32,
    delay: u8,
}

impl ReactSight {
    pub fn new(delay: u8) -> Self {
        Self {
            seen: [SeenBody::default(); SIGHT_KEPT],
            own_x: [0.0; SIGHT_KEPT],
            ticks: 0,
            delay: delay.clamp(LEAST_DELAY, MOST_DELAY),
        }
    }

    /// Keeps what the other side shows on this tick, and where its own player stands.
    pub fn keep(&mut self, other: SeenBody, own_x: f64) {
        let place = self.ticks as usize % SIGHT_KEPT;
        self.seen[place] = other;
        self.own_x[place] = own_x;
        self.ticks += 1;
    }

    /// What was kept `back` ticks before the sight's lateness, with where its own player stood
    /// then: nothing before that much was kept. The newest kept is the current tick's, so a
    /// sight `delay` late reads the tick kept `delay` keeps before it.
    pub fn late(&self, back: u32) -> Option<(SeenBody, f64)> {
        let ago = self.delay as u32 + back;
        if self.ticks <= ago {
            return None;
        }
        let place = (self.ticks - 1 - ago) as usize % SIGHT_KEPT;
        Some((self.seen[place], self.own_x[place]))
    }

    /// The gap between the axes, in game units, at a take-off seen on this tick: nothing when
    /// none is. A take-off is the other side in the air by itself where, the tick before, it
    /// was on the ground, free.
    pub fn take_off(&self) -> Option<f64> {
        let ((now, own_x), (before, _)) = (self.late(0)?, self.late(1)?);
        (now.jumping() && before.grounded_free()).then(|| (now.x - own_x).abs())
    }

    /// Whether a take-off seen on this tick is inside the band from `lo` to `hi` game units.
    pub fn triggered(&self, lo: f64, hi: f64) -> bool {
        self.take_off().is_some_and(|gap| gap >= lo && gap <= hi)
    }

    /// The gap between the axes, in game units, at the beginning of
    /// an attack on the ground seen on this tick: nothing when none is. That is the other side
    /// attacking on the ground, not being hit, where the tick before it was neither attacking
    /// nor being hit.
    pub fn ground_onset(&self) -> Option<f64> {
        let ((now, own_x), (before, _)) = (self.late(0)?, self.late(1)?);
        let begins = now.attack && !now.air && !now.hit && !before.attack && !before.hit;
        begins.then(|| (now.x - own_x).abs())
    }

    /// Whether what `trigger` answers was seen on this tick inside the band.
    pub fn triggered_by(&self, trigger: Trigger, lo: f64, hi: f64) -> bool {
        match trigger {
            Trigger::TakeOff => self.triggered(lo, hi),
            Trigger::GroundAttack => self.ground_onset().is_some_and(|gap| gap >= lo && gap <= hi),
            Trigger::Rise | Trigger::KeepOut | Trigger::Crouch => false,
        }
    }
}

/// The moves of each role, picked once from the character's catalog.
#[derive(Clone, Copy, Default)]
struct RolePicks {
    digest: u64,
    picked: bool,
    air: Option<PickedMove>,
    standing: Option<PickedMove>,
    low: Option<PickedMove>,
    throw: Option<PickedMove>,
    /// The far role's move.
    far: Option<PickedMove>,
    /// The anti-air roles' moves, and whether each reaches only as high as its player's head.
    anti: Option<PickedMove>,
    anti_unguardable: Option<PickedMove>,
    anti_below_head: bool,
    anti_unguardable_below_head: bool,
}

impl RolePicks {
    /// The moves of each role in `catalog`, for a player whose head is `head` game units above the floor.
    fn of(catalog: &MoveCatalog, head: f64) -> Self {
        let quickest = |stance: Stance, kind: AttackKind| {
            let mut best: Option<((i32, i32, i32, u16), PickedMove)> = None;
            for (index, profile) in catalog.moves().iter().enumerate() {
                let Some(attack) = catalog.attack_of(profile) else {
                    continue;
                };
                let wanted = profile.stance == stance
                    && attack.kind == kind
                    && profile.power_cost == 0
                    && profile.role.attacks()
                    && starts_from_control(catalog, profile);
                if !wanted {
                    continue;
                }
                let rank = (attack.startup, attack.damage, -attack.reach.front, index as u16);
                let picked = PickedMove {
                    index: index as u16,
                    reach: attack.reach.front,
                    power_cost: 0,
                };
                if best.is_none_or(|(best_rank, _)| rank < best_rank) {
                    best = Some((rank, picked));
                }
            }
            best.map(|(_, picked)| picked)
        };
        Self {
            digest: catalog.digest(),
            picked: true,
            air: quickest(Stance::Air, AttackKind::Strike),
            standing: quickest(Stance::Standing, AttackKind::Strike),
            low: heaviest_trip(catalog, true).or_else(|| heaviest_crouching(catalog)),
            throw: quickest(Stance::Standing, AttackKind::Throw),
            far: farthest_ground_strike(catalog, false),
            anti: anti_air(catalog, head, false).0,
            anti_unguardable: anti_air(catalog, head, true).0,
            anti_below_head: anti_air(catalog, head, false).1,
            anti_unguardable_below_head: anti_air(catalog, head, true).1,
        }
    }

    fn of_role(&self, role: Role) -> Option<PickedMove> {
        match role {
            Role::Air => self.air,
            Role::Standing => self.standing,
            Role::Low => self.low,
            Role::Throw => self.throw,
            Role::Far => self.far,
            Role::Anti => self.anti,
            Role::AntiUnguardable => self.anti_unguardable,
            Role::Reversal => None,
        }
    }
}

/// The anti-air of `catalog`: among its strikes made standing or crouching, from control at
/// no cost, that hit bodies in the air (with `unguardable`, only those that can't be guarded in the air), one whose
/// box on its first active tick reaches above its player's head (`head`, game units above the floor): the quickest,
/// then the one reaching higher, then the first in the catalog. With none above the head, the one reaching highest,
/// and `true` beside it to say so.
fn anti_air(catalog: &MoveCatalog, head: f64, unguardable: bool) -> (Option<PickedMove>, bool) {
    let mut above: Option<((i32, i32, u16), PickedMove)> = None;
    let mut highest: Option<((i32, i32), PickedMove)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        let wanted = matches!(profile.stance, Stance::Standing | Stance::Crouching)
            && attack.kind == AttackKind::Strike
            && profile.power_cost == 0
            && profile.role.attacks()
            && starts_from_control(catalog, profile)
            && attack.hits.air
            && (!unguardable || !attack.guarded_by.air);
        if !wanted {
            continue;
        }
        // The box's top, as a height above the floor (up is negative in the catalog).
        let top = -attack.reach.top;
        let picked = PickedMove {
            index: index as u16,
            reach: attack.reach.front,
            power_cost: 0,
        };
        if top as f64 > head {
            let rank = (attack.startup, -top, index as u16);
            if above.is_none_or(|(best, _)| rank < best) {
                above = Some((rank, picked));
            }
        }
        let rank = (top, -(index as i32));
        if highest.is_none_or(|(best, _)| rank > best) {
            highest = Some((rank, picked));
        }
    }
    match above {
        Some((_, picked)) => (Some(picked), false),
        None => (highest.map(|(_, picked)| picked), highest.is_some()),
    }
}

/// A body in the air as last seen: its axis, its feet's height above the floor, its speed
/// across (world) and upward, and how fast its character falls (game units a tick each tick).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenArc {
    pub x: f64,
    pub height: f64,
    pub velocity_x: f64,
    pub rising: f64,
    pub fall: f64,
}

/// An attack's box on its first active tick (its catalog extent, for a player facing right:
/// forward positive, up negative), placed at its player's axis `x` and facing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedBox {
    pub x: f64,
    pub facing_right: bool,
    pub extent: Extent,
}

impl PlacedBox {
    /// Whether a body as wide as `half` on each side of its axis at `x`, its feet `height` above the floor and `tall`
    /// high, overlaps the box.
    pub fn meets(&self, x: f64, height: f64, half: f64, tall: f64) -> bool {
        let (back, front) = (self.extent.back as f64, self.extent.front as f64);
        let (left, right) = if self.facing_right {
            (self.x + back, self.x + front)
        } else {
            (self.x - front, self.x - back)
        };
        let (low, high) = (-(self.extent.bottom as f64), -(self.extent.top as f64));
        x + half >= left && x - half <= right && height <= high && height + tall >= low
    }
}

/// In how many ticks from now a body seen `ago` ticks ago on `arc`, carried on as a falling
/// body goes, first overlaps `placed`: nothing when it lands first or isn't there within [`FORECAST_MOST`] ticks.
pub fn first_meeting(arc: SeenArc, ago: u32, placed: PlacedBox, half: f64, tall: f64) -> Option<u32> {
    for ahead in 0..=FORECAST_MOST {
        let ticks = (ago + ahead) as f64;
        let height = arc.height + arc.rising * ticks - arc.fall * ticks * (ticks - 1.0) / 2.0;
        if height < 0.0 {
            return None;
        }
        let x = arc.x + arc.velocity_x * ticks;
        if placed.meets(x, height, half, tall) {
            return Some(ahead);
        }
    }
    None
}

/// What its player held on the ticks an answer ran, as a recipe that follows them reads
/// them: the last directions held (as its player faced), for how many ticks nothing has been held since, and whether
/// any button was down on the last tick. Not known while the base tactic plays.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct HeldHistory {
    pub known: bool,
    pub directions: ButtonSet,
    pub quiet_ticks: u8,
    pub buttons_up: bool,
}

/// The four directions.
const DIRECTIONS: [PlayerButton; 4] = [
    PlayerButton::Up,
    PlayerButton::Down,
    PlayerButton::Left,
    PlayerButton::Right,
];

impl HeldHistory {
    /// What was held on this tick, by a player facing left or not.
    pub fn note(&mut self, held: ButtonSet, facing_left: bool) {
        let directions = held.only(&DIRECTIONS);
        if directions.is_empty() {
            self.quiet_ticks = self.quiet_ticks.saturating_add(1);
        } else {
            self.directions = directions.relative_to_facing(facing_left);
            self.quiet_ticks = 0;
        }
        self.buttons_up = directions == held;
        self.known = true;
    }

    /// Nothing known of what was held.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// How many ticks of nothing held `profile`'s recipe needs first, after this: what the commands' own reading of
    /// the recipe after exactly these directions asks for, less what was had; none when it follows them straight on;
    /// a tick to let go of a button still down. Down held into a move made crouching is its stance. Not known, or
    /// other directions held into a move made crouching (its stance keeps down held where the reading has nothing):
    /// as the shared entry waits.
    pub fn quiet_needed(&self, catalog: &MoveCatalog, profile: &MoveProfile) -> u8 {
        let careful = profile.most_careful_lead_in().quiet_ticks.max(LEAST_QUIET_TICKS);
        if !self.known {
            return careful;
        }
        let let_go = (!self.buttons_up) as u8;
        let crouching = profile.stance == Stance::Crouching;
        let directions = if crouching {
            self.directions.difference(ButtonSet::EMPTY.with(PlayerButton::Down))
        } else {
            self.directions
        };
        if directions.is_empty() {
            return let_go;
        }
        if crouching {
            return careful;
        }
        let recipe = InputRecipe {
            frames: catalog.frames_of(profile).to_vec(),
        };
        let lead_in = catalog.commands().lead_in(&recipe, directions);
        quiet_after(lead_in, self.quiet_ticks, let_go)
    }
}

/// The ticks of nothing held still needed before a recipe that follows directions as
/// `lead_in` says, `had` such ticks after them already, and `let_go` ticks to let go of a button: none when it follows
/// straight on and none were had.
pub fn quiet_after(lead_in: mugen_commands::LeadIn, had: u8, let_go: u8) -> u8 {
    let need = if had == 0 && lead_in.straight_on {
        0
    } else {
        lead_in.quiet_ticks.saturating_sub(had)
    };
    need.max(let_go)
}

/// Where the held entry is; as the shared entry's steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum HeldStep {
    #[default]
    Idle,
    Stance {
        ticks_left: u8,
    },
    LettingGo {
        ticks_left: u8,
    },
    Pressing {
        frame: u16,
        ticks_left: u16,
    },
    Holding {
        ticks_left: u8,
    },
    Running {
        ticks_left: u16,
    },
}

/// A catalog move entered with a person's buttons as the shared entry enters it (get into
/// its stance, let go, hold each of its recipe's frames, keep the last held a moment, wait for control), letting go
/// only for as long as [`HeldHistory::quiet_needed`] says. It never sets a state.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HeldEntry {
    index: u16,
    step: HeldStep,
}

impl HeldEntry {
    /// Whether its buttons have all gone in.
    pub fn has_pressed(&self) -> bool {
        matches!(self.step, HeldStep::Holding { .. } | HeldStep::Running { .. })
    }

    pub fn start(&mut self, index: u16) {
        self.index = index;
        self.step = HeldStep::Stance {
            ticks_left: MOST_STANCE_TICKS,
        };
    }

    /// One tick on: what `me` holds, as the screen has left and right, after what `held` says was held. `None` when
    /// nothing is being entered, or it is over: when control is back, or `me` was hit out of it.
    pub fn step(&mut self, me: &Player, catalog: &MoveCatalog, held: &HeldHistory) -> Option<ButtonSet> {
        let profile = catalog.moves().get(self.index as usize)?;
        let frames = catalog.frames_of(profile);
        if self.step == HeldStep::Idle || me.move_type() == MoveType::BeingHit {
            self.step = HeldStep::Idle;
            return None;
        }
        if frames.is_empty() {
            self.step = HeldStep::Idle;
            return None;
        }
        let state_type = me.state_type();
        let in_the_air = state_type == StateType::Air;
        let stance_held = match profile.stance {
            Stance::Crouching => ButtonSet::EMPTY.with(PlayerButton::Down),
            Stance::Standing | Stance::Air => ButtonSet::EMPTY,
        };
        let faced = |buttons: ButtonSet| buttons.relative_to_facing(me.facing.is_left());
        if let HeldStep::Stance { ticks_left } = self.step {
            let (ready, holds) = match profile.stance {
                Stance::Standing => (!in_the_air, ButtonSet::EMPTY),
                Stance::Crouching => (state_type == StateType::Crouching, stance_held),
                Stance::Air if in_the_air => (true, ButtonSet::EMPTY),
                Stance::Air => (false, ButtonSet::EMPTY.with(PlayerButton::Up)),
            };
            if !ready && ticks_left > 0 {
                self.step = HeldStep::Stance {
                    ticks_left: ticks_left - 1,
                };
                return Some(holds);
            }
            self.step = HeldStep::LettingGo {
                ticks_left: held.quiet_needed(catalog, profile),
            };
        }
        if let HeldStep::LettingGo { ticks_left } = self.step {
            if ticks_left > 0 {
                self.step = HeldStep::LettingGo {
                    ticks_left: ticks_left - 1,
                };
                return Some(stance_held);
            }
            self.step = HeldStep::Pressing {
                frame: 0,
                ticks_left: frames[0].ticks.max(1),
            };
        }
        match self.step {
            HeldStep::Pressing { frame, ticks_left } => {
                let now = frames[frame as usize];
                let last = frame as usize + 1 == frames.len();
                self.step = if last {
                    HeldStep::Holding {
                        ticks_left: HOLD_LAST_TICKS,
                    }
                } else if ticks_left > 1 {
                    HeldStep::Pressing {
                        frame,
                        ticks_left: ticks_left - 1,
                    }
                } else {
                    HeldStep::Pressing {
                        frame: frame + 1,
                        ticks_left: frames[frame as usize + 1].ticks.max(1),
                    }
                };
                Some(faced(now.held))
            }
            HeldStep::Holding { ticks_left } => {
                if ticks_left == 0 || me.state_number() == profile.state {
                    self.step = HeldStep::Running {
                        ticks_left: MOST_RUNNING_TICKS,
                    };
                    return Some(ButtonSet::EMPTY);
                }
                self.step = HeldStep::Holding {
                    ticks_left: ticks_left - 1,
                };
                Some(faced(frames[frames.len() - 1].held))
            }
            HeldStep::Running { ticks_left } => {
                if me.has_control() || ticks_left == 0 {
                    self.step = HeldStep::Idle;
                    return None;
                }
                self.step = HeldStep::Running {
                    ticks_left: ticks_left - 1,
                };
                Some(ButtonSet::EMPTY)
            }
            HeldStep::Idle | HeldStep::Stance { .. } | HeldStep::LettingGo { .. } => None,
        }
    }
}

/// The strike made on the ground, standing or crouching, from
/// control at no cost, that reaches farthest, the quicker of two that reach as far; with
/// `normal_only`, only a normal attack of a poke's, a heavy's, a low's or an overhead's role:
/// the longest poke, which says where the other side's reach is.
fn farthest_ground_strike(catalog: &MoveCatalog, normal_only: bool) -> Option<PickedMove> {
    let mut best: Option<((i32, i32, i32), PickedMove)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        let normal = attack.level == mugen_characters::AttackLevel::Normal
            && matches!(
                profile.role,
                mugen_characters::MoveRole::Poke
                    | mugen_characters::MoveRole::Heavy
                    | mugen_characters::MoveRole::Low
                    | mugen_characters::MoveRole::Overhead
            );
        let wanted = profile.stance != Stance::Air
            && attack.kind == AttackKind::Strike
            && profile.power_cost == 0
            && profile.role.attacks()
            && starts_from_control(catalog, profile)
            && (normal || !normal_only);
        if !wanted {
            continue;
        }
        let rank = (attack.reach.front, -attack.startup, -(index as i32));
        let picked = PickedMove {
            index: index as u16,
            reach: attack.reach.front,
            power_cost: 0,
        };
        if best.is_none_or(|(best_rank, _)| rank > best_rank) {
            best = Some((rank, picked));
        }
    }
    best.map(|(_, picked)| picked)
}

/// What is known of the other side's character, picked once from its
/// catalog: how far its longest poke reaches from its axis, in game units.
#[derive(Clone, Copy, Default)]
struct TheirPicks {
    digest: u64,
    picked: bool,
    poke_reach: Option<i32>,
}

impl TheirPicks {
    fn of(catalog: &MoveCatalog) -> Self {
        Self {
            digest: catalog.digest(),
            picked: true,
            poke_reach: farthest_ground_strike(catalog, true).map(|picked| picked.reach),
        }
    }
}

/// An attack's length as its character's catalog has it, in ticks
/// from entering its state: until it first hits, how long it hits for, and until it is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AttackLength {
    pub startup: i32,
    pub active: i32,
    pub duration: i32,
}

impl AttackLength {
    fn of(catalog: &MoveCatalog, state: i32) -> Option<Self> {
        catalog.attack_in_state(state).map(|attack| Self {
            startup: attack.startup,
            active: attack.active,
            duration: attack.duration,
        })
    }

    /// The tick its recovery begins and the tick it is over, for one that began on `onset`.
    fn recovery_from(self, onset: f64) -> (f64, f64) {
        (
            onset + (self.startup + self.active) as f64,
            onset + self.duration.max(self.startup + self.active) as f64,
        )
    }
}

/// The tick a punish's first buttons go in, for an attack on the
/// ground that began on `onset` (in the sight's ticks, put back by the delay) and lasts
/// `length`, `timing` and `at` as the setting says, the punish's own move taking `lead` ticks
/// from its first buttons to its first hit. `None` for a timing that isn't of a ground attack.
pub fn punish_press(onset: f64, length: AttackLength, timing: Timing, at: i16, lead: i32) -> Option<f64> {
    let (recovery, over) = length.recovery_from(onset);
    let moment = match timing {
        Timing::Early => recovery - lead as f64,
        Timing::Recovery => recovery,
        Timing::Late => recovery + (over - recovery) / 2.0,
        _ => return None,
    };
    Some(moment + at as f64)
}

/// The heaviest strike made crouching, from control, at no cost: what a character that has
/// nothing that must be guarded low crouches and presses.
fn heaviest_crouching(catalog: &MoveCatalog) -> Option<PickedMove> {
    let mut best: Option<((i32, i32), PickedMove)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        let wanted = profile.stance == Stance::Crouching
            && attack.kind == AttackKind::Strike
            && profile.power_cost == 0
            && starts_from_control(catalog, profile);
        if !wanted {
            continue;
        }
        let rank = (attack.damage, -(index as i32));
        let picked = PickedMove {
            index: index as u16,
            reach: attack.reach.front,
            power_cost: 0,
        };
        if best.is_none_or(|(best_rank, _)| rank > best_rank) {
            best = Some((rank, picked));
        }
    }
    best.map(|(_, picked)| picked)
}

/// Where the second action of an answer is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Second {
    /// There is none, or it is over.
    #[default]
    Done,
    /// Waiting for its moment.
    Waiting,
    /// Its recipe is going in.
    Entering,
    /// Walking in until the punish reaches, or the attack it punishes
    /// is known to be over.
    Approaching,
}

/// An answer under way.
#[derive(Clone, Copy, Default)]
struct Answer {
    /// The tick of the sight it began on, and for how many ticks it has gone on.
    began: u32,
    ticks: u32,
    /// Where its player stood as it began, and which way was toward the other side then.
    from_x: f64,
    toward_right: bool,
    first_done: bool,
    airborne: bool,
    second: Second,
    /// When the other side was seen at the top of its flight, how high it got, and the tick its
    /// landing is reckoned for, in the sight's ticks.
    seen_top: Option<u32>,
    seen_falling_half: Option<u32>,
    apex: f64,
    landing: Option<f64>,
    /// The move of the second action.
    picked: Option<PickedMove>,
    came_out: bool,
    /// For an answer to an attack on the ground: the tick it was seen
    /// to begin, put back by the delay (the sight's ticks); its length, by the other side's
    /// catalog; the attack's place among those followed; when the punish's first buttons are due
    /// and when the attack is known to be over.
    onset: f64,
    length: Option<AttackLength>,
    episode: Option<u32>,
    press_at: Option<f64>,
    over_at: Option<f64>,
    /// Whether its player was guarding, or being hit, on some tick of the hold.
    guarded_in_hold: bool,
    hit_in_hold: bool,
    /// The farthest its player went toward (positive) and away from the other side.
    farthest_toward: f64,
    farthest_away: f64,
    /// The sight's tick its player was first seen off the ground in this answer, and whether
    /// an anti-air's press was late (its moment past when the forecast first met).
    airborne_at: Option<u32>,
    late: bool,
    /// The state its player was in as the second action's recipe began (an attack already under way isn't its).
    state_at_press: Option<i32>,
}

/// One flight of the other side, followed from the fight as it is.
#[derive(Clone, Copy, Default)]
struct Flight {
    open: bool,
    /// Whether the other side was to the right of its player at the take-off.
    right_of: bool,
    air_attack: bool,
    touched: bool,
    struck_aloft: bool,
    landed_at: Option<u32>,
    crossed: bool,
    swept: bool,
    answered: bool,
    /// The first touch on its player (1 a hit, 2 a guarded hit); whether its player crouched
    /// on the tick the air attack began; an anti-air of its player's out in this flight: its state, the fight tick it
    /// came out, its box and active ticks, whether the jumper's body overlapped the box on an active tick, the
    /// interception (tick, rising), the jumper guarding it in the air, the last hit begun on its player, a trade.
    first_touch: u8,
    crouched_at_attack: Option<bool>,
    aa_state: Option<i32>,
    aa_out: Option<u32>,
    aa_box: Option<Extent>,
    aa_active: (u32, u32),
    aa_in_reach: bool,
    intercept: Option<(u32, bool)>,
    guarded_aloft: bool,
    hit_began: Option<u32>,
    trade: bool,
}

/// Counts of the other side's flights, all of them or those answered.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FlightCounts {
    pub flights: u32,
    /// It began an attack in the air.
    pub air_attacks: u32,
    /// Its player was hit or guarded during the flight.
    pub touched: u32,
    /// It attacked in the air and nothing of it touched, and it wasn't struck first.
    pub missed: u32,
    /// It was hit in the air by its player.
    pub struck_aloft: u32,
    /// It was hit by its player within [`LANDING_WINDOW`] ticks of landing.
    pub landings_punished: u32,
    /// It came down on the other side of its player.
    pub crossed_under: u32,
}

impl FlightCounts {
    fn add(&mut self, flight: &Flight) {
        self.flights += 1;
        self.air_attacks += flight.air_attack as u32;
        self.touched += flight.touched as u32;
        self.missed += (flight.air_attack && !flight.touched && !flight.struck_aloft) as u32;
        self.struck_aloft += flight.struck_aloft as u32;
        self.landings_punished += flight.swept as u32;
        self.crossed_under += flight.crossed as u32;
    }

    fn text(&self, prefix: &str) -> String {
        format!(
            "{prefix}flights {} {prefix}air_attacks {} {prefix}touched {} {prefix}missed {} {prefix}struck_aloft {} {prefix}swept {} {prefix}crossed {}",
            self.flights, self.air_attacks, self.touched, self.missed, self.struck_aloft, self.landings_punished, self.crossed_under
        )
    }
}

/// What came of a match's answers: coverage first.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ReactTally {
    /// Take-offs seen inside the band while the round was fought.
    pub opportunities: u32,
    /// Of them, those not answered because an answer was under way, or its player was being
    /// hit, or in the air.
    pub busy: u32,
    pub being_hit: u32,
    pub in_the_air: u32,
    /// Answers begun.
    pub attempted: u32,
    /// Answers whose first action was carried out: the walk carried its player, the crouch
    /// was seen, the jump left the ground, the stand or guard had control on the ground.
    pub first_held: u32,
    /// Second actions whose moment came, those with no move of their role (or a throw not
    /// close), those pressed, and those whose move came out.
    pub second_due: u32,
    pub second_unavailable: u32,
    pub second_pressed: u32,
    pub second_out: u32,
    /// Its player's farthest walk toward and away during the answers, summed, in game units.
    pub moved_toward: i64,
    pub moved_away: i64,
    pub answered: FlightCounts,
    pub all: FlightCounts,
    /// Every attack the other side began on the ground, what came of
    /// it; the answers to them, followed through; and the dance.
    pub ground: GroundCounts,
    pub answers: GroundAnswers,
    pub dance: DanceCounts,
    /// The anti-air's and the crouch-under's counts, and the ticks from leaving the ground
    /// to an air attack's state, summed over those that came out.
    pub anti: AntiAirCounts,
    pub crouch: CrouchCounts,
    pub air_attack_ticks: u32,
    pub air_attacks_out: u32,
}

/// What came of the anti-air. Due, unavailable, pressed and out are the second action's
/// own counts; these are its own.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct AntiAirCounts {
    /// The jumper landed while the forecast never put it in reach: not pressed.
    pub no_reach: u32,
    /// Pressed with its moment already past when the forecast first met.
    pub late: u32,
    /// Its role's move reaches only as high as its player's head (once a match).
    pub below_head: u32,
    /// Out as another attack its buttons made, not its move's own state.
    pub other_state: u32,
    /// Flights that had one out, and what came of it.
    pub resolved: u32,
    pub intercept_up: u32,
    pub intercept_down: u32,
    pub trade: u32,
    pub guarded_aloft: u32,
    /// Neither: its player was hit by the jumper after it came out.
    pub beaten: u32,
    pub whiff_out_of_reach: u32,
    pub whiff_in_reach: u32,
    /// Of the interceptions and of the whiffs, those of a jump with no air attack.
    pub intercept_empty: u32,
    pub whiff_empty: u32,
}

impl AntiAirCounts {
    fn add(&mut self, flight: &Flight) {
        if flight.aa_out.is_none() {
            return;
        }
        self.resolved += 1;
        let empty = !flight.air_attack;
        match flight.intercept {
            Some((_, rising)) => {
                if rising {
                    self.intercept_up += 1;
                } else {
                    self.intercept_down += 1;
                }
                self.trade += flight.trade as u32;
                self.intercept_empty += empty as u32;
            }
            None if flight.guarded_aloft => self.guarded_aloft += 1,
            None if flight.hit_began.zip(flight.aa_out).is_some_and(|(hit, out)| hit >= out) => self.beaten += 1,
            None => {
                if flight.aa_in_reach {
                    self.whiff_in_reach += 1;
                } else {
                    self.whiff_out_of_reach += 1;
                }
                self.whiff_empty += empty as u32;
            }
        }
    }

    fn text(&self) -> String {
        format!(
            "aa_no_reach {} aa_late {} aa_below_head {} aa_other_state {} aa_resolved {} aa_intercept_up {} aa_intercept_down {} aa_trade {} aa_guarded_aloft {} aa_beaten {} aa_whiff_out_of_reach {} aa_whiff_in_reach {} aa_intercept_empty {} aa_whiff_empty {}",
            self.no_reach, self.late, self.below_head, self.other_state, self.resolved, self.intercept_up, self.intercept_down, self.trade,
            self.guarded_aloft, self.beaten, self.whiff_out_of_reach, self.whiff_in_reach, self.intercept_empty, self.whiff_empty
        )
    }
}

/// Answered flights in which the jumper attacked in the air, by what came of the attack:
/// its player hit, guarded, the jumper hit by its player before touching (interrupted), or nothing of those (the air
/// attack missed); all of them, and those during which its player crouched as the attack began.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CrouchCounts {
    pub air_attacks: u32,
    pub crouched: u32,
    pub hit: u32,
    pub guarded: u32,
    pub interrupted: u32,
    pub missed: u32,
    pub crouched_hit: u32,
    pub crouched_guarded: u32,
    pub crouched_interrupted: u32,
    pub crouched_missed: u32,
}

impl CrouchCounts {
    fn add(&mut self, flight: &Flight) {
        if !flight.air_attack {
            return;
        }
        let crouched = flight.crouched_at_attack == Some(true);
        self.air_attacks += 1;
        self.crouched += crouched as u32;
        let (all, when_crouched) = match (flight.first_touch, flight.struck_aloft) {
            (1, _) => (&mut self.hit, 0),
            (2, _) => (&mut self.guarded, 1),
            (_, true) => (&mut self.interrupted, 2),
            _ => (&mut self.missed, 3),
        };
        *all += 1;
        if crouched {
            *[
                &mut self.crouched_hit,
                &mut self.crouched_guarded,
                &mut self.crouched_interrupted,
                &mut self.crouched_missed,
            ][when_crouched] += 1;
        }
    }

    fn text(&self) -> String {
        format!(
            "cu_air_attacks {} cu_crouched {} cu_hit {} cu_guarded {} cu_interrupted {} cu_missed {} cu_crouched_hit {} cu_crouched_guarded {} cu_crouched_interrupted {} cu_crouched_missed {}",
            self.air_attacks, self.crouched, self.hit, self.guarded, self.interrupted, self.missed, self.crouched_hit,
            self.crouched_guarded, self.crouched_interrupted, self.crouched_missed
        )
    }
}

/// What came of every attack the other side began on the ground while
/// the round was fought, from the fight as it is.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GroundCounts {
    pub begun: u32,
    /// Its state isn't an attack its catalog times.
    pub untimed: u32,
    /// It hit its player, or its player guarded it (and it didn't hit).
    pub hit_me: u32,
    pub guarded: u32,
    /// Its player hit it before it could first hit.
    pub stuffed: u32,
    /// It touched nothing: neither hit nor guarded, nor stuffed.
    pub whiffed: u32,
    /// Of those, the ones too short for its player to punish once seen: over before the delay,
    /// the quiet ticks of the punish's recipe and the punish's own lead to its first hit.
    pub whiffed_too_short_for_sight: u32,
    /// Its player hit it while it was still attacking, after a whiff or after guarding it.
    pub punished_after_whiff: u32,
    pub punished_after_block: u32,
    /// Its player's body and its overlapped, or they changed sides, while it attacked.
    pub overlapped_or_crossed: u32,
    /// Its recovery by its catalog: under 10 ticks, 10 to 19, 20 to 29, 30 or more.
    pub recovery_bands: [u32; 4],
    /// Whiffed ones whose recovery is 20 ticks or more, and of them those punished.
    pub long_whiffed: u32,
    pub long_punished_after_whiff: u32,
}

/// The answers to attacks on the ground, each followed through its
/// whole sequence: the attack seen, a walk back made in time, the attack touching nothing, the
/// punish coming out, and the punish hitting while the attack still lasted, or not.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GroundAnswers {
    pub answered: u32,
    /// Its player had walked back at least 8 written units, from 10 ticks before the attack began
    /// to the tick it could first hit; and was out of its reach on that tick.
    pub retreat_in_time: u32,
    pub out_of_reach_at_first_hit: u32,
    /// A walk back held for the whole hold that carried its player less than 2 written units: an
    /// edge behind it.
    pub retreat_stopped: u32,
    /// A walk back that didn't carry its player because holding back while the attack came
    /// was taken as a guard.
    pub retreat_guarded: u32,
    pub whiffed: u32,
    pub whiffed_after_retreat: u32,
    /// Whiffed and long enough to be punished once seen (see [`GroundCounts`]).
    pub whiffed_punishable: u32,
    pub punish_out: u32,
    pub punish_out_after_whiff: u32,
    pub punish_out_after_punishable_whiff: u32,
    /// The punish came out after a whiff and hit while the attack still lasted, or the attack
    /// was over first (or something else hit it first).
    pub connected_after_whiff: u32,
    pub missed_opening_over: u32,
    /// Guarded (and not hit), the punish out after it, and hitting.
    pub blocked: u32,
    pub punish_out_after_block: u32,
    pub connected_after_block: u32,
    pub hit_me: u32,
    pub stuffed: u32,
    /// No length in the other side's catalog to reckon the punish from: none pressed.
    pub untimed: u32,
    /// The punish was due before the attack was even seen: pressed as soon as it could be.
    pub late_by_sight: u32,
    /// When the punish's buttons began, its first hit was already reckoned after the attack's
    /// end: the delay and the punish's own lead leave nothing to punish (pressed all the same).
    pub unpunishable_by_timing: u32,
    /// Walked in for the punish's reach until the attack was reckoned over: not pressed.
    pub out_of_reach: u32,
    pub overlapped_or_crossed: u32,
    /// The round ended while the attack was still going.
    pub unresolved: u32,
}

/// The dance's steps.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct DanceCounts {
    /// Steps inside the other side's reach, walks back begun, and walks back an edge stopped.
    pub steps_in: u32,
    pub withdrawals: u32,
    pub withdrawals_stopped: u32,
}

impl GroundCounts {
    fn text(&self) -> String {
        format!(
            "g_begun {} g_untimed {} g_hit_me {} g_guarded {} g_stuffed {} g_whiffed {} g_whiffed_too_short {} g_punished_after_whiff {} g_punished_after_block {} g_overlap {} g_recovery_lt10 {} g_recovery_10_19 {} g_recovery_20_29 {} g_recovery_ge30 {} g_long_whiffed {} g_long_punished {}",
            self.begun, self.untimed, self.hit_me, self.guarded, self.stuffed, self.whiffed, self.whiffed_too_short_for_sight,
            self.punished_after_whiff, self.punished_after_block, self.overlapped_or_crossed, self.recovery_bands[0],
            self.recovery_bands[1], self.recovery_bands[2], self.recovery_bands[3], self.long_whiffed, self.long_punished_after_whiff
        )
    }
}

impl GroundAnswers {
    fn text(&self) -> String {
        format!(
            "s_answered {} s_retreat_in_time {} s_out_of_reach_at_first_hit {} s_retreat_stopped {} s_retreat_guarded {} s_whiffed {} s_whiffed_after_retreat {} s_whiffed_punishable {} s_punish_out {} s_punish_out_after_whiff {} s_punish_out_after_punishable_whiff {} s_connected_after_whiff {} s_missed_opening_over {} s_blocked {} s_punish_out_after_block {} s_connected_after_block {} s_hit_me {} s_stuffed {} s_untimed {} s_late_by_sight {} s_unpunishable_by_timing {} s_out_of_reach {} s_overlap {} s_unresolved {}",
            self.answered, self.retreat_in_time, self.out_of_reach_at_first_hit, self.retreat_stopped, self.retreat_guarded, self.whiffed,
            self.whiffed_after_retreat, self.whiffed_punishable, self.punish_out, self.punish_out_after_whiff,
            self.punish_out_after_punishable_whiff, self.connected_after_whiff, self.missed_opening_over, self.blocked,
            self.punish_out_after_block, self.connected_after_block, self.hit_me, self.stuffed, self.untimed, self.late_by_sight,
            self.unpunishable_by_timing, self.out_of_reach, self.overlapped_or_crossed, self.unresolved
        )
    }
}

/// An attack of the other side on the ground, followed from the fight
/// as it is from the tick it began (fight ticks of the round), and what an answer to it did.
#[derive(Clone, Copy, Default)]
struct Episode {
    seq: u32,
    used: bool,
    onset: u32,
    length: Option<AttackLength>,
    /// Where it hits from its player's axis, by its catalog.
    reach: i32,
    right_of: bool,
    /// Where its player stood [`RETREAT_LOOKBACK`] ticks before it began.
    from_x: f64,
    hit_me: bool,
    guarded: bool,
    stuffed: bool,
    struck: Option<u32>,
    closed: Option<u32>,
    first_hit_seen: bool,
    retreat_in_time: bool,
    out_of_reach_at_first_hit: bool,
    overlapped: bool,
    too_short_for_sight: bool,
    answered: bool,
    answer_open: bool,
    retreat_stopped: bool,
    retreat_guarded: bool,
    punish_out: Option<u32>,
    untimed: bool,
    late_by_sight: bool,
    unpunishable_by_timing: bool,
    out_of_reach: bool,
    finalized: bool,
}

/// The other side's attacks on the ground being followed.
#[derive(Clone, Copy, Default)]
struct GroundWatch {
    episodes: [Episode; EPISODES_KEPT],
    next: u32,
    open: Option<u32>,
    before: SeenBody,
    own_x: [f64; RETREAT_LOOKBACK + 1],
    /// The punish's lead, for whether an attack is too short to punish once seen.
    punish_lead: i32,
}

impl GroundWatch {
    fn episode_mut(&mut self, seq: u32) -> Option<&mut Episode> {
        let episode = &mut self.episodes[seq as usize % EPISODES_KEPT];
        (episode.used && episode.seq == seq).then_some(episode)
    }

    /// The attack that began on `onset`, among those followed.
    fn begun_on(&self, onset: u32) -> Option<u32> {
        self.episodes
            .iter()
            .find(|episode| episode.used && episode.onset == onset)
            .map(|episode| episode.seq)
    }
}

/// Where the dance is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum DancePhase {
    /// Walking in to just inside the other side's reach.
    #[default]
    Approach,
    /// Staying there a moment.
    Dwell,
    /// Walking back out beyond it.
    Withdraw,
    /// Waiting outside.
    Pause,
}

/// Which way the dance holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DanceHold {
    Toward,
    Away,
    Still,
}

/// The dance between ticks.
#[derive(Clone, Copy, Default, Debug)]
struct DanceState {
    phase: DancePhase,
    ticks: u32,
    still_ticks: u32,
    last_x: f64,
}

/// A walk back that moved its player less than this in a tick, in game units, stood still.
const STILL_IN_A_TICK: f64 = 0.25;

impl DanceState {
    /// One tick of the dance: the gap between the axes as seen, the gaps it steps in to and
    /// walks back out to, its waits, and where its player is. Counts its steps in `counts`.
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        gap: f64,
        inside: f64,
        out: f64,
        dwell: u32,
        pause: u32,
        my_x: f64,
        guarding: bool,
        counts: &mut DanceCounts,
    ) -> DanceHold {
        match self.phase {
            DancePhase::Approach => {
                if gap <= inside {
                    self.phase = DancePhase::Dwell;
                    self.ticks = 0;
                    counts.steps_in += 1;
                    return self.step(gap, inside, out, dwell, pause, my_x, guarding, counts);
                }
                DanceHold::Toward
            }
            DancePhase::Dwell => {
                self.ticks += 1;
                if self.ticks > dwell {
                    self.withdraw(my_x, counts);
                    return self.step(gap, inside, out, dwell, pause, my_x, guarding, counts);
                }
                DanceHold::Still
            }
            DancePhase::Withdraw => {
                if gap >= out {
                    self.phase = DancePhase::Pause;
                    self.ticks = 0;
                    return self.step(gap, inside, out, dwell, pause, my_x, guarding, counts);
                }
                if guarding {
                    // Holding back while an attack comes is a guard: no edge stops it.
                    self.still_ticks = 0;
                } else if (my_x - self.last_x).abs() < STILL_IN_A_TICK {
                    self.still_ticks += 1;
                } else {
                    self.still_ticks = 0;
                }
                self.last_x = my_x;
                if self.still_ticks >= STOPPED_AFTER_TICKS {
                    counts.withdrawals_stopped += 1;
                    self.phase = DancePhase::Pause;
                    self.ticks = 0;
                    return DanceHold::Still;
                }
                DanceHold::Away
            }
            DancePhase::Pause => {
                self.ticks += 1;
                if gap < inside {
                    // Come inside its reach by the other side: walked back out of again.
                    self.withdraw(my_x, counts);
                    return DanceHold::Away;
                }
                if self.ticks > pause {
                    self.phase = DancePhase::Approach;
                    return DanceHold::Toward;
                }
                DanceHold::Still
            }
        }
    }

    fn withdraw(&mut self, my_x: f64, counts: &mut DanceCounts) {
        self.phase = DancePhase::Withdraw;
        self.ticks = 0;
        self.still_ticks = 0;
        self.last_x = my_x;
        counts.withdrawals += 1;
    }
}

/// What the `react` tactic keeps between ticks. Plain values, so a copy plays on as it does.
#[derive(Clone, Copy)]
pub struct ReactPlay {
    pub setting: ReactSetting,
    sight: ReactSight,
    answer: Option<Answer>,
    entry: MoveEntry,
    picks: RolePicks,
    /// The fight as it is, for the counts: the other side the tick before, and its flight.
    before: SeenBody,
    flight: Flight,
    fight_ticks: u32,
    pub tally: ReactTally,
    /// The other side's catalog as picked from, its attacks on the
    /// ground followed, and the dance.
    their_picks: TheirPicks,
    ground: GroundWatch,
    dance: DanceState,
    /// How many game units a written unit is, as last shown.
    unit_seen: f64,
    /// What its player held while it answered, the template's own entry, and whether its
    /// player was being hit (not guarding) on the tick before.
    held: HeldHistory,
    held_entry: HeldEntry,
    was_hit: bool,
    /// The answers to its own rise, and whether the round is being fought.
    wake: WakePlay,
    fought: bool,
    keep_out: KeepOutPlay,
    crouch: CrouchPlay,
}

impl Default for ReactPlay {
    fn default() -> Self {
        Self::new(ReactSetting::default())
    }
}

/// What the `react` tactic is shown on a tick.
pub struct ReactView<'a> {
    pub me: &'a Player,
    pub other: &'a Player,
    pub mine: &'a MoveCatalog,
    /// How many game units a written unit is.
    pub unit: f64,
    /// How fast the other side's character falls, in game units a tick each tick.
    pub their_fall: f64,
    /// The other side's catalog, and how far each body reaches forward
    /// from its axis, in game units.
    pub theirs: &'a MoveCatalog,
    pub my_front: f64,
    pub their_front: f64,
    /// How tall each body stands, in game units.
    pub my_height: f64,
    pub their_height: f64,
    /// How fast the other side's character walks forward (game units a tick), and how
    /// long its getting-up animation runs (ticks; -1 when not known).
    pub their_walk: f64,
    pub their_getup: i32,
    /// How fast its own character walks forward, in game units a tick.
    pub my_walk: f64,
}

impl ReactPlay {
    pub fn new(setting: ReactSetting) -> Self {
        Self {
            setting,
            sight: ReactSight::new(setting.delay),
            answer: None,
            entry: MoveEntry::default(),
            picks: RolePicks::default(),
            before: SeenBody::default(),
            flight: Flight::default(),
            fight_ticks: 0,
            tally: ReactTally::default(),
            their_picks: TheirPicks::default(),
            ground: GroundWatch::default(),
            dance: DanceState::default(),
            unit_seen: 1.0,
            held: HeldHistory::default(),
            held_entry: HeldEntry::default(),
            was_hit: false,
            wake: WakePlay::default(),
            fought: false,
            keep_out: KeepOutPlay::new(setting.delay),
            crouch: CrouchPlay::new(setting.delay),
        }
    }

    /// The setting `REACT_SETTING` names.
    pub fn from_environment() -> Self {
        let text = std::env::var("REACT_SETTING").expect("the react tactic takes its setting from REACT_SETTING");
        let setting = ReactSetting::parse(&text).unwrap_or_else(|error| panic!("REACT_SETTING: {error}"));
        Self::new(setting)
    }

    /// Between rounds: the sight and any answer start again; the counts stay the match's.
    pub fn between_rounds(&mut self) {
        self.fought = false;
        if self.flight.open {
            self.close_flight();
        }
        // Attacks still followed are counted as they are.
        for place in 0..EPISODES_KEPT {
            let episode = self.ground.episodes[place];
            if episode.used && !episode.finalized {
                self.finalize(place);
            }
        }
        let mut wake = self.wake;
        wake.between_rounds();
        let mut keep_out = self.keep_out;
        keep_out.between_rounds();
        let mut crouch = self.crouch;
        crouch.between_rounds();
        *self = Self {
            tally: self.tally,
            wake,
            keep_out,
            crouch,
            picks: self.picks,
            their_picks: self.their_picks,
            ground: GroundWatch {
                punish_lead: self.ground.punish_lead,
                ..GroundWatch::default()
            },
            ..Self::new(self.setting)
        };
    }

    /// The counts of the match as one line of `key value` pairs.
    pub fn line(&self) -> String {
        let tally = &self.tally;
        format!(
            "setting {} opportunities {} busy {} being_hit {} in_the_air {} attempted {} first_held {} second_due {} second_unavailable {} second_pressed {} second_out {} moved_toward {} moved_away {} {} {}",
            self.setting.text(),
            tally.opportunities,
            tally.busy,
            tally.being_hit,
            tally.in_the_air,
            tally.attempted,
            tally.first_held,
            tally.second_due,
            tally.second_unavailable,
            tally.second_pressed,
            tally.second_out,
            tally.moved_toward,
            tally.moved_away,
            tally.answered.text("answered_"),
            tally.all.text("all_"),
        ) + &format!(
            " {} {} d_steps_in {} d_withdrawals {} d_withdrawals_stopped {}",
            tally.ground.text(),
            tally.answers.text(),
            tally.dance.steps_in,
            tally.dance.withdrawals,
            tally.dance.withdrawals_stopped
        ) + &format!(
            " {} {} a2a_ticks {} a2a_n {}",
            tally.anti.text(),
            tally.crouch.text(),
            tally.air_attack_ticks,
            tally.air_attacks_out
        ) + &if self.setting.on == Trigger::Rise {
            format!(" {}", self.wake.tally.text())
        } else if self.setting.on == Trigger::KeepOut {
            format!(" {}", self.keep_out.tally.text())
        } else {
            String::new()
        }
    }

    /// The keep-out fixture's residual counts, for the KOR line.
    pub fn residual_line(&self) -> Option<String> {
        (self.setting.on == Trigger::KeepOut).then(|| self.keep_out.tally.residual_text())
    }

    /// The keep-out sweeper's further counts; nothing when it doesn't play it.
    pub fn line2(&self) -> Option<String> {
        match self.setting.on {
            Trigger::KeepOut => Some(self.keep_out.tally2.text()),
            // The croucher's counts, on the same line.
            Trigger::Crouch => Some(self.crouch.tally.text()),
            _ => None,
        }
    }

    /// What the harness saw of the last hit check: the other side's attack boxes touching its body.
    pub fn note_touch(&mut self, touched: bool) {
        self.wake.note_touch(touched);
    }

    /// Whether the harness is to fill its player's power now: the setting asks, and it is down.
    pub fn wants_full_power(&self) -> bool {
        self.setting.on == Trigger::Rise && self.setting.power_full && self.wake.is_down()
    }

    fn close_flight(&mut self) {
        self.tally.all.add(&self.flight);
        if self.flight.answered {
            self.tally.answered.add(&self.flight);
            self.tally.anti.add(&self.flight);
            self.tally.crouch.add(&self.flight);
        }
        self.flight.open = false;
    }

    /// The counts, from the fight as it is on every fought tick: the other side's flights and
    /// what came of them. Nothing here steers.
    pub fn count(&mut self, me: &Player, other: &Player) {
        self.fought = true;
        let now = SeenBody::of(other);
        let before = self.before;
        self.before = now;
        self.fight_ticks += 1;
        let tick = self.fight_ticks;
        let by_me = other.get_hit.attacker_id == me.cells[cell::ID];
        let other_hit_by_me = now.hit && by_me && !GUARD_SHAKEN.contains(&now.state);
        let me_touched = me.move_type() == MoveType::BeingHit || GUARD_SHAKEN.contains(&me.state_number());
        // A hit (not a guard) begun on its player on this tick.
        let me_hit = me.move_type() == MoveType::BeingHit && !GUARD_SHAKEN.contains(&me.state_number());
        let hit_begins = me_hit && !self.was_hit;
        self.was_hit = me_hit;
        if now.jumping() && before.grounded_free() {
            if self.flight.open {
                self.close_flight();
            }
            self.flight = Flight {
                open: true,
                right_of: now.x > me.position.x,
                ..Flight::default()
            };
            return;
        }
        if !self.flight.open {
            return;
        }
        let mut flight = self.flight;
        let mut over = false;
        match flight.landed_at {
            None => {
                // The posture as the air attack begins, the first touch, the anti-air.
                if now.air && now.attack && flight.crouched_at_attack.is_none() {
                    flight.crouched_at_attack = Some(me.state_type() == StateType::Crouching);
                }
                if me_touched && !flight.struck_aloft && flight.first_touch == 0 {
                    flight.first_touch = if GUARD_SHAKEN.contains(&me.state_number()) {
                        2
                    } else {
                        1
                    };
                }
                if hit_begins {
                    flight.hit_began = Some(tick);
                }
                let in_its_anti_air = flight.aa_state.is_some_and(|state| state == me.state_number());
                if other_hit_by_me && (now.air || before.air) && in_its_anti_air && flight.intercept.is_none() {
                    flight.intercept = Some((tick, before.rising > 0.0));
                }
                if now.air && GUARD_SHAKEN.contains(&now.state) && in_its_anti_air {
                    flight.guarded_aloft = true;
                }
                if let (Some((at, _)), Some(began)) = (flight.intercept, flight.hit_began) {
                    flight.trade |= began.abs_diff(at) <= TRADE_TICKS;
                }
                flight.air_attack |= now.air && now.attack;
                if me_touched && !flight.struck_aloft {
                    flight.touched = true;
                }
                if other_hit_by_me && (now.air || before.air) && !flight.touched {
                    flight.struck_aloft = true;
                }
                if now.hit {
                    // Out of the air by a hit or a guard: the flight is over.
                    over = true;
                } else if !now.air {
                    flight.landed_at = Some(tick);
                    flight.crossed = (now.x > me.position.x) != flight.right_of;
                }
            }
            Some(landed) => {
                if other_hit_by_me && !flight.touched {
                    flight.swept = true;
                }
                over = flight.swept || tick - landed >= LANDING_WINDOW;
            }
        }
        self.flight = flight;
        if over {
            self.close_flight();
        }
    }

    /// The other side's attacks on the ground, followed from the fight
    /// as it is on every fought tick, after [`count`](Self::count) (whose tick it shares). `theirs`
    /// is the other side's catalog, `my_front` and `their_front` how far each body reaches forward
    /// from its axis, `unit` how many game units a written unit is. Nothing here steers.
    pub fn count_ground(
        &mut self,
        me: &Player,
        other: &Player,
        theirs: &MoveCatalog,
        my_front: f64,
        their_front: f64,
        unit: f64,
    ) {
        let tick = self.fight_ticks;
        let watch = &mut self.ground;
        watch.own_x.copy_within(1.., 0);
        watch.own_x[RETREAT_LOOKBACK] = me.position.x;
        let now = SeenBody::of(other);
        let before = watch.before;
        watch.before = now;
        let by_me = other.get_hit.attacker_id == me.cells[cell::ID];
        let struck_by_me = now.hit && by_me && !GUARD_SHAKEN.contains(&now.state);
        let me_shaken = GUARD_SHAKEN.contains(&me.state_number());
        let me_hit =
            me.move_type() == MoveType::BeingHit && !me_shaken && me.get_hit.attacker_id == other.cells[cell::ID];
        let begins = now.attack && !now.air && !now.hit && !before.attack && !before.hit;
        if begins {
            if let Some(open) = watch.open.take() {
                if let Some(episode) = watch.episode_mut(open) {
                    episode.closed.get_or_insert(tick);
                }
            }
            let seq = watch.next;
            watch.next += 1;
            let place = seq as usize % EPISODES_KEPT;
            if watch.episodes[place].used && !watch.episodes[place].finalized {
                self.finalize(place);
            }
            let watch = &mut self.ground;
            let length = AttackLength::of(theirs, now.state);
            let lead = watch.punish_lead;
            watch.episodes[place] = Episode {
                seq,
                used: true,
                onset: tick,
                length,
                reach: theirs.attack_in_state(now.state).map_or(0, |attack| attack.reach.front),
                right_of: other.position.x > me.position.x,
                from_x: watch.own_x[0],
                untimed: length.is_none(),
                too_short_for_sight: length.is_some_and(|length| {
                    length.duration <= self.setting.delay as i32 + LEAST_QUIET_TICKS as i32 + lead
                }),
                ..Episode::default()
            };
            watch.open = Some(seq);
        }
        let watch = &mut self.ground;
        if let Some(open) = watch.open {
            if let Some(episode) = watch.episode_mut(open) {
                episode.hit_me |= me_hit;
                episode.guarded |= me_shaken;
                let first_hit = episode.length.map_or(0, |length| length.startup);
                let gap = (other.position.x - me.position.x).abs();
                if gap < my_front + their_front || (other.position.x > me.position.x) != episode.right_of {
                    episode.overlapped = true;
                }
                if !episode.first_hit_seen && tick >= episode.onset + first_hit as u32 {
                    episode.first_hit_seen = true;
                    let away = if episode.right_of {
                        episode.from_x - me.position.x
                    } else {
                        me.position.x - episode.from_x
                    };
                    episode.retreat_in_time = away >= MOVED_ENOUGH * unit;
                    episode.out_of_reach_at_first_hit = gap > episode.reach as f64 + my_front;
                }
                if struck_by_me {
                    episode.struck = Some(tick);
                    episode.stuffed = !episode.first_hit_seen && !episode.hit_me && !episode.guarded;
                    episode.closed = Some(tick);
                } else if !now.attack {
                    episode.closed = Some(tick);
                }
                if episode.closed.is_some() {
                    watch.open = None;
                }
            }
        }
        // An attack is counted once it is over and an answer to it, if one began, is too.
        for place in 0..EPISODES_KEPT {
            let episode = self.ground.episodes[place];
            let seen_by_now = tick > episode.onset + self.setting.delay as u32;
            if episode.used && !episode.finalized && episode.closed.is_some() && seen_by_now && !episode.answer_open {
                self.finalize(place);
            }
        }
    }

    /// Counts the attack followed at `place`.
    fn finalize(&mut self, place: usize) {
        let episode = &mut self.ground.episodes[place];
        episode.finalized = true;
        let episode = *episode;
        let all = &mut self.tally.ground;
        let clean = !episode.hit_me && !episode.guarded && !episode.stuffed;
        let whiffed = clean && episode.closed.is_some();
        let blocked = episode.guarded && !episode.hit_me;
        let struck = episode.struck.is_some();
        all.begun += 1;
        all.untimed += episode.untimed as u32;
        all.hit_me += episode.hit_me as u32;
        all.guarded += blocked as u32;
        all.stuffed += episode.stuffed as u32;
        all.whiffed += whiffed as u32;
        all.whiffed_too_short_for_sight += (whiffed && episode.too_short_for_sight) as u32;
        all.punished_after_whiff += (whiffed && struck) as u32;
        all.punished_after_block += (blocked && struck) as u32;
        all.overlapped_or_crossed += episode.overlapped as u32;
        if let Some(length) = episode.length {
            let recovery = length.duration - length.startup - length.active;
            let band = match recovery {
                r if r < 10 => 0,
                r if r < 20 => 1,
                r if r < 30 => 2,
                _ => 3,
            };
            all.recovery_bands[band] += 1;
            if recovery >= 20 && whiffed {
                all.long_whiffed += 1;
                all.long_punished_after_whiff += struck as u32;
            }
        }
        if !episode.answered {
            return;
        }
        let answers = &mut self.tally.answers;
        let punish_hit = episode
            .punish_out
            .is_some_and(|out| episode.struck.is_some_and(|struck| out <= struck));
        let out = episode.punish_out.is_some();
        answers.answered += 1;
        answers.retreat_in_time += episode.retreat_in_time as u32;
        answers.out_of_reach_at_first_hit += (episode.retreat_in_time && episode.out_of_reach_at_first_hit) as u32;
        answers.retreat_stopped += episode.retreat_stopped as u32;
        answers.retreat_guarded += episode.retreat_guarded as u32;
        answers.whiffed += whiffed as u32;
        answers.whiffed_after_retreat += (whiffed && episode.retreat_in_time) as u32;
        answers.whiffed_punishable += (whiffed && !episode.too_short_for_sight) as u32;
        answers.punish_out += out as u32;
        answers.punish_out_after_whiff += (whiffed && out) as u32;
        answers.punish_out_after_punishable_whiff += (whiffed && out && !episode.too_short_for_sight) as u32;
        answers.connected_after_whiff += (whiffed && punish_hit) as u32;
        answers.missed_opening_over += (whiffed && out && !punish_hit) as u32;
        answers.blocked += blocked as u32;
        answers.punish_out_after_block += (blocked && out) as u32;
        answers.connected_after_block += (blocked && punish_hit) as u32;
        answers.hit_me += episode.hit_me as u32;
        answers.stuffed += episode.stuffed as u32;
        answers.untimed += episode.untimed as u32;
        answers.late_by_sight += episode.late_by_sight as u32;
        answers.unpunishable_by_timing += episode.unpunishable_by_timing as u32;
        answers.out_of_reach += episode.out_of_reach as u32;
        answers.overlapped_or_crossed += episode.overlapped as u32;
        answers.unresolved += episode.closed.is_none() as u32;
    }

    /// What the dance holds on this tick, when it dances: `None` when
    /// the base tactic plays.
    fn dance_tick(&mut self, view: &ReactView) -> Option<ButtonSet> {
        let setting = self.setting.dance?;
        let me = view.me;
        let guarding = is_common_guard_state(me.state_number());
        let free =
            (me.has_control() || guarding) && me.state_type() != StateType::Air && me.move_type() != MoveType::BeingHit;
        let Some((seen, _)) = self.sight.late(0) else {
            return Some(ButtonSet::EMPTY);
        };
        if !free {
            return Some(ButtonSet::EMPTY);
        }
        let unit = view.unit;
        let reach = match setting.reach {
            Some(reach) => reach as f64 * unit,
            None => self
                .their_picks
                .poke_reach
                .map_or(UNMEASURED_REACH * unit, |reach| reach as f64 + view.my_front),
        };
        let inside = reach - setting.inside as f64 * unit;
        let out = reach + setting.out as f64 * unit;
        let gap = (seen.x - me.position.x).abs();
        let hold = self.dance.step(
            gap,
            inside,
            out,
            setting.dwell as u32,
            setting.pause as u32,
            me.position.x,
            guarding,
            &mut self.tally.dance,
        );
        let toward_right = seen.x >= me.position.x;
        let (toward, away) = if toward_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        Some(match hold {
            DanceHold::Toward => ButtonSet::EMPTY.with(toward),
            DanceHold::Away => ButtonSet::EMPTY.with(away),
            DanceHold::Still => ButtonSet::EMPTY,
        })
    }

    /// What it holds on this tick: `Some` while it answers, `None` when the base tactic plays.
    /// `began` says whether an answer began on this tick, so that whoever asks lets go of what
    /// the base tactic was entering.
    pub fn respond(&mut self, view: &ReactView) -> (Option<ButtonSet>, bool) {
        self.watch_anti_air(view);
        self.respond_inner(view)
    }

    /// What its player held on this tick, whoever chose it (an answer or the base tactic),
    /// for the held entry.
    pub fn note_held(&mut self, held: ButtonSet, facing_left: bool) {
        self.held.note(held, facing_left);
    }

    /// Whether the jumper's body, as the fight has it, overlaps the box of an anti-air of its
    /// player's out in this flight, on one of the anti-air's active ticks (a tick either side allowed). Nothing steers.
    fn watch_anti_air(&mut self, view: &ReactView) {
        let flight = &mut self.flight;
        let (Some(extent), true) = (flight.aa_box, flight.open) else {
            return;
        };
        let tick = self.fight_ticks;
        let (from, until) = flight.aa_active;
        if tick + 1 < from || tick > until + 1 {
            return;
        }
        let placed = PlacedBox {
            x: view.me.position.x,
            facing_right: !view.me.facing.is_left(),
            extent,
        };
        let other = view.other;
        flight.aa_in_reach |= placed.meets(other.position.x, -other.position.y, view.their_front, view.their_height);
    }

    fn respond_inner(&mut self, view: &ReactView) -> (Option<ButtonSet>, bool) {
        let me = view.me;
        if !self.picks.picked || self.picks.digest != view.mine.digest() {
            self.picks = RolePicks::of(view.mine, view.my_height);
            // An anti-air that reaches only as high as the head, said once a match.
            let below = match self.setting.second.map(|second| second.role) {
                Some(Role::Anti) => self.picks.anti_below_head,
                Some(Role::AntiUnguardable) => self.picks.anti_unguardable_below_head,
                _ => false,
            };
            self.tally.anti.below_head = below as u32;
            // The punish's lead, for the counts of what is too short.
            let role = self.setting.second.map_or(Role::Standing, |second| second.role);
            self.ground.punish_lead = self.picks.of_role(role).map_or(0, |picked| lead_of(view.mine, picked));
        }
        if !self.their_picks.picked || self.their_picks.digest != view.theirs.digest() {
            self.their_picks = TheirPicks::of(view.theirs);
        }
        self.sight.keep(SeenBody::of(view.other), me.position.x);
        // The keep-out sweeper plays instead of the other answers.
        if self.setting.on == Trigger::KeepOut {
            let setting = self.setting.keep;
            let held = self.held;
            let fought = self.fought;
            return self.keep_out.respond(
                &setting,
                me,
                view.other,
                view.mine,
                view.theirs,
                &held,
                view.my_front,
                view.their_front,
                view.their_fall,
                view.their_walk,
                view.their_getup,
                view.unit,
                fought,
                view.my_walk,
            );
        }
        // The croucher plays instead of the other answers.
        if self.setting.on == Trigger::Crouch {
            let setting = self.setting.crouch;
            let held = self.held;
            let fought = self.fought;
            return self.crouch.respond(
                &setting,
                me,
                view.other,
                view.mine,
                view.theirs,
                &held,
                view.my_front,
                view.their_front,
                view.unit,
                fought,
            );
        }
        // Answers to its own rise play instead of the other answers.
        if self.setting.on == Trigger::Rise {
            let seen = self.sight.late(0).map(|(seen, _)| seen);
            let setting = self.setting;
            let held = self.held;
            let (standing, low, throw) = (self.picks.standing, self.picks.low, self.picks.throw);
            let fought = self.fought;
            return self.wake.respond(
                &setting,
                me,
                view.other,
                view.mine,
                &held,
                seen,
                standing,
                low,
                throw,
                view.their_front,
                view.unit,
                fought,
            );
        }
        let unit = view.unit;
        let band = (self.setting.lo as f64 * unit, self.setting.hi as f64 * unit);
        let mut began = false;
        if self.sight.triggered_by(self.setting.on, band.0, band.1) {
            self.tally.opportunities += 1;
            let my_air = me.state_type() == StateType::Air;
            if self.answer.is_some() {
                self.tally.busy += 1;
            } else if me.move_type() == MoveType::BeingHit {
                self.tally.being_hit += 1;
            } else if my_air {
                self.tally.in_the_air += 1;
            } else if self.setting.answers_nothing() {
                // An answer that holds nothing and presses nothing (the
                // dance alone) is counted, and the dance goes on as it was.
                self.tally.attempted += 1;
                self.tally.first_held += 1;
                let onset_tick = self.sight.ticks.saturating_sub(self.setting.delay as u32);
                if let Some(episode) = self
                    .ground
                    .begun_on(onset_tick)
                    .and_then(|seq| self.ground.episode_mut(seq))
                {
                    episode.answered = true;
                }
            } else {
                let (seen, _) = self.sight.late(0).expect("a take-off was seen");
                self.answer = Some(Answer {
                    began: self.sight.ticks,
                    from_x: me.position.x,
                    toward_right: seen.x >= me.position.x,
                    second: if self.setting.second.is_some() {
                        Second::Waiting
                    } else {
                        Second::Done
                    },
                    apex: seen.height,
                    ..Answer::default()
                });
                self.entry = MoveEntry::default();
                self.tally.attempted += 1;
                if self.flight.open {
                    self.flight.answered = true;
                }
                if self.setting.on == Trigger::GroundAttack {
                    self.begin_ground_answer(view, seen);
                }
                began = true;
            }
        }
        let Some(mut answer) = self.answer else {
            return (self.dance_tick(view), false);
        };
        if tracing() {
            let seen = self.sight.late(0).map(|(seen, _)| seen);
            eprintln!(
                "REACTTRACE tick {} answer {} me x {:.0} state {} ctrl {} type {:?} move {:?} | seen x {:.0} h {:.0} air {} attack {} state {} | truth x {:.0} state {} second {:?}",
                self.sight.ticks, answer.ticks, me.position.x, me.state_number(), me.has_control() as u8, me.state_type(), me.move_type(),
                seen.map_or(0.0, |seen| seen.x), seen.map_or(0.0, |seen| seen.height), seen.is_some_and(|seen| seen.air),
                seen.is_some_and(|seen| seen.attack), seen.map_or(0, |seen| seen.state), view.other.position.x, view.other.state_number(),
                answer.second
            );
        }
        let held = self.answer_tick(&mut answer, view);
        if tracing() {
            eprintln!(
                "REACTHELD tick {} held {:?} second {:?}",
                self.sight.ticks, held, answer.second
            );
        }
        answer.ticks += 1;
        let first_over = answer.ticks >= self.setting.hold as u32;
        let landed = me.state_type() != StateType::Air;
        let over = (first_over && answer.second == Second::Done && landed) || answer.ticks >= LONGEST_ANSWER;
        if over {
            self.finish(&answer);
            self.answer = None;
            // The dance starts again by walking back out.
            if self.setting.dance.is_some() {
                self.dance.withdraw(me.position.x, &mut self.tally.dance);
            }
        } else {
            self.answer = Some(answer);
        }
        (Some(held), began)
    }

    fn finish(&mut self, answer: &Answer) {
        if tracing() {
            eprintln!(
                "REACTTRACE end began {} ticks {} from_x {:.0} toward_right {} first_done {} airborne {} second {:?} came_out {} toward {:.0} away {:.0}",
                answer.began, answer.ticks, answer.from_x, answer.toward_right, answer.first_done, answer.airborne,
                answer.second, answer.came_out, answer.farthest_toward, answer.farthest_away
            );
        }
        self.tally.moved_toward += answer.farthest_toward.round() as i64;
        self.tally.moved_away += answer.farthest_away.round() as i64;
        // The answer to an attack on the ground is over: whether its
        // walk back was stopped, and the attack can be counted once it is over too.
        if let Some(seq) = answer.episode {
            let stopped = self.setting.first == FirstAction::Retreat
                && self.setting.hold > 0
                && answer.farthest_away < HARDLY_MOVED * self.unit_seen;
            if let Some(episode) = self.ground.episode_mut(seq) {
                episode.answer_open = false;
                // A walk back that didn't carry its player: the game took the hold as a guard, or
                // a hit stopped it, or else an edge did (the corner).
                episode.retreat_stopped = stopped && !answer.guarded_in_hold && !answer.hit_in_hold;
                episode.retreat_guarded = stopped && answer.guarded_in_hold;
            }
        }
    }

    /// An answer to an attack on the ground begins, the attack seen on
    /// this tick (`seen`): it is reckoned to have begun `delay` ticks ago, its length is looked up
    /// in the other side's catalog by the state it was seen in, and the punish is timed from
    /// those. The attack followed from the fight that began on that tick is marked answered, for
    /// the counts only.
    fn begin_ground_answer(&mut self, view: &ReactView, seen: SeenBody) {
        let Some(mut answer) = self.answer else {
            return;
        };
        self.unit_seen = view.unit;
        let onset = self.sight.ticks as f64 - self.setting.delay as f64;
        let length = AttackLength::of(view.theirs, seen.state);
        answer.onset = onset;
        answer.length = length;
        answer.over_at = length.map(|length| length.recovery_from(onset).1);
        let mut untimed = false;
        let mut late = false;
        if let Some(second) = self.setting.second.filter(|second| second.timing.of_a_ground_attack()) {
            let picked = self.picks.of_role(second.role);
            let lead = picked.map_or(0, |picked| lead_of(view.mine, picked));
            answer.press_at = length.and_then(|length| punish_press(onset, length, second.timing, 0, lead));
            match answer.press_at {
                None => {
                    // Nothing to time the punish by: none is pressed.
                    untimed = true;
                    answer.second = Second::Done;
                    self.tally.second_due += 1;
                    self.tally.second_unavailable += 1;
                }
                Some(press) => {
                    let quiet = picked
                        .and_then(|picked| view.mine.moves().get(picked.index as usize))
                        .map_or(LEAST_QUIET_TICKS, |profile| {
                            profile.most_careful_lead_in().quiet_ticks.max(LEAST_QUIET_TICKS)
                        });
                    late = press + second.at as f64 - (quiet as f64) < self.sight.ticks as f64;
                }
            }
        }
        let onset_tick = self.sight.ticks.saturating_sub(self.setting.delay as u32);
        answer.episode = self.ground.begun_on(onset_tick);
        if let Some(seq) = answer.episode {
            if let Some(episode) = self.ground.episode_mut(seq) {
                episode.answered = true;
                episode.answer_open = true;
                episode.untimed |= untimed;
                episode.late_by_sight = late;
            }
        }
        self.answer = Some(answer);
    }

    /// One tick of an answer under way.
    fn answer_tick(&mut self, answer: &mut Answer, view: &ReactView) -> ButtonSet {
        let me = view.me;
        let setting = self.setting;
        let seen = self.sight.late(0).map(|(seen, _)| seen);
        // Which way is toward, as the other side was last seen.
        let toward_right = seen.map_or(answer.toward_right, |seen| seen.x >= me.position.x);
        let (toward, away) = if toward_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let my_air = me.state_type() == StateType::Air && me.move_type() != MoveType::BeingHit;
        answer.airborne |= my_air;
        if my_air && answer.airborne_at.is_none() {
            answer.airborne_at = Some(self.sight.ticks);
        }
        // How far its player went, toward where the other side was as the answer began, while
        // the first action is held and nothing moves it but its own legs.
        let moved = (me.position.x - answer.from_x) * if answer.toward_right { 1.0 } else { -1.0 };
        let in_hold = answer.ticks < setting.hold as u32;
        if in_hold && me.move_type() != MoveType::BeingHit {
            answer.farthest_toward = answer.farthest_toward.max(moved);
            answer.farthest_away = answer.farthest_away.max(-moved);
        }
        if in_hold {
            answer.guarded_in_hold |= is_common_guard_state(me.state_number());
            answer.hit_in_hold |= me.move_type() == MoveType::BeingHit && !is_common_guard_state(me.state_number());
        }
        if in_hold && !answer.first_done {
            let free_on_the_ground = me.has_control() && !my_air && me.move_type() != MoveType::BeingHit;
            let enough = MOVED_ENOUGH * view.unit;
            let done = match setting.first {
                FirstAction::Remain | FirstAction::GuardStanding | FirstAction::Guard => free_on_the_ground,
                FirstAction::Advance => moved >= enough,
                FirstAction::Retreat => -moved >= enough,
                FirstAction::GuardCrouching | FirstAction::Crouch => me.state_type() == StateType::Crouching,
                FirstAction::JumpToward | FirstAction::JumpUp | FirstAction::JumpBack => answer.airborne,
            };
            if done {
                answer.first_done = true;
                self.tally.first_held += 1;
            }
        }
        // The other side's flight as seen: its top, the half of its fall, and its landing.
        if let Some(seen) = seen {
            if seen.air {
                answer.apex = answer.apex.max(seen.height);
                if seen.rising <= 0.0 && answer.seen_top.is_none() {
                    answer.seen_top = Some(self.sight.ticks);
                }
                if seen.rising < 0.0 && seen.height <= answer.apex / 2.0 && answer.seen_falling_half.is_none() {
                    answer.seen_falling_half = Some(self.sight.ticks);
                }
                let fall = view.their_fall.max(SLOWEST_FALL);
                let rise = seen.rising;
                let down_in = (rise + (rise * rise + 2.0 * fall * seen.height.max(0.0)).sqrt()) / fall;
                // On the tick seen it was `delay` ticks ago: it comes down that much sooner.
                answer.landing = Some(self.sight.ticks as f64 - setting.delay as f64 + down_in);
            } else if answer
                .landing
                .is_some_and(|landing| landing > self.sight.ticks as f64 - setting.delay as f64)
            {
                // Seen down: it landed on the tick seen.
                answer.landing = Some(self.sight.ticks as f64 - setting.delay as f64);
            }
        }
        if let Some(held) = self.second_tick(answer, view, seen) {
            return held;
        }
        if !in_hold {
            return ButtonSet::EMPTY;
        }
        let down = PlayerButton::Down;
        match setting.first {
            FirstAction::Remain => ButtonSet::EMPTY,
            FirstAction::Advance => ButtonSet::EMPTY.with(toward),
            FirstAction::Retreat => ButtonSet::EMPTY.with(away),
            FirstAction::GuardStanding if seen.is_some_and(|seen| seen.attack) => ButtonSet::EMPTY.with(away),
            FirstAction::GuardStanding => ButtonSet::EMPTY,
            FirstAction::Guard if seen.is_some_and(|seen| seen.crouch) => ButtonSet::EMPTY.with(down).with(away),
            FirstAction::Guard => ButtonSet::EMPTY.with(away),
            FirstAction::GuardCrouching => ButtonSet::EMPTY.with(down).with(away),
            FirstAction::Crouch => ButtonSet::EMPTY.with(down),
            jump if jump.jumps() && !answer.airborne && !my_air => {
                let held = ButtonSet::EMPTY.with(PlayerButton::Up);
                match jump {
                    FirstAction::JumpToward => held.with(toward),
                    FirstAction::JumpBack => held.with(away),
                    _ => held,
                }
            }
            _ => ButtonSet::EMPTY,
        }
    }

    /// The second action's tick: `Some` while its recipe goes in.
    fn second_tick(&mut self, answer: &mut Answer, view: &ReactView, seen: Option<SeenBody>) -> Option<ButtonSet> {
        let second = self.setting.second?;
        let me = view.me;
        match answer.second {
            Second::Done => None,
            Second::Entering => {
                let profile = answer
                    .picked
                    .and_then(|picked| view.mine.moves().get(picked.index as usize));
                // An anti-air's buttons that made another attack.
                let other_attack = second.role.anti_air()
                    && self.entry_has_pressed()
                    && me.move_type() == MoveType::Attack
                    && profile.is_some_and(|profile| me.state_number() != profile.state)
                    && view.mine.attack_in_state(me.state_number()).is_some()
                    && answer.state_at_press != Some(me.state_number());
                if other_attack && !answer.came_out {
                    self.tally.anti.other_state += 1;
                }
                let own_state = profile.is_some_and(|profile| me.state_number() == profile.state);
                if (own_state || other_attack) && !answer.came_out {
                    answer.came_out = true;
                    self.tally.second_out += 1;
                    // How soon an air attack came out after leaving the ground; an
                    // anti-air's box and active ticks, for what came of it.
                    if second.role == Role::Air {
                        if let Some(at) = answer.airborne_at {
                            self.tally.air_attack_ticks += self.sight.ticks - at;
                            self.tally.air_attacks_out += 1;
                        }
                    }
                    if second.role.anti_air() && self.flight.open {
                        if let Some(attack) = view.mine.attack_in_state(me.state_number()) {
                            let tick = self.fight_ticks;
                            let from = tick + attack.startup.max(0) as u32;
                            self.flight.aa_state = Some(me.state_number());
                            self.flight.aa_out = Some(tick);
                            self.flight.aa_box = Some(attack.reach);
                            self.flight.aa_active = (from, from + attack.active.max(1) as u32 - 1);
                        }
                    }
                    // The punish of an attack on the ground came out.
                    let tick = self.fight_ticks;
                    if let Some(episode) = answer.episode.and_then(|seq| self.ground.episode_mut(seq)) {
                        episode.punish_out.get_or_insert(tick);
                    }
                }
                match self.entry_step(me, view.mine) {
                    Some(held) => Some(held),
                    None => {
                        answer.second = Second::Done;
                        None
                    }
                }
            }
            Second::Waiting => {
                // The moment named, in the sight's ticks: when it is known.
                let moment = match second.timing {
                    Timing::After | Timing::Rising => Some(answer.began as f64),
                    Timing::Top => answer.seen_top.map(|tick| tick as f64),
                    Timing::Falling => answer.seen_falling_half.map(|tick| tick as f64),
                    Timing::Landing => answer.landing,
                    Timing::Early | Timing::Recovery | Timing::Late => answer.press_at,
                    // When the jumper is forecast to come into the anti-air's box.
                    Timing::Reach => match self.picks.of_role(second.role) {
                        None => Some(self.sight.ticks as f64),
                        Some(picked) => match seen {
                            Some(seen) if !seen.air => {
                                // Seen down again with nothing forecast in reach: not pressed.
                                answer.second = Second::Done;
                                self.tally.second_due += 1;
                                self.tally.anti.no_reach += 1;
                                return None;
                            }
                            Some(seen) => self.reach_moment(view, seen, picked),
                            None => None,
                        },
                    },
                };
                let moment = moment?;
                let picked = self.picks.of_role(second.role);
                let quiet = picked
                    .and_then(|picked| view.mine.moves().get(picked.index as usize))
                    .map_or(LEAST_QUIET_TICKS, |profile| self.quiet_for(profile, view.mine));
                // The recipe's first buttons go in after its quiet ticks: it begins that much
                // before the press asked for.
                let begin_at = moment + second.at as f64 - quiet as f64;
                if (self.sight.ticks as f64) < begin_at {
                    return None;
                }
                // An anti-air whose moment had passed when the forecast first met.
                if second.timing == Timing::Reach && (self.sight.ticks as f64) >= begin_at + 1.0 && !answer.late {
                    answer.late = true;
                    self.tally.anti.late += 1;
                }
                let air_role = second.role == Role::Air;
                let my_air = me.state_type() == StateType::Air;
                if air_role && !my_air {
                    // An attack made in the air waits for its player to be up, a while.
                    let waited = self.sight.ticks as f64 - begin_at;
                    if answer.airborne || waited > AIR_WAIT_MOST as f64 {
                        answer.second = Second::Done;
                        self.tally.second_due += 1;
                        self.tally.second_unavailable += 1;
                    }
                    return None;
                }
                self.tally.second_due += 1;
                let close = seen.is_some_and(|seen| (seen.x - me.position.x).abs() <= THROWING_DISTANCE * view.unit);
                let picked = picked.filter(|_| second.role != Role::Throw || close);
                let Some(picked) = picked else {
                    answer.second = Second::Done;
                    self.tally.second_unavailable += 1;
                    return None;
                };
                answer.picked = Some(picked);
                if answer.episode.is_some() || self.setting.on == Trigger::GroundAttack {
                    // A punish walks in first while it doesn't reach.
                    answer.second = Second::Approaching;
                    return self.second_tick(answer, view, seen);
                }
                self.press_second(answer, view, picked)
            }
            Second::Approaching => {
                let picked = answer.picked?;
                let reaches =
                    seen.is_some_and(|seen| (seen.x - me.position.x).abs() <= picked.reach as f64 + view.their_front);
                if reaches {
                    return self.press_second(answer, view, picked);
                }
                if answer.over_at.is_some_and(|over| self.sight.ticks as f64 >= over) {
                    answer.second = Second::Done;
                    if let Some(episode) = answer.episode.and_then(|seq| self.ground.episode_mut(seq)) {
                        episode.out_of_reach = true;
                    }
                    return None;
                }
                let toward_right = seen.map_or(answer.toward_right, |seen| seen.x >= me.position.x);
                Some(ButtonSet::EMPTY.with(if toward_right {
                    PlayerButton::Right
                } else {
                    PlayerButton::Left
                }))
            }
        }
    }

    /// The second action's recipe begins.
    fn press_second(&mut self, answer: &mut Answer, view: &ReactView, picked: PickedMove) -> Option<ButtonSet> {
        let me = view.me;
        // A punish whose first hit is reckoned after the attack's end.
        if let (Some(over), Some(seq)) = (answer.over_at, answer.episode) {
            let quiet = view
                .mine
                .moves()
                .get(picked.index as usize)
                .map_or(LEAST_QUIET_TICKS, |profile| {
                    profile.most_careful_lead_in().quiet_ticks.max(LEAST_QUIET_TICKS)
                });
            let first_hit = self.sight.ticks as f64 + quiet as f64 + lead_of(view.mine, picked) as f64;
            if first_hit >= over {
                if let Some(episode) = self.ground.episode_mut(seq) {
                    episode.unpunishable_by_timing = true;
                }
            }
        }
        answer.second = Second::Entering;
        self.tally.second_pressed += 1;
        if tracing() {
            if let Some(profile) = view.mine.moves().get(picked.index as usize) {
                eprintln!(
                    "REACTPRESS tick {} move {} state {} stance {:?} quiet {} frames {} ticks_to_enter {} startup {} lead_ins {:?} my_state {} my_ctrl {}",
                    self.sight.ticks,
                    picked.index,
                    profile.state,
                    profile.stance,
                    profile.most_careful_lead_in().quiet_ticks,
                    view.mine.frames_of(profile).len(),
                    profile.ticks_to_enter,
                    view.mine.attack_of(profile).map_or(-1, |attack| attack.startup),
                    profile.lead_ins.iter().map(|lead_in| lead_in.quiet_ticks).collect::<Vec<_>>(),
                    me.state_number(),
                    me.has_control() as u8
                );
            }
        }
        answer.state_at_press = Some(me.state_number());
        match self.setting.entry {
            EntryKind::Careful => self.entry.start(picked.index),
            EntryKind::Held => self.held_entry.start(picked.index),
        }
        match self.entry_step(me, view.mine) {
            Some(held) => Some(held),
            None => {
                answer.second = Second::Done;
                None
            }
        }
    }

    /// Whether the second action's entry has put its buttons in.
    fn entry_has_pressed(&self) -> bool {
        match self.setting.entry {
            EntryKind::Careful => self.entry.has_pressed(),
            EntryKind::Held => self.held_entry.has_pressed(),
        }
    }

    /// One tick of the second action's entry, by the setting's kind.
    fn entry_step(&mut self, me: &Player, mine: &MoveCatalog) -> Option<ButtonSet> {
        match self.setting.entry {
            EntryKind::Careful => self.entry.step(me, mine),
            EntryKind::Held => {
                let held = self.held;
                self.held_entry.step(me, mine, &held)
            }
        }
    }

    /// How many quiet ticks the second action's entry would let go for if its recipe began
    /// now: the shared entry's most careful lead-in, or what the held entry reads.
    fn quiet_for(&self, profile: &MoveProfile, mine: &MoveCatalog) -> u8 {
        match self.setting.entry {
            EntryKind::Careful => profile.most_careful_lead_in().quiet_ticks.max(LEAST_QUIET_TICKS),
            EntryKind::Held => self.held.quiet_needed(mine, profile),
        }
    }

    /// The sight's tick an anti-air's first buttons are due on so that it is first active as
    /// the jumper, `seen` late and carried on, first overlaps its box at where its player stands now: nothing while the
    /// forecast doesn't meet.
    fn reach_moment(&self, view: &ReactView, seen: SeenBody, picked: PickedMove) -> Option<f64> {
        let profile = view.mine.moves().get(picked.index as usize)?;
        let attack = view.mine.attack_of(profile)?;
        let placed = PlacedBox {
            x: view.me.position.x,
            facing_right: !view.me.facing.is_left(),
            extent: attack.reach,
        };
        let arc = SeenArc {
            x: seen.x,
            height: seen.height,
            velocity_x: seen.velocity_x,
            rising: seen.rising,
            fall: view.their_fall.max(SLOWEST_FALL),
        };
        let ahead = first_meeting(
            arc,
            self.setting.delay as u32,
            placed,
            view.their_front,
            view.their_height,
        )?;
        Some(self.sight.ticks as f64 + ahead as f64 - lead_of(view.mine, picked) as f64)
    }
}

/// Ticks from a move's first buttons to its first hit: until its
/// commands are true, then its startup.
fn lead_of(catalog: &MoveCatalog, picked: PickedMove) -> i32 {
    catalog.moves().get(picked.index as usize).map_or(0, |profile| {
        profile.ticks_to_enter as i32 + catalog.attack_of(profile).map_or(0, |attack| attack.startup)
    })
}

/// Whether every tick of an answer is printed (`TRACE_REACT`).
fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TRACE_REACT").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grounded(x: f64) -> SeenBody {
        SeenBody {
            x,
            control: true,
            ..SeenBody::default()
        }
    }

    fn jumping(x: f64, height: f64) -> SeenBody {
        SeenBody {
            x,
            height,
            rising: 4.0,
            air: true,
            ..SeenBody::default()
        }
    }

    #[test]
    fn the_sight_reads_what_was_kept_its_delay_ago_and_nothing_sooner() {
        for delay in [LEAST_DELAY, 15, 20] {
            let mut sight = ReactSight::new(delay);
            for tick in 0..100u32 {
                sight.keep(grounded(tick as f64), 0.0);
                match sight.late(0) {
                    Some((seen, _)) => {
                        assert!(tick >= delay as u32);
                        assert_eq!(seen.x, (tick - delay as u32) as f64);
                    }
                    None => assert!(tick < delay as u32),
                }
                if let Some((seen, _)) = sight.late(1) {
                    assert_eq!(seen.x, (tick - delay as u32 - 1) as f64);
                }
            }
        }
    }

    #[test]
    fn a_delay_below_the_least_is_refused() {
        assert!(ReactSetting::parse("delay=11").is_err());
        assert!(ReactSetting::parse("delay=0").is_err());
        assert!(ReactSetting::parse("delay=12").is_ok());
        assert_eq!(ReactSight::new(0).delay, LEAST_DELAY);
    }

    /// A take-off at tick `at`, the other side `gap` away, seen with `delay`: the ticks the
    /// trigger fires on for the band.
    fn triggers(delay: u8, at: u32, gap: f64, band: (f64, f64), launched: SeenBody) -> Vec<u32> {
        let mut sight = ReactSight::new(delay);
        let mut fired = Vec::new();
        for tick in 0..120u32 {
            let body = if tick < at {
                grounded(gap)
            } else if tick == at {
                SeenBody { x: gap, ..launched }
            } else {
                jumping(gap, (tick - at) as f64)
            };
            sight.keep(body, 0.0);
            if sight.triggered(band.0, band.1) {
                fired.push(tick);
            }
        }
        fired
    }

    #[test]
    fn a_take_off_triggers_once_its_delay_later_inside_the_band() {
        for delay in [LEAST_DELAY, 15, 20] {
            let fired = triggers(delay, 30, 300.0, (150.0, 650.0), jumping(0.0, 1.0));
            assert_eq!(fired, vec![30 + delay as u32]);
        }
        // Outside the band, nothing.
        assert!(triggers(15, 30, 100.0, (150.0, 650.0), jumping(0.0, 1.0)).is_empty());
        assert!(triggers(15, 30, 700.0, (150.0, 650.0), jumping(0.0, 1.0)).is_empty());
        // The band's ends are in it.
        assert_eq!(triggers(15, 30, 150.0, (150.0, 650.0), jumping(0.0, 1.0)), vec![45]);
    }

    #[test]
    fn being_thrown_up_or_leaping_with_an_attack_is_no_take_off() {
        let hit = SeenBody {
            hit: true,
            ..jumping(0.0, 1.0)
        };
        let attacking = SeenBody {
            attack: true,
            ..jumping(0.0, 1.0)
        };
        // Launched by a hit: the first tick in the air is being hit; the next is no take-off
        // either, as the tick before it was already in the air.
        assert!(triggers(15, 30, 300.0, (0.0, 1000.0), hit).is_empty());
        assert!(triggers(15, 30, 300.0, (0.0, 1000.0), attacking).is_empty());
    }

    #[test]
    fn the_gap_is_to_where_its_own_player_stood_on_the_tick_seen() {
        let mut sight = ReactSight::new(15);
        let mut fired = None;
        for tick in 0..80u32 {
            let body = if tick < 30 {
                grounded(400.0)
            } else {
                jumping(400.0, 1.0)
            };
            // Its player walks in a unit a tick: at tick 30 it stood at 30, 370 away.
            sight.keep(body, tick as f64);
            if let Some(gap) = sight.take_off() {
                fired = Some((tick, gap));
            }
        }
        assert_eq!(fired, Some((45, 370.0)));
    }

    #[test]
    fn fixtures_and_settings_read_back() {
        for (name, _) in FIXTURES {
            let setting = ReactSetting::parse(name).expect("a fixture parses");
            assert_eq!(ReactSetting::parse(&setting.text()), Ok(setting));
            assert_eq!(setting.base, Tactic::Striker);
        }
        let changed = ReactSetting::parse("air-jab,delay=20,at=6").expect("a fixture changed parses");
        assert_eq!(changed.delay, 20);
        assert_eq!(changed.second.map(|second| second.at), Some(6));
        assert!(ReactSetting::parse("base=react").is_err());
        // The key both read goes to the one `on` names, before or after it.
        let switching = ReactSetting::parse("keep-out-switch").expect("the fixture parses");
        assert_eq!(switching.keep.switch_at, 1600);
        assert_eq!(switching.crouch, CrouchSetting::default());
        let written_first = ReactSetting::parse("switch_at=900,delay=12,on=keepout").expect("it parses");
        assert_eq!(written_first.keep.switch_at, 900);
        let crouching = ReactSetting::parse("crouch-switch,switch_at=900").expect("it parses");
        assert_eq!((crouching.crouch.switch_at, crouching.keep.switch_at), (900, 0));
    }

    /// Each reads back from its own text, as what it says it is.
    #[test]
    fn the_repetition_fixtures_read_back_as_what_they_say() {
        use super::crouch::{Branch, CrouchMode};
        let expected = [
            ("jump-then-sweep", CrouchMode::JumpSweep),
            ("special-at-range", CrouchMode::Special),
            ("varied-biased", CrouchMode::Biased),
            ("three-lows", CrouchMode::Lows3),
            ("change-low-throw", CrouchMode::Change),
            ("change-low-jump", CrouchMode::Change),
            ("change-throw-low", CrouchMode::Change),
            ("change-jump-low", CrouchMode::Change),
            ("kick-varied", CrouchMode::Kick),
            ("masher", CrouchMode::Mash),
            ("patient-croucher", CrouchMode::GuardLow),
        ];
        for (name, mode) in expected {
            let setting = ReactSetting::parse(name).expect("the fixture parses");
            assert_eq!(setting.on, Trigger::Crouch, "{name}");
            assert_eq!(setting.crouch.mode, mode, "{name}");
            assert_eq!(ReactSetting::parse(&setting.text()), Ok(setting), "{name}");
        }
        let parts = |name: &str| {
            let crouch = ReactSetting::parse(name).expect("the fixture parses").crouch;
            (crouch.before, crouch.after)
        };
        assert_eq!(parts("change-low-throw"), (Branch::Low, Branch::Throw));
        assert_eq!(parts("change-low-jump"), (Branch::Low, Branch::JumpIn));
        assert_eq!(parts("change-throw-low"), (Branch::Throw, Branch::Low));
        assert_eq!(parts("change-jump-low"), (Branch::JumpIn, Branch::Low));
        assert!(ReactSetting::parse("kick-varied").expect("it parses").crouch.vary);
        assert_eq!(ReactSetting::parse("masher").expect("it parses").crouch.mash_every, 12);
        assert_eq!(
            ReactSetting::parse("patient-croucher").expect("it parses").crouch.rest,
            360
        );
        // The croucher's earlier fixtures read as they did: none of the new keys in their text.
        for name in ["crouch-kick-20", "crouch-guardlow", "crouch-switch", "turtle"] {
            let text = ReactSetting::parse(name).expect("it parses").text();
            assert!(
                !text.contains(",vary=")
                    && !text.contains(",before=")
                    && !text.contains(",mash_every=")
                    && !text.contains(",rest="),
                "{name}: {text}"
            );
        }
    }

    /// The rising fixtures read back with what they add, and the others don't say it.
    #[test]
    fn the_rising_fixtures_read_back_and_leave_the_others_as_they_were() {
        let reversal = ReactSetting::parse("wake-reversal,reversal=3050").expect("the fixture parses");
        assert_eq!(reversal.on, Trigger::Rise);
        assert_eq!(reversal.reversal, Some(3050));
        assert!(reversal.power_full);
        assert_eq!(reversal.second.map(|second| second.role), Some(Role::Reversal));
        assert_eq!(ReactSetting::parse(&reversal.text()), Ok(reversal));
        let mash = ReactSetting::parse("wake-mash").expect("the fixture parses");
        assert!(mash.mash && !mash.power_full && mash.reversal.is_none());
        assert!(mash.text().contains(",on=rise") && mash.text().contains(",mash=1"));
        for (name, _) in FIXTURES.iter().filter(|(name, _)| !name.starts_with("wake-")) {
            let text = ReactSetting::parse(name).expect("a fixture parses").text();
            // The wake keys as the text writes them; the keep-out sweeper's own `rise_delay` and
            // `rise_throw` are no wake keys.
            assert!(
                !text.contains(",on=rise")
                    && !text.contains(",mash=")
                    && !text.contains(",reversal=")
                    && !text.contains(",power="),
                "{name}: {text}"
            );
        }
    }

    #[test]
    fn the_jump_fixtures_read_as_before_and_the_ground_ones_dance() {
        // The text of a setting that answers jumps is what it was before the ground trigger.
        assert_eq!(
            ReactSetting::parse("backs-off").map(|setting| setting.text()),
            Ok("lo=150,hi=650,delay=15,first=retreat,hold=60,second=none,base=striker".to_string())
        );
        let punisher = ReactSetting::parse("whiff-punisher").expect("the fixture parses");
        assert_eq!(punisher.on, Trigger::GroundAttack);
        assert_eq!(punisher.dance, Some(DanceSetting::default()));
        assert_eq!(
            punisher.second.map(|second| (second.role, second.timing)),
            Some((Role::Far, Timing::Recovery))
        );
        let fixed = ReactSetting::parse("dance-only,reach=120,dwell=5").expect("a dance changed parses");
        assert_eq!(
            fixed.dance.map(|dance| (dance.reach, dance.dwell)),
            Some((Some(120), 5))
        );
        assert_eq!(ReactSetting::parse(&fixed.text()), Ok(fixed));
        // A flight's timing doesn't go with an attack on the ground, nor the other way.
        assert!(ReactSetting::parse("whiff-punisher,when=landing").is_err());
        assert!(ReactSetting::parse("low-waiter,when=recovery").is_err());
        assert!(ReactSetting::parse("whiff-punisher,when=after").is_ok());
    }

    fn attacking(x: f64) -> SeenBody {
        SeenBody {
            x,
            attack: true,
            ..SeenBody::default()
        }
    }

    #[test]
    fn an_attack_on_the_ground_triggers_once_its_delay_later_inside_the_band() {
        for delay in [LEAST_DELAY, 15] {
            let mut sight = ReactSight::new(delay);
            let mut fired = Vec::new();
            for tick in 0..90u32 {
                // Attacking from tick 30 to 49, 200 away, then free again.
                let body = if (30..50).contains(&tick) {
                    attacking(200.0)
                } else {
                    grounded(200.0)
                };
                sight.keep(body, 0.0);
                if sight.triggered_by(Trigger::GroundAttack, 100.0, 300.0) {
                    fired.push(tick);
                }
                // Never by a jump's trigger.
                assert!(!sight.triggered_by(Trigger::TakeOff, 0.0, 1000.0));
            }
            assert_eq!(fired, vec![30 + delay as u32]);
        }
        // Outside the band, or an attack begun out of being hit, or in the air: nothing.
        let fires = |bodies: &dyn Fn(u32) -> SeenBody, band: (f64, f64)| {
            let mut sight = ReactSight::new(LEAST_DELAY);
            (0..90u32).any(|tick| {
                sight.keep(bodies(tick), 0.0);
                sight.triggered_by(Trigger::GroundAttack, band.0, band.1)
            })
        };
        assert!(!fires(
            &|tick| if tick >= 30 { attacking(200.0) } else { grounded(200.0) },
            (250.0, 300.0)
        ));
        let hit = SeenBody {
            hit: true,
            ..grounded(200.0)
        };
        assert!(!fires(
            &|tick| if tick >= 30 { attacking(200.0) } else { hit },
            (0.0, 1000.0)
        ));
        let air_attack = SeenBody {
            air: true,
            ..attacking(200.0)
        };
        assert!(!fires(
            &|tick| if tick >= 30 { air_attack } else { grounded(200.0) },
            (0.0, 1000.0)
        ));
    }

    #[test]
    fn a_punish_is_timed_from_the_seen_onset_and_the_attacks_length() {
        // Begun on tick 100: hits from 108 for 4 ticks, over on 140; the punish's first hit comes 7
        // ticks after its buttons.
        let length = AttackLength {
            startup: 8,
            active: 4,
            duration: 40,
        };
        assert_eq!(punish_press(100.0, length, Timing::Recovery, 0, 7), Some(112.0));
        assert_eq!(punish_press(100.0, length, Timing::Early, 0, 7), Some(105.0));
        assert_eq!(punish_press(100.0, length, Timing::Late, 0, 7), Some(126.0));
        assert_eq!(punish_press(100.0, length, Timing::Late, 3, 7), Some(129.0));
        assert_eq!(punish_press(100.0, length, Timing::Landing, 0, 7), None);
        // A catalog that has it over before its active ticks end: no recovery to wait through.
        let short = AttackLength { duration: 5, ..length };
        assert_eq!(punish_press(100.0, short, Timing::Late, 0, 7), Some(112.0));
    }

    #[test]
    fn the_jump_fixtures_keys_read_back_and_earlier_texts_are_unchanged() {
        for name in ["air-jab-held", "crouch-under", "aa01", "aa07", "aa11"] {
            let setting = ReactSetting::parse(name).expect("a fixture parses");
            assert_eq!(ReactSetting::parse(&setting.text()), Ok(setting));
        }
        let held = ReactSetting::parse("air-jab-held").expect("parses");
        assert_eq!(held.entry, EntryKind::Held);
        assert!(held.text().ends_with(",entry=held"));
        let anti = ReactSetting::parse("aa02").expect("parses");
        assert_eq!(
            anti.second.map(|second| (second.role, second.timing)),
            Some((Role::Anti, Timing::Reach))
        );
        assert_eq!(
            ReactSetting::parse("aa12")
                .ok()
                .and_then(|setting| setting.second)
                .map(|second| second.role),
            Some(Role::AntiUnguardable)
        );
        // An earlier setting keeps the shared entry and its text.
        let old = ReactSetting::parse("air-jab,delay=12,at=0").expect("parses");
        assert_eq!(old.entry, EntryKind::Careful);
        assert_eq!(
            old.text(),
            "lo=150,hi=650,delay=12,first=jump-toward,hold=40,second=air,when=after,at=0,base=striker"
        );
        assert!(ReactSetting::parse("entry=quick").is_err());
        assert!(ReactSetting::parse("whiff-punisher,when=reach").is_err());
    }

    #[test]
    fn the_held_entry_waits_only_as_the_commands_read_what_was_held() {
        use mugen_text::TextFile;
        // A command that forward then x makes: after forward, x alone has to wait for it to pass; after up, or up and
        // forward together read apart from it, as the commands say.
        let text = "[Command]\nname = \"fx\"\ncommand = F, x\n\n[Command]\nname = \"x\"\ncommand = x\n";
        let list = mugen_commands::CommandList::from_text(&TextFile::parse(text), mugen_text::NO_LANGUAGE);
        let x = InputRecipe {
            frames: vec![mugen_commands::RecipeFrame {
                held: ButtonSet::EMPTY.with(PlayerButton::X),
                ticks: 1,
            }],
        };
        let after_up = list.lead_in(&x, ButtonSet::EMPTY.with(PlayerButton::Up));
        assert!(after_up.straight_on, "{after_up:?}");
        assert_eq!(quiet_after(after_up, 0, 0), 0);
        let after_forward = list.lead_in(&x, ButtonSet::EMPTY.with(PlayerButton::Right));
        assert!(
            !after_forward.straight_on && after_forward.quiet_ticks > 2,
            "{after_forward:?}"
        );
        assert_eq!(quiet_after(after_forward, 0, 0), after_forward.quiet_ticks);
        // Ticks already had count; a button down is let go of first.
        assert_eq!(quiet_after(after_forward, 2, 0), after_forward.quiet_ticks - 2);
        assert_eq!(quiet_after(after_up, 0, 1), 1);
        // The history keeps the directions as its player faced them, and counts the ticks after them.
        let mut history = HeldHistory::default();
        history.note(ButtonSet::EMPTY.with(PlayerButton::Up).with(PlayerButton::Left), true);
        assert_eq!(
            history.directions,
            ButtonSet::EMPTY.with(PlayerButton::Up).with(PlayerButton::Right)
        );
        history.note(ButtonSet::EMPTY, true);
        history.note(ButtonSet::EMPTY.with(PlayerButton::X), true);
        assert_eq!(
            (history.quiet_ticks, history.buttons_up, history.known),
            (2, false, true)
        );
        history.forget();
        assert!(!history.known);
    }

    #[test]
    fn the_anti_air_forecast_meets_a_body_coming_down_into_its_box_and_not_one_passing_above() {
        // A box from 10 to 60 ahead, from 40 to 140 above the floor, its player at 0 facing right.
        let placed = PlacedBox {
            x: 0.0,
            facing_right: true,
            extent: Extent {
                back: 10,
                front: 60,
                top: -140,
                bottom: -40,
            },
        };
        // Seen 12 ticks ago 200 ahead, 30 up, coming in 4 a tick and rising 8, falling 0.5 a tick each tick.
        let arc = SeenArc {
            x: 200.0,
            height: 30.0,
            velocity_x: -4.0,
            rising: 8.0,
            fall: 0.5,
        };
        let met = first_meeting(arc, 12, placed, 20.0, 100.0).expect("it comes into the box");
        let ticks = (12 + met) as f64;
        let x = 200.0 - 4.0 * ticks;
        assert!(x - 20.0 <= 60.0, "met at {x}");
        // Facing away, or a jump that passes high above and lands beyond, never meets.
        assert_eq!(
            first_meeting(
                arc,
                12,
                PlacedBox {
                    facing_right: false,
                    ..placed
                },
                20.0,
                100.0
            ),
            None
        );
        let high = SeenArc {
            rising: 30.0,
            velocity_x: -20.0,
            ..arc
        };
        let tall_box = PlacedBox {
            extent: Extent {
                top: -60,
                ..placed.extent
            },
            ..placed
        };
        assert_eq!(first_meeting(high, 0, tall_box, 20.0, 10.0), None);
    }

    #[test]
    fn the_dance_steps_in_stays_walks_back_out_and_waits() {
        let mut dance = DanceState::default();
        let mut counts = DanceCounts::default();
        let (inside, out, dwell, pause) = (100.0, 160.0, 3, 2);
        let mut step = |dance: &mut DanceState, gap: f64, x: f64| {
            dance.step(gap, inside, out, dwell, pause, x, false, &mut counts)
        };
        assert_eq!(step(&mut dance, 200.0, 0.0), DanceHold::Toward);
        // Inside: it stays for its dwell, then walks back.
        assert_eq!(step(&mut dance, 99.0, 1.0), DanceHold::Still);
        assert_eq!(step(&mut dance, 99.0, 1.0), DanceHold::Still);
        assert_eq!(step(&mut dance, 99.0, 1.0), DanceHold::Still);
        assert_eq!(step(&mut dance, 99.0, 1.0), DanceHold::Away);
        assert_eq!(step(&mut dance, 130.0, 0.0), DanceHold::Away);
        // Out beyond: it waits, then comes in again.
        assert_eq!(step(&mut dance, 170.0, -1.0), DanceHold::Still);
        assert_eq!(step(&mut dance, 170.0, -1.0), DanceHold::Still);
        assert_eq!(step(&mut dance, 170.0, -1.0), DanceHold::Toward);
        assert_eq!(counts.steps_in, 1);
        assert_eq!(counts.withdrawals, 1);
        // An edge behind it: the walk back that doesn't carry it is given up, and counted.
        let mut dance = DanceState::default();
        let mut counts = DanceCounts::default();
        let mut step =
            |dance: &mut DanceState, gap: f64, x: f64| dance.step(gap, inside, out, 0, pause, x, false, &mut counts);
        assert_eq!(step(&mut dance, 50.0, 0.0), DanceHold::Away);
        for _ in 2..STOPPED_AFTER_TICKS {
            assert_eq!(step(&mut dance, 50.0, 0.0), DanceHold::Away);
        }
        assert_eq!(step(&mut dance, 50.0, 0.0), DanceHold::Still);
        assert_eq!(counts.withdrawals_stopped, 1);
    }
}
